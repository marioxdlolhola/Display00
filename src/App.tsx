import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { LayoutCanvas } from "./components/LayoutCanvas";
import { friendlyName, MonitorPanel } from "./components/MonitorPanel";
import {
  IconAuto,
  IconCode,
  IconLaptop,
  IconMonitor,
  IconMoon,
  IconRefresh,
  IconSettings,
  IconSun,
} from "./components/icons";
import { THEME_LABEL, type Theme, useTheme } from "./lib/theme";
import { SettingsDialog } from "./components/SettingsDialog";
import {
  applyMonitors,
  confirmApply,
  getMonitors,
  previewConfig,
  revertApply,
} from "./lib/api";
import { isInternal, type ConfigPreview, type Monitor } from "./lib/types";
import "./App.css";

/** Campos que el usuario puede editar (para saber si hay cambios). */
const editable = (m: Monitor) =>
  [m.width, m.height, m.refreshRate, m.x, m.y, m.scale, m.transform, m.disabled, m.vrr, m.mirror].join();

const pickEditable = ({ width, height, refreshRate, x, y, scale, transform, disabled, vrr, mirror }: Monitor) =>
  ({ width, height, refreshRate, x, y, scale, transform, disabled, vrr, mirror });

/** Incorpora el estado real de Hyprland sin perder lo que el usuario está editando:
 *  los monitores modificados (y no aplicados) conservan los valores del usuario. */
function merge(current: Monitor[], original: Monitor[], next: Monitor[]): Monitor[] {
  return next.map((n) => {
    const c = current.find((m) => m.name === n.name);
    const o = original.find((m) => m.name === n.name);
    return c && o && editable(c) !== editable(o) ? { ...n, ...pickEditable(c) } : n;
  });
}

const NEXT_THEME: Record<Theme, Theme> = { system: "light", light: "dark", dark: "system" };

export default function App() {
  const [theme, setTheme] = useTheme();
  const [monitors, setMonitors] = useState<Monitor[]>([]);
  const [original, setOriginal] = useState<Monitor[]>([]);
  const originalRef = useRef<Monitor[]>([]);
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
      originalRef.current = ms;
      setSelected((s) => s ?? ms.find((m) => m.focused)?.id ?? ms[0]?.id ?? null);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  // Tiempo real: el backend avisa cuando cambia algo en Hyprland.
  useEffect(() => {
    const un = listen<Monitor[]>("monitors-changed", (e) => {
      const next = e.payload;
      // Capturar el estado anterior ANTES: el actualizador de setMonitors se ejecuta más
      // tarde, cuando originalRef ya apunta a `next`.
      const prev = originalRef.current;
      setMonitors((cur) => merge(cur, prev, next));
      setOriginal(next);
      originalRef.current = next;
      setSelected((s) =>
        next.some((m) => m.id === s) ? s : (next.find((m) => m.focused)?.id ?? next[0]?.id ?? null),
      );
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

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
    setMonitors((ms) => {
      const target = ms.find((m) => m.id === id);
      return ms.map((m) => {
        if (m.id === id) return { ...m, ...patch };
        // Si se desactiva una pantalla, las que la duplicaban vuelven a extender.
        if (patch.disabled && target && m.mirror === target.name) return { ...m, mirror: null };
        return m;
      });
    });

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
          <img className="logo" src="/logo.svg" alt="" draggable={false} />
          <h1>Display00</h1>
        </div>

        <nav className="monitor-tabs" aria-label="Pantallas">
          {monitors.map((m) => (
            <button
              key={m.id}
              className={`tab ${m.id === selected ? "active" : ""} ${m.disabled ? "off" : ""}`}
              onClick={() => setSelected(m.id)}
              title={m.description}
            >
              {isInternal(m) ? <IconLaptop /> : <IconMonitor />}
              <span>{friendlyName(m)}</span>
            </button>
          ))}
        </nav>

        <div className="actions">
          <button
            className="icon"
            onClick={async () => setPreview(await previewConfig(monitors))}
            title="Ver la configuración generada"
          >
            <IconCode />
          </button>
          <button className="icon" onClick={load} title="Volver a leer las pantallas">
            <IconRefresh />
          </button>
          <span className="sep" />
          <button
            className="icon"
            onClick={() => setTheme(NEXT_THEME[theme])}
            title={`Tema: ${THEME_LABEL[theme]} (cambiar a ${THEME_LABEL[NEXT_THEME[theme]]})`}
          >
            {theme === "light" ? <IconSun /> : theme === "dark" ? <IconMoon /> : <IconAuto />}
          </button>
          <button className="icon" onClick={() => setShowSettings(true)} title="Ajustes">
            <IconSettings />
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
          <MonitorPanel
            monitor={current}
            monitors={monitors}
            onChange={(p) => update(current.id, p)}
          />
        )}
      </main>

      {(dirty || busy) && (
        <div className="action-bar">
          <span>Tienes cambios sin aplicar</span>
          <button onClick={() => setMonitors(original)} disabled={busy}>
            Descartar
          </button>
          <button className="primary" disabled={busy} onClick={apply}>
            {busy ? "Aplicando…" : "Aplicar cambios"}
          </button>
        </div>
      )}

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
