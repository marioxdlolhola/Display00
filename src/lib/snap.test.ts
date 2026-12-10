// Pruebas del imán del lienzo: pnpm test:ui
import { settle, snapMove } from "./snap.ts";
const A = { x: 0, y: 0, w: 1920, h: 1080 };
const eq = (a: unknown, b: unknown, msg: string) => {
  const ok = JSON.stringify(a) === JSON.stringify(b);
  console.log(ok ? "ok  " : "FAIL", msg, ok ? "" : `${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  if (!ok) process.exitCode = 1;
};
// Cerca del borde derecho (a 150 px con umbral 240): se engancha y alinea arriba.
const s = snapMove({ x: 2070, y: 26, w: 1920, h: 1080 }, [A], 240);
eq([s.x, s.y], [1920, 0], "engancha al borde derecho y alinea arriba (y 26 -> 0)");
// Fuera del umbral: no se mueve.
eq([snapMove({ x: 2600, y: 500, w: 1920, h: 1080 }, [A], 240).x], [2600], "fuera del umbral no engancha");
// Suelta y separada: al soltar se pega.
eq(settle({ x: 2600, y: 100, w: 1920, h: 1080 }, [A]), { x: 1920, y: 100 }, "suelta -> se pega a la derecha");
// Encima de otra: se recoloca sin solaparse.
eq(settle({ x: 300, y: 50, w: 1920, h: 1080 }, [A]), { x: 300, y: 1080 }, "solapada -> se aparta al borde más cercano (abajo)");
eq(settle({ x: 1500, y: 50, w: 1920, h: 1080 }, [A]), { x: 1920, y: 50 }, "solapada por la derecha -> a la derecha");
// Ya bien colocada: no se toca.
eq(settle({ x: 1920, y: 300, w: 1920, h: 1080 }, [A]), { x: 1920, y: 300 }, "pegada -> se queda");
// Solo tocando en una esquina: se corrige.
eq(settle({ x: 1920, y: 1080, w: 1920, h: 1080 }, [A]), { x: 1920, y: 0 }, "solo esquina -> alineada con el borde superior");
