import { useState } from "react";
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Cpu,
  Download,
  ExternalLink,
  HardDrive,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Terminal,
} from "lucide-react";
import type { BootstrapStatus, SetupProgress } from "../types";
import logo from "../assets/logo.png";

interface SetupViewProps {
  bootstrap: BootstrapStatus;
  progress: SetupProgress | null;
  waitingApk: string | null;
  onRun: () => Promise<void>;
  onRefresh: () => Promise<void>;
  onOpenTerms: () => void;
}

const componentRows: Array<{
  key: keyof BootstrapStatus["components"];
  label: string;
  detail: string;
}> = [
  { key: "java", label: "Java 17 runtime", detail: "Required by Android tooling" },
  { key: "sdkmanager", label: "Android command-line tools", detail: "Official Google package manager" },
  { key: "adb", label: "Android platform-tools", detail: "Install and control packages" },
  { key: "emulator", label: "Android Emulator", detail: "Hardware-accelerated Android runtime" },
  { key: "systemImage", label: "Android 15 system image", detail: "API 35 · Google APIs · x86_64" },
  { key: "avd", label: "DroidRun AVD", detail: "Managed virtual device" },
  { key: "scrcpy", label: "scrcpy display bridge", detail: "Native Windows app windows" },
  { key: "whpx", label: "Windows Hypervisor Platform", detail: "Required for usable performance" },
];

