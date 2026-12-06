import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  Check,
  ChevronRight,
  Cpu,
  ExternalLink,
  FolderOpen,
  Gauge,
  HardDrive,
  Info,
  Loader2,
  MemoryStick,
  Monitor,
  Network,
  RotateCcw,
  Save,
  ShieldCheck,
  Smartphone,
  Sparkles,
  Timer,
  WifiOff,
} from "lucide-react";
import type { BootstrapStatus, Config } from "../types";
import { api } from "../api";
import { formatBytes } from "../format";

interface SettingsPageProps {
  config: Config;
  bootstrap: BootstrapStatus | null;
  runtimeRunning: boolean;
  onSaved: (config: Config) => void;
  onToast: (kind: "success" | "error" | "info", title: string, message?: string) => void;
}

const DEFAULT_CONFIG: Config = {
  sdkPath: null,
  scrcpyPath: null,
  avdName: "DroidRun_API_35",
  ramMb: 2048,
  cpuCores: 2,
  gpuMode: "auto",
  displayWidth: 900,
  displayHeight: 1600,
  displayDpi: 240,
  maxSessions: 3,
  idleStopMinutes: 5,
  networkIsolation: false,
  allowSingleDisplayFallback: true,
  autoLaunchFromExplorer: true,
  telemetry: false,
  logLevel: "info",
};

