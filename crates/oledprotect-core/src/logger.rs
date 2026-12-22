// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Strict zero-log-by-default diagnostic logger for OLEDProtect.
// Dual-gated (CLI `--debug` OR explicit `cfg.log_enabled == true`): when inactive, short-circuits
// immediately before allocating timestamps, touching the filesystem, or spawning the writer thread.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::time::{SystemTime, UNIX_EPOCH};

const LOG_CHANNEL_CAP: usize = 256;

struct LogRecord {
    path: PathBuf,
    max_kb: u32,
    line: String,
}

static LOG_SENDER: OnceLock<SyncSender<LogRecord>> = OnceLock::new();
static DROPPED_LOG_COUNT: AtomicU64 = AtomicU64::new(0);

/// Dual gate: logging is active strictly when `--debug` CLI was passed OR user opted into Debug Mode.
#[inline]
pub fn is_logging_active(debug_cli: bool, cfg_log_enabled: bool) -> bool {
    debug_cli || cfg_log_enabled
}

pub fn dropped_log_count() -> u64 {
    DROPPED_LOG_COUNT.load(Ordering::Relaxed)
}

fn ensure_writer() -> &'static SyncSender<LogRecord> {
    LOG_SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<LogRecord>(LOG_CHANNEL_CAP);
        let _ = std::thread::Builder::new()
            .name("oledprotect-debug-logger".to_string())
            .spawn(move || {
                while let Ok(rec) = rx.recv() {
                    write_log_line_sync(&rec.path, rec.max_kb, &rec.line);
                }
            });
        tx
    })
}

/// Non-blocking dual-gated debug logger. Does ZERO allocations, ZERO syscalls, and spawns ZERO
/// threads when both `debug_cli` and `cfg_log_enabled` are false.
pub fn log_debug(
    debug_cli: bool,
    cfg_log_enabled: bool,
    log_path: &Path,
    max_kb: u32,
    message: &str,
) {
    if !is_logging_active(debug_cli, cfg_log_enabled) {
        return;
    }
    let line = format!("[{}] {}\r\n", format_utc_timestamp(), message);
    let rec = LogRecord {
        path: log_path.to_path_buf(),
        max_kb: max_kb.clamp(32, 16_384),
        line,
    };
    match ensure_writer().try_send(rec) {
        Ok(()) => {}
        Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
            DROPPED_LOG_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Synchronous dual-gated write helper used by unit tests to verify rotation deterministically.
fn write_log_line_sync(log_path: &Path, max_kb: u32, line: &str) {
    if let Some(parent) = log_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(log_path)
        && meta.len() > u64::from(max_kb.max(32)) * 1024
    {
        let old = PathBuf::from(format!("{}.old", log_path.display()));
        let _ = fs::remove_file(&old);
        let _ = fs::rename(log_path, &old);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = f.write_all(line.as_bytes());
    }
}

fn format_utc_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let sod = secs % 86_400;
    let h = sod / 3600;
    let m = (sod % 3600) / 60;
    let s = sod % 60;
    let (y, mo, d) = civil_from_days(days);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::now_unix_ms;
    use std::time::Duration;

    #[test]
    fn zero_log_creates_no_dir_or_file_when_inactive() {
        let dir = std::env::temp_dir().join(format!(
            "oledprotect_zerolog_test_{}_{}",
            std::process::id(),
            now_unix_ms()
        ));
        let log_file = dir.join("oledprotect-debug.log");
        log_debug(false, false, &log_file, 512, "must never be written");
        assert!(!dir.exists(), "zero-log mode must not create log directory");
        assert!(!log_file.exists(), "zero-log mode must not create log file");
    }

    #[test]
    fn debug_cli_enables_bounded_rotating_log() {
        let dir = std::env::temp_dir().join(format!(
            "oledprotect_debuglog_test_{}_{}",
            std::process::id(),
            now_unix_ms()
        ));
        let log_file = dir.join("oledprotect-debug.log");
        log_debug(true, false, &log_file, 32, "hello debug mode");

        let start = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(2) && !log_file.exists() {
            std::thread::sleep(Duration::from_millis(15));
        }
        let body = fs::read_to_string(&log_file).expect("debug log should exist");
        assert!(body.contains("hello debug mode"));

        // Verify rotation helper past 32 KB threshold
        let big = "X".repeat(35 * 1024);
        write_log_line_sync(&log_file, 32, &big);
        write_log_line_sync(&log_file, 32, "post-rotate\r\n");
        let old = PathBuf::from(format!("{}.old", log_file.display()));
        assert!(old.exists(), "rotated .old file should be created");
        let _ = fs::remove_dir_all(&dir);
    }
}
