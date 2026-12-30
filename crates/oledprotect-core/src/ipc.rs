// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Zero-disk-I/O lock-free Seqlock Named Shared Memory IPC + Win32 PostMessageW command bridge
// between the 0 MB GPU VRAM tray daemon and the on-demand GPUI Settings window.

use crate::profile::RuntimeProfile;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering, fence};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SHM_MAGIC: u32 = 0x4F50_534D; // "OPSM"
pub const SHM_VERSION: u32 = 1;
pub const STATUS_CAP: usize = 128;
pub const AUDIO_SUMMARY_CAP: usize = 256;
pub const PAYLOAD_BYTES: usize = 464;
pub const PAYLOAD_WORDS: usize = PAYLOAD_BYTES / 8;

pub const WM_OP_PAUSE_HOURS: u32 = 0x8001; // WM_APP + 1 (wparam = hours 1..=24)
pub const WM_OP_RESUME: u32 = 0x8002; // WM_APP + 2
pub const WM_OP_MINIMIZE_NOW: u32 = 0x8003; // WM_APP + 3
pub const WM_OP_RELOAD_CONFIG: u32 = 0x8004; // WM_APP + 4
pub const WM_OP_QUIT: u32 = 0x8005; // WM_APP + 5 (graceful stop from Setup/Uninstall)
pub const WM_OP_STARTUP_STATE: u32 = 0x8006; // WM_APP + 6 (async Task Scheduler result)
pub const WM_OP_STATE_CHANGED: u32 = 0x8007; // WM_APP + 7 (engine -> tray UI sync)
pub const WM_OP_TASKBAR_STATE: u32 = 0x8008; // WM_APP + 8 (async taskbar worker result)
pub const WM_OP_FOCUS_SETTINGS: u32 = 0x8009; // WM_APP + 9 (non-blocking focus signal)
pub const WM_OP_SYNC_STATE: u32 = 0x800A; // WM_APP + 10 (on-demand SHM refresh for Settings)

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RuntimeState {
    pub daemon_pid: u32,
    pub is_manual_paused: bool,
    pub audio_degraded: bool,
    pub is_exempt_active: bool,
    pub taskbar_auto_hide: bool,
    pub paused_until_unix_secs: Option<u64>,
    pub idle_secs: f64,
    pub os_idle_secs: f64,
    pub filtered_phantom_count: u64,
    pub last_sweep_unix_secs: Option<u64>,
    pub last_sweep_count: usize,
    pub updated_unix_ms: u64,
    pub action_epoch: u64,
    pub status_text: String,
    /// Newline-separated `"proc_name\tpeak"` entries published by daemon so Settings does not
    /// duplicate WASAPI polling while connected.
    pub active_audio_summary: String,
}

#[repr(C, align(8))]
pub struct SharedMemoryRegion {
    pub magic: AtomicU32,
    pub version: AtomicU32,
    pub seq: AtomicU64,
    pub payload: [AtomicU64; PAYLOAD_WORDS],
}

const _: () = assert!(core::mem::size_of::<SharedMemoryRegion>() == 480);

#[repr(C)]
#[derive(Clone, Copy)]
struct SharedPayload {
    daemon_pid: u32,
    is_manual_paused: u8,
    audio_degraded: u8,
    is_exempt_active: u8,
    taskbar_auto_hide: u8,
    paused_until_unix_secs: u64,
    idle_secs: f64,
    os_idle_secs: f64,
    filtered_phantom_count: u64,
    last_sweep_unix_secs: u64,
    last_sweep_count: u64,
    updated_unix_ms: u64,
    action_epoch: u64,
    status_len: u32,
    audio_summary_len: u32,
    status_bytes: [u8; STATUS_CAP],
    active_audio_summary: [u8; AUDIO_SUMMARY_CAP],
}

const _: () = assert!(core::mem::size_of::<SharedPayload>() == PAYLOAD_BYTES);

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Returns `true` if the daemon reported state recently relative to `poll_interval_secs`
/// (`max(15s, poll_interval * 2 + 5s)`).
pub fn is_daemon_state_fresh_for(state: &RuntimeState, poll_interval_secs: u64) -> bool {
    if state.daemon_pid == 0 || state.updated_unix_ms == 0 {
        return false;
    }
    let window_ms = poll_interval_secs
        .saturating_mul(2)
        .saturating_add(5)
        .max(15)
        .saturating_mul(1_000);
    now_unix_ms().saturating_sub(state.updated_unix_ms) <= window_ms
}

/// Returns `true` if the background tray daemon is currently alive. Uses the hidden tray host
/// window class so the daemon can sleep quietly through 10-minute activity buffers and 15-minute
/// idle intervals without falsely appearing offline.
pub fn is_daemon_alive(
    profile: &RuntimeProfile,
    state: &RuntimeState,
    poll_interval_secs: u64,
) -> bool {
    if state.daemon_pid == 0 {
        return false;
    }
    crate::platform::is_named_window_present(profile.tray_wnd_class())
        || is_daemon_state_fresh_for(state, poll_interval_secs)
}

