import { useEffect, useRef, useState } from "react";
import { checkUpdates, forgetMonitor, getSettings, installUpdate, knownMonitors, saveSettings, systemInfo } from "../lib/api";
import { autoExplanation, isManualKind, kindLabel, relativeTime } from "../lib/updates";
import pkg from "../../package.json";
import type { KnownMonitor, SystemInfo, UpdateStatus } from "../lib/types";
import "./dialogs.css";
import { IconAuto, IconMonitor, IconMoon, IconSun } from "./icons";
import { WhatsNew } from "./WhatsNew";
import type { ChangelogEntry } from "../lib/changelog";
import { useDialog } from "../lib/useDialog";
import { THEME_LABEL, type Theme, useTheme } from "../lib/theme";

interface Props {
  onClose: () => void;
  /** Estado de la autoconfiguración (null = aún desconocido) y acciones que abre App. */
  autoOn: boolean | null;
  onRequestAuto: (enable: boolean) => void;
  onRestore: () => void;
  update: UpdateStatus | null;
  onUpdate: (s: UpdateStatus) => void;
  autoUpdate: boolean;
  onAutoUpdate: (v: boolean) => void;
  onToast: (msg: string, kind?: "ok" | "error") => void;
  changelog: ChangelogEntry[];
}

const IconClose = () => (
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
    <path d="M18 6 6 18M6 6l12 12" />
  </svg>
);

/** "AOC 25G3ZM WKRQ9HA002046" → nombre "AOC 25G3ZM" y nº de serie aparte (heurística:
 *  el último bloque es la serie si es largo y alfanumérico). */
function splitId(id: string): { name: string; serial: string | null } {
  const base = id.replace(/ @\S+$/, "");
  const parts = base.split(" ");
  const last = parts[parts.length - 1];
  if (parts.length >= 3 && /^[A-Z0-9]{6,}$/i.test(last) && /\d/.test(last)) {
    return { name: parts.slice(0, -1).join(" "), serial: last };
  }
  return { name: base, serial: null };
}

function MemoryItem({ k, onForget }: { k: KnownMonitor; onForget: () => void }) {
  const [armed, setArmed] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);

  const click = () => {
    if (armed) {
      onForget();
      return;
    }
    setArmed(true);
    timer.current = window.setTimeout(() => setArmed(false), 3000);
  };

  const { name, serial } = splitId(k.id);
  const c = k.conf;

  return (
    <li className={`mem-item ${k.connected ? "" : "offline"}`}>
      <span className="mem-icon">
        <IconMonitor />
      </span>
      <div className="mem-main">
        <div className="mem-title">
          <strong title={k.id}>{name}</strong>
          {serial && <span className="mem-serial">S/N {serial}</span>}
          <span className={`mem-state ${k.connected ? "on" : ""}`}>
            {k.connected ? "Conectado" : "Desconectado"}
          </span>
        </div>
        <div className="mem-chips">
          <span className="mem-chip">
            {c.width}×{c.height}
          </span>
          <span className="mem-chip">{Math.round(c.refresh)} Hz</span>
          {c.scale !== 1 && <span className="mem-chip">Escala {c.scale}</span>}
          {c.vrr && <span className="mem-chip">VRR</span>}
          {k.position && (
            <span className="mem-chip">
              X {k.position.x} · Y {k.position.y}
            </span>
          )}
          <span className="mem-chip">
            {k.profiles} {k.profiles === 1 ? "disposición" : "disposiciones"}
          </span>
        </div>
      </div>
      <button
        className={`mem-forget ${armed ? "armed" : ""}`}
        onClick={click}
        title="La próxima vez que se conecte se tratará como un monitor nuevo"
      >
        {armed ? "¿Seguro?" : "Olvidar"}
      </button>
    </li>
  );
}

