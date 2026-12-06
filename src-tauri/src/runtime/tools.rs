use crate::config::{AppPaths, Config};
use crate::models::{SetupComponents, SetupPaths};
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use super::adb::{hide_console_std, CREATE_NO_WINDOW};

#[derive(Debug, Clone)]
pub struct Toolchain {
    pub sdk_root: PathBuf,
    pub adb: Option<PathBuf>,
    pub emulator: Option<PathBuf>,
    pub sdkmanager: Option<PathBuf>,
    pub avdmanager: Option<PathBuf>,
    pub java: Option<PathBuf>,
    pub scrcpy: Option<PathBuf>,
    pub avd_home: PathBuf,
    pub avd_config: Option<PathBuf>,
    pub system_image: bool,
    pub acceleration: bool,
    pub acceleration_detail: String,
}

impl Toolchain {
    pub fn discover(config: &Config, paths: &AppPaths) -> Self {
        let sdk_root = find_sdk_root(config, paths);
        let adb = executable(&sdk_root.join("platform-tools").join("adb.exe"));
        let emulator = executable(&sdk_root.join("emulator").join("emulator.exe"));
        let sdkmanager = find_sdk_tool(&sdk_root, "sdkmanager.bat");
        let avdmanager = find_sdk_tool(&sdk_root, "avdmanager.bat");
        let java = find_java();
        let scrcpy = find_scrcpy(config, paths);
        let system_image = sdk_root
            .join("system-images")
            .join("android-35")
            .join("google_apis")
            .join("x86_64")
            .join("system.img")
            .is_file();
        let avd_home = paths.avd_dir.clone();
        let avd_config = find_avd_config(&avd_home, &config.avd_name);
        let (acceleration, acceleration_detail) = if let Some(emulator) = emulator.as_deref() {
            check_acceleration(emulator)
        } else {
            (false, "Android Emulator is not installed".to_string())
        };
        Self {
            sdk_root,
            adb,
            emulator,
            sdkmanager,
            avdmanager,
            java,
            scrcpy,
            avd_home,
            avd_config,
            system_image,
            acceleration,
            acceleration_detail,
        }
    }

    pub fn ready(&self) -> bool {
        self.adb.is_some()
            && self.emulator.is_some()
            && self.avd_config.is_some()
            && self.scrcpy.is_some()
            && self.acceleration
    }

    pub fn missing(&self) -> Vec<String> {
        let mut missing = Vec::new();
        if self.java.is_none() {
            missing.push("Java runtime".to_string());
        }
        if self.adb.is_none() {
            missing.push("Android platform-tools (ADB)".to_string());
        }
        if self.emulator.is_none() {
            missing.push("Android Emulator".to_string());
        }
        if !self.system_image {
            missing.push("Android 15 x86_64 system image".to_string());
        }
        if self.avd_config.is_none() {
            missing.push("DroidRun Android virtual device".to_string());
        }
        if self.scrcpy.is_none() {
            missing.push("scrcpy display bridge".to_string());
        }
        if !self.acceleration {
            missing.push(format!(
                "Hardware acceleration ({})",
                self.acceleration_detail
            ));
        }
        missing
    }

    pub fn components(&self) -> SetupComponents {
        SetupComponents {
            java: self.java.is_some(),
            adb: self.adb.is_some(),
            emulator: self.emulator.is_some(),
            system_image: self.system_image,
            avd: self.avd_config.is_some(),
            scrcpy: self.scrcpy.is_some(),
            sdkmanager: self.sdkmanager.is_some(),
            whpx: self.acceleration,
            paths: SetupPaths {
                sdk: Some(self.sdk_root.display().to_string()),
                adb: self.adb.as_ref().map(|path| path.display().to_string()),
                emulator: self
                    .emulator
                    .as_ref()
                    .map(|path| path.display().to_string()),
                scrcpy: self.scrcpy.as_ref().map(|path| path.display().to_string()),
                java: self.java.as_ref().map(|path| path.display().to_string()),
                avd: self
                    .avd_config
                    .as_ref()
                    .map(|path| path.display().to_string()),
            },
        }
    }

    pub fn adb_path(&self) -> Result<PathBuf> {
        self.adb
            .clone()
            .ok_or_else(|| anyhow::anyhow!("ADB is not installed. Run the DroidRun runtime setup."))
    }

    pub fn emulator_path(&self) -> Result<PathBuf> {
        self.emulator.clone().ok_or_else(|| {
            anyhow::anyhow!("Android Emulator is not installed. Run the DroidRun runtime setup.")
        })
    }

    pub fn scrcpy_path(&self) -> Result<PathBuf> {
        self.scrcpy.clone().ok_or_else(|| {
            anyhow::anyhow!("The scrcpy display bridge is not installed. Run runtime setup.")
        })
    }

    pub fn environment(&self) -> Vec<(String, String)> {
        let mut env = vec![
            (
                "ANDROID_SDK_ROOT".to_string(),
                self.sdk_root.display().to_string(),
            ),
            (
                "ANDROID_HOME".to_string(),
                self.sdk_root.display().to_string(),
            ),
            (
                "ANDROID_AVD_HOME".to_string(),
                self.avd_home.display().to_string(),
            ),
        ];
        if let Some(java) = &self.java {
            if let Some(home) = java.parent().and_then(Path::parent) {
                env.push(("JAVA_HOME".to_string(), home.display().to_string()));
            }
        }
        env
    }
}

