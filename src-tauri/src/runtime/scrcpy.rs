use crate::config::{AppPaths, Config};
use crate::models::SessionInfo;
use crate::runtime::adb::{hide_console, Adb};
use crate::runtime::RuntimeController;
use anyhow::{bail, Context, Result};
use chrono::Utc;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::process::Child;
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

struct WindowSession {
    info: SessionInfo,
    mode: String,
    display_id: Option<u32>,
    log_path: PathBuf,
}

pub struct SessionManager {
    sessions: Mutex<HashMap<String, WindowSession>>,
    launch_lock: Mutex<()>,
    app: AppHandle,
    runtime: Arc<RuntimeController>,
    paths: AppPaths,
    config: Arc<RwLock<Config>>,
}

impl SessionManager {
    pub fn new(
        app: AppHandle,
        runtime: Arc<RuntimeController>,
        paths: AppPaths,
        config: Arc<RwLock<Config>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            sessions: Mutex::new(HashMap::new()),
            launch_lock: Mutex::new(()),
            app,
            runtime,
            paths,
            config,
        })
    }

    pub async fn list(&self) -> Vec<SessionInfo> {
        let sessions = self.sessions.lock().await;
        let mut values = sessions
            .values()
            .map(|session| session.info.clone())
            .collect::<Vec<_>>();
        values.sort_by(|a, b| a.started_at.cmp(&b.started_at));
        values
    }

    async fn emit_sessions(&self) {
        let sessions = self.list().await;
        let _ = self.app.emit("sessions://changed", &sessions);
        self.refresh_display_mode(&sessions).await;
    }

    async fn refresh_display_mode(&self, sessions: &[SessionInfo]) {
        let mode = {
            let map = self.sessions.lock().await;
            if map.values().any(|session| session.mode == "primary") {
                Some("primary".to_string())
            } else if !map.is_empty() {
                Some("virtual".to_string())
            } else {
                None
            }
        };
        self.runtime.set_display_mode(mode.as_deref()).await;
        let _ = sessions;
    }

    pub async fn open(self: &Arc<Self>, package: &str, app_name: &str) -> Result<SessionInfo> {
        let _guard = self.launch_lock.lock().await;
        let config = self.config.read().await.clone();
        if !self.runtime.is_running().await {
            self.runtime.start().await?;
        }
        let adb = self.runtime.adb_handle().await?;
        if !adb.is_installed(package).await? {
            bail!("{package} is not installed in the Android runtime");
        }
        if let Some(existing) = self
            .sessions
            .lock()
            .await
            .values()
            .find(|session| session.info.package_name == package)
            .map(|session| session.info.clone())
        {
            let _ = focus_window(existing.pid);
            self.runtime.touch().await;
            return Ok(existing);
        }
        let count = self.sessions.lock().await.len();
        if count >= config.max_sessions {
            bail!(
                "DroidRun is already showing {} app windows. Close one of them before opening another.",
                count
            );
        }
        let scrcpy = self.runtime.toolchain().await.scrcpy_path()?;
        let adb_path = self.runtime.toolchain().await.adb_path()?;
        let component = adb.resolve_launcher_activity(package).await?;
        let _ = adb.force_stop(package).await;
        let title = window_title(app_name);
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let safe_package = package
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>();
        let log_path = self
            .paths
            .log_dir
            .join(format!("scrcpy-{safe_package}-{stamp}.log"));
        let args = vec![
            "--serial".to_string(),
            adb.serial.clone(),
            format!(
                "--new-display={}x{}/{}",
                config.display_width, config.display_height, config.display_dpi
            ),
            format!("--window-title={title}"),
            "--no-audio".to_string(),
            "--no-vd-system-decorations".to_string(),
            "--display-ime-policy=local".to_string(),
            "--window-width=540".to_string(),
            "--stay-awake".to_string(),
        ];
        let mut child = spawn_scrcpy(&scrcpy, &adb_path, &args, &log_path)?;
        let display_id = match wait_for_display(&mut child, &log_path).await {
            Ok(id) => id,
            Err(error) => {
                terminate_child(&mut child).await;
                if config.allow_single_display_fallback {
                    return self
                        .open_primary_fallback(
                            &adb,
                            &scrcpy,
                            &adb_path,
                            package,
                            app_name,
                            &component,
                            &title,
                            &safe_package,
                        )
                        .await;
                }
                bail!(
                    "Could not create an independent Android display: {}. {}",
                    error,
                    log_tail(&log_path)
                );
            }
        };
        let launch = adb
            .shell(
                &format!("am start -W --display {display_id} -n {component}"),
                Duration::from_secs(45),
            )
            .await?;
        let launch_text = launch.combined();
        if !launch.success || launch_text.contains("Error:") || !launch_text.contains("Status: ok")
        {
            terminate_child(&mut child).await;
            if config.allow_single_display_fallback {
                return self
                    .open_primary_fallback(
                        &adb,
                        &scrcpy,
                        &adb_path,
                        package,
                        app_name,
                        &component,
                        &title,
                        &safe_package,
                    )
                    .await;
            }
            bail!(
                "Android created display {display_id}, but the app did not start on it. {}",
                first_lines(&launch_text, 6)
            );
        }
        let info = SessionInfo {
            id: Uuid::new_v4().to_string(),
            package_name: package.to_string(),
            app_name: app_name.to_string(),
            pid: child.id().unwrap_or(0),
            mode: "virtual".to_string(),
            title: title.clone(),
            started_at: Utc::now().to_rfc3339(),
        };
        self.register(info.clone(), "virtual", Some(display_id), log_path, child)
            .await;
        self.runtime.touch().await;
        self.emit_sessions().await;
        let _ = focus_window(info.pid);
        Ok(info)
    }

    #[allow(clippy::too_many_arguments)]
    async fn open_primary_fallback(
        self: &Arc<Self>,
        adb: &Adb,
        scrcpy: &Path,
        adb_path: &Path,
        package: &str,
        app_name: &str,
        component: &str,
        title: &str,
        safe_package: &str,
    ) -> Result<SessionInfo> {
        {
            let sessions = self.sessions.lock().await;
            if let Some(primary) = sessions.values().find(|session| session.mode == "primary") {
                let info = primary.info.clone();
                if info.package_name == package {
                    let _ = focus_window(info.pid);
                    return Ok(info);
                }
                bail!(
                    "This Android runtime cannot create isolated app displays, so only one app window can be shown at a time. Close {} first.",
                    info.app_name
                );
            }
        }
        let _ = adb.force_stop(package).await;
        let launch = adb
            .shell(
                &format!("am start -W -n {component}"),
                Duration::from_secs(45),
            )
            .await?;
        let launch_text = launch.combined();
        if !launch.success || launch_text.contains("Error:") {
            bail!(
                "Could not start {}: {}",
                app_name,
                first_lines(&launch_text, 6)
            );
        }
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let log_path = self
            .paths
            .log_dir
            .join(format!("scrcpy-{safe_package}-{stamp}-fallback.log"));
        let args = vec![
            "--serial".to_string(),
            adb.serial.clone(),
            format!("--window-title={title}"),
            "--no-audio".to_string(),
            "--window-width=540".to_string(),
            "--stay-awake".to_string(),
        ];
        let mut child = spawn_scrcpy(scrcpy, adb_path, &args, &log_path)?;
        tokio::time::sleep(Duration::from_secs(2)).await;
        if let Some(status) = child.try_wait()? {
            bail!(
                "The single-display fallback window closed immediately (code {}). {}",
                status.code().unwrap_or(-1),
                log_tail(&log_path)
            );
        }
        let info = SessionInfo {
            id: Uuid::new_v4().to_string(),
            package_name: package.to_string(),
            app_name: app_name.to_string(),
            pid: child.id().unwrap_or(0),
            mode: "primary".to_string(),
            title: title.to_string(),
            started_at: Utc::now().to_rfc3339(),
        };
        self.register(info.clone(), "primary", None, log_path, child)
            .await;
        self.runtime.touch().await;
        self.emit_sessions().await;
        let _ = focus_window(info.pid);
        Ok(info)
    }

    async fn register(
        self: &Arc<Self>,
        info: SessionInfo,
        mode: &str,
        display_id: Option<u32>,
        log_path: PathBuf,
        mut child: Child,
    ) {
        let id = info.id.clone();
        let pid = info.pid;
        {
            let mut sessions = self.sessions.lock().await;
            sessions.insert(
                id.clone(),
                WindowSession {
                    info,
                    mode: mode.to_string(),
                    display_id,
                    log_path: log_path.clone(),
                },
            );
        }
        let sessions = Arc::clone(&self);
        let app = self.app.clone();
        tokio::spawn(async move {
            let status = child.wait().await;
            {
                let mut map = sessions.sessions.lock().await;
                map.remove(&id);
            }
            let _ = app.emit("sessions://changed", sessions.list().await);
            let snapshot = sessions.runtime.snapshot(&sessions.list().await).await;
            let _ = app.emit("runtime://snapshot", snapshot);
            sessions.refresh_display_mode(&[]).await;
            if let Ok(status) = status {
                if !status.success() {
                    write_note(
                        &log_path,
                        &format!(
                            "scrcpy window process exited with {}",
                            status.code().unwrap_or(-1)
                        ),
                    );
                }
            }
            let _ = sessions.runtime.touch().await;
        });
    }

    pub async fn focus(&self, package: &str) -> Result<SessionInfo> {
        let info = self
            .sessions
            .lock()
            .await
            .values()
            .find(|session| session.info.package_name == package)
            .map(|session| session.info.clone())
            .ok_or_else(|| anyhow::anyhow!("No DroidRun window is open for {package}"))?;
        focus_window(info.pid)?;
        self.runtime.touch().await;
        Ok(info)
    }

    pub async fn close_package(&self, package: &str) -> Result<()> {
        let id = {
            let sessions = self.sessions.lock().await;
            sessions
                .values()
                .find(|session| session.info.package_name == package)
                .map(|session| session.info.id.clone())
        };
        if let Some(id) = id {
            self.close(&id).await?;
        }
        Ok(())
    }

    pub async fn close(&self, id: &str) -> Result<()> {
        let (pid, mode, display_id) = {
            let sessions = self.sessions.lock().await;
            let session = sessions
                .get(id)
                .ok_or_else(|| anyhow::anyhow!("No such app window"))?;
            (session.info.pid, session.mode.clone(), session.display_id)
        };
        if let Err(error) = close_window(pid) {
            let _ = terminate_pid(pid);
            if error.to_string().is_empty() {
                // Retried through taskkill below.
            }
        }
        for _ in 0..40 {
            if !process_alive(pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if process_alive(pid) {
            let _ = terminate_pid(pid);
        }
        {
            let mut sessions = self.sessions.lock().await;
            sessions.remove(id);
        }
        if let Some(display_id) = display_id {
            write_note(
                &self.paths.log_dir.join("sessions.log"),
                &format!("Closed {} session {} on display {}", mode, id, display_id),
            );
        }
        self.emit_sessions().await;
        self.runtime.touch().await;
        Ok(())
    }

    pub async fn close_all(&self) {
        let ids = {
            let sessions = self.sessions.lock().await;
            sessions.keys().cloned().collect::<Vec<_>>()
        };
        for id in ids {
            let _ = self.close(&id).await;
        }
    }

    pub async fn focus_first(&self) -> bool {
        let sessions = self.list().await;
        if let Some(session) = sessions.first() {
            return focus_window(session.pid).is_ok();
        }
        false
    }
}

fn window_title(app_name: &str) -> String {
    let clean = app_name
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    let clean = if clean.trim().is_empty() {
        "Android app".to_string()
    } else {
        clean.trim().to_string()
    };
    let shortened = if clean.chars().count() > 60 {
        clean.chars().take(57).collect::<String>() + "..."
    } else {
        clean
    };
    format!("{shortened} - DroidRun")
}

fn spawn_scrcpy(scrcpy: &Path, adb_path: &Path, args: &[String], log_path: &Path) -> Result<Child> {
    let log = std::fs::File::create(log_path)
        .with_context(|| format!("Could not create {}", log_path.display()))?;
    let err = log.try_clone()?;
    let platform_tools = adb_path.parent().unwrap_or_else(|| Path::new("."));
    let scrcpy_dir = scrcpy.parent().unwrap_or_else(|| Path::new("."));
    let mut paths = vec![scrcpy_dir.to_path_buf(), platform_tools.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    let path = std::env::join_paths(paths).unwrap_or_default();
    let mut command = tokio::process::Command::new(scrcpy);
    command
        .args(args)
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err));
    hide_console(&mut command);
    command
        .spawn()
        .with_context(|| format!("Could not start scrcpy from {}", scrcpy.display()))
}

