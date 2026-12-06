//! One-time runtime provisioning.
//!
//! DroidRun does not redistribute the Android SDK. The user explicitly accepts
//! Google's Android SDK terms in the UI and the SDK is downloaded directly from
//! Google. scrcpy is downloaded from its official GitHub release under the
//! Apache-2.0 license.

use crate::config::{AppPaths, Config};
use crate::models::{SetupProgress, RUNTIME_IMAGE};
use crate::runtime::adb::hide_console_std;
use crate::runtime::tools::{find_java, find_sdk_tool, Toolchain};
use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const CMDLINE_TOOLS_URL: &str =
    "https://dl.google.com/android/repository/commandlinetools-win-13114758_latest.zip";
const SCRCPY_URL: &str =
    "https://github.com/Genymobile/scrcpy/releases/download/v3.3.4/scrcpy-win64-v3.3.4.zip";
const SCRCPY_SHA256: &str = "d8a155b7c180b7ca4cdadd40712b8750b63f3aab48cb5b8a2a39ac2d0d4c5d38";
const JRE_URL: &str =
    "https://api.adoptium.net/v3/binary/latest/17/ga/windows/x64/jre/hotspot/normal/eclipse";
pub const SDK_PACKAGES: [&str; 3] = ["platform-tools", "emulator", RUNTIME_IMAGE];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupError {
    pub message: String,
    pub hint: Option<String>,
}

fn emit(
    app: &AppHandle,
    stage: &str,
    message: impl Into<String>,
    percent: f32,
    done: bool,
    error: Option<String>,
) {
    let _ = app.emit(
        "setup://progress",
        SetupProgress {
            stage: stage.to_string(),
            message: message.into(),
            percent,
            done,
            error,
        },
    );
}