export function SetupView({
  bootstrap,
  progress,
  waitingApk,
  onRun,
  onRefresh,
  onOpenTerms,
}: SetupViewProps) {
  const [accepted, setAccepted] = useState(false);
  const running = bootstrap.setupRunning;
  const percent = Math.round(progress?.percent ?? 0);
  const installedCount = componentRows.filter((row) => Boolean(bootstrap.components[row.key])).length;
  const missing = bootstrap.missing;

  return (
    <div className="setup">
      <section className="setup__story">
        <div className="setup__story-top">
          <div className="brand-lockup brand-lockup--large">
            <img src={logo} alt="" className="brand-logo brand-logo--large" draggable={false} />
            <div>
              <div className="brand-name">DroidRun</div>
              <div className="brand-tag">Android, unboxed.</div>
            </div>
          </div>
          <span className="setup__badge">
            <Sparkles size={12} /> One-time setup
          </span>
        </div>

        <div className="setup__headline">
          <span className="eyebrow">Your phone, without the phone</span>
          <h1>
            Android apps.
            <br />
            <span>Native Windows windows.</span>
          </h1>
          <p>
            DroidRun runs a private Android 15 environment on this PC. Double-click an APK
            and the app opens in its own window, with real mouse and keyboard input.
          </p>
        </div>

        <div className="setup__features">
          <div className="setup-feature">
            <div className="setup-feature__icon"><Cpu size={16} /></div>
            <div>
              <strong>Real Android runtime</strong>
              <span>Google's emulator with hardware virtualization — not a compatibility shim.</span>
            </div>
          </div>
          <div className="setup-feature">
            <div className="setup-feature__icon"><Terminal size={16} /></div>
            <div>
              <strong>No Android Studio</strong>
              <span>DroidRun downloads only the tools it needs, directly from Google.</span>
            </div>
          </div>
          <div className="setup-feature">
            <div className="setup-feature__icon"><ShieldCheck size={16} /></div>
            <div>
              <strong>Local and private</strong>
              <span>No account. No telemetry. Your APKs never leave this machine.</span>
            </div>
          </div>
        </div>

        <div className="setup__preview" aria-hidden="true">
          <div className="mock-window mock-window--back">
            <span />
            <span />
          </div>
          <div className="mock-window mock-window--front">
            <div className="mock-window__bar">
              <i /><i /><i />
              <span>Notes — DroidRun</span>
            </div>
            <div className="mock-window__body">
              <div className="mock-app-icon"><img src={logo} alt="" /></div>
              <div className="mock-window__lines"><b /><b /><b /></div>
            </div>
          </div>
        </div>
      </section>

      <section className="setup__panel">
        <div className="setup-card">
          <div className="setup-card__header">
            <div>
              <span className="eyebrow">Environment</span>
              <h2>{bootstrap.ready ? "Runtime is ready" : "Set up DroidRun"}</h2>
            </div>
            <button
              type="button"
              className="icon-button"
              onClick={() => void onRefresh()}
              aria-label="Refresh environment status"
              disabled={running}
            >
              <RefreshCw size={15} />
            </button>
          </div>

          {waitingApk ? (
            <div className="setup__queued">
              <div className="setup__queued-icon"><Download size={16} /></div>
              <div>
                <strong>APK waiting</strong>
                <span>{waitingApk.split(/[\\/]/).pop()} will install and open as soon as setup finishes.</span>
              </div>
            </div>
          ) : null}

          <div className="setup__meta">
            <span><HardDrive size={13} /> About 4 GB download</span>
            <span><ShieldCheck size={13} /> Local only</span>
            <span><CheckCircle2 size={13} /> {installedCount}/{componentRows.length} checks passed</span>
          </div>

          <div className="component-list">
            {componentRows.map((row) => {
              const ok = Boolean(bootstrap.components[row.key]);
              return (
                <div key={row.key} className={`component-row${ok ? " component-row--ok" : ""}`}>
                  <span className="component-row__state">
                    {ok ? <Check size={12} /> : <span className="component-row__empty" />}
                  </span>
                  <div className="component-row__copy">
                    <strong>{row.label}</strong>
                    <span>{row.detail}</span>
                  </div>
                  <span className="component-row__tag">{ok ? "Ready" : "Needed"}</span>
                </div>
              );
            })}
          </div>

          {!bootstrap.components.whpx && !running ? (
            <div className="notice notice--warn">
              <AlertTriangle size={16} />
              <div>
                <strong>Hardware acceleration is unavailable</strong>
                <span>
                  Enable <code>Windows Hypervisor Platform</code> in Windows Features, restart
                  Windows, and check again. Without it, Android is too slow to be usable.
                </span>
              </div>
            </div>
          ) : null}

          {bootstrap.setupMessage ? (
            <div className="notice notice--error">
              <AlertTriangle size={16} />
              <div>
                <strong>Setup stopped</strong>
                <span>{bootstrap.setupMessage}</span>
              </div>
            </div>
          ) : null}

          {running ? (
            <div className="setup-progress">
              <div className="setup-progress__top">
                <span>{progress?.message ?? "Preparing setup…"}</span>
                <span>{percent}%</span>
              </div>
              <div className="progress-track">
                <div className="progress-fill" style={{ width: `${Math.max(3, percent)}%` }} />
              </div>
              <div className="setup-progress__hint">
                <Loader2 size={13} className="spin" />
                This can take several minutes on a first run. Keep DroidRun open.
              </div>
            </div>
          ) : null}

          {missing.length && !running ? (
            <p className="setup__missing">
              Missing: <span>{missing.join(" · ")}</span>
            </p>
          ) : null}

          <label className={`license-check${accepted ? " license-check--checked" : ""}`}>
            <input
              type="checkbox"
              checked={accepted}
              onChange={(event) => setAccepted(event.target.checked)}
              disabled={running || bootstrap.ready}
            />
            <span className="license-check__box">{accepted ? <Check size={12} /> : null}</span>
            <span>
              I accept Google's{" "}
              <button type="button" className="inline-link" onClick={onOpenTerms}>
                Android SDK License Agreement <ExternalLink size={11} />
              </button>
              . DroidRun downloads official SDK components to this PC.
            </span>
          </label>

          {bootstrap.ready ? (
            <div className="setup__ready">
              <CheckCircle2 size={17} />
              Runtime ready. Open an APK from the Library.
            </div>
          ) : (
            <button
              type="button"
              className="button button--primary button--wide"
              disabled={!accepted || running}
              onClick={() => void onRun()}
            >
              {running ? <Loader2 size={15} className="spin" /> : <Download size={15} />}
              {running ? "Installing Android runtime…" : "Download and set up runtime"}
            </button>
          )}

          <p className="setup__legal">
            DroidRun is an independent open-source project. Android is a trademark of Google LLC.
            Components are fetched from Google's official download servers and remain subject to
            their licenses. Re-run setup at any time to repair missing pieces.
          </p>
        </div>
      </section>
    </div>
  );
}
