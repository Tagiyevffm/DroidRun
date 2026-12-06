import { useCallback, useEffect, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Clipboard,
  Download,
  FolderOpen,
  HardDrive,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import type { DiagnosticReport } from "../types";
import { api } from "../api";
import { formatBytes, formatDate } from "../format";

interface DiagnosticsPageProps {
  onToast: (kind: "success" | "error" | "info", title: string, message?: string) => void;
}

export function DiagnosticsPage({ onToast }: DiagnosticsPageProps) {
  const [report, setReport] = useState<DiagnosticReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const value = await api.diagnostics();
      setReport(value);
      setError(null);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const saveReport = async () => {
    if (!report) return;
    try {
      const stamp = new Date().toISOString().slice(0, 10);
      const path = await save({
        defaultPath: `DroidRun-diagnostics-${stamp}.json`,
        filters: [{ name: "JSON report", extensions: ["json"] }],
      });
      if (!path) return;
      setSaving(true);
      const written = await api.saveDiagnostics(path);
      onToast("success", "Diagnostic report saved", written);
    } catch (cause) {
      onToast("error", "Could not save report", cause instanceof Error ? cause.message : String(cause));
    } finally {
      setSaving(false);
    }
  };

  const copyReport = async () => {
    if (!report) return;
    try {
      await navigator.clipboard.writeText(JSON.stringify(report, null, 2));
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
      onToast("success", "Report copied to clipboard");
    } catch {
      onToast("error", "Clipboard unavailable");
    }
  };

  const clearErrors = async () => {
    try {
      await api.clearErrors();
      await load();
      onToast("success", "Recorded errors cleared");
    } catch (cause) {
      onToast("error", "Could not clear errors", cause instanceof Error ? cause.message : String(cause));
    }
  };

  const components = report?.bootstrap.components;
  const componentEntries = components
    ? [
        ["Java 17", components.java],
        ["SDK manager", components.sdkmanager],
        ["Platform tools", components.adb],
        ["Android Emulator", components.emulator],
        ["Android 15 image", components.systemImage],
        ["DroidRun AVD", components.avd],
        ["scrcpy 3.3.4", components.scrcpy],
        ["WHPX acceleration", components.whpx],
      ] as const
    : [];
  const hostTotal = report?.bootstrap.runtime.stats.hostTotalMemory ?? 0;

  return (
    <div className="page diagnostics-page">
      <header className="page-heading">
        <div>
          <span className="eyebrow">Support bundle</span>
          <h1>Diagnostics</h1>
          <p>
            A local snapshot of the runtime, toolchain, configuration, installed apps, and
            recorded errors. Nothing is uploaded automatically.
          </p>
        </div>
        <div className="page-heading__actions">
          <button type="button" className="button button--ghost" onClick={() => void load()} disabled={loading}>
            {loading ? <Loader2 size={14} className="spin" /> : <RefreshCw size={14} />}
            Refresh
          </button>
          <button type="button" className="button button--ghost" onClick={() => void copyReport()} disabled={!report}>
            {copied ? <Check size={14} /> : <Clipboard size={14} />}
            Copy JSON
          </button>
          <button type="button" className="button button--primary" onClick={() => void saveReport()} disabled={!report || saving}>
            {saving ? <Loader2 size={14} className="spin" /> : <Download size={14} />}
            Export report
          </button>
        </div>
      </header>

      {error ? (
        <div className="notice notice--error">
          <AlertTriangle size={16} />
          <div><strong>Could not build diagnostics</strong><span>{error}</span></div>
        </div>
      ) : null}

      {report ? (
        <>
          <section className="diagnostic-summary">
            <div className="diagnostic-summary__identity">
              <div className="diagnostic-summary__mark"><ShieldCheck size={22} /></div>
              <div>
                <span className="eyebrow">System snapshot</span>
                <h2>{report.bootstrap.ready ? "Environment healthy" : "Environment incomplete"}</h2>
                <p>Generated {formatDate(report.generatedAt)} · DroidRun {report.appVersion} · {report.os}</p>
              </div>
            </div>
            <div className="diagnostic-summary__chips">
              <span className={`pill pill--${report.bootstrap.ready ? "compatible" : "warning"}`}>
                {report.bootstrap.ready ? "Runtime ready" : "Setup required"}
              </span>
              <span className="mini-badge">{report.installedApps.length} apps</span>
              <span className="mini-badge">{report.errors.length} recorded errors</span>
            </div>
          </section>

          <div className="diagnostics-grid">
            <section className="panel">
              <div className="panel__header panel__header--compact">
                <div><span className="eyebrow">Components</span><h2>Toolchain</h2></div>
              </div>
              <div className="component-table">
                {componentEntries.map(([label, ok]) => (
                  <div key={label} className="component-table__row">
                    <span className="component-table__status">
                      {ok ? <CheckCircle2 size={14} className="ok-icon" /> : <AlertTriangle size={14} className="warn-icon" />}
                    </span>
                    <span>{label}</span>
                    <em>{ok ? "Ready" : "Missing"}</em>
                  </div>
                ))}
              </div>
              <div className="path-list">
                {components?.paths.sdk ? <PathRow label="Android SDK" value={components.paths.sdk} /> : null}
                {components?.paths.java ? <PathRow label="Java" value={components.paths.java} /> : null}
                {components?.paths.scrcpy ? <PathRow label="scrcpy" value={components.paths.scrcpy} /> : null}
                {components?.paths.avd ? <PathRow label="AVD" value={components.paths.avd} /> : null}
              </div>
            </section>

            <section className="panel">
              <div className="panel__header panel__header--compact">
                <div><span className="eyebrow">Host</span><h2>Machine & runtime</h2></div>
              </div>
              <div className="fact-list">
                <Fact label="Host memory" value={hostTotal ? formatBytes(hostTotal) : "Unknown"} />
                <Fact label="Runtime status" value={report.bootstrap.runtime.status} />
                <Fact label="Android serial" value={report.bootstrap.runtime.serial ?? "offline"} mono />
                <Fact label="Guest RAM" value={`${report.config.ramMb} MB`} />
                <Fact label="CPU cores" value={String(report.config.cpuCores)} />
                <Fact label="GPU mode" value={report.config.gpuMode} />
                <Fact label="Max windows" value={String(report.config.maxSessions)} />
                <Fact label="Network isolation" value={report.config.networkIsolation ? "Enabled" : "Disabled"} />
              </div>
              <div className="diagnostic-actions">
                <button type="button" className="text-button" onClick={() => void api.openLogsFolder()}>
                  <FolderOpen size={13} /> Open log folder
                </button>
                <button type="button" className="text-button" onClick={() => void api.logsFolder().then((path) => onToast("info", "Log folder", path))}>
                  <HardDrive size={13} /> Show path
                </button>
              </div>
            </section>

            <section className="panel errors-panel">
              <div className="panel__header panel__header--compact">
                <div><span className="eyebrow">This session</span><h2>Recorded errors</h2></div>
                {report.errors.length ? (
                  <button type="button" className="text-button" onClick={() => void clearErrors()}>
                    <Trash2 size={13} /> Clear
                  </button>
                ) : null}
              </div>
              {report.errors.length ? (
                <div className="error-list">
                  {[...report.errors].reverse().map((record) => (
                    <div key={record.id} className="error-row">
                      <AlertTriangle size={14} />
                      <div>
                        <div className="error-row__top">
                          <strong>{record.source}</strong>
                          <span>{formatDate(record.at)}</span>
                        </div>
                        <p>{record.message}</p>
                      </div>
                    </div>
                  ))}
                </div>
              ) : (
                <div className="panel-empty panel-empty--small">
                  <CheckCircle2 size={18} className="ok-icon" />
                  <div><strong>No errors recorded</strong><span>Failed launches and setup problems appear here.</span></div>
                </div>
              )}
            </section>

            <section className="panel notes-panel">
              <div className="panel__header panel__header--compact">
                <div><span className="eyebrow">Design notes</span><h2>Known limitations</h2></div>
              </div>
              <ul className="notes-list diagnostic-notes">
                {report.notes.map((note) => (
                  <li key={note}>{note}</li>
                ))}
              </ul>
            </section>
          </div>
        </>
      ) : loading ? (
        <div className="page-loading"><Loader2 size={20} className="spin" /><span>Collecting runtime facts…</span></div>
      ) : null}
    </div>
  );
}

function PathRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="path-row">
      <span>{label}</span>
      <code title={value}>{value}</code>
    </div>
  );
}

function Fact({ label, value, mono = false }: { label: string; value: string; mono?: boolean }) {
  return (
    <div className="fact-row">
      <span>{label}</span>
      <strong className={mono ? "mono" : ""}>{value}</strong>
    </div>
  );
}