fn copy_utf8_truncated<const N: usize>(src: &str, dst: &mut [u8; N]) -> u32 {
    let mut end = src.len().min(N);
    while end > 0 && !src.is_char_boundary(end) {
        end -= 1;
    }
    dst[..end].copy_from_slice(&src.as_bytes()[..end]);
    end as u32
}

fn encode_words(state: &RuntimeState) -> [u64; PAYLOAD_WORDS] {
    let mut status_bytes = [0u8; STATUS_CAP];
    let status_len = copy_utf8_truncated(&state.status_text, &mut status_bytes);

    let mut active_audio_summary = [0u8; AUDIO_SUMMARY_CAP];
    let audio_summary_len =
        copy_utf8_truncated(&state.active_audio_summary, &mut active_audio_summary);

    let payload = SharedPayload {
        daemon_pid: state.daemon_pid,
        is_manual_paused: u8::from(state.is_manual_paused),
        audio_degraded: u8::from(state.audio_degraded),
        is_exempt_active: u8::from(state.is_exempt_active),
        taskbar_auto_hide: u8::from(state.taskbar_auto_hide),
        paused_until_unix_secs: state.paused_until_unix_secs.unwrap_or(0),
        idle_secs: state.idle_secs,
        os_idle_secs: state.os_idle_secs,
        filtered_phantom_count: state.filtered_phantom_count,
        last_sweep_unix_secs: state.last_sweep_unix_secs.unwrap_or(0),
        last_sweep_count: state.last_sweep_count as u64,
        updated_unix_ms: state.updated_unix_ms,
        action_epoch: state.action_epoch,
        status_len,
        audio_summary_len,
        status_bytes,
        active_audio_summary,
    };

    // SAFETY: `SharedPayload` is `#[repr(C)]`, 464 bytes, initialized across all fields (no uninit
    // padding because fields are naturally aligned to 4/8 bytes), and `[u64; 58]` is 464 bytes.
    unsafe { core::mem::transmute::<SharedPayload, [u64; PAYLOAD_WORDS]>(payload) }
}

fn decode_words(words: [u64; PAYLOAD_WORDS]) -> RuntimeState {
    // SAFETY: `[u64; 58]` and `SharedPayload` have identical size (464 bytes) and every bit pattern
    // is valid for the primitive integer/float/byte-array fields in `SharedPayload`.
    let p = unsafe { core::mem::transmute::<[u64; PAYLOAD_WORDS], SharedPayload>(words) };
    let status_len = (p.status_len as usize).min(STATUS_CAP);
    let audio_len = (p.audio_summary_len as usize).min(AUDIO_SUMMARY_CAP);
    let status_text = String::from_utf8_lossy(&p.status_bytes[..status_len]).into_owned();
    let active_audio_summary =
        String::from_utf8_lossy(&p.active_audio_summary[..audio_len]).into_owned();

    RuntimeState {
        daemon_pid: p.daemon_pid,
        is_manual_paused: p.is_manual_paused != 0,
        audio_degraded: p.audio_degraded != 0,
        is_exempt_active: p.is_exempt_active != 0,
        taskbar_auto_hide: p.taskbar_auto_hide != 0,
        paused_until_unix_secs: (p.paused_until_unix_secs != 0).then_some(p.paused_until_unix_secs),
        idle_secs: if p.idle_secs.is_finite() {
            p.idle_secs
        } else {
            0.0
        },
        os_idle_secs: if p.os_idle_secs.is_finite() {
            p.os_idle_secs
        } else {
            0.0
        },
        filtered_phantom_count: p.filtered_phantom_count,
        last_sweep_unix_secs: (p.last_sweep_unix_secs != 0).then_some(p.last_sweep_unix_secs),
        last_sweep_count: p.last_sweep_count as usize,
        updated_unix_ms: p.updated_unix_ms,
        action_epoch: p.action_epoch,
        status_text,
        active_audio_summary,
    }
}

/// Lock-free seqlock write into a mapped `SharedMemoryRegion` using atomic words only (UB-free).
pub fn publish_to_region(region: &SharedMemoryRegion, state: &RuntimeState) {
    let words = encode_words(state);
    region.magic.store(SHM_MAGIC, Ordering::Relaxed);
    region.version.store(SHM_VERSION, Ordering::Relaxed);

    let prev = region.seq.load(Ordering::Relaxed);
    let writing = prev.wrapping_add(1) | 1;
    region.seq.store(writing, Ordering::Release);
    fence(Ordering::Release);

    for (slot, word) in region.payload.iter().zip(words.iter()) {
        slot.store(*word, Ordering::Relaxed);
    }

    region.seq.store(writing.wrapping_add(1), Ordering::Release);
}

