use crate::config::{AppPaths, Config};
use crate::models::{RuntimeSnapshot, RuntimeStats, SessionInfo};
use crate::runtime::adb::{hide_console, run_simple, Adb, CommandResult};
use crate::runtime::bootstrap::apply_avd_config;
use crate::runtime::tools::Toolchain;
use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter};
use tokio::process::Child;
use tokio::sync::{Mutex, RwLock};

struct EmulatorProcess {
    child: Child,
    log_path: PathBuf,
}

struct RuntimeInner {
    status: String,
    serial: Option<String>,
    port: Option<u16>,
    android_version: Option<String>,
    api_level: Option<u32>,
    started_at: Option<DateTime<Utc>>,
    boot_ms: Option<u64>,
    error: Option<String>,
    emulator: Option<EmulatorProcess>,
    last_activity: Option<Instant>,
    display_mode: Option<String>,
}

impl RuntimeInner {
    fn new() -> Self {
        Self {
            status: "stopped".to_string(),
            serial: None,
            port: None,
            android_version: None,
            api_level: None,
            started_at: None,
            boot_ms: None,
            error: None,
            emulator: None,
            last_activity: None,
            display_mode: None,
        }
    }
}

pub struct RuntimeController {
    inner: Mutex<RuntimeInner>,
    stats: Mutex<System>,
    app: AppHandle,
    paths: AppPaths,
    config: Arc<RwLock<Config>>,
    start_lock: Mutex<()>,
}

