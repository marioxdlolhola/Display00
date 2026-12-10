/** Imán del lienzo: enganche al arrastrar y recolocación al soltar.
 *  Todo en coordenadas de layout (píxeles lógicos de Hyprland). */

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Guide {
  axis: "x" | "y";
  at: number;
}

interface Candidate {
  value: number;
  guide: number;
}

function best(current: number, candidates: Candidate[], threshold: number) {
  let pick: Candidate | null = null;
  let dist = threshold;
  for (const c of candidates) {
    const d = Math.abs(c.value - current);
    if (d <= dist) {
      dist = d;
      pick = c;
    }
  }
  return pick;
}

/** Engancha `me` a bordes, alineaciones y centros de las demás pantallas. */
export function snapMove(me: Rect, others: Rect[], threshold: number) {
  const xs: Candidate[] = [];
  const ys: Candidate[] = [];
  for (const o of others) {
    xs.push(
      { value: o.x - me.w, guide: o.x }, // pegada a la izquierda
      { value: o.x + o.w, guide: o.x + o.w }, // pegada a la derecha
      { value: o.x, guide: o.x }, // bordes izquierdos alineados
      { value: o.x + o.w - me.w, guide: o.x + o.w }, // bordes derechos alineados
      { value: o.x + (o.w - me.w) / 2, guide: o.x + o.w / 2 }, // centrada
    );
    ys.push(
      { value: o.y - me.h, guide: o.y },
      { value: o.y + o.h, guide: o.y + o.h },
      { value: o.y, guide: o.y },
      { value: o.y + o.h - me.h, guide: o.y + o.h },
      { value: o.y + (o.h - me.h) / 2, guide: o.y + o.h / 2 },
    );
  }
  const bx = best(me.x, xs, threshold);
  const by = best(me.y, ys, threshold);
  const guides: Guide[] = [];
  if (bx) guides.push({ axis: "x", at: bx.guide });
  if (by) guides.push({ axis: "y", at: by.guide });
  return {
    x: Math.round(bx ? bx.value : me.x),
    y: Math.round(by ? by.value : me.y),
    guides,
  };
}

const overlaps = (a: Rect, b: Rect) =>
  a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/** ¿Comparten un tramo de borde (no solo una esquina)? */
const touches = (a: Rect, b: Rect) => {
  const vOverlap = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) > 0;
  const hOverlap = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x) > 0;
  return (
    (vOverlap && (a.x + a.w === b.x || b.x + b.w === a.x)) ||
    (hOverlap && (a.y + a.h === b.y || b.y + b.h === a.y))
  );
};

const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), hi);

/** Al soltar: si la pantalla queda suelta o encima de otra, se pega al borde libre más
 *  cercano (moviéndose lo mínimo). Si ya está bien colocada, no se toca. */
export function settle(me: Rect, others: Rect[]): { x: number; y: number } {
  if (others.length === 0) return { x: me.x, y: me.y };
  const ok = (r: Rect) => !others.some((o) => overlaps(r, o));
  if (ok(me) && others.some((o) => touches(me, o))) return { x: me.x, y: me.y };

  const candidates: Rect[] = [];
  for (const o of others) {
    // Mantener la posición en el otro eje si ya hay contacto; si no, alinear con el
    // borde más cercano (en vez de dejar 1 px de contacto).
    const align = (v: number, lo: number, len: number, mine: number) => {
      if (clamp(v, lo - mine + 1, lo + len - 1) === v) return v;
      const a = lo;
      const b = lo + len - mine;
      return Math.abs(a - v) <= Math.abs(b - v) ? a : b;
    };
    const y = align(me.y, o.y, o.h, me.h);
    const x = align(me.x, o.x, o.w, me.w);
    candidates.push(
      { ...me, x: o.x + o.w, y }, // a la derecha
      { ...me, x: o.x - me.w, y }, // a la izquierda
      { ...me, x, y: o.y - me.h }, // encima
      { ...me, x, y: o.y + o.h }, // debajo
      { ...me, x: o.x + o.w, y: o.y }, // a la derecha, alineada arriba
      { ...me, x: o.x - me.w, y: o.y }, // a la izquierda, alineada arriba
    );
  }
  const valid = candidates.filter(ok);
  if (valid.length === 0) return { x: me.x, y: me.y };
  const dist = (r: Rect) => Math.hypot(r.x - me.x, r.y - me.y);
  valid.sort((a, b) => dist(a) - dist(b));
  return { x: Math.round(valid[0].x), y: Math.round(valid[0].y) };
}