/// Lock-free seqlock read from a mapped `SharedMemoryRegion` (retries up to 8 times if a write is in-flight).
pub fn read_from_region(region: &SharedMemoryRegion) -> Option<RuntimeState> {
    if region.magic.load(Ordering::Acquire) != SHM_MAGIC
        || region.version.load(Ordering::Acquire) != SHM_VERSION
    {
        return None;
    }
    for _ in 0..8 {
        let s1 = region.seq.load(Ordering::Acquire);
        if s1 == 0 || (s1 & 1) != 0 {
            std::hint::spin_loop();
            continue;
        }
        let mut words = [0u64; PAYLOAD_WORDS];
        for (dst, slot) in words.iter_mut().zip(region.payload.iter()) {
            *dst = slot.load(Ordering::Relaxed);
        }
        fence(Ordering::Acquire);
        let s2 = region.seq.load(Ordering::Acquire);
        if s1 == s2 {
            return Some(decode_words(words));
        }
        std::hint::spin_loop();
    }
    None
}

#[cfg(target_os = "windows")]
mod win_shm {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS,
        MapViewOfFile, OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile,
    };
    use windows::core::PCWSTR;

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub struct ShmWriter {
        handle: HANDLE,
        view: MEMORY_MAPPED_VIEW_ADDRESS,
    }

    // SAFETY: `ShmWriter` owns the Win32 file mapping HANDLE and mapped view exclusively and only
    // publishes through atomic operations inside `SharedMemoryRegion`.
    unsafe impl Send for ShmWriter {}

    impl ShmWriter {
        pub fn create(mapping_name: &str) -> Option<Self> {
            let wide = to_wide(mapping_name);
            let size = core::mem::size_of::<SharedMemoryRegion>() as u32;
            // SAFETY: Creates a page-file backed named mapping sized to `SharedMemoryRegion`.
            let handle = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    None,
                    PAGE_READWRITE,
                    0,
                    size,
                    PCWSTR(wide.as_ptr()),
                )
            }
            .ok()?;
            // SAFETY: Maps `size` bytes of `handle` with read/write access; unmapped on Drop.
            let view = unsafe { MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, size as usize) };
            if view.Value.is_null() {
                // SAFETY: `handle` is valid and closed on error.
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return None;
            }
            Some(Self { handle, view })
        }

        pub fn publish(&self, state: &RuntimeState) {
            // SAFETY: `self.view.Value` is a page-aligned mapped view of at least `size_of::<SharedMemoryRegion>()` bytes.
            let region = unsafe { &*(self.view.Value as *const SharedMemoryRegion) };
            publish_to_region(region, state);
        }
    }

    impl Drop for ShmWriter {
        fn drop(&mut self) {
            // SAFETY: `self.view` and `self.handle` were created by MapViewOfFile / CreateFileMappingW.
            unsafe {
                let _ = UnmapViewOfFile(self.view);
                let _ = CloseHandle(self.handle);
            }
        }
    }

    pub struct ShmReader {
        mapping_name: String,
        handle: Option<HANDLE>,
        view: Option<MEMORY_MAPPED_VIEW_ADDRESS>,
    }

    // SAFETY: `ShmReader` owns its read-only mapping HANDLE and view exclusively.
    unsafe impl Send for ShmReader {}

    impl ShmReader {
        pub fn new(mapping_name: impl Into<String>) -> Self {
            Self {
                mapping_name: mapping_name.into(),
                handle: None,
                view: None,
            }
        }

        fn ensure_open(&mut self) -> bool {
            if self.view.is_some() {
                return true;
            }
            let wide = to_wide(&self.mapping_name);
            let size = core::mem::size_of::<SharedMemoryRegion>();
            // SAFETY: Opens an existing named file mapping read-only.
            let Ok(handle) =
                (unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(wide.as_ptr())) })
            else {
                return false;
            };
            // SAFETY: Maps `size` read-only bytes; unmapped in Drop.
            let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size) };
            if view.Value.is_null() {
                // SAFETY: `handle` is valid and closed on mapping failure.
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return false;
            }
            self.handle = Some(handle);
            self.view = Some(view);
            true
        }

        pub fn read(&mut self) -> Option<RuntimeState> {
            if !self.ensure_open() {
                return None;
            }
            let view = self.view?;
            // SAFETY: `view.Value` is a page-aligned read-only mapping of `SharedMemoryRegion`.
            let region = unsafe { &*(view.Value as *const SharedMemoryRegion) };
            read_from_region(region)
        }
    }

    impl Drop for ShmReader {
        fn drop(&mut self) {
            // SAFETY: Releases owned Win32 view and mapping handle if open.
            unsafe {
                if let Some(view) = self.view.take() {
                    let _ = UnmapViewOfFile(view);
                }
                if let Some(handle) = self.handle.take() {
                    let _ = CloseHandle(handle);
                }
            }
        }
    }

    pub fn read_runtime_state(profile: &RuntimeProfile) -> Option<RuntimeState> {
        let mut reader = ShmReader::new(profile.shm_mapping_name());
        reader.read()
    }

    pub fn send_daemon_command(profile: &RuntimeProfile, cmd: u32, wparam: usize) -> bool {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

        let wide = to_wide(profile.tray_wnd_class());
        // SAFETY: `wide` is a valid NUL-terminated UTF-16 class name; PostMessageW is non-blocking.
        unsafe {
            if let Ok(hwnd) = FindWindowW(PCWSTR(wide.as_ptr()), PCWSTR::null())
                && !hwnd.0.is_null()
            {
                return PostMessageW(Some(hwnd), cmd, WPARAM(wparam), LPARAM(0)).is_ok();
            }
        }
        false
    }
}

