# Security and privacy

DroidRun is a local desktop application that launches arbitrary Android packages. It
must be treated as a convenience runtime, not as a sandbox for hostile software.

## Threat model

**Assets**

- the Windows user account and files;
- DroidRun configuration, logs and app registry;
- network access from Android apps;
- integrity of downloaded tooling.

**Trusted**

- the DroidRun executable and its bundled Rust/WebView code;
- the Tauri runtime and WebView2;
- the Windows user session;
- official Google and GitHub HTTPS downloads at setup time.

**Untrusted**

- APK files and everything inside them;
- app output, logcat text, activity labels and icon data;
- URLs supplied to the "open link" command (validated to http/https);
- files dragged onto the window.

The APK executes inside the Android emulator. The emulator is a virtual machine, but
its guest network shares the host's network path, and ADB is a powerful control channel.
A malicious app that escapes the Android sandbox, or abuses an exported component or
ADB, is a host-security problem. DroidRun does not claim VM-grade isolation from a
targeted exploit.

## What DroidRun does to reduce risk

### Path and command handling

- APK paths are canonicalized and must exist with an `.apk` extension.
- Package names are validated against a conservative character set before being used in
  ADB shell commands; they are never interpolated raw from logcat or file names.
- Log filters strip newlines, control bytes and single quotes, then are passed to the
  guest as a single quoted `grep` argument. There is no host shell invocation.
- External tools are executed directly with argument arrays, not through `cmd.exe`
  except the two SDK batch files, whose arguments are quoted and whose inputs are fixed.
- The Tauri command layer exposes narrowly scoped operations. There is no generic
  "run a command" IPC endpoint.

### WebView

- The production CSP is:

  ```text
  default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline';
  script-src 'self'; connect-src ipc: http://ipc.localhost
  ```

- No remote content is loaded. APK icons are converted to data URLs.
- Only `core:default`, explicit window controls and dialog permissions are granted in
  `capabilities/default.json`.
- `withGlobalTauri` is disabled; the frontend uses typed wrappers.

### Downloads

- SDK and scrcpy URLs are HTTPS and hard-coded to official domains.
- scrcpy's archive has a pinned SHA-256 checked before extraction.
- SDK packages are downloaded by Google's `sdkmanager`, which validates its repository
  metadata and package checksums. DroidRun does not pin individual SDK package hashes.
- Java is obtained from the official Adoptium API over HTTPS.
- Downloads are written to `.part` files and renamed only after the HTTP stream
  completes. There is no execution of downloaded content before installation finishes.
- The user must explicitly accept Google's Android SDK terms before any SDK download.

### Local data

DroidRun stores configuration, app metadata, logs and the AVD under
`%LOCALAPPDATA%\DroidRun\data`. These are user-profile files with the user's normal ACLs.
DroidRun does not encrypt them and does not store credentials, tokens or Google account
passwords.

Logs and diagnostic reports can contain:

- package and activity names;
- APK file paths;
- the emulator's guest IP address;
- snippets of app logcat output.

Review these before attaching them to a bug report. The **Clear errors** action clears
the in-memory error list, not historical log files.

### Network

- DroidRun itself makes network requests only for provisioning downloads and when the
  user clicks a documentation link.
- There is no telemetry, analytics, crash upload or account system.
- Android apps have their own network access through the emulator's virtual network.
- **Network isolation** toggles Android airplane mode. It does not install a host
  firewall, does not block the emulator process, and does not prevent an app from using
  ADB or the emulator console. It is not a security boundary.

## ADB and the emulator

DroidRun starts the local ADB server and talks to an emulator on a localhost console
port (5554–5584). The emulator console uses an authentication token stored in the
user's `.emulator_console_auth_token`. ADB is a debugging interface with substantial
power over the guest.

Do not expose ADB to untrusted networks. DroidRun does not enable ADB over TCP on a
public interface and does not run `adb root`.

## APK signatures

The APK analyzer detects the presence and version of the APK Signing Block (v2/v3).
This is **not** signature verification. DroidRun does not check certificate trust,
revocation, or package provenance. Android Package Manager performs signature checks
required for installation, and Play Integrity/attestation checks happen inside apps, if
at all.

## Recommendations

- Install APKs only from sources you trust.
- Keep Windows, WebView2 and the emulator updated.
- Do not rely on network isolation for hostile APKs.
- Use a separate Windows user account or a disposable VM for high-risk experiments.
- Review diagnostic reports before sharing them.

## Reporting

If you find a vulnerability in DroidRun, open a private security report with the
maintainers rather than a public issue that includes exploit details. Include the
DroidRun version, Android image version and reproduction steps. Never include personal
APK contents or credentials.
