# DroidRun

<p align="center">
  <img src="src/assets/logo.png" width="112" alt="DroidRun" />
</p>

<p align="center"><strong>Double-click an Android APK. It opens in a Windows window.</strong></p>

DroidRun is a local-first Windows 11 host for Android applications. It provisions a
headless Android 15 emulator, installs the APK, and attaches a native desktop window
through scrcpy. There is no Android Studio project, no visible emulator, and no ADB
terminal in the normal workflow.

<p align="center">
  <img src="docs/media/dashboard.png" width="100%" alt="DroidRun library dashboard with a running Android app" />
</p>

<p align="center">
  <img src="docs/media/app-window.png" width="30%" alt="F-Droid running in a native DroidRun window" />
  <br />
  <em>F-Droid 2.0.3 running in a real desktop window, after a double-click launch.</em>
</p>

## Install

[Download the latest Windows installer](https://github.com/Tagiyevffm/DroidRun/releases/latest)
and run it. The package is per-user and does not require administrator rights. On first
use, DroidRun downloads the official Android SDK components it needs after you accept
Google's terms.

Windows 11 protects default-app choices. The first time you open an APK, Windows may
ask which app should handle it: choose **DroidRun** and select **Always**. If another
APK tool currently owns the extension, set DroidRun in **Settings → Open Windows Default
Apps** inside the app.

## What actually works

- **Explorer integration.** The Windows installer registers a per-user `.apk`
  association. Opening an APK starts DroidRun (or forwards the path to the running
  instance), verifies the package, installs it, and opens its window.
- **Real Android runtime.** Android 15 / API 35 Google APIs x86_64 running under
  Google's Android Emulator with Windows Hypervisor Platform (WHPX). This is a real
  Android framework and ART runtime, not a translation shim.
- **Real desktop windows.** Each app gets its own scrcpy 3.3.4 SDL window on a
  dedicated Android virtual display. Mouse, touch, keyboard, scroll and clipboard
  input are forwarded by scrcpy. Android is not screen-recorded into a fake mock.
- **Multiple apps.** Up to three app windows by default; one runtime is reused, and
  repeated launches focus the existing window instead of creating duplicates.
- **APK inspection without external tools.** A Rust binary parser reads the Android
  manifest, resources, icon, permissions, SDK levels and native ABIs. It flags
  unsupported ARM-only packages before installation.
- **Runtime controls.** Start, stop and restart Android; watch boot state, memory,
  CPU and active windows; configure RAM, cores, display size/DPI and idle shutdown.
- **Diagnostics.** Filterable logcat workspace, crash detection, error history, and a
  JSON diagnostic report that can be saved for support.
- **Network isolation option.** Toggles Android airplane mode. This is an app-level
  convenience, not a firewall or a hostile-code security boundary.
- **No telemetry.** DroidRun has no analytics, accounts, or cloud service. User data
  stays under `%LOCALAPPDATA%\DroidRun\data`.

## Requirements

| | |
|---|---|
| OS | Windows 11, x64 |
| CPU | Intel or AMD with hardware virtualization enabled in firmware |
| Windows feature | **Windows Hypervisor Platform** enabled |
| Memory | 8 GB recommended; 4 GB is insufficient for a usable Android image |
| Disk | ~3 GB during setup, ~4–6 GB after first boot |
| Network | Required only for first-run provisioning and optional SDK updates |

DroidRun does **not** bundle or redistribute the Android SDK, emulator, or system
image. On first run it downloads the official command-line tools, platform-tools,
Android Emulator and Android 15 Google APIs x86_64 image directly from Google after
the user accepts Google's Android SDK terms. scrcpy is downloaded from its official
GitHub release and checked against a pinned SHA-256 digest.

## Install

### From the installer

Run the DroidRun NSIS installer (`DroidRun_0.1.0_x64-setup.exe`). It installs for the
current user, registers the optional `.apk` association, and creates Start Menu and
desktop shortcuts.

### From source

Prerequisites: Node.js 20+, Rust stable (MSVC toolchain), Visual Studio 2022 Build
Tools with the Windows SDK, and the WebView2 runtime (included in current Windows 11).

```powershell
git clone <repository-url> DroidRun
cd DroidRun
npm install
npm run tauri dev
```

Create a release build and NSIS installer:

```powershell
npm run build:app
# src-tauri/target/release/bundle/nsis/DroidRun_0.1.0_x64-setup.exe
```

Development builds do not register the `.apk` association. Use **Open APK** or drag
an APK onto the window when running from source.

## First run

1. Launch DroidRun. The setup screen lists each component and whether it is present.
2. Review and accept the Android SDK terms. This is required before downloading.
3. Choose **Set up Android runtime**. Downloads are staged and verified where a pinned
   digest exists. The screen reports real download and installation stages.
4. DroidRun creates a private AVD under `%LOCALAPPDATA%\DroidRun\data\avd` and enables
   WHPX acceleration. It does not create or modify your personal AVDs.
5. Open an APK. The first launch boots Android (typically 30–90 seconds on this class
   of hardware); later launches reuse the warm runtime.

If WHPX is unavailable, setup stops with an actionable message instead of silently
falling back to an unusably slow emulator.

## Using DroidRun

- **Open APK / drag and drop** adds an app. Installed apps appear in the library and
  can be reopened without touching the original file.
- **Double-click in Explorer** works after the NSIS installer registers the file
  association. Windows 11 may ask you to confirm the handler on the first open: choose
  DroidRun and select **Always**. Windows protects default-app choices, so an installer
  cannot silently override an existing one. A second APK is queued through Tauri's
  single-instance channel.
- **Ctrl+O** opens the APK picker.
- Android's own first-run permission prompts (notifications, location, storage and so
  on) appear inside the app window and are answered there with the mouse or keyboard.
