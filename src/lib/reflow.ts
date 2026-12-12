/** Recolocación tras cambiar el tamaño de una pantalla (escala, modo, rotación) o al
 *  volver a activarla: sin esto quedaría un hueco por el que no pasa el cursor, o
 *  encima de su vecina. */
import { settle } from "./snap.ts";
import { logicalSize, type Monitor } from "./types.ts";

/** ¿Cambia este parche el tamaño o la presencia de la pantalla en el lienzo? Mover a mano
 *  (x/y) no cuenta: las coordenadas escritas se respetan. */
export function reflowsLayout(patch: Partial<Monitor>): boolean {
  return (
    "width" in patch ||
    "height" in patch ||
    "scale" in patch ||
    "transform" in patch ||
    patch.disabled === false ||
    patch.mirror === null
  );
}

/** Pega la pantalla `id` a las demás si quedó suelta o solapada (moviéndola lo mínimo). */
export function settleMonitor(ms: Monitor[], id: number): Monitor[] {
  const t = ms.find((m) => m.id === id);
  if (!t || t.disabled || t.mirror) return ms;
  const others = ms
    .filter((o) => o.id !== id && !o.mirror && !o.disabled)
    .map((o) => ({ x: o.x, y: o.y, ...logicalSize(o) }));
  const p = settle({ x: t.x, y: t.y, ...logicalSize(t) }, others);
  if (p.x === t.x && p.y === t.y) return ms;
  return ms.map((m) => (m.id === id ? { ...m, ...p } : m));
}