function UpdatesSection({ update, onUpdate, autoUpdate, onAutoUpdate, onToast }: Omit<Props, "onClose" | "autoOn" | "onRequestAuto" | "onRestore" | "changelog">) {
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  if (!update) return null;
  const manual = isManualKind(update.kind);
  const pkgKind = update.kind === "deb" || update.kind === "rpm";

  const check = async () => {
    setChecking(true);
    setErr(null);
    try {
      onUpdate(await checkUpdates());
    } catch (e) {
      setErr(String(e));
    } finally {
      setChecking(false);
    }
  };

  const install = async () => {
    setInstalling(true);
    setErr(null);
    try {
      const installed = await installUpdate();
      if (!installed) {
        onToast("Ya tienes la última versión");
        onUpdate({ ...update, available: false });
        return;
      }
      const v = update.latest?.replace(/^v/, "") ?? "";
      onToast(`Actualizado a v${v}. Reinicia Display00 para usar la nueva versión`);
      onUpdate({ ...update, available: false, current: v || update.current });
    } catch (e) {
      setErr(String(e));
    } finally {
      setInstalling(false);
    }
  };

  const toggleAuto = async (v: boolean) => {
    onAutoUpdate(v);
    try {
      const s = await getSettings();
      await saveSettings({ ...s, autoUpdate: v });
    } catch (e) {
      onAutoUpdate(!v);
      setErr(String(e));
    }
  };

  return (
    <section className="dlg-section" id="updates-section">
      <div className="dlg-section-head">
        <h3>Actualizaciones</h3>
        {update.available && <span className="dlg-count">Nueva versión disponible</span>}
      </div>
      <div className="dlg-card">
        <dl className="about-list">
          <dt>Versión actual</dt>
          <dd>v{update.current.replace(/^v/, "")}</dd>
          <dt>Instalación</dt>
          <dd>{kindLabel(update.kind)}</dd>
          <dt>Última versión</dt>
          <dd>
            {update.latest ? `v${update.latest.replace(/^v/, "")}` : "desconocida"}
            {" · "}
            comprobado {relativeTime(update.lastCheck)}
          </dd>
        </dl>
        <label className={`toggle ${manual ? "disabled" : ""}`}>
          <span className="toggle-text">
            <strong>Actualizar automáticamente</strong>
            <small>{autoExplanation(update.kind)}</small>
          </span>
          <input
            type="checkbox"
            checked={manual ? false : autoUpdate}
            disabled={manual}
            onChange={(e) => toggleAuto(e.target.checked)}
          />
          <span className="toggle-track" />
        </label>
        {manual && update.instructions && <pre className="upd-instructions">{update.instructions}</pre>}
        <div className="upd-actions">
          <button onClick={check} disabled={checking || installing} aria-busy={checking}>
            {checking && <span className="spinner" aria-hidden="true" />}
            {checking ? "Buscando…" : "Buscar actualizaciones"}
          </button>
          {update.available && !manual && (
            <button className="primary" onClick={install} disabled={installing || checking} aria-busy={installing}>
              {installing && <span className="spinner" aria-hidden="true" />}
              {installing ? "Instalando…" : "Instalar ahora"}
            </button>
          )}
        </div>
        {update.available && !manual && pkgKind && (
          <small className="upd-note">El sistema te pedirá la contraseña de administrador para instalar.</small>
        )}
        {(err || update.error) && (
          <p className="dlg-error" role="alert">
            {err ?? update.error}
          </p>
        )}
      </div>
    </section>
  );
}

