import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertOctagon,
  Check,
  ChevronDown,
  Clipboard,
  Loader2,
  Pause,
  Play,
  RefreshCw,
  Search,
  SquareTerminal,
  WifiOff,
} from "lucide-react";
import type { CrashRecord, LogEntry, RuntimeStatus } from "../types";
import { api } from "../api";
import { formatDate } from "../format";

interface LogsPageProps {
  runtimeStatus: RuntimeStatus;
  onStartRuntime: () => Promise<void>;
  onToast: (kind: "success" | "error" | "info", title: string, message?: string) => void;
}

const levels = ["all", "error", "warn", "info", "debug"] as const;
type LevelFilter = (typeof levels)[number];

export function LogsPage({ runtimeStatus, onStartRuntime, onToast }: LogsPageProps) {
  const [entries, setEntries] = useState<LogEntry[]>([]);
  const [crashes, setCrashes] = useState<CrashRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [auto, setAuto] = useState(true);
  const [follow, setFollow] = useState(true);
  const [filter, setFilter] = useState("");
  const [level, setLevel] = useState<LevelFilter>("all");
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const deferredFilter = useDeferredValue(filter);
  const consoleRef = useRef<HTMLDivElement>(null);
  const running = runtimeStatus === "running";

  const fetchLogs = useCallback(async () => {
    if (runtimeStatus !== "running") {
      setEntries([]);
      setCrashes([]);
      return;
    }
    setLoading(true);
    try {
      const response = await api.logs(1200);
      setEntries(response.entries);
      setCrashes(response.crashes);
      setError(null);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setLoading(false);
    }
  }, [runtimeStatus]);

  useEffect(() => {
    void fetchLogs();
  }, [fetchLogs]);

  useEffect(() => {
    if (!auto || !running) return;
    const interval = window.setInterval(() => void fetchLogs(), 3000);
    return () => window.clearInterval(interval);
  }, [auto, fetchLogs, running]);

  const filtered = useMemo(() => {
    const needle = deferredFilter.trim().toLowerCase();
    return entries.filter((entry) => {
      if (level !== "all") {
        const levelMatches =
          entry.level === level ||
          (level === "error" && (entry.level === "fatal" || entry.level === "assert")) ||
          (level === "warn" && entry.level === "warning");
        if (!levelMatches) return false;
      }
      if (needle && !entry.raw.toLowerCase().includes(needle)) return false;
      return true;
    });
  }, [deferredFilter, entries, level]);

  useEffect(() => {
    if (follow && consoleRef.current) {
      consoleRef.current.scrollTop = consoleRef.current.scrollHeight;
    }
  }, [filtered.length, follow]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(filtered.map((entry) => entry.raw).join("\n"));
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
      onToast("success", "Logcat copied", `${filtered.length} lines on the clipboard`);
    } catch {
      onToast("error", "Could not copy logs");
    }
  };

  return (
    <div className="page logs-page">
      <header className="page-heading">
        <div>
          <span className="eyebrow">Diagnostics</span>
          <h1>Live logcat</h1>
          <p>
            Android system and process logs, read through ADB. Filter by text or severity,
            or inspect fatal exceptions without opening a terminal.
          </p>
        </div>
        <div className="page-heading__actions">
          <button type="button" className="button button--ghost" onClick={() => void copy()} disabled={!filtered.length}>
            {copied ? <Check size={14} /> : <Clipboard size={14} />}
            Copy
          </button>
          <button type="button" className="button button--ghost" onClick={() => void fetchLogs()} disabled={!running}>
            {loading ? <Loader2 size={14} className="spin" /> : <RefreshCw size={14} />}
            Refresh
          </button>
        </div>
      </header>

      {!running ? (
        <div className="logs-empty-state">
          <div className="logs-empty-state__icon"><WifiOff size={24} /></div>
          <h2>Android is not running</h2>
          <p>Start the runtime to read logcat. Logs are collected live from the emulator.</p>
          <button
            type="button"
            className="button button--primary"
            onClick={() => void onStartRuntime()}
            disabled={runtimeStatus === "starting" || runtimeStatus === "booting"}
          >
            {runtimeStatus === "starting" || runtimeStatus === "booting" ? (
              <Loader2 size={14} className="spin" />
            ) : (
              <Play size={14} />
            )}
            Start runtime
          </button>
        </div>
      ) : (
        <>
          {crashes.length ? (
            <section className="crash-strip">
              <div className="crash-strip__header">
                <AlertOctagon size={15} />
                <strong>{crashes.length} fatal exception{crashes.length === 1 ? "" : "s"}</strong>
                <span>Recent crashes found in the current log buffer</span>
              </div>
              <div className="crash-list">
                {crashes.slice(-4).reverse().map((crash) => (
                  <details key={`${crash.timestamp}-${crash.exception}`} className="crash-item">
                    <summary>
                      <div>
                        <strong>{crash.package ?? "Unknown process"}</strong>
                        <span>{crash.exception}</span>
                      </div>
                      <span className="crash-item__time">{formatDate(crash.timestamp)}</span>
                      <ChevronDown size={14} className="crash-item__chevron" />
                    </summary>
                    <pre>{crash.stack.join("\n") || crash.exception}</pre>
                  </details>
                ))}
              </div>
            </section>
          ) : null}

          <section className="panel log-console-panel">
            <div className="log-toolbar">
              <div className="log-toolbar__search">
                <Search size={14} />
                <input
                  value={filter}
                  onChange={(event) => setFilter(event.target.value)}
                  placeholder="Filter by package, tag, message…"
                  spellCheck={false}
                />
                {filter ? (
                  <button type="button" className="icon-button" onClick={() => setFilter("")} aria-label="Clear filter">
                    ×
                  </button>
                ) : null}
              </div>
              <div className="level-tabs" role="tablist" aria-label="Log level">
                {levels.map((item) => (
                  <button
                    key={item}
                    type="button"
                    role="tab"
                    aria-selected={level === item}
                    className={`level-tab${level === item ? " level-tab--active" : ""}`}
                    onClick={() => setLevel(item)}
                  >
                    {item === "all" ? "All" : item[0].toUpperCase() + item.slice(1)}
                  </button>
                ))}
              </div>
              <div className="log-toolbar__controls">
                <button
                  type="button"
                  className={`toggle-chip${auto ? " toggle-chip--on" : ""}`}
                  onClick={() => setAuto((value) => !value)}
                  title="Auto refresh every 3 seconds"
                >
                  {auto ? <Pause size={12} /> : <Play size={12} />}
                  {auto ? "Live" : "Paused"}
                </button>
                <button
                  type="button"
                  className={`toggle-chip${follow ? " toggle-chip--on" : ""}`}
                  onClick={() => setFollow((value) => !value)}
                >
                  Follow
                </button>
              </div>
            </div>

            {error ? <div className="log-error">{error}</div> : null}

            <div className="log-console" ref={consoleRef}>
              {filtered.length ? (
                filtered.map((entry, index) => (
                  <div key={`${entry.pid}-${entry.timestamp}-${index}`} className={`log-line log-line--${entry.level}`}>
                    <span className="log-line__time">{shortTime(entry.timestamp)}</span>
                    <span className={`log-line__level`}>{letter(entry.level)}</span>
                    <span className="log-line__tag">{entry.tag || "system"}</span>
                    <span className="log-line__message">{entry.message}</span>
                  </div>
                ))
              ) : (
                <div className="log-console__empty">
                  <SquareTerminal size={20} />
                  <span>{entries.length ? "No entries match this filter." : "Waiting for log output…"}</span>
                </div>
              )}
            </div>
            <div className="log-statusbar">
              <span>{filtered.length} / {entries.length} lines</span>
              <span>Buffer: adb logcat -d</span>
              <span className={auto ? "live-label" : ""}>{auto ? "Auto-refreshing" : "Manual refresh"}</span>
            </div>
          </section>
        </>
      )}
    </div>
  );
}

function shortTime(timestamp: string | null) {
  if (!timestamp) return "—";
  return timestamp.length > 6 ? timestamp.slice(6) : timestamp;
}

function letter(level: string) {
  switch (level) {
    case "fatal": return "F";
    case "error": return "E";
    case "warn": return "W";
    case "debug": return "D";
    case "verbose": return "V";
    case "assert": return "A";
    default: return "I";
  }
}
