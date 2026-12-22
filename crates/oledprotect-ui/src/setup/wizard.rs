// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// NVIDIA-inspired OLEDProtect Setup & Uninstall GPUI 0.3.0 Wizard (Pure #000000 OLED Black).

use crate::components::checkbox::render_checkbox;
use crate::components::glass_card::{glass_card, status_pill};
use crate::components::inspector_dock::render_inspector_dock;
use crate::components::modal::render_confirm_modal;
use crate::components::segmented::render_segmented_bar;
use crate::components::tooltip::{build_tooltip, build_tooltip_owned};
use crate::icons;
use crate::state::HoverInfo;
use crate::theme::ThemePalette;
use crate::tokens;
use gpui::{
    AnyElement, App, ClipboardItem, Context, FocusHandle, FontWeight, Global, Hsla, KeyDownEvent,
    SharedString, WeakEntity, Window, WindowControlArea, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use oledprotect_core::installer::{
    self, InstallOptions, InstalledInfo, ProgressUpdate, StepPhase, UninstallOptions,
};
use oledprotect_core::platform;
use oledprotect_core::profile::{APP_VERSION, default_data_dir, default_install_dir};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

/// Global weak handle enabling `Copy` component callbacks to update the active `SetupWizard`.
struct WizardHandle(WeakEntity<SetupWizard>);
impl Global for WizardHandle {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WizardFlow {
    Install,
    Uninstall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallModeChoice {
    Express,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WizardStage {
    Mode,
    Options,
    UninstallConfirm,
    Progress,
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WizardInput {
    None,
    InstallDir,
    DataDir,
}

#[derive(Debug, Clone)]
struct StepLogItem {
    label: String,
    phase: StepPhase,
    detail: Option<String>,
}

enum WorkerEvent {
    Progress(ProgressUpdate),
    Finished(Result<Option<PathBuf>, String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RailState {
    Done,
    Active,
    Skipped,
    Upcoming,
}

const IDLE_PRESET_OPTIONS: [(&str, &str); 3] = [
    (
        "2 min",
        "Minimize idle windows after 2 minutes of inactivity for faster OLED panel protection.",
    ),
    (
        "5 min",
        "Recommended balance: minimize idle windows after 5 minutes of inactivity.",
    ),
    (
        "10 min",
        "Relaxed timer: wait 10 minutes before minimizing idle desktop windows.",
    ),
];

const IDLE_PRESET_SECONDS: [u32; 3] = [120, 300, 600];

pub struct SetupWizard {
    focus_handle: FocusHandle,
    embedded_payload: &'static [u8],
    started_in_uninstall: bool,

    flow: WizardFlow,
    stage: WizardStage,
    install_mode: InstallModeChoice,
    installed_info: Option<InstalledInfo>,

    // Custom install options
    install_dir: String,
    data_dir: String,
    start_with_windows: bool,
    auto_hide_taskbar: bool,
    create_shortcuts: bool,
    clean_install: bool,
    idle_preset_idx: usize,

    // Uninstall options
    restore_taskbar: bool,
    remove_data: bool,

    // Text input editing state
    active_input: WizardInput,
    input_cursor: usize,
    input_selected_all: bool,
    browse_busy: bool,

    // Confirmation modal state (for Already Installed -> Uninstall…)
    confirm_uninstall_modal: bool,

    // Progress & outcome state
    steps: Vec<StepLogItem>,
    progress_fraction: f32,
    active_status_line: String,
    details_expanded: bool,
    in_progress: bool,
    error_message: Option<String>,
    installed_exe_result: Option<PathBuf>,

    hover: HoverInfo,
}

impl SetupWizard {
    pub fn new(
        embedded_payload: &'static [u8],
        force_uninstall: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.set_global(WizardHandle(cx.entity().downgrade()));

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let default_install = default_install_dir().to_string_lossy().into_owned();
        let default_data = default_data_dir().to_string_lossy().into_owned();

        let flow = if force_uninstall {
            WizardFlow::Uninstall
        } else {
            WizardFlow::Install
        };
        let stage = if force_uninstall {
            WizardStage::UninstallConfirm
        } else {
            WizardStage::Mode
        };

        let hover = HoverInfo {
            title: if force_uninstall {
                "OLEDPROTECT UNINSTALL".into()
            } else {
                "OLEDPROTECT SETUP".into()
            },
            body: if force_uninstall {
                "Hover any option to see what will be restored or removed. No administrator prompt is required.".into()
            } else {
                "Hover any option to inspect folders, startup tasks, and Windows integration details.".into()
            },
        };

        // Detect existing installation off the GPUI thread so first frame paints immediately.
        cx.spawn(async move |this, cx| {
            let detected = cx
                .background_executor()
                .spawn(async { installer::detect_installed() })
                .await;
            let _ = this.update(cx, |view, cx| {
                if let Some(ref info) = detected {
                    view.install_dir = info.install_dir.to_string_lossy().into_owned();
                    view.data_dir = info.data_dir.to_string_lossy().into_owned();
                }
                view.installed_info = detected;
                cx.notify();
            });
        })
        .detach();

        Self {
            focus_handle,
            embedded_payload,
            started_in_uninstall: force_uninstall,
            flow,
            stage,
            install_mode: InstallModeChoice::Express,
            installed_info: None,
            install_dir: default_install,
            data_dir: default_data,
            start_with_windows: true,
            auto_hide_taskbar: true,
            create_shortcuts: true,
            clean_install: false,
            idle_preset_idx: 1, // 5 min default
            restore_taskbar: true,
            remove_data: false,
            active_input: WizardInput::None,
            input_cursor: 0,
            input_selected_all: false,
            browse_busy: false,
            confirm_uninstall_modal: false,
            steps: Vec::new(),
            progress_fraction: 0.0,
            active_status_line: String::new(),
            details_expanded: false,
            in_progress: false,
            error_message: None,
            installed_exe_result: None,
            hover,
        }
    }

    fn with_wizard(cx: &mut App, f: impl FnOnce(&mut SetupWizard, &mut Context<SetupWizard>)) {
        if let Some(entity) = cx.try_global::<WizardHandle>().and_then(|h| h.0.upgrade()) {
            entity.update(cx, f);
        }
    }

    fn on_component_hover(
        title: &'static str,
        body: &'static str,
        _window: &mut Window,
        cx: &mut App,
    ) {
        Self::with_wizard(cx, |this, cx| {
            this.set_hover(title.to_uppercase(), body, cx);
        });
    }

    fn set_hover(
        &mut self,
        title: impl Into<SharedString>,
        body: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.hover = HoverInfo {
            title: title.into(),
            body: body.into(),
        };
        cx.notify();
    }

    fn is_close_locked(&self) -> bool {
        self.stage == WizardStage::Progress && self.in_progress
    }

    fn default_install_steps() -> Vec<StepLogItem> {
        [
            "Stop running protection daemon",
            "Copy OLEDProtect application files",
            "Save initial OLED configuration",
            "Register Windows logon startup",
            "Configure taskbar and Start Menu shortcuts",
            "Start background protection daemon",
        ]
        .into_iter()
        .map(|label| StepLogItem {
            label: label.to_string(),
            phase: StepPhase::Pending,
            detail: None,
        })
        .collect()
    }

    fn default_uninstall_steps() -> Vec<StepLogItem> {
        [
            "Stop running OLEDProtect processes",
            "Remove Windows startup task",
            "Restore Windows taskbar setting",
            "Remove shortcuts and uninstall entry",
            "Delete application files",
        ]
        .into_iter()
        .map(|label| StepLogItem {
            label: label.to_string(),
            phase: StepPhase::Pending,
            detail: None,
        })
        .collect()
    }

    fn validate_folders(&self) -> (Result<PathBuf, String>, Result<PathBuf, String>) {
        let install_res = installer::validate_custom_folder(
            &PathBuf::from(self.install_dir.trim()),
            "OLEDProtect",
        );
        let data_res =
            installer::validate_custom_folder(&PathBuf::from(self.data_dir.trim()), "OLEDProtect");
        (install_res, data_res)
    }

    fn start_install(&mut self, cx: &mut Context<Self>) {
        if self.in_progress {
            return;
        }
        let use_custom = self.install_mode == InstallModeChoice::Custom;
        let install_dir = if use_custom {
            match installer::validate_custom_folder(
                &PathBuf::from(self.install_dir.trim()),
                "OLEDProtect",
            ) {
                Ok(p) => p,
                Err(_) => return,
            }
        } else {
            self.installed_info
                .as_ref()
                .map(|i| i.install_dir.clone())
                .unwrap_or_else(default_install_dir)
        };
        let data_dir = if use_custom {
            match installer::validate_custom_folder(
                &PathBuf::from(self.data_dir.trim()),
                "OLEDProtect",
            ) {
                Ok(p) => p,
                Err(_) => return,
            }
        } else {
            self.installed_info
                .as_ref()
                .map(|i| i.data_dir.clone())
                .unwrap_or_else(default_data_dir)
        };

        let opts = InstallOptions {
            install_dir: install_dir.clone(),
            data_dir,
            enable_startup: if use_custom {
                self.start_with_windows
            } else {
                true
            },
            enable_taskbar_autohide: if use_custom {
                self.auto_hide_taskbar
            } else {
                true
            },
            create_start_menu: if use_custom {
                self.create_shortcuts
            } else {
                true
            },
            launch_after_install: true,
            clean_install: use_custom && self.clean_install,
            initial_idle_timeout_secs: if use_custom {
                Some(IDLE_PRESET_SECONDS[self.idle_preset_idx])
            } else {
                None
            },
        };

        self.flow = WizardFlow::Install;
        self.stage = WizardStage::Progress;
        self.active_input = WizardInput::None;
        self.steps = Self::default_install_steps();
        self.progress_fraction = 0.05;
        self.active_status_line = "Preparing installation…".to_string();
        self.details_expanded = false;
        self.in_progress = true;
        self.error_message = None;
        self.installed_exe_result = Some(install_dir.join("OLEDProtect.exe"));
        cx.notify();

        let payload = self.embedded_payload;
        let (tx, rx) = mpsc::channel::<WorkerEvent>();

        std::thread::Builder::new()
            .name("oledprotect-setup-install".to_string())
            .spawn(move || {
                let tx_prog = tx.clone();
                let res = installer::run_install(payload, &opts, |update| {
                    let _ = tx_prog.send(WorkerEvent::Progress(update));
                });
                let mapped = res.map(|_| Some(opts.install_dir.join("OLEDProtect.exe")));
                let _ = tx.send(WorkerEvent::Finished(mapped));
            })
            .ok();

        self.poll_worker_channel(rx, cx);
    }

    fn start_uninstall(&mut self, cx: &mut Context<Self>) {
        if self.in_progress {
            return;
        }
        let opts = UninstallOptions {
            restore_taskbar: self.restore_taskbar,
            force_disable_taskbar: false,
            remove_data: self.remove_data,
        };

        self.flow = WizardFlow::Uninstall;
        self.stage = WizardStage::Progress;
        self.active_input = WizardInput::None;
        self.confirm_uninstall_modal = false;
        self.steps = Self::default_uninstall_steps();
        self.progress_fraction = 0.05;
        self.active_status_line = "Preparing removal…".to_string();
        self.details_expanded = false;
        self.in_progress = true;
        self.error_message = None;
        self.installed_exe_result = None;
        cx.notify();

        let (tx, rx) = mpsc::channel::<WorkerEvent>();
        std::thread::Builder::new()
            .name("oledprotect-setup-uninstall".to_string())
            .spawn(move || {
                let tx_prog = tx.clone();
                let res = installer::run_uninstall(&opts, |update| {
                    let _ = tx_prog.send(WorkerEvent::Progress(update));
                });
                let _ = tx.send(WorkerEvent::Finished(res.map(|_| None)));
            })
            .ok();

        self.poll_worker_channel(rx, cx);
    }

    fn poll_worker_channel(&mut self, rx: mpsc::Receiver<WorkerEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;

                let mut batch = Vec::new();
                let mut disconnected = false;
                loop {
                    match rx.try_recv() {
                        Ok(ev) => batch.push(ev),
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            disconnected = true;
                            break;
                        }
                    }
                }

                let mut done = false;
                let keep_going = this.update(cx, |view, cx| {
                    for ev in batch {
                        match ev {
                            WorkerEvent::Progress(upd) => {
                                view.apply_progress_update(upd);
                            }
                            WorkerEvent::Finished(res) => {
                                done = true;
                                view.in_progress = false;
                                match res {
                                    Ok(exe_opt) => {
                                        if exe_opt.is_some() {
                                            view.installed_exe_result = exe_opt;
                                        }
                                        view.progress_fraction = 1.0;
                                        for step in &mut view.steps {
                                            if step.phase == StepPhase::Running
                                                || step.phase == StepPhase::Pending
                                            {
                                                step.phase = StepPhase::Done;
                                            }
                                        }
                                        view.stage = WizardStage::Finish;
                                        view.active_status_line =
                                            if view.flow == WizardFlow::Install {
                                                "Installation completed.".to_string()
                                            } else {
                                                "Removal completed.".to_string()
                                            };
                                    }
                                    Err(err) => {
                                        view.error_message = Some(err.clone());
                                        view.details_expanded = true;
                                        view.active_status_line = err;
                                    }
                                }
                            }
                        }
                    }

                    if disconnected && !done && view.in_progress {
                        done = true;
                        view.in_progress = false;
                        view.details_expanded = true;
                        let msg = "Setup worker stopped unexpectedly.".to_string();
                        view.error_message = Some(msg.clone());
                        view.active_status_line = msg;
                    }
                    cx.notify();
                });

                if keep_going.is_err() || done || disconnected {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply_progress_update(&mut self, upd: ProgressUpdate) {
        let total = upd.total_steps.max(self.steps.len()).max(1);
        while self.steps.len() <= upd.step_index {
            self.steps.push(StepLogItem {
                label: format!("Step {}", self.steps.len() + 1),
                phase: StepPhase::Pending,
                detail: None,
            });
        }

        let item = &mut self.steps[upd.step_index];
        if !upd.label.trim().is_empty() {
            item.label = upd.label.clone();
        }
        item.phase = upd.phase;
        if !upd.detail.trim().is_empty() {
            item.detail = Some(upd.detail);
        }

        match upd.phase {
            StepPhase::Running => {
                self.active_status_line = format!("{}…", item.label);
                let frac = (upd.step_index as f32 + 0.45) / total as f32;
                self.progress_fraction = frac.clamp(0.08, 0.96);
            }
            StepPhase::Done => {
                let frac = (upd.step_index as f32 + 1.0) / total as f32;
                self.progress_fraction = frac.clamp(0.1, 1.0);
            }
            StepPhase::Failed => {
                self.details_expanded = true;
                self.active_status_line = item
                    .detail
                    .clone()
                    .unwrap_or_else(|| format!("Failed: {}", item.label));
            }
            StepPhase::Pending => {}
        }
    }

    fn browse_folder(&mut self, target: WizardInput, cx: &mut Context<Self>) {
        if self.browse_busy {
            return;
        }
        self.browse_busy = true;
        let title = match target {
            WizardInput::InstallDir => "Choose OLEDProtect Install Folder",
            WizardInput::DataDir => "Choose OLEDProtect Data Folder",
            WizardInput::None => "Choose Folder",
        };
        let initial = match target {
            WizardInput::InstallDir => PathBuf::from(self.install_dir.trim()),
            WizardInput::DataDir => PathBuf::from(self.data_dir.trim()),
            WizardInput::None => default_install_dir(),
        };
        cx.notify();

        cx.spawn(async move |this, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { platform::pick_folder_dialog(title, Some(&initial)) })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.browse_busy = false;
                if let Some(path) = picked {
                    let s = path.to_string_lossy().into_owned();
                    match target {
                        WizardInput::InstallDir => {
                            view.install_dir = s;
                            view.active_input = WizardInput::InstallDir;
                            view.input_cursor = view.install_dir.len();
                            view.input_selected_all = false;
                        }
                        WizardInput::DataDir => {
                            view.data_dir = s;
                            view.active_input = WizardInput::DataDir;
                            view.input_cursor = view.data_dir.len();
                            view.input_selected_all = false;
                        }
                        WizardInput::None => {}
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn launch_installed_and_close(&self, window: &mut Window) {
        let exe = self
            .installed_exe_result
            .clone()
            .unwrap_or_else(|| default_install_dir().join("OLEDProtect.exe"));
        std::thread::Builder::new()
            .name("oledprotect-launch-settings".to_string())
            .spawn(move || {
                let _ = std::process::Command::new(&exe).arg("--settings").spawn();
            })
            .ok();
        window.remove_window();
    }

    fn active_input_buf(&self) -> &str {
        match self.active_input {
            WizardInput::InstallDir => &self.install_dir,
            WizardInput::DataDir => &self.data_dir,
            WizardInput::None => "",
        }
    }

    fn active_input_buf_mut(&mut self) -> &mut String {
        match self.active_input {
            WizardInput::InstallDir | WizardInput::None => &mut self.install_dir,
            WizardInput::DataDir => &mut self.data_dir,
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let ctrl = ks.modifiers.control;
        let alt = ks.modifiers.alt;

        if ks.key.eq_ignore_ascii_case("escape") {
            if self.confirm_uninstall_modal {
                self.confirm_uninstall_modal = false;
                cx.notify();
                return;
            }
            if self.active_input != WizardInput::None {
                self.active_input = WizardInput::None;
                self.input_cursor = 0;
                self.input_selected_all = false;
                cx.notify();
                return;
            }
            if !self.is_close_locked() {
                window.remove_window();
            }
            return;
        }

        if self.confirm_uninstall_modal || self.active_input == WizardInput::None {
            return;
        }

        if ctrl {
            if ks.key.eq_ignore_ascii_case("v") {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                    let clear_all = std::mem::take(&mut self.input_selected_all);
                    let mut cursor = self.input_cursor;
                    let buf = self.active_input_buf_mut();
                    if clear_all {
                        buf.clear();
                        cursor = 0;
                    }
                    cursor = clamp_char_boundary(buf, cursor);
                    buf.insert_str(cursor, &clean);
                    cursor += clean.len();
                    self.input_cursor = cursor;
                    cx.notify();
                }
                return;
            }
            if ks.key.eq_ignore_ascii_case("c") {
                let text = self.active_input_buf().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                return;
            }
            if ks.key.eq_ignore_ascii_case("x") {
                let text = std::mem::take(self.active_input_buf_mut());
                self.input_cursor = 0;
                self.input_selected_all = false;
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                cx.notify();
                return;
            }
            if ks.key.eq_ignore_ascii_case("a") {
                let len = self.active_input_buf().len();
                self.input_selected_all = len > 0;
                self.input_cursor = len;
                cx.notify();
                return;
            }
            if ks.key.eq_ignore_ascii_case("backspace") {
                let clear_all = std::mem::take(&mut self.input_selected_all);
                let mut cursor = self.input_cursor;
                let buf = self.active_input_buf_mut();
                if clear_all {
                    buf.clear();
                    cursor = 0;
                } else {
                    delete_word_before_cursor(buf, &mut cursor);
                }
                self.input_cursor = cursor;
                cx.notify();
                return;
            }
            return;
        }

        if ks.key.eq_ignore_ascii_case("left") {
            let was_all = std::mem::take(&mut self.input_selected_all);
            let cur = self.input_cursor;
            let next = if was_all {
                0
            } else {
                prev_char_boundary(self.active_input_buf(), cur)
            };
            self.input_cursor = next;
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("right") {
            let was_all = std::mem::take(&mut self.input_selected_all);
            let cur = self.input_cursor;
            let next = if was_all {
                self.active_input_buf().len()
            } else {
                next_char_boundary(self.active_input_buf(), cur)
            };
            self.input_cursor = next;
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("home") {
            self.input_selected_all = false;
            self.input_cursor = 0;
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("end") {
            self.input_selected_all = false;
            self.input_cursor = self.active_input_buf().len();
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("backspace") {
            let clear_all = std::mem::take(&mut self.input_selected_all);
            let mut cursor = self.input_cursor;
            let buf = self.active_input_buf_mut();
            if clear_all {
                buf.clear();
                cursor = 0;
            } else {
                cursor = clamp_char_boundary(buf, cursor);
                if cursor > 0 {
                    let prev = prev_char_boundary(buf, cursor);
                    buf.drain(prev..cursor);
                    cursor = prev;
                }
            }
            self.input_cursor = cursor;
            cx.notify();
            return;
        }
        if ks.key.eq_ignore_ascii_case("delete") {
            let clear_all = std::mem::take(&mut self.input_selected_all);
            let mut cursor = self.input_cursor;
            let buf = self.active_input_buf_mut();
            if clear_all {
                buf.clear();
                cursor = 0;
            } else {
                cursor = clamp_char_boundary(buf, cursor);
                if cursor < buf.len() {
                    let next = next_char_boundary(buf, cursor);
                    buf.drain(cursor..next);
                }
            }
            self.input_cursor = cursor;
            cx.notify();
            return;
        }

        if !alt && !ks.modifiers.platform {
            if let Some(ref ch) = ks.key_char {
                if !ch.is_empty() && !ch.chars().all(|c| c.is_control()) {
                    let clear_all = std::mem::take(&mut self.input_selected_all);
                    let mut cursor = self.input_cursor;
                    let buf = self.active_input_buf_mut();
                    if clear_all {
                        buf.clear();
                        cursor = 0;
                    }
                    cursor = clamp_char_boundary(buf, cursor);
                    buf.insert_str(cursor, ch);
                    cursor += ch.len();
                    self.input_cursor = cursor;
                    cx.notify();
                }
            } else if ks.key.eq_ignore_ascii_case("space") {
                let clear_all = std::mem::take(&mut self.input_selected_all);
                let mut cursor = self.input_cursor;
                let buf = self.active_input_buf_mut();
                if clear_all {
                    buf.clear();
                    cursor = 0;
                }
                cursor = clamp_char_boundary(buf, cursor);
                buf.insert(cursor, ' ');
                cursor += 1;
                self.input_cursor = cursor;
                cx.notify();
            }
        }
    }

    // -------------------------------------------------------------------------
    // Titlebar (42px Transparent Pure OLED + Locked Close during Progress)
    // -------------------------------------------------------------------------

    fn render_wizard_titlebar(
        &self,
        window: &Window,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = *p;
        let destructive = self.flow == WizardFlow::Uninstall;
        let is_max = window.is_maximized();
        let locked = self.is_close_locked();

        let title_text = if destructive {
            "OLEDProtect Uninstall"
        } else {
            "OLEDProtect Setup"
        };

        let min_title = "Minimize Window";
        let min_body = "Minimize the setup wizard to the Windows taskbar.";
        let max_title = if is_max {
            "Restore Window"
        } else {
            "Maximize Window"
        };
        let max_body = "Toggle maximized view or hover for Windows 11 Snap Layouts.";
        let close_title = if locked {
            "Setup In Progress"
        } else {
            "Close Setup"
        };
        let close_body = if locked {
            "Please wait for the active install or removal step to complete before closing."
        } else {
            "Close the OLEDProtect Setup wizard without making further changes."
        };

        div()
            .h(tokens::TITLEBAR_H)
            .w_full()
            .bg(palette.bg_titlebar)
            .border_b_1()
            .border_color(palette.border_subtle)
            .flex()
            .items_center()
            .flex_shrink_0()
            // Left sibling: Brand emblem + title (draggable)
            .child(
                div()
                    .h_full()
                    .pl(px(14.0))
                    .pr(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .window_control_area(WindowControlArea::Drag)
                    .child(icons::brand_emblem(
                        if destructive {
                            palette.danger
                        } else {
                            palette.accent
                        },
                        if destructive {
                            palette.danger_soft
                        } else {
                            palette.accent_soft
                        },
                        if destructive {
                            palette.danger_border
                        } else {
                            palette.accent_border
                        },
                    ))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(title_text),
                    ),
            )
            // Center drag spacer
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .min_w(px(12.0))
                    .window_control_area(WindowControlArea::Drag),
            )
            // Native 3 x 46px Windows 11 Snap Layouts caption controls
            .child(
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("setup-win-min")
                            .w(tokens::CAPTION_BTN_W)
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Min)
                            .hover(move |s| s.bg(palette.bg_control_hover))
                            .tooltip(build_tooltip(min_title, min_body, palette))
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.set_hover(min_title.to_uppercase(), min_body, cx);
                                }
                            }))
                            .on_click(|_, window, _| window.minimize_window())
                            .child(icons::caption_minimize(palette.text_secondary)),
                    )
                    .child(
                        div()
                            .id("setup-win-max")
                            .w(tokens::CAPTION_BTN_W)
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Max)
                            .hover(move |s| s.bg(palette.bg_control_hover))
                            .tooltip(build_tooltip(max_title, max_body, palette))
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.set_hover(max_title.to_uppercase(), max_body, cx);
                                }
                            }))
                            .on_click(|_, window, _| window.zoom_window())
                            .child(icons::caption_maximize(is_max, palette.text_secondary)),
                    )
                    .child(
                        div()
                            .id("setup-win-close")
                            .w(tokens::CAPTION_BTN_W)
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .tooltip(build_tooltip(close_title, close_body, palette))
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.set_hover(close_title.to_uppercase(), close_body, cx);
                                }
                            }))
                            .when(locked, |d| {
                                d.text_color(palette.text_disabled)
                                    .bg(palette.bg_control_disabled)
                            })
                            .when(!locked, |d| {
                                d.text_color(palette.text_secondary)
                                    .cursor_pointer()
                                    .window_control_area(WindowControlArea::Close)
                                    .hover(move |s| {
                                        s.bg(palette.danger).text_color(palette.text_white)
                                    })
                                    .on_click(|_, window, _| window.remove_window())
                            })
                            .child("×"),
                    ),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Left 176px Vertical Numbered Step Rail
    // -------------------------------------------------------------------------

    fn render_step_rail(&self, p: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let palette = *p;
        let destructive = self.flow == WizardFlow::Uninstall;

        let rail_items: Vec<(&'static str, &'static str, RailState)> = match self.flow {
            WizardFlow::Install => {
                let s1 = if self.stage == WizardStage::Mode {
                    RailState::Active
                } else {
                    RailState::Done
                };
                let s2 = match self.stage {
                    WizardStage::Mode => RailState::Upcoming,
                    WizardStage::Options => RailState::Active,
                    WizardStage::Progress | WizardStage::Finish => {
                        if self.install_mode == InstallModeChoice::Express {
                            RailState::Skipped
                        } else {
                            RailState::Done
                        }
                    }
                    WizardStage::UninstallConfirm => RailState::Upcoming,
                };
                let s3 = match self.stage {
                    WizardStage::Progress => RailState::Active,
                    WizardStage::Finish => RailState::Done,
                    _ => RailState::Upcoming,
                };
                let s4 = if self.stage == WizardStage::Finish {
                    RailState::Active
                } else {
                    RailState::Upcoming
                };
                vec![
                    (
                        "Mode",
                        "Choose Express for 1-click recommended defaults or Custom to pick folders and startup options.",
                        s1,
                    ),
                    (
                        "Options",
                        "Customize install folder, data folder, Windows startup, taskbar auto-hide, shortcuts, and starting idle timer.",
                        s2,
                    ),
                    (
                        "Install",
                        "Copy OLEDProtect.exe to your per-user folder, write settings, register startup, and launch the 0 MB VRAM tray daemon.",
                        s3,
                    ),
                    (
                        "Finish",
                        "Confirm installation succeeded and optionally open OLEDProtect Settings right away.",
                        s4,
                    ),
                ]
            }
            WizardFlow::Uninstall => {
                let s1 = if self.stage == WizardStage::UninstallConfirm {
                    RailState::Active
                } else {
                    RailState::Done
                };
                let s2 = match self.stage {
                    WizardStage::Progress => RailState::Active,
                    WizardStage::Finish => RailState::Done,
                    _ => RailState::Upcoming,
                };
                let s3 = if self.stage == WizardStage::Finish {
                    RailState::Active
                } else {
                    RailState::Upcoming
                };
                vec![
                    (
                        "Confirm",
                        "Choose whether to restore your pre-install Windows taskbar state and whether to delete saved settings.",
                        s1,
                    ),
                    (
                        "Remove",
                        "Stop OLEDProtect, remove the Task Scheduler startup entry, restore taskbar state, and delete files cleanly.",
                        s2,
                    ),
                    (
                        "Finish",
                        "Verify OLEDProtect and all per-user Windows entries have been cleanly removed.",
                        s3,
                    ),
                ]
            }
        };

        let active_bar_color = if destructive {
            palette.danger
        } else {
            palette.accent
        };
        let active_soft_color = if destructive {
            palette.danger_soft
        } else {
            palette.accent_soft
        };
        let active_border_color = if destructive {
            palette.danger_border
        } else {
            palette.accent_border
        };

        let total = rail_items.len();
        let mut steps_col = div().flex().flex_col().w_full();

        for (idx, (label, tip, state)) in rail_items.into_iter().enumerate() {
            let num_str = (idx + 1).to_string();
            let item_id = SharedString::from(format!("setup-rail-step-{idx}"));
            let is_active = state == RailState::Active;
            let is_done = state == RailState::Done;
            let is_skipped = state == RailState::Skipped;

            let circle = div()
                .w(tokens::SETUP_STEP_CIRCLE)
                .h(tokens::SETUP_STEP_CIRCLE)
                .rounded_full()
                .border_1()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .flex_shrink_0()
                .when(is_done, |d| {
                    d.bg(palette.success_soft)
                        .border_color(palette.success_border)
                        .text_color(palette.success)
                        .child("✓")
                })
                .when(is_active, |d| {
                    d.bg(active_soft_color)
                        .border_color(active_bar_color)
                        .text_color(active_bar_color)
                        .child(num_str.clone())
                })
                .when(is_skipped, |d| {
                    d.bg(palette.bg_control_disabled)
                        .border_color(palette.border_hairline)
                        .text_color(palette.text_disabled)
                        .child("–")
                })
                .when(state == RailState::Upcoming, |d| {
                    d.bg(palette.bg_control)
                        .border_color(palette.border_subtle)
                        .text_color(palette.text_tertiary)
                        .child(num_str)
                });

            let label_color = if is_active {
                palette.text_primary
            } else if is_done {
                palette.text_secondary
            } else if is_skipped {
                palette.text_disabled
            } else {
                palette.text_tertiary
            };

            steps_col = steps_col.child(
                div()
                    .id(item_id)
                    .relative()
                    .w_full()
                    .px(px(14.0))
                    .py(px(7.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .when(is_active, |d| {
                        d.bg(active_soft_color)
                            .border_t_1()
                            .border_b_1()
                            .border_color(active_border_color)
                    })
                    .tooltip(build_tooltip(label, tip, palette))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.set_hover(label.to_uppercase(), tip, cx);
                        }
                    }))
                    .when(is_active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(4.0))
                                .bottom(px(4.0))
                                .w(px(3.0))
                                .rounded_r(px(2.0))
                                .bg(active_bar_color),
                        )
                    })
                    .child(circle)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if is_active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(label_color)
                                    .child(label),
                            )
                            .when(is_skipped, |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(palette.text_disabled)
                                        .child("Express"),
                                )
                            }),
                    ),
            );

            if idx + 1 < total {
                steps_col = steps_col.child(div().pl(px(24.0)).py(px(1.0)).child(
                    div().w(px(2.0)).h(px(14.0)).rounded_full().bg(if is_done {
                        palette.step_connector_done
                    } else {
                        palette.border_hairline
                    }),
                ));
            }
        }

        let no_admin_title = "No Admin Required";
        let no_admin_body = "Installs strictly per-user under %LOCALAPPDATA% with zero UAC elevation, zero HKLM registry writes, and clean removal via Windows Settings -> Apps.";

        div()
            .w(tokens::SETUP_RAIL_W)
            .h_full()
            .bg(palette.bg_rail)
            .border_r_1()
            .border_color(palette.border_subtle)
            .py(px(14.0))
            .flex()
            .flex_col()
            .justify_between()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .px(px(14.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_tertiary)
                                    .child(if destructive { "UNINSTALL" } else { "SETUP" }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_tertiary)
                                    .child(format!("v{APP_VERSION}")),
                            ),
                    )
                    .child(steps_col),
            )
            .child(
                div().px(px(12.0)).child(
                    div()
                        .id("setup-no-admin-note")
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(tokens::RADIUS_CONTROL)
                        .bg(palette.bg_card_recessed)
                        .border_1()
                        .border_color(palette.border_hairline)
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .tooltip(build_tooltip(no_admin_title, no_admin_body, palette))
                        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            if *hovered {
                                this.set_hover(no_admin_title.to_uppercase(), no_admin_body, cx);
                            }
                        }))
                        .child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded_full()
                                .bg(palette.success)
                                .flex_shrink_0(),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.text_secondary)
                                .child("No admin required"),
                        ),
                ),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Stage 1: Mode Selection (Express vs Custom, Fresh or Already Installed)
    // -------------------------------------------------------------------------

    fn render_mode_stage(&self, p: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let palette = *p;
        let is_express = self.install_mode == InstallModeChoice::Express;
        let installed = self.installed_info.as_ref();

        let hero_title = if installed.is_some() {
            "OLEDProtect is installed"
        } else {
            "Install OLEDProtect"
        };
        let hero_subtitle = if installed.is_some() {
            "Update your setup, change options, or uninstall cleanly."
        } else {
            "Protect your OLED display automatically with zero background GPU usage."
        };

        let express_title = "Express";
        let express_tip = "Installs to %LOCALAPPDATA%\\Programs\\OLEDProtect with data in %LOCALAPPDATA%\\OLEDProtect, 5 min idle timer, Windows logon startup (Task Scheduler), Start Menu shortcuts, and taskbar auto-hide.";
        let custom_title = "Custom";
        let custom_tip = "Choose custom install and data folders, pick which Windows integrations to enable, optionally reset saved settings, and choose your starting idle timer.";

        let mut content = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.render_stage_header(
                hero_title,
                hero_subtitle,
                installed.map(|info| {
                    let ver = info
                        .version
                        .clone()
                        .unwrap_or_else(|| format!("v{APP_VERSION}"));
                    let tip = format!(
                        "Currently installed at {} (data folder: {}).",
                        info.install_dir.display(),
                        info.data_dir.display()
                    );
                    (ver, tip)
                }),
                &palette,
                cx,
            ))
            .child(self.render_mode_card(
                "setup-mode-express",
                express_title,
                "Recommended",
                "Use recommended folders, start with Windows, and auto-hide the taskbar.",
                express_tip,
                is_express,
                true,
                &palette,
                |this, _, cx| {
                    this.install_mode = InstallModeChoice::Express;
                    cx.notify();
                },
                cx,
            ))
            .child(self.render_mode_card(
                "setup-mode-custom",
                custom_title,
                "Advanced",
                "Choose install folders, startup options, and starting idle timer.",
                custom_tip,
                !is_express,
                false,
                &palette,
                |this, _, cx| {
                    this.install_mode = InstallModeChoice::Custom;
                    cx.notify();
                },
                cx,
            ));

        if installed.is_none() && self.embedded_payload.is_empty() {
            let dev_tip = "Running without an embedded OLEDProtect.exe payload; release builds bundle the signed payload automatically.";
            content = content.child(
                div()
                    .id("setup-no-payload-note")
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(tokens::RADIUS_CONTROL)
                    .bg(palette.warning_soft)
                    .border_1()
                    .border_color(palette.warning_border)
                    .text_xs()
                    .text_color(palette.warning)
                    .tooltip(build_tooltip("Development Build", dev_tip, palette))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.set_hover("DEVELOPMENT BUILD", dev_tip, cx);
                        }
                    }))
                    .child("Development build: bundle OLEDProtect.exe for full offline install."),
            );
        }

        content.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_mode_card(
        &self,
        id: &'static str,
        title: &'static str,
        badge: &'static str,
        subtitle: &'static str,
        explanation: &'static str,
        selected: bool,
        accent_badge: bool,
        p: &ThemePalette,
        on_select: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = *p;

        div()
            .id(id)
            .w_full()
            .p(px(14.0))
            .rounded(tokens::RADIUS_CARD)
            .bg(linear_gradient(
                180.0,
                linear_color_stop(Hsla::from(palette.bg_card_top), 0.0),
                linear_color_stop(Hsla::from(palette.bg_card_bottom), 1.0),
            ))
            .border_1()
            .cursor_pointer()
            .when(selected, |d| {
                d.border_color(palette.accent_border)
                    .shadow(palette.active_card_shadows())
            })
            .when(!selected, |d| {
                d.border_color(palette.border_hairline)
                    .shadow(palette.card_shadows())
                    .hover(move |s| s.border_color(palette.border_strong))
            })
            .tooltip(build_tooltip(title, explanation, palette))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.set_hover(title.to_uppercase(), explanation, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| on_select(this, window, cx)))
            .flex()
            .items_start()
            .gap(px(12.0))
            // Radio circle
            .child(
                div()
                    .mt(px(2.0))
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded_full()
                    .border_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .when(selected, |d| {
                        d.bg(palette.accent_soft)
                            .border_color(palette.accent)
                            .child(
                                div()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded_full()
                                    .bg(palette.accent),
                            )
                    })
                    .when(!selected, |d| {
                        d.bg(palette.bg_control).border_color(palette.border_strong)
                    }),
            )
            // Text block
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(1.5))
                                    .rounded_full()
                                    .border_1()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(accent_badge, |d| {
                                        d.bg(palette.accent_soft)
                                            .border_color(palette.accent_border)
                                            .text_color(palette.accent)
                                    })
                                    .when(!accent_badge, |d| {
                                        d.bg(palette.bg_control)
                                            .border_color(palette.border_subtle)
                                            .text_color(palette.text_secondary)
                                    })
                                    .child(badge),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(subtitle),
                    ),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Stage 2: Custom Options (Folders + 5 Checkboxes + Starting Idle Timer)
    // -------------------------------------------------------------------------

    fn render_options_stage(&self, p: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let palette = *p;
        let (install_valid, data_valid) = self.validate_folders();

        let folders_card = glass_card(
            &palette,
            vec![
                self.render_folder_field(
                    "setup-install-dir",
                    "Install folder",
                    &self.install_dir,
                    WizardInput::InstallDir,
                    install_valid.err(),
                    "Folder where OLEDProtect.exe and OLEDProtect-Setup.exe are installed. Defaults to %LOCALAPPDATA%\\Programs\\OLEDProtect.",
                    &palette,
                    cx,
                ),
                div()
                    .mx(px(14.0))
                    .h(px(1.0))
                    .bg(palette.border_subtle)
                    .into_any_element(),
                self.render_folder_field(
                    "setup-data-dir",
                    "Data folder",
                    &self.data_dir,
                    WizardInput::DataDir,
                    data_valid.err(),
                    "Folder where config.json, taskbar backup_state.json, and optional debug logs are stored. Defaults to %LOCALAPPDATA%\\OLEDProtect.",
                    &palette,
                    cx,
                ),
            ],
        );

        let checks_card = glass_card(
            &palette,
            vec![
                self.render_option_checkbox_row(
                    "setup-opt-daemon",
                    "Protection daemon",
                    Some("Required"),
                    true,
                    true,
                    "Core 0 MB VRAM Windows tray daemon and on-demand GPUI Settings window.",
                    &palette,
                    |_, _, _| {},
                    cx,
                ),
                div()
                    .mx(px(14.0))
                    .h(px(1.0))
                    .bg(palette.border_subtle)
                    .into_any_element(),
                self.render_option_checkbox_row(
                    "setup-opt-startup",
                    "Start with Windows",
                    None,
                    self.start_with_windows,
                    false,
                    "Registers a per-user Windows Task Scheduler logon task (OLEDProtect_AutoStart) with zero HKCU\\Run clutter.",
                    &palette,
                    |this, _, cx| {
                        this.start_with_windows = !this.start_with_windows;
                        cx.notify();
                    },
                    cx,
                ),
                div()
                    .mx(px(14.0))
                    .h(px(1.0))
                    .bg(palette.border_subtle)
                    .into_any_element(),
                self.render_option_checkbox_row(
                    "setup-opt-taskbar",
                    "Auto-hide taskbar",
                    None,
                    self.auto_hide_taskbar,
                    false,
                    "Backs up your current taskbar setting to backup_state.json and enables Windows taskbar auto-hide to prevent taskbar burn-in.",
                    &palette,
                    |this, _, cx| {
                        this.auto_hide_taskbar = !this.auto_hide_taskbar;
                        cx.notify();
                    },
                    cx,
                ),
                div()
                    .mx(px(14.0))
                    .h(px(1.0))
                    .bg(palette.border_subtle)
                    .into_any_element(),
                self.render_option_checkbox_row(
                    "setup-opt-shortcuts",
                    "Start Menu shortcuts",
                    None,
                    self.create_shortcuts,
                    false,
                    "Creates per-user Start Menu shortcuts for OLEDProtect and OLEDProtect Settings via native COM IShellLinkW.",
                    &palette,
                    |this, _, cx| {
                        this.create_shortcuts = !this.create_shortcuts;
                        cx.notify();
                    },
                    cx,
                ),
                div()
                    .mx(px(14.0))
                    .h(px(1.0))
                    .bg(palette.border_subtle)
                    .into_any_element(),
                self.render_option_checkbox_row(
                    "setup-opt-clean",
                    "Clean install — reset saved settings",
                    None,
                    self.clean_install,
                    false,
                    "Replaces any existing config.json in the data folder with fresh v4.0 OLEDProtect defaults.",
                    &palette,
                    |this, _, cx| {
                        this.clean_install = !this.clean_install;
                        cx.notify();
                    },
                    cx,
                ),
            ],
        );

        let idle_title = "Starting idle timer";
        let idle_tip = "Choose how long the desktop stays idle before OLEDProtect minimizes open windows. You can adjust this anytime in Settings.";

        let idle_card = glass_card(
            &palette,
            vec![
                div()
                    .id("setup-idle-timer-row")
                    .p(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .tooltip(build_tooltip(idle_title, idle_tip, palette))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.set_hover(idle_title.to_uppercase(), idle_tip, cx);
                        }
                    }))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(idle_title),
                    )
                    .child(render_segmented_bar(
                        "setup-idle-preset",
                        &IDLE_PRESET_OPTIONS,
                        Some(self.idle_preset_idx),
                        &palette,
                        Self::on_component_hover,
                        |idx, _win, cx| {
                            Self::with_wizard(cx, |this, cx| {
                                this.idle_preset_idx = idx.min(IDLE_PRESET_SECONDS.len() - 1);
                                cx.notify();
                            });
                        },
                    ))
                    .into_any_element(),
            ],
        );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(self.render_stage_header(
                "Custom Options",
                "Choose install folders, Windows options, and your starting idle timer.",
                None,
                &palette,
                cx,
            ))
            .child(folders_card)
            .child(checks_card)
            .child(idle_card)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_folder_field(
        &self,
        id: &'static str,
        label: &'static str,
        value: &str,
        target: WizardInput,
        validation_err: Option<String>,
        explanation: &'static str,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = *p;
        let is_active = self.active_input == target;
        let show_sel = is_active && self.input_selected_all && !value.is_empty();
        let display = if is_active {
            format_caret(value, self.input_cursor)
        } else if value.is_empty() {
            "Enter folder path…".to_string()
        } else {
            value.to_string()
        };

        let browse_id = SharedString::from(format!("{id}-browse"));
        let input_id = SharedString::from(format!("{id}-input"));
        let browse_title = "Browse Folder";
        let browse_tip =
            "Open the native Windows folder picker dialog without blocking the interface.";

        div()
            .p(px(11.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(label),
                    )
                    .when_some(validation_err.clone(), |d, err| {
                        d.child(div().text_xs().text_color(palette.danger_text).child(err))
                    }),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id(input_id)
                            .flex_1()
                            .min_w_0()
                            .h(px(30.0))
                            .px(px(10.0))
                            .rounded(tokens::RADIUS_CONTROL)
                            .bg(palette.bg_card_recessed)
                            .border_1()
                            .border_color(if validation_err.is_some() {
                                palette.danger_border
                            } else if is_active {
                                palette.border_focus
                            } else {
                                palette.border_subtle
                            })
                            .flex()
                            .items_center()
                            .cursor_text()
                            .tooltip(build_tooltip(label, explanation, palette))
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.set_hover(label.to_uppercase(), explanation, cx);
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.active_input = target;
                                this.input_cursor = this.active_input_buf().len();
                                this.input_selected_all = false;
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .font_family(tokens::FONT_MONO)
                                    .text_color(if value.is_empty() && !is_active {
                                        palette.text_tertiary
                                    } else {
                                        palette.text_primary
                                    })
                                    .when(show_sel, |d| {
                                        d.px(px(3.0)).rounded(px(3.0)).bg(palette.accent_soft)
                                    })
                                    .truncate()
                                    .child(display),
                            ),
                    )
                    .child(
                        div()
                            .id(browse_id)
                            .h(px(30.0))
                            .px(px(11.0))
                            .rounded(tokens::RADIUS_CONTROL)
                            .bg(palette.bg_control)
                            .border_1()
                            .border_color(palette.border_strong)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if self.browse_busy {
                                palette.text_disabled
                            } else {
                                palette.text_primary
                            })
                            .flex_shrink_0()
                            .when(!self.browse_busy, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(palette.bg_control_hover))
                            })
                            .tooltip(build_tooltip(browse_title, browse_tip, palette))
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.set_hover(browse_title.to_uppercase(), browse_tip, cx);
                                }
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.browse_folder(target, cx);
                            }))
                            .child("Browse…"),
                    ),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_option_checkbox_row(
        &self,
        id: &'static str,
        label: &'static str,
        badge: Option<&'static str>,
        checked: bool,
        locked: bool,
        explanation: &'static str,
        p: &ThemePalette,
        on_toggle: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = *p;

        div()
            .id(id)
            .w_full()
            .px(px(12.0))
            .py(px(9.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .when(!locked, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(palette.bg_row_hover))
            })
            .tooltip(build_tooltip(label, explanation, palette))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.set_hover(label.to_uppercase(), explanation, cx);
                }
            }))
            .when(!locked, |d| {
                d.on_click(cx.listener(move |this, _, window, cx| on_toggle(this, window, cx)))
            })
            .child(render_checkbox(checked, locked, &palette))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if locked {
                                palette.text_secondary
                            } else {
                                palette.text_primary
                            })
                            .child(label),
                    )
                    .when_some(badge, |d, b| {
                        d.child(
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(palette.bg_control)
                                .border_1()
                                .border_color(palette.border_subtle)
                                .text_xs()
                                .text_color(palette.text_tertiary)
                                .child(b),
                        )
                    }),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Stage 1 (Uninstall Mode): Confirm Removal Options
    // -------------------------------------------------------------------------

    fn render_uninstall_confirm_stage(
        &self,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = *p;

        let checks_card = glass_card(
            &palette,
            vec![
                self.render_option_checkbox_row(
                    "setup-uninst-taskbar",
                    "Restore Windows taskbar",
                    None,
                    self.restore_taskbar,
                    false,
                    "Restores your pre-install Windows taskbar auto-hide setting recorded in backup_state.json.",
                    &palette,
                    |this, _, cx| {
                        this.restore_taskbar = !this.restore_taskbar;
                        cx.notify();
                    },
                    cx,
                ),
                div()
                    .mx(px(14.0))
                    .h(px(1.0))
                    .bg(palette.border_subtle)
                    .into_any_element(),
                self.render_option_checkbox_row(
                    "setup-uninst-data",
                    "Remove saved settings",
                    None,
                    self.remove_data,
                    false,
                    "Permanently deletes your data folder including config.json, custom app rules, and any optional debug log.",
                    &palette,
                    |this, _, cx| {
                        this.remove_data = !this.remove_data;
                        cx.notify();
                    },
                    cx,
                ),
            ],
        );

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.render_stage_header(
                "Uninstall OLEDProtect",
                "Remove the app and restore your Windows settings.",
                None,
                &palette,
                cx,
            ))
            .child(checks_card)
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Stage 3: Progress (Smooth 8px Bar + Collapsible Show Details Drawer)
    // -------------------------------------------------------------------------

    fn render_progress_stage(&self, p: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let palette = *p;
        let destructive = self.flow == WizardFlow::Uninstall;
        let has_error = self.error_message.is_some();

        let title = if has_error {
            if destructive {
                "Removal failed"
            } else {
                "Installation failed"
            }
        } else if destructive {
            "Removing OLEDProtect"
        } else {
            "Installing OLEDProtect"
        };

        let bar_fill = if has_error || destructive {
            linear_gradient(
                90.0,
                linear_color_stop(Hsla::from(palette.danger), 0.0),
                linear_color_stop(Hsla::from(palette.danger_hover), 1.0),
            )
        } else {
            linear_gradient(
                90.0,
                linear_color_stop(Hsla::from(palette.accent_teal), 0.0),
                linear_color_stop(Hsla::from(palette.accent), 1.0),
            )
        };

        let pct = (self.progress_fraction.clamp(0.0, 1.0) * 100.0).round() as u32;
        let details_label = if self.details_expanded {
            "Hide details ▾"
        } else {
            "Show details ▸"
        };
        let details_tip = "Expand or collapse the live step-by-step progress log. Automatically expands if an error occurs.";

        let mut progress_children: Vec<AnyElement> = vec![
            div()
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if has_error {
                                    palette.danger_text
                                } else {
                                    palette.text_primary
                                })
                                .child(self.active_status_line.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(tokens::FONT_MONO)
                                .text_color(palette.text_secondary)
                                .flex_shrink_0()
                                .child(format!("{pct}%")),
                        ),
                )
                // Smooth 8px progress bar
                .child(
                    div()
                        .w_full()
                        .h(tokens::PROGRESS_BAR_H)
                        .rounded_full()
                        .bg(palette.slider_track)
                        .border_1()
                        .border_color(palette.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(self.progress_fraction.clamp(0.0, 1.0)))
                                .rounded_full()
                                .bg(bar_fill),
                        ),
                )
                .child(
                    div().flex().items_center().justify_start().child(
                        div()
                            .id("setup-toggle-details")
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(tokens::RADIUS_CHIP)
                            .bg(palette.bg_control)
                            .border_1()
                            .border_color(palette.border_subtle)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.text_secondary)
                            .cursor_pointer()
                            .hover(move |s| {
                                s.bg(palette.bg_control_hover)
                                    .text_color(palette.text_primary)
                            })
                            .tooltip(build_tooltip("Step Details", details_tip, palette))
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    this.set_hover("STEP DETAILS", details_tip, cx);
                                }
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.details_expanded = !this.details_expanded;
                                cx.notify();
                            }))
                            .child(details_label),
                    ),
                )
                .into_any_element(),
        ];

        if self.details_expanded {
            progress_children.push(
                div()
                    .mx(px(14.0))
                    .h(px(1.0))
                    .bg(palette.border_subtle)
                    .into_any_element(),
            );

            let mut list = div()
                .px(px(14.0))
                .py(px(10.0))
                .flex()
                .flex_col()
                .gap(px(7.0));

            for step in &self.steps {
                let badge = div()
                    .w(tokens::SETUP_STEP_BADGE_SIZE)
                    .h(tokens::SETUP_STEP_BADGE_SIZE)
                    .rounded_full()
                    .border_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .flex_shrink_0()
                    .when(step.phase == StepPhase::Done, |d| {
                        d.bg(palette.success_soft)
                            .border_color(palette.success_border)
                            .text_color(palette.success)
                            .child("✓")
                    })
                    .when(step.phase == StepPhase::Running, |d| {
                        d.bg(if destructive {
                            palette.danger_soft
                        } else {
                            palette.accent_soft
                        })
                        .border_color(if destructive {
                            palette.danger_border
                        } else {
                            palette.accent_border
                        })
                        .child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded_full()
                                .bg(if destructive {
                                    palette.danger
                                } else {
                                    palette.accent
                                }),
                        )
                    })
                    .when(step.phase == StepPhase::Failed, |d| {
                        d.bg(palette.danger_soft)
                            .border_color(palette.danger_border)
                            .text_color(palette.danger_text)
                            .child("!")
                    })
                    .when(step.phase == StepPhase::Pending, |d| {
                        d.bg(palette.bg_control_disabled)
                            .border_color(palette.border_hairline)
                            .child(
                                div()
                                    .w(px(4.0))
                                    .h(px(4.0))
                                    .rounded_full()
                                    .bg(palette.text_disabled),
                            )
                    });

                let text_color = match step.phase {
                    StepPhase::Running => palette.text_primary,
                    StepPhase::Done => palette.text_secondary,
                    StepPhase::Failed => palette.danger_text,
                    StepPhase::Pending => palette.text_tertiary,
                };

                list = list.child(
                    div().flex().items_start().gap(px(8.0)).child(badge).child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if step.phase == StepPhase::Running {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(text_color)
                                    .child(step.label.clone()),
                            )
                            .when_some(step.detail.clone(), |d, detail| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(if step.phase == StepPhase::Failed {
                                            palette.danger_text
                                        } else {
                                            palette.text_tertiary
                                        })
                                        .child(detail),
                                )
                            }),
                    ),
                );
            }
            progress_children.push(list.into_any_element());
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.render_stage_header(
                title,
                if has_error {
                    "Review the step details below, then go back or close setup."
                } else {
                    "Please wait while OLEDProtect completes each step."
                },
                None,
                &palette,
                cx,
            ))
            .child(glass_card(&palette, progress_children))
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Stage 4: Finish Screen
    // -------------------------------------------------------------------------

    fn render_finish_stage(&self, p: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let palette = *p;
        let is_install = self.flow == WizardFlow::Install;

        let title = if is_install {
            "OLEDProtect is ready."
        } else {
            "OLEDProtect was removed."
        };
        let subtitle = if is_install {
            "Protection is running quietly in your system tray."
        } else {
            "All application files and startup entries were cleaned up."
        };
        let medal_tip = if is_install {
            "OLEDProtect installed cleanly under your user profile and started the 0 MB VRAM tray daemon."
        } else {
            "OLEDProtect has been uninstalled cleanly with zero leftover tasks or shortcuts."
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(glass_card(
                &palette,
                vec![
                    div()
                        .p(px(22.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .id("setup-finish-medallion")
                                .w(px(48.0))
                                .h(px(48.0))
                                .rounded_full()
                                .bg(palette.success_soft)
                                .border_1()
                                .border_color(palette.success_border)
                                .shadow(palette.accent_glow_shadow())
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.success)
                                .tooltip(build_tooltip(title, medal_tip, palette))
                                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                    if *hovered {
                                        this.set_hover(title.to_uppercase(), medal_tip, cx);
                                    }
                                }))
                                .child("✓"),
                        )
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child(subtitle),
                        )
                        .into_any_element(),
                ],
            ))
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Shared Stage Header with Optional Installed Version Pill
    // -------------------------------------------------------------------------

    fn render_stage_header(
        &self,
        title: &'static str,
        subtitle: &'static str,
        badge: Option<(String, String)>,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = *p;

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(title),
                    )
                    .when_some(badge, |d, (label, tip)| {
                        let tip_hover = tip.clone();
                        let label_hover = label.clone();
                        d.child(
                            div()
                                .id("setup-installed-version-pill")
                                .tooltip(build_tooltip_owned(
                                    format!("Installed {label}"),
                                    tip,
                                    palette,
                                ))
                                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                    if *hovered {
                                        this.set_hover(
                                            format!("INSTALLED {}", label_hover.to_uppercase()),
                                            tip_hover.clone(),
                                            cx,
                                        );
                                    }
                                }))
                                .child(status_pill(
                                    label,
                                    palette.success,
                                    palette.success_soft,
                                    palette.success_border,
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(subtitle),
            )
            .into_any_element()
    }

    // -------------------------------------------------------------------------
    // Pinned Footer Bar (Strictly Outside Scroll)
    // -------------------------------------------------------------------------

    fn render_footer(&self, p: &ThemePalette, cx: &mut Context<Self>) -> AnyElement {
        let palette = *p;
        let mut left = div().flex().items_center().gap(px(8.0));
        let mut right = div().flex().items_center().gap(px(8.0));

        match self.stage {
            WizardStage::Mode => {
                if self.installed_info.is_some() {
                    left = left.child(self.render_button(
                        "setup-btn-uninstall-entry",
                        "Uninstall…",
                        ButtonStyle::DangerGhost,
                        false,
                        "Remove OLEDProtect, its startup entry, and optionally restore your Windows taskbar.",
                        &palette,
                        |this, _, cx| {
                            this.confirm_uninstall_modal = true;
                            cx.notify();
                        },
                        cx,
                    ));
                }

                right = right.child(self.render_button(
                    "setup-btn-cancel",
                    "Cancel",
                    ButtonStyle::Secondary,
                    false,
                    "Exit setup without making any changes.",
                    &palette,
                    |_, window, _| window.remove_window(),
                    cx,
                ));

                if self.install_mode == InstallModeChoice::Express {
                    right = right.child(self.render_button(
                        "setup-btn-express-install",
                        "Install",
                        ButtonStyle::Primary,
                        false,
                        "Start Express installation immediately using recommended folders and settings.",
                        &palette,
                        |this, _, cx| this.start_install(cx),
                        cx,
                    ));
                } else {
                    right = right.child(self.render_button(
                        "setup-btn-custom-next",
                        "Next",
                        ButtonStyle::Primary,
                        false,
                        "Continue to Custom Options to choose install folders and startup preferences.",
                        &palette,
                        |this, _, cx| {
                            this.stage = WizardStage::Options;
                            cx.notify();
                        },
                        cx,
                    ));
                }
            }
            WizardStage::Options => {
                let (inst_res, data_res) = self.validate_folders();
                let invalid = inst_res.is_err() || data_res.is_err();

                left = left.child(self.render_button(
                    "setup-btn-back-mode",
                    "Back",
                    ButtonStyle::Secondary,
                    false,
                    "Return to Express vs Custom mode selection.",
                    &palette,
                    |this, _, cx| {
                        this.active_input = WizardInput::None;
                        this.stage = WizardStage::Mode;
                        cx.notify();
                    },
                    cx,
                ));

                right = right
                    .child(self.render_button(
                        "setup-btn-cancel-opt",
                        "Cancel",
                        ButtonStyle::Secondary,
                        false,
                        "Exit setup without installing OLEDProtect.",
                        &palette,
                        |_, window, _| window.remove_window(),
                        cx,
                    ))
                    .child(self.render_button(
                        "setup-btn-custom-install",
                        "Install",
                        ButtonStyle::Primary,
                        invalid,
                        if invalid {
                            "Fix the highlighted folder path before starting installation."
                        } else {
                            "Begin installing OLEDProtect with your selected custom options."
                        },
                        &palette,
                        |this, _, cx| this.start_install(cx),
                        cx,
                    ));
            }
            WizardStage::UninstallConfirm => {
                if !self.started_in_uninstall {
                    left = left.child(self.render_button(
                        "setup-btn-uninst-back",
                        "Back",
                        ButtonStyle::Secondary,
                        false,
                        "Return to Install / Update mode selection.",
                        &palette,
                        |this, _, cx| {
                            this.flow = WizardFlow::Install;
                            this.stage = WizardStage::Mode;
                            cx.notify();
                        },
                        cx,
                    ));
                }

                right = right
                    .child(self.render_button(
                        "setup-btn-uninst-cancel",
                        "Cancel",
                        ButtonStyle::Secondary,
                        false,
                        "Keep OLEDProtect installed and close this window.",
                        &palette,
                        |_, window, _| window.remove_window(),
                        cx,
                    ))
                    .child(self.render_button(
                        "setup-btn-uninst-run",
                        "Uninstall",
                        ButtonStyle::Danger,
                        false,
                        "Stop OLEDProtect and remove it using the options selected above.",
                        &palette,
                        |this, _, cx| this.start_uninstall(cx),
                        cx,
                    ));
            }
            WizardStage::Progress => {
                if self.in_progress {
                    left = left.child(
                        div()
                            .text_xs()
                            .text_color(palette.text_tertiary)
                            .child("Working…"),
                    );
                } else {
                    left = left.child(self.render_button(
                        "setup-btn-err-back",
                        "Back",
                        ButtonStyle::Secondary,
                        false,
                        "Return to the previous screen to adjust options and retry.",
                        &palette,
                        |this, _, cx| {
                            this.error_message = None;
                            this.stage = match this.flow {
                                WizardFlow::Install => {
                                    if this.install_mode == InstallModeChoice::Custom {
                                        WizardStage::Options
                                    } else {
                                        WizardStage::Mode
                                    }
                                }
                                WizardFlow::Uninstall => WizardStage::UninstallConfirm,
                            };
                            cx.notify();
                        },
                        cx,
                    ));
                    right = right.child(self.render_button(
                        "setup-btn-err-close",
                        "Close",
                        ButtonStyle::Secondary,
                        false,
                        "Close OLEDProtect Setup.",
                        &palette,
                        |_, window, _| window.remove_window(),
                        cx,
                    ));
                }
            }
            WizardStage::Finish => {
                if self.flow == WizardFlow::Install {
                    right = right
                        .child(self.render_button(
                            "setup-btn-finish-close",
                            "Close",
                            ButtonStyle::Secondary,
                            false,
                            "Close setup while OLEDProtect runs quietly in your system tray.",
                            &palette,
                            |_, window, _| window.remove_window(),
                            cx,
                        ))
                        .child(self.render_button(
                            "setup-btn-open-app",
                            "Open OLEDProtect",
                            ButtonStyle::Primary,
                            false,
                            "Launch the OLEDProtect Settings window and close Setup.",
                            &palette,
                            |this, window, _| this.launch_installed_and_close(window),
                            cx,
                        ));
                } else {
                    right = right.child(self.render_button(
                        "setup-btn-uninst-close",
                        "Close",
                        ButtonStyle::Primary,
                        false,
                        "Close OLEDProtect Uninstall.",
                        &palette,
                        |_, window, _| window.remove_window(),
                        cx,
                    ));
                }
            }
        }

        div()
            .w_full()
            .bg(palette.bg_stage)
            .border_t_1()
            .border_color(palette.border_subtle)
            .px(px(20.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .child(left)
            .child(right)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_button(
        &self,
        id: &'static str,
        label: &'static str,
        style: ButtonStyle,
        disabled: bool,
        explanation: &'static str,
        p: &ThemePalette,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = *p;

        div()
            .id(id)
            .h(tokens::SETUP_CTA_H)
            .px(px(16.0))
            .rounded(tokens::RADIUS_CONTROL)
            .border_1()
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .tooltip(build_tooltip(label, explanation, palette))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.set_hover(label.to_uppercase(), explanation, cx);
                }
            }))
            .when(disabled, |d| {
                d.bg(palette.bg_control_disabled)
                    .border_color(palette.border_hairline)
                    .text_color(palette.text_disabled)
            })
            .when(!disabled, |d| {
                let d = d
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)));
                match style {
                    ButtonStyle::Primary => d
                        .bg(palette.accent)
                        .border_color(palette.accent)
                        .text_color(palette.text_on_accent)
                        .shadow(palette.accent_glow_shadow())
                        .hover(move |s| s.bg(palette.accent_hover)),
                    ButtonStyle::Secondary => d
                        .bg(palette.bg_control)
                        .border_color(palette.border_strong)
                        .text_color(palette.text_primary)
                        .hover(move |s| s.bg(palette.bg_control_hover)),
                    ButtonStyle::Danger => d
                        .bg(palette.danger)
                        .border_color(palette.danger_border)
                        .text_color(palette.text_white)
                        .shadow(palette.danger_glow_shadow())
                        .hover(move |s| s.bg(palette.danger_hover)),
                    ButtonStyle::DangerGhost => d
                        .bg(palette.danger_soft)
                        .border_color(palette.danger_border)
                        .text_color(palette.danger_text)
                        .hover(move |s| s.bg(palette.danger).text_color(palette.text_white)),
                }
            })
            .child(label)
            .into_any_element()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonStyle {
    Primary,
    Secondary,
    Danger,
    DangerGhost,
}

