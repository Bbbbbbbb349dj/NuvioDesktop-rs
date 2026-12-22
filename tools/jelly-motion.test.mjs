import test from "node:test";
import assert from "node:assert/strict";
import { JellyMotion, JellySpring, jellyPillRect } from "../apps/desktop/ui/src/lib/jellyMotion.ts";

const run = (motion, seconds) => {
  for (let t = 0; t < seconds; t += 1 / 60) motion.advance(1 / 60);
};

test("TST-01: the pill is one tab wide, inset 4 dp and height - 8 (`jellyPillPath`)", () => {
  const motion = new JellyMotion(1, 4);
  motion.resize(456, 48, 4);
  const rect = jellyPillRect(motion.frame, 4, 456, 48);
  assert.deepEqual(
    { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom, rx: rect.radiusX, ry: rect.radiusY },
    { left: 116, top: 4, right: 228, bottom: 44, rx: 20, ry: 20 },
  );
  const icons = jellyPillRect(new JellyMotion(0, 4).frame, 4, 200, 48);
  assert.deepEqual([icons.left, icons.right - icons.left, icons.bottom - icons.top], [4, 48, 40]);
});

test("TST-01: a selection slides the pill with the 1000/1.0 spring and settles", () => {
  const motion = new JellyMotion(0, 4);
  motion.resize(456, 48, 4);
  motion.select(2);
  motion.advance(1 / 60);
  const early = motion.frame.position;
  assert.ok(early > 0 && early < 2, `moving after one frame (${early})`);
  run(motion, 1.5);
  assert.equal(motion.frame.position, 2);
  assert.equal(motion.running, false);
});

test("TST-01: a held press grows the pill 1.3x, scales the track and shows the glow", () => {
  const motion = new JellyMotion(1, 4);
  motion.resize(456, 48, 4);
  motion.begin(60, 24);
  run(motion, 0.6);
  assert.equal(Math.round(motion.frame.position), 0);
  assert.ok(Math.abs(motion.frame.pillScaleY - 1.3) < 0.02);
  assert.ok(Math.abs(motion.frame.trackScale - 1.025) < 0.002);
  assert.ok(motion.frame.glowOpacity > 0.95);
  assert.equal(motion.finish(), 0);
  run(motion, 1.5);
  assert.equal(motion.frame.pillScaleY, 1);
  assert.equal(motion.frame.glowOpacity, 0);
});

test("JellySpring reaches rest and snaps", () => {
  const spring = new JellySpring(0, 250, 0.6);
  for (let i = 0; i < 200; i += 1) spring.advance(1, 1 / 60);
  assert.equal(spring.value, 1);
});
