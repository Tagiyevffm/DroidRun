import {
  ArrowUpRight,
  Box,
  ChevronRight,
  Cpu,
  FolderOpen,
  Gauge,
  HardDrive,
  Layers,
  MemoryStick,
  MoreHorizontal,
  Play,
  Plus,
  Power,
  Radio,
  ShieldCheck,
  Smartphone,
  Terminal,
  Zap,
} from "lucide-react";
import type {
  BootstrapStatus,
  InstalledApp,
  RuntimeSnapshot,
  SessionInfo,
} from "../types";
import { formatBytes, formatDuration, statusLabel, timeAgo } from "../format";
import { AppIcon } from "../components/AppIcon";

interface DashboardProps {
  apps: InstalledApp[];
  sessions: SessionInfo[];
  runtime: RuntimeSnapshot | null;
  bootstrap: BootstrapStatus | null;
  onOpenFile: () => void;
  onLaunch: (app: InstalledApp) => void;
  onDetails: (app: InstalledApp) => void;
  onNavigate: (page: "runtime" | "logs") => void;
  onStartRuntime: () => void;
}

export function Dashboard({
  apps,
  sessions,
  runtime,
  bootstrap,
  onOpenFile,
  onLaunch,
  onDetails,
  onNavigate,
  onStartRuntime,
}: DashboardProps) {
  const running = runtime?.status === "running";
  const memoryPercent =
    runtime && runtime.stats.hostTotalMemory > 0
      ? Math.min(100, (runtime.stats.runtimeMemory / runtime.stats.hostTotalMemory) * 100)
      : 0;
  const hasApps = apps.length > 0;

  return (
    <div className="page dashboard">
      <header className="page-heading dashboard__heading">
        <div>
          <span className="eyebrow">Your Android workspace</span>
          <h1>Double-click. It's a Windows app now.</h1>
          <p>
            DroidRun turns Android packages into real desktop windows. No visible emulator,
            no Android Studio, no terminal.
          </p>
        </div>
        <div className="page-heading__actions">
          <button type="button" className="button button--ghost" onClick={() => onNavigate("runtime")}>
            <Cpu size={15} />
            Runtime
          </button>
          <button type="button" className="button button--primary" onClick={onOpenFile}>
            <Plus size={15} strokeWidth={2.2} />
            Open APK
          </button>
        </div>
      </header>

      <section className="hero-grid">
        <div className="hero-card">
          <div className="hero-card__glow" aria-hidden="true" />
          <div className="hero-card__content">
            <span className="hero-kicker">
              <span className="live-dot" /> Launch flow armed
            </span>
            <h2>
              From Explorer to
              <br />
              <span>a live app window.</span>
            </h2>
            <p>
              Install silently, boot Android on demand, and hand the app its own window.
              It stays out of your way until you open something.
            </p>
            <div className="hero-flow" aria-label="How DroidRun launches apps">
              <span>APK</span>
              <i />
              <span>Android 15</span>
              <i />
              <span>Desktop window</span>
            </div>
          </div>
          <div className="hero-visual" aria-hidden="true">
            <div className="hero-orbit hero-orbit--one" />
            <div className="hero-orbit hero-orbit--two" />
            <div className="hero-phone">
              <div className="hero-phone__top"><i /><i /></div>
              <div className="hero-phone__app">
                <Smartphone size={20} />
                <span /><span />
              </div>
              <div className="hero-phone__tiles"><i /><i /><i /><i /></div>
            </div>
            <div className="hero-window">
              <div className="hero-window__bar"><i /><i /><i /><em /></div>
              <div className="hero-window__body">
                <div className="hero-window__sidebar"><b /><b /><b /><b /></div>
                <div className="hero-window__canvas">
                  <span className="hero-window__title" />
                  <span className="hero-window__line" />
                  <span className="hero-window__line hero-window__line--short" />
                  <span className="hero-window__chip" />
                </div>
              </div>
            </div>
          </div>
        </div>

        <button type="button" className="drop-card" onClick={onOpenFile}>
          <div className="drop-card__icon"><FolderOpen size={22} /></div>
          <div>
            <strong>Drop an APK here</strong>
            <span>or click to browse</span>
          </div>
          <div className="drop-card__hint">
            <kbd>Ctrl</kbd><span>+</span><kbd>O</kbd>
          </div>
          <span className="drop-card__shine" aria-hidden="true" />
        </button>
      </section>

      <section className="stat-strip" aria-label="Workspace status">
        <Stat
          icon={Radio}
          label="Runtime"
          value={running ? "Live" : statusLabel(runtime?.status ?? "stopped")}
          hint={running ? `API ${runtime?.apiLevel ?? 35} · Android 15` : "Starts on demand"}
          tone={running ? "good" : "neutral"}
        />
        <Stat
          icon={MemoryStick}
          label="Guest memory"
          value={running ? formatBytes(runtime.stats.runtimeMemory) : "—"}
          hint={running ? `${memoryPercent.toFixed(0)}% of host RAM` : "Idle"}
          tone={running ? "neutral" : "muted"}
        />
        <Stat
          icon={Layers}
          label="Open windows"
          value={String(sessions.length)}
          hint={`Max ${bootstrap ? 3 : 3} by default`}
          tone={sessions.length ? "good" : "muted"}
        />
        <Stat
          icon={Box}
          label="Library"
          value={String(apps.length)}
          hint={apps.length === 1 ? "1 Android app" : `${apps.length} Android apps`}
          tone={apps.length ? "neutral" : "muted"}
        />
      </section>

      <div className="dashboard-grid">
        <section className="panel apps-panel">
          <div className="panel__header">
            <div>
              <span className="eyebrow">Library</span>
              <h2>Applications</h2>
            </div>
            <div className="panel__header-actions">
              <span className="count-badge">{apps.length}</span>
              <button type="button" className="icon-button" onClick={onOpenFile} aria-label="Add APK">
                <Plus size={16} />
              </button>
            </div>
          </div>

          {hasApps ? (
            <div className="app-list">
              {apps.map((app) => (
                <AppRow
                  key={app.packageName}
                  app={app}
                  session={sessions.find((session) => session.packageName === app.packageName)}
                  onLaunch={() => onLaunch(app)}
                  onDetails={() => onDetails(app)}
                />
              ))}
            </div>
          ) : (
            <div className="library-empty">
              <div className="library-empty__mark">
                <Box size={26} />
              </div>
              <h3>Your library is empty</h3>
              <p>
                Open an APK and DroidRun will install it into your private Android runtime,
                then launch it in a desktop window.
              </p>
              <button type="button" className="button button--primary" onClick={onOpenFile}>
                <Plus size={14} /> Choose an APK
              </button>
              <span className="fine-print">.apk files from any source you trust</span>
            </div>
          )}
        </section>

        <aside className="dashboard-rail">
          <section className="panel runtime-card">
            <div className="panel__header panel__header--compact">
              <div>
                <span className="eyebrow">Runtime</span>
                <h2>Android 15</h2>
              </div>
              <span className={`status-pill status-pill--${runtime?.status ?? "stopped"}`}>
                <span className={`status-dot status-dot--${runtime?.status ?? "stopped"}`} />
                {statusLabel(runtime?.status ?? "stopped")}
              </span>
            </div>

            <div className="runtime-card__specs">
              <div>
                <span>Image</span>
                <strong>API {runtime?.apiLevel ?? 35} · x86_64</strong>
              </div>
              <div>
                <span>Device</span>
                <strong>{runtime?.avdName ?? "DroidRun_API_35"}</strong>
              </div>
              <div>
                <span>Boot</span>
                <strong>{formatDuration(runtime?.bootMs ?? null)}</strong>
              </div>
              <div>
                <span>Serial</span>
                <strong className="mono">{runtime?.serial ?? "offline"}</strong>
              </div>
            </div>

            {running ? (
              <>
                <div className="meter">
                  <div className="meter__label">
                    <span><MemoryStick size={12} /> Guest memory</span>
                    <span>{formatBytes(runtime.stats.runtimeMemory)}</span>
                  </div>
                  <div className="meter__track">
                    <div className="meter__fill" style={{ width: `${Math.max(4, memoryPercent)}%` }} />
                  </div>
                </div>
                <div className="runtime-card__footer">
                  <button type="button" className="text-button" onClick={() => onNavigate("runtime")}>
                    Manage runtime <ChevronRight size={13} />
                  </button>
                  <button type="button" className="text-button" onClick={() => onNavigate("logs")}>
                    <Terminal size={13} /> Logcat
                  </button>
                </div>
              </>
            ) : (
              <div className="runtime-card__stopped">
                <Power size={15} />
                <div>
                  <strong>Ready when you are</strong>
                  <span>Opening an APK boots Android automatically.</span>
                </div>
                <button type="button" className="button button--small" onClick={onStartRuntime}>
                  Start now
                </button>
              </div>
            )}
          </section>

          <section className="panel session-panel">
            <div className="panel__header panel__header--compact">
              <div>
                <span className="eyebrow">Windows</span>
                <h2>Live sessions</h2>
              </div>
              <span className="count-badge">{sessions.length}</span>
            </div>
            {sessions.length ? (
              <div className="session-list">
                {sessions.map((session) => (
                  <div key={session.id} className="session-item">
                    <span className="session-item__pulse" />
                    <div>
                      <strong>{session.appName}</strong>
                      <span>
                        {session.mode === "primary" ? "Primary display" : `Virtual display · PID ${session.pid}`}
                      </span>
                    </div>
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={`Focus ${session.appName}`}
                      onClick={() => {
                        const app = apps.find((candidate) => candidate.packageName === session.packageName);
                        if (app) onLaunch(app);
                      }}
                    >
                      <ArrowUpRight size={14} />
                    </button>
                  </div>
                ))}
              </div>
            ) : (
              <p className="panel__empty">No Android windows are open.</p>
            )}
          </section>

          <section className="panel trust-card">
            <ShieldCheck size={18} />
            <div>
              <strong>Everything stays local</strong>
              <span>No account, no telemetry, no cloud APK scanning.</span>
            </div>
            <button type="button" className="icon-button" onClick={() => onNavigate("logs")} aria-label="Open logcat">
              <Gauge size={14} />
            </button>
          </section>
        </aside>
      </div>
    </div>
  );
}

