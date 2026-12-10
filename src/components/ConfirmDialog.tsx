import { useEffect, useState } from "react";
import "./dialogs.css";

interface Props {
  seconds: number;
  onKeep: () => void;
  onRevert: () => void;
}

/** "¿Mantener estos cambios?" con cuenta atrás. La reversión automática real la hace el
 *  backend (funciona aunque no se vea la pantalla); esta cuenta atrás solo la muestra.
 *  Teclado: Intro mantiene, Esc revierte. */
export function ConfirmDialog({ seconds, onKeep, onRevert }: Props) {
  const [left, setLeft] = useState(seconds);

  useEffect(() => {
    const t = setInterval(() => setLeft((l) => Math.max(0, l - 1)), 1000);
    return () => clearInterval(t);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onRevert();
      if (e.key === "Enter") onKeep();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onKeep, onRevert]);

  return (
    <div className="dlg-backdrop" role="alertdialog" aria-modal="true" aria-labelledby="cfm-title">
      <div className="dlg cfm">
        <div className="cfm-body">
          <div
            className={`cfm-ring ${left <= 5 ? "urgent" : ""}`}
            style={{ "--p": left / seconds } as React.CSSProperties}
            aria-hidden="true"
          >
            <span>{left}</span>
          </div>
          <div>
            <h2 id="cfm-title">¿Mantener esta configuración?</h2>
            <p>
              Si no confirmas, se volverá a la configuración anterior en{" "}
              <strong>{left} s</strong>. Si te has quedado sin imagen, no hagas nada.
            </p>
          </div>
        </div>
        <div className="dlg-foot">
          <span className="dlg-hint">
            <kbd>Intro</kbd> mantener · <kbd>Esc</kbd> revertir
          </span>
          <span className="spacer" />
          <button onClick={onRevert}>Revertir</button>
          <button className="primary" autoFocus onClick={onKeep}>
            Mantener cambios
          </button>
        </div>
      </div>
    </div>
  );
}
