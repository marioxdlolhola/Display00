import assert from "node:assert/strict";
import { fadeThemeChange, prefersReducedMotion } from "./motion.ts";

const counter = () => {
  const c = { n: 0, fn: () => { c.n++; } };
  return c;
};

// Entorno falso: raíz que registra llamadas en orden y temporizador manual.
const makeEnv = () => {
  const log: string[] = [];
  const root = {
    classList: {
      add: (c: string) => { log.push(`add:${c}`); },
      remove: (c: string) => { log.push(`remove:${c}`); },
    },
  };
  type Timer = { id: number; fn: () => void; ms: number; live: boolean };
  const timers: Timer[] = [];
  const cancelled: unknown[] = [];
  let nextId = 1;
  const schedule = (fn: () => void, ms: number) => {
    const t: Timer = { id: nextId++, fn, ms, live: true };
    timers.push(t);
    return t.id;
  };
  const cancel = (h: unknown) => {
    cancelled.push(h);
    const t = timers.find((x) => x.id === h);
    if (t) t.live = false;
  };
  const fire = (t: Timer) => {
    if (!t.live) return;
    t.live = false;
    t.fn();
  };
  const fireAll = () => timers.forEach(fire);
  return { log, root, timers, cancelled, schedule, cancel, fire, fireAll };
};

// sin opciones bajo node: sin document ni matchMedia
assert.equal(prefersReducedMotion(), false);
{
  const u = counter();
  fadeThemeChange(u.fn);
  assert.equal(u.n, 1);
}

// reduced: update síncrono, sin tocar classList ni programar
{
  const e = makeEnv();
  const u = counter();
  fadeThemeChange(u.fn, { reduced: true, root: e.root, schedule: e.schedule, cancel: e.cancel });
  assert.equal(u.n, 1);
  assert.deepEqual(e.log, []);
  assert.equal(e.timers.length, 0);
  assert.equal(e.cancelled.length, 0);
}

// root dado, reduced:false: add antes de update, schedule con 300 por defecto
{
  const e = makeEnv();
  const order: string[] = [];
  const update = () => { order.push(`update(log=${e.log.join(",")})`); };
  fadeThemeChange(update, { reduced: false, root: e.root, schedule: e.schedule, cancel: e.cancel });
  assert.deepEqual(order, ["update(log=add:theme-fade)"]);
  assert.deepEqual(e.log, ["add:theme-fade"]);
  assert.equal(e.timers.length, 1);
  assert.equal(e.timers[0].ms, 300);
  assert.equal(e.log.filter((x) => x.startsWith("remove")).length, 0);
  e.fireAll();
  assert.deepEqual(e.log, ["add:theme-fade", "remove:theme-fade"]);
  assert.equal(e.cancelled.length, 0);
}

// duración personalizada
{
  const e = makeEnv();
  const u = counter();
  fadeThemeChange(u.fn, { reduced: false, root: e.root, duration: 750, schedule: e.schedule, cancel: e.cancel });
  assert.equal(u.n, 1);
  assert.equal(e.timers.length, 1);
  assert.equal(e.timers[0].ms, 750);
  e.fireAll();
}

// dos llamadas rápidas: la segunda cancela la primera
{
  const e = makeEnv();
  const u = counter();
  const opts = { reduced: false, root: e.root, schedule: e.schedule, cancel: e.cancel };
  fadeThemeChange(u.fn, opts);
  const firstHandle = e.timers[0].id;
  assert.equal(e.cancelled.length, 0);
  fadeThemeChange(u.fn, opts);
  assert.equal(u.n, 2);
  assert.deepEqual(e.cancelled, [firstHandle]);
  assert.equal(e.timers.length, 2);
  e.fireAll(); // el primero está cancelado, solo dispara el segundo
  assert.equal(e.log.filter((x) => x === "remove:theme-fade").length, 1);
  assert.equal(e.log.filter((x) => x === "add:theme-fade").length, 2);
  assert.equal(e.log[e.log.length - 1], "remove:theme-fade");
}

// update lanza: el error se propaga, add llamado, schedule igualmente
{
  const e = makeEnv();
  assert.throws(
    () => fadeThemeChange(() => { throw new Error("boom"); }, {
      reduced: false, root: e.root, schedule: e.schedule, cancel: e.cancel,
    }),
    /boom/,
  );
  assert.deepEqual(e.log, ["add:theme-fade"]);
  assert.equal(e.timers.length, 1);
  e.fireAll();
  assert.deepEqual(e.log, ["add:theme-fade", "remove:theme-fade"]);
}

// tras disparar el temporizador, una nueva llamada no cancela (handle limpio)
{
  const e = makeEnv();
  const u = counter();
  const opts = { reduced: false, root: e.root, schedule: e.schedule, cancel: e.cancel };
  fadeThemeChange(u.fn, opts);
  e.fireAll();
  fadeThemeChange(u.fn, opts);
  assert.equal(u.n, 2);
  assert.equal(e.cancelled.length, 0);
  assert.equal(e.timers.length, 2);
  e.fireAll();
  assert.equal(e.log.filter((x) => x === "remove:theme-fade").length, 2);
}

// matchMedia stub
{
  const g = globalThis as Record<string, unknown>;
  const had = Object.prototype.hasOwnProperty.call(g, "matchMedia");
  const prev = g.matchMedia;
  try {
    g.matchMedia = () => ({ matches: true });
    assert.equal(prefersReducedMotion(), true);
    g.matchMedia = () => ({ matches: false });
    assert.equal(prefersReducedMotion(), false);
    g.matchMedia = () => { throw new Error("nope"); };
    assert.equal(prefersReducedMotion(), false);
  } finally {
    if (had) g.matchMedia = prev; else delete g.matchMedia;
  }
  assert.equal(prefersReducedMotion(), false);
}

console.log("motion.test ok");
