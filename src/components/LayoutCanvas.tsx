import { useEffect, useMemo, useRef, useState } from "react";
import { fitView } from "../lib/keys";
import { type Guide, type Rect, settle, snapMove } from "../lib/snap";
import { isInternal, logicalSize, type Monitor } from "../lib/types";
import { friendlyName } from "./MonitorPanel";

interface Props {
  monitors: Monitor[];
  loaded: boolean;
  fitKey: number;
  onRetry: () => void;
  selected: number | null;
  onSelect: (id: number) => void;
  onMove: (id: number, x: number, y: number) => void;
}

/** Distancia de enganche en píxeles de PANTALLA (independiente del zoom del lienzo). */
const SNAP_PX = 24;
const PADDING = 48;
const ROT = ["", "↻ 90°", "↻ 180°", "↻ 270°"];

export function LayoutCanvas({ monitors, loaded, fitKey, onRetry, selected, onSelect, onMove }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState({ w: 800, h: 500 });
  const drag = useRef<{ id: number; dx: number; dy: number; moved: boolean } | null>(null);
  const [guides, setGuides] = useState<Guide[]>([]);
  const [free, setFree] = useState(false); // Ctrl pulsado durante el arrastre
  // Los deslizamientos se activan tras la primera medida real (el cuadro inicial es provisional).
  const [ready, setReady] = useState(false);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    let raf = 0;
    let first = true;
    const ro = new ResizeObserver(([e]) => {
      setBox({ w: e.contentRect.width, h: e.contentRect.height });
      if (first) {
        first = false;
        raf = requestAnimationFrame(() => setReady(true));
      }
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
      cancelAnimationFrame(raf);
    };
  }, []);

  const sizeSig = monitors
    .map((m) => {
      const { w, h } = logicalSize(m);
      return `${m.id}:${w}x${h}`;
    })
    .join();

  // Encuadre: calcula escala y desplazamiento para que todo quepa en el lienzo.
  const view = useMemo(() => {
    return fitView(
      monitors.map((m) => ({ x: m.x, y: m.y, ...logicalSize(m) })),
      box,
      PADDING,
    );
    // El encuadre solo se recalcula al cambiar el tamaño de la ventana, de las pantallas
    // o `fitKey` (organizar, recargar), para que la vista no "salte" mientras se arrastra.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [box, sizeSig, fitKey]);

  const rectOf = (m: Monitor, x = m.x, y = m.y): Rect => {
    const { w, h } = logicalSize(m);
    return { x, y, w, h };
  };
  // Referencias para el imán: todas las demás pantallas salvo los espejos.
  const othersOf = (id: number) =>
    monitors.filter((o) => o.id !== id && !o.mirror && !o.disabled).map((o) => rectOf(o));

  const endDrag = (ctrl: boolean) => {
    const d = drag.current;
    drag.current = null;
    setGuides([]);
    setFree(false);
    // Un simple clic (sin arrastrar) no debe recolocar la pantalla.
    if (!d || ctrl || !d.moved) return;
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
      className={ready ? "canvas animate" : "canvas"}
      onPointerMove={(e) => {
        if (!drag.current) return;
        const p = toLayout(e);
        const { id, dx, dy } = drag.current;
        drag.current.moved = true;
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
        <div className="canvas-empty">
          <p>
            {loaded
              ? "No se detecta ninguna pantalla. Comprueba que Hyprland está en marcha y vuelve a buscar."
              : "Leyendo pantallas…"}
          </p>
          {loaded && (
            <button onClick={onRetry} style={{ pointerEvents: "auto" }}>
              Volver a buscar
            </button>
          )}
        </div>
      ) : (
        <p className="canvas-hint">
          {free ? (
            <>Movimiento libre: suelta para colocar</>
          ) : (
            <>
              Arrastra las pantallas para colocarlas; se alinean solas. Mantén <kbd>Ctrl</kbd> para
              moverlas libremente y usa las flechas para afinar.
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
              isInternal(m) && "internal",
            ]
              .filter(Boolean)
              .join(" ")}
            style={{
              left: view.ox + base.x * view.k + offset,
              top: view.oy + base.y * view.k + offset,
              width: w * view.k,
              height: h * view.k,
            }}
            tabIndex={0}
            role="button"
            aria-pressed={m.id === selected}
            aria-label={`${friendlyName(m)}, ${m.name}${m.disabled ? ", desactivada" : ""}`}
            onFocus={() => onSelect(m.id)}
            onPointerDown={(e) => {
              e.currentTarget.parentElement!.setPointerCapture(e.pointerId);
              onSelect(m.id);
              if (e.button !== 0 || source || m.disabled) return; // espejos y desactivadas no se arrastran
              const p = toLayout(e);
              drag.current = { id: m.id, dx: p.x - m.x, dy: p.y - m.y, moved: false };
            }}
          >
            <div className="monitor-screen">
              <span className="monitor-port">
                {m.name}
                {m.transform % 4 !== 0 && <i className="monitor-rot">{ROT[m.transform % 4]}</i>}
              </span>
              <span className="monitor-name">{friendlyName(m)}</span>
              <span className="monitor-info">
                {m.disabled ? (
                  <span>Desactivada</span>
                ) : source ? (
                  <span>Duplica {friendlyName(source)}</span>
                ) : (
                  <>
                    <span>
                      {m.width} × {m.height}
                    </span>
                    <span>{Math.round(m.refreshRate)} Hz</span>
                  </>
                )}
              </span>
              <span className="monitor-pos">
                {m.x}, {m.y}
              </span>
            </div>
          </div>
        );
      })}
    </div>
  );
}
