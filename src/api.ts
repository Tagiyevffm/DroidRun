import { invoke } from "@tauri-apps/api/core";
import type {
  ApkInfo,
  AppRegistry,
  BootstrapStatus,
  Config,
  DiagnosticReport,
  ErrorRecord,
  InstalledApp,
  LaunchResult,
  LogsResponse,
  RuntimeSnapshot,
  SessionInfo,
} from "./types";

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (typeof error === "string") throw new Error(error);
    if (error instanceof Error) throw error;
    throw new Error(String(error));
  }
}

export const api = {
  bootstrap: () => call<BootstrapStatus>("get_bootstrap_status"),
  runSetup: (acceptLicense: boolean) =>
    call<BootstrapStatus>("run_setup", { acceptLicense }),
  runtime: () => call<RuntimeSnapshot>("get_runtime_snapshot"),
  startRuntime: () => call<RuntimeSnapshot>("start_runtime"),
  stopRuntime: () => call<RuntimeSnapshot>("stop_runtime"),
  restartRuntime: () => call<RuntimeSnapshot>("restart_runtime"),
  analyzeApk: (path: string) => call<ApkInfo>("analyze_apk", { path }),
  installApk: (path: string) => call<InstalledApp>("install_apk", { path }),
  openApk: (path: string) => call<LaunchResult>("open_apk", { path }),
  listApps: () => call<AppRegistry>("list_apps"),
  launchApp: (packageName: string) =>
    call<LaunchResult>("launch_app", { package: packageName }),
  uninstallApp: (packageName: string) =>
    call<void>("uninstall_app", { package: packageName }),
  listSessions: () => call<SessionInfo[]>("list_sessions"),
  closeSession: (id: string) => call<void>("close_app_window", { id }),
  focusSession: (packageName: string) =>
    call<SessionInfo>("focus_app_window", { package: packageName }),
  config: () => call<Config>("get_config"),
  saveConfig: (config: Config) => call<Config>("save_config", { config }),
  logs: (lines = 600, filter?: string) =>
    call<LogsResponse>("get_logs", { lines, filter: filter || null }),
  errors: () => call<ErrorRecord[]>("get_errors"),
  clearErrors: () => call<void>("clear_errors"),
  diagnostics: () => call<DiagnosticReport>("get_diagnostics"),
  saveDiagnostics: (path: string) =>
    call<string>("save_diagnostics", { path }),
  logsFolder: () => call<string>("get_logs_folder"),
  openLogsFolder: () => call<void>("open_logs_folder"),
  openUrl: (url: string) => call<void>("open_url", { url }),
  openDefaultApps: () => call<void>("open_default_apps"),
  nextPendingApk: () => call<string | null>("next_pending_apk"),
  openMainWindow: () => call<void>("open_main_window"),
};

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return String(error);
}
