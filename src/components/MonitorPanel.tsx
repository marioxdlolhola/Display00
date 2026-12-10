import { isInternal, type Monitor } from "../lib/types";
import { LidCard } from "./LidCard";

interface Props {
  monitor: Monitor;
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

function parseMode(mode: string) {
  const m = mode.match(/^(\d+)x(\d+)@([\d.]+)Hz$/);
  if (!m) return null;
  return { width: +m[1], height: +m[2], refreshRate: +m[3] };
}

export function MonitorPanel({ monitor: m, onChange }: Props) {
  const current = `${m.width}x${m.height}@${m.refreshRate.toFixed(2)}Hz`;
  const modes = m.availableModes.includes(current)
    ? m.availableModes
    : [current, ...m.availableModes];

  return (
    <aside className="panel">
      <header>
        <h2>{m.name}</h2>
        <p className="muted">{m.description}</p>
      </header>

      <label className="switch">
        <input
          type="checkbox"
          checked={!m.disabled}
          onChange={(e) => onChange({ disabled: !e.target.checked })}
        />
        <span>Activo</span>
      </label>

      <div className="field">
        <span>Modo</span>
        <select
          value={current}
          onChange={(e) => {
            const p = parseMode(e.target.value);
            if (p) onChange(p);
          }}
        >
          {modes.map((md) => (
            <option key={md}>{md}</option>
          ))}
        </select>
      </div>

      <div className="row">
        <div className="field">
          <span>X</span>
          <input
            type="number"
            value={m.x}
            onChange={(e) => onChange({ x: +e.target.value })}
          />
        </div>
        <div className="field">
          <span>Y</span>
          <input
            type="number"
            value={m.y}
            onChange={(e) => onChange({ y: +e.target.value })}
          />
        </div>
      </div>

      <div className="row">
        <div className="field">
          <span>Escala</span>
          <select value={m.scale} onChange={(e) => onChange({ scale: +e.target.value })}>
            {(SCALES.includes(m.scale) ? SCALES : [m.scale, ...SCALES]).map((s) => (
              <option key={s} value={s}>
                {s}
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

      <label className="switch">
        <input
          type="checkbox"
          checked={m.vrr}
          onChange={(e) => onChange({ vrr: e.target.checked })}
        />
        <span>VRR (Adaptive Sync)</span>
      </label>

      {isInternal(m) && <LidCard />}

      <dl className="meta">
        <dt>Fabricante</dt>
        <dd>{m.make || "—"}</dd>
        <dt>Modelo</dt>
        <dd>{m.model || "—"}</dd>
        <dt>Serie</dt>
        <dd>{m.serial || "—"}</dd>
      </dl>
    </aside>
  );
}
