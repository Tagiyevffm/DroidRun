# DroidRun architecture

DroidRun is a desktop host around a real Android emulator. The design goal is to make
the Android runtime an implementation detail of opening an APK, without pretending
that Android is native Windows software.

## System layers

```text
┌──────────────────────────────────────────────────────────────┐
│ React UI (Tauri WebView)                                     │
│ library · launch dock · runtime · logs · diagnostics · config│
└──────────────────────────────┬───────────────────────────────┘
                               │ typed invoke() / events
┌──────────────────────────────▼───────────────────────────────┐
│ Rust application core (Tauri 2)                              │
│                                                              │
│  LaunchService          RuntimeController     SessionManager │
│  registry + queue       emulator lifecycle    scrcpy windows │
│         │                     │                    │         │
│         ├── ApkAnalyzer       ├── Toolchain         ├── ADB   │
│         └── AppRegistry       ├── Bootstrap         └── Win32 │
│                               └── Diagnostics                │
└───────────────┬──────────────────────┬───────────────────────┘
                │                      │
        adb.exe │                      │ scrcpy.exe (one per app)
                ▼                      ▼
      Android Emulator (headless)   SDL windows + input
                │
       Android 15 / API 35
```

There is no in-process Android compatibility layer. The app window is a scrcpy SDL
window that renders the video stream of a dedicated Android virtual display.

## Provisioning

`runtime/tools.rs` discovers an SDK in this order:

1. `sdkPath` from DroidRun settings.
2. `ANDROID_SDK_ROOT`, then `ANDROID_HOME`.
3. DroidRun's managed SDK at `%LOCALAPPDATA%\DroidRun\data\android-sdk`.
4. `%LOCALAPPDATA%\Android\Sdk`.

AVDs are **always** looked up in DroidRun's own `avd` directory via
`ANDROID_AVD_HOME`. This keeps the private device isolated from personal AVDs.

If no suitable SDK exists, `runtime/bootstrap.rs` performs a staged setup after the
user accepts Google's Android SDK terms:

1. Locate or download a Java 17+ runtime (Eclipse Temurin).
2. Download Google's Windows command-line tools and install `cmdline-tools/latest`.
3. Run `sdkmanager --licenses` with the acceptance input.
4. Install `platform-tools`, `emulator`, and
   `system-images;android-35;google_apis;x86_64`.
5. Download scrcpy 3.3.4 and verify its pinned SHA-256.
6. Create the AVD with `avdmanager` and apply hardware settings to `config.ini`.
7. Re-discover the toolchain and verify every required component, including WHPX.

Downloads are streamed to `.part` files then atomically renamed. sdkmanager itself
performs Android repository integrity checks for SDK packages. The scrcpy archive has
an application-level SHA-256 check.

The setup operation is single-flight (`AtomicBool`) so repeated button presses cannot
start parallel SDK installs. Progress is emitted as `setup://progress` and also
returned from `run_setup`.

## Launch pipeline

### 1. Entry point

The NSIS installer registers `.apk` for the current user and invokes:

```text
DroidRun.exe "C:\path\app.apk"
```

Tauri's single-instance plugin receives the second process's argv. The backend extracts
a path whose extension is `.apk`, pushes it into `pending_apks`, emits `open-apk`, and
focuses the main window. A cold start also scans its own argv.

The React app polls `next_pending_apk()` on mount and after events. This avoids a race
where the backend emits an event before the WebView has installed its listeners.
`config.autoLaunchFromExplorer` gates automatic launching; when disabled the path is
shown as a pending item instead.

### 2. Analysis

Before booting Android, `apk/analyzer.rs` reads the ZIP central directory and parses:

- binary AndroidManifest.xml (AXML) for package, label, version, SDK levels, launcher
  activity, permissions and native ABIs;
- `resources.arsc` for resource references (app label and icon);
- the icon PNG/WebP from the APK;
- META-INF signature block presence.

Compatibility is classified as `compatible`, `warning` or `unsupported`. ARM-only
ABIs are rejected before the runtime starts because the API 35 Google APIs image is
x86_64. This is a heuristic analysis, not a signature verifier or malware scanner;
Android Package Manager remains the authority at install time.

### 3. Runtime startup

`RuntimeController::start` is protected by a start mutex. It:

1. Rejects startup if required tooling or WHPX acceleration is missing.
2. Applies the current RAM/CPU/GPU settings to the AVD's `config.ini`.
3. Starts the ADB server.
4. Adopts an already-booted emulator only if its
   `ro.boot.qemu.avd_name` matches DroidRun's AVD.
5. Otherwise chooses a free console port in 5554–5584 and launches:

   ```text
   emulator.exe -avd <name> -port <port> -no-window -no-audio
     -no-boot-anim -no-snapshot-load -no-snapshot-save -no-metrics
     -gpu <auto|host|swiftshader_indirect> -memory <MB> -cores <N>
   ```

   The ADB serial uses that console port directly: `-port 5554` appears as
   `emulator-5554`, not `emulator-5555`.

