mod apk;
mod apps;
mod config;
mod diagnostics;
mod error;
mod models;
mod runtime;

use crate::apps::{extract_apk_argument, LaunchResult, LaunchService};
use crate::config::{AppPaths, Config};
use crate::models::{
    ApkInfo, AppRegistry, BootstrapStatus, CrashRecord, DiagnosticReport, ErrorRecord,
    InstalledApp, LogEntry, RuntimeSnapshot, SessionInfo,
};
use crate::runtime::{RuntimeController, SessionManager};
use chrono::Utc;
use serde::Serialize;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tokio::sync::{Mutex, RwLock};

pub struct AppState {
    config: Arc<RwLock<Config>>,
    paths: AppPaths,
    runtime: Arc<RuntimeController>,
    sessions: Arc<SessionManager>,
    launch: Arc<LaunchService>,
    setup_running: AtomicBool,
    setup_error: Mutex<Option<String>>,
    errors: Mutex<Vec<ErrorRecord>>,
    pending_apks: Mutex<VecDeque<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LogsResponse {
    entries: Vec<LogEntry>,
    crashes: Vec<CrashRecord>,
}

impl AppState {
    async fn bootstrap_status(&self) -> BootstrapStatus {
        let config = self.config.read().await.clone();
        let tools = runtime::tools::Toolchain::discover(&config, &self.paths);
        let components = tools.components();
        let missing = tools.missing();
        let ready = tools.ready();
        let sessions = self.sessions.list().await;
        let runtime_snapshot = self.runtime.snapshot(&sessions).await;
        BootstrapStatus {
            ready,
            components,
            missing,
            runtime: runtime_snapshot,
            setup_running: self.setup_running.load(Ordering::SeqCst),
            setup_message: self.setup_error.lock().await.clone(),
        }
    }

    async fn record_error(&self, source: &str, error: impl ToString) {
        let mut errors = self.errors.lock().await;
        errors.push(ErrorRecord {
            id: uuid::Uuid::new_v4().to_string(),
            at: Utc::now().to_rfc3339(),
            source: source.to_string(),
            message: error.to_string(),
            details: None,
        });
        if errors.len() > 100 {
            errors.remove(0);
        }
    }

    async fn runtime_snapshot(&self) -> RuntimeSnapshot {
        let sessions = self.sessions.list().await;
        self.runtime.snapshot(&sessions).await
    }

    async fn push_pending_apk(&self, path: String) {
        let mut pending = self.pending_apks.lock().await;
        if !pending.iter().any(|existing| existing == &path) && pending.len() < 20 {
            pending.push_back(path);
        }
    }
}

#[tauri::command]
async fn get_bootstrap_status(state: State<'_, AppState>) -> Result<BootstrapStatus, String> {
    Ok(state.bootstrap_status().await)
}

#[tauri::command]
async fn run_setup(
    app: AppHandle,
    state: State<'_, AppState>,
    accept_license: bool,
) -> Result<BootstrapStatus, String> {
    if !accept_license {
        return Err("You must accept the Android SDK license to install the runtime.".to_string());
    }
    if state
        .setup_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Android runtime setup is already running.".to_string());
    }
    *state.setup_error.lock().await = None;
    let config = state.config.read().await.clone();
    let result =
        runtime::bootstrap::setup_runtime(app.clone(), &state.paths, &config, accept_license).await;
    state.setup_running.store(false, Ordering::SeqCst);
    match result {
        Ok(()) => {
            let mut updated_config = state.config.read().await.clone();
            if updated_config.sdk_path.is_none() {
                let tools = runtime::tools::Toolchain::discover(&updated_config, &state.paths);
                updated_config.sdk_path = Some(tools.sdk_root.display().to_string());
                let _ = updated_config.save(&state.paths.config_file);
                *state.config.write().await = updated_config;
            }
            Ok(state.bootstrap_status().await)
        }
        Err(error) => {
            let message = format!("{error:#}");
            *state.setup_error.lock().await = Some(message.clone());
            state.record_error("runtime-setup", &message).await;
            Err(message)
        }
    }
}

#[tauri::command]
async fn get_runtime_snapshot(state: State<'_, AppState>) -> Result<RuntimeSnapshot, String> {
    Ok(state.runtime_snapshot().await)
}

#[tauri::command]
async fn start_runtime(state: State<'_, AppState>) -> Result<RuntimeSnapshot, String> {
    state
        .runtime
        .start()
        .await
        .map_err(|error| format!("{error:#}"))?;
    Ok(state.runtime_snapshot().await)
}

#[tauri::command]
async fn stop_runtime(state: State<'_, AppState>) -> Result<RuntimeSnapshot, String> {
    state.sessions.close_all().await;
    state
        .runtime
        .stop()
        .await
        .map_err(|error| format!("{error:#}"))?;
    Ok(state.runtime_snapshot().await)
}