- An app window closes with its normal Windows close button. DroidRun stops the app
  and destroys its virtual display; the Android runtime stays warm.
- When the last window closes, the runtime stops after the idle timeout (5 minutes by
  default). This can be disabled in Settings.
- **Runtime** shows resource usage and controls. **Logs** reads logcat on demand.
  **Diagnostics** reports detected components, IP address, error history and the
  exact paths in use.

### Keyboard and mouse

scrcpy injects standard mouse and physical keyboard events into Android. Android's
IME is configured to appear on the app's virtual display
(`--display-ime-policy=local`), so the on-screen keyboard is usable for fields where
a physical keyboard is not enough. Media keys and some vendor-specific keys may be
consumed by Windows first.

## How it works

```text
Explorer .apk
      │  NSIS file association: DroidRun.exe "%1"
      ▼
Tauri single-instance ──► pending APK queue ──► React launch flow
                                                    │
                               Rust: AXML + resources.arsc parser
                                                    │
                          Headless Android Emulator (WHPX)
                                      ADB install -r -d
                                                    │
              scrcpy --new-display=WxH/DPI ──► Android display id
                                                    │
                       adb shell am start -W --display <id> -n <component>
                                                    │
                                     native Windows app window
```

DroidRun creates the virtual display first, waits for scrcpy to report its display id,
then starts the launcher activity on that display. This ordering is deliberate: the
scrcpy 3.3.4 `--start-app` path fails on the Android 15 emulator image with
`No known display id to start app`. The tested sequence is documented in
[docs/RESEARCH.md](docs/RESEARCH.md).

More detail:

- [Architecture](docs/ARCHITECTURE.md)
- [Technical research and decision log](docs/RESEARCH.md)
- [Security and privacy](docs/SECURITY.md)
- [Limitations and known issues](docs/LIMITATIONS.md)
- [Troubleshooting](docs/TROUBLESHOOTING.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)

## Data locations

| Path | Contents |
|---|---|
| `%LOCALAPPDATA%\DroidRun\data\config.json` | User settings |
| `%LOCALAPPDATA%\DroidRun\data\apps.json` | App library registry |
| `%LOCALAPPDATA%\DroidRun\data\android-sdk` | Google SDK packages and emulator |
| `%LOCALAPPDATA%\DroidRun\data\avd` | DroidRun's private AVD |
| `%LOCALAPPDATA%\DroidRun\data\tools` | scrcpy and the private Java runtime |
| `%LOCALAPPDATA%\DroidRun\data\logs` | Emulator, scrcpy and runtime logs |
| `%LOCALAPPDATA%\DroidRun\data\cache` | Download staging |

If an existing Android SDK is configured in Settings, DroidRun uses it instead of
downloading another copy. Its AVD and logs remain isolated under the DroidRun data
directory.

## Development

```powershell
npm install            # frontend dependencies
npm run tauri dev      # Vite + Tauri development
npm run build          # TypeScript check + production frontend bundle
npm test               # frontend unit tests (Vitest)
cargo test --manifest-path src-tauri/Cargo.toml   # Rust unit tests
cargo check --manifest-path src-tauri/Cargo.toml
```

The backend is Rust (Tauri 2, Tokio). The frontend is React 19 + TypeScript + Vite.
No CSS framework is used; the interface is hand-built to keep the bundle small and
the visual system consistent.

```text
src/                       React UI, typed IPC wrappers, formatting, tests
src-tauri/src/
  apk/                     AXML, resources.arsc, ZIP and icon readers
  runtime/                 toolchain, bootstrap, emulator, ADB, scrcpy
  apps.rs                  install/launch queue and app registry
  diagnostics.rs           logcat parsing and crash detection
  config.rs                settings and data paths
  lib.rs                   Tauri commands, events, lifecycle
docs/                      architecture, research, security, limitations
```

## Status and scope

DroidRun is an early-stage project. Windows 11 is the only supported host. The core
launch path, APK association, multi-window reuse and diagnostics are implemented and
tested on real Android emulator hardware. It intentionally does not hide Android from
the user: a real Android runtime is running behind the window, and games or apps with
hardware-level anti-cheat/DRM may refuse to run in an emulator.

See [docs/LIMITATIONS.md](docs/LIMITATIONS.md) before expecting a specific app to
work. ARM-only APKs, Google Play licensing flows, bank/DRM apps and apps that require
physical sensors are common failure cases.

## License

DroidRun source is released under the MIT License. Android SDK components, the
Android Emulator, system images and scrcpy retain their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Android is a trademark of Google
LLC. DroidRun is not affiliated with Google or Genymobile.
