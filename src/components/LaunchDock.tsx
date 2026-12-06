import { AlertTriangle, Check, Loader2, X } from "lucide-react";
import type { LaunchTask } from "../types";
import { stageLabel } from "../format";

interface LaunchDockProps {
  tasks: LaunchTask[];
  onDismiss: (key: string) => void;
}

export function LaunchDock({ tasks, onDismiss }: LaunchDockProps) {
  if (!tasks.length) return null;
  return (
    <div className="launch-dock" aria-live="polite">
      <div className="launch-dock__header">
        <span>Launch activity</span>
        <span className="launch-dock__count">{tasks.length}</span>
      </div>
      {tasks.map((task) => {
        const failed = Boolean(task.error) || task.stage === "failed";
        const done = task.stage === "ready" || task.stage === "installed";
        return (
          <div
            key={task.key}
            className={`launch-row${failed ? " launch-row--failed" : ""}`}
          >
            <div className="launch-row__icon">
              {failed ? (
                <AlertTriangle size={15} />
              ) : done ? (
                <Check size={15} />
              ) : (
                <Loader2 size={15} className="spin" />
              )}
            </div>
            <div className="launch-row__body">
              <div className="launch-row__title">{task.appName}</div>
              <div className="launch-row__stage">
                {failed ? task.error ?? "Launch failed" : stageLabel(task.stage)}
              </div>
            </div>
            <button
              type="button"
              className="icon-button"
              onClick={() => onDismiss(task.key)}
              aria-label="Dismiss"
            >
              <X size={13} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
