# Research and decision log

This document records the technical choices behind DroidRun, the alternatives that
were rejected, and the experiments that shaped the launch path. The target machine was
a Windows 11 Pro VM/host with an Intel Core i5-1235U, 7.7 GB usable RAM, Intel Iris Xe
graphics, and WHPX acceleration.

## 1. How can Windows run an arbitrary APK?

Android apps require an Android framework (Binder, Package Manager, ART, SurfaceFlinger,
HALs). There are four practical families of solutions:

| Option | Works with arbitrary APK? | Status / fit |
|---|---|---|
| Windows Subsystem for Android | Partially | **Rejected.** Microsoft ended WSA and Amazon Appstore availability on March 5, 2025. It is no longer a supported distribution path. |
| Commercial Android emulators (BlueStacks, LDPlayer, MEmu, GameLoop) | Yes | **Rejected.** Proprietary, advertising-heavy, licensing restrictions, opaque background services, and not suitable for an open-source desktop host. |
| Waydroid / Anbox | Yes on Linux | **Rejected.** Linux-hosted container solution; not a Windows 11 path. |
| Android Emulator (QEMU) + ADB | Yes | **Chosen.** Official Google tooling, documented CLI, WHPX acceleration on Windows, reproducible AVD, and real Android behavior. |

The Android Emulator is the only option in this list that is official, documented for
Windows, installable without a commercial license, and capable of running arbitrary
APKs on a real Android framework. The trade-off is resource use and emulator detection
by some apps, both documented in [LIMITATIONS.md](LIMITATIONS.md).

Sources:

- Microsoft, *Windows Subsystem for Android* (end-of-support notice):
  https://learn.microsoft.com/en-us/previous-versions/windows/android/wsa/
- Android Developers, *Configure hardware acceleration*:
  https://developer.android.com/studio/run/emulator-acceleration
- Android Developers, *Start the emulator from the command line*:
  https://developer.android.com/studio/run/emulator-commandline
- Android Developers, *Android Debug Bridge (adb)*:
  https://developer.android.com/tools/adb

## 2. Why Tauri instead of Electron

DroidRun's heavy lifting is in Rust (binary APK parsing, process management, Win32
window handling, ADB). Tauri lets the same process expose typed commands and a small
WebView UI. Electron would add a bundled Chromium runtime and a Node sidecar, increase
installer size and idle memory, and provide no benefit for the native work. Tauri 2 also
has first-party NSIS file associations and a single-instance plugin, both required by
the double-click workflow.

Consequences accepted: UI rendering depends on the system WebView2 runtime (present on
Windows 11 and downloadable via the installer bootstrapper), and Tauri's windowing model
does not support embedding foreign HWNDs inside a Tauri WebView. That is why app windows
are top-level scrcpy windows rather than custom-drawn panels.

## 3. Why scrcpy for app windows

The Android Emulator can display a full device in its own Qt window, but that window is
a phone, not a per-app desktop window, and it would expose emulator chrome. The
emulator's gRPC service can capture screenshots, but it is not a low-latency,
interactive input surface. Building a custom H.264 decoder and input injector would
duplicate a mature project and add substantial risk.

scrcpy already provides:

- hardware-decoded low-latency display of a specific Android display id;
- mouse/touch, scroll, keyboard and clipboard injection via its Android server;
- independent SDL windows per scrcpy process;
- native Windows window lifecycle (close, focus, title, width);
- a well-documented virtual-display feature.

It is Apache-2.0 licensed and distributed as an official Windows release. DroidRun
downloads version 3.3.4 and verifies SHA-256
`d8a155b7c180b7ca4cdadd40712b8750b63f3aab48cb5b8a2a39ac2d0d4c5d38`.

Source: https://github.com/Genymobile/scrcpy/blob/master/doc/virtual-display.md

## 4. The display-id ordering problem (measured)

The obvious scrcpy invocation is:

```text
scrcpy --new-display=900x1600/240 --start-app=com.android.settings
```

On the API 35 Google APIs x86_64 emulator with scrcpy 3.3.4 this failed. Actual server
log from the experiment:

```text
[server] INFO: New display: 900x1600/240 (id=2)
[server] ERROR: No known display id to start app "com.android.settings"
```

The failure is a race in the client: the start-app request is sent before the client has
processed the new-display response. Retrying sometimes reorders the messages but remains
unreliable.

The working sequence, verified repeatedly, is:

1. Start scrcpy with `--new-display` and **without** `--start-app`.
2. Read the server log until `New display: ... (id=N)` appears.
3. Run `adb shell am start -W --display N -n package/activity` against that display.
4. Treat the session as ready only after Android prints `Status: ok`.

This is what `SessionManager::open` implements. The extra ADB call is cheap, and the
ordering is explicit instead of relying on log timing.

## 5. Virtual display details

- `--no-vd-system-decorations` removes the emulator/virtual-display status and nav bars,
  giving the app the whole window. The app's own UI is unaffected.
- `--window-width=540` produces a sensible desktop window at 900×1600/240. The user can
  resize it; scrcpy scales the video.
