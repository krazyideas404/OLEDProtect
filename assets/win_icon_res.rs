// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Pure-Rust zero-dependency Win32 `.res` icon resource generator for Windows MSVC builds.
// Converts `assets/oledprotect.ico` into a standard Win32 binary `.res` containing `RT_ICON`
// images and `RT_GROUP_ICON` (ID 1) so Windows File Explorer, taskbar, and Alt+Tab display
// the OLEDProtect logo icon without requiring `rc.exe` or external build crates.

use std::fs;
use std::path::{Path, PathBuf};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const MEM_FLAGS: u16 = 0x1030; // MOVEABLE | PURE | DISCARDABLE
const LANG_EN_US: u16 = 0x0409;

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn pad4(buf: &mut Vec<u8>) {
    let rem = buf.len() & 3;
    if rem != 0 {
        buf.resize(buf.len() + (4 - rem), 0);
    }
}

fn write_res_record(buf: &mut Vec<u8>, type_id: u16, res_id: u16, data: &[u8]) {
    pad4(buf);
    push_u32(buf, data.len() as u32); // DataSize
    push_u32(buf, 32); // HeaderSize (numeric type + numeric name = 32 bytes)
    push_u16(buf, 0xFFFF);
    push_u16(buf, type_id);
    push_u16(buf, 0xFFFF);
    push_u16(buf, res_id);
    push_u32(buf, 0); // DataVersion
    push_u16(buf, MEM_FLAGS);
    push_u16(buf, LANG_EN_US);
    push_u32(buf, 0); // Version
    push_u32(buf, 0); // Characteristics
    buf.extend_from_slice(data);
    pad4(buf);
}

/// Compiles `ico_path` into `<OUT_DIR>/oledprotect_icon.res` and emits linker directives for MSVC.
pub fn embed_windows_icon(ico_path: &Path) {
    println!("cargo:rerun-if-changed={}", ico_path.display());

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let ico = fs::read(ico_path).expect("failed to read assets/oledprotect.ico");
    assert!(ico.len() >= 6, "invalid .ico header");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(count > 0 && ico.len() >= 6 + count * 16, "truncated .ico directory");

    let mut res = Vec::with_capacity(ico.len() + 512);
    // 32-byte empty Win32 .res file signature header
    push_u32(&mut res, 0);
    push_u32(&mut res, 32);
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0);
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0);
    push_u32(&mut res, 0);
    push_u16(&mut res, 0);
    push_u16(&mut res, 0);
    push_u32(&mut res, 0);
    push_u32(&mut res, 0);

    // Build RT_GROUP_ICON payload alongside individual RT_ICON resources
    let mut grp = Vec::with_capacity(6 + count * 14);
    push_u16(&mut grp, 0); // idReserved
    push_u16(&mut grp, 1); // idType (1 = icon)
    push_u16(&mut grp, count as u16);

    for i in 0..count {
        let base = 6 + i * 16;
        let width = ico[base];
        let height = ico[base + 1];
        let color_count = ico[base + 2];
        let reserved = ico[base + 3];
        let planes = u16::from_le_bytes([ico[base + 4], ico[base + 5]]);
        let bit_count = u16::from_le_bytes([ico[base + 6], ico[base + 7]]);
        let bytes_in_res = u32::from_le_bytes([
            ico[base + 8],
            ico[base + 9],
            ico[base + 10],
            ico[base + 11],
        ]) as usize;
        let img_offset = u32::from_le_bytes([
            ico[base + 12],
            ico[base + 13],
            ico[base + 14],
            ico[base + 15],
        ]) as usize;

        assert!(
            img_offset.saturating_add(bytes_in_res) <= ico.len(),
            "icon entry {i} out of bounds"
        );
        let img_data = &ico[img_offset..img_offset + bytes_in_res];
        let icon_id = (i + 1) as u16;
        write_res_record(&mut res, RT_ICON, icon_id, img_data);

        // 14-byte GRPICONDIRENTRY
        grp.push(width);
        grp.push(height);
        grp.push(color_count);
        grp.push(reserved);
        push_u16(&mut grp, planes.max(1));
        push_u16(&mut grp, if bit_count == 0 { 32 } else { bit_count });
        push_u32(&mut grp, bytes_in_res as u32);
        push_u16(&mut grp, icon_id);
    }

    write_res_record(&mut res, RT_GROUP_ICON, 1, &grp);

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_path = out_dir.join("oledprotect_icon.res");
    fs::write(&res_path, &res).expect("failed to write oledprotect_icon.res");
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}