#[tauri::command]
async fn restart_runtime(state: State<'_, AppState>) -> Result<RuntimeSnapshot, String> {
    state.sessions.close_all().await;
    state
        .runtime
        .stop()
        .await
        .map_err(|error| format!("{error:#}"))?;
    state
        .runtime
        .start()
        .await
        .map_err(|error| format!("{error:#}"))?;
    Ok(state.runtime_snapshot().await)
}

#[tauri::command]
async fn analyze_apk(state: State<'_, AppState>, path: String) -> Result<ApkInfo, String> {
    state
        .launch
        .analyze(std::path::Path::new(&path))
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn install_apk(state: State<'_, AppState>, path: String) -> Result<InstalledApp, String> {
    let result = state.launch.install_only(std::path::Path::new(&path)).await;
    match result {
        Ok(app) => Ok(app),
        Err(error) => {
            let message = format!("{error:#}");
            state.record_error("install", &message).await;
            Err(message)
        }
    }
}

#[tauri::command]
async fn open_apk(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<LaunchResult, String> {
    let result = state
        .launch
        .install_and_launch(std::path::Path::new(&path))
        .await;
    match result {
        Ok(value) => {
            let snapshot = state.runtime_snapshot().await;
            let _ = app.emit("runtime://snapshot", snapshot);
            Ok(value)
        }
        Err(error) => {
            let message = format!("{error:#}");
            state.record_error("open-apk", &message).await;
            Err(message)
        }
    }
}

#[tauri::command]
async fn list_apps(state: State<'_, AppState>) -> Result<AppRegistry, String> {
    Ok(state.launch.registry().await)
}

#[tauri::command]
async fn launch_app(
    app: AppHandle,
    state: State<'_, AppState>,
    package: String,
) -> Result<LaunchResult, String> {
    let result = state.launch.launch_installed(&package).await;
    match result {
        Ok(value) => {
            let snapshot = state.runtime_snapshot().await;
            let _ = app.emit("runtime://snapshot", snapshot);
            Ok(value)
        }
        Err(error) => {
            let message = format!("{error:#}");
            state.record_error("launch", &message).await;
            Err(message)
        }
    }
}

#[tauri::command]
async fn uninstall_app(state: State<'_, AppState>, package: String) -> Result<(), String> {
    let result = state.launch.remove(&package).await;
    if let Err(error) = result {
        let message = format!("{error:#}");
        state.record_error("uninstall", &message).await;
        return Err(message);
    }
    Ok(())
}

#[tauri::command]
async fn list_sessions(state: State<'_, AppState>) -> Result<Vec<SessionInfo>, String> {
    Ok(state.sessions.list().await)
}

#[tauri::command]
async fn close_app_window(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .sessions
        .close(&id)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn focus_app_window(
    state: State<'_, AppState>,
    package: String,
) -> Result<SessionInfo, String> {
    state
        .sessions
        .focus(&package)
        .await
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
async fn get_config(state: State<'_, AppState>) -> Result<Config, String> {
    Ok(state.config.read().await.clone())
}

#[tauri::command]
async fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    mut config: Config,
) -> Result<Config, String> {
    config.normalize();
    let previous = state.config.read().await.clone();
    config
        .save(&state.paths.config_file)
        .map_err(|error| format!("{error:#}"))?;
    *state.config.write().await = config.clone();
    if previous.network_isolation != config.network_isolation && state.runtime.is_running().await {
        if let Ok(adb) = state.runtime.adb_handle().await {
            let _ = adb.set_network_offline(config.network_isolation).await;
        }
    }
    let _ = app.emit("config://changed", &config);
    Ok(config)
}

#[tauri::command]
async fn get_logs(
    state: State<'_, AppState>,
    lines: Option<usize>,
    filter: Option<String>,
) -> Result<LogsResponse, String> {
    if !state.runtime.is_running().await {
        return Ok(LogsResponse {
            entries: Vec::new(),
            crashes: Vec::new(),
        });
    }
    let adb = state
        .runtime
        .adb_handle()
        .await
        .map_err(|error| format!("{error:#}"))?;
    let filter = filter.filter(|value| !value.trim().is_empty());
    let (entries, crashes) = diagnostics::fetch_logs(&adb, lines.unwrap_or(500), filter.as_deref())
        .await
        .map_err(|error| format!("{error:#}"))?;
    Ok(LogsResponse { entries, crashes })
}

#[tauri::command]
async fn get_errors(state: State<'_, AppState>) -> Result<Vec<ErrorRecord>, String> {
    Ok(state.errors.lock().await.clone())
}

#[tauri::command]
async fn clear_errors(state: State<'_, AppState>) -> Result<(), String> {
    state.errors.lock().await.clear();
    Ok(())
}

#[tauri::command]
async fn get_diagnostics(state: State<'_, AppState>) -> Result<DiagnosticReport, String> {
    let bootstrap = state.bootstrap_status().await;
    let installed_apps = state.launch.registry().await.apps;
    let errors = state.errors.lock().await.clone();
    Ok(DiagnosticReport {
        generated_at: Utc::now().to_rfc3339(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: format!(
            "{} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
        config: state.config.read().await.clone(),
        bootstrap,
        installed_apps,
        errors,
        notes: vec![
            "DroidRun runs a real Android 15 (API 35) x86_64 emulator. Android apps use the Android framework, not a translation layer.".to_string(),
            "APK signature blocks are inspected as evidence, but DroidRun does not cryptographically verify signatures itself. Android's package manager verifies signatures on install.".to_string(),
            "App windows are scrcpy-rendered Android virtual displays with real mouse and keyboard forwarding. Windows may show them as separate scrcpy-hosted windows; per-app Windows taskbar icons are not supported by scrcpy 3.3.4.".to_string(),
            "ARM-only APKs are reported as unsupported. Many ARM apps also ship x86_64 native libraries and will work.".to_string(),
            "Network isolation applies Android airplane mode. It is not a host firewall and is not a security boundary against a malicious app.".to_string(),
            "The Android SDK, emulator and system image are downloaded from Google and are subject to Google's Android SDK terms. DroidRun does not redistribute them.".to_string(),
        ],
    })
}

#[tauri::command]
async fn save_diagnostics(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let report = get_diagnostics(state).await?;
    let path = PathBuf::from(path);
    let json = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&path, json).map_err(|error| error.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command]
async fn get_logs_folder(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.paths.log_dir.display().to_string())
}

#[tauri::command]
async fn open_logs_folder(state: State<'_, AppState>) -> Result<(), String> {
    open::that(&state.paths.log_dir).map_err(|error| error.to_string())
}

#[tauri::command]
async fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web links can be opened.".to_string());
    }
    open::that(url).map_err(|error| error.to_string())
}

#[tauri::command]
async fn open_default_apps() -> Result<(), String> {
    // Windows protects default-app choices and requires explicit user consent.
    // Open the system page where the user can review or change the .apk handler.
    open::that("ms-settings:defaultapps").map_err(|error| error.to_string())
}

#[tauri::command]
async fn next_pending_apk(state: State<'_, AppState>) -> Result<Option<String>, String> {
    Ok(state.pending_apks.lock().await.pop_front())
}

#[tauri::command]
async fn open_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    Ok(())
}

fn push_pending_from_handle(app: &AppHandle, path: String) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = handle.state::<AppState>();
        state.push_pending_apk(path.clone()).await;
        let _ = handle.emit("open-apk", path);
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    });
}