- `--display-ime-policy=local` makes the Android soft keyboard appear on the app's own
  display instead of the (hidden) primary display. Without it, tapping a text field in
  a virtual display can appear to do nothing.
- `--no-audio` is deliberate: the current product scope is app windows, and audio
  forwarding adds device/encoder failure modes. Audio can be added later without
  changing the window model.
- `--stay-awake` prevents display sleep while the app is in use.
- Android destroys virtual-display content on scrcpy exit (the default), so closing a
  window stops that app instance.

## 6. Headless runtime

The emulator is launched with `-no-window`, `-no-audio`, `-no-boot-anim`,
`-no-snapshot-load`, `-no-snapshot-save`, and `-no-metrics`. No emulator process window
is visible. Console subprocesses are started with `CREATE_NO_WINDOW`; this flag is
**not** applied to scrcpy, because that would hide the app window itself.

Cold boot was measured at roughly 45–90 seconds on the target machine; subsequent
launches reuse the warm runtime. The exact time depends on disk, Windows Defender, and
whether the AVD has booted before. DroidRun reports real boot progress, not a timer.

## 7. APK inspection

`aapt2` is part of the Android build-tools and is not installed by the runtime setup.
DroidRun therefore parses the APK directly in Rust:

- ZIP central directory: locate `AndroidManifest.xml`, `resources.arsc`, icon entries;
- AXML: string pool, resource map, start/end elements, attributes including namespace;
- resources.arsc: package/type/key tables and complex resource values;
- signature block: detect v2/v3 APK Signing Block IDs as evidence, not verification.

The parser is intentionally a compatibility reader, not a full Android resource engine.
It falls back to the package name or file name when a label cannot be resolved, and it
does not execute any APK code. Android Package Manager ultimately validates and installs
the package.

## 8. File association

Tauri's NSIS bundler supports `bundle.fileAssociations`; the installer writes the
per-user association, and Windows passes the APK path as argv. A second launch is
forwarded to the existing instance by `tauri-plugin-single-instance`, which must be
registered before other plugins to reliably receive the second process's argv.

On Windows 11, the final default-app choice is protected by the OS (`UserChoice`).
The NSIS installer registers the `DroidRun.APK` ProgID and its open command, but Windows
may ask the user to confirm the handler the first time. That consent is intentional;
DroidRun does not attempt to forge the protected hash. Once confirmed, the shell starts
`droidrun.exe "<apk>"`, which is the same path verified with the packaged executable.

Source: https://v2.tauri.app/plugin/single-instance/

The frontend also polls a backend queue after startup, so an `.apk` argument received
before React mounts is not lost.

## 9. Network isolation

Android airplane mode is applied with:

```text
adb shell cmd connectivity airplane-mode enable
```

This disables Android's radios, but the emulator's virtual Ethernet path and host
networking still exist. It is not a firewall, not a per-app network policy, and not a
security boundary against malicious code. The UI and documentation state this
explicitly.

## 10. Alternatives considered for multi-window

| Approach | Result |
|---|---|
| One emulator per app | Rejected: each instance needs 2 GB+ plus boot time; impractical on 8 GB hosts. |
| One display, multiple windows | Rejected: Android input/focus is display-wide; windows would show the same content. |
| Android freeform windows inside one scrcpy window | Rejected: scrcpy mirrors one display; controlling freeform layouts is app-dependent. |
| One scrcpy process per virtual display | **Chosen:** real independent windows, shared runtime, tested with 3 windows. |

The fallback for devices where virtual displays fail is a single mirror of the primary
display, explicitly labelled and limited to one app at a time.

## 11. Verification matrix

Verified on the target host:

- WHPX reports `installed and usable`;
- Android Emulator 37.3.10, platform-tools 37.0.3, scrcpy 3.3.4;
- AVD boots API 35 Google APIs x86_64 headless;
- `adb install` of test APKs succeeds;
- scrcpy virtual display id is parsed from real logs;
- `am start -W --display N` launches the activity and returns `Status: ok`;
- mouse, keyboard and soft-keyboard input reach the app window;
- multiple virtual displays coexist and are destroyed when their windows close;
- a complete Explorer-style launch of F-Droid 2.0.3 (12.8 MB, signed, `minSdk` 24)
  booted the runtime, installed the package, opened a native window and accepted the
  Android notification prompt with a real mouse click; the F-Droid repository screen
  then rendered at 900×1600 on virtual display 2;
- the final NSIS package installs per-user, registers `DroidRun.APK` with the packaged
  executable and was launched against F-Droid from the installed copy;
- launching the packaged executable again with an APK while it is running forwards the
  request through the single-instance channel and focuses/reopens the app window;
- the React UI builds with TypeScript and the Rust backend tests pass.

Unverified or environment-dependent:

- every APK in existence (see limitations);
- audio forwarding (not implemented);
- Windows 10 (not a supported target);
- automated acceptance of Windows' protected default-app picker (the user must confirm
  DroidRun once; the installer cannot set `UserChoice` without the OS hash);
- ARM64 Windows hosts (the current runtime image is x86_64);
- installer behavior on a clean machine without WebView2 or Developer Mode.
