import { useEffect, useState } from "react";

interface Props {
  seconds: number;
  onKeep: () => void;
  onRevert: () => void;
}

/** "¿Mantener estos cambios?" con cuenta atrás. La reversión automática real la hace el
 *  backend; esta cuenta atrás solo la muestra. */
export function ConfirmDialog({ seconds, onKeep, onRevert }: Props) {
  const [left, setLeft] = useState(seconds);

  useEffect(() => {
    const t = setInterval(() => setLeft((l) => Math.max(0, l - 1)), 1000);
    return () => clearInterval(t);
  }, []);

  return (
    <div className="modal-backdrop">
      <div className="modal confirm">
        <div className="confirm-body">
          <div className="countdown" style={{ "--p": left / seconds } as React.CSSProperties}>
            <span>{left}</span>
          </div>
          <div>
            <h2>¿Mantener estos cambios?</h2>
            <p className="muted">
              Si no confirmas, se restaurará la configuración anterior en {left} s.
            </p>
          </div>
        </div>
        <footer>
          <button onClick={onRevert}>Revertir</button>
          <button className="primary" autoFocus onClick={onKeep}>
            Mantener cambios
          </button>
        </footer>
      </div>
    </div>
  );
}
