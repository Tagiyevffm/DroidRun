import { useCallback, useEffect, useRef, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  DownloadCloud,
  Loader2,
  RefreshCw,
} from "lucide-react";
import type {
  AppRegistry,
  BootstrapStatus,
  Config,
  InstalledApp,
  LaunchResult,
  LaunchStatusEvent,
  LaunchTask,
  RuntimeSnapshot,
  SessionInfo,
  SetupProgress,
} from "./types";
import { api, errorMessage } from "./api";
import { basename } from "./format";
import { TitleBar } from "./components/TitleBar";
import { Sidebar, type Page } from "./components/Sidebar";
import { Toast, type ToastData } from "./components/Toast";
import { LaunchDock } from "./components/LaunchDock";
import { AppDetail } from "./components/AppDetail";
import { SetupView } from "./pages/SetupView";
import { Dashboard } from "./pages/Dashboard";
import { RuntimePage } from "./pages/RuntimePage";
import { LogsPage } from "./pages/LogsPage";
import { DiagnosticsPage } from "./pages/DiagnosticsPage";
import { SettingsPage } from "./pages/SettingsPage";
import logo from "./assets/logo.png";

type Origin = "os" | "manual";

function pathKey(path: string) {
  return `path:${path.toLowerCase()}`;
}

function packageKey(packageName: string) {
  return `pkg:${packageName}`;
}

