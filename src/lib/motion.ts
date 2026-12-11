/** Utilidades de movimiento: respeta `prefers-reduced-motion` y usa View Transitions si existen. */

type TransitionDoc = { startViewTransition?: (cb: () => void) => unknown };

export function prefersReducedMotion(): boolean {
  try {
    return typeof globalThis.matchMedia === "function"
      ? globalThis.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;
  } catch {
    return false;
  }
}

/** Ejecuta `update` exactamente una vez; con fundido entre estados cuando el motor lo soporta. */
export function runWithTransition(
  update: () => void,
  opts: { reduced?: boolean; doc?: TransitionDoc } = {},
): void {
  const doc = "doc" in opts ? opts.doc : (globalThis as { document?: TransitionDoc }).document;
  const reduced = opts.reduced ?? prefersReducedMotion();
  if (reduced || !doc || typeof doc.startViewTransition !== "function") {
    update();
    return;
  }
  let ran = false;
  const once = () => {
    if (ran) return;
    ran = true;
    update();
  };
  try {
    doc.startViewTransition(once);
  } catch {
    once();
  }
}
