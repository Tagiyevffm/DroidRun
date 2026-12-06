import { Smartphone } from "lucide-react";

interface AppIconProps {
  src?: string | null;
  name: string;
  size?: "sm" | "md" | "lg";
}

export function AppIcon({ src, name, size = "md" }: AppIconProps) {
  return (
    <div className={`app-icon app-icon--${size}`} aria-hidden="true">
      {src ? (
        <img src={src} alt="" draggable={false} />
      ) : (
        <span className="app-icon__fallback">
          <Smartphone size={size === "lg" ? 30 : size === "md" ? 20 : 15} />
        </span>
      )}
      <span className="sr-only">{name}</span>
    </div>
  );
}