fn setup_err(app: &AppHandle, message: impl Into<String>, percent: f32) -> anyhow::Error {
    let message = message.into();
    emit(app, "error", &message, percent, true, Some(message.clone()));
    anyhow::anyhow!(message)
}
/// Provision the runtime. `license_accepted` must originate from the user's
/// explicit agreement to Google's Android SDK License Agreement.
pub async fn setup_runtime(
    app: AppHandle,
    paths: &AppPaths,
    config: &Config,
    license_accepted: bool,
) -> Result<()> {
    if !license_accepted {
        bail!("Android SDK license acceptance is required before downloading the runtime.");
    }
    emit(
        &app,
        "checking",
        "Inspecting existing Android tooling...",
        2.0,
        false,
        None,
    );

    let mut toolchain = Toolchain::discover(config, paths);
    let sdk_root = if toolchain.adb.is_none()
        && toolchain.emulator.is_none()
        && toolchain.sdkmanager.is_none()
    {
        paths.sdk_dir.clone()
    } else {
        toolchain.sdk_root.clone()
    };
    std::fs::create_dir_all(&sdk_root)?;

    // Java is needed only by the SDK command-line tools.
    if !java_supported(toolchain.java.as_deref()) {
        emit(
            &app,
            "java",
            "Downloading Java 17 runtime (about 45 MB)...",
            5.0,
            false,
            None,
        );
        let jre_zip = paths.cache_dir.join("temurin-jre17.zip");
        download(&app, JRE_URL, &jre_zip, "java", 5.0).await?;
        let jre_dir = extract_jre(&jre_zip, &paths.tools_dir)?;
        let java = jre_dir.join("bin").join("java.exe");
        if !java.is_file() {
            return Err(setup_err(
                &app,
                "Downloaded Java runtime is incomplete.",
                8.0,
            ));
        }
        toolchain.java = Some(java);
        emit(&app, "java", "Java 17 runtime ready.", 10.0, false, None);
    } else {
        emit(
            &app,
            "java",
            "Using the installed Java runtime.",
            10.0,
            false,
            None,
        );
    }

    let mut sdkmanager = toolchain.sdkmanager.clone();
    if sdkmanager.is_none() {
        emit(
            &app,
            "sdk-tools",
            "Downloading Android command-line tools...",
            12.0,
            false,
            None,
        );
        let zip_path = paths.cache_dir.join("commandlinetools-win.zip");
        download(&app, CMDLINE_TOOLS_URL, &zip_path, "sdk-tools", 12.0).await?;
        let target = sdk_root.join("cmdline-tools").join("latest");
        install_cmdline_tools(&zip_path, &target)?;
        sdkmanager = find_sdk_tool(&sdk_root, "sdkmanager.bat");
        if sdkmanager.is_none() {
            return Err(setup_err(
                &app,
                "Android command-line tools were downloaded but sdkmanager was not found.",
                18.0,
            ));
        }
        emit(
            &app,
            "sdk-tools",
            "Android command-line tools ready.",
            20.0,
            false,
            None,
        );
    } else {
        emit(
            &app,
            "sdk-tools",
            "Using installed Android command-line tools.",
            20.0,
            false,
            None,
        );
    }
    let sdkmanager = sdkmanager.expect("checked above");
    let avdmanager = toolchain
        .avdmanager
        .clone()
        .or_else(|| find_sdk_tool(&sdk_root, "avdmanager.bat"));
    let java =
        toolchain.java.clone().or_else(find_java).ok_or_else(|| {
            anyhow::anyhow!("No Java runtime is available for the Android SDK tools")
        })?;
    let java_home = java
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| anyhow::anyhow!("Invalid Java installation path"))?
        .to_path_buf();

    emit(
        &app,
        "licenses",
        "Accepting Android SDK licenses for platform-tools, emulator and the Android 15 image...",
        22.0,
        false,
        None,
    );
    let license_result = run_batch_with_input(
        &sdkmanager,
        &["--sdk_root", &sdk_root.to_string_lossy(), "--licenses"],
        "y\n".repeat(64),
        &java_home,
        Duration::from_secs(240),
    )
    .await;
    if let Err(error) = license_result {
        return Err(setup_err(
            &app,
            format!("Could not accept Android SDK licenses: {error}"),
            22.0,
        ));
    }

    let steps = [
        (
            "platform-tools",
            "Downloading Android platform-tools (ADB)...",
            30.0,
            42.0,
        ),
        ("emulator", "Downloading Android Emulator...", 42.0, 58.0),
        (
            RUNTIME_IMAGE,
            "Downloading Android 15 Google APIs x86_64 system image (about 2 GB)...",
            58.0,
            88.0,
        ),
    ];
    for (package, message, start, end) in steps {
        emit(&app, "sdk", message, start, false, None);
        let args = ["--sdk_root", &sdk_root.to_string_lossy(), package];
        let result = run_batch_with_input(
            &sdkmanager,
            &args,
            "y\n".repeat(32),
            &java_home,
            Duration::from_secs(3600),
        )
        .await;
        if let Err(error) = result {
            return Err(setup_err(
                &app,
                format!("Android SDK package {package} could not be installed: {error}"),
                start,
            ));
        }
        emit(
            &app,
            "sdk",
            format!("Installed {package}."),
            end,
            false,
            None,
        );
    }

    if toolchain.scrcpy.is_none() {
        emit(
            &app,
            "scrcpy",
            "Downloading scrcpy 3.3.4 (Apache-2.0 display bridge)...",
            89.0,
            false,
            None,
        );
        let zip_path = paths.cache_dir.join("scrcpy-win64-v3.3.4.zip");
        download(&app, SCRCPY_URL, &zip_path, "scrcpy", 89.0).await?;
        verify_sha256(&zip_path, SCRCPY_SHA256)?;
        install_scrcpy(&zip_path, &paths.tools_dir.join("scrcpy"))?;
        emit(
            &app,
            "scrcpy",
            "scrcpy display bridge ready.",
            93.0,
            false,
            None,
        );
    }

    let avdmanager = avdmanager
        .or_else(|| find_sdk_tool(&sdk_root, "avdmanager.bat"))
        .ok_or_else(|| {
            setup_err(
                &app,
                "avdmanager was not installed by the Android SDK.",
                93.0,
            )
        })?;
    if !paths
        .avd_dir
        .join(format!("{}.ini", config.avd_name))
        .is_file()
        && !paths
            .avd_dir
            .join(format!("{}.avd", config.avd_name))
            .join("config.ini")
            .is_file()
    {
        emit(
            &app,
            "avd",
            "Creating the private DroidRun Android device...",
            94.0,
            false,
            None,
        );
        create_avd(&app, &avdmanager, &java_home, paths, config, &sdk_root).await?;
    }
    apply_avd_config(paths, config)?;
    emit(
        &app,
        "verify",
        "Verifying the Android runtime...",
        97.0,
        false,
        None,
    );

    let refreshed = Toolchain::discover(
        &Config {
            sdk_path: Some(sdk_root.display().to_string()),
            ..config.clone()
        },
        paths,
    );
    let missing = refreshed.missing();
    if !missing.is_empty() {
        let details = missing.join("; ");
        if missing
            .iter()
            .any(|item| item.starts_with("Hardware acceleration"))
        {
            return Err(setup_err(
                &app,
                format!("Android components are installed, but the runtime cannot start yet: {details}. Enable Windows Hypervisor Platform in Turn Windows features on or off, then reboot."),
                99.0,
            ));
        }
        return Err(setup_err(
            &app,
            format!("Runtime setup finished with missing components: {details}"),
            99.0,
        ));
    }
    emit(
        &app,
        "done",
        "Android runtime is ready. Double-click an APK to launch it.",
        100.0,
        true,
        None,
    );
    Ok(())
}
fn java_supported(java: Option<&Path>) -> bool {
    let Some(java) = java else {
        return false;
    };
    let mut command = std::process::Command::new(java);
    command
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console_std(&mut command);
    let Ok(output) = command.output() else {
        return false;
    };
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let version = text
        .split("version")
        .nth(1)
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .split(['.', '-', '+'])
        .next()
        .and_then(|value| value.parse::<u32>().ok());
    version.is_some_and(|value| value >= 17)
}

