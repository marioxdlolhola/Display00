import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getSettings, lidStatus, systemInfo, saveSettings, setLidMode } from "../lib/api";
import type { LidStatus, Settings } from "../lib/types";

/** Tarjeta del modo tapa: solo se muestra en la pantalla interna del portátil. */
export function LidCard() {
  const [status, setStatus] = useState<LidStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [available, setAvailable] = useState(true);

  useEffect(() => {
    systemInfo().then((i) => i && setAvailable(i.lidAvailable));
  }, []);

  useEffect(() => {
    if (!available) return;
    const load = () => lidStatus().then(setStatus).catch((e) => setError(String(e)));
    load();
    getSettings().then(setSettings).catch((e) => setError(String(e)));
    // La tapa llega al instante por evento; el estado del servicio, cada pocos segundos.
    const un = listen("lid-changed", load);
    const t = setInterval(load, 5000);
    return () => {
      clearInterval(t);
      un.then((f) => f());
    };
  }, [available]);

  if (!available || !status || !status.lid) return null;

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

  const updateSettings = async (patch: Partial<Settings>) => {
    if (!settings) return;
    setSettings({ ...settings, ...patch });
    try {
      // Sobre los ajustes actuales del disco: no pisar p. ej. "actualizar automáticamente",
      // que se cambia en otro sitio mientras esta tarjeta sigue abierta.
      await saveSettings({ ...(await getSettings()), ...patch });
    } catch (e) {
      setError(String(e));
    }
  };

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

      {on && settings && (
        <div className="sub">
          <label className="toggle">
            <span className="toggle-text">
              <strong>Bloquear la sesión</strong>
              <small>Al cerrar la tapa sin monitor externo, o si este se apaga con la tapa cerrada.</small>
            </span>
            <input
              type="checkbox"
              checked={settings.lockOnLidClose}
              onChange={(e) => updateSettings({ lockOnLidClose: e.target.checked })}
            />
            <span className="toggle-track" />
          </label>
          {settings.lockOnLidClose && (
            <div className="field">
              <span>Comando de bloqueo</span>
              <input
                type="text"
                spellCheck={false}
                defaultValue={settings.lockCommand}
                onBlur={(e) => updateSettings({ lockCommand: e.target.value })}
              />
            </div>
          )}
        </div>
      )}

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
