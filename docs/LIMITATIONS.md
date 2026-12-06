# Limitations and known issues

DroidRun runs a real Android emulator. That makes it broadly compatible, but it also
inherits the emulator's limits. This page is intentionally explicit so failures are not
mistaken for missing UI polish.

## Runtime and platform

- **Windows 11 x64 only.** The backend uses Windows process flags and Win32 window
  messages. There is no macOS or Linux build.
- **Hardware virtualization is mandatory.** WHPX must be enabled. DroidRun refuses a
  software-only emulator because it would be unusably slow. Hyper-V, memory integrity
  and some enterprise virtualization policies can prevent WHPX from starting.
- **Memory.** The default guest uses 2 GB. On an 8 GB host, Android plus Windows plus a
  browser can pressure memory. Reduce guest RAM or close applications if the emulator is
  killed by the OS.
- **Cold boot is slow.** Expect tens of seconds. The UI shows real boot state; DroidRun
  does not claim a window is ready before ADB reports boot completion.
- **Emulator detection.** Apps using Play Integrity, SafetyNet, hardware attestation,
  anti-cheat or DRM may refuse to run in an emulator. This is an app/vendor policy, not
  a bug DroidRun can fix.
- **Google APIs image, not Google Play.** The bundled image is API 35 Google APIs
  x86_64. It includes Google Play services but not the Play Store. Apps that require a
  Play Store install, Play Billing, or a signed-in Google account are out of scope.
- **ARM-only APKs fail.** The runtime is x86_64. Apps that ship only `armeabi-v7a` or
  `arm64-v8a` native libraries are rejected during analysis. Universal APKs that also
  include x86_64 libraries work. ARM translation is not enabled.
- **Split APK / APKS / XAPK / OBB bundles are not supported.** DroidRun accepts a single
  `.apk` file. Split-install packages, expansion files and externally downloaded
  resources must be handled by another tool.
- **Old target SDKs.** Android 15 enforces newer behavior and may block packages that
  target very old SDKs. DroidRun surfaces the installer error instead of patching it.

## Windows and input

- **No per-app taskbar icon.** scrcpy creates a genuine SDL window, but its public CLI
  does not expose a window-icon option. All app windows use scrcpy's generic icon. The
  window title is the app name.
- **scrcpy's own shortcuts remain active.** For example Ctrl+H toggles the home button,
  Ctrl+Shift+O turns the display off. These are documented scrcpy shortcuts and are not
  remapped by DroidRun.
- **Some keys are consumed by Windows.** Media keys, IME composition, Alt+Tab and
  Windows-key combinations follow Windows behavior first.
- **Soft keyboard placement is configured, not universal.** DroidRun requests
  `--display-ime-policy=local`. A few apps create custom IME surfaces that still behave
  oddly on virtual displays.
- **No audio.** The window is video-only (`--no-audio`). Audio forwarding is not
  implemented in this release.
- **Window size and rotation.** The virtual display is created at the configured
  resolution. Resizing the Windows window scales the stream; it does not change Android
  density or trigger a true Android resize. Rotation is controlled by Android/scrcpy
  shortcuts, not by a native orientation switch.
- **No embedded window.** App windows are top-level scrcpy windows, not child HWNDs
  inside the Tauri window. They appear in the Windows taskbar as separate windows and
  can be moved to other monitors.

## Multi-window

- The default limit is 3 windows (configurable 1–6). Each window consumes a scrcpy
  process, an Android virtual display and video decoder resources.
- Opening a package that is already open focuses the existing window. DroidRun does not
  support two independent windows of the same package.
- The single-display fallback (used if virtual displays are unavailable) can show only
  one app at a time; opening a second app returns an explicit error.
- Closing a window destroys that virtual display and its app instance. It does not
  force-stop an app that has no window if the app was started elsewhere.

## APK handling

- **Analysis is not verification.** DroidRun reads the manifest and resources to choose
  a launch activity and show compatibility. Signature-block presence is evidence, not a
  cryptographic verification or malware scan. Android Package Manager verifies the
  signature during install.
- **Only the original file is remembered.** The registry stores the APK path; DroidRun
  does not copy APKs into its data directory. Moving or deleting the file prevents
  reinstall from the library.
- **No automatic updates.** Reinstalling a newer APK is manual. `adb install -r -d` is
  used, so Android's signature rules still apply.
- **No application data management.** Uninstalling removes the app and its data; there
  is no separate "clear data" action.
- **Large APKs take time.** Copying and installing a multi-hundred-megabyte APK over
  ADB can take a while. Progress is reported as stages, not byte-level install progress.

## File association and packaging

- The `.apk` association is written by the **NSIS installer**, not by `tauri dev`. A
  development build cannot be used to validate Explorer double-click behavior.
- **Windows owns the final default-app choice.** On Windows 11 a one-time "How do you
  want to open this file?" prompt can appear the first time an APK is opened. Choose
  DroidRun and select Always. The installer registers the handler but cannot write the
  protected `UserChoice` hash; silently overriding an existing default would be both
  unsupported and hostile to the user's settings. Settings has a shortcut to Windows
  Default Apps if the choice needs to be changed later.
- The installer is per-user and does not require administrator rights. It does not
  modify machine-wide file associations.
- There is no auto-updater. New versions must be installed over the old one.
- SmartScreen may warn about an unsigned installer. Building with a trusted code-signing
  certificate is a distribution concern outside this project.
- WebView2 is installed by the bootstrapper if missing. An offline machine needs the
  Evergreen WebView2 runtime preinstalled.

## Network and security

- **Airplane mode is not isolation.** The network-isolation switch toggles Android
  airplane mode. It is not a host firewall, not per-app blocking, and not a defense
  against malicious APK code. Do not run untrusted APKs and assume isolation.
- The Android emulator has host filesystem access only through explicit ADB operations
  performed by DroidRun. It does not mount the user's home directory.
- DroidRun has no telemetry and no cloud account. Provisioning downloads are the only
  automatic network traffic.
- Logs may contain package names, activity names and app output. Review a diagnostic
  report before sharing it; it includes paths and IP addresses.

## Known implementation limits

- The UI waits for a scrcpy display id by reading its log. A future scrcpy release may
  change the log format; the parser and version pinning need to be updated together.
- The scrcpy version is pinned for reproducibility. Newer versions are not automatically
  adopted.
- Runtime CPU/memory figures are snapshot samples, not continuously graphed history.
- The backend keeps at most 100 in-memory error records; they are lost when DroidRun
  exits. Emulator/scrcpy logs persist on disk.
- The launch queue is in-memory. If DroidRun exits between two Explorer opens, queued
  paths are lost (the original APK still exists on disk).
