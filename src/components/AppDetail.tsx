import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  ExternalLink,
  Loader2,
  Play,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import type { ApkInfo, InstalledApp } from "../types";
import { api } from "../api";
import { formatBytes, formatDate, timeAgo } from "../format";
import { AppIcon } from "./AppIcon";

interface AppDetailProps {
  app: InstalledApp;
  onClose: () => void;
  onLaunch: (packageName: string) => void;
  onUninstall: (packageName: string) => Promise<void>;
  onToast: (kind: "success" | "error", title: string, message?: string) => void;
}

export function AppDetail({ app, onClose, onLaunch, onUninstall, onToast }: AppDetailProps) {
  const [info, setInfo] = useState<ApkInfo | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let cancelled = false;
    if (!app.apkPath) return;
    setLoading(true);
    api
      .analyzeApk(app.apkPath)
      .then((value) => {
        if (!cancelled) setInfo(value);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setError(cause instanceof Error ? cause.message : String(cause));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [app.apkPath]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const permissions = info?.permissions ?? app.permissions;
  const dangerous = permissions.filter((permission) => permission.dangerous);
  const compatibility = info?.compatibility;

  const copyPath = async () => {
    if (!app.apkPath) return;
    try {
      await navigator.clipboard.writeText(app.apkPath);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      onToast("error", "Clipboard unavailable");
    }
  };

  const remove = async () => {
    if (!confirming) {
      setConfirming(true);
      return;
    }
    setRemoving(true);
    try {
      await onUninstall(app.packageName);
      onClose();
    } finally {
      setRemoving(false);
    }
  };

  return (
    <div className="modal-backdrop" role="presentation" onMouseDown={onClose}>
      <div
        className="modal app-detail"
        role="dialog"
        aria-modal="true"
        aria-label={`${app.appName} details`}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="app-detail__hero">
          <div className="app-detail__identity">
            <AppIcon src={app.iconDataUrl} name={app.appName} size="lg" />
            <div>
              <div className="app-detail__title-row">
                <h2>{app.appName}</h2>
                {compatibility ? (
                  <span className={`pill pill--${compatibility.status}`}>
                    {compatibility.status === "compatible"
                      ? "Compatible"
                      : compatibility.status === "warning"
                        ? "Works with caveats"
                        : "Unsupported"}
                  </span>
                ) : null}
              </div>
              <div className="app-detail__package">{app.packageName}</div>
            </div>
          </div>
          <button type="button" className="icon-button" onClick={onClose} aria-label="Close details">
            <X size={17} />
          </button>
        </div>

        <div className="app-detail__actions">
          <button
            type="button"
            className="button button--primary"
            onClick={() => {
              onLaunch(app.packageName);
              onClose();
            }}
          >
            <Play size={14} fill="currentColor" /> Open app
          </button>
          <button
            type="button"
            className={`button button--ghost${confirming ? " button--danger" : ""}`}
            onClick={() => void remove()}
            disabled={removing}
          >
            {removing ? <Loader2 size={14} className="spin" /> : <Trash2 size={14} />}
            {confirming ? "Confirm uninstall" : "Uninstall"}
          </button>
        </div>

        <div className="app-detail__grid">
          <Meta label="Version" value={app.versionName || "—"} />
          <Meta label="Version code" value={String(app.versionCode || "—")} />
          <Meta label="Min SDK" value={info ? String(info.minSdk) : "—"} />
          <Meta label="Target SDK" value={info ? String(info.targetSdk) : "—"} />
          <Meta label="Package size" value={info ? formatBytes(info.sizeBytes) : "—"} />
          <Meta label="Last opened" value={timeAgo(app.lastLaunchedAt)} />
          <Meta label="Installed" value={formatDate(app.installedAt)} />
          <Meta label="Native ABIs" value={app.abis.length ? app.abis.join(", ") : "No native code"} />
        </div>

        {app.apkPath ? (
          <div className="app-detail__path">
            <span title={app.apkPath}>{app.apkPath}</span>
            <button type="button" className="icon-button" onClick={() => void copyPath()} aria-label="Copy APK path">
              {copied ? <Check size={13} /> : <Copy size={13} />}
            </button>
          </div>
        ) : null}

        {loading ? (
          <div className="app-detail__loading">
            <Loader2 size={14} className="spin" /> Re-reading APK metadata…
          </div>
        ) : null}
        {error ? (
          <div className="notice notice--warn notice--compact">
            <AlertTriangle size={15} />
            <span>{error}</span>
          </div>
        ) : null}

        {compatibility && compatibility.reasons.length ? (
          <div className={`notice notice--compact${compatibility.status === "warning" ? " notice--warn" : ""}`}>
            <AlertTriangle size={15} />
            <div>
              <strong>
                {compatibility.status === "warning" ? "Compatibility notes" : "Why this may not run"}
              </strong>
              {compatibility.reasons.map((reason) => (
                <span key={reason}>{reason}</span>
              ))}
            </div>
          </div>
        ) : null}

        <section className="app-detail__section">
          <div className="section-heading">
            <h3>Permissions</h3>
            <span className={`mini-badge${dangerous.length ? " mini-badge--warn" : ""}`}>
              {permissions.length} declared
            </span>
          </div>
          {permissions.length ? (
            <div className="permission-list">
              {[...permissions]
                .sort((a, b) => Number(b.dangerous) - Number(a.dangerous))
                .map((permission) => (
                  <div key={permission.name} className="permission-row">
                    <span className={`permission-row__icon${permission.dangerous ? " is-sensitive" : ""}`}>
                      {permission.dangerous ? <ShieldAlert size={13} /> : <ShieldCheck size={13} />}
                    </span>
                    <div>
                      <strong>{permission.label}</strong>
                      <span>{permission.name}</span>
                    </div>
                    {permission.dangerous ? <em>Sensitive</em> : null}
                  </div>
                ))}
            </div>
          ) : (
            <p className="muted-copy">This APK declares no runtime permissions.</p>
          )}
        </section>

        <section className="app-detail__section">
          <div className="section-heading">
            <h3>Package signature</h3>
            <span className="mini-badge">
              {info?.signature.status ?? "Inspected at install"}
            </span>
          </div>
          <div className="signature-flags">
            {(["v1", "v2", "v3"] as const).map((version) => (
              <span
                key={version}
                className={`signature-flag${info?.signature[version] ? " signature-flag--on" : ""}`}
              >
                {version.toUpperCase()} {info?.signature[version] ? "present" : "not found"}
              </span>
            ))}
          </div>
          <p className="fine-print">
            DroidRun inspects signature blocks as evidence but does not cryptographically verify
            signers. Android's package manager verifies the signature during installation.
          </p>
        </section>

        {info?.warnings.length ? (
          <section className="app-detail__section">
            <div className="section-heading"><h3>Analysis notes</h3></div>
            <ul className="notes-list">
              {info.warnings.map((warning) => (
                <li key={warning}>{warning}</li>
              ))}
            </ul>
          </section>
        ) : null}

        <div className="app-detail__footer">
          <button type="button" className="text-button" onClick={onClose}>
            Close
          </button>
          <span className="fine-print">Android package metadata, read locally.</span>
        </div>
      </div>
    </div>
  );
}

function Meta({ label, value }: { label: string; value: string }) {
  return (
    <div className="meta-cell">
      <span>{label}</span>
      <strong title={value}>{value}</strong>
    </div>
  );
}
