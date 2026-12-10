import { useEffect, useRef } from "react";

const FOCUSABLE =
  'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';

/** Diálogo accesible: atrapa el foco, cierra con Esc (sin propagar a diálogos inferiores)
 *  y devuelve el foco al elemento anterior al cerrar. */
/** Pila de diálogos abiertos: solo el de arriba atiende el teclado. */
const open: symbol[] = [];

export function useDialog<T extends HTMLElement>(onClose: () => void) {
  const ref = useRef<T>(null);
  const close = useRef(onClose);
  close.current = onClose;

  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    const el = ref.current;
    if (el && !el.contains(document.activeElement)) {
      (el.querySelector<HTMLElement>("[autofocus], .primary") ?? el.querySelector<HTMLElement>(FOCUSABLE))?.focus();
    }
    const id = Symbol();
    open.push(id);
    const onKey = (e: KeyboardEvent) => {
      if (open[open.length - 1] !== id) return;
      if (e.key === "Escape") {
        e.stopPropagation();
        e.preventDefault();
        close.current();
      } else if (e.key === "Tab" && el) {
        const items = [...el.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((i) => i.offsetParent !== null);
        if (items.length === 0) return;
        const first = items[0];
        const last = items[items.length - 1];
        if (!el.contains(document.activeElement)) {
          e.preventDefault();
          first.focus();
        } else if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      open.splice(open.indexOf(id), 1);
      window.removeEventListener("keydown", onKey, true);
      prev?.focus?.();
    };
  }, []);

  return ref;
}
