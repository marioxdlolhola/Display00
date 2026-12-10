import { IconMonitor } from "./icons";
import "./dialogs.css";

export function NoHyprland({ onRetry, busy }: { onRetry: () => void; busy: boolean }) {
  return (
    <div className="nohypr" role="alert">
      <div className="nohypr-card">
        <span className="nohypr-icon" aria-hidden="true">
          <IconMonitor />
        </span>
        <h2>Hyprland no está en ejecución</h2>
        <p>
          Display00 funciona dentro de una sesión de Hyprland, porque es Hyprland quien gestiona
          tus pantallas. Inicia sesión en Hyprland y abre Display00 de nuevo.
        </p>
        <button className="primary" autoFocus onClick={onRetry} disabled={busy}>
          {busy ? "Comprobando…" : "Reintentar"}
        </button>
      </div>
    </div>
  );
}
