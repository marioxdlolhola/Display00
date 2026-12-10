/** Acción del diálogo "¿Mantener esta configuración?" para una tecla.
 *  Intro sobre un botón enfocado lo activa el propio botón (si no, "Revertir" con foco
 *  ejecutaría también "Mantener"); las repeticiones al mantener pulsada se ignoran. */
export function confirmKeyAction(key: string, targetTag: string, repeat: boolean): "keep" | "revert" | null {
  if (repeat) return null;
  if (key === "Escape") return "revert";
  if (key === "Enter" && targetTag !== "BUTTON") return "keep";
  return null;
}

/** Ajuste del encuadre del lienzo: escala y desplazamiento finitos aunque los datos no lo sean
 *  (pantallas sin tamaño aún, lienzo sin medir). */
export function fitView(
  rects: { x: number; y: number; w: number; h: number }[],
  box: { w: number; h: number },
  padding: number,
): { k: number; ox: number; oy: number } {
  const fallback = { k: 0.1, ox: 0, oy: 0 };
  if (rects.length === 0) return fallback;
  const minX = Math.min(...rects.map((r) => r.x));
  const minY = Math.min(...rects.map((r) => r.y));
  const maxX = Math.max(...rects.map((r) => r.x + r.w));
  const maxY = Math.max(...rects.map((r) => r.y + r.h));
  // margen extra para poder arrastrar
  const spanW = (maxX - minX) * 1.4;
  const spanH = (maxY - minY) * 1.4;
  const k = Math.min((box.w - padding * 2) / spanW, (box.h - padding * 2) / spanH);
  if (!Number.isFinite(k) || k <= 0) return fallback;
  return {
    k,
    ox: (box.w - (maxX - minX) * k) / 2 - minX * k,
    oy: (box.h - (maxY - minY) * k) / 2 - minY * k,
  };
}
