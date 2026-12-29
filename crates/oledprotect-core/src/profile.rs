// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// Runtime execution profile distinguishing Installed (OLEDProtect.exe) from Standalone Portable
// (OLEDProtect-Portable.exe), isolating paths, Win32 mutexes, window classes, and shared memory.

use std::path::PathBuf;

pub const APP_VERSION: &str = match option_env!("OLEDPROTECT_BUILD_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => env!("CARGO_PKG_VERSION"),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Installed,
    Portable,
}

#[derive(Debug, Clone)]
pub struct RuntimeProfile {
    pub mode: AppMode,
    pub exe_dir: PathBuf,
    pub exe_stem: String,
    pub install_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub debug_log_path: PathBuf,
    pub backup_state_path: Option<PathBuf>,
    pub debug_cli: bool,
}

impl RuntimeProfile {
    /// Resolves the runtime profile for the specified compile-time mode and optional CLI overrides.
    pub fn resolve(mode: AppMode, config_override: Option<PathBuf>, debug_cli: bool) -> Self {
        let current_exe = std::env::current_exe().ok();
        let exe_dir = current_exe
            .as_ref()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let exe_stem = current_exe
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| match mode {
                AppMode::Installed => "OLEDProtect".to_string(),
                AppMode::Portable => "OLEDProtect-Portable".to_string(),
            });

        match mode {
            AppMode::Installed => {
                let (install_dir, data_dir) = resolve_installed_dirs();
                let config_path = config_override.unwrap_or_else(|| data_dir.join("config.json"));
                let debug_log_path = data_dir.join("oledprotect-debug.log");
                let backup_state_path = Some(data_dir.join("backup_state.json"));
                Self {
                    mode,
                    exe_dir,
                    exe_stem,
                    install_dir,
                    data_dir,
                    config_path,
                    debug_log_path,
                    backup_state_path,
                    debug_cli,
                }
            }
            AppMode::Portable => {
                let config_path = config_override
                    .unwrap_or_else(|| exe_dir.join(format!("{exe_stem}.config.json")));
                let debug_log_path = exe_dir.join(format!("{exe_stem}.debug.log"));
                Self {
                    mode,
                    exe_dir: exe_dir.clone(),
                    exe_stem,
                    install_dir: exe_dir.clone(),
                    data_dir: exe_dir,
                    config_path,
                    debug_log_path,
                    backup_state_path: None,
                    debug_cli,
                }
            }
        }
    }

    pub fn is_portable(&self) -> bool {
        self.mode == AppMode::Portable
    }

    pub fn allow_os_integration(&self) -> bool {
        self.mode == AppMode::Installed
    }

    pub fn single_instance_mutex(&self) -> &'static str {
        match self.mode {
            AppMode::Installed => r"Local\OLEDProtect_SingleInstance",
            AppMode::Portable => r"Local\OLEDProtect_SingleInstance_Portable",
        }
    }

    pub fn settings_mutex(&self) -> &'static str {
        match self.mode {
            AppMode::Installed => r"Local\OLEDProtect_SettingsWindow",
            AppMode::Portable => r"Local\OLEDProtect_SettingsWindow_Portable",
        }
    }

    pub fn tray_wnd_class(&self) -> &'static str {
        match self.mode {
            AppMode::Installed => "OLEDProtectTrayHostWnd",
            AppMode::Portable => "OLEDProtectTrayHostWnd_Portable",
        }
    }

    pub fn raw_input_wnd_class(&self) -> &'static str {
        match self.mode {
            AppMode::Installed => "OLEDProtectRawInputSinkWnd",
            AppMode::Portable => "OLEDProtectRawInputSinkWnd_Portable",
        }
    }

    pub fn shm_mapping_name(&self) -> &'static str {
        match self.mode {
            AppMode::Installed => r"Local\OLEDProtect_RuntimeState",
            AppMode::Portable => r"Local\OLEDProtect_RuntimeState_Portable",
        }
    }

    pub fn window_title(&self) -> &'static str {
        match self.mode {
            AppMode::Installed => "OLEDProtect",
            AppMode::Portable => "OLEDProtect Portable",
        }
    }

    pub fn app_id(&self) -> &'static str {
        match self.mode {
            AppMode::Installed => "OLEDProtect",
            AppMode::Portable => "OLEDProtect-Portable",
        }
    }

    pub fn expected_process_stem(&self) -> &'static str {
        match self.mode {
            AppMode::Installed => "oledprotect",
            AppMode::Portable => "oledprotect-portable",
        }
    }
}

pub fn default_install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return PathBuf::from(local).join("Programs").join("OLEDProtect");
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return PathBuf::from(local).join("OLEDProtect");
    }
    default_install_dir()
}

fn resolve_installed_dirs() -> (PathBuf, PathBuf) {
    let install_dir = crate::installer::recorded_install_dir().unwrap_or_else(default_install_dir);
    let data_dir = crate::installer::recorded_data_dir().unwrap_or_else(default_data_dir);
    (install_dir, data_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_and_portable_namespaces_are_strictly_disjoint() {
        let inst = RuntimeProfile::resolve(AppMode::Installed, None, false);
        let port = RuntimeProfile::resolve(AppMode::Portable, None, false);
        assert!(inst.allow_os_integration());
        assert!(!port.allow_os_integration());
        assert!(port.backup_state_path.is_none());
        assert_ne!(inst.single_instance_mutex(), port.single_instance_mutex());
        assert_ne!(inst.settings_mutex(), port.settings_mutex());
        assert_ne!(inst.tray_wnd_class(), port.tray_wnd_class());
        assert_ne!(inst.raw_input_wnd_class(), port.raw_input_wnd_class());
        assert_ne!(inst.shm_mapping_name(), port.shm_mapping_name());
        assert_ne!(inst.window_title(), port.window_title());
    }
}
