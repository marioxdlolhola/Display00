// Pruebas de la recolocación tras cambiar escala/modo/rotación: pnpm test:ui
import { reflowsLayout, settleMonitor } from "./reflow.ts";
import type { Monitor } from "./types.ts";
const eq = (a: unknown, b: unknown, msg: string) => {
  const ok = JSON.stringify(a) === JSON.stringify(b);
  console.log(ok ? "ok  " : "FAIL", msg, ok ? "" : `${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  if (!ok) process.exitCode = 1;
};
const mon = (id: number, x: number, extra: Partial<Monitor> = {}) =>
  ({ id, name: `M${id}`, x, y: 0, width: 1920, height: 1080, scale: 1, transform: 0, disabled: false, mirror: null, ...extra }) as Monitor;

eq(reflowsLayout({ scale: 1.5 }), true, "la escala recoloca");
eq(reflowsLayout({ transform: 1 }), true, "la rotación recoloca");
eq(reflowsLayout({ disabled: false }), true, "activar recoloca");
eq(reflowsLayout({ mirror: null }), true, "dejar de duplicar recoloca");
eq(reflowsLayout({ x: 5, y: 7 }), false, "mover a mano no recoloca");
eq(reflowsLayout({ disabled: true }), false, "desactivar no recoloca");
eq(reflowsLayout({ refreshRate: 144 }), false, "el refresco no recoloca");

// Izquierda a escala 1.5 (1280 de ancho lógico): quedaría un hueco de 640 px.
let ms = settleMonitor([mon(1, 0, { scale: 1.5 }), mon(2, 1920)], 1);
eq([ms[0].x, ms[0].y], [640, 0], "escala menor: se pega a la vecina, sin hueco");
// Rotada (1080 x 1920 lógicos) junto a otra: no se solapa y sigue en contacto.
ms = settleMonitor([mon(1, 0), mon(2, 1000, { transform: 1 })], 2);
eq([ms[1].x, ms[1].y], [1920, 0], "rotada que invade a la vecina: se aparta");
// Ya bien colocada: la misma lista (sin re-render).
const ok = [mon(1, 0), mon(2, 1920)];
eq(settleMonitor(ok, 2) === ok, true, "bien colocada: no cambia nada");
// Desactivada o duplicada: no se toca.
const off = [mon(1, 0), mon(2, 5000, { disabled: true })];
eq(settleMonitor(off, 2) === off, true, "desactivada: no se mueve");
