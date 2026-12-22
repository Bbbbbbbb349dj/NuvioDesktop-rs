import test from "node:test";
import assert from "node:assert/strict";
import {
  linearGradientPoints,
  objectFitRect,
  parseLinearGradient,
  parseObjectPosition,
} from "../apps/desktop/ui/src/lib/posterCapture.ts";

test("capture parses computed object-fit and object-position", () => {
  assert.deepEqual(parseObjectPosition("50% 50%"), { x: 0.5, y: 0.5 });
  assert.deepEqual(parseObjectPosition("left center"), { x: 0, y: 0.5 });
  assert.deepEqual(parseObjectPosition("center 20%"), { x: 0.5, y: 0.2 });
  const cover = objectFitRect(1600, 900, 10, 20, 200, 300, "cover", "50% 50%");
  assert.ok(Math.abs(cover.width - 1600 * (300 / 900)) < 1e-9);
  assert.equal(cover.height, 300);
  assert.ok(Math.abs(cover.x - (10 + (200 - cover.width) / 2)) < 1e-9);
  const contain = objectFitRect(1600, 900, 0, 0, 200, 300, "contain", "center 20%");
  assert.equal(contain.width, 200);
  assert.equal(contain.height, 112.5);
  assert.ok(Math.abs(contain.y - (300 - 112.5) * 0.2) < 1e-9);
});

test("capture parses and lays out computed linear-gradient scrims", () => {
  const spec = parseLinearGradient(
    "linear-gradient(rgba(0, 0, 0, 0) 0%, rgba(0, 0, 0, 0) 58%, rgba(0, 0, 0, 0.75) 100%)",
  );
  assert.equal(spec.angleDeg, 180);
  assert.equal(spec.stops.length, 3);
  assert.deepEqual(spec.stops[1], { position: 0.58, color: "rgba(0, 0, 0, 0)" });
  assert.deepEqual(spec.stops[2], { position: 1, color: "rgba(0, 0, 0, 0.75)" });
  const points = linearGradientPoints(0, 0, 200, 300, 180);
  assert.ok(Math.abs(points.x0 - 100) < 1e-9);
  assert.ok(Math.abs(points.x1 - 100) < 1e-9);
  assert.equal(points.y0, 0);
  assert.equal(points.y1, 300);
  const angled = parseLinearGradient("linear-gradient(90deg, rgb(255, 0, 0) 0%, rgb(0, 0, 255) 100%)");
  assert.equal(angled.angleDeg, 90);
  assert.equal(parseLinearGradient("none"), null);
  assert.equal(parseLinearGradient("url(x.png)"), null);
});