export default function App() {
  const [boot, setBoot] = useState<BootstrapStatus | null>(null);
  const [config, setConfig] = useState<Config | null>(null);
  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [sessions, setSessions] = useState<SessionInfo[]>([]);
  const [page, setPage] = useState<Page>("library");
  const [progress, setProgress] = useState<SetupProgress | null>(null);
  const [tasks, setTasks] = useState<Record<string, LaunchTask>>({});
  const [waitingApk, setWaitingApk] = useState<string | null>(null);
  const [selectedApp, setSelectedApp] = useState<InstalledApp | null>(null);
  const [toast, setToast] = useState<ToastData | null>(null);
  const [dragActive, setDragActive] = useState(false);
  const [loading, setLoading] = useState(true);
  const [fatal, setFatal] = useState<string | null>(null);
  const toastTimer = useRef<number | null>(null);
  const bootRef = useRef<BootstrapStatus | null>(null);
  const configRef = useRef<Config | null>(null);
  const openRef = useRef<(path: string, origin: Origin) => void>(() => undefined);
  const waitingRef = useRef<string | null>(null);

  useEffect(() => {
    bootRef.current = boot;
  }, [boot]);
  useEffect(() => {
    configRef.current = config;
  }, [config]);
  useEffect(() => {
    waitingRef.current = waitingApk;
  }, [waitingApk]);

  const showToast = useCallback(
    (kind: ToastData["kind"], title: string, message?: string) => {
      if (toastTimer.current) window.clearTimeout(toastTimer.current);
      setToast({ id: Date.now(), kind, title, message });
      toastTimer.current = window.setTimeout(() => setToast(null), 6000);
    },
    [],
  );

  const applyRuntime = useCallback((snapshot: RuntimeSnapshot) => {
    setBoot((current) => (current ? { ...current, runtime: snapshot } : current));
    setSessions(snapshot.sessions);
  }, []);

  const refreshApps = useCallback(async () => {
    try {
      const registry = await api.listApps();
      setApps(registry.apps);
    } catch {
      // The library is refreshed again after every install event.
    }
  }, []);

  const syncBootstrap = useCallback(async () => {
    const value = await api.bootstrap();
    setBoot(value);
    setSessions(value.runtime.sessions);
    return value;
  }, []);

  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const [bootstrap, loadedConfig, registry] = await Promise.all([
          api.bootstrap(),
          api.config(),
          api.listApps(),
        ]);
        if (!active) return;
        setBoot(bootstrap);
        setSessions(bootstrap.runtime.sessions);
        setConfig(loadedConfig);
        setApps(registry.apps);
      } catch (cause) {
        if (active) setFatal(errorMessage(cause));
      } finally {
        if (active) setLoading(false);
      }
    })();
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!boot || !boot.ready) return;
    let active = true;
    const interval = window.setInterval(async () => {
      try {
        const value = await api.bootstrap();
        if (active) {
          setBoot(value);
          setSessions(value.runtime.sessions);
        }
      } catch {
        // Keep the last known good status; the next poll will retry.
      }
    }, 6000);
    return () => {
      active = false;
      window.clearInterval(interval);
    };
  }, [boot?.ready]);

  useEffect(() => {
    const unlisteners: UnlistenFn[] = [];
    let cancelled = false;
    (async () => {
      const attach = async <T,>(event: string, handler: (payload: T) => void) => {
        const unlisten = await listen<T>(event, (message) => handler(message.payload));
        if (cancelled) unlisten();
        else unlisteners.push(unlisten);
      };

      await attach<SetupProgress>("setup://progress", (payload) => {
        setProgress(payload);
        if (payload.done) {
          void syncBootstrap().catch(() => undefined);
        }
      });

      await attach<RuntimeSnapshot>("runtime://snapshot", (payload) => {
        applyRuntime(payload);
      });

      await attach<SessionInfo[]>("sessions://changed", (payload) => {
        setSessions(payload);
        setBoot((current) =>
          current ? { ...current, runtime: { ...current.runtime, sessions: payload } } : current,
        );
      });

      await attach<AppRegistry>("apps://changed", (payload) => {
        setApps(payload.apps);
      });

      await attach<Config>("config://changed", (payload) => {
        setConfig(payload);
      });

      await attach<LaunchStatusEvent>("launch://status", (payload) => {
        const key = payload.path
          ? pathKey(payload.path)
          : payload.packageName
            ? packageKey(payload.packageName)
            : null;
        if (!key) return;
        setTasks((current) => {
          const existing = current[key];
          const next: LaunchTask = existing ?? {
            key,
            path: payload.path,
            packageName: payload.packageName,
            appName:
              payload.appName ??
              (payload.path ? basename(payload.path) : payload.packageName ?? "Android app"),
            stage: payload.stage,
            startedAt: Date.now(),
          };
          return {
            ...current,
            [key]: {
              ...next,
              stage: payload.stage,
              appName: payload.appName ?? next.appName,
              path: payload.path ?? next.path,
              packageName: payload.packageName ?? next.packageName,
            },
          };
        });
      });

      await attach<LaunchResult>("launch://finished", (payload) => {
        const app = payload.app;
        const key = app.apkPath ? pathKey(app.apkPath) : packageKey(app.packageName);
        setApps((current) => {
          const without = current.filter((item) => item.packageName !== app.packageName);
          return [...without, app].sort((a, b) => a.appName.localeCompare(b.appName));
        });
        setSessions((current) => {
          const without = current.filter((item) => item.id !== payload.session.id);
          return [...without, payload.session];
        });
        setBoot((current) =>
          current
            ? {
                ...current,
                runtime: { ...current.runtime, sessions: current.runtime.sessions },
              }
            : current,
        );
        setTasks((current) => {
          const next = { ...current };
          for (const [taskKey, task] of Object.entries(next)) {
            const samePath =
              Boolean(app.apkPath) &&
              Boolean(task.path) &&
              pathKey(task.path!) === pathKey(app.apkPath!);
            const samePackage = task.packageName === app.packageName;
            if (taskKey === key || samePath || samePackage) {
              next[taskKey] = { ...task, stage: "ready", appName: app.appName };
            }
          }
          return next;
        });
        showToast("success", "App window opened", `${app.appName} is ready`);
        window.setTimeout(() => {
          setTasks((current) => {
            const next = { ...current };
            for (const [taskKey, task] of Object.entries(next)) {
              const samePath =
                Boolean(app.apkPath) &&
                Boolean(task.path) &&
                pathKey(task.path!) === pathKey(app.apkPath!);
              const samePackage = task.packageName === app.packageName;
              if (taskKey === key || samePath || samePackage) delete next[taskKey];
            }
            return next;
          });
        }, 2400);
      });

      await attach<{ path?: string; packageName?: string; message: string }>(
        "launch://failed",
        (payload) => {
          const key = payload.path
            ? pathKey(payload.path)
            : payload.packageName
              ? packageKey(payload.packageName)
              : null;
          if (!key) return;
          setTasks((current) => {
            const existing = current[key];
            return {
              ...current,
              [key]: {
                key,
                path: payload.path ?? existing?.path,
                packageName: payload.packageName ?? existing?.packageName,
                appName:
                  existing?.appName ??
                  (payload.path ? basename(payload.path) : payload.packageName ?? "Android app"),
                stage: "failed",
                startedAt: existing?.startedAt ?? Date.now(),
                error: payload.message,
              },
            };
          });
        },
      );
    })().catch((cause: unknown) => {
      setFatal(errorMessage(cause));
    });

    return () => {
      cancelled = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [applyRuntime, showToast, syncBootstrap]);

  useEffect(() => {
    if (!boot) return;
    if (waitingRef.current) return;
    let active = true;
    let polling = false;
    const tick = async () => {
      if (polling || waitingRef.current) return;
      polling = true;
      try {
        const path = await api.nextPendingApk();
        if (active && path) {
          if (bootRef.current?.ready) {
            openRef.current(path, "os");
          } else {
            setWaitingApk(path);
          }
        }
      } catch {
        // Polling is best-effort; the next tick retries.
      } finally {
        polling = false;
      }
    };
    void tick();
    const interval = window.setInterval(() => void tick(), 1400);
    return () => {
      active = false;
      window.clearInterval(interval);
    };
  }, [boot?.ready, boot?.setupRunning, waitingApk]);

  const handleApkPath = useCallback(
    async (path: string, origin: Origin) => {
      if (!path.toLowerCase().endsWith(".apk")) {
        showToast("error", "Not an APK", "DroidRun only accepts Android .apk packages.");
        return;
      }
      if (!bootRef.current?.ready) {
        setWaitingApk(path);
        return;
      }
      const auto = origin === "manual" || (configRef.current?.autoLaunchFromExplorer ?? true);
      const key = pathKey(path);
      setTasks((current) => ({
        ...current,
        [key]: {
          key,
          path,
          appName: basename(path),
          stage: auto ? "queued" : "installing",
          startedAt: Date.now(),
        },
      }));
      try {
        if (!auto) {
          const installed = await api.installApk(path);
          showToast("success", "Added to library", `${installed.appName} is installed. Auto-launch is disabled.`);
          await refreshApps();
          setTasks((current) => {
            const next = { ...current };
            delete next[key];
            return next;
          });
          return;
        }
        await api.openApk(path);
      } catch (cause) {
        const message = errorMessage(cause);
        setTasks((current) => {
          const existing = current[key];
          return {
            ...current,
            [key]: {
              key,
              path,
              appName: existing?.appName ?? basename(path),
              stage: "failed",
              startedAt: existing?.startedAt ?? Date.now(),
              error: message,
            },
          };
        });
        showToast("error", "Could not open APK", message);
      }
    },
    [refreshApps, showToast],
  );

  useEffect(() => {
    openRef.current = (path, origin) => {
      void handleApkPath(path, origin);
    };
  }, [handleApkPath]);

  useEffect(() => {
    if (boot?.ready && waitingApk) {
      const path = waitingApk;
      setWaitingApk(null);
      void handleApkPath(path, "os");
    }
  }, [boot?.ready, waitingApk, handleApkPath]);

  const chooseApk = useCallback(async () => {
    try {
      const chosen = await open({
        multiple: false,
        directory: false,
        title: "Open an Android package",
        filters: [{ name: "Android package", extensions: ["apk"] }],
      });
      if (typeof chosen === "string") void handleApkPath(chosen, "manual");
    } catch (cause) {
      showToast("error", "Could not open file picker", errorMessage(cause));
    }
  }, [handleApkPath, showToast]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "o") {
        event.preventDefault();
        void chooseApk();
      }
      if (event.key === "Escape") setSelectedApp(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [chooseApk]);

  useEffect(() => {
    let unlisten: UnlistenFn | undefined;
    let cancelled = false;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") {
          setDragActive(true);
        } else if (payload.type === "leave") {
          setDragActive(false);
        } else if (payload.type === "drop") {
          setDragActive(false);
          const apk = payload.paths.find((candidate) => candidate.toLowerCase().endsWith(".apk"));
          if (apk) void handleApkPath(apk, "manual");
          else showToast("error", "Not an APK", "Drop an Android .apk package to install it.");
        }
      })
      .then((dispose) => {
        if (cancelled) dispose();
        else unlisten = dispose;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [handleApkPath, showToast]);

  const runSetup = async () => {
    setProgress({
      stage: "starting",
      message: "Preparing Android runtime…",
      percent: 0,
      done: false,
      error: null,
    });
    try {
      const value = await api.runSetup(true);
      setBoot(value);
      setSessions(value.runtime.sessions);
      setProgress({
        stage: "done",
        message: "Runtime ready",
        percent: 100,
        done: true,
        error: null,
      });
      showToast("success", "Android runtime ready", "Open an APK to launch your first app.");
      await refreshApps();
    } catch (cause) {
      const message = errorMessage(cause);
      try {
        await syncBootstrap();
      } catch {
        // The setup message is already shown in the onboarding card.
      }
      showToast("error", "Runtime setup failed", message);
    }
  };

  const refreshSetup = async () => {
    try {
      await syncBootstrap();
    } catch (cause) {
      showToast("error", "Could not read environment status", errorMessage(cause));
    }
  };

  const startRuntime = async () => {
    try {
      const snapshot = await api.startRuntime();
      applyRuntime(snapshot);
      showToast("success", "Android runtime started", "The device is ready for app windows.");
    } catch (cause) {
      showToast("error", "Could not start runtime", errorMessage(cause));
    }
  };

  const stopRuntime = async () => {
    try {
      const snapshot = await api.stopRuntime();
      applyRuntime(snapshot);
      setSessions([]);
      showToast("info", "Android runtime stopped", "Open any app to boot it again.");
    } catch (cause) {
      showToast("error", "Could not stop runtime", errorMessage(cause));
    }
  };

  const restartRuntime = async () => {
    try {
      const snapshot = await api.restartRuntime();
      applyRuntime(snapshot);
      showToast("success", "Android runtime rebooted", "The device is ready.");
    } catch (cause) {
      showToast("error", "Could not reboot runtime", errorMessage(cause));
    }
  };

  const launchInstalled = useCallback(
    async (app: InstalledApp) => {
      if (!bootRef.current?.ready) {
        showToast("info", "Finish setup first", "The Android runtime is not installed yet.");
        return;
      }
      const key = packageKey(app.packageName);
      setTasks((current) => ({
        ...current,
        [key]: {
          key,
          packageName: app.packageName,
          appName: app.appName,
          stage: "queued",
          startedAt: Date.now(),
        },
      }));
      try {
        await api.launchApp(app.packageName);
      } catch (cause) {
        const message = errorMessage(cause);
        setTasks((current) => ({
          ...current,
          [key]: {
            key,
            packageName: app.packageName,
            appName: app.appName,
            stage: "failed",
            startedAt: Date.now(),
            error: message,
          },
        }));
        showToast("error", `Could not open ${app.appName}`, message);
      }
    },
    [showToast],
  );

  const launchPackage = useCallback(
    (packageName: string) => {
      const app = apps.find((candidate) => candidate.packageName === packageName);
      if (app) void launchInstalled(app);
    },
    [apps, launchInstalled],
  );

  const uninstallApp = useCallback(
    async (packageName: string) => {
      try {
        await api.uninstallApp(packageName);
        setApps((current) => current.filter((app) => app.packageName !== packageName));
        showToast("success", "Application uninstalled", "The APK remains on disk.");
      } catch (cause) {
        showToast("error", "Could not uninstall application", errorMessage(cause));
      }
    },
    [showToast],
  );

  const closeSession = async (id: string) => {
    try {
      await api.closeSession(id);
      setSessions((current) => current.filter((session) => session.id !== id));
    } catch (cause) {
      showToast("error", "Could not close app window", errorMessage(cause));
    }
  };

  const focusSession = async (packageName: string) => {
    try {
      await api.focusSession(packageName);
    } catch (cause) {
      showToast("error", "Could not focus window", errorMessage(cause));
    }
  };

  const runtimeLabel = boot?.ready
    ? boot.runtime.status === "running"
      ? `Android 15 · ${boot.runtime.serial ?? "local"}`
      : "Runtime ready on demand"
    : "Setup required";
  const taskList = Object.values(tasks).sort((a, b) => b.startedAt - a.startedAt);

  if (loading) {
    return (
      <div className="app-frame">
        <TitleBar runtimeLabel="Starting DroidRun" runtimeStatus="starting" />
        <div className="boot-screen">
          <img src={logo} alt="" className="boot-screen__logo" />
          <Loader2 size={20} className="spin" />
          <span>Reading local environment…</span>
        </div>
      </div>
    );
  }

  if (fatal || !boot) {
    return (
      <div className="app-frame">
        <TitleBar runtimeLabel="Backend unavailable" runtimeStatus="error" />
        <div className="boot-screen boot-screen--error">
          <AlertTriangle size={28} />
          <h1>DroidRun could not reach its local backend</h1>
          <p>{fatal ?? "The bootstrap status could not be loaded."}</p>
          <button type="button" className="button button--primary" onClick={() => window.location.reload()}>
            <RefreshCw size={14} /> Retry
          </button>
        </div>
      </div>
    );
  }

  if (!boot.ready) {
    return (
      <div className="app-frame">
        <TitleBar runtimeLabel="Setup required" runtimeStatus={boot.runtime.status} />
        <SetupView
          bootstrap={boot}
          progress={progress}
          waitingApk={waitingApk}
          onRun={runSetup}
          onRefresh={refreshSetup}
          onOpenTerms={() => void api.openUrl("https://developer.android.com/studio/terms")}
        />
        <Toast toast={toast} onClose={() => setToast(null)} />
      </div>
    );
  }

  if (!config) {
    return (
      <div className="app-frame">
        <TitleBar runtimeLabel={runtimeLabel} runtimeStatus={boot.runtime.status} />
        <div className="boot-screen">
          <Loader2 size={20} className="spin" />
          <span>Loading preferences…</span>
        </div>
      </div>
    );
  }

  return (
    <div className="app-frame">
      <TitleBar runtimeLabel={runtimeLabel} runtimeStatus={boot.runtime.status} />
      <div className="app-shell">
        <Sidebar
          page={page}
          onNavigate={setPage}
          appCount={apps.length}
          sessions={sessions}
          runtime={boot.runtime}
          bootstrap={boot}
          config={config}
          version="0.1.0"
        />
        <main className="main-scroll" key={page}>
          {page === "library" ? (
            <Dashboard
              apps={apps}
              sessions={sessions}
              runtime={boot.runtime}
              bootstrap={boot}
              onOpenFile={() => void chooseApk()}
              onLaunch={(app) => void launchInstalled(app)}
              onDetails={setSelectedApp}
              onNavigate={(target) => setPage(target)}
              onStartRuntime={() => void startRuntime()}
            />
          ) : null}
          {page === "runtime" ? (
            <RuntimePage
              runtime={boot.runtime}
              bootstrap={boot}
              sessions={sessions}
              onStart={startRuntime}
              onStop={stopRuntime}
              onRestart={restartRuntime}
              onCloseSession={closeSession}
              onFocusSession={focusSession}
              onNavigateLogs={() => setPage("logs")}
            />
          ) : null}
          {page === "logs" ? (
            <LogsPage
              runtimeStatus={boot.runtime.status}
              onStartRuntime={startRuntime}
              onToast={showToast}
            />
          ) : null}
          {page === "diagnostics" ? <DiagnosticsPage onToast={showToast} /> : null}
          {page === "settings" ? (
            <SettingsPage
              config={config}
              bootstrap={boot}
              runtimeRunning={boot.runtime.status === "running"}
              onSaved={(updated) => {
                setConfig(updated);
                void syncBootstrap().catch(() => undefined);
              }}
              onToast={showToast}
            />
          ) : null}
        </main>
      </div>

      <LaunchDock
        tasks={taskList}
        onDismiss={(key) =>
          setTasks((current) => {
            const next = { ...current };
            delete next[key];
            return next;
          })
        }
      />

      {selectedApp ? (
        <AppDetail
          app={selectedApp}
          onClose={() => setSelectedApp(null)}
          onLaunch={launchPackage}
          onUninstall={uninstallApp}
          onToast={showToast}
        />
      ) : null}

      {dragActive ? (
        <div className="drop-overlay">
          <div className="drop-overlay__card">
            <DownloadCloud size={28} />
            <strong>Drop to install and open</strong>
            <span>The APK will be analyzed on this device and launched in a new window.</span>
          </div>
        </div>
      ) : null}

      <Toast toast={toast} onClose={() => setToast(null)} />
    </div>
  );
}
