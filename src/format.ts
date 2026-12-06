import type { RuntimeStatus } from "./types";

export function formatBytes(bytes: number, decimals = 1): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 GB";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(
    units.length - 1,
    Math.floor(Math.log(bytes) / Math.log(1024)),
  );
  const value = bytes / Math.pow(1024, index);
  return `${value.toFixed(index < 2 ? 0 : decimals)} ${units[index]}`;
}

export function formatDuration(ms: number | null): string {
  if (!ms || ms <= 0) return "—";
  if (ms < 1000) return `${ms} ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(1)} s`;
  return `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`;
}

export function formatDate(iso: string | null): string {
  if (!iso) return "Never";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Unknown";
  return new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export function timeAgo(iso: string | null): string {
  if (!iso) return "Never";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Unknown";
  const seconds = Math.max(0, Math.floor((Date.now() - date.getTime()) / 1000));
  if (seconds < 60) return "Just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  return `${days}d ago`;
}

export function basename(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export function statusLabel(status: RuntimeStatus): string {
  switch (status) {
    case "running":
      return "Running";
    case "starting":
      return "Starting";
    case "booting":
      return "Booting Android";
    case "stopping":
      return "Stopping";
    case "error":
      return "Runtime error";
    case "missing":
      return "Setup required";
    default:
      return "Stopped";
  }
}

export function stageLabel(stage: string): string {
  switch (stage) {
    case "queued":
      return "Queued";
    case "analyzing":
      return "Inspecting package";
    case "starting-runtime":
      return "Starting Android runtime";
    case "installing":
      return "Installing APK";
    case "installed":
      return "Installed";
    case "opening-window":
      return "Opening app window";
    case "ready":
      return "Window open";
    default:
      return stage.replace(/-/g, " ");
  }
}
