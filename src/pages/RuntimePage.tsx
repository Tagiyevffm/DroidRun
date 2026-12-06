import { useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronRight,
  CircleDot,
  Cpu,
  ExternalLink,
  HardDrive,
  Loader2,
  MemoryStick,
  Power,
  RefreshCw,
  RotateCw,
  Server,
  SquareTerminal,
  Timer,
  Trash2,
  WifiOff,
} from "lucide-react";
import type { BootstrapStatus, RuntimeSnapshot, SessionInfo } from "../types";
import { formatBytes, formatDate, formatDuration, statusLabel } from "../format";

interface RuntimePageProps {
  runtime: RuntimeSnapshot | null;
  bootstrap: BootstrapStatus | null;
  sessions: SessionInfo[];
  onStart: () => Promise<void>;
  onStop: () => Promise<void>;
  onRestart: () => Promise<void>;
  onCloseSession: (id: string) => Promise<void>;
  onFocusSession: (packageName: string) => Promise<void>;
  onNavigateLogs: () => void;
}

export function RuntimePage({
  runtime,
  bootstrap,
  sessions,
  onStart,
  onStop,
  onRestart,
  onCloseSession,
  onFocusSession,
  onNavigateLogs,
}: RuntimePageProps) {
  const [busy, setBusy] = useState<"start" | "stop" | "restart" | null>(null);
  const status = runtime?.status ?? "stopped";
  const running = status === "running";
  const transitioning = status === "starting" || status === "booting" || status === "stopping";

  const run = async (action: "start" | "stop" | "restart") => {
    setBusy(action);
    try {
      if (action === "start") await onStart();
      else if (action === "stop") await onStop();
      else await onRestart();
    } finally {
      setBusy(null);
    }
  };

  const memoryPercent =
    runtime && runtime.stats.hostTotalMemory > 0
      ? Math.min(100, (runtime.stats.runtimeMemory / runtime.stats.hostTotalMemory) * 100)
      : 0;
  const hostUsedPercent =
    runtime && runtime.stats.hostTotalMemory > 0
      ? 100 - Math.min(100, (runtime.stats.hostFreeMemory / runtime.stats.hostTotalMemory) * 100)
      : 0;
  const components = bootstrap?.components;
  const componentItems = components
    ? [
        { label: "Java 17", ok: components.java },
        { label: "Platform tools", ok: components.adb },
        { label: "Emulator", ok: components.emulator },
        { label: "Android 15 image", ok: components.systemImage },
        { label: "DroidRun AVD", ok: components.avd },
        { label: "scrcpy", ok: components.scrcpy },
        { label: "WHPX", ok: components.whpx },
      ]
    : [];

  return (
    <div className="page runtime-page">
      <header className="page-heading">
        <div>
          <span className="eyebrow">Virtual device</span>
          <h1>Android runtime</h1>
          <p>
            A headless Android 15 device managed by DroidRun. It boots on demand and stops
            itself when nothing has been open for a while.
          </p>
        </div>
        <div className="page-heading__actions">
          <button type="button" className="button button--ghost" onClick={onNavigateLogs}>
            <SquareTerminal size={15} /> Logcat
          </button>
          {running ? (
            <>
              <button
                type="button"
                className="button button--ghost"
                disabled={busy !== null || transitioning}
                onClick={() => void run("restart")}
              >
                {busy === "restart" ? <Loader2 size={15} className="spin" /> : <RotateCw size={15} />}
                Reboot
              </button>
              <button
                type="button"
                className="button button--danger"
                disabled={busy !== null}
                onClick={() => void run("stop")}
              >
                {busy === "stop" ? <Loader2 size={15} className="spin" /> : <Power size={15} />}
                Stop runtime
              </button>
            </>
          ) : (
            <button
              type="button"
              className="button button--primary"
              disabled={busy !== null || transitioning || !bootstrap?.ready}
              onClick={() => void run("start")}
            >
              {busy === "start" || transitioning ? (
                <Loader2 size={15} className="spin" />
              ) : (
                <Power size={15} />
              )}
              {transitioning ? "Starting…" : "Start runtime"}
            </button>
          )}
        </div>
      </header>

      <section className={`runtime-hero runtime-hero--${status}`}>
        <div className="runtime-hero__state">
          <div className="runtime-hero__orb">
            <span className={`status-dot status-dot--${status}`} />
            <Cpu size={27} strokeWidth={1.4} />
          </div>
          <div>
            <span className="eyebrow">DroidRun device</span>
            <h2>{statusLabel(status)}</h2>
            <p>
              {running
                ? `Android ${runtime?.androidVersion ?? "15"} · API ${runtime?.apiLevel ?? 35} · ${runtime?.avdName ?? "DroidRun AV D"}`
                : status === "error"
                  ? runtime?.error ?? "The runtime stopped unexpectedly."
                  : "The device is off. Opening an app starts it automatically."}
            </p>
          </div>
        </div>
        <div className="runtime-hero__chips">
          <div><span>Serial</span><strong className="mono">{runtime?.serial ?? "—"}</strong></div>
          <div><span>PID</span><strong className="mono">{runtime?.pid ?? "—"}</strong></div>
          <div><span>Boot time</span><strong>{formatDuration(runtime?.bootMs ?? null)}</strong></div>
          <div><span>Started</span><strong>{formatDate(runtime?.startedAt ?? null)}</strong></div>
        </div>
      </section>

      {!bootstrap?.ready ? (
        <div className="notice notice--warn">
          <AlertTriangle size={16} />
          <div>
            <strong>Runtime components are incomplete</strong>
            <span>
              Return to setup and install the missing pieces before starting Android.
              {bootstrap?.missing.length ? ` Missing: ${bootstrap.missing.join(", ")}.` : ""}
            </span>
          </div>
        </div>
      ) : null}

      <div className="runtime-grid">
        <section className="panel res-panel">
          <div className="panel__header panel__header--compact">
            <div><span className="eyebrow">Allocation</span><h2>Resources</h2></div>
            <RefreshCw size={14} className="muted-icon" />
          </div>
          <div className="resource-meters">
            <ResourceMeter
              label="Guest memory"
              value={running ? formatBytes(runtime?.stats.runtimeMemory ?? 0) : "Off"}
              percent={memoryPercent}
              hint={running ? `Host total ${formatBytes(runtime?.stats.hostTotalMemory ?? 0)}` : "No guest process"}
            />
            <ResourceMeter
              label="Host memory in use"
              value={`${hostUsedPercent.toFixed(0)}%`}
              percent={hostUsedPercent}
              hint={`${formatBytes(runtime?.stats.hostFreeMemory ?? 0)} free`}
            />
            <ResourceMeter
              label="Runtime CPU"
              value={running ? `${(runtime?.stats.runtimeCpuPercent ?? 0).toFixed(1)}%` : "—"}
              percent={Math.min(100, runtime?.stats.runtimeCpuPercent ?? 0)}
              hint="Across all emulator threads"
            />
          </div>
          <div className="runtime-facts">
            <div><Cpu size={14} /><span>CPU cores</span><strong>{running ? "2 allocated" : "—"}</strong></div>
            <div><HardDrive size={14} /><span>Disk image</span><strong>Managed AVD</strong></div>
            <div><MemoryStick size={14} /><span>GPU mode</span><strong>{runtime?.status === "running" ? "Auto / WHPX" : "—"}</strong></div>
            <div><WifiOff size={14} /><span>Network</span><strong>Local ADB only</strong></div>
          </div>
        </section>

        <section className="panel health-panel">
          <div className="panel__header panel__header--compact">
            <div><span className="eyebrow">Toolchain</span><h2>Environment</h2></div>
            <span className={`mini-badge${bootstrap?.ready ? " mini-badge--ok" : " mini-badge--warn"}`}>
              {bootstrap?.ready ? "Healthy" : "Incomplete"}
            </span>
          </div>
          <div className="health-list">
            {componentItems.map((item) => (
              <div key={item.label} className="health-row">
                {item.ok ? (
                  <CheckCircle2 size={14} className="ok-icon" />
                ) : (
                  <CircleDot size={14} className="warn-icon" />
                )}
                <span>{item.label}</span>
                <em>{item.ok ? "Ready" : "Missing"}</em>
              </div>
            ))}
          </div>
          {components?.paths.sdk ? (
            <div className="path-line" title={components.paths.sdk}>
              <Server size={12} />
              <span>{components.paths.sdk}</span>
            </div>
          ) : null}
        </section>

        <section className="panel sessions-panel">
          <div className="panel__header panel__header--compact">
            <div><span className="eyebrow">Display bridge</span><h2>App windows</h2></div>
            <span className="count-badge">{sessions.length}</span>
          </div>
          {sessions.length ? (
            <div className="session-table">
              <div className="session-table__head">
                <span>Application</span><span>Mode</span><span>Started</span><span />
              </div>
              {sessions.map((session) => (
                <div key={session.id} className="session-table__row">
                  <div className="session-table__app">
                    <span className="session-item__pulse" />
                    <div><strong>{session.appName}</strong><span>{session.packageName}</span></div>
                  </div>
                  <span className="mono session-mode">
                    {session.mode === "primary" ? "primary" : `display`}
                  </span>
                  <span>{formatDate(session.startedAt)}</span>
                  <div className="session-table__actions">
                    <button
                      type="button"
                      className="button button--small"
                      onClick={() => void onFocusSession(session.packageName)}
                    >
                      Focus
                    </button>
                    <button
                      type="button"
                      className="icon-button"
                      aria-label={`Close ${session.appName}`}
                      onClick={() => void onCloseSession(session.id)}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          ) : (
            <div className="panel-empty">
              <div className="panel-empty__icon"><SquareTerminal size={20} /></div>
              <div>
                <strong>No app windows</strong>
                <span>Open an APK from the library to create a native window.</span>
              </div>
            </div>
          )}
        </section>

        <section className="panel runtime-notes">
          <div className="panel__header panel__header--compact">
            <div><span className="eyebrow">Lifecycle</span><h2>Runtime behavior</h2></div>
            <Timer size={15} className="muted-icon" />
          </div>
          <ul className="behavior-list">
            <li><span>Boot policy</span><strong>On first APK, then reused</strong></li>
            <li><span>Idle shutdown</span><strong>{bootstrap ? "5 minutes idle" : "5 minutes idle"}</strong></li>
            <li><span>Display mode</span><strong>{runtime?.displayMode === "virtual" ? "Virtual windows" : runtime?.displayMode === "primary" ? "Primary display fallback" : "Auto"}</strong></li>
            <li><span>Max windows</span><strong>3 sessions</strong></li>
            <li><span>Idle deadline</span><strong>{runtime?.idleStopsAt ? formatDate(runtime.idleStopsAt) : "—"}</strong></li>
          </ul>
          <div className="runtime-notes__footer">
            <span><WifiOff size={13} /> Network isolation is an Android setting, not a firewall.</span>
            <button type="button" className="text-button" onClick={onNavigateLogs}>
              Open logcat <ChevronRight size={13} />
            </button>
          </div>
        </section>
      </div>
    </div>
  );
}

function ResourceMeter({
  label,
  value,
  percent,
  hint,
}: {
  label: string;
  value: string;
  percent: number;
  hint: string;
}) {
  return (
    <div className="resource-meter">
      <div className="resource-meter__top">
        <span>{label}</span>
        <strong>{value}</strong>
      </div>
      <div className="meter__track">
        <div className="meter__fill" style={{ width: `${Math.max(2, percent)}%` }} />
      </div>
      <span className="resource-meter__hint">{hint}</span>
    </div>
  );
}
