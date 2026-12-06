use serde::{Deserialize, Serialize};

pub const RUNTIME_IMAGE: &str = "system-images;android-35;google_apis;x86_64";
pub const DEFAULT_AVD: &str = "DroidRun_API_35";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionInfo {
    pub name: String,
    pub label: String,
    pub dangerous: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityReport {
    /// compatible | warning | unsupported
    pub status: String,
    pub reasons: Vec<String>,
    pub device_abis: Vec<String>,
    pub supported_abi: bool,
    pub min_sdk_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SignatureInfo {
    pub v1: bool,
    pub v2: bool,
    pub v3: bool,
    pub signers: Vec<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApkInfo {
    pub path: String,
    pub file_name: String,
    pub app_name: String,
    pub package_name: String,
    pub version_name: String,
    pub version_code: i64,
    pub min_sdk: u32,
    pub target_sdk: u32,
    pub compile_sdk: u32,
    pub size_bytes: u64,
    pub native_abis: Vec<String>,
    pub permissions: Vec<PermissionInfo>,
    pub main_activity: Option<String>,
    pub icon_data_url: Option<String>,
    pub signature: SignatureInfo,
    pub compatibility: CompatibilityReport,
    pub warnings: Vec<String>,
    pub analyzed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub package_name: String,
    pub app_name: String,
    pub version_name: String,
    pub version_code: i64,
    pub icon_data_url: Option<String>,
    pub apk_path: Option<String>,
    pub permissions: Vec<PermissionInfo>,
    pub last_launched_at: Option<String>,
    pub installed_at: String,
    pub abis: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppRegistry {
    pub apps: Vec<InstalledApp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub package_name: String,
    pub app_name: String,
    pub pid: u32,
    pub mode: String,
    pub title: String,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStats {
    pub host_total_memory: u64,
    pub host_free_memory: u64,
    pub runtime_memory: u64,
    pub runtime_cpu_percent: f32,
    pub session_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
    /// missing | stopped | starting | booting | running | error | stopping
    pub status: String,
    pub serial: Option<String>,
    pub avd_name: String,
    pub android_version: Option<String>,
    pub api_level: Option<u32>,
    pub pid: Option<u32>,
    pub started_at: Option<String>,
    pub boot_ms: Option<u64>,
    pub error: Option<String>,
    pub stats: RuntimeStats,
    pub sessions: Vec<SessionInfo>,
    pub idle_stops_at: Option<String>,
    pub display_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorRecord {
    pub id: String,
    pub at: String,
    pub source: String,
    pub message: String,
    pub details: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupComponents {
    pub java: bool,
    pub adb: bool,
    pub emulator: bool,
    pub system_image: bool,
    pub avd: bool,
    pub scrcpy: bool,
    pub sdkmanager: bool,
    pub whpx: bool,
    pub paths: SetupPaths,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SetupPaths {
    pub sdk: Option<String>,
    pub adb: Option<String>,
    pub emulator: Option<String>,
    pub scrcpy: Option<String>,
    pub java: Option<String>,
    pub avd: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapStatus {
    pub ready: bool,
    pub components: SetupComponents,
    pub missing: Vec<String>,
    pub runtime: RuntimeSnapshot,
    pub setup_running: bool,
    pub setup_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupProgress {
    pub stage: String,
    pub message: String,
    pub percent: f32,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub raw: String,
    pub timestamp: Option<String>,
    pub pid: Option<u32>,
    pub level: String,
    pub tag: String,
    pub message: String,
    pub package: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashRecord {
    pub package: Option<String>,
    pub timestamp: String,
    pub exception: String,
    pub stack: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticReport {
    pub generated_at: String,
    pub app_version: String,
    pub os: String,
    pub config: crate::config::Config,
    pub bootstrap: BootstrapStatus,
    pub installed_apps: Vec<InstalledApp>,
    pub errors: Vec<ErrorRecord>,
    pub notes: Vec<String>,
}