async fn wait_for_display(child: &mut Child, log_path: &Path) -> Result<u32> {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            bail!(
                "scrcpy exited with code {}. {}",
                status.code().unwrap_or(-1),
                log_tail(log_path)
            );
        }
        if let Ok(text) = std::fs::read_to_string(log_path) {
            if let Some(id) = text
                .lines()
                .rev()
                .find(|line| line.contains("New display:"))
                .and_then(|line| line.split("(id=").nth(1))
                .and_then(|tail| tail.split(')').next())
                .and_then(|value| value.trim().parse::<u32>().ok())
            {
                return Ok(id);
            }
            if text.contains("[server] ERROR") || text.contains("ERROR:") {
                let relevant = text
                    .lines()
                    .filter(|line| line.contains("ERROR"))
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" ");
                bail!("{relevant}");
            }
        }
        if started.elapsed() > Duration::from_secs(25) {
            bail!("timed out waiting for Android to create a virtual display");
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
}

fn log_tail(path: &Path) -> String {
    std::fs::read_to_string(path)
        .ok()
        .map(|text| {
            text.lines()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| "No scrcpy diagnostics were produced.".to_string())
}

fn first_lines(text: &str, count: usize) -> String {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .take(count)
        .collect::<Vec<_>>()
        .join(" | ")
}

async fn terminate_child(child: &mut Child) {
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
}

fn write_note(path: &Path, line: &str) {
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{} {}", Utc::now().to_rfc3339(), line);
    }
}