fn spawn_idle_monitor(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            let state = app.state::<AppState>();
            let runtime = state.runtime.clone();
            let sessions = state.sessions.clone();
            let config = state.config.read().await.clone();
            if !runtime.is_running().await {
                continue;
            }
            if !sessions.list().await.is_empty() {
                continue;
            }
            if runtime.idle_expired(config.idle_stop_minutes).await {
                if sessions.list().await.is_empty() {
                    let _ = runtime.stop().await;
                }
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = AppPaths::resolve().expect("DroidRun application data directories");
    let config = Config::load(&paths.config_file);
    let config = Arc::new(RwLock::new(config));

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(path) = extract_apk_argument(&argv) {
                push_pending_from_handle(app, path.display().to_string());
            } else if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let runtime = RuntimeController::new(handle.clone(), paths.clone(), config.clone());
            let sessions = SessionManager::new(
                handle.clone(),
                runtime.clone(),
                paths.clone(),
                config.clone(),
            );
            let launch = LaunchService::new(
                handle.clone(),
                paths.clone(),
                runtime.clone(),
                sessions.clone(),
            );
            let state = AppState {
                config: config.clone(),
                paths: paths.clone(),
                runtime,
                sessions,
                launch,
                setup_running: AtomicBool::new(false),
                setup_error: Mutex::new(None),
                errors: Mutex::new(Vec::new()),
                pending_apks: Mutex::new(VecDeque::new()),
            };
            app.manage(state);
            let startup_args = std::env::args().collect::<Vec<_>>();
            if let Some(path) = extract_apk_argument(&startup_args) {
                let state = app.state::<AppState>();
                tauri::async_runtime::block_on(state.push_pending_apk(path.display().to_string()));
            }
            spawn_idle_monitor(handle.clone());
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title("DroidRun");
            }
            Ok(())
        });

    let app = builder
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_status,
            run_setup,
            get_runtime_snapshot,
            start_runtime,
            stop_runtime,
            restart_runtime,
            analyze_apk,
            install_apk,
            open_apk,
            list_apps,
            launch_app,
            uninstall_app,
            list_sessions,
            close_app_window,
            focus_app_window,
            get_config,
            save_config,
            get_logs,
            get_errors,
            clear_errors,
            get_diagnostics,
            save_diagnostics,
            get_logs_folder,
            open_logs_folder,
            open_url,
            open_default_apps,
            next_pending_apk,
            open_main_window
        ])
        .build(tauri::generate_context!())
        .expect("error while building DroidRun");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            let sessions = state.sessions.clone();
            let runtime = state.runtime.clone();
            tauri::async_runtime::block_on(async move {
                sessions.close_all().await;
                runtime.shutdown().await;
            });
        }
    });
}
