/** Lógica pura de disposición y escalas (sin dependencias de React). */

export interface Placeable {
  id: number;
  name: string;
  x: number;
  y: number;
  w: number; // tamaño lógico
  h: number;
  disabled: boolean;
  mirror: string | null;
}

const PREFERRED_SCALES = [0.5, 0.75, 1, 1.2, 1.25, 1.5, 1.6, 1.75, 2, 2.25, 2.5, 3, 4];
const TOL = 0.005;

const nearInt = (v: number) => Math.abs(v - Math.round(v)) < TOL * Math.max(1, v / 1000);

/** Hyprland exige que ancho/escala y alto/escala sean (casi) enteros; si no, elige otra escala. */
export function isValidScale(width: number, height: number, scale: number) {
  return scale > 0 && nearInt(width / scale) && nearInt(height / scale);
}

/** Escalas ofrecidas para un modo: solo las válidas (más la actual si no lo es). */
export function validScales(width: number, height: number, current: number): number[] {
  const list = PREFERRED_SCALES.filter((s) => isValidScale(width, height, s));
  if (!list.includes(current)) list.push(current);
  return list.sort((a, b) => a - b);
}

/** Escala válida más cercana a `scale` (para cuando cambia la resolución). */
export function nearestValidScale(width: number, height: number, scale: number) {
  if (isValidScale(width, height, scale)) return scale;
  const list = PREFERRED_SCALES.filter((s) => isValidScale(width, height, s));
  if (list.length === 0) return 1;
  return list.reduce((a, b) => (Math.abs(b - scale) < Math.abs(a - scale) ? b : a));
}

/** Coloca las pantallas activas una junto a otra, alineadas arriba y sin huecos,
 *  respetando el orden horizontal actual. Los espejos y desactivadas no se tocan. */
export function arrange(items: Placeable[]): Map<number, { x: number; y: number }> {
  const out = new Map<number, { x: number; y: number }>();
  const active = items
    .filter((m) => !m.disabled && !m.mirror)
    .sort((a, b) => a.x - b.x || a.y - b.y || a.id - b.id);
  let x = 0;
  for (const m of active) {
    out.set(m.id, { x, y: 0 });
    x += m.w;
  }
  return out;
}

/** Entero seguro a partir de texto de un campo numérico; null si no es válido. */
export function parseCoord(s: string): number | null {
  if (!/^-?\d+$/.test(s.trim())) return null;
  const n = Number(s);
  return Number.isSafeInteger(n) && Math.abs(n) <= 100000 ? n : null;
}

/** Motivo por el que una disposición no debe aplicarse (null si es válida): sin ninguna
 *  pantalla activa o con duplicados a sí misma, a una desactivada o en cadena/círculo
 *  dejaría Hyprland sin imagen. */
export function layoutProblem(ms: { name: string; disabled: boolean; mirror: string | null }[]): string | null {
  if (ms.length === 0) return "No hay pantallas que aplicar";
  if (ms.every((m) => m.disabled)) return "Debe quedar al menos una pantalla activa";
  for (const m of ms) {
    if (m.disabled || !m.mirror) continue;
    const src = ms.find((o) => o.name === m.mirror);
    if (m.mirror === m.name || !src || src.disabled || src.mirror) {
      return `${m.name} no puede duplicar ${m.mirror}: elige otra pantalla activa que no sea un duplicado`;
    }
  }
  return null;
}
