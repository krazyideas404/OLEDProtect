// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Hardened zero-trust in-app updater for OLEDProtect:
//   - Offline Ed25519 signed release manifests (`release-manifest.json` + `release-manifest.json.sig`)
//     verified strictly (`verify_strict`) against compile-time pinned public keys (2 key rotation slots).
//   - Native Windows WinHTTP (TLS 1.2/1.3 only, SSL revocation check enabled, zero ignored cert flags,
//     manual redirect handling with strict GitHub HTTPS host allowlist).
//   - Strict monotonic SemVer anti-downgrade check + signed channel binding (`stable` vs `beta`).
//   - Streaming single-pass SHA-256 verification + exact byte length cap + zero-TOCTOU write-share-denied
//     re-verification before process handoff (zero external shell/script invocations).
//   - Fail-closed design: never falls back to unsigned downloads or unverified hashes.

use crate::config::UpdateChannel;
use crate::profile::{APP_VERSION, AppMode, RuntimeProfile};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};

pub const REPO_SLUG: &str = "krazyideas404/OLEDProtect";
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const MANIFEST_ASSET_NAME: &str = "release-manifest.json";
pub const MANIFEST_SIG_ASSET_NAME: &str = "release-manifest.json.sig";
pub const SETUP_ASSET_NAME: &str = "OLEDProtect-Setup.exe";
pub const PORTABLE_ASSET_NAME: &str = "OLEDProtect-Portable.exe";

pub const PRIMARY_KEY_ID: &str = "oledprotect-release-2026-v1";
pub const BACKUP_KEY_ID: &str = "oledprotect-release-2026-v2";

/// Primary Ed25519 release-verifying public key (64 hex chars = 32 bytes), injected at release
/// build time via `OLEDPROTECT_RELEASE_PUBKEY_HEX` (or pinned directly here once generated).
const COMPILED_PRIMARY_PUBKEY_HEX: &str = match option_env!("OLEDPROTECT_RELEASE_PUBKEY_HEX") {
    Some(v) => v,
    None => "",
};

/// Optional backup rotation Ed25519 public key (64 hex chars = 32 bytes).
const COMPILED_BACKUP_PUBKEY_HEX: &str = match option_env!("OLEDPROTECT_RELEASE_BACKUP_PUBKEY_HEX")
{
    Some(v) => v,
    None => "",
};

pub const MAX_API_RESPONSE_BYTES: usize = 512 * 1024;
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_SIG_BYTES: usize = 512;
pub const MAX_RELEASE_BINARY_BYTES: u64 = 64 * 1024 * 1024;

