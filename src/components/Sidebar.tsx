import {
  Activity,
  AppWindow,
  BookOpen,
  ChevronRight,
  Cpu,
  FileWarning,
  Settings as SettingsIcon,
  Stethoscope,
  Terminal,
} from "lucide-react";
import type { BootstrapStatus, Config, RuntimeSnapshot, SessionInfo } from "../types";
import { formatBytes, statusLabel } from "../format";
import logo from "../assets/logo.png";

export type Page = "library" | "runtime" | "logs" | "diagnostics" | "settings";

interface SidebarProps {
  page: Page;
  onNavigate: (page: Page) => void;
  appCount: number;
  sessions: SessionInfo[];
  runtime: RuntimeSnapshot | null;
  bootstrap: BootstrapStatus | null;
  config: Config | null;
  version: string;
}

const navItems: Array<{
  id: Page;
  label: string;
  icon: typeof AppWindow;
  group: "workspace" | "system";
}> = [
  { id: "library", label: "Library", icon: AppWindow, group: "workspace" },
  { id: "runtime", label: "Runtime", icon: Cpu, group: "workspace" },
  { id: "logs", label: "Logcat", icon: Terminal, group: "system" },
  { id: "diagnostics", label: "Diagnostics", icon: Stethoscope, group: "system" },
  { id: "settings", label: "Settings", icon: SettingsIcon, group: "system" },
];

export function Sidebar({
  page,
  onNavigate,
  appCount,
  sessions,
  runtime,
  bootstrap,
  config,
  version,
}: SidebarProps) {
  const status = runtime?.status ?? "missing";
  const healthy = bootstrap?.ready ?? false;
  const memory = runtime?.stats.runtimeMemory ?? 0;

  return (
    <aside className="sidebar">
      <div className="sidebar__brand">
        <div className="brand-lockup">
          <img src={logo} alt="" className="brand-logo" draggable={false} />
          <div>
            <div className="brand-name">DroidRun</div>
            <div className="brand-tag">Android, unboxed.</div>
          </div>
        </div>
      </div>

      <nav className="sidebar__nav" aria-label="Primary">
        <div className="nav-group-label">Workspace</div>
        {navItems
          .filter((item) => item.group === "workspace")
          .map((item) => (
            <NavButton
              key={item.id}
              active={page === item.id}
              label={item.label}
              icon={item.icon}
              badge={item.id === "library" ? appCount : item.id === "runtime" ? sessions.length : undefined}
              onClick={() => onNavigate(item.id)}
            />
          ))}
        <div className="nav-group-label nav-group-label--spaced">Diagnostics</div>
        {navItems
          .filter((item) => item.group === "system")
          .map((item) => (
            <NavButton
              key={item.id}
              active={page === item.id}
              label={item.label}
              icon={item.icon}
              onClick={() => onNavigate(item.id)}
            />
          ))}
      </nav>

      <div className="sidebar__spacer" />

      <button
        type="button"
        className="runtime-mini"
        onClick={() => onNavigate("runtime")}
        title="Open runtime"
      >
        <div className="runtime-mini__top">
          <span className="eyebrow">Local runtime</span>
          <ChevronRight size={13} />
        </div>
        <div className="runtime-mini__status">
          <span className={`status-dot status-dot--${status}`} />
          <span>{readyLabel(healthy, status)}</span>
        </div>
        {runtime?.status === "running" ? (
          <div className="runtime-mini__metrics">
            <span>API {runtime.apiLevel ?? 35}</span>
            <span className="metric-sep" />
            <span>{formatBytes(memory)}</span>
          </div>
        ) : (
          <div className="runtime-mini__hint">
            {healthy
              ? "Starts automatically when you open an APK."
              : "Finish one-time setup to continue."}
          </div>
        )}
      </button>

      <div className="sidebar__footer">
        <div className="sidebar__help" title="APKs, logs and the Android runtime stay on this PC.">
          <BookOpen size={13} />
          <span>Local-first by design</span>
        </div>
        <div className="sidebar__version">
          <span>v{version}</span>
          <span>·</span>
          <span>API {config?.avdName?.split("_").pop() ?? "35"}</span>
        </div>
      </div>
    </aside>
  );
}

function navLabel(id: Page) {
  return id;
}

function NavButton({
  active,
  label,
  icon: Icon,
  badge,
  onClick,
}: {
  active: boolean;
  label: string;
  icon: typeof AppWindow;
  badge?: number;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className={`nav-item${active ? " nav-item--active" : ""}`}
      onClick={onClick}
      aria-current={active ? "page" : undefined}
    >
      <Icon size={16} strokeWidth={1.8} />
      <span>{label}</span>
      {typeof badge === "number" && badge > 0 ? (
        <span className="nav-badge">{badge}</span>
      ) : null}
    </button>
  );
}

function readyLabel(healthy: boolean, status: string) {
  if (!healthy) return "Setup required";
  if (status === "running") return "Android 15 · Ready";
  if (status === "booting" || status === "starting") return statusLabel(status as never);
  if (status === "error") return "Needs attention";
  return "Ready on demand";
}

export function SessionIndicator({ count }: { count: number }) {
  return (
    <span className="session-indicator">
      <Activity size={11} />
      {count} live
    </span>
  );
}

export function WarningBadge() {
  return <FileWarning size={13} />;
}
