import { useEffect, useRef, useState } from "react";
import { confirmKeyAction } from "../lib/keys";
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

  const done = useRef(false); // una sola decisión, aunque se pulse varias veces
  const decide = useRef({ onKeep, onRevert });
  decide.current = { onKeep, onRevert };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const a = confirmKeyAction(e.key, (e.target as HTMLElement | null)?.tagName ?? "", e.repeat);
      if (!a || done.current) return;
      e.preventDefault();
      done.current = true;
      if (a === "keep") decide.current.onKeep();
      else decide.current.onRevert();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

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
          <button onClick={() => !done.current && ((done.current = true), onRevert())}>Revertir</button>
          <button className="primary" autoFocus onClick={() => !done.current && ((done.current = true), onKeep())}>
            Mantener cambios
          </button>
        </div>
      </div>
    </div>
  );
}