#[cfg(not(target_os = "windows"))]
mod win_shm {
    use super::*;

    pub struct ShmWriter {
        region: Box<SharedMemoryRegion>,
    }

    impl ShmWriter {
        pub fn create(_mapping_name: &str) -> Option<Self> {
            // SAFETY: All-zero bit pattern is valid for `SharedMemoryRegion` atomics.
            let region = Box::new(unsafe { core::mem::zeroed::<SharedMemoryRegion>() });
            Some(Self { region })
        }

        pub fn publish(&self, state: &RuntimeState) {
            publish_to_region(&self.region, state);
        }
    }

    pub struct ShmReader;

    impl ShmReader {
        pub fn new(_mapping_name: impl Into<String>) -> Self {
            Self
        }
        pub fn read(&mut self) -> Option<RuntimeState> {
            None
        }
    }

    pub fn read_runtime_state(_profile: &RuntimeProfile) -> Option<RuntimeState> {
        None
    }

    pub fn send_daemon_command(_profile: &RuntimeProfile, _cmd: u32, _wparam: usize) -> bool {
        false
    }
}

pub use win_shm::{ShmReader, ShmWriter, read_runtime_state, send_daemon_command};

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn seqlock_shared_memory_concurrent_stress_has_zero_torn_reads() {
        // SAFETY: All-zero bit pattern is valid for `SharedMemoryRegion` atomics.
        let region = Arc::new(unsafe { core::mem::zeroed::<SharedMemoryRegion>() });
        let done = Arc::new(AtomicBool::new(false));

        let writer_region = Arc::clone(&region);
        let writer_done = Arc::clone(&done);
        let writer = std::thread::spawn(move || {
            for i in 1u64..=2_000 {
                let st = RuntimeState {
                    daemon_pid: 9001,
                    is_manual_paused: i % 2 == 0,
                    audio_degraded: i % 7 == 0,
                    is_exempt_active: i % 3 == 0,
                    taskbar_auto_hide: true,
                    paused_until_unix_secs: (i % 2 == 0).then_some(1_700_000_000 + i),
                    idle_secs: i as f64,
                    os_idle_secs: (i as f64) * 0.5,
                    filtered_phantom_count: i * 10,
                    last_sweep_unix_secs: Some(1_700_000_000),
                    last_sweep_count: (i % 5) as usize,
                    updated_unix_ms: now_unix_ms(),
                    action_epoch: i,
                    status_text: format!("epoch-{i}"),
                    active_audio_summary: format!("Spotify\t0.{i:04}"),
                };
                publish_to_region(&writer_region, &st);
            }
            writer_done.store(true, Ordering::Release);
        });

        let mut verified = 0usize;
        while !done.load(Ordering::Acquire) || verified == 0 {
            if let Some(st) = read_from_region(&region) {
                let ep = st.action_epoch;
                assert_eq!(st.daemon_pid, 9001);
                assert_eq!(st.filtered_phantom_count, ep * 10);
                assert_eq!(st.status_text, format!("epoch-{ep}"));
                assert_eq!(st.is_manual_paused, ep % 2 == 0);
                assert!(is_daemon_state_fresh_for(&st, 5));
                verified += 1;
            }
        }
        writer.join().expect("writer thread");
        assert!(verified > 0);
    }

    #[test]
    fn freshness_respects_poll_interval() {
        let now = now_unix_ms();
        let mut st = RuntimeState {
            daemon_pid: 42,
            updated_unix_ms: now.saturating_sub(45_000),
            ..RuntimeState::default()
        };
        assert!(!is_daemon_state_fresh_for(&st, 5));
        assert!(is_daemon_state_fresh_for(&st, 30));
        st.updated_unix_ms = now.saturating_sub(90_000);
        assert!(!is_daemon_state_fresh_for(&st, 30));
    }
}
