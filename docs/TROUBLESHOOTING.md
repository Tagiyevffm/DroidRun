# Troubleshooting

Start with **Diagnostics** in DroidRun. It reports the exact SDK, emulator, scrcpy,
Java and AVD paths, whether WHPX is usable, the guest IP, component states and recent
errors. For launch problems, **Logs** shows filtered logcat and detected crashes.

Log files are in `%LOCALAPPDATA%\DroidRun\data\logs`. The emulator log is named
`emulator-<timestamp>.log`, and each app window has a
`scrcpy-<package>-<timestamp>.log`.

## Double-clicking an APK opens the app picker or another app

Windows 11 protects default-app choices. On the first open, choose **DroidRun** and
select **Always**. If the picker does not offer DroidRun, or another APK tool owns the
extension, open **Settings → Open Windows Default Apps** in DroidRun and set the
`.apk` handler there. The NSIS installer registers DroidRun's ProgID; it cannot bypass
the OS-level `UserChoice` confirmation. Development builds do not register anything.

## Setup says WHPX is not available

Run:

```powershell
& "$env:LOCALAPPDATA\Android\Sdk\emulator\emulator.exe" -accel-check
```

If the managed SDK is in DroidRun's folder, use that path instead. A working machine
prints:

```text
WHPX(10.0.xxxxx) is installed and usable.
```

Fix:

1. Enable **Windows Hypervisor Platform** in *Turn Windows features on or off*.
2. Reboot.
3. If you use Hyper-V, WSL2, Windows Sandbox or Docker Desktop, keep Hyper-V enabled;
   WHPX is the supported path.
4. In a VM, enable nested virtualization and expose VT-x/AMD-V to the guest.
5. Disable third-party hypervisors/anti-cheat drivers that claim the virtualization
   extensions exclusively.

DroidRun rejects a software-rendered runtime instead of pretending it is usable.

## Setup download fails

- Verify internet access to `dl.google.com`, `github.com`, `objects.githubusercontent.com`
  and `api.adoptium.net`.
- Corporate proxies/TLS inspection may break sdkmanager. Configure the system proxy or
  use an existing SDK via **Settings → Android SDK path**.
- Partial downloads are safe to retry; DroidRun uses `.part` files and sdkmanager
  resumes/replaces package archives.
- Check free disk space: setup needs several GB.

## The app imports, but the window never appears

1. Open **Logs**. Confirm Android booted; the Runtime page should say Running.
2. Open the newest `scrcpy-*.log`:
   - `No known display id to start app` means the app used the old `--start-app`
     path. Current builds split display creation and `am start`. Update DroidRun.
   - `Could not find any ADB device` means the emulator died or ADB lost it. Restart
     the runtime.
   - `New display: ...` without a following error means the display exists but the
     activity did not start; check the launch result in the UI.
3. Make sure no stale scrcpy processes are holding display ids. Close all app windows,
   stop the runtime, then start it again.
4. If virtual displays are unsupported, DroidRun falls back to one primary-display
   window and says so. Only one app can be shown in that mode.

## App fails to install

| adb error | Meaning |
|---|---|
| `INSTALL_FAILED_NO_MATCHING_ABIS` | APK has no x86_64 native libraries. ARM-only. |
| `INSTALL_FAILED_UPDATE_INCOMPATIBLE` | Different signing key from the installed copy. Uninstall the old package from the runtime first. |
| `INSTALL_FAILED_VERSION_DOWNGRADE` | The APK is older than the installed version and `-d` was not honored. Uninstall first. |
| `INSTALL_FAILED_INSUFFICIENT_STORAGE` | The 4 GB data partition is full. Uninstall unused apps. |
| `INSTALL_PARSE_FAILED...` | Corrupt or split APK; only a single valid APK is accepted. |

To uninstall, open the app's detail in the library and use **Uninstall**. This removes
the Android package and its data.

## Android boots but is extremely slow

- Check WHPX first. Without acceleration, expect minutes rather than seconds.
- Lower Settings → Memory to 2048 MB and CPU cores to 2 on an 8 GB host.
- Try GPU mode `swiftshader` if the Iris Xe driver misbehaves; `auto` is usually best.
- Close memory-heavy Windows apps. A cold boot with a browser and IDE open on 8 GB can
  trigger paging and emulator timeouts.

## Explorer double-click opens nothing

- The association is installed only by the NSIS installer, not by `npm run tauri dev`.
- Check *Settings → Apps → Default apps → DroidRun* or right-click an APK →
  *Open with* → DroidRun.
- If DroidRun is already running, the second invocation should focus the existing
  window and queue the APK. If it does not, check that no duplicate DroidRun process is
  running.
- Paths with non-ASCII characters are supported; the path must end in `.apk`.

## DroidRun window is blank

- Ensure WebView2 is installed. The installer can bootstrap it; an offline machine
  needs the Evergreen runtime.
- Try resizing the window or restarting DroidRun.
- Check the developer console in a development build with `Ctrl+Shift+I` for CSP or
  JavaScript errors.

## Reset the Android runtime

Close DroidRun first. To force a clean Android state, delete only DroidRun's private
AVD and managed SDK (this does not touch your personal Android SDK):

```powershell
$root = Join-Path $env:LOCALAPPDATA 'DroidRun\data'
Remove-Item -Recurse -Force (Join-Path $root 'avd')
# Optional, forces a full re-download:
Remove-Item -Recurse -Force (Join-Path $root 'android-sdk')
```

Then run setup again. Deleting the AVD removes installed Android apps and their data.

## Collect a diagnostic report

Open **Diagnostics → Save report**. The JSON includes component checks, paths, runtime
state and recent errors. It does **not** include APK contents or logcat by default. Add
relevant log files manually if you are reporting a launch failure.

## Still stuck?

Include:

- Windows edition/build and CPU;
- DroidRun version;
- output of `emulator -accel-check`;
- whether the APK is universal, split, or ARM-only;
- the relevant lines from the emulator and scrcpy logs.

Do not paste personal app data, credentials, or the full contents of a private APK.