6. Polls `sys.boot_completed` every two seconds with a five-minute deadline.
7. Disables Android animations and applies airplane mode when network isolation is on.
8. Marks the runtime `running` and emits `runtime://snapshot`.

Emulator stdout/stderr go to a timestamped file under `logs`. Console windows are
suppressed with `CREATE_NO_WINDOW`; scrcpy's GUI window is deliberately not hidden.

### 4. Install

`LaunchService` serializes installs with an operation mutex. Installation uses
`adb install -r -d <path>`, where `-r` replaces an existing package and `-d` allows
version downgrades. Android's package manager response is parsed; common failures
(signature mismatch, downgrade, no matching ABI, insufficient storage) are translated
into actionable errors.

The app registry is written atomically as `apps.json`. It stores metadata and the
original APK path, not a copy of the APK. If the original file is deleted, the app can
still be launched while it remains installed in Android, but reinstall requires the
file again.

### 5. Virtual display and window

This is the critical compatibility path.

```text
scrcpy --serial <serial> --new-display=900x1600/240
       --no-vd-system-decorations --display-ime-policy=local
       --window-width=540 --no-audio --stay-awake --window-title=<app>
```

DroidRun waits for scrcpy's log line:

```text
New display: 900x1600/240 (id=<N>)
```

It then runs:

```text
adb shell am start -W --display <N> -n <package>/<activity>
```

Only after Android reports `Status: ok` is the session registered. A background Tokio
task waits for the scrcpy process and removes the session when its window closes.

scrcpy 3.3.4 has `--start-app`, but it fails on this API 35 emulator image because the
client tries to start the app before it knows the virtual display id. The split
`--new-display` + `am start` sequence is deterministic and was verified on the target
image. See [RESEARCH.md](RESEARCH.md).

Each window uses an independent virtual display. Android destroys its content when
scrcpy exits, so closing a window terminates that app instance without terminating the
shared Android runtime.

### 6. Focusing and closing

- If a package already has a session, `open` focuses the existing HWND instead of
  launching a duplicate.
- `close_app_window` posts `WM_CLOSE` to the SDL window, waits briefly, then
  terminates the scrcpy child if necessary.
- `SessionManager::close_all` is called on app exit. scrcpy windows are closed before
  the emulator, which prevents stale virtual-display ids on later runs.
- Runtime stop uses `adb emu kill` first, then force-kills after 20 seconds.

## Application state and concurrency

`AppState` owns:

- `config: RwLock<Config>` — validated and atomically persisted;
- `runtime: Arc<RuntimeController>` — emulator lifecycle;
- `sessions: Arc<SessionManager>` — display windows and their HWNDs;
- `launch: Arc<LaunchService>` — APK operations and registry;
- `pending_apks: Mutex<VecDeque<String>>` — paths from Explorer;
- `errors: Mutex<Vec<ErrorRecord>>` — bounded recent errors.

Locks are Tokio async locks. No lock is held across an `.await` that calls back into
the same subsystem in a way that could deadlock. Runtime start and APK launch each have
their own single-flight mutex, allowing e.g. the UI to read status while an install is
running.

Events emitted to the frontend:

| Event | Meaning |
|---|---|
| `setup://progress` | Real setup stage, message and percent |
| `runtime://snapshot` | Runtime status, resources and sessions |
| `sessions://changed` | Window list changed |
| `apps://changed` | App registry changed |
| `launch://status` | Pipeline stage for the launch dock |
| `launch://finished` | Installed app + session ready |
| `launch://failed` | Path/package and error message |
| `open-apk` | Explorer path arrived (also polled as a queue) |

## UI architecture

`src/App.tsx` is the controller: it owns bootstrap/config/apps/sessions/launch state,
installs Tauri event listeners, drains the pending-APK queue, and routes pages. Pages
receive state and callbacks rather than performing independent data fetching where
possible, so all screens stay consistent.

The interface uses a custom title bar (`decorations: false`) and a persistent sidebar.
The visual system is hand-written CSS: green-tinted near-black surfaces, a single
Android-green accent, monospaced technical metadata, and restrained panels instead of
a card grid. No screenshot or mock Android UI is used in the product.

## Security boundaries

- APK paths are canonicalized and restricted to existing `.apk` files.
- Package names are validated before being interpolated into ADB shell commands.
- Log filters strip control characters and quote delimiters before being sent to
  `grep` on the guest.
- The Tauri CSP allows only local assets, data/blob images and IPC.
- Only `core:default` plus explicit window and dialog permissions are enabled.
- No remote content is loaded in the WebView.
- Telemetry is a config field fixed to off in the UI and no network calls are made by
  DroidRun itself other than provisioning downloads and the user-initiated links.

These controls protect the application boundary. They do not turn an untrusted APK
into a safe program. See [SECURITY.md](SECURITY.md).
