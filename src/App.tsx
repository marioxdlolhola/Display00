import { useCallback, useEffect, useState } from "react";
import { LayoutCanvas } from "./components/LayoutCanvas";
import { MonitorPanel } from "./components/MonitorPanel";
import { getMonitors, previewConfig } from "./lib/api";
import type { ConfigPreview, Monitor } from "./lib/types";
import "./App.css";

export default function App() {
  const [monitors, setMonitors] = useState<Monitor[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<ConfigPreview | null>(null);
  const [format, setFormat] = useState<"lua" | "conf">("lua");

  const load = useCallback(async () => {
    try {
      const ms = await getMonitors();
      setMonitors(ms);
      setSelected((s) => s ?? ms.find((m) => m.focused)?.id ?? ms[0]?.id ?? null);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const update = (id: number, patch: Partial<Monitor>) =>
    setMonitors((ms) => ms.map((m) => (m.id === id ? { ...m, ...patch } : m)));

  const current = monitors.find((m) => m.id === selected) ?? null;

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <span className="logo">▣</span>
          <h1>Display00</h1>
        </div>
        <div className="actions">
          <button onClick={load}>Recargar</button>
          <button
            className="primary"
            onClick={async () => setPreview(await previewConfig(monitors))}
          >
            Ver configuración
          </button>
        </div>
      </header>

      {error && <div className="error">{error}</div>}

      <main className="content">
        <LayoutCanvas
          monitors={monitors}
          selected={selected}
          onSelect={setSelected}
          onMove={(id, x, y) => update(id, { x, y })}
        />
        {current && (
          <MonitorPanel monitor={current} onChange={(p) => update(current.id, p)} />
        )}
      </main>

      {preview && (
        <div className="modal-backdrop" onClick={() => setPreview(null)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <header>
              <h2>Configuración generada</h2>
              <div className="tabs">
                <button
                  className={format === "lua" ? "active" : ""}
                  onClick={() => setFormat("lua")}
                >
                  monitors.lua
                </button>
                <button
                  className={format === "conf" ? "active" : ""}
                  onClick={() => setFormat("conf")}
                >
                  monitors.conf
                </button>
              </div>
            </header>
            <pre>{preview[format]}</pre>
            <footer>
              <button onClick={() => navigator.clipboard.writeText(preview[format])}>
                Copiar
              </button>
              <button className="primary" onClick={() => setPreview(null)}>
                Cerrar
              </button>
            </footer>
          </div>
        </div>
      )}
    </div>
  );
}