fn executable(path: &Path) -> Option<PathBuf> {
    path.is_file().then(|| path.to_path_buf())
}

pub fn find_sdk_root(config: &Config, paths: &AppPaths) -> PathBuf {
    let mut candidates = Vec::new();
    if let Some(configured) = config.sdk_path.as_ref().filter(|v| !v.trim().is_empty()) {
        candidates.push(PathBuf::from(configured));
    }
    for key in ["ANDROID_SDK_ROOT", "ANDROID_HOME"] {
        if let Ok(value) = std::env::var(key) {
            if !value.trim().is_empty() {
                candidates.push(PathBuf::from(value));
            }
        }
    }
    candidates.push(paths.sdk_dir.clone());
    if let Some(local) = dirs::data_local_dir() {
        candidates.push(local.join("Android").join("Sdk"));
    }
    candidates
        .into_iter()
        .find(|candidate| {
            candidate.join("platform-tools").join("adb.exe").is_file()
                || candidate.join("emulator").join("emulator.exe").is_file()
                || candidate.join("cmdline-tools").exists()
        })
        .unwrap_or_else(|| paths.sdk_dir.clone())
}

pub(crate) fn find_sdk_tool(sdk_root: &Path, tool: &str) -> Option<PathBuf> {
    let candidates = [
        sdk_root
            .join("cmdline-tools")
            .join("latest")
            .join("bin")
            .join(tool),
        sdk_root.join("cmdline-tools").join("bin").join(tool),
        sdk_root.join("tools").join("bin").join(tool),
    ];
    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Ok(entries) = std::fs::read_dir(sdk_root.join("cmdline-tools")) {
        let mut dirs = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_dir())
            .collect::<Vec<_>>();
        dirs.sort();
        dirs.reverse();
        for dir in dirs {
            let candidate = dir.join("bin").join(tool);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn find_java() -> Option<PathBuf> {
    if let Ok(home) = std::env::var("JAVA_HOME") {
        let candidate = PathBuf::from(home).join("bin").join("java.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(found) = find_on_path("java.exe") {
        return Some(found);
    }
    let candidates = [
        PathBuf::from("C:\\Program Files\\Java\\latest\\bin\\java.exe"),
        PathBuf::from("C:\\Program Files\\Eclipse Adoptium\\jdk-17\\bin\\java.exe"),
    ];
    candidates.into_iter().find(|path| path.is_file())
}

pub fn find_on_path(exe: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_scrcpy(config: &Config, paths: &AppPaths) -> Option<PathBuf> {
    if let Some(configured) = config.scrcpy_path.as_ref().filter(|v| !v.trim().is_empty()) {
        let value = PathBuf::from(configured);
        if value.is_file()
            && value
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            return Some(value);
        }
        let candidate = value.join("scrcpy.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let managed = paths.tools_dir.join("scrcpy").join("scrcpy.exe");
    if managed.is_file() {
        return Some(managed);
    }
    find_on_path("scrcpy.exe")
}

fn find_avd_config(avd_home: &Path, avd_name: &str) -> Option<PathBuf> {
    let ini = avd_home.join(format!("{avd_name}.ini"));
    if ini.is_file() {
        return Some(ini);
    }
    let config = avd_home.join(format!("{avd_name}.avd")).join("config.ini");
    config.is_file().then_some(config)
}

fn check_acceleration(emulator: &Path) -> (bool, String) {
    let mut command = std::process::Command::new(emulator);
    command
        .arg("-accel-check")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console_std(&mut command);
    match command.output() {
        Ok(output) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let usable = text.contains("is installed and usable")
                || text.contains("WHPX")
                || text.contains("AEHD")
                || text.contains("HAXM")
                || text.contains("Hyper-V");
            let detail = text
                .lines()
                .find(|line| {
                    line.contains("usable")
                        || line.contains("WHPX")
                        || line.contains("AEHD")
                        || line.contains("not")
                })
                .unwrap_or("unknown")
                .trim()
                .to_string();
            (usable, detail)
        }
        Err(error) => (false, error.to_string()),
    }
}

pub async fn validate_sdkmanager(tools: &Toolchain) -> Result<()> {
    let Some(manager) = &tools.sdkmanager else {
        return Ok(());
    };
    let Some(java) = &tools.java else {
        anyhow::bail!("Java is required by the Android SDK installer");
    };
    let java_home = java
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| anyhow::anyhow!("Invalid Java path"))?;
    let mut command = std::process::Command::new("cmd.exe");
    command
        .args(["/C", &manager.to_string_lossy(), "--version"])
        .env("JAVA_HOME", java_home)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console_std(&mut command);
    let output = command.output()?;
    if !output.status.success() {
        anyhow::bail!(
            "Android SDK manager is not functional: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

pub fn create_no_window_flag() -> u32 {
    CREATE_NO_WINDOW
}