const ALLOWED_HTTPS_HOSTS: [&str; 4] = [
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

static STAGE_SEQ: AtomicU64 = AtomicU64::new(1);

// =============================================================================
// Public Data Types & Errors
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// Cryptographic, downgrade, channel, host, or integrity failure — hard-blocked.
    VerificationBlocked(String),
    /// Network, DNS, TLS, timeout, or GitHub API unavailability.
    Network(String),
    /// User cancelled an in-flight download.
    Cancelled,
    /// Local staging or process handoff failure.
    Io(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VerificationBlocked(msg) => write!(f, "{msg}"),
            Self::Network(msg) => write!(f, "{msg}"),
            Self::Cancelled => write!(f, "Update download cancelled."),
            Self::Io(msg) => write!(f, "{msg}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAssetInfo {
    pub filename: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAssets {
    pub setup: ReleaseAssetInfo,
    pub portable: ReleaseAssetInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseManifest {
    pub schema: u32,
    pub key_id: String,
    pub repo: String,
    pub version: String,
    pub channel: UpdateChannel,
    pub published_at: String,
    #[serde(default)]
    pub notes: Vec<String>,
    pub assets: ReleaseAssets,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRelease {
    pub version: SemVer,
    pub version_tag: String,
    pub channel: UpdateChannel,
    pub published_at: String,
    pub notes: Vec<String>,
    pub asset: ReleaseAssetInfo,
    pub download_url: String,
    pub key_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate,
    UpdateAvailable(Box<VerifiedRelease>),
}

// =============================================================================
// Strict SemVer 2.0.0 Parser & Comparator
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreIdent {
    Num(u64),
    Alpha(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Num(_), Self::Alpha(_)) => Ordering::Less,
            (Self::Alpha(_), Self::Num(_)) => Ordering::Greater,
            (Self::Alpha(a), Self::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pre: Vec<PreIdent>,
    raw_pre: Option<String>,
}

impl SemVer {
    pub fn parse(input: &str) -> Result<Self, String> {
        let trimmed = input.trim();
        let stripped = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        // Strip optional build metadata (+...)
        let without_build = stripped.split('+').next().unwrap_or("");
        let (core, pre_opt) = match without_build.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (without_build, None),
        };

        let mut parts = core.split('.');
        let major = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| format!("Invalid SemVer major component: '{input}'"))?;
        let minor = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| format!("Invalid SemVer minor component: '{input}'"))?;
        let patch = parts
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| format!("Invalid SemVer patch component: '{input}'"))?;
        if parts.next().is_some() {
            return Err(format!("Unexpected extra SemVer component in '{input}'"));
        }

        let mut pre = Vec::new();
        if let Some(pre_str) = pre_opt {
            if pre_str.is_empty() {
                return Err(format!("Empty pre-release suffix in '{input}'"));
            }
            for seg in pre_str.split('.') {
                if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                    return Err(format!("Invalid pre-release segment '{seg}' in '{input}'"));
                }
                if seg.bytes().all(|b| b.is_ascii_digit()) {
                    let num = seg
                        .parse::<u64>()
                        .map_err(|_| format!("Invalid numeric pre-release '{seg}'"))?;
                    pre.push(PreIdent::Num(num));
                } else {
                    pre.push(PreIdent::Alpha(seg.to_string()));
                }
            }
        }

        Ok(Self {
            major,
            minor,
            patch,
            pre,
            raw_pre: pre_opt.map(ToOwned::to_owned),
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.raw_pre {
            Some(p) => write!(f, "{}.{}.{}-{p}", self.major, self.minor, self.patch),
            None => write!(f, "{}.{}.{}", self.major, self.minor, self.patch),
        }
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // Per SemVer 2.0.0: a release has higher precedence than a pre-release of the same core.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// =============================================================================
// Trusted Ed25519 Key Ring & Hex / Signing Utilities
// =============================================================================

#[derive(Debug, Clone)]
pub struct TrustedKeyRing {
    keys: Vec<(String, VerifyingKey)>,
}

impl TrustedKeyRing {
    /// Builds the compile-time pinned verifying key ring. Empty in unconfigured local dev builds,
    /// which causes verification to fail closed.
    pub fn compiled() -> Self {
        let mut keys = Vec::new();
        for (id, hex_str) in [
            (PRIMARY_KEY_ID, COMPILED_PRIMARY_PUBKEY_HEX),
            (BACKUP_KEY_ID, COMPILED_BACKUP_PUBKEY_HEX),
        ] {
            let trimmed = hex_str.trim();
            if !trimmed.is_empty()
                && let Ok(bytes) = decode_hex_fixed::<32>(trimmed)
                && let Ok(vk) = VerifyingKey::from_bytes(&bytes)
            {
                keys.push((id.to_string(), vk));
            }
        }
        Self { keys }
    }

    pub fn from_entries(entries: &[(&str, [u8; 32])]) -> Result<Self, String> {
        let mut keys = Vec::with_capacity(entries.len());
        for (id, raw) in entries {
            let vk = VerifyingKey::from_bytes(raw)
                .map_err(|e| format!("Invalid Ed25519 public key '{id}': {e}"))?;
            keys.push(((*id).to_string(), vk));
        }
        Ok(Self { keys })
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn get(&self, key_id: &str) -> Option<&VerifyingKey> {
        self.keys
            .iter()
            .find(|(id, _)| id == key_id)
            .map(|(_, k)| k)
    }
}

pub fn has_pinned_release_key() -> bool {
    !TrustedKeyRing::compiled().is_empty()
}

pub fn encode_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

pub fn decode_hex_fixed<const N: usize>(hex_str: &str) -> Result<[u8; N], String> {
    let trimmed = hex_str.trim();
    if trimmed.len() != N * 2 {
        return Err(format!(
            "Expected {} hex characters, got {}",
            N * 2,
            trimmed.len()
        ));
    }
    let mut out = [0u8; N];
    let bytes = trimmed.as_bytes();
    for (i, slot) in out.iter_mut().enumerate() {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(format!("Invalid hex character 0x{b:02x}")),
    }
}

fn decode_signature_bytes(raw: &[u8]) -> Result<Signature, UpdateError> {
    if raw.len() == 64 {
        let mut arr = [0u8; 64];
        arr.copy_from_slice(raw);
        return Ok(Signature::from_bytes(&arr));
    }
    let as_str = std::str::from_utf8(raw).map_err(|_| {
        UpdateError::VerificationBlocked(
            "Release signature is malformed (expected 64 raw bytes or 128 hex characters)."
                .to_string(),
        )
    })?;
    let arr = decode_hex_fixed::<64>(as_str).map_err(|_| {
        UpdateError::VerificationBlocked(
            "Release signature is malformed (invalid Ed25519 hex encoding).".to_string(),
        )
    })?;
    Ok(Signature::from_bytes(&arr))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Derives the 64-char lowercase hex Ed25519 public key from a 64-char hex 32-byte seed.
/// Used by CI and the offline release signing helper (`examples/release_sign.rs`).
pub fn pubkey_hex_from_seed_hex(seed_hex: &str) -> Result<String, String> {
    let seed = decode_hex_fixed::<32>(seed_hex)?;
    let signing = SigningKey::from_bytes(&seed);
    Ok(encode_hex_lower(&signing.verifying_key().to_bytes()))
}

/// Signs raw canonical manifest bytes with a 32-byte Ed25519 seed (hex) and returns 128-char hex sig.
pub fn sign_manifest_bytes(manifest_bytes: &[u8], seed_hex: &str) -> Result<String, String> {
    let seed = decode_hex_fixed::<32>(seed_hex)?;
    let signing = SigningKey::from_bytes(&seed);
    let sig = signing.sign(manifest_bytes);
    Ok(encode_hex_lower(&sig.to_bytes()))
}

/// Computes lowercase SHA-256 hex digest of a file on disk.
pub fn sha256_file(path: &Path) -> Result<(u64, String), String> {
    let file = File::open(path)
        .map_err(|e| format!("Failed to open {} for SHA-256: {e}", path.display()))?;
    sha256_reader(file)
}

fn sha256_reader<R: Read>(mut reader: R) -> Result<(u64, String), String> {
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Failed reading bytes for SHA-256: {e}"))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        hasher.update(&buf[..n]);
    }
    Ok((total, encode_hex_lower(&hasher.finalize())))
}

// =============================================================================
// Strict HTTPS URL & Host Allowlist Validation
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedHttpsUrl {
    pub host: String,
    pub path_and_query: String,
}

/// Validates that `url` is strictly `https://` to an exact allowlisted GitHub host on port 443,
/// with zero embedded credentials, backslashes, or control characters.
pub fn validate_release_url(url: &str) -> Result<ValidatedHttpsUrl, UpdateError> {
    let trimmed = url.trim();
    if trimmed.bytes().any(|b| b < 0x21 || b == 0x7F || b == b'\\') {
        return Err(UpdateError::VerificationBlocked(
            "Blocked update URL containing whitespace, control characters, or backslashes."
                .to_string(),
        ));
    }
    let rest = trimmed.strip_prefix("https://").ok_or_else(|| {
        UpdateError::VerificationBlocked(format!(
            "Blocked non-HTTPS update URL (strict TLS 1.2/1.3 required): {trimmed}"
        ))
    })?;

    let (authority, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };

    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return Err(UpdateError::VerificationBlocked(format!(
            "Blocked update URL with non-standard authority or port: {authority}"
        )));
    }

    let host_lower = authority.to_ascii_lowercase();
    if !ALLOWED_HTTPS_HOSTS
        .iter()
        .any(|allowed| *allowed == host_lower)
    {
        return Err(UpdateError::VerificationBlocked(format!(
            "Blocked update request to untrusted host '{host_lower}'."
        )));
    }

    Ok(ValidatedHttpsUrl {
        host: host_lower,
        path_and_query: path_and_query.to_string(),
    })
}

// =============================================================================
// Cryptographic Manifest Verification (Anti-MITM, Anti-Downgrade, Channel-Bound)
// =============================================================================

/// Verifies `manifest_bytes` and `sig_bytes` against `key_ring`, `current_version`, `user_channel`,
/// and runtime `mode`. Fails closed on any mismatch or missing key.
pub fn verify_signed_manifest(
    manifest_bytes: &[u8],
    sig_bytes: &[u8],
    key_ring: &TrustedKeyRing,
    current_version: &SemVer,
    user_channel: UpdateChannel,
    mode: AppMode,
    download_url: String,
) -> Result<UpdateCheckOutcome, UpdateError> {
    if key_ring.is_empty() {
        return Err(UpdateError::VerificationBlocked(
            "Update verification blocked: no pinned Ed25519 release public key in this build."
                .to_string(),
        ));
    }
    if manifest_bytes.is_empty() || manifest_bytes.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::VerificationBlocked(
            "Update blocked: release manifest size is outside allowed bounds.".to_string(),
        ));
    }

    let signature = decode_signature_bytes(sig_bytes)?;

    let manifest: ReleaseManifest = serde_json::from_slice(manifest_bytes).map_err(|e| {
        UpdateError::VerificationBlocked(format!(
            "Update blocked: release manifest JSON is invalid ({e})."
        ))
    })?;

    if manifest.schema != MANIFEST_SCHEMA_VERSION {
        return Err(UpdateError::VerificationBlocked(format!(
            "Update blocked: unsupported release manifest schema v{}.",
            manifest.schema
        )));
    }

    let verifying_key = key_ring.get(&manifest.key_id).ok_or_else(|| {
        UpdateError::VerificationBlocked(format!(
            "Update blocked: unknown release signing key id '{}'.",
            manifest.key_id
        ))
    })?;

    // Strict Ed25519 verification rejects tampered payloads, forged signatures, and malleable encodings.
    verifying_key
        .verify_strict(manifest_bytes, &signature)
        .map_err(|_| {
            UpdateError::VerificationBlocked(
                "Update blocked: Ed25519 signature verification failed. Possible MITM or tampered release."
                    .to_string(),
            )
        })?;

    if manifest.repo != REPO_SLUG {
        return Err(UpdateError::VerificationBlocked(format!(
            "Update blocked: signed manifest repository '{}' does not match '{REPO_SLUG}'.",
            manifest.repo
        )));
    }

    let release_ver = SemVer::parse(&manifest.version).map_err(|e| {
        UpdateError::VerificationBlocked(format!("Update blocked: invalid manifest version ({e})."))
    })?;

    // Anti-channel-confusion: Stable channel MUST strictly reject Beta or pre-release manifests.
    if user_channel == UpdateChannel::Stable
        && (manifest.channel != UpdateChannel::Stable || release_ver.is_prerelease())
    {
        return Err(UpdateError::VerificationBlocked(
            "Update blocked: pre-release/Beta manifest rejected on Stable channel.".to_string(),
        ));
    }

    // Strict monotonic SemVer anti-downgrade check: equal or older releases are never installed.
    if release_ver <= *current_version {
        return Ok(UpdateCheckOutcome::UpToDate);
    }

    let expected_name = match mode {
        AppMode::Installed => SETUP_ASSET_NAME,
        AppMode::Portable => PORTABLE_ASSET_NAME,
    };
    let asset = match mode {
        AppMode::Installed => manifest.assets.setup.clone(),
        AppMode::Portable => manifest.assets.portable.clone(),
    };

    if asset.filename != expected_name {
        return Err(UpdateError::VerificationBlocked(format!(
            "Update blocked: manifest filename '{}' does not match expected '{expected_name}'.",
            asset.filename
        )));
    }
    if asset.size == 0 || asset.size > MAX_RELEASE_BINARY_BYTES {
        return Err(UpdateError::VerificationBlocked(format!(
            "Update blocked: manifest asset size {} bytes is outside allowed bounds.",
            asset.size
        )));
    }
    if decode_hex_fixed::<32>(&asset.sha256).is_err() {
        return Err(UpdateError::VerificationBlocked(
            "Update blocked: manifest asset SHA-256 digest is malformed.".to_string(),
        ));
    }

    // Validate download URL against strict HTTPS + GitHub host allowlist before returning it.
    let _ = validate_release_url(&download_url)?;

    let notes = manifest
        .notes
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .take(6)
        .collect();

    Ok(UpdateCheckOutcome::UpdateAvailable(Box::new(
        VerifiedRelease {
            version_tag: format!("v{release_ver}"),
            version: release_ver,
            channel: manifest.channel,
            published_at: manifest.published_at,
            notes,
            asset: ReleaseAssetInfo {
                filename: asset.filename,
                size: asset.size,
                sha256: asset.sha256.to_ascii_lowercase(),
            },
            download_url,
            key_id: manifest.key_id,
        },
    )))
}

// =============================================================================
// GitHub Release API Selection (Pure & Testable)
// =============================================================================

#[derive(Debug, Clone, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone)]
struct CandidateReleaseUrls {
    manifest_url: String,
    sig_url: String,
    binary_url: String,
}

fn select_candidate_release(
    releases_json: &[u8],
    current_version: &SemVer,
    channel: UpdateChannel,
    mode: AppMode,
) -> Result<Option<CandidateReleaseUrls>, UpdateError> {
    let releases: Vec<GhRelease> = serde_json::from_slice(releases_json).map_err(|e| {
        UpdateError::Network(format!("Invalid GitHub releases metadata response: {e}"))
    })?;

    let target_bin = match mode {
        AppMode::Installed => SETUP_ASSET_NAME,
        AppMode::Portable => PORTABLE_ASSET_NAME,
    };

    let mut best: Option<(SemVer, &GhRelease)> = None;
    for rel in &releases {
        if rel.draft {
            continue;
        }
        let Ok(ver) = SemVer::parse(&rel.tag_name) else {
            continue;
        };
        if channel == UpdateChannel::Stable && (rel.prerelease || ver.is_prerelease()) {
            continue;
        }
        if ver <= *current_version {
            continue;
        }
        let replace = match &best {
            Some((best_ver, _)) => ver > *best_ver,
            None => true,
        };
        if replace {
            best = Some((ver, rel));
        }
    }

    let Some((_, chosen)) = best else {
        return Ok(None);
    };

    let find_asset = |name: &str| -> Option<String> {
        chosen
            .assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.clone())
    };

    let manifest_url = find_asset(MANIFEST_ASSET_NAME).ok_or_else(|| {
        UpdateError::VerificationBlocked(format!(
            "Update blocked: release {} is missing signed {MANIFEST_ASSET_NAME}.",
            chosen.tag_name
        ))
    })?;
    let sig_url = find_asset(MANIFEST_SIG_ASSET_NAME).ok_or_else(|| {
        UpdateError::VerificationBlocked(format!(
            "Update blocked: release {} is missing Ed25519 signature {MANIFEST_SIG_ASSET_NAME}.",
            chosen.tag_name
        ))
    })?;
    let binary_url = find_asset(target_bin).ok_or_else(|| {
        UpdateError::VerificationBlocked(format!(
            "Update blocked: release {} is missing expected asset {target_bin}.",
            chosen.tag_name
        ))
    })?;

    // Validate all URLs before issuing any network request.
    let _ = validate_release_url(&manifest_url)?;
    let _ = validate_release_url(&sig_url)?;
    let _ = validate_release_url(&binary_url)?;

    Ok(Some(CandidateReleaseUrls {
        manifest_url,
        sig_url,
        binary_url,
    }))
}

// =============================================================================
// High-Level Public Entrypoints (Zero Disk Writes on Check; Zero-TOCTOU on Apply)
// =============================================================================

/// Queries GitHub Releases over strict TLS 1.2/1.3 WinHTTP, fetches `release-manifest.json` and
/// `release-manifest.json.sig` purely in memory (zero disk writes), and verifies Ed25519 + channel
/// + SemVer monotonicity.
pub fn check_for_updates(
    channel: UpdateChannel,
    mode: AppMode,
) -> Result<UpdateCheckOutcome, UpdateError> {
    let key_ring = TrustedKeyRing::compiled();
    if key_ring.is_empty() {
        return Err(UpdateError::VerificationBlocked(
            "Update verification blocked: no pinned Ed25519 release public key in this build."
                .to_string(),
        ));
    }

    let current_ver = SemVer::parse(APP_VERSION)
        .map_err(|e| UpdateError::Io(format!("Invalid compiled APP_VERSION: {e}")))?;

    let api_url = format!("https://api.github.com/repos/{REPO_SLUG}/releases?per_page=15");
    let releases_json = transport::fetch_bytes(&api_url, MAX_API_RESPONSE_BYTES)?;

    let Some(candidate) = select_candidate_release(&releases_json, &current_ver, channel, mode)?
    else {
        return Ok(UpdateCheckOutcome::UpToDate);
    };

    let manifest_bytes = transport::fetch_bytes(&candidate.manifest_url, MAX_MANIFEST_BYTES)?;
    let sig_bytes = transport::fetch_bytes(&candidate.sig_url, MAX_SIG_BYTES)?;

    verify_signed_manifest(
        &manifest_bytes,
        &sig_bytes,
        &key_ring,
        &current_ver,
        channel,
        mode,
        candidate.binary_url,
    )
}

/// Downloads `release` into an exclusive staging file with streaming SHA-256 verification,
/// re-verifies under a write-share-denied file handle (zero-TOCTOU), and launches the headless
/// atomic update swap (Installed `--update --quiet` or Portable `--apply-portable-update`).
///
/// On `Ok(())`, the caller should exit promptly so the new binary completes the atomic swap.
pub fn download_verify_and_launch_update(
    profile: &RuntimeProfile,
    release: &VerifiedRelease,
    reopen_settings: bool,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(DownloadProgress),
) -> Result<(), UpdateError> {
    let _ = validate_release_url(&release.download_url)?;

    let (staged_path, cleanup_dir) = allocate_staging_path(profile, &release.asset.filename)?;

    let dl_result = transport::stream_download_verified(
        &release.download_url,
        &staged_path,
        release.asset.size,
        &release.asset.sha256,
        cancel,
        &mut on_progress,
    );

    if let Err(err) = dl_result {
        let _ = fs::remove_file(&staged_path);
        if let Some(ref dir) = cleanup_dir {
            let _ = fs::remove_dir_all(dir);
        }
        return Err(err);
    }

    // Zero-TOCTOU: lock the staged file denying FILE_SHARE_WRITE, re-verify SHA-256 over the
    // locked handle, and spawn the verified executable while holding that read lock open.
    let locked_result = verify_locked_and_handoff(
        profile,
        &staged_path,
        cleanup_dir.as_deref(),
        release,
        reopen_settings,
    );

    if let Err(err) = locked_result {
        let _ = fs::remove_file(&staged_path);
        if let Some(ref dir) = cleanup_dir {
            let _ = fs::remove_dir_all(dir);
        }
        return Err(err);
    }

    Ok(())
}

/// Cleans up a staging directory created during Installed-mode self-update, strictly validating
/// that it lives inside `%LOCALAPPDATA%\OLEDProtect\update-staging`.
pub fn cleanup_installed_staging_dir(path: &Path) {
    let Some(base) = installed_staging_root() else {
        return;
    };
    let Ok(canon_base) = fs::canonicalize(&base) else {
        return;
    };
    let Ok(canon_target) = fs::canonicalize(path) else {
        return;
    };
    if canon_target.starts_with(&canon_base) && canon_target != canon_base {
        let _ = fs::remove_dir_all(&canon_target);
    }
}

/// Removes any orphaned portable `.old` or `.tmp` swap file left from a prior Portable update.
pub fn cleanup_portable_update_file(path: &Path) {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let looks_safe = (name.starts_with(".oledprotect-update-") && name.ends_with(".tmp"))
        || name.ends_with(".exe.old");
    if !looks_safe {
        return;
    }
    if fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
    {
        return;
    }
    for _ in 0..10 {
        if fs::remove_file(path).is_ok() || !path.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}

/// Waits up to `timeout_ms` for the given process ID to exit (used during atomic self-updates).
pub fn wait_for_pid_exit(pid: u32, timeout_ms: u32) {
    platform_swap::wait_pid_exit(pid, timeout_ms);
}

/// Headless Portable-mode atomic self-swap helper invoked via:
/// `tmp.exe --apply-portable-update --target <old_exe> --wait-pid <pid> [--reopen-settings]`
pub fn run_portable_update_helper(
    target_exe: &Path,
    wait_pid: u32,
    reopen_settings: bool,
) -> Result<(), String> {
    platform_swap::run_portable_swap(target_exe, wait_pid, reopen_settings)
}

fn installed_staging_root() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|local| {
            PathBuf::from(local)
                .join("OLEDProtect")
                .join("update-staging")
        })
}

fn allocate_staging_path(
    profile: &RuntimeProfile,
    expected_filename: &str,
) -> Result<(PathBuf, Option<PathBuf>), UpdateError> {
    let pid = std::process::id();
    let seq = STAGE_SEQ.fetch_add(1, AtomicOrdering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);

    match profile.mode {
        AppMode::Installed => {
            let root =
                installed_staging_root().unwrap_or_else(|| profile.data_dir.join("update-staging"));
            fs::create_dir_all(&root).map_err(|e| {
                UpdateError::Io(format!("Failed to prepare update staging directory: {e}"))
            })?;
            let sub = root.join(format!("update-{pid}-{seq}-{nanos}"));
            fs::create_dir(&sub).map_err(|e| {
                UpdateError::Io(format!("Failed to create exclusive update directory: {e}"))
            })?;
            Ok((sub.join(expected_filename), Some(sub)))
        }
        AppMode::Portable => {
            // Stage on the same volume right beside OLEDProtect-Portable.exe (zero AppData writes).
            let file_name = format!(".oledprotect-update-{pid}-{seq}-{nanos}.tmp");
            Ok((profile.exe_dir.join(file_name), None))
        }
    }
}

fn verify_locked_and_handoff(
    profile: &RuntimeProfile,
    staged_path: &Path,
    cleanup_dir: Option<&Path>,
    release: &VerifiedRelease,
    reopen_settings: bool,
) -> Result<(), UpdateError> {
    let locked_file = platform_swap::open_read_deny_write(staged_path)?;
    let (actual_size, actual_sha256) = sha256_reader(&locked_file).map_err(UpdateError::Io)?;

    if actual_size != release.asset.size {
        return Err(UpdateError::VerificationBlocked(format!(
            "Update blocked: staged binary size changed ({actual_size} != {}).",
            release.asset.size
        )));
    }
    if !constant_time_eq(actual_sha256.as_bytes(), release.asset.sha256.as_bytes()) {
        return Err(UpdateError::VerificationBlocked(
            "Update blocked: staged binary SHA-256 mismatch on pre-launch verification."
                .to_string(),
        ));
    }

    // Spawn while `locked_file` remains open (write-share denied) to close the TOCTOU window.
    platform_swap::spawn_verified_updater(profile, staged_path, cleanup_dir, reopen_settings)?;
    drop(locked_file);
    Ok(())
}

// =============================================================================
// Native Windows WinHTTP Transport (TLS 1.2/1.3, Revocation, Manual Redirects)
// =============================================================================

#[cfg(target_os = "windows")]
mod transport {
    use super::*;
    use std::ffi::{OsStr, c_void};
    use std::io::Write;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_REDIRECTS,
        WINHTTP_ENABLE_SSL_REVOCATION, WINHTTP_FLAG_REFRESH, WINHTTP_FLAG_SECURE,
        WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
        WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_ENABLE_FEATURE,
        WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
        WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
        WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };
    use windows::core::PCWSTR;

    const HTTPS_PORT: u16 = 443;
    const MAX_REDIRECTS: usize = 5;

    struct WinHttpHandle(*mut c_void);

    impl WinHttpHandle {
        fn new(raw: *mut c_void) -> Option<Self> {
            if raw.is_null() { None } else { Some(Self(raw)) }
        }
    }

    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is a live WinHTTP session/connect/request handle owned by self.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn to_wide_no_nul(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().collect()
    }

    fn open_hardened_session() -> Result<WinHttpHandle, UpdateError> {
        let ua = to_wide_nul(&format!("OLEDProtect/{APP_VERSION}"));
        // SAFETY: `ua` is NUL-terminated UTF-16; returned handle is owned by `WinHttpHandle`.
        let raw = unsafe {
            WinHttpOpen(
                PCWSTR(ua.as_ptr()),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
        let session = WinHttpHandle::new(raw).ok_or_else(|| {
            UpdateError::Network("Failed to initialize Windows WinHTTP session.".to_string())
        })?;

        // SAFETY: `session.0` is a valid WinHTTP session handle.
        unsafe {
            let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 45_000);
            let tls_flags: u32 =
                WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
            WinHttpSetOption(
                Some(session.0.cast_const()),
                WINHTTP_OPTION_SECURE_PROTOCOLS,
                Some(&tls_flags.to_ne_bytes()),
            )
            .map_err(|e| {
                UpdateError::VerificationBlocked(format!(
                    "Failed to enforce TLS 1.2/1.3 in WinHTTP: {e}"
                ))
            })?;
        }
        Ok(session)
    }

    fn query_status_code(req: *mut c_void) -> Result<u32, UpdateError> {
        let mut status: u32 = 0;
        let mut len = size_of::<u32>() as u32;
        let mut idx: u32 = 0;
        // SAFETY: `req` is a valid WinHTTP request handle after WinHttpReceiveResponse; `status` is 4 bytes.
        unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status as *mut u32).cast()),
                &mut len,
                &mut idx,
            )
            .map_err(|e| UpdateError::Network(format!("Failed reading HTTP status code: {e}")))?;
        }
        Ok(status)
    }

    fn query_location_header(req: *mut c_void) -> Result<String, UpdateError> {
        let mut len_bytes: u32 = 0;
        let mut idx: u32 = 0;
        // SAFETY: First call probes required buffer size in bytes with `lpbuffer = None`.
        let _ = unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                None,
                &mut len_bytes,
                &mut idx,
            )
        };
        if len_bytes == 0 || len_bytes > 16_384 {
            return Err(UpdateError::VerificationBlocked(
                "Blocked redirect with missing or oversized Location header.".to_string(),
            ));
        }
        let mut wide = vec![0u16; (len_bytes as usize).div_ceil(2) + 1];
        let mut buf_bytes = (wide.len() * 2) as u32;
        let mut idx2: u32 = 0;
        // SAFETY: `wide` buffer is sized to at least `len_bytes` bytes for UTF-16 header text.
        unsafe {
            WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_LOCATION,
                PCWSTR::null(),
                Some(wide.as_mut_ptr().cast()),
                &mut buf_bytes,
                &mut idx2,
            )
            .map_err(|e| UpdateError::Network(format!("Failed reading redirect Location: {e}")))?;
        }
        let chars = (buf_bytes as usize) / 2;
        let slice = &wide[..chars.min(wide.len())];
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        Ok(String::from_utf16_lossy(&slice[..end]))
    }

    fn open_allowlisted_response(
        session: &WinHttpHandle,
        initial_url: &str,
        accept_header: &str,
    ) -> Result<(WinHttpHandle, WinHttpHandle), UpdateError> {
        let mut current_url = initial_url.to_string();
        let verb_w = to_wide_nul("GET");
        let headers_w = to_wide_no_nul(&format!(
            "Accept: {accept_header}\r\nX-GitHub-Api-Version: 2022-11-28\r\n"
        ));

        for _hop in 0..=MAX_REDIRECTS {
            let parsed = validate_release_url(&current_url)?;
            let host_w = to_wide_nul(&parsed.host);
            let path_w = to_wide_nul(&parsed.path_and_query);

            // SAFETY: `session.0` is live; `host_w` is NUL-terminated UTF-16.
            let conn_raw =
                unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), HTTPS_PORT, 0) };
            let conn = WinHttpHandle::new(conn_raw).ok_or_else(|| {
                UpdateError::Network(format!("Failed to connect to {}", parsed.host))
            })?;

            // SAFETY: `conn.0` is live; verb/path are NUL-terminated UTF-16; strict HTTPS flag set.
            let req_raw = unsafe {
                WinHttpOpenRequest(
                    conn.0,
                    PCWSTR(verb_w.as_ptr()),
                    PCWSTR(path_w.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    core::ptr::null(),
                    WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
                )
            };
            let req = WinHttpHandle::new(req_raw).ok_or_else(|| {
                UpdateError::Network(format!("Failed to open HTTPS request to {}", parsed.host))
            })?;

            // Disable automatic redirects so every redirect hop passes `validate_release_url`,
            // and enforce SSL certificate revocation checks. Never set any SECURITY_FLAG_IGNORE_*.
            // SAFETY: `req.0` is a valid WinHTTP request handle.
            unsafe {
                WinHttpSetOption(
                    Some(req.0.cast_const()),
                    WINHTTP_OPTION_DISABLE_FEATURE,
                    Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()),
                )
                .map_err(|e| {
                    UpdateError::VerificationBlocked(format!(
                        "Failed to disable automatic WinHTTP redirects: {e}"
                    ))
                })?;

                let _ = WinHttpSetOption(
                    Some(req.0.cast_const()),
                    WINHTTP_OPTION_ENABLE_FEATURE,
                    Some(&WINHTTP_ENABLE_SSL_REVOCATION.to_ne_bytes()),
                );

                WinHttpSendRequest(req.0, Some(&headers_w), None, 0, 0, 0).map_err(|e| {
                    UpdateError::Network(format!("HTTPS request to {} failed: {e}", parsed.host))
                })?;
                WinHttpReceiveResponse(req.0, core::ptr::null_mut()).map_err(|e| {
                    UpdateError::Network(format!("HTTPS response from {} failed: {e}", parsed.host))
                })?;
            }

            let status = query_status_code(req.0)?;
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                current_url = query_location_header(req.0)?;
                continue;
            }
            if status != 200 {
                return Err(UpdateError::Network(format!(
                    "GitHub returned HTTP {status} for {}",
                    parsed.host
                )));
            }
            return Ok((conn, req));
        }

        Err(UpdateError::VerificationBlocked(
            "Update blocked: too many HTTP redirects.".to_string(),
        ))
    }

    pub fn fetch_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, UpdateError> {
        let session = open_hardened_session()?;
        let (_conn, req) =
            open_allowlisted_response(&session, url, "application/vnd.github+json, */*")?;

        let mut out = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            let mut read_len: u32 = 0;
            // SAFETY: `req.0` is live after WinHttpReceiveResponse; `chunk` is valid for `chunk.len()` bytes.
            unsafe {
                WinHttpReadData(
                    req.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut read_len,
                )
                .map_err(|e| UpdateError::Network(format!("Failed reading HTTPS response: {e}")))?;
            }
            if read_len == 0 {
                break;
            }
            let n = read_len as usize;
            if out.len().saturating_add(n) > max_bytes {
                return Err(UpdateError::VerificationBlocked(format!(
                    "Update blocked: response exceeded maximum allowed size ({max_bytes} bytes)."
                )));
            }
            out.extend_from_slice(&chunk[..n]);
        }
        Ok(out)
    }

    pub fn stream_download_verified(
        url: &str,
        dest_path: &Path,
        expected_size: u64,
        expected_sha256: &str,
        cancel: &AtomicBool,
        on_progress: &mut impl FnMut(DownloadProgress),
    ) -> Result<(), UpdateError> {
        let session = open_hardened_session()?;
        let (_conn, req) = open_allowlisted_response(&session, url, "application/octet-stream")?;

        // Refuse pre-existing files or symlinks via exclusive `create_new(true)`.
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest_path)
            .map_err(|e| {
                UpdateError::Io(format!(
                    "Failed to create exclusive staging file {}: {e}",
                    dest_path.display()
                ))
            })?;

        let mut hasher = Sha256::new();
        let mut chunk = vec![0u8; 64 * 1024];
        let mut downloaded = 0u64;
        on_progress(DownloadProgress {
            downloaded_bytes: 0,
            total_bytes: expected_size,
        });

        loop {
            if cancel.load(AtomicOrdering::Acquire) {
                return Err(UpdateError::Cancelled);
            }
            let mut read_len: u32 = 0;
            // SAFETY: `req.0` is live; `chunk` buffer is valid for `chunk.len()` bytes.
            unsafe {
                WinHttpReadData(
                    req.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut read_len,
                )
                .map_err(|e| UpdateError::Network(format!("Download interrupted: {e}")))?;
            }
            if read_len == 0 {
                break;
            }
            let n = read_len as usize;
            downloaded = downloaded.saturating_add(n as u64);
            if downloaded > expected_size || downloaded > MAX_RELEASE_BINARY_BYTES {
                return Err(UpdateError::VerificationBlocked(
                    "Update blocked: downloaded binary exceeded signed manifest byte size."
                        .to_string(),
                ));
            }
            hasher.update(&chunk[..n]);
            file.write_all(&chunk[..n])
                .map_err(|e| UpdateError::Io(format!("Failed writing update staging file: {e}")))?;
            on_progress(DownloadProgress {
                downloaded_bytes: downloaded,
                total_bytes: expected_size,
            });
        }

        file.sync_all()
            .map_err(|e| UpdateError::Io(format!("Failed flushing update staging file: {e}")))?;
        drop(file);

        if downloaded != expected_size {
            return Err(UpdateError::VerificationBlocked(format!(
                "Update blocked: downloaded size ({downloaded} B) != signed manifest ({expected_size} B)."
            )));
        }

        let actual_hex = encode_hex_lower(&hasher.finalize());
        if !constant_time_eq(actual_hex.as_bytes(), expected_sha256.as_bytes()) {
            return Err(UpdateError::VerificationBlocked(
                "Update blocked: SHA-256 checksum does not match signed release manifest."
                    .to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod transport {
    use super::*;

    pub fn fetch_bytes(_url: &str, _max_bytes: usize) -> Result<Vec<u8>, UpdateError> {
        Err(UpdateError::Network(
            "In-app WinHTTP updater is only available on Windows.".to_string(),
        ))
    }

    pub fn stream_download_verified(
        _url: &str,
        _dest_path: &Path,
        _expected_size: u64,
        _expected_sha256: &str,
        _cancel: &AtomicBool,
        _on_progress: &mut impl FnMut(DownloadProgress),
    ) -> Result<(), UpdateError> {
        Err(UpdateError::Network(
            "In-app WinHTTP updater is only available on Windows.".to_string(),
        ))
    }
}

// =============================================================================
// Platform-Specific Zero-TOCTOU Locking & Atomic Self-Swap
// =============================================================================

#[cfg(target_os = "windows")]
mod platform_swap {
    use super::*;
    use crate::ipc::{self, WM_OP_QUIT};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::process::Command;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        FILE_SHARE_DELETE, FILE_SHARE_READ, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        MoveFileExW,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    use windows::core::PCWSTR;

    pub fn open_read_deny_write(path: &Path) -> Result<File, UpdateError> {
        OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
            .open(path)
            .map_err(|e| {
                UpdateError::Io(format!(
                    "Failed to lock staged binary {} for verification: {e}",
                    path.display()
                ))
            })
    }

    pub fn spawn_verified_updater(
        profile: &RuntimeProfile,
        staged_path: &Path,
        cleanup_dir: Option<&Path>,
        reopen_settings: bool,
    ) -> Result<(), UpdateError> {
        let my_pid = std::process::id().to_string();
        match profile.mode {
            AppMode::Installed => {
                let mut cmd = Command::new(staged_path);
                cmd.arg("--update")
                    .arg("--quiet")
                    .arg("--install-dir")
                    .arg(&profile.install_dir)
                    .arg("--data-dir")
                    .arg(&profile.data_dir)
                    .arg("--wait-pid")
                    .arg(&my_pid);
                if reopen_settings {
                    cmd.arg("--reopen-settings");
                }
                if let Some(dir) = cleanup_dir {
                    cmd.arg("--cleanup-staging").arg(dir);
                }
                cmd.spawn().map_err(|e| {
                    UpdateError::Io(format!(
                        "Failed to launch verified OLEDProtect updater: {e}"
                    ))
                })?;
                Ok(())
            }
            AppMode::Portable => {
                let current_exe = std::env::current_exe().map_err(|e| {
                    UpdateError::Io(format!("Failed to resolve current executable path: {e}"))
                })?;
                let mut cmd = Command::new(staged_path);
                cmd.arg("--apply-portable-update")
                    .arg("--target")
                    .arg(&current_exe)
                    .arg("--wait-pid")
                    .arg(&my_pid);
                if reopen_settings {
                    cmd.arg("--reopen-settings");
                }
                cmd.spawn().map_err(|e| {
                    UpdateError::Io(format!("Failed to launch verified Portable updater: {e}"))
                })?;
                Ok(())
            }
        }
    }

    pub fn wait_pid_exit(pid: u32, timeout_ms: u32) {
        if pid == 0 {
            return;
        }
        // SAFETY: `OpenProcess(PROCESS_SYNCHRONIZE)` opens a waitable handle; closed immediately after wait.
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                let _ = WaitForSingleObject(handle, timeout_ms);
                let _ = CloseHandle(handle);
            }
        }
    }

    fn move_file_replace(src: &Path, dst: &Path) -> Result<(), String> {
        let src_w: Vec<u16> = OsStr::new(src).encode_wide().chain(Some(0)).collect();
        let dst_w: Vec<u16> = OsStr::new(dst).encode_wide().chain(Some(0)).collect();
        // SAFETY: Both `src_w` and `dst_w` are NUL-terminated UTF-16 paths.
        unsafe {
            MoveFileExW(
                PCWSTR(src_w.as_ptr()),
                PCWSTR(dst_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
            .map_err(|e| {
                format!(
                    "MoveFileExW({} -> {}) failed: {e}",
                    src.display(),
                    dst.display()
                )
            })
        }
    }

    pub fn run_portable_swap(
        target_exe: &Path,
        wait_pid: u32,
        reopen_settings: bool,
    ) -> Result<(), String> {
        let self_exe = std::env::current_exe()
            .map_err(|e| format!("Cannot resolve updater executable path: {e}"))?;

        // Refuse symlink/junction targets.
        if fs::symlink_metadata(target_exe)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err("Refusing to overwrite symlink target in Portable update.".to_string());
        }

        // Ask any running Portable daemon to exit cleanly too, and wait for caller PID.
        let portable_profile = RuntimeProfile::resolve(AppMode::Portable, None, false);
        let _ = ipc::send_daemon_command(&portable_profile, WM_OP_QUIT, 0);
        wait_pid_exit(wait_pid, 15_000);

        let backup_old = PathBuf::from(format!("{}.old", target_exe.display()));
        let mut backed_up = false;

        // Retry briefly while Windows releases the old process image mapping.
        let mut last_err = String::new();
        for _ in 0..25 {
            if !target_exe.exists() {
                break;
            }
            match move_file_replace(target_exe, &backup_old) {
                Ok(()) => {
                    backed_up = true;
                    break;
                }
                Err(e) => {
                    last_err = e;
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
        }
        if target_exe.exists() && !backed_up {
            return Err(format!(
                "Could not replace running portable binary: {last_err}"
            ));
        }

        // Copy verified new executable into target path; rollback to `.old` on any failure.
        if let Err(copy_err) = fs::copy(&self_exe, target_exe) {
            if backed_up {
                let _ = move_file_replace(&backup_old, target_exe);
            }
            return Err(format!(
                "Failed writing updated portable binary: {copy_err}"
            ));
        }

        let work_dir = target_exe.parent().unwrap_or_else(|| Path::new("."));

        // Relaunch updated Portable daemon silently in the tray (and clean up `.tmp` / `.old`).
        let mut daemon_cmd = Command::new(target_exe);
        daemon_cmd
            .current_dir(work_dir)
            .arg("--background")
            .arg("--cleanup-old-portable")
            .arg(&self_exe);
        if backed_up {
            daemon_cmd.arg("--cleanup-old-portable").arg(&backup_old);
        }
        let _ = daemon_cmd.spawn();

        if reopen_settings {
            let _ = Command::new(target_exe)
                .current_dir(work_dir)
                .arg("--settings")
                .arg("--updated")
                .spawn();
        }
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod platform_swap {
    use super::*;

    pub fn open_read_deny_write(path: &Path) -> Result<File, UpdateError> {
        File::open(path).map_err(|e| UpdateError::Io(e.to_string()))
    }

    pub fn spawn_verified_updater(
        _profile: &RuntimeProfile,
        _staged_path: &Path,
        _cleanup_dir: Option<&Path>,
        _reopen_settings: bool,
    ) -> Result<(), UpdateError> {
        Err(UpdateError::Io(
            "Self-update process handoff is only supported on Windows.".to_string(),
        ))
    }

    pub fn wait_pid_exit(_pid: u32, _timeout_ms: u32) {}

    pub fn run_portable_swap(
        _target_exe: &Path,
        _wait_pid: u32,
        _reopen_settings: bool,
    ) -> Result<(), String> {
        Err("Portable self-swap is only supported on Windows.".to_string())
    }
}

// =============================================================================
// Unit Tests — Anti-MITM, Anti-Downgrade, Channel Confusion & Host Allowlist
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn test_seed() -> [u8; 32] {
        [
            0x42, 0x11, 0x99, 0xA4, 0x7C, 0x20, 0x55, 0xDE, 0x01, 0x88, 0x3F, 0x71, 0xC9, 0x62,
            0x4B, 0xE3, 0x17, 0x28, 0x39, 0x4A, 0x5B, 0x6C, 0x7D, 0x8E, 0x9F, 0xA0, 0xB1, 0xC2,
            0xD3, 0xE4, 0xF5, 0x06,
        ]
    }

    fn make_signed_fixture(
        version: &str,
        channel: UpdateChannel,
        seed: [u8; 32],
    ) -> (Vec<u8>, Vec<u8>, TrustedKeyRing) {
        let signing = SigningKey::from_bytes(&seed);
        let pub_bytes = signing.verifying_key().to_bytes();
        let ring = TrustedKeyRing::from_entries(&[(PRIMARY_KEY_ID, pub_bytes)]).unwrap();

        let manifest = ReleaseManifest {
            schema: MANIFEST_SCHEMA_VERSION,
            key_id: PRIMARY_KEY_ID.to_string(),
            repo: REPO_SLUG.to_string(),
            version: version.to_string(),
            channel,
            published_at: "2026-12-28T12:00:00Z".to_string(),
            notes: vec!["Smooth 30Hz Guarding".to_string()],
            assets: ReleaseAssets {
                setup: ReleaseAssetInfo {
                    filename: SETUP_ASSET_NAME.to_string(),
                    size: 12_000_000,
                    sha256: "a".repeat(64),
                },
                portable: ReleaseAssetInfo {
                    filename: PORTABLE_ASSET_NAME.to_string(),
                    size: 9_000_000,
                    sha256: "b".repeat(64),
                },
            },
        };
        let bytes = serde_json::to_vec(&manifest).unwrap();
        let sig_hex = encode_hex_lower(&signing.sign(&bytes).to_bytes());
        (bytes, sig_hex.into_bytes(), ring)
    }

    #[test]
    fn semver_ordering_handles_stable_and_prereleases() {
        let v052 = SemVer::parse("0.5.2").unwrap();
        let v053 = SemVer::parse("v0.5.3").unwrap();
        let v060_b1 = SemVer::parse("v0.6.0-beta.1").unwrap();
        let v060_b2 = SemVer::parse("v0.6.0-beta.2").unwrap();
        let v060_rc1 = SemVer::parse("v0.6.0-rc.1").unwrap();
        let v060 = SemVer::parse("v0.6.0").unwrap();

        assert!(v052 < v053);
        assert!(v053 < v060_b1);
        assert!(v060_b1 < v060_b2);
        assert!(v060_b2 < v060_rc1);
        assert!(v060_rc1 < v060);
        assert!(v060_b1.is_prerelease());
        assert!(!v060.is_prerelease());
    }

    #[test]
    fn host_allowlist_blocks_http_untrusted_hosts_and_userinfo() {
        assert!(
            validate_release_url("https://api.github.com/repos/krazyideas404/OLEDProtect/releases")
                .is_ok()
        );
        assert!(
            validate_release_url(
                "https://objects.githubusercontent.com/github-production-release-asset/123"
            )
            .is_ok()
        );
        assert!(validate_release_url("http://github.com/krazyideas404/OLEDProtect").is_err());
        assert!(
            validate_release_url("https://evil-mirror.example.com/OLEDProtect-Setup.exe").is_err()
        );
        assert!(validate_release_url("https://github.com@evil.com/payload.exe").is_err());
        assert!(validate_release_url("https://github.com:8443/payload.exe").is_err());
    }

    #[test]
    fn valid_ed25519_signed_stable_manifest_passes_verification() {
        let (manifest_bytes, sig_bytes, ring) =
            make_signed_fixture("0.5.3", UpdateChannel::Stable, test_seed());
        let cur = SemVer::parse("0.5.2").unwrap();
        let url = "https://github.com/krazyideas404/OLEDProtect/releases/download/v0.5.3/OLEDProtect-Setup.exe".to_string();

        let res = verify_signed_manifest(
            &manifest_bytes,
            &sig_bytes,
            &ring,
            &cur,
            UpdateChannel::Stable,
            AppMode::Installed,
            url,
        )
        .unwrap();

        match res {
            UpdateCheckOutcome::UpdateAvailable(rel) => {
                assert_eq!(rel.version_tag, "v0.5.3");
                assert_eq!(rel.asset.filename, SETUP_ASSET_NAME);
                assert_eq!(rel.channel, UpdateChannel::Stable);
            }
            UpdateCheckOutcome::UpToDate => panic!("expected update available"),
        }
    }

    #[test]
    fn mitm_tampered_manifest_or_wrong_key_is_hard_blocked() {
        let (mut manifest_bytes, sig_bytes, ring) =
            make_signed_fixture("0.5.3", UpdateChannel::Stable, test_seed());
        let cur = SemVer::parse("0.5.2").unwrap();
        let url = "https://github.com/krazyideas404/OLEDProtect/releases/download/v0.5.3/OLEDProtect-Setup.exe".to_string();

        // Simulate MITM replacing one byte of SHA-256 inside the JSON after signing.
        let pos = manifest_bytes
            .windows(6)
            .position(|w| w == b"aaaaaa")
            .unwrap();
        manifest_bytes[pos] = b'f';

        let err = verify_signed_manifest(
            &manifest_bytes,
            &sig_bytes,
            &ring,
            &cur,
            UpdateChannel::Stable,
            AppMode::Installed,
            url.clone(),
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::VerificationBlocked(_)));

        // Simulate attacker signing with their own rogue keypair.
        let mut rogue_seed = test_seed();
        rogue_seed[0] ^= 0xFF;
        let (rogue_bytes, rogue_sig, _) =
            make_signed_fixture("0.9.9", UpdateChannel::Stable, rogue_seed);
        let err2 = verify_signed_manifest(
            &rogue_bytes,
            &rogue_sig,
            &ring,
            &cur,
            UpdateChannel::Stable,
            AppMode::Installed,
            url,
        )
        .unwrap_err();
        assert!(matches!(err2, UpdateError::VerificationBlocked(_)));
    }

    #[test]
    fn downgrade_replay_and_channel_confusion_are_blocked() {
        let (old_manifest, old_sig, ring) =
            make_signed_fixture("0.5.1", UpdateChannel::Stable, test_seed());
        let cur = SemVer::parse("0.5.2").unwrap();
        let url = "https://github.com/krazyideas404/OLEDProtect/releases/download/v0.5.1/OLEDProtect-Setup.exe".to_string();

        // Replaying an older legitimately signed manifest MUST NOT trigger an update.
        let res = verify_signed_manifest(
            &old_manifest,
            &old_sig,
            &ring,
            &cur,
            UpdateChannel::Stable,
            AppMode::Installed,
            url,
        )
        .unwrap();
        assert_eq!(res, UpdateCheckOutcome::UpToDate);

        // Serving a legitimately signed Beta manifest to a Stable user MUST be hard-blocked.
        let (beta_manifest, beta_sig, beta_ring) =
            make_signed_fixture("0.6.0-beta.1", UpdateChannel::Beta, test_seed());
        let beta_url = "https://github.com/krazyideas404/OLEDProtect/releases/download/v0.6.0-beta.1/OLEDProtect-Setup.exe".to_string();
        let err = verify_signed_manifest(
            &beta_manifest,
            &beta_sig,
            &beta_ring,
            &cur,
            UpdateChannel::Stable,
            AppMode::Installed,
            beta_url.clone(),
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::VerificationBlocked(_)));

        // The same signed Beta manifest IS accepted on Beta channel.
        let ok = verify_signed_manifest(
            &beta_manifest,
            &beta_sig,
            &beta_ring,
            &cur,
            UpdateChannel::Beta,
            AppMode::Installed,
            beta_url,
        )
        .unwrap();
        assert!(matches!(ok, UpdateCheckOutcome::UpdateAvailable(_)));
    }

    #[test]
    fn empty_key_ring_fails_closed() {
        let (manifest_bytes, sig_bytes, _) =
            make_signed_fixture("0.5.3", UpdateChannel::Stable, test_seed());
        let empty = TrustedKeyRing::from_entries(&[]).unwrap();
        let cur = SemVer::parse("0.5.2").unwrap();
        let url = "https://github.com/krazyideas404/OLEDProtect/releases/download/v0.5.3/OLEDProtect-Setup.exe".to_string();

        let err = verify_signed_manifest(
            &manifest_bytes,
            &sig_bytes,
            &empty,
            &cur,
            UpdateChannel::Stable,
            AppMode::Installed,
            url,
        )
        .unwrap_err();
        assert!(matches!(err, UpdateError::VerificationBlocked(_)));
    }
}
