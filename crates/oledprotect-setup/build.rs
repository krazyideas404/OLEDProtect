// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Embeds release OLEDProtect.exe payload when OLEDPROTECT_PAYLOAD_EXE is set, falling back cleanly
// to an empty stub so fresh-checkout `cargo test` and `cargo clippy --all-targets` always pass.

use std::fs;
use std::path::PathBuf;

mod win_icon_res {
    include!("../../assets/win_icon_res.rs");
}

fn main() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    win_icon_res::embed_windows_icon(&manifest_dir.join("../../assets/oledprotect.ico"));

    println!("cargo:rerun-if-env-changed=OLEDPROTECT_PAYLOAD_EXE");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        println!("cargo:rustc-link-lib=delayimp");
        for dll in [
            "d3d11.dll",
            "dxgi.dll",
            "dcomp.dll",
            "d2d1.dll",
            "dwrite.dll",
        ] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}");
        }
        println!("cargo:rustc-link-arg=/IGNORE:4199");
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set"));
    let dest = out_dir.join("embedded_payload.rs");

    let payload_path = std::env::var("OLEDPROTECT_PAYLOAD_EXE")
        .ok()
        .map(PathBuf::from)
        .filter(|p| p.is_file() && fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false));

    let generated = if let Some(path) = payload_path {
        let canonical = path.canonicalize().unwrap_or(path);
        let display = canonical.to_string_lossy().to_string();
        println!("cargo:rerun-if-changed={display}");
        format!(
            "pub const HAS_EMBEDDED_PAYLOAD: bool = true;\npub const EMBEDDED_APP_EXE: &[u8] = include_bytes!({display:?});\n"
        )
    } else {
        "pub const HAS_EMBEDDED_PAYLOAD: bool = false;\npub const EMBEDDED_APP_EXE: &[u8] = &[];\n"
            .to_string()
    };

    fs::write(&dest, generated).expect("failed to write embedded_payload.rs");
}