export function SettingsDialog({ onClose, autoOn, onRequestAuto, onRestore, changelog, ...upd }: Props) {
  const [theme, setTheme] = useTheme();
  const [known, setKnown] = useState<KnownMonitor[]>([]);
  const [sys, setSys] = useState<SystemInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showChangelog, setShowChangelog] = useState(false);

  const load = () => {
    systemInfo().then(setSys);
    knownMonitors().then(setKnown).catch((e) => setError(String(e)));
  };
  useEffect(load, []);

  const ref = useDialog<HTMLDivElement>(onClose);

  const forget = async (id: string) => {
    try {
      await forgetMonitor(id);
      load();
    } catch (e) {
      setError(String(e));
    }
  };

  const connected = known.filter((k) => k.connected).length;

  return (
    <div className="dlg-backdrop" onClick={onClose}>
      <div
        ref={ref}
        className="dlg"
        style={{ width: "min(640px, 94vw)" }}
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="dlg-head">
          <div>
            <h2 id="settings-title">Ajustes</h2>
            <p>Comportamiento automático y monitores que Display00 recuerda.</p>
          </div>
          <button className="dlg-close" onClick={onClose} aria-label="Cerrar" title="Cerrar (Esc)">
            <IconClose />
          </button>
        </div>

        <div className="dlg-body">
          <section className="dlg-section">
            <div className="dlg-section-head">
              <h3>Apariencia</h3>
            </div>
            <div className="dlg-card">
              <div className="dlg-row">
                <span className="toggle-text">
                  <strong>Tema</strong>
                  <small>"Sistema" sigue el tema claro u oscuro del escritorio.</small>
                </span>
                <div className="segmented" role="radiogroup" aria-label="Tema">
                  {(["system", "light", "dark"] as Theme[]).map((t) => (
                    <button
                      key={t}
                      type="button"
                      role="radio"
                      aria-checked={theme === t}
                      className={theme === t ? "active" : ""}
                      onClick={() => setTheme(t)}
                    >
                      {t === "light" ? <IconSun /> : t === "dark" ? <IconMoon /> : <IconAuto />}
                      {THEME_LABEL[t]}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          </section>

          <section className="dlg-section">
            <div className="dlg-section-head">
              <h3>Automatización</h3>
            </div>
            <div className="dlg-card">
              <label className="toggle">
                <span className="toggle-text">
                  <strong>Autoconfiguración</strong>
                  <small>
                    Display00 se encarga de las pantallas: desactiva las reglas de monitores
                    anteriores (con copia de seguridad) y configura cada monitor al conectarlo
                    con su resolución, refresco, escala y posición recordados. Un monitor nuevo
                    arranca a su máxima resolución y tasa de refresco.
                  </small>
                </span>
                <input
                  type="checkbox"
                  checked={autoOn ?? false}
                  disabled={autoOn === null}
                  onChange={(e) => onRequestAuto(e.target.checked)}
                />
                <span className="toggle-track" />
              </label>
              <div className="dlg-row">
                <span className="toggle-text">
                  <strong>Restaurar configuración anterior</strong>
                  <small>Reactiva las reglas de monitores que Display00 desactivó.</small>
                </span>
                <button onClick={onRestore}>Restaurar…</button>
              </div>
            </div>
          </section>

          <UpdatesSection {...upd} />

          <section className="dlg-section">
            <div className="dlg-section-head">
              <h3>Monitores recordados</h3>
              {known.length > 0 && (
                <span className="dlg-count">
                  {known.length} en total · {connected} conectado{connected === 1 ? "" : "s"}
                </span>
              )}
            </div>
            {known.length === 0 ? (
              <div className="mem-empty">
                <IconMonitor />
                Todavía no hay ninguno. Se irán guardando al conectarlos o al confirmar cambios.
              </div>
            ) : (
              <ul className="mem-list">
                {known.map((k) => (
                  <MemoryItem key={k.id} k={k} onForget={() => forget(k.id)} />
                ))}
              </ul>
            )}
          </section>

          <section className="dlg-section">
            <div className="dlg-section-head">
              <h3>Acerca de / Sistema</h3>
            </div>
            <div className="dlg-card">
              <dl className="about-list">
                <dt>Display00</dt>
                <dd>
                  v{pkg.version}
                  {" · "}
                  <button className="ghost" onClick={() => setShowChangelog(true)}>Novedades</button>
                </dd>
                {sys && (
                  <>
                    <dt>Hyprland</dt>
                    <dd>{sys.hyprlandVersion || "desconocida"}</dd>
                    <dt>Configuración</dt>
                    <dd>{sys.flavor === "lua" ? "Lua" : "Clásico (hyprland.conf)"}</dd>
                    <dt>Archivo de monitores</dt>
                    <dd className="mono">{sys.include.file}</dd>
                    <dt>Servicio</dt>
                    <dd>
                      {sys.serviceManager === "systemd"
                        ? "systemd"
                        : "Sin systemd: autoarranque XDG"}
                      {" · "}
                      {sys.serviceManaged ? "gestionado por el paquete del sistema" : "no gestionado por el paquete"}
                    </dd>
                  </>
                )}
                <dt>Repositorio</dt>
                <dd className="mono">
                  <a href="https://github.com/marioxdlolhola/Display00" target="_blank" rel="noreferrer">
                    https://github.com/marioxdlolhola/Display00
                  </a>
                </dd>
              </dl>
            </div>
          </section>

          {error && <p className="dlg-error">{error}</p>}
        </div>

        <div className="dlg-foot">
          <span className="dlg-hint">
            Se guarda al momento · <kbd>Esc</kbd> para cerrar
          </span>
          <button className="primary" onClick={onClose}>
            Listo
          </button>
        </div>
      </div>
      {showChangelog && <WhatsNew mode="history" entries={changelog} onClose={() => setShowChangelog(false)} />}
    </div>
  );
}