async fn run_batch_with_input(
    batch: &Path,
    args: &[&str],
    input: String,
    java_home: &Path,
    timeout: Duration,
) -> Result<String> {
    let manager = batch.to_string_lossy().replace('"', "");
    let mut command_line = format!("\"{manager}\"");
    for arg in args {
        command_line.push(' ');
        command_line.push_str(&quote_windows_arg(arg));
    }
    let mut command = Command::new("cmd.exe");
    command
        .arg("/C")
        .arg(&command_line)
        .env("JAVA_HOME", java_home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::runtime::adb::hide_console(&mut command);
    let mut child = command
        .spawn()
        .with_context(|| format!("could not start {}", batch.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
    let output = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| anyhow::anyhow!("Android SDK tool timed out"))?
        .context("Android SDK tool failed")?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() {
        let useful = text
            .lines()
            .filter(|line| {
                !line.trim().is_empty()
                    && !line.contains("Loading local repository")
                    && !line.contains("Fetch remote repository")
                    && !line.contains("%")
            })
            .take(20)
            .collect::<Vec<_>>()
            .join("\n");
        bail!("{}", useful.trim());
    }
    Ok(text)
}

fn quote_windows_arg(value: &str) -> String {
    if value.contains(' ') || value.contains('&') || value.contains(';') || value.contains('(') {
        format!("\"{}\"", value.replace('"', ""))
    } else {
        value.to_string()
    }
}

async fn create_avd(
    app: &AppHandle,
    avdmanager: &Path,
    java_home: &Path,
    paths: &AppPaths,
    config: &Config,
    sdk_root: &Path,
) -> Result<()> {
    std::fs::create_dir_all(&paths.avd_dir)?;
    let args = [
        "create",
        "avd",
        "-n",
        &config.avd_name,
        "-k",
        RUNTIME_IMAGE,
        "-d",
        "pixel_6",
        "--force",
    ];
    let sdk_root_string = sdk_root.to_string_lossy().to_string();
    let mut args_with_root: Vec<&str> = vec!["--sdk_root", sdk_root_string.as_str()];
    args_with_root.extend(args.iter().copied());
    let manager = avdmanager.to_string_lossy().replace('"', "");
    let mut line = format!("\"{manager}\"");
    for arg in args_with_root {
        line.push(' ');
        line.push_str(&quote_windows_arg(arg));
    }
    let mut command = Command::new("cmd.exe");
    command
        .arg("/C")
        .arg(line)
        .env("JAVA_HOME", java_home)
        .env("ANDROID_AVD_HOME", &paths.avd_dir)
        .env("ANDROID_SDK_ROOT", sdk_root)
        .env("ANDROID_HOME", sdk_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::runtime::adb::hide_console(&mut command);
    let mut child = command.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"no\n").await;
        let _ = stdin.shutdown().await;
    }
    let output = tokio::time::timeout(Duration::from_secs(120), child.wait_with_output())
        .await
        .map_err(|_| anyhow::anyhow!("avdmanager timed out"))??;
    if !output.status.success() {
        return Err(setup_err(
            app,
            format!(
                "Could not create the DroidRun AVD: {}",
                String::from_utf8_lossy(&output.stderr)
            ),
            95.0,
        ));
    }
    emit(
        app,
        "avd",
        "DroidRun virtual device created.",
        96.0,
        false,
        None,
    );
    Ok(())
}

pub fn apply_avd_config(paths: &AppPaths, config: &Config) -> Result<()> {
    let config_ini = paths
        .avd_dir
        .join(format!("{}.avd", config.avd_name))
        .join("config.ini");
    if !config_ini.is_file() {
        return Ok(());
    }
    let text = std::fs::read_to_string(&config_ini)?;
    let gpu = match config.gpu_mode.as_str() {
        "host" => "host",
        "swiftshader" => "swiftshader_indirect",
        _ => "auto",
    };
    let overrides = [
        ("hw.ramSize", config.ram_mb.to_string()),
        (
            "vm.heapSize",
            (config.ram_mb / 8).clamp(128, 512).to_string(),
        ),
        ("hw.cpu.ncore", config.cpu_cores.to_string()),
        ("hw.gpu.enabled", "yes".to_string()),
        ("hw.gpu.mode", gpu.to_string()),
        ("hw.keyboard", "yes".to_string()),
        ("hw.mainKeys", "no".to_string()),
        ("showDeviceFrame", "no".to_string()),
        ("disk.dataPartition.size", "4G".to_string()),
        ("hw.audioInput", "no".to_string()),
        ("hw.audioOutput", "no".to_string()),
        ("hw.camera.back", "none".to_string()),
        ("hw.camera.front", "none".to_string()),
        ("hw.lcd.width", "1080".to_string()),
        ("hw.lcd.height", "1920".to_string()),
        ("hw.lcd.density", "320".to_string()),
        ("fastboot.forceColdBoot", "yes".to_string()),
        ("fastboot.forceFastBoot", "no".to_string()),
    ];
    let mut lines = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in text.lines() {
        if let Some((key, _)) = line.split_once('=') {
            if let Some((_, value)) = overrides
                .iter()
                .find(|(override_key, _)| *override_key == key)
            {
                lines.push(format!("{key}={value}"));
                seen.insert(key.to_string());
                continue;
            }
        }
        lines.push(line.to_string());
    }
    for (key, value) in overrides {
        if !seen.contains(key) {
            lines.push(format!("{key}={value}"));
        }
    }
    std::fs::write(config_ini, lines.join("\n"))?;
    Ok(())
}

async fn download(
    app: &AppHandle,
    url: &str,
    target: &Path,
    stage: &str,
    percent: f32,
) -> Result<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = target.with_extension("part");
    let client = reqwest::Client::builder()
        .user_agent("DroidRun/0.1 Android runtime setup")
        .connect_timeout(Duration::from_secs(30))
        .build()?;
    let response = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("could not connect to {url}"))?;
    if !response.status().is_success() {
        bail!("download failed with HTTP {}: {url}", response.status());
    }
    let total = response.content_length();
    let mut file = tokio::fs::File::create(&partial).await?;
    let mut stream = response.bytes_stream();
    let mut received = 0u64;
    let mut last_report = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("download interrupted")?;
        file.write_all(&chunk).await?;
        received += chunk.len() as u64;
        if received - last_report > 16 * 1024 * 1024 {
            last_report = received;
            let mb = received / 1_048_576;
            let message = if let Some(total) = total {
                format!("Downloading {} MB of {} MB...", mb, total / 1_048_576)
            } else {
                format!("Downloading {} MB...", mb)
            };
            emit(app, stage, message, percent, false, None);
        }
    }
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&partial, target).await?;
    emit(
        app,
        stage,
        format!("Downloaded {} MB.", received / 1_048_576),
        percent,
        false,
        None,
    );
    Ok(())
}