impl Render for SetupWizard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = ThemePalette::oled();
        let destructive = self.flow == WizardFlow::Uninstall;

        let stage_body = match self.stage {
            WizardStage::Mode => self.render_mode_stage(&palette, cx),
            WizardStage::Options => self.render_options_stage(&palette, cx),
            WizardStage::UninstallConfirm => self.render_uninstall_confirm_stage(&palette, cx),
            WizardStage::Progress => self.render_progress_stage(&palette, cx),
            WizardStage::Finish => self.render_finish_stage(&palette, cx),
        };

        let modal_overlay = if self.confirm_uninstall_modal {
            Some(render_confirm_modal(
                "Uninstall OLEDProtect?",
                "This will stop OLEDProtect and open the Uninstall options so you can restore your taskbar and remove application files.",
                "Continue to Uninstall",
                &palette,
                |_win, cx| {
                    Self::with_wizard(cx, |this, cx| {
                        this.confirm_uninstall_modal = false;
                        cx.notify();
                    });
                },
                |_win, cx| {
                    Self::with_wizard(cx, |this, cx| {
                        this.confirm_uninstall_modal = false;
                        this.flow = WizardFlow::Uninstall;
                        this.stage = WizardStage::UninstallConfirm;
                        cx.notify();
                    });
                },
                Self::on_component_hover,
            ))
        } else {
            None
        };

        div()
            .relative()
            .size_full()
            .bg(palette.bg_window)
            .text_color(palette.text_primary)
            .font_family(tokens::FONT_TEXT)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.render_wizard_titlebar(window, &palette, cx))
            // 2-column body: Left 176px step rail + Right Pure #000000 OLED stage & pinned footer
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(self.render_step_rail(&palette, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .bg(palette.bg_stage)
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            // Subtle top hero ambient gradient tint + scrollable stage content
                            .child(
                                div()
                                    .id("setup-stage-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .bg(linear_gradient(
                                        180.0,
                                        linear_color_stop(
                                            palette.wizard_hero_tint(destructive),
                                            0.0,
                                        ),
                                        linear_color_stop(palette.transparent(), 0.35),
                                    ))
                                    .px(px(20.0))
                                    .py(px(16.0))
                                    .child(stage_body),
                            )
                            // Pinned footer strictly outside scroll
                            .child(self.render_footer(&palette, cx)),
                    ),
            )
            // Shared non-truncated Hover Inspector Dock
            .child(render_inspector_dock(&self.hover, &palette))
            .when_some(modal_overlay, |d, modal| d.child(modal))
    }
}

fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut pos = idx.min(s.len());
    while pos > 0 && !s.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let pos = clamp_char_boundary(s, idx);
    s[..pos]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let pos = clamp_char_boundary(s, idx);
    if pos >= s.len() {
        return s.len();
    }
    s[pos..]
        .chars()
        .next()
        .map(|c| pos + c.len_utf8())
        .unwrap_or(s.len())
}

fn delete_word_before_cursor(buf: &mut String, cursor: &mut usize) {
    let end = clamp_char_boundary(buf, *cursor);
    if end == 0 {
        *cursor = 0;
        return;
    }
    let mut start = end;
    while start > 0 {
        let prev = prev_char_boundary(buf, start);
        if buf[prev..start].chars().all(|c| c.is_whitespace()) {
            start = prev;
        } else {
            break;
        }
    }
    while start > 0 {
        let prev = prev_char_boundary(buf, start);
        if buf[prev..start].chars().all(|c| !c.is_whitespace()) {
            start = prev;
        } else {
            break;
        }
    }
    buf.drain(start..end);
    *cursor = start;
}

fn format_caret(text: &str, cursor: usize) -> String {
    let pos = clamp_char_boundary(text, cursor);
    let mut out = String::with_capacity(text.len() + 1);
    out.push_str(&text[..pos]);
    out.push('|');
    out.push_str(&text[pos..]);
    out
}
