// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// OLEDProtect Core — Zero-GPUI pure Rust + Win32/COM library powering the 0 MB GPU VRAM tray
// daemon, lock-free shared-memory IPC, protection engine, lazy debug logger, and native installer.

pub mod config;
pub mod engine;
pub mod installer;
pub mod ipc;
pub mod logger;
pub mod platform;
pub mod profile;
pub mod tray;
pub mod updater;