#[cfg(windows)]
fn focus_window(pid: u32) -> Result<()> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetWindowTextLengthW, IsIconic, IsWindowVisible,
        SetForegroundWindow, ShowWindow, SW_RESTORE,
    };
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam as *mut Vec<HWND>);
        let mut window_pid = 0u32;
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
            hwnd,
            &mut window_pid,
        );
        if window_pid == CURRENT_PID.with(|value| value.get())
            && IsWindowVisible(hwnd) != 0
            && GetWindowTextLengthW(hwnd) > 0
        {
            found.push(hwnd);
        }
        1
    }
    thread_local! {
        static CURRENT_PID: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    CURRENT_PID.with(|value| value.set(pid));
    let mut windows: Vec<HWND> = Vec::new();
    unsafe {
        EnumWindows(Some(callback), &mut windows as *mut _ as LPARAM);
    }
    let hwnd = windows
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("The app window is not visible yet"))?;
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }
    Ok(())
}

#[cfg(not(windows))]
fn focus_window(_pid: u32) -> Result<()> {
    Ok(())
}

#[cfg(windows)]
fn close_window(pid: u32) -> Result<()> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, IsWindowVisible, PostMessageW, WM_CLOSE,
    };
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam as *mut Vec<HWND>);
        let mut window_pid = 0u32;
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
            hwnd,
            &mut window_pid,
        );
        if window_pid == CLOSE_PID.with(|value| value.get())
            && IsWindowVisible(hwnd) != 0
            && GetWindowTextLengthW(hwnd) > 0
        {
            found.push(hwnd);
        }
        1
    }
    thread_local! {
        static CLOSE_PID: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    CLOSE_PID.with(|value| value.set(pid));
    let mut windows: Vec<HWND> = Vec::new();
    unsafe {
        EnumWindows(Some(callback), &mut windows as *mut _ as LPARAM);
    }
    for hwnd in windows {
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn close_window(_pid: u32) -> Result<()> {
    Ok(())
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return false;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        ok && code == STILL_ACTIVE as u32
    }
}

#[cfg(not(windows))]
fn process_alive(_pid: u32) -> bool {
    false
}

#[cfg(windows)]
fn terminate_pid(pid: u32) -> Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    if pid == 0 {
        return Ok(());
    }
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            bail!("Could not open app window process {pid}");
        }
        TerminateProcess(handle, 1);
        CloseHandle(handle);
    }
    Ok(())
}

#[cfg(not(windows))]
fn terminate_pid(_pid: u32) -> Result<()> {
    Ok(())
}
