// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Delay-load GPU/DirectX DLLs on Windows MSVC so OLEDProtect-Portable.exe tray daemon mode never
// maps d3d11.dll/dxgi.dll/dcomp.dll (strict 0.0 MB GPU VRAM invariant).

mod win_icon_res {
    include!("../../assets/win_icon_res.rs");
}

fn main() {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    win_icon_res::embed_windows_icon(&manifest_dir.join("../../assets/oledprotect.ico"));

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
}
