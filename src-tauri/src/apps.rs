use crate::apk::analyzer::ApkAnalyzer;
use crate::config::AppPaths;
use crate::models::{ApkInfo, AppRegistry, InstalledApp, SessionInfo};
use crate::runtime::RuntimeController;
use crate::runtime::SessionManager;
use anyhow::{bail, Context, Result};
use chrono::Utc;
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, RwLock};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub app: InstalledApp,
    pub session: SessionInfo,
}

pub struct LaunchService {
    app: AppHandle,
    paths: AppPaths,
    runtime: Arc<RuntimeController>,
    sessions: Arc<SessionManager>,
    registry: RwLock<AppRegistry>,
    operation_lock: Mutex<()>,
}

impl LaunchService {
    pub fn new(
        app: AppHandle,
        paths: AppPaths,
        runtime: Arc<RuntimeController>,
        sessions: Arc<SessionManager>,
    ) -> Arc<Self> {
        let registry = load_registry(&paths.apps_file);
        Arc::new(Self {
            app,
            paths,
            runtime,
            sessions,
            registry: RwLock::new(registry),
            operation_lock: Mutex::new(()),
        })
    }

    pub async fn registry(&self) -> AppRegistry {
        self.registry.read().await.clone()
    }

    pub async fn analyze(&self, path: &Path) -> Result<ApkInfo> {
        let path = path.to_path_buf();
        tokio::task::spawn_blocking(move || ApkAnalyzer.analyze(&path))
            .await
            .context("APK analysis task failed")?
    }

    pub async fn install_only(&self, path: &Path) -> Result<InstalledApp> {
        let path = normalize_apk_path(path)?;
        let _guard = self.operation_lock.lock().await;
        self.emit_status("installing", &path, None);
        let info = self.analyze(&path).await?;
        self.ensure_compatible(&info)?;
        let installed = self.install_locked(&path, &info).await?;
        self.emit_status("installed", &path, None);
        Ok(installed)
    }

    async fn install_locked(&self, path: &Path, info: &ApkInfo) -> Result<InstalledApp> {
        if !self.runtime.is_running().await {
            self.emit_status("starting-runtime", path, None);
            self.runtime.start().await?;
        }
        let adb = self.runtime.adb_handle().await?;
        let _ = self.sessions.close_package(&info.package_name).await;
        self.emit_status("installing", path, None);
        adb.install_path(path).await?;
        let installed = InstalledApp {
            package_name: info.package_name.clone(),
            app_name: info.app_name.clone(),
            version_name: info.version_name.clone(),
            version_code: info.version_code,
            icon_data_url: info.icon_data_url.clone(),
            apk_path: Some(path.display().to_string()),
            permissions: info.permissions.clone(),
            last_launched_at: None,
            installed_at: Utc::now().to_rfc3339(),
            abis: info.native_abis.clone(),
        };
        self.upsert(installed).await
    }

    pub async fn install_and_launch(&self, path: &Path) -> Result<LaunchResult> {
        let path = normalize_apk_path(path)?;
        self.emit_status("queued", &path, None);
        let _guard = self.operation_lock.lock().await;
        let result = self.install_and_launch_locked(&path).await;
        match &result {
            Ok(value) => {
                let _ = self.app.emit("launch://finished", value);
            }
            Err(error) => {
                let _ = self.app.emit(
                    "launch://failed",
                    json!({
                        "path": path.display().to_string(),
                        "message": format!("{error:#}"),
                    }),
                );
            }
        }
        result
    }

    async fn install_and_launch_locked(&self, path: &Path) -> Result<LaunchResult> {
        self.emit_status("analyzing", path, None);
        let info = self.analyze(path).await?;
        self.ensure_compatible(&info)?;
        let installed = self.install_locked(path, &info).await?;
        self.emit_status("opening-window", path, Some(&installed.app_name));
        let session = self
            .sessions
            .open(&installed.package_name, &installed.app_name)
            .await?;
        let app = self.mark_launched(&installed.package_name).await?;
        Ok(LaunchResult { app, session })
    }

    pub async fn launch_installed(&self, package: &str) -> Result<LaunchResult> {
        self.emit_package_status("queued", package);
        let _guard = self.operation_lock.lock().await;
        let result = self.launch_installed_locked(package).await;
        match &result {
            Ok(value) => {
                let _ = self.app.emit("launch://finished", value);
            }
            Err(error) => {
                let _ = self.app.emit(
                    "launch://failed",
                    json!({
                        "packageName": package,
                        "message": format!("{error:#}"),
                    }),
                );
            }
        }
        result
    }