impl RuntimeController {
    pub fn new(app: AppHandle, paths: AppPaths, config: Arc<RwLock<Config>>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(RuntimeInner::new()),
            stats: Mutex::new(System::new()),
            app,
            paths,
            config,
            start_lock: Mutex::new(()),
        })
    }

    pub async fn toolchain(&self) -> Toolchain {
        let config = self.config.read().await.clone();
        Toolchain::discover(&config, &self.paths)
    }

    async fn adb(&self) -> Result<Adb> {
        let tools = self.toolchain().await;
        let adb = tools.adb_path()?;
        let serial = self
            .inner
            .lock()
            .await
            .serial
            .clone()
            .ok_or_else(|| anyhow::anyhow!("The Android runtime is not running"))?;
        Ok(Adb::new(adb, serial))
    }

    pub async fn adb_handle(&self) -> Result<Adb> {
        self.adb().await
    }

    pub async fn touch(&self) {
        let mut inner = self.inner.lock().await;
        inner.last_activity = Some(Instant::now());
    }

    pub async fn set_display_mode(&self, mode: Option<&str>) {
        self.inner.lock().await.display_mode = mode.map(ToString::to_string);
    }

    pub async fn idle_expired(&self, idle_minutes: u32) -> bool {
        if idle_minutes == 0 {
            return false;
        }
        let inner = self.inner.lock().await;
        inner.status == "running"
            && inner
                .last_activity
                .is_some_and(|last| last.elapsed() >= Duration::from_secs(idle_minutes as u64 * 60))
    }

    pub async fn display_mode(&self) -> Option<String> {
        self.inner.lock().await.display_mode.clone()
    }

    pub async fn is_running(&self) -> bool {
        self.inner.lock().await.status == "running"
    }

    pub async fn has_process(&self) -> bool {
        self.inner.lock().await.emulator.is_some()
    }

    pub async fn snapshot(&self, sessions: &[SessionInfo]) -> RuntimeSnapshot {
        let info = {
            let mut inner = self.inner.lock().await;
            let exited =
                inner
                    .emulator
                    .as_mut()
                    .and_then(|process| match process.child.try_wait() {
                        Ok(Some(exit)) => Some((exit.code(), process.log_path.clone())),
                        _ => None,
                    });
            if let Some((code, log_path)) = exited {
                if inner.status != "stopped" {
                    inner.status = "error".to_string();
                    inner.error = Some(format!(
                        "Android runtime exited unexpectedly (code {}). See {}",
                        code.unwrap_or(-1),
                        log_path.display()
                    ));
                    inner.emulator = None;
                }
            }
            (
                inner.status.clone(),
                inner.serial.clone(),
                inner.port,
                inner.android_version.clone(),
                inner.api_level,
                inner
                    .emulator
                    .as_ref()
                    .and_then(|process| process.child.id()),
                inner.started_at,
                inner.boot_ms,
                inner.error.clone(),
                inner.last_activity,
                inner.display_mode.clone(),
            )
        };
        let (
            status,
            serial,
            port,
            android_version,
            api_level,
            pid,
            started_at,
            boot_ms,
            error,
            last_activity,
            display_mode,
        ) = info;
        let config = self.config.read().await.clone();
        let pid_for_stats = pid;
        let (host_total, host_free, runtime_memory, runtime_cpu) = {
            let mut system = self.stats.lock().await;
            system.refresh_memory();
            if let Some(pid) = pid_for_stats {
                system.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
            }
            let process = pid_for_stats.and_then(|pid| system.process(Pid::from_u32(pid)));
            (
                system.total_memory(),
                system.available_memory(),
                process.map(|p| p.memory()).unwrap_or(0),
                process.map(|p| p.cpu_usage()).unwrap_or(0.0),
            )
        };
        let idle_stops_at =
            if status == "running" && sessions.is_empty() && config.idle_stop_minutes > 0 {
                last_activity.and_then(|last| {
                    let deadline = last + Duration::from_secs(config.idle_stop_minutes as u64 * 60);
                    let now = Instant::now();
                    if deadline > now {
                        Some((Utc::now() + (deadline - now)).to_rfc3339())
                    } else {
                        Some(Utc::now().to_rfc3339())
                    }
                })
            } else {
                None
            };
        RuntimeSnapshot {
            status,
            serial,
            avd_name: config.avd_name.clone(),
            android_version,
            api_level,
            pid,
            started_at: started_at.map(|value| value.to_rfc3339()),
            boot_ms,
            error,
            stats: RuntimeStats {
                host_total_memory: host_total,
                host_free_memory: host_free,
                runtime_memory,
                runtime_cpu_percent: runtime_cpu,
                session_count: sessions.len(),
            },
            sessions: sessions.to_vec(),
            idle_stops_at,
            display_mode,
        }
    }

    async fn emit_snapshot(&self) {
        let snapshot = self.snapshot(&[]).await;
        let _ = self.app.emit("runtime://snapshot", &snapshot);
    }

    async fn set_status(&self, status: &str, error: Option<String>) {
        {
            let mut inner = self.inner.lock().await;
            inner.status = status.to_string();
            inner.error = error;
        }
        self.emit_snapshot().await;
    }

    pub async fn start(&self) -> Result<RuntimeSnapshot> {
        let _guard = self.start_lock.lock().await;
        {
            let inner = self.inner.lock().await;
            if inner.status == "running" {
                let serial = inner.serial.clone();
                drop(inner);
                if let Some(serial) = serial {
                    let tools = self.toolchain().await;
                    if let Some(adb) = tools.adb {
                        if Adb::new(adb, serial).ping().await {
                            return Ok(self.snapshot(&[]).await);
                        }
                    }
                }
            }
        }
        let config = self.config.read().await.clone();
        let tools = Toolchain::discover(&config, &self.paths);
        if let Some(missing) = tools.missing().first() {
            bail!(
                "The Android runtime is not ready: {}. Open DroidRun Settings to finish setup.",
                missing
            );
        }
        apply_avd_config(&self.paths, &config)?;
        let adb_path = tools.adb_path()?;
        let emulator_path = tools.emulator_path()?;
        let _ = run_simple(&adb_path, &["start-server"], Duration::from_secs(30)).await;
        if let Some(existing) = self.adopt_existing(&adb_path, &config).await? {
            return Ok(existing);
        }

        self.set_status("starting", None).await;
        let port = choose_port(&adb_path).await?;
        // The emulator's ADB serial uses the console port itself (for example
        // -port 5554 appears as emulator-5554).
        let serial = serial_for_port(port);
        let log_path = self.paths.log_dir.join(format!(
            "emulator-{}.log",
            Utc::now().format("%Y%m%d-%H%M%S")
        ));
        let log = std::fs::File::create(&log_path)
            .with_context(|| format!("Could not create log {}", log_path.display()))?;
        let stderr = log.try_clone()?;
        let mut command = tokio::process::Command::new(&emulator_path);
        command
            .arg("-avd")
            .arg(&config.avd_name)
            .arg("-port")
            .arg(port.to_string())
            .arg("-no-window")
            .arg("-no-audio")
            .arg("-no-boot-anim")
            .arg("-no-snapshot-load")
            .arg("-no-snapshot-save")
            .arg("-no-metrics")
            .arg("-gpu")
            .arg(match config.gpu_mode.as_str() {
                "host" => "host",
                "swiftshader" => "swiftshader_indirect",
                _ => "auto",
            })
            .arg("-memory")
            .arg(config.ram_mb.to_string())
            .arg("-cores")
            .arg(config.cpu_cores.to_string())
            .env("ANDROID_AVD_HOME", &self.paths.avd_dir)
            .env("ANDROID_SDK_ROOT", &tools.sdk_root)
            .env("ANDROID_HOME", &tools.sdk_root)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(stderr));
        hide_console(&mut command);
        let child = command
            .spawn()
            .with_context(|| format!("Could not start {}", emulator_path.display()))?;
        let pid = child.id();
        {
            let mut inner = self.inner.lock().await;
            inner.status = "booting".to_string();
            inner.serial = Some(serial.clone());
            inner.port = Some(port);
            inner.error = None;
            inner.started_at = Some(Utc::now());
            inner.boot_ms = None;
            inner.android_version = None;
            inner.api_level = None;
            inner.emulator = Some(EmulatorProcess {
                child,
                log_path: log_path.clone(),
            });
            inner.last_activity = Some(Instant::now());
            inner.display_mode = None;
        }
        self.emit_snapshot().await;
        log_line(
            &self.paths,
            &format!(
                "Started emulator pid {:?} on {} (AVD {})",
                pid, serial, config.avd_name
            ),
        );
        let boot_started = Instant::now();
        let adb = Adb::new(adb_path, serial.clone());
        match self.wait_for_boot(&adb, boot_started).await {
            Ok((seconds, version, api)) => {
                let _ = adb.set_animations_off().await;
                if config.network_isolation {
                    if let Err(error) = adb.set_network_offline(true).await {
                        log_line(
                            &self.paths,
                            &format!("Network isolation could not be applied: {error}"),
                        );
                    }
                }
                {
                    let mut inner = self.inner.lock().await;
                    inner.status = "running".to_string();
                    inner.boot_ms = Some(seconds);
                    inner.android_version = Some(version);
                    inner.api_level = api;
                    inner.error = None;
                    inner.last_activity = Some(Instant::now());
                }
                self.emit_snapshot().await;
                log_line(
                    &self.paths,
                    &format!("Android runtime ready after {} ms", seconds),
                );
                Ok(self.snapshot(&[]).await)
            }
            Err(error) => {
                let _ = self.kill_process().await;
                {
                    let mut inner = self.inner.lock().await;
                    inner.status = "error".to_string();
                    inner.error = Some(format!("{error}"));
                    inner.emulator = None;
                }
                self.emit_snapshot().await;
                Err(error)
            }
        }
    }

    async fn adopt_existing(
        &self,
        adb_path: &std::path::Path,
        config: &Config,
    ) -> Result<Option<RuntimeSnapshot>> {
        let devices = run_simple(adb_path, &["devices"], Duration::from_secs(15)).await?;
        if !devices.success {
            return Ok(None);
        }
        for line in devices.stdout.lines() {
            let mut parts = line.split_whitespace();
            let Some(serial) = parts.next() else { continue };
            let Some(state) = parts.next() else { continue };
            if !serial.starts_with("emulator-") || state != "device" {
                continue;
            }
            let adb = Adb::new(adb_path, serial.to_string());
            let avd = adb
                .shell("getprop ro.boot.qemu.avd_name", Duration::from_secs(6))
                .await
                .map(|result| result.stdout.trim().to_string())
                .unwrap_or_default();
            if avd != config.avd_name {
                continue;
            }
            let booted = adb
                .getprop("sys.boot_completed")
                .await
                .map(|value| value == "1")
                .unwrap_or(false);
            if !booted {
                continue;
            }
            let port = serial
                .strip_prefix("emulator-")
                .and_then(|value| value.parse::<u16>().ok());
            let version = adb
                .getprop("ro.build.version.release")
                .await
                .unwrap_or_default();
            let api = adb
                .getprop("ro.build.version.sdk")
                .await
                .ok()
                .and_then(|value| value.parse::<u32>().ok());
            {
                let mut inner = self.inner.lock().await;
                inner.status = "running".to_string();
                inner.serial = Some(serial.to_string());
                inner.port = port;
                inner.android_version = Some(version);
                inner.api_level = api;
                inner.error = None;
                inner.started_at = Some(Utc::now());
                inner.last_activity = Some(Instant::now());
            }
            self.emit_snapshot().await;
            log_line(
                &self.paths,
                &format!("Adopted existing Android runtime {serial}"),
            );
            return Ok(Some(self.snapshot(&[]).await));
        }
        Ok(None)
    }

    async fn wait_for_boot(
        &self,
        adb: &Adb,
        started: Instant,
    ) -> Result<(u64, String, Option<u32>)> {
        let timeout = Duration::from_secs(300);
        loop {
            if started.elapsed() > timeout {
                bail!("Android did not finish booting within five minutes. The emulator log may identify a hardware acceleration or memory problem.");
            }
            {
                let mut inner = self.inner.lock().await;
                if let Some(process) = inner.emulator.as_mut() {
                    if let Ok(Some(status)) = process.child.try_wait() {
                        let log = process.log_path.display().to_string();
                        inner.emulator = None;
                        inner.status = "error".to_string();
                        inner.error = Some(format!(
                            "Android Emulator exited during boot (code {}). See {}",
                            status.code().unwrap_or(-1),
                            log
                        ));
                        bail!("{}", inner.error.clone().unwrap_or_default());
                    }
                }
            }
            let booted = adb
                .getprop("sys.boot_completed")
                .await
                .map(|value| value.trim() == "1")
                .unwrap_or(false);
            if booted {
                let version = adb
                    .getprop("ro.build.version.release")
                    .await
                    .unwrap_or_else(|_| "15".to_string());
                let api = adb
                    .getprop("ro.build.version.sdk")
                    .await
                    .ok()
                    .and_then(|value| value.parse::<u32>().ok());
                return Ok((started.elapsed().as_millis() as u64, version, api));
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    async fn kill_process(&self) {
        let mut child = {
            let mut inner = self.inner.lock().await;
            inner.emulator.take().map(|process| process.child)
        };
        if let Some(child) = child.as_mut() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }

    pub async fn stop(&self) -> Result<RuntimeSnapshot> {
        let _guard = self.start_lock.lock().await;
        let (serial, has_process) = {
            let mut inner = self.inner.lock().await;
            if inner.status == "stopped" {
                return Ok(self.snapshot(&[]).await);
            }
            inner.status = "stopping".to_string();
            (inner.serial.clone(), inner.emulator.is_some())
        };
        self.emit_snapshot().await;
        if let Some(serial) = serial {
            let tools = self.toolchain().await;
            if let Some(adb_path) = tools.adb {
                let _ = run_simple(
                    &adb_path,
                    &["-s", &serial, "emu", "kill"],
                    Duration::from_secs(15),
                )
                .await;
            }
        }
        if has_process {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let exited = {
                    let mut inner = self.inner.lock().await;
                    match inner.emulator.as_mut() {
                        Some(process) => process.child.try_wait().ok().flatten().is_some(),
                        None => true,
                    }
                };
                if exited || Instant::now() > deadline {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            self.kill_process().await;
        }
        {
            let mut inner = self.inner.lock().await;
            inner.status = "stopped".to_string();
            inner.serial = None;
            inner.port = None;
            inner.started_at = None;
            inner.boot_ms = None;
            inner.error = None;
            inner.display_mode = None;
            inner.last_activity = None;
        }
        self.emit_snapshot().await;
        log_line(&self.paths, "Android runtime stopped");
        Ok(self.snapshot(&[]).await)
    }

    /// Called during application shutdown. Best effort.
    pub async fn shutdown(&self) {
        let _ = self.stop().await;
    }

    pub async fn kill_stale_for_avd(&self) -> Result<()> {
        let config = self.config.read().await.clone();
        let tools = Toolchain::discover(&config, &self.paths);
        let Some(adb_path) = tools.adb else {
            return Ok(());
        };
        let devices = run_simple(&adb_path, &["devices"], Duration::from_secs(10)).await?;
        for line in devices.stdout.lines() {
            let mut parts = line.split_whitespace();
            let (Some(serial), Some(_state)) = (parts.next(), parts.next()) else {
                continue;
            };
            if !serial.starts_with("emulator-") {
                continue;
            }
            let adb = Adb::new(&adb_path, serial);
            if let Ok(result) = adb
                .shell("getprop ro.boot.qemu.avd_name", Duration::from_secs(4))
                .await
            {
                if result.stdout.trim() == config.avd_name {
                    let _ = adb.raw(&["emu", "kill"], Duration::from_secs(10)).await;
                }
            }
        }
        Ok(())
    }
}

fn serial_for_port(port: u16) -> String {
    format!("emulator-{port}")
}

async fn choose_port(adb_path: &std::path::Path) -> Result<u16> {
    let devices = run_simple(adb_path, &["devices"], Duration::from_secs(10)).await?;
    let used = devices
        .stdout
        .lines()
        .filter_map(|line| {
            line.strip_prefix("emulator-")
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|value| value.parse::<u16>().ok())
        })
        .collect::<Vec<_>>();
    for port in (5554..=5584).step_by(2) {
        if !used.contains(&port) {
            return Ok(port);
        }
    }
    bail!("No free Android Emulator console port is available")
}

fn log_line(paths: &AppPaths, line: &str) {
    use std::io::Write;
    let path = paths.log_dir.join("runtime.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{} {}", Utc::now().to_rfc3339(), line);
    }
}

pub fn command_output(result: CommandResult) -> Result<String> {
    if result.success {
        Ok(result.stdout)
    } else {
        bail!("{}", result.combined())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adb_serial_uses_the_console_port() {
        assert_eq!(serial_for_port(5554), "emulator-5554");
        assert_eq!(serial_for_port(5584), "emulator-5584");
    }
}