fn verify_sha256(path: &Path, expected: &str) -> Result<()> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let actual = hex::encode(hasher.finalize());
    if actual != expected {
        bail!("Downloaded scrcpy archive failed its SHA-256 integrity check");
    }
    Ok(())
}
fn install_cmdline_tools(zip_path: &Path, target: &Path) -> Result<()> {
    let temp = target
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(".cmdline-tools-extracting");
    if temp.exists() {
        std::fs::remove_dir_all(&temp)?;
    }
    std::fs::create_dir_all(&temp)?;
    extract_zip(zip_path, &temp)?;
    let sdkmanager = find_recursive(&temp, "sdkmanager.bat").ok_or_else(|| {
        anyhow::anyhow!("The command-line tools archive did not contain sdkmanager.bat")
    })?;
    let cmdline_root = sdkmanager
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| anyhow::anyhow!("Unexpected command-line tools layout"))?;
    if target.exists() {
        std::fs::remove_dir_all(target)?;
    }
    copy_dir_all(cmdline_root, target)?;
    let _ = std::fs::remove_dir_all(temp);
    Ok(())
}

fn install_scrcpy(zip_path: &Path, target: &Path) -> Result<()> {
    let temp = target
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(".scrcpy-extracting");
    if temp.exists() {
        std::fs::remove_dir_all(&temp)?;
    }
    std::fs::create_dir_all(&temp)?;
    extract_zip(zip_path, &temp)?;
    let exe = find_recursive(&temp, "scrcpy.exe")
        .ok_or_else(|| anyhow::anyhow!("The scrcpy archive did not contain scrcpy.exe"))?;
    let root = exe
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Unexpected scrcpy archive layout"))?;
    if target.exists() {
        std::fs::remove_dir_all(target)?;
    }
    copy_dir_all(root, target)?;
    let _ = std::fs::remove_dir_all(temp);
    Ok(())
}

