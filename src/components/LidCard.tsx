import { useEffect, useState } from "react";
import { lidStatus, setLidMode } from "../lib/api";
import type { LidStatus } from "../lib/types";

/** Tarjeta del modo tapa: solo se muestra en la pantalla interna del portátil. */
export function LidCard() {
  const [status, setStatus] = useState<LidStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const load = () => lidStatus().then(setStatus).catch((e) => setError(String(e)));
    load();
    const t = setInterval(load, 2000); // refleja la tapa y el servicio en vivo
    return () => clearInterval(t);
  }, []);

  if (!status || !status.lid) return null;

  const toggle = async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    try {
      setStatus(await setLidMode(enabled));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const on = status.enabled;

  return (
    <section className="card">
      <div className="card-head">
        <h3>Tapa del portátil</h3>
        <span className={`chip ${status.lid === "closed" ? "chip-warn" : ""}`}>
          {status.lid === "closed" ? "Cerrada" : "Abierta"}
        </span>
      </div>

      <label className={`toggle ${busy ? "busy" : ""}`}>
        <span className="toggle-text">
          <strong>Apagar al cerrar la tapa</strong>
          <small>
            Con un monitor HDMI/DisplayPort conectado, ese pasa a ser el único. Si lo
            apagas con la tapa cerrada, el equipo sigue encendido y todo vuelve al
            encender un monitor o abrir la tapa.
          </small>
        </span>
        <input
          type="checkbox"
          checked={on}
          disabled={busy}
          onChange={(e) => toggle(e.target.checked)}
        />
        <span className="toggle-track" />
      </label>

      {on && (
        <p className={`status ${status.active ? "ok" : "bad"}`}>
          {status.active ? "● Servicio activo" : "● Servicio detenido: revisa journalctl --user -u display00d"}
        </p>
      )}

      {status.conflict && (
        <p className="warn">
          Tu configuración de Hyprland ya tiene binds de tapa (<code>switch:Lid Switch</code>).
          Desactívalos para que no interfieran con Display00.
        </p>
      )}

      {error && <p className="warn">{error}</p>}
    </section>
  );
}
