import { useEffect, useMemo, useRef, useState } from "react";
import { logicalSize, type Monitor } from "../lib/types";
import { friendlyName } from "./MonitorPanel";

interface Props {
  monitors: Monitor[];
  selected: number | null;
  onSelect: (id: number) => void;
  onMove: (id: number, x: number, y: number) => void;
}

const SNAP = 40; // distancia (px de layout) para pegar bordes
const PADDING = 48;

export function LayoutCanvas({ monitors, selected, onSelect, onMove }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState({ w: 800, h: 500 });
  const drag = useRef<{ id: number; dx: number; dy: number } | null>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) =>
      setBox({ w: e.contentRect.width, h: e.contentRect.height }),
    );
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Encuadre: calcula escala y desplazamiento para que todo quepa en el lienzo.
  const view = useMemo(() => {
    const rects = monitors.map((m) => ({ m, ...logicalSize(m) }));
    if (rects.length === 0) return { k: 0.1, ox: 0, oy: 0 };
    const minX = Math.min(...rects.map((r) => r.m.x));
    const minY = Math.min(...rects.map((r) => r.m.y));
    const maxX = Math.max(...rects.map((r) => r.m.x + r.w));
    const maxY = Math.max(...rects.map((r) => r.m.y + r.h));
    // margen extra para poder arrastrar
    const spanW = (maxX - minX) * 1.4;
    const spanH = (maxY - minY) * 1.4;
    const k = Math.min((box.w - PADDING * 2) / spanW, (box.h - PADDING * 2) / spanH);
    const ox = (box.w - (maxX - minX) * k) / 2 - minX * k;
    const oy = (box.h - (maxY - minY) * k) / 2 - minY * k;
    return { k, ox, oy };
    // El encuadre solo se recalcula al cambiar el tamaño o el número de monitores,
    // para que la vista no "salte" mientras se arrastra.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [box, monitors.length]);

  const snap = (id: number, x: number, y: number) => {
    const me = monitors.find((m) => m.id === id)!;
    const { w, h } = logicalSize(me);
    let bx = x;
    let by = y;
    let bestX = SNAP;
    let bestY = SNAP;
    for (const o of monitors) {
      if (o.id === id || o.disabled || o.mirror) continue;
      const os = logicalSize(o);
      const xs = [o.x - w, o.x + os.w, o.x, o.x + os.w - w];
      const ys = [o.y - h, o.y + os.h, o.y, o.y + os.h - h];
      for (const cx of xs) if (Math.abs(cx - x) < bestX) { bestX = Math.abs(cx - x); bx = cx; }
      for (const cy of ys) if (Math.abs(cy - y) < bestY) { bestY = Math.abs(cy - y); by = cy; }
    }
    return { x: Math.round(bx), y: Math.round(by) };
  };

  const toLayout = (e: React.PointerEvent) => {
    const r = ref.current!.getBoundingClientRect();
    return {
      x: (e.clientX - r.left - view.ox) / view.k,
      y: (e.clientY - r.top - view.oy) / view.k,
    };
  };

  return (
    <div
      ref={ref}
      className="canvas"
      onPointerMove={(e) => {
        if (!drag.current) return;
        const p = toLayout(e);
        const { id, dx, dy } = drag.current;
        const s = snap(id, p.x - dx, p.y - dy);
        onMove(id, s.x, s.y);
      }}
      onPointerUp={() => (drag.current = null)}
      onPointerLeave={() => (drag.current = null)}
    >
      <div className="canvas-grid" />
      {monitors.length === 0 ? (
        <p className="canvas-empty">No se detecta ninguna pantalla</p>
      ) : (
        <p className="canvas-hint">
          Arrastra las pantallas para colocarlas · los bordes se ajustan solos
        </p>
      )}
      {monitors.map((m) => {
        // Un espejo se dibuja sobre su origen, desplazado, y no se puede arrastrar.
        const source = m.mirror ? monitors.find((o) => o.name === m.mirror) : undefined;
        const base = source ?? m;
        const { w, h } = logicalSize(base);
        const offset = source ? 14 : 0;
        return (
          <div
            key={m.id}
            className={[
              "monitor",
              m.id === selected && "selected",
              m.disabled && "disabled",
              m.focused && "focused",
              source && "mirror",
            ]
              .filter(Boolean)
              .join(" ")}
            style={{
              left: view.ox + base.x * view.k + offset,
              top: view.oy + base.y * view.k + offset,
              width: w * view.k,
              height: h * view.k,
            }}
            onPointerDown={(e) => {
              e.currentTarget.parentElement!.setPointerCapture(e.pointerId);
              onSelect(m.id);
              if (source) return; // los espejos no se arrastran
              const p = toLayout(e);
              drag.current = { id: m.id, dx: p.x - m.x, dy: p.y - m.y };
            }}
          >
            <span className="monitor-name">{friendlyName(m)}</span>
            <span className="monitor-info">
              {m.disabled
                ? "Desactivada"
                : source
                  ? `Duplica ${friendlyName(source)}`
                  : `${m.width}×${m.height} · ${Math.round(m.refreshRate)} Hz`}
            </span>
            <span className="monitor-port">{m.name}</span>
            <span className="monitor-pos">
              {m.x}, {m.y}
            </span>
          </div>
        );
      })}
    </div>
  );
}
