/** Utilidades de movimiento: respeta `prefers-reduced-motion`. */

export function prefersReducedMotion(): boolean {
  try {
    return typeof globalThis.matchMedia === "function"
      ? globalThis.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;
  } catch {
    return false;
  }
}

type ClassRoot = { classList: { add(c: string): void; remove(c: string): void } };

/** Temporizador pendiente de quitar la clase `theme-fade`. */
let pending: unknown;

/**
 * Ejecuta `update` una sola vez, de forma síncrona. Mientras dura el cambio añade la clase
 * `theme-fade` a la raíz para que CSS funda los colores (sin View Transitions: abortan WebKitGTK).
 */
export function fadeThemeChange(
  update: () => void,
  opts: {
    reduced?: boolean;
    root?: ClassRoot;
    duration?: number;
    schedule?: (fn: () => void, ms: number) => unknown;
    cancel?: (handle: unknown) => void;
  } = {},
): void {
  const root =
    opts.root ?? (globalThis as { document?: { documentElement?: ClassRoot } }).document?.documentElement;
  const reduced = opts.reduced ?? prefersReducedMotion();
  if (reduced || !root) {
    update();
    return;
  }
  const schedule = opts.schedule ?? ((fn, ms) => setTimeout(fn, ms));
  const cancel = opts.cancel ?? ((h) => clearTimeout(h as ReturnType<typeof setTimeout>));
  if (pending !== undefined) cancel(pending);
  pending = undefined;
  root.classList.add("theme-fade");
  try {
    update();
  } finally {
    pending = schedule(() => {
      root.classList.remove("theme-fade");
      pending = undefined;
    }, opts.duration ?? 300);
  }
}
