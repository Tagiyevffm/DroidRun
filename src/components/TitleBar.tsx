import { Minus, Square, X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";

interface TitleBarProps {
  runtimeLabel: string;
  runtimeStatus: string;
}

export function TitleBar({ runtimeLabel, runtimeStatus }: TitleBarProps) {
  const windowHandle = getCurrentWindow();

  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar__brand" data-tauri-drag-region>
        <span className="titlebar__mark" aria-hidden="true">
          <span className="titlebar__mark-dot" />
        </span>
        <span className="titlebar__name">DroidRun</span>
        <span className="titlebar__divider">/</span>
        <span className="titlebar__section">Desktop Android</span>
      </div>
      <div className="titlebar__center" data-tauri-drag-region>
        <span className={`status-dot status-dot--${runtimeStatus}`} />
        <span>{runtimeLabel}</span>
      </div>
      <div className="titlebar__controls">
        <button
          type="button"
          className="window-control"
          aria-label="Minimize"
          onClick={() => void windowHandle.minimize()}
        >
          <Minus size={14} strokeWidth={1.7} />
        </button>
        <button
          type="button"
          className="window-control"
          aria-label="Maximize or restore"
          onClick={() => void windowHandle.toggleMaximize()}
        >
          <Square size={11} strokeWidth={1.7} />
        </button>
        <button
          type="button"
          className="window-control window-control--close"
          aria-label="Close DroidRun"
          onClick={() => void windowHandle.close()}
        >
          <X size={15} strokeWidth={1.7} />
        </button>
      </div>
    </header>
  );
}
