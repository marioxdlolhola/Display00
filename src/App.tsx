import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { LayoutCanvas } from "./components/LayoutCanvas";
import { MonitorPanel } from "./components/MonitorPanel";
import { SettingsDialog } from "./components/SettingsDialog";
import {
  applyMonitors,
  confirmApply,
  getMonitors,
  previewConfig,
  revertApply,
} from "./lib/api";
import type { ConfigPreview, Monitor } from "./lib/types";
import "./App.css";

/** Campos que el usuario puede editar (para saber si hay cambios). */
const editable = (m: Monitor) =>
  [m.width, m.height, m.refreshRate, m.x, m.y, m.scale, m.transform, m.disabled, m.vrr].join();

export default function App() {
  const [monitors, setMonitors] = useState<Monitor[]>([]);
  const [original, setOriginal] = useState<Monitor[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [preview, setPreview] = useState<ConfigPreview | null>(null);
  const [format, setFormat] = useState<"lua" | "conf">("lua");
  const [pending, setPending] = useState<number | null>(null); // segundos para revertir
  const [busy, setBusy] = useState(false);
  const [showSettings, setShowSettings] = useState(false);

  const load = useCallback(async () => {
    try {
      const ms = await getMonitors();
      setMonitors(ms);
      setOriginal(ms);
      setSelected((s) => s ?? ms.find((m) => m.focused)?.id ?? ms[0]?.id ?? null);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  // El backend revierte solo si no se confirma a tiempo.
  useEffect(() => {
    const un = listen<string | null>("apply-reverted", (e) => {
      setPending(null);
      if (e.payload) setError(`Error al revertir: ${e.payload}`);
      else flash("Cambios revertidos: no se confirmaron a tiempo");
      load();
    });
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 4000);
    return () => clearTimeout(t);
  }, [toast]);

  const flash = (msg: string) => setToast(msg);

  const dirty = useMemo(() => {
    if (monitors.length !== original.length) return false;
    return monitors.some((m, i) => editable(m) !== editable(original[i]));
  }, [monitors, original]);

  const update = (id: number, patch: Partial<Monitor>) =>
    setMonitors((ms) => ms.map((m) => (m.id === id ? { ...m, ...patch } : m)));

  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      const { revertIn } = await applyMonitors(monitors);
      setPending(revertIn);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const keep = async () => {
    setPending(null);
    try {
      const path = await confirmApply();
      flash(`Guardado en ${path}`);
      await load();
    } catch (e) {
      setError(String(e));
    }
  };

  const revert = async () => {
    setPending(null);
    try {
      await revertApply();
      flash("Cambios revertidos");
      await load();
    } catch (e) {
      setError(String(e));
    }
  };

  const current = monitors.find((m) => m.id === selected) ?? null;

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <span className="logo">▣</span>
          <h1>Display00</h1>
          {dirty && <span className="chip chip-warn">Cambios sin aplicar</span>}
        </div>
        <div className="actions">
          <button onClick={() => setShowSettings(true)} title="Ajustes">
            Ajustes
          </button>
          <button onClick={load} title="Volver a leer los monitores de Hyprland">
            Recargar
          </button>
          <button
            onClick={async () => setPreview(await previewConfig(monitors))}
            title="Ver la configuración generada sin aplicarla"
          >
            Ver configuración
          </button>
          {dirty && <button onClick={() => setMonitors(original)}>Descartar</button>}
          <button className="primary" disabled={!dirty || busy} onClick={apply}>
            {busy ? "Aplicando…" : "Aplicar cambios"}
          </button>
        </div>
      </header>

      {error && (
        <div className="error" onClick={() => setError(null)}>
          {error}
        </div>
      )}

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

      {toast && <div className="toast">{toast}</div>}

      {showSettings && <SettingsDialog onClose={() => setShowSettings(false)} />}

      {pending !== null && (
        <ConfirmDialog seconds={pending} onKeep={keep} onRevert={revert} />
      )}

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