fn extract_jre(zip_path: &Path, tools_dir: &Path) -> Result<PathBuf> {
    let temp = tools_dir.join(".jre-extracting");
    if temp.exists() {
        std::fs::remove_dir_all(&temp)?;
    }
    std::fs::create_dir_all(&temp)?;
    extract_zip(zip_path, &temp)?;
    let java = find_recursive(&temp, "java.exe")
        .ok_or_else(|| anyhow::anyhow!("The Java archive did not contain java.exe"))?;
    let home = java
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| anyhow::anyhow!("Unexpected Java archive layout"))?;
    let target = tools_dir.join("jre");
    if target.exists() {
        std::fs::remove_dir_all(&target)?;
    }
    copy_dir_all(home, &target)?;
    let _ = std::fs::remove_dir_all(temp);
    Ok(target)
}

fn extract_zip(zip_path: &Path, target: &Path) -> Result<()> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let output = target.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&output)?;
        } else {
            if let Some(parent) = output.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut file = std::fs::File::create(&output)?;
            std::io::copy(&mut entry, &mut file)?;
        }
    }
    Ok(())
}

fn find_recursive(root: &Path, name: &str) -> Option<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().and_then(|n| n.to_str()) == Some(name) {
                return Some(path);
            }
        }
    }
    None
}

fn copy_dir_all(source: &Path, target: &Path) -> Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let destination = target.join(entry.file_name());
        if path.is_dir() {
            copy_dir_all(&path, &destination)?;
        } else {
            std::fs::copy(&path, &destination)?;
        }
    }
    Ok(())
}
