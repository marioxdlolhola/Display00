import { useEffect, useMemo, useRef, useState } from "react";
import { type Guide, type Rect, settle, snapMove } from "../lib/snap";
import { logicalSize, type Monitor } from "../lib/types";
import { friendlyName } from "./MonitorPanel";

interface Props {
  monitors: Monitor[];
  selected: number | null;
  onSelect: (id: number) => void;
  onMove: (id: number, x: number, y: number) => void;
}

/** Distancia de enganche en píxeles de PANTALLA (independiente del zoom del lienzo). */
const SNAP_PX = 24;
const PADDING = 48;

export function LayoutCanvas({ monitors, selected, onSelect, onMove }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState({ w: 800, h: 500 });
  const drag = useRef<{ id: number; dx: number; dy: number } | null>(null);
  const [guides, setGuides] = useState<Guide[]>([]);
  const [free, setFree] = useState(false); // Ctrl pulsado durante el arrastre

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

  const rectOf = (m: Monitor, x = m.x, y = m.y): Rect => {
    const { w, h } = logicalSize(m);
    return { x, y, w, h };
  };
  // Referencias para el imán: todas las demás pantallas salvo los espejos.
  const othersOf = (id: number) =>
    monitors.filter((o) => o.id !== id && !o.mirror).map((o) => rectOf(o));

  const endDrag = (ctrl: boolean) => {
    const d = drag.current;
    drag.current = null;
    setGuides([]);
    setFree(false);
    if (!d || ctrl) return;
    const me = monitors.find((m) => m.id === d.id);
    if (!me) return;
    // Al soltar: nunca dejarla suelta ni encima de otra.
    const p = settle(rectOf(me), othersOf(me.id));
    if (p.x !== me.x || p.y !== me.y) onMove(me.id, p.x, p.y);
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
        const me = monitors.find((m) => m.id === id);
        if (!me) return;
        const x = Math.round(p.x - dx);
        const y = Math.round(p.y - dy);
        setFree(e.ctrlKey);
        if (e.ctrlKey) {
          setGuides([]);
          onMove(id, x, y);
          return;
        }
        const s = snapMove(rectOf(me, x, y), othersOf(id), SNAP_PX / view.k);
        setGuides(s.guides);
        onMove(id, s.x, s.y);
      }}
      onPointerUp={(e) => endDrag(e.ctrlKey)}
      onPointerCancel={() => endDrag(true)}
    >
      <div className="canvas-grid" />
      {monitors.length === 0 ? (
        <p className="canvas-empty">No se detecta ninguna pantalla</p>
      ) : (
        <p className="canvas-hint">
          {free ? (
            <>Movimiento libre</>
          ) : (
            <>
              Arrastra para colocar · se enganchan solas · mantén <kbd>Ctrl</kbd> para moverlas
              libremente
            </>
          )}
        </p>
      )}
      {guides.map((g, i) => (
        <div
          key={i}
          className={`guide guide-${g.axis}`}
          style={
            g.axis === "x" ? { left: view.ox + g.at * view.k } : { top: view.oy + g.at * view.k }
          }
        />
      ))}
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
              drag.current?.id === m.id && "dragging",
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