export function SettingsPage({
  config,
  bootstrap,
  runtimeRunning,
  onSaved,
  onToast,
}: SettingsPageProps) {
  const [draft, setDraft] = useState<Config>(config);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const dirty = JSON.stringify(draft) !== JSON.stringify(config);

  useEffect(() => {
    setDraft(config);
  }, [config]);

  const update = <K extends keyof Config>(key: K, value: Config[K]) => {
    setDraft((current) => ({ ...current, [key]: value }));
    setSaved(false);
  };

  const updateNumber = (key: keyof Config, raw: string, fallback: number) => {
    const value = Number.parseInt(raw, 10);
    update(key, (Number.isFinite(value) ? value : fallback) as never);
  };

  const saveChanges = async () => {
    setSaving(true);
    try {
      const updated = await api.saveConfig(draft);
      setDraft(updated);
      onSaved(updated);
      setSaved(true);
      onToast("success", "Settings saved", "Changes marked “next start” apply when Android reboots.");
      window.setTimeout(() => setSaved(false), 1600);
    } catch (cause) {
      onToast("error", "Could not save settings", cause instanceof Error ? cause.message : String(cause));
    } finally {
      setSaving(false);
    }
  };

  const browseSdk = async () => {
    const path = await open({ directory: true, multiple: false, title: "Select Android SDK folder" });
    if (typeof path === "string") update("sdkPath", path);
  };

  const browseScrcpy = async () => {
    const path = await open({
      multiple: false,
      title: "Select scrcpy.exe",
      filters: [{ name: "scrcpy executable", extensions: ["exe"] }],
    });
    if (typeof path === "string") update("scrcpyPath", path);
  };

  const resetDefaults = () => {
    setDraft({ ...DEFAULT_CONFIG, sdkPath: draft.sdkPath, scrcpyPath: draft.scrcpyPath });
  };

  const hostTotal = bootstrap?.runtime.stats.hostTotalMemory ?? 0;

  return (
    <div className="page settings-page">
      <header className="page-heading">
        <div>
          <span className="eyebrow">Preferences</span>
          <h1>Settings</h1>
          <p>
            Tune the Android device and window behavior. Changes are stored locally in
            <code> %LOCALAPPDATA%\\DroidRun\\data\\config.json</code>.
          </p>
        </div>
        <div className="page-heading__actions">
          <button type="button" className="button button--ghost" onClick={resetDefaults} disabled={saving}>
            <RotateCcw size={14} /> Defaults
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={!dirty || saving}
            onClick={() => void saveChanges()}
          >
            {saving ? <Loader2 size={14} className="spin" /> : saved ? <Check size={14} /> : <Save size={14} />}
            {saved ? "Saved" : "Save changes"}
          </button>
        </div>
      </header>

      {runtimeRunning && dirty ? (
        <div className="notice notice--info notice--compact">
          <Info size={15} />
          <span>Android is running. Device and display changes take effect the next time the runtime restarts.</span>
        </div>
      ) : null}

      <div className="settings-layout">
        <div className="settings-main">
          <section className="panel settings-section">
            <SettingsHeader
              icon={Cpu}
              title="Performance"
              detail="The emulator is the main consumer. Leave headroom for Windows on 8 GB machines."
            />
            <div className="setting-row setting-row--stack">
              <div className="setting-row__copy">
                <strong>Guest memory</strong>
                <span>RAM allocated to the Android virtual device. Applied on next boot.</span>
              </div>
              <div className="slider-control">
                <input
                  type="range"
                  min={1024}
                  max={8192}
                  step={256}
                  value={draft.ramMb}
                  onChange={(event) => update("ramMb", Number(event.target.value))}
                />
                <span className="value-tag">{draft.ramMb} MB</span>
              </div>
            </div>
            <div className="setting-row setting-row--stack">
              <div className="setting-row__copy">
                <strong>Virtual CPU cores</strong>
                <span>Two cores is a good default for this class of laptop.</span>
              </div>
              <div className="slider-control">
                <input
                  type="range"
                  min={1}
                  max={8}
                  step={1}
                  value={draft.cpuCores}
                  onChange={(event) => update("cpuCores", Number(event.target.value))}
                />
                <span className="value-tag">{draft.cpuCores} cores</span>
              </div>
            </div>
            <div className="setting-row">
              <div className="setting-row__copy">
                <strong>Graphics backend</strong>
                <span>Auto uses WHPX with host GPU. SwiftShader is a slow software fallback.</span>
              </div>
              <select
                className="select"
                value={draft.gpuMode}
                onChange={(event) => update("gpuMode", event.target.value as Config["gpuMode"])}
              >
                <option value="auto">Auto (recommended)</option>
                <option value="host">Host GPU</option>
                <option value="swiftshader">SwiftShader (compatibility)</option>
              </select>
            </div>
            <div className="setting-row">
              <div className="setting-row__copy">
                <strong>Maximum app windows</strong>
                <span>DroidRun refuses new sessions above this limit.</span>
              </div>
              <select
                className="select select--short"
                value={draft.maxSessions}
                onChange={(event) => update("maxSessions", Number(event.target.value))}
              >
                {[1, 2, 3, 4, 5, 6].map((value) => (
                  <option key={value} value={value}>{value}</option>
                ))}
              </select>
            </div>
            <div className="setting-row">
              <div className="setting-row__copy">
                <strong>Idle shutdown</strong>
                <span>Stop Android after all app windows have been closed for this long.</span>
              </div>
              <select
                className="select select--short"
                value={draft.idleStopMinutes}
                onChange={(event) => update("idleStopMinutes", Number(event.target.value))}
              >
                <option value={0}>Never</option>
                <option value={1}>1 minute</option>
                <option value={5}>5 minutes</option>
                <option value={15}>15 minutes</option>
                <option value={30}>30 minutes</option>
                <option value={60}>1 hour</option>
              </select>
            </div>
            {hostTotal ? (
              <div className="settings-note">
                <MemoryStick size={13} /> Host RAM: {formatBytes(hostTotal)} · guest allocation is{" "}
                {Math.round((draft.ramMb * 1024 * 1024 / hostTotal) * 100)}% of physical memory.
              </div>
            ) : null}
          </section>

          <section className="panel settings-section">
            <SettingsHeader
              icon={Monitor}
              title="App window"
              detail="Each Android app gets a virtual display rendered by scrcpy in its own native window."
            />
            <div className="field-grid field-grid--three">
              <label className="field">
                <span>Display width</span>
                <input
                  type="number"
                  min={540}
                  max={1440}
                  value={draft.displayWidth}
                  onChange={(event) => updateNumber("displayWidth", event.target.value, 900)}
                />
                <em>px</em>
              </label>
              <label className="field">
                <span>Display height</span>
                <input
                  type="number"
                  min={720}
                  max={2560}
                  value={draft.displayHeight}
                  onChange={(event) => updateNumber("displayHeight", event.target.value, 1600)}
                />
                <em>px</em>
              </label>
              <label className="field">
                <span>Density</span>
                <input
                  type="number"
                  min={160}
                  max={420}
                  value={draft.displayDpi}
                  onChange={(event) => updateNumber("displayDpi", event.target.value, 240)}
                />
                <em>dpi</em>
              </label>
            </div>
            <div className="display-preview">
              <div
                className="display-preview__screen"
                style={{ aspectRatio: `${draft.displayWidth} / ${draft.displayHeight}` }}
              >
                <Smartphone size={18} />
                <span>{draft.displayWidth} × {draft.displayHeight}</span>
              </div>
              <div>
                <strong>Virtual display geometry</strong>
                <span>
                  The Windows window starts at about 60% of this logical size, then scales with
                  the window. DPI controls Android's perceived screen density.
                </span>
              </div>
            </div>
            <ToggleRow
              title="Primary-display fallback"
              description="If a virtual display cannot be created, launch on Android's main display instead. Only one app window can be isolated this way."
              checked={draft.allowSingleDisplayFallback}
              onChange={(value) => update("allowSingleDisplayFallback", value)}
              icon={Gauge}
            />
          </section>

          <section className="panel settings-section">
            <SettingsHeader
              icon={Network}
              title="Network & security"
              detail="These options apply inside Android. DroidRun does not install a host firewall."
            />
            <ToggleRow
              title="Network isolation"
              description="Enable Android airplane mode and disable Wi-Fi/data for the guest. Useful for offline apps; may break online apps."
              checked={draft.networkIsolation}
              onChange={(value) => update("networkIsolation", value)}
              icon={WifiOff}
            />
            <div className="settings-note settings-note--warn">
              <ShieldCheck size={13} />
              Network isolation is a convenience setting, not a security boundary. A malicious
              APK can still attempt host-level connections through ADB services or shared
              emulator networking. Only install APKs you trust.
            </div>
          </section>

          <section className="panel settings-section">
            <SettingsHeader
              icon={Sparkles}
              title="Windows integration"
              detail="DroidRun registers itself as an .apk handler through the installer."
            />
            <ToggleRow
              title="Open APKs from Explorer automatically"
              description="When an .apk is opened via file association or passed by another app, start DroidRun and launch it immediately."
              checked={draft.autoLaunchFromExplorer}
              onChange={(value) => update("autoLaunchFromExplorer", value)}
              icon={Smartphone}
            />
            <div className="settings-note">
              <Info size={13} /> The NSIS setup registers DroidRun for .apk files. Windows may ask
              you to confirm the handler the first time you open an APK; choose DroidRun and select
              Always. Development builds do not modify Explorer associations.
            </div>
            <button
              type="button"
              className="button button--ghost button--small settings-default-apps"
              onClick={() =>
                void api.openDefaultApps().catch((cause) =>
                  onToast("error", "Could not open Default Apps", cause instanceof Error ? cause.message : String(cause)),
                )
              }
            >
              Open Windows Default Apps <ExternalLink size={12} />
            </button>
          </section>

          <section className="panel settings-section">
            <SettingsHeader
              icon={HardDrive}
              title="Tool locations"
              detail="Leave blank to auto-discover. Custom paths are useful for existing Android SDK installations."
            />
            <label className="field field--wide">
              <span>Android SDK directory</span>
              <div className="field-with-button">
                <input
                  value={draft.sdkPath ?? ""}
                  placeholder={bootstrap?.components.paths.sdk ?? "Auto-discover"}
                  onChange={(event) => update("sdkPath", event.target.value || null)}
                  spellCheck={false}
                />
                <button type="button" className="button button--ghost button--small" onClick={() => void browseSdk()}>
                  <FolderOpen size={13} /> Browse
                </button>
              </div>
            </label>
            <label className="field field--wide">
              <span>scrcpy executable</span>
              <div className="field-with-button">
                <input
                  value={draft.scrcpyPath ?? ""}
                  placeholder={bootstrap?.components.paths.scrcpy ?? "Auto-discover"}
                  onChange={(event) => update("scrcpyPath", event.target.value || null)}
                  spellCheck={false}
                />
                <button type="button" className="button button--ghost button--small" onClick={() => void browseScrcpy()}>
                  <FolderOpen size={13} /> Browse
                </button>
              </div>
            </label>
            <div className="settings-note">
              <AlertTriangle size={13} /> Changing these paths does not move or copy existing
              components. Point them at a valid SDK and a scrcpy 3.x build.
            </div>
          </section>
        </div>

        <aside className="settings-rail">
          <section className="panel settings-about">
            <div className="brand-lockup">
              <div className="settings-about__monogram">DR</div>
              <div>
                <div className="brand-name">DroidRun</div>
                <div className="brand-tag">Version 0.1.0</div>
              </div>
            </div>
            <p>
              An open-source Windows host for Android apps. Built with Tauri, Rust, React,
              the Android Emulator, and scrcpy.
            </p>
            <div className="about-list">
              <div><span>Runtime</span><strong>Android 15 · API 35</strong></div>
              <div><span>Bridge</span><strong>scrcpy 3.3.4</strong></div>
              <div><span>Acceleration</span><strong>{bootstrap?.components.whpx ? "WHPX" : "Not detected"}</strong></div>
              <div><span>Data</span><strong>%LOCALAPPDATA%\\DroidRun\\data</strong></div>
            </div>
            <button type="button" className="text-button" onClick={() => void api.openUrl("https://developer.android.com/studio/terms")}>
              Android SDK terms <ExternalLink size={12} />
            </button>
            <button type="button" className="text-button" onClick={() => void api.openUrl("https://github.com/Genymobile/scrcpy")}>
              scrcpy project <ExternalLink size={12} />
            </button>
            <div className="settings-about__legal">
              Android is a trademark of Google LLC. DroidRun is not affiliated with Google.
              SDK components are downloaded from Google and are not redistributed by DroidRun.
            </div>
          </section>

          <section className="panel settings-side-card">
            <div className="settings-side-card__icon"><Timer size={17} /></div>
            <h3>Runtime lifecycle</h3>
            <p>
              Boot happens on demand. DroidRun reuses one Android instance for every app and
              closes app windows without stopping the runtime.
            </p>
            <div className="mini-steps">
              <span>APK</span><ChevronRight size={11} /><span>Install</span><ChevronRight size={11} /><span>Window</span>
            </div>
          </section>

          {dirty ? (
            <div className="settings-save-card">
              <strong>Unsaved changes</strong>
              <span>Device settings apply on the next runtime boot.</span>
              <button type="button" className="button button--primary button--wide" onClick={() => void saveChanges()} disabled={saving}>
                {saving ? <Loader2 size={14} className="spin" /> : <Save size={14} />}
                Save settings
              </button>
            </div>
          ) : null}
        </aside>
      </div>
    </div>
  );
}

function SettingsHeader({
  icon: Icon,
  title,
  detail,
}: {
  icon: typeof Cpu;
  title: string;
  detail: string;
}) {
  return (
    <div className="settings-section__header">
      <div className="settings-section__icon"><Icon size={16} /></div>
      <div>
        <h2>{title}</h2>
        <p>{detail}</p>
      </div>
    </div>
  );
}

function ToggleRow({
  title,
  description,
  checked,
  onChange,
  icon: Icon,
}: {
  title: string;
  description: string;
  checked: boolean;
  onChange: (value: boolean) => void;
  icon: typeof Cpu;
}) {
  return (
    <div className="setting-row">
      <div className="setting-row__copy setting-row__copy--icon">
        <Icon size={15} />
        <div>
          <strong>{title}</strong>
          <span>{description}</span>
        </div>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        className={`switch${checked ? " switch--on" : ""}`}
        onClick={() => onChange(!checked)}
      >
        <span />
      </button>
    </div>
  );
}
