export type RuntimeStatus =
  | "missing"
  | "stopped"
  | "starting"
  | "booting"
  | "running"
  | "stopping"
  | "error";

export interface PermissionInfo {
  name: string;
  label: string;
  dangerous: boolean;
  description: string;
}

export interface CompatibilityReport {
  status: "compatible" | "warning" | "unsupported";
  reasons: string[];
  deviceAbis: string[];
  supportedAbi: boolean;
  minSdkOk: boolean;
}

export interface SignatureInfo {
  v1: boolean;
  v2: boolean;
  v3: boolean;
  signers: string[];
  status: string;
}

export interface ApkInfo {
  path: string;
  fileName: string;
  appName: string;
  packageName: string;
  versionName: string;
  versionCode: number;
  minSdk: number;
  targetSdk: number;
  compileSdk: number;
  sizeBytes: number;
  nativeAbis: string[];
  permissions: PermissionInfo[];
  mainActivity: string | null;
  iconDataUrl: string | null;
  signature: SignatureInfo;
  compatibility: CompatibilityReport;
  warnings: string[];
  analyzedAt: string;
}

export interface InstalledApp {
  packageName: string;
  appName: string;
  versionName: string;
  versionCode: number;
  iconDataUrl: string | null;
  apkPath: string | null;
  permissions: PermissionInfo[];
  lastLaunchedAt: string | null;
  installedAt: string;
  abis: string[];
}

export interface AppRegistry {
  apps: InstalledApp[];
}

export interface SessionInfo {
  id: string;
  packageName: string;
  appName: string;
  pid: number;
  mode: "virtual" | "primary";
  title: string;
  startedAt: string;
}

export interface RuntimeStats {
  hostTotalMemory: number;
  hostFreeMemory: number;
  runtimeMemory: number;
  runtimeCpuPercent: number;
  sessionCount: number;
}

export interface RuntimeSnapshot {
  status: RuntimeStatus;
  serial: string | null;
  avdName: string;
  androidVersion: string | null;
  apiLevel: number | null;
  pid: number | null;
  startedAt: string | null;
  bootMs: number | null;
  error: string | null;
  stats: RuntimeStats;
  sessions: SessionInfo[];
  idleStopsAt: string | null;
  displayMode: "virtual" | "primary" | null;
}

export interface SetupPaths {
  sdk: string | null;
  adb: string | null;
  emulator: string | null;
  scrcpy: string | null;
  java: string | null;
  avd: string | null;
}

export interface SetupComponents {
  java: boolean;
  adb: boolean;
  emulator: boolean;
  systemImage: boolean;
  avd: boolean;
  scrcpy: boolean;
  sdkmanager: boolean;
  whpx: boolean;
  paths: SetupPaths;
}

export interface BootstrapStatus {
  ready: boolean;
  components: SetupComponents;
  missing: string[];
  runtime: RuntimeSnapshot;
  setupRunning: boolean;
  setupMessage: string | null;
}

export interface SetupProgress {
  stage: string;
  message: string;
  percent: number;
  done: boolean;
  error: string | null;
}

export interface Config {
  sdkPath: string | null;
  scrcpyPath: string | null;
  avdName: string;
  ramMb: number;
  cpuCores: number;
  gpuMode: "auto" | "host" | "swiftshader";
  displayWidth: number;
  displayHeight: number;
  displayDpi: number;
  maxSessions: number;
  idleStopMinutes: number;
  networkIsolation: boolean;
  allowSingleDisplayFallback: boolean;
  autoLaunchFromExplorer: boolean;
  telemetry: boolean;
  logLevel: string;
}

export interface LaunchResult {
  app: InstalledApp;
  session: SessionInfo;
}

export interface LogEntry {
  raw: string;
  timestamp: string | null;
  pid: number | null;
  level: string;
  tag: string;
  message: string;
  package: string | null;
}

export interface CrashRecord {
  package: string | null;
  timestamp: string;
  exception: string;
  stack: string[];
}

export interface LogsResponse {
  entries: LogEntry[];
  crashes: CrashRecord[];
}

export interface ErrorRecord {
  id: string;
  at: string;
  source: string;
  message: string;
  details: string | null;
}

export interface DiagnosticReport {
  generatedAt: string;
  appVersion: string;
  os: string;
  config: Config;
  bootstrap: BootstrapStatus;
  installedApps: InstalledApp[];
  errors: ErrorRecord[];
  notes: string[];
}

export interface LaunchStatusEvent {
  stage: string;
  path?: string;
  appName?: string;
  packageName?: string;
}

export interface LaunchTask {
  key: string;
  path?: string;
  packageName?: string;
  appName: string;
  stage: string;
  startedAt: number;
  error?: string;
}
