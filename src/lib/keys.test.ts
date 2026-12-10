import assert from "node:assert/strict";
import { confirmKeyAction, fitView } from "./keys.ts";

assert.equal(confirmKeyAction("Enter", "DIV", false), "keep");
assert.equal(confirmKeyAction("Enter", "BUTTON", false), null);
assert.equal(confirmKeyAction("Enter", "DIV", true), null);
assert.equal(confirmKeyAction("Escape", "BUTTON", false), "revert");
assert.equal(confirmKeyAction("Escape", "BODY", true), null);
assert.equal(confirmKeyAction("a", "BODY", false), null);

const ok = (v: { k: number; ox: number; oy: number }) =>
  assert.ok(Number.isFinite(v.k) && v.k > 0 && Number.isFinite(v.ox) && Number.isFinite(v.oy));
ok(fitView([], { w: 800, h: 500 }, 48));
ok(fitView([{ x: 0, y: 0, w: 0, h: 0 }], { w: 800, h: 500 }, 48)); // sin tamaño
ok(fitView([{ x: 0, y: 0, w: 1920, h: 1080 }], { w: 0, h: 0 }, 48)); // lienzo sin medir
ok(fitView([{ x: -1920, y: -200, w: 1920, h: 1080 }, { x: 0, y: 0, w: 1280, h: 720 }], { w: 800, h: 500 }, 48));
const v = fitView([{ x: 0, y: 0, w: 1000, h: 500 }], { w: 800, h: 500 }, 48);
assert.ok(Math.abs(v.ox + 0 * v.k - (800 - 1000 * v.k) / 2) < 1e-9); // centrado
console.log("keys.test ok");
