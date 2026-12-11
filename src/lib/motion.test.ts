import assert from "node:assert/strict";
import { prefersReducedMotion, runWithTransition } from "./motion.ts";

type Doc = { startViewTransition?: (cb: () => void) => unknown };
const counter = () => {
  const c = { n: 0, fn: () => { c.n++; } };
  return c;
};

// sin opciones bajo node: sin document ni matchMedia
assert.equal(prefersReducedMotion(), false);
{
  const u = counter();
  runWithTransition(u.fn);
  assert.equal(u.n, 1);
}

// reduced: update síncrono, sin transición
{
  const u = counter();
  let called = 0;
  const doc: Doc = { startViewTransition: () => { called++; } };
  runWithTransition(u.fn, { reduced: true, doc });
  assert.equal(u.n, 1);
  assert.equal(called, 0);
}

// doc sin startViewTransition
{
  const u = counter();
  runWithTransition(u.fn, { reduced: false, doc: {} });
  assert.equal(u.n, 1);
}

// cb inmediato, this === doc
{
  const u = counter();
  let self: unknown;
  const doc: Doc = {
    startViewTransition(this: unknown, cb: () => void) { self = this; cb(); },
  };
  runWithTransition(u.fn, { reduced: false, doc });
  assert.equal(u.n, 1);
  assert.equal(self, doc);
}

// cb diferido y llamado dos veces: una sola ejecución
{
  const u = counter();
  let stored: (() => void) | undefined;
  const doc: Doc = { startViewTransition: (cb) => { stored = cb; } };
  runWithTransition(u.fn, { reduced: false, doc });
  assert.equal(u.n, 0);
  stored!();
  stored!();
  assert.equal(u.n, 1);
}

// lanza antes de llamar cb: update una vez
{
  const u = counter();
  const doc: Doc = { startViewTransition: () => { throw new Error("boom"); } };
  runWithTransition(u.fn, { reduced: false, doc });
  assert.equal(u.n, 1);
}

// llama cb y luego lanza: no se duplica
{
  const u = counter();
  const doc: Doc = { startViewTransition: (cb) => { cb(); throw new Error("boom"); } };
  runWithTransition(u.fn, { reduced: false, doc });
  assert.equal(u.n, 1);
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
