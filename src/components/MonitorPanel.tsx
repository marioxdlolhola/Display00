import type { ReactNode } from "react";
import { isInternal, type Monitor } from "../lib/types";
import { LidCard } from "./LidCard";

interface Props {
  monitor: Monitor;
  monitors: Monitor[];
  onChange: (patch: Partial<Monitor>) => void;
}

const TRANSFORMS = [
  "Normal",
  "90°",
  "180°",
  "270°",
  "Volteado",
  "Volteado 90°",
  "Volteado 180°",
  "Volteado 270°",
];

const SCALES = [0.5, 0.75, 1, 1.25, 1.5, 1.6, 1.75, 2, 2.5, 3];

interface Mode {
  width: number;
  height: number;
  refreshRate: number;
}

function parseModes(list: string[]): Mode[] {
  return list.flatMap((s) => {
    const m = s.match(/^(\d+)x(\d+)@([\d.]+)Hz$/);
    return m ? [{ width: +m[1], height: +m[2], refreshRate: +m[3] }] : [];
  });
}

const resKey = (w: number, h: number) => `${w}x${h}`;

/** Nombre legible: "AOC 25G3ZM" en vez de "HDMI-A-1". */
export function friendlyName(m: Monitor) {
  if (isInternal(m)) return "Pantalla del portátil";
  const name = [m.make, m.model].filter(Boolean).join(" ").trim();
  return name || m.name;
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="panel-section">
      <h3 className="section-title">{title}</h3>
      {children}
    </section>
  );
}

function Switch({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <label className="toggle">
      <span className="toggle-text">
        <strong>{label}</strong>
        {hint && <small>{hint}</small>}
      </span>
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span className="toggle-track" />
    </label>
  );
}

/** Selector Extender / Duplicar. Solo en pantallas externas: duplicar la del portátil
 *  dejaría el sistema sin una pantalla propia que controlar. */
function DisplayMode({ m, monitors, onChange }: { m: Monitor } & Omit<Props, "monitor">) {
  // Orígenes válidos: otras pantallas activas que no son a su vez un espejo.
  const sources = monitors
    .filter((o) => o.name !== m.name && !o.disabled && !o.mirror)
    .sort((a, b) => Number(isInternal(b)) - Number(isInternal(a)));
  const mirroredBy = monitors.filter((o) => o.mirror === m.name);
  const canMirror = sources.length > 0 && mirroredBy.length === 0;
  const source = monitors.find((o) => o.name === m.mirror);

  return (
    <Section title="Modo de visualización">
      <div className="segmented" role="radiogroup">
        <button
          type="button"
          role="radio"
          aria-checked={!m.mirror}
          className={!m.mirror ? "active" : ""}
          onClick={() => onChange({ mirror: null })}
        >
          Extender
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={!!m.mirror}
          className={m.mirror ? "active" : ""}
          disabled={!canMirror && !m.mirror}
          onClick={() => !m.mirror && onChange({ mirror: sources[0]?.name ?? null })}
        >
          Duplicar
        </button>
      </div>

      {m.mirror ? (
        <div className="field">
          <span>Mostrar lo mismo que</span>
          <select value={m.mirror} onChange={(e) => onChange({ mirror: e.target.value })}>
            {source && !sources.includes(source) && (
              <option value={source.name}>{friendlyName(source)} ({source.name})</option>
            )}
            {sources.map((o) => (
              <option key={o.name} value={o.name}>
                {friendlyName(o)} ({o.name})
              </option>
            ))}
          </select>
        </div>
      ) : (
        <p className="hint">
          {mirroredBy.length > 0
            ? `No se puede duplicar: ${mirroredBy.map(friendlyName).join(", ")} ya duplica esta pantalla.`
            : sources.length === 0
              ? "No hay otra pantalla activa que duplicar."
              : "Esta pantalla amplía el escritorio. Elige Duplicar para que muestre lo mismo que otra."}
        </p>
      )}
    </Section>
  );
}