    async fn launch_installed_locked(&self, package: &str) -> Result<LaunchResult> {
        let installed = self
            .registry
            .read()
            .await
            .apps
            .iter()
            .find(|app| app.package_name == package)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("{package} is not in the DroidRun library"))?;
        self.emit_package_status("opening-window", package);
        if !self.runtime.is_running().await {
            self.runtime.start().await?;
        }
        let session = self.sessions.open(package, &installed.app_name).await?;
        let app = self.mark_launched(package).await?;
        Ok(LaunchResult { app, session })
    }

    pub async fn focus_or_launch(&self, package: &str) -> Result<Option<SessionInfo>> {
        match self.sessions.focus(package).await {
            Ok(session) => match self.mark_launched(package).await {
                Ok(_) => Ok(Some(session)),
                Err(_) => Ok(Some(session)),
            },
            Err(_) => self
                .launch_installed(package)
                .await
                .map(|result| Some(result.session)),
        }
    }

    pub async fn remove(&self, package: &str) -> Result<()> {
        let _guard = self.operation_lock.lock().await;
        let _ = self.sessions.close_package(package).await;
        if !self.runtime.is_running().await {
            self.runtime.start().await?;
        }
        let adb = self.runtime.adb_handle().await?;
        if adb.is_installed(package).await? {
            adb.uninstall(package).await?;
        }
        {
            let mut registry = self.registry.write().await;
            registry.apps.retain(|app| app.package_name != package);
        }
        self.save_registry().await?;
        self.emit_apps().await;
        Ok(())
    }

    async fn mark_launched(&self, package: &str) -> Result<InstalledApp> {
        let app = {
            let mut registry = self.registry.write().await;
            let app = registry
                .apps
                .iter_mut()
                .find(|app| app.package_name == package)
                .ok_or_else(|| anyhow::anyhow!("{package} is not in the DroidRun library"))?;
            app.last_launched_at = Some(Utc::now().to_rfc3339());
            app.clone()
        };
        self.save_registry().await?;
        self.emit_apps().await;
        Ok(app)
    }

    async fn upsert(&self, mut installed: InstalledApp) -> Result<InstalledApp> {
        {
            let mut registry = self.registry.write().await;
            if let Some(existing) = registry
                .apps
                .iter()
                .find(|app| app.package_name == installed.package_name)
            {
                installed.installed_at = existing.installed_at.clone();
                installed.last_launched_at = existing.last_launched_at.clone();
            }
            registry
                .apps
                .retain(|app| app.package_name != installed.package_name);
            registry.apps.push(installed.clone());
            registry
                .apps
                .sort_by(|a, b| a.app_name.to_lowercase().cmp(&b.app_name.to_lowercase()));
        }
        self.save_registry().await?;
        self.emit_apps().await;
        Ok(installed)
    }

    async fn save_registry(&self) -> Result<()> {
        let registry = self.registry.read().await.clone();
        let json = serde_json::to_vec_pretty(&registry)?;
        let temporary = self.paths.apps_file.with_extension("json.tmp");
        std::fs::create_dir_all(&self.paths.data_dir)?;
        std::fs::write(&temporary, json)?;
        std::fs::rename(&temporary, &self.paths.apps_file)?;
        Ok(())
    }

    async fn emit_apps(&self) {
        let registry = self.registry().await;
        let _ = self.app.emit("apps://changed", &registry);
    }

    fn ensure_compatible(&self, info: &ApkInfo) -> Result<()> {
        if info.compatibility.status == "unsupported" {
            bail!(
                "{} cannot run in DroidRun yet: {}",
                info.app_name,
                info.compatibility.reasons.join("; ")
            );
        }
        match info.compatibility.status.as_str() {
            "compatible" | "warning" => Ok(()),
            other => bail!("Unknown APK compatibility state: {other}"),
        }
    }

    fn emit_status(&self, stage: &str, path: &Path, app_name: Option<&str>) {
        let _ = self.app.emit(
            "launch://status",
            json!({
                "stage": stage,
                "path": path.display().to_string(),
                "appName": app_name,
            }),
        );
    }

    fn emit_package_status(&self, stage: &str, package: &str) {
        let _ = self.app.emit(
            "launch://status",
            json!({
                "stage": stage,
                "packageName": package,
            }),
        );
    }
}

fn normalize_apk_path(path: &Path) -> Result<PathBuf> {
    if path.as_os_str().is_empty() {
        bail!("No APK was provided");
    }
    let canonical = std::fs::canonicalize(path)
        .with_context(|| format!("APK not found: {}", path.display()))?;
    // std::fs::canonicalize returns a verbatim path on Windows (\\?\C:\...).
    // The UI compares paths as strings, so store the ordinary absolute form.
    #[cfg(windows)]
    let canonical = {
        let text = canonical.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{rest}"))
        } else if let Some(rest) = text.strip_prefix(r"\\?\") {
            PathBuf::from(rest.to_string())
        } else {
            canonical
        }
    };
    if !canonical.is_file() {
        bail!("Not a file: {}", canonical.display());
    }
    if !canonical
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("apk"))
    {
        bail!("DroidRun can only open .apk files");
    }
    Ok(canonical)
}

fn load_registry(path: &Path) -> AppRegistry {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn extract_apk_argument(args: &[String]) -> Option<PathBuf> {
    args.iter().skip(1).map(PathBuf::from).find(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("apk"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_apk_argument_from_argv() {
        let args = vec![
            "droidrun.exe".to_string(),
            "--flag".to_string(),
            r"C:\Users\me\Sample.APK".to_string(),
        ];
        assert_eq!(
            extract_apk_argument(&args),
            Some(PathBuf::from(r"C:\Users\me\Sample.APK"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn canonical_path_has_no_verbatim_prefix() {
        let directory = tempfile::tempdir().unwrap();
        let apk = directory.path().join("sample.apk");
        std::fs::write(&apk, b"not a real package").unwrap();
        let normalized = normalize_apk_path(&apk).unwrap();
        assert!(!normalized.to_string_lossy().starts_with(r"\\?\"));
        assert!(normalized.is_absolute());
    }
}
