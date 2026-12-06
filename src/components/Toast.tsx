import { AlertTriangle, CheckCircle2, Info, X } from "lucide-react";

export interface ToastData {
  id: number;
  kind: "success" | "error" | "info";
  title: string;
  message?: string;
}

interface ToastProps {
  toast: ToastData | null;
  onClose: () => void;
}

export function Toast({ toast, onClose }: ToastProps) {
  if (!toast) return null;
  const Icon =
    toast.kind === "success" ? CheckCircle2 : toast.kind === "error" ? AlertTriangle : Info;
  return (
    <div className={`toast toast--${toast.kind}`} role="status">
      <Icon size={18} className="toast__icon" />
      <div className="toast__copy">
        <div className="toast__title">{toast.title}</div>
        {toast.message ? <div className="toast__message">{toast.message}</div> : null}
      </div>
      <button type="button" className="icon-button" onClick={onClose} aria-label="Dismiss">
        <X size={14} />
      </button>
    </div>
  );
}