export function MonitorPanel({ monitor: m, monitors, onChange }: Props) {
  const modes = parseModes(m.availableModes);
  if (!modes.some((md) => md.width === m.width && md.height === m.height)) {
    modes.unshift({ width: m.width, height: m.height, refreshRate: m.refreshRate });
  }

  // Resoluciones únicas, de mayor a menor.
  const resolutions = [...new Map(modes.map((md) => [resKey(md.width, md.height), md])).values()]
    .sort((a, b) => b.width * b.height - a.width * a.height);

  // Tasas de refresco para la resolución actual, de mayor a menor. Las casi iguales
  // (120 / 119,98 / 119,88) son una sola opción: el núcleo elige la variante "de PC"
  // por HDMI para que no cambie el rango de color.
  const groups = new Map<number, number>();
  for (const md of modes) {
    if (md.width !== m.width || md.height !== m.height) continue;
    const k = Math.round(md.refreshRate);
    groups.set(k, Math.max(groups.get(k) ?? 0, md.refreshRate));
  }
  const currentGroup = Math.round(m.refreshRate);
  if (!groups.has(currentGroup)) groups.set(currentGroup, m.refreshRate);
  const rates = [...groups.entries()].sort((a, b) => b[0] - a[0]);
  const changeResolution = (key: string) => {
    const [w, h] = key.split("x").map(Number);
    // Al cambiar de resolución, la tasa de refresco más alta disponible.
    const best = Math.max(
      ...modes.filter((md) => md.width === w && md.height === h).map((md) => md.refreshRate),
    );
    onChange({ width: w, height: h, refreshRate: best });
  };

  const maxPixels = resolutions[0] ? resolutions[0].width * resolutions[0].height : 0;
  const maxRate = rates[0]?.[0];

  return (
    <aside className="panel">
      <header className="panel-head">
        <div className="panel-title">
          <h2>{friendlyName(m)}</h2>
          <span className={`chip ${m.disabled ? "chip-off" : ""}`}>
            {m.disabled ? "Desactivado" : "Activo"}
          </span>
        </div>
        <p className="muted">
          {m.name}
          {m.serial ? ` · nº de serie ${m.serial}` : ""}
        </p>
      </header>

      <Switch
        label="Usar esta pantalla"
        checked={!m.disabled}
        onChange={(v) => onChange({ disabled: !v })}
      />

      <fieldset className="panel-body" disabled={m.disabled}>
        {!isInternal(m) && <DisplayMode m={m} monitors={monitors} onChange={onChange} />}

        <Section title="Imagen">
          <div className="field">
            <span>Resolución</span>
            <select
              value={resKey(m.width, m.height)}
              onChange={(e) => changeResolution(e.target.value)}
            >
              {resolutions.map((r) => (
                <option key={resKey(r.width, r.height)} value={resKey(r.width, r.height)}>
                  {r.width} × {r.height}
                  {r.width * r.height === maxPixels ? "  (máxima)" : ""}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <span>Frecuencia de actualización</span>
            <select
              value={currentGroup}
              onChange={(e) => {
                const k = +e.target.value;
                // Si ya está en esa frecuencia, no cambiar la variante.
                if (k !== currentGroup) onChange({ refreshRate: groups.get(k)! });
              }}
            >
              {rates.map(([k]) => (
                <option key={k} value={k}>
                  {k} Hz{k === maxRate ? "  (máxima)" : ""}
                </option>
              ))}
            </select>
          </div>
          <div className="row">
            <div className="field">
              <span>Escala</span>
              <select value={m.scale} onChange={(e) => onChange({ scale: +e.target.value })}>
                {(SCALES.includes(m.scale) ? SCALES : [m.scale, ...SCALES]).map((s) => (
                  <option key={s} value={s}>
                    {Math.round(s * 100)} %
                  </option>
                ))}
              </select>
            </div>
            <div className="field">
              <span>Rotación</span>
              <select
                value={m.transform}
                onChange={(e) => onChange({ transform: +e.target.value })}
              >
                {TRANSFORMS.map((t, i) => (
                  <option key={i} value={i}>
                    {t}
                  </option>
                ))}
              </select>
            </div>
          </div>
          <Switch
            label="Frecuencia variable (VRR)"
            hint="Adaptive Sync / FreeSync. Reduce los tirones en juegos y vídeo."
            checked={m.vrr}
            onChange={(v) => onChange({ vrr: v })}
          />
        </Section>

        <Section title="Posición">
          {m.mirror && (
            <p className="hint">
              Al duplicar, la pantalla ocupa la posición de la que copia.
            </p>
          )}
          <fieldset className="row plain" disabled={!!m.mirror}>
            <div className="field">
              <span>X</span>
              <input type="number" value={m.x} onChange={(e) => onChange({ x: +e.target.value })} />
            </div>
            <div className="field">
              <span>Y</span>
              <input type="number" value={m.y} onChange={(e) => onChange({ y: +e.target.value })} />
            </div>
          </fieldset>
          <p className="hint">También puedes arrastrar la pantalla en el lienzo.</p>
        </Section>
      </fieldset>

      {isInternal(m) && <LidCard />}

      <details className="meta-details">
        <summary>Información del monitor</summary>
        <dl className="meta">
          <dt>Conector</dt>
          <dd>{m.name}</dd>
          <dt>Fabricante</dt>
          <dd>{m.make || "—"}</dd>
          <dt>Modelo</dt>
          <dd>{m.model || "—"}</dd>
          <dt>Nº de serie</dt>
          <dd>{m.serial || "—"}</dd>
          <dt>Modos</dt>
          <dd>{m.availableModes.length}</dd>
        </dl>
      </details>
    </aside>
  );
}