function Stat({
  icon: Icon,
  label,
  value,
  hint,
  tone,
}: {
  icon: typeof Cpu;
  label: string;
  value: string;
  hint: string;
  tone: "good" | "neutral" | "muted";
}) {
  return (
    <div className={`stat stat--${tone}`}>
      <div className="stat__icon"><Icon size={15} /></div>
      <div className="stat__copy">
        <span>{label}</span>
        <strong>{value}</strong>
        <em>{hint}</em>
      </div>
    </div>
  );
}

function AppRow({
  app,
  session,
  onLaunch,
  onDetails,
}: {
  app: InstalledApp;
  session?: SessionInfo;
  onLaunch: () => void;
  onDetails: () => void;
}) {
  return (
    <div className={`app-row${session ? " app-row--live" : ""}`}>
      <button type="button" className="app-row__main" onClick={onLaunch}>
        <AppIcon src={app.iconDataUrl} name={app.appName} />
        <div className="app-row__copy">
          <div className="app-row__name-line">
            <strong>{app.appName}</strong>
            {session ? <span className="live-badge"><span className="live-dot" />Live</span> : null}
          </div>
          <span className="app-row__meta">
            {app.packageName}
            <i />
            v{app.versionName || "—"}
            {app.abis.length ? <><i />{app.abis[0]}</> : null}
          </span>
        </div>
      </button>
      <span className="app-row__opened">{timeAgo(app.lastLaunchedAt)}</span>
      <div className="app-row__actions">
        <button
          type="button"
          className="button button--small"
          onClick={onLaunch}
          title={session ? "Focus window" : "Open app"}
        >
          {session ? <ArrowUpRight size={13} /> : <Play size={13} fill="currentColor" />}
          {session ? "Focus" : "Open"}
        </button>
        <button type="button" className="icon-button" onClick={onDetails} aria-label={`${app.appName} details`}>
          <MoreHorizontal size={16} />
        </button>
      </div>
    </div>
  );
}
