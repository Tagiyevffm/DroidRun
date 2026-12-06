use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct CommandResult {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CommandResult {
    pub fn combined(&self) -> String {
        let mut out = self.stdout.trim().to_string();
        if !self.stderr.trim().is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(self.stderr.trim());
        }
        out
    }
}

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
pub fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn hide_console(_command: &mut Command) {}

#[cfg(windows)]
pub fn hide_console_std(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn hide_console_std(_command: &mut std::process::Command) {}

pub async fn run_process(
    program: impl AsRef<std::ffi::OsStr>,
    args: &[String],
    envs: &[(String, String)],
    timeout: Duration,
) -> Result<CommandResult> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in envs {
        command.env(key, value);
    }
    hide_console(&mut command);
    let child = command
        .spawn()
        .context("could not start external process")?;
    let output = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| anyhow::anyhow!("external process timed out after {}s", timeout.as_secs()))?
        .context("external process failed")?;
    Ok(CommandResult {
        success: output.status.success(),
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        stderr: String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n"),
    })
}

pub async fn run_simple(
    program: impl AsRef<std::ffi::OsStr>,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandResult> {
    let args = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    run_process(program, &args, &[], timeout).await
}

#[derive(Debug, Clone)]
pub struct Adb {
    pub adb_path: PathBuf,
    pub serial: String,
}

impl Adb {
    pub fn new(adb_path: impl Into<PathBuf>, serial: impl Into<String>) -> Self {
        Self {
            adb_path: adb_path.into(),
            serial: serial.into(),
        }
    }

    pub async fn raw(&self, args: &[&str], timeout: Duration) -> Result<CommandResult> {
        let mut all = vec!["-s".to_string(), self.serial.clone()];
        all.extend(args.iter().map(|arg| arg.to_string()));
        run_process(&self.adb_path, &all, &[], timeout).await
    }

    pub async fn shell(&self, command: &str, timeout: Duration) -> Result<CommandResult> {
        self.raw(&["shell", command], timeout).await
    }

    pub async fn shell_checked(&self, command: &str, timeout: Duration) -> Result<String> {
        let result = self.shell(command, timeout).await?;
        if !result.success {
            bail!("Android command failed: {}\n{}", command, result.combined());
        }
        if result.stdout.contains("Error:") || result.stdout.contains("Exception") {
            bail!("Android command failed: {}\n{}", command, result.combined());
        }
        Ok(result.stdout.trim().to_string())
    }

    pub async fn getprop(&self, key: &str) -> Result<String> {
        let result = self
            .shell(&format!("getprop {key}"), Duration::from_secs(10))
            .await?;
        Ok(result.stdout.trim().to_string())
    }

    pub async fn install(&self, apk: &Path) -> Result<CommandResult> {
        let path = apk.to_string_lossy().to_string();
        self.raw(&["install", "-r", "-d", &path], Duration::from_secs(300))
            .await
    }

    pub async fn install_path(&self, apk: &Path) -> Result<()> {
        if !apk.is_file() {
            bail!("APK not found: {}", apk.display());
        }
        let result = self.install(apk).await?;
        let output = result.combined();
        if !result.success || !output.contains("Success") {
            bail!(
                "Android rejected the APK installation: {}",
                friendly_install_error(&output)
            );
        }
        Ok(())
    }

    pub async fn uninstall(&self, package: &str) -> Result<()> {
        validate_package(package)?;
        let result = self
            .raw(&["uninstall", package], Duration::from_secs(120))
            .await?;
        if !result.success || !result.combined().contains("Success") {
            bail!(
                "Android could not uninstall {package}: {}",
                result.combined()
            );
        }
        Ok(())
    }

    pub async fn installed_packages(&self) -> Result<Vec<String>> {
        let result = self
            .shell("cmd package list packages -3", Duration::from_secs(20))
            .await?;
        if !result.success {
            bail!("Could not list Android packages: {}", result.combined());
        }
        let mut packages = result
            .stdout
            .lines()
            .filter_map(|line| line.trim().strip_prefix("package:"))
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        packages.sort();
        packages.dedup();
        Ok(packages)
    }

    pub async fn is_installed(&self, package: &str) -> Result<bool> {
        validate_package(package)?;
        let packages = self.installed_packages().await?;
        Ok(packages.iter().any(|installed| installed == package))
    }

    pub async fn resolve_launcher_activity(&self, package: &str) -> Result<String> {
        validate_package(package)?;
        let command = format!(
            "cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER {package}"
        );
        let output = self.shell(&command, Duration::from_secs(15)).await?;
        if !output.success {
            bail!("Could not resolve the launcher activity for {package}");
        }
        let component = output
            .stdout
            .lines()
            .map(str::trim)
            .filter(|line| line.contains('/'))
            .last()
            .unwrap_or_default()
            .to_string();
        if component.is_empty() {
            bail!("{package} has no launcher activity");
        }
        Ok(component)
    }

    pub async fn force_stop(&self, package: &str) -> Result<()> {
        validate_package(package)?;
        self.shell(&format!("am force-stop {package}"), Duration::from_secs(15))
            .await?;
        Ok(())
    }

    pub async fn start_on_primary_display(&self, package: &str) -> Result<()> {
        let component = self.resolve_launcher_activity(package).await?;
        let result = self
            .shell(
                &format!("am start -W -n {component}"),
                Duration::from_secs(30),
            )
            .await?;
        if !result.success || result.combined().contains("Error") {
            bail!("Could not start {package}: {}", result.combined());
        }
        Ok(())
    }

    pub async fn set_animations_off(&self) {
        for setting in [
            "settings put global window_animation_scale 0",
            "settings put global transition_animation_scale 0",
            "settings put global animator_duration_scale 0",
            "settings put global stay_on_while_plugged_in 3",
        ] {
            let _ = self.shell(setting, Duration::from_secs(8)).await;
        }
    }

    pub async fn set_network_offline(&self, offline: bool) -> Result<()> {
        let mode = if offline { "enable" } else { "disable" };
        let result = self
            .shell(
                &format!("cmd connectivity airplane-mode {mode}"),
                Duration::from_secs(15),
            )
            .await?;
        if !result.success {
            // Older Android images expose svc wifi/data when the newer
            // connectivity command is not available.
            let _ = self
                .shell("svc wifi disable", Duration::from_secs(10))
                .await;
            let _ = self
                .shell("svc data disable", Duration::from_secs(10))
                .await;
        }
        Ok(())
    }

    pub async fn logcat(&self, lines: usize, filter: Option<&str>) -> Result<String> {
        let count = lines.clamp(20, 5000).to_string();
        let command = if let Some(filter) = filter {
            let sanitized = filter
                .chars()
                .filter(|c| !c.is_control() && *c != '\'' && *c != '\"')
                .collect::<String>();
            format!("logcat -d -v threadtime -t {count} | grep -iE '{sanitized}'")
        } else {
            format!("logcat -d -v threadtime -t {count}")
        };
        let result = self.shell(&command, Duration::from_secs(30)).await?;
        if !result.success && !result.stdout.contains("--------- beginning of") {
            bail!("Could not read logcat: {}", result.combined());
        }
        Ok(result.stdout)
    }

    pub async fn ping(&self) -> bool {
        self.shell("echo droidrun", Duration::from_secs(6))
            .await
            .map(|result| result.success && result.stdout.contains("droidrun"))
            .unwrap_or(false)
    }
}

pub fn validate_package(package: &str) -> Result<()> {
    if package.is_empty()
        || package.len() > 255
        || !package
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
    {
        bail!("Invalid Android package name");
    }
    Ok(())
}

fn friendly_install_error(output: &str) -> String {
    if output.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE") {
        "A different build of this app is already installed. Uninstall it first, then install the APK again.".to_string()
    } else if output.contains("INSTALL_FAILED_VERSION_DOWNGRADE") {
        "This APK is an older version than the installed app. Uninstall the newer version first."
            .to_string()
    } else if output.contains("INSTALL_PARSE_FAILED_NO_CERTIFICATES") {
        "The APK is not signed. Android does not allow installing unsigned APKs.".to_string()
    } else if output.contains("INSTALL_FAILED_NO_MATCHING_ABIS") {
        "The APK contains no native code compatible with this x86_64 Android runtime.".to_string()
    } else if output.contains("INSTALL_FAILED_INSUFFICIENT_STORAGE") {
        "The Android runtime is out of storage. Increase its data partition or uninstall unused apps.".to_string()
    } else if output.contains("INSTALL_FAILED_OLDER_SDK") {
        "The APK requires a newer Android version than the DroidRun runtime provides.".to_string()
    } else {
        output.trim().to_string()
    }
}

pub fn command_result(result: CommandResult) -> Result<String> {
    if result.success {
        Ok(result.stdout.trim().to_string())
    } else {
        bail!("{}", result.combined())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_validation_rejects_shell_injection() {
        assert!(validate_package("com.example.app").is_ok());
        assert!(validate_package("com.example; rm -rf /").is_err());
        assert!(validate_package("").is_err());
    }
}
