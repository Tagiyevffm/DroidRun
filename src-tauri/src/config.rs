use crate::models::DEFAULT_AVD;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub sdk_path: Option<String>,
    pub scrcpy_path: Option<String>,
    pub avd_name: String,
    pub ram_mb: u32,
    pub cpu_cores: u32,
    pub gpu_mode: String,
    pub display_width: u32,
    pub display_height: u32,
    pub display_dpi: u32,
    pub max_sessions: usize,
    /// Stop the Android runtime when no app windows remain. 0 disables this.
    pub idle_stop_minutes: u32,
    pub network_isolation: bool,
    pub allow_single_display_fallback: bool,
    pub auto_launch_from_explorer: bool,
    pub telemetry: bool,
    pub log_level: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sdk_path: None,
            scrcpy_path: None,
            avd_name: DEFAULT_AVD.to_string(),
            ram_mb: 2048,
            cpu_cores: 2,
            gpu_mode: "auto".to_string(),
            display_width: 900,
            display_height: 1600,
            display_dpi: 240,
            max_sessions: 3,
            idle_stop_minutes: 5,
            network_isolation: false,
            allow_single_display_fallback: true,
            auto_launch_from_explorer: true,
            telemetry: false,
            log_level: "info".to_string(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        let mut config = std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Config>(&raw).ok())
            .unwrap_or_default();
        config.normalize();
        config
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn normalize(&mut self) {
        self.ram_mb = self.ram_mb.clamp(1024, 8192);
        self.cpu_cores = self.cpu_cores.clamp(1, 8);
        self.display_width = self.display_width.clamp(480, 2560);
        self.display_height = self.display_height.clamp(480, 2560);
        self.display_dpi = self.display_dpi.clamp(120, 640);
        self.max_sessions = self.max_sessions.clamp(1, 6);
        self.idle_stop_minutes = self.idle_stop_minutes.min(240);
        if !matches!(self.gpu_mode.as_str(), "auto" | "host" | "swiftshader") {
            self.gpu_mode = "auto".to_string();
        }
        if self.avd_name.trim().is_empty() {
            self.avd_name = DEFAULT_AVD.to_string();
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub log_dir: PathBuf,
    pub apps_file: PathBuf,
    pub sdk_dir: PathBuf,
    pub avd_dir: PathBuf,
    pub tools_dir: PathBuf,
    pub icon_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> anyhow::Result<Self> {
        // Keep mutable data in a subdirectory: the NSIS installer places the
        // executable under %LOCALAPPDATA%\DroidRun, and mixing runtime data with
        // installed application files makes upgrades and uninstalls unsafe.
        let base = dirs::data_local_dir()
            .ok_or_else(|| anyhow::anyhow!("Windows application data directory is unavailable"))?
            .join("DroidRun")
            .join("data");
        let data_dir = base.clone();
        let log_dir = base.join("logs");
        let sdk_dir = base.join("android-sdk");
        let avd_dir = base.join("avd");
        let tools_dir = base.join("tools");
        let icon_dir = base.join("icons");
        let cache_dir = base.join("cache");
        for dir in [
            &data_dir, &log_dir, &sdk_dir, &avd_dir, &tools_dir, &icon_dir, &cache_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Self {
            config_file: data_dir.join("config.json"),
            apps_file: data_dir.join("apps.json"),
            data_dir,
            log_dir,
            sdk_dir,
            avd_dir,
            tools_dir,
            icon_dir,
            cache_dir,
        })
    }
}
