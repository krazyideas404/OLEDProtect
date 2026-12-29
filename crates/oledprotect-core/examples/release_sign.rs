// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure-Rust offline Ed25519 release signing & self-verification helper for OLEDProtect CI and
// maintainers. Not shipped in any release executable.
//
// Usage:
//   cargo run -p oledprotect-core --example release_sign -- pubkey
//   cargo run -p oledprotect-core --example release_sign -- sign \
//       --version 0.5.3 --channel stable --setup dist/OLEDProtect-Setup.exe \
//       --portable dist/OLEDProtect-Portable.exe --out-dir dist [--note "..."]
//   (Reads 64-char hex Ed25519 private seed from OLEDPROTECT_RELEASE_SIGNING_KEY env var.)

use oledprotect_core::config::UpdateChannel;
use oledprotect_core::profile::AppMode;
use oledprotect_core::updater::{
    MANIFEST_ASSET_NAME, MANIFEST_SCHEMA_VERSION, MANIFEST_SIG_ASSET_NAME, PORTABLE_ASSET_NAME,
    PRIMARY_KEY_ID, REPO_SLUG, ReleaseAssetInfo, ReleaseAssets, ReleaseManifest, SETUP_ASSET_NAME,
    SemVer, TrustedKeyRing, UpdateCheckOutcome, decode_hex_fixed, pubkey_hex_from_seed_hex,
    sha256_file, sign_manifest_bytes, verify_signed_manifest,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn flag_val(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn flag_vals(args: &[String], name: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == name)
        .map(|w| w[1].clone())
        .collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("Usage: release_sign <pubkey|sign> [options]");
        return ExitCode::FAILURE;
    };

    match cmd {
        "pubkey" => {
            let Ok(seed_hex) = std::env::var("OLEDPROTECT_RELEASE_SIGNING_KEY") else {
                eprintln!("Missing OLEDPROTECT_RELEASE_SIGNING_KEY environment variable.");
                return ExitCode::FAILURE;
            };
            match pubkey_hex_from_seed_hex(&seed_hex) {
                Ok(pk) => {
                    println!("{pk}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Invalid signing key seed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "sign" => match run_sign(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("release_sign error: {e}");
                ExitCode::FAILURE
            }
        },
        other => {
            eprintln!("Unknown subcommand '{other}'. Expected 'pubkey' or 'sign'.");
            ExitCode::FAILURE
        }
    }
}

fn run_sign(args: &[String]) -> Result<(), String> {
    let seed_hex = std::env::var("OLEDPROTECT_RELEASE_SIGNING_KEY")
        .map_err(|_| "Missing OLEDPROTECT_RELEASE_SIGNING_KEY environment variable.".to_string())?;
    let pubkey_hex = pubkey_hex_from_seed_hex(&seed_hex)?;
    let pubkey_bytes = decode_hex_fixed::<32>(&pubkey_hex)?;

    let version_raw = flag_val(args, "--version").ok_or("Missing --version")?;
    let parsed_ver = SemVer::parse(&version_raw)?;
    let channel_raw = flag_val(args, "--channel").unwrap_or_else(|| {
        if parsed_ver.is_prerelease() {
            "beta".to_string()
        } else {
            "stable".to_string()
        }
    });
    let channel = match channel_raw.as_str() {
        "stable" => UpdateChannel::Stable,
        "beta" => UpdateChannel::Beta,
        other => {
            return Err(format!(
                "Invalid --channel '{other}' (expected stable or beta)"
            ));
        }
    };
    if channel == UpdateChannel::Stable && parsed_ver.is_prerelease() {
        return Err("Pre-release SemVer cannot be signed on the stable channel.".to_string());
    }

    let setup_path = PathBuf::from(flag_val(args, "--setup").ok_or("Missing --setup")?);
    let portable_path = PathBuf::from(flag_val(args, "--portable").ok_or("Missing --portable")?);
    let out_dir = PathBuf::from(flag_val(args, "--out-dir").unwrap_or_else(|| "dist".to_string()));
    let published_at =
        flag_val(args, "--published-at").unwrap_or_else(|| "2026-01-01T00:00:00Z".to_string());
    let key_id = flag_val(args, "--key-id").unwrap_or_else(|| PRIMARY_KEY_ID.to_string());
    let mut notes = flag_vals(args, "--note");
    if notes.is_empty() {
        notes.push(format!(
            "OLEDProtect v{parsed_ver} ({} release)",
            channel.label()
        ));
    }

    let (setup_size, setup_sha256) = sha256_file(&setup_path)?;
    let (portable_size, portable_sha256) = sha256_file(&portable_path)?;

    let manifest = ReleaseManifest {
        schema: MANIFEST_SCHEMA_VERSION,
        key_id: key_id.clone(),
        repo: REPO_SLUG.to_string(),
        version: parsed_ver.to_string(),
        channel,
        published_at,
        notes,
        assets: ReleaseAssets {
            setup: ReleaseAssetInfo {
                filename: SETUP_ASSET_NAME.to_string(),
                size: setup_size,
                sha256: setup_sha256,
            },
            portable: ReleaseAssetInfo {
                filename: PORTABLE_ASSET_NAME.to_string(),
                size: portable_size,
                sha256: portable_sha256,
            },
        },
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| format!("Failed serializing manifest JSON: {e}"))?;
    let sig_hex = sign_manifest_bytes(&manifest_bytes, &seed_hex)?;

    // Self-verify immediately using the exact production verification path before writing outputs.
    let ring = TrustedKeyRing::from_entries(&[(&key_id, pubkey_bytes)])?;
    let zero_ver = SemVer::parse("0.0.0")?;
    let test_url = format!(
        "https://github.com/{REPO_SLUG}/releases/download/v{parsed_ver}/{SETUP_ASSET_NAME}"
    );
    let check = verify_signed_manifest(
        &manifest_bytes,
        sig_hex.as_bytes(),
        &ring,
        &zero_ver,
        channel,
        AppMode::Installed,
        test_url,
    )
    .map_err(|e| format!("Self-verification failed: {e}"))?;
    if !matches!(check, UpdateCheckOutcome::UpdateAvailable(_)) {
        return Err("Self-verification did not produce UpdateAvailable.".to_string());
    }

    // Also verify against the compiled-in key ring if OLEDPROTECT_RELEASE_PUBKEY_HEX was set.
    let compiled = TrustedKeyRing::compiled();
    if !compiled.is_empty() && compiled.get(&key_id).is_none() {
        return Err(format!(
            "Compiled key ring does not contain signing key id '{key_id}'."
        ));
    }

    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Failed creating output dir {}: {e}", out_dir.display()))?;
    let manifest_out = Path::new(&out_dir).join(MANIFEST_ASSET_NAME);
    let sig_out = Path::new(&out_dir).join(MANIFEST_SIG_ASSET_NAME);
    fs::write(&manifest_out, &manifest_bytes)
        .map_err(|e| format!("Failed writing {}: {e}", manifest_out.display()))?;
    fs::write(&sig_out, format!("{sig_hex}\n"))
        .map_err(|e| format!("Failed writing {}: {e}", sig_out.display()))?;

    println!(
        "Signed & self-verified v{parsed_ver} ({}) -> {} + {}",
        channel.as_str(),
        manifest_out.display(),
        sig_out.display()
    );
    Ok(())
}
