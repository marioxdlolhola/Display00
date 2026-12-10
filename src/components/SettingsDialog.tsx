import { useEffect, useState } from "react";
import { forgetMonitor, getSettings, knownMonitors, setAutoConfigure } from "../lib/api";
import type { KnownMonitor, Settings } from "../lib/types";

interface Props {
  onClose: () => void;
}

export function SettingsDialog({ onClose }: Props) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [known, setKnown] = useState<KnownMonitor[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = () => {
    getSettings().then(setSettings).catch((e) => setError(String(e)));
    knownMonitors().then(setKnown).catch((e) => setError(String(e)));
  };
  useEffect(load, []);

  const toggleAuto = async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    try {
      setSettings(await setAutoConfigure(enabled));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const forget = async (id: string) => {
    try {
      await forgetMonitor(id);
      load();
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal settings" onClick={(e) => e.stopPropagation()}>
        <header>
          <h2>Ajustes</h2>
        </header>

        <div className="settings-body">
          {settings && (
            <label className={`toggle ${busy ? "busy" : ""}`}>
              <span className="toggle-text">
                <strong>Configurar los monitores al conectarlos</strong>
                <small>
                  Cada monitor recupera su resolución, refresco y escala, y cada combinación
                  de monitores su disposición. Un monitor nuevo arranca a su máxima
                  resolución y tasa de refresco.
                </small>
              </span>
              <input
                type="checkbox"
                checked={settings.autoConfigure}
                disabled={busy}
                onChange={(e) => toggleAuto(e.target.checked)}
              />
              <span className="toggle-track" />
            </label>
          )}

          <section>
            <h3 className="section-title">Monitores recordados</h3>
            {known.length === 0 && (
              <p className="muted">Todavía no hay ninguno: se irán guardando al conectarlos.</p>
            )}
            <ul className="known">
              {known.map((k) => (
                <li key={k.id}>
                  <span className={`dot ${k.connected ? "on" : ""}`} />
                  <div className="known-text">
                    <strong>{k.id}</strong>
                    <small>
                      {k.conf.width}×{k.conf.height} @ {Math.round(k.conf.refresh)} Hz · escala{" "}
                      {k.conf.scale}
                      {k.conf.vrr ? " · VRR" : ""}
                      {k.position ? ` · posición ${k.position.x}, ${k.position.y}` : ""} ·{" "}
                      {k.profiles} disposición
                      {k.profiles === 1 ? "" : "es"}
                    </small>
                  </div>
                  <button className="ghost" onClick={() => forget(k.id)} title="La próxima vez se tratará como nuevo">
                    Olvidar
                  </button>
                </li>
              ))}
            </ul>
          </section>

          {error && <p className="warn">{error}</p>}
        </div>

        <footer>
          <button className="primary" onClick={onClose}>
            Cerrar
          </button>
        </footer>
      </div>
    </div>
  );
}
