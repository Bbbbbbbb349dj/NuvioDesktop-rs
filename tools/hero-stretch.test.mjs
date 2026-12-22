import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  COMPOSE_WHEEL_ANIMATION_SPEED_PX_PER_MS,
  COMPOSE_WHEEL_ANIMATION_THRESHOLD_PX,
  COMPOSE_WHEEL_AWT_SCROLL_AMOUNT,
  COMPOSE_WHEEL_BOUNDS_DIVISOR,
  COMPOSE_WHEEL_LOW_DELTA_PX,
  COMPOSE_WHEEL_MAX_ANIMATION_DURATION_MS,
  COMPOSE_WHEEL_SCROLL_PROGRESS_TIMEOUT_MS,
  HERO_STRETCH_MAX,
  HERO_STRETCH_DRAG_RESISTANCE,
  HERO_STRETCH_RELEASE_ABSORB,
  HERO_STRETCH_FRAME_TO_VELOCITY,
  HERO_STRETCH_IDLE_SETTLE_MS,
  HERO_STRETCH_WHEEL_STEP,
  HERO_STRETCH_RELEASE_SPRING,
  HERO_STRETCH_BOUNCE_SPRING,
  ComposeWheelAnimation,
  HeroStretchState,
  applyHeroStretch,
  composeWheelDeltaPx,
  composeWheelPixelsPerNotch,
  heroStretchHeight,
  heroStretchResistance,
  heroStretchWheelNotches,
  heroStretchWheelPx,
  heroStretchZoom,
  springStateAt,
} from "../apps/desktop/ui/src/lib/heroStretch.svelte.ts";

function closeTo(actual, expected, epsilon = 1e-9) {
  assert.ok(Math.abs(actual - expected) < epsilon, `expected ${expected}, got ${actual}`);
}

// `HeroStretchOverscroll.kt:36-49`: constants and the two springs.
test("hero_stretch_constants_and_springs_match_upstream", () => {
  assert.equal(HERO_STRETCH_MAX, 200);
  assert.equal(HERO_STRETCH_DRAG_RESISTANCE, 0.55);
  assert.equal(HERO_STRETCH_RELEASE_ABSORB, 0.35);
  assert.equal(HERO_STRETCH_FRAME_TO_VELOCITY, 60);
  assert.equal(HERO_STRETCH_IDLE_SETTLE_MS, 140);
  assert.equal(HERO_STRETCH_WHEEL_STEP, 48);
  assert.deepEqual(HERO_STRETCH_RELEASE_SPRING, { dampingRatio: 1, stiffness: 320 });
  assert.deepEqual(HERO_STRETCH_BOUNCE_SPRING, { dampingRatio: 1, stiffness: 110 });
});

// `HeroStretchState.onPostScroll` + `heroStretchHeight`/`heroStretchZoom`.
test("hero_stretch_resistance_cap_height_and_zoom_match_upstream", () => {
  assert.equal(heroStretchResistance(0), 0.55);
  assert.equal(heroStretchResistance(100), 0.275);
  assert.equal(heroStretchResistance(200), 0);
  assert.equal(heroStretchResistance(500), 0);
  closeTo(applyHeroStretch(0, 100), 55);
  assert.equal(applyHeroStretch(0, 1000), 200);
  assert.equal(applyHeroStretch(200, 100), 200);
  assert.equal(heroStretchHeight(660, 80), 740);
  assert.equal(heroStretchHeight(660, -10), 660);
  assert.equal(heroStretchZoom(0, 900), 1);
  assert.equal(heroStretchZoom(90, 990), 1 + 90 / 990);
  assert.equal(heroStretchZoom(-10, 990), 1);

  // A DOM wheel notch is 100 px (or 3 lines) and maps to the 48 dp Compose wheel step.
  assert.equal(heroStretchWheelPx(-100), 48);
  assert.equal(heroStretchWheelPx(-3, 1), 48);
  assert.equal(heroStretchWheelPx(-1, 2), 48);
  closeTo(heroStretchWheelPx(-10), 4.8);
  assert.equal(heroStretchWheelPx(0), 0);
});

// Compose `SpringSimulation` with mass 1: stiffness k, damping 2 ζ sqrt(k).
// Both upstream springs use `Spring.DampingRatioNoBouncy` (ζ = 1, critical damping).
test("hero_stretch_springs_use_upstream_physics_and_settle_to_zero", () => {
  const release = { dampingRatio: 1, stiffness: 320 };
  const bounce = { dampingRatio: 1, stiffness: 110 };

  assert.deepEqual(springStateAt(100, 0, release, 0), { value: 100, velocity: 0 });
  const omega = Math.sqrt(320);
  const t = 0.1;
  const expected = (100 + omega * 100 * t) * Math.exp(-omega * t);
  assert.ok(Math.abs(springStateAt(100, 0, release, t).value - expected) < 1e-9);

  // Critically damped from rest: monotone decay, no overshoot (zero overshoot is the
  // upstream `DampingRatioNoBouncy` value).
  let previous = 100;
  let maxOvershoot = 0;
  for (let time = 0; time <= 1.5; time += 0.01) {
    const value = springStateAt(100, 0, release, time).value;
    assert.ok(value <= previous + 1e-9, `not monotone at ${time}`);
    assert.ok(value >= -1e-9, `overshoot at ${time}`);
    maxOvershoot = Math.max(maxOvershoot, -value);
    previous = value;
  }
  assert.equal(maxOvershoot, 0);
  assert.ok(Math.abs(springStateAt(100, 0, release, 2).value) < 1e-6);

  // Stiffness 320 settles faster than the softer bounce spring (110).
  assert.ok(
    springStateAt(100, 0, release, 0.2).value < springStateAt(100, 0, bounce, 0.2).value,
  );

  // Initial velocity is exact: a positive velocity raises the first frames, and a strong
  // negative velocity crosses zero before returning (the damped spring's overshoot).
  assert.ok(springStateAt(100, 500, release, 0.02).value > springStateAt(100, 0, release, 0.02).value);
  const crossing = springStateAt(100, -2000, release, 0.5);
  assert.ok(crossing.value < 0, `expected overshoot, got ${crossing.value}`);
  assert.ok(Math.abs(springStateAt(100, -2000, release, 3).value) < 1e-6);
});

function fakeDriver() {
  let time = 0;
  let nextId = 1;
  const frames = new Map();
  const timers = new Map();
  return {
    now: () => time,
    requestFrame(cb) {
      const id = nextId++;
      frames.set(id, cb);
      return id;
    },
    cancelFrame(id) {
      frames.delete(id);
    },
    setTimer(cb, delay) {
      const id = nextId++;
      timers.set(id, { at: time + delay, cb });
      return id;
    },
    clearTimer(id) {
      timers.delete(id);
    },
    advance(ms) {
      const target = time + ms;
      while (time < target) {
        let next = Math.min(target, time + 16);
        for (const timer of timers.values()) {
          if (timer.at > time && timer.at < next) next = timer.at;
        }
        time = next;
        for (const [id, timer] of [...timers]) {
          if (timer.at <= time) {
            timers.delete(id);
            timer.cb();
          }
        }
        const active = [...frames];
        frames.clear();
        for (const [, cb] of active) cb(time);
      }
    },
  };
}

test("hero_stretch_state_wheel_caps_consumes_scroll_down_and_settles_after_idle", () => {
  const driver = fakeDriver();
  let changes = 0;
  const state = new HeroStretchState({
    isAtTop: () => true,
    onChange: () => (changes += 1),
    ...driver,
  });
  assert.equal(state.onWheelAtTop(0), false);
  assert.equal(state.onPreScroll(-20, "user"), 0);

  assert.equal(state.onWheelAtTop(100), true);
  closeTo(state.stretchPx, 55);
  assert.equal(state.onWheelAtTop(10000), true);
  assert.equal(state.stretchPx, 200);

  // Idle settle starts only after 140 ms and springs back to 0 (release spring).
  driver.advance(139);
  assert.equal(state.stretchPx, 200);
  driver.advance(2);
  assert.ok(state.stretchPx < 200);
  driver.advance(1500);
  assert.equal(state.stretchPx, 0);
  assert.ok(changes > 2);

  // Scrolling down consumes the stretch first (`onPreScroll`).
  assert.equal(state.onWheelAtTop(100), true);
  closeTo(state.stretchPx, 55);
  assert.equal(state.onPreScroll(-20, "user"), -20);
  closeTo(state.stretchPx, 35);
  closeTo(state.onPreScroll(-100, "user"), -35);
  assert.equal(state.stretchPx, 0);
  state.dispose();
});

test("hero_stretch_state_ignores_wheel_when_not_at_top", () => {
  const driver = fakeDriver();
  const state = new HeroStretchState({ isAtTop: () => false, ...driver });
  assert.equal(state.onWheelAtTop(48), false);
  assert.equal(state.stretchPx, 0);
  state.dispose();
});

// `HeroStretchOverscroll.kt:88-93`: the non-UserInput onPostScroll branch (SideEffect/fling,
// not wheel in CMP 1.13.0) sets BounceSpring with initial velocity `available.y * 60`, once per
// gesture.
test("hero_stretch_non_user_scroll_impact_uses_bounce_spring_once_per_gesture", () => {
  const driver = fakeDriver();
  const state = new HeroStretchState({ isAtTop: () => true, ...driver });
  assert.equal(state.stretchPx, 0);
  assert.equal(state.onScrollImpact(20), true);
  assert.equal(state.stretchPx, 0);
  let peak = 0;
  for (let elapsed = 0; elapsed < 400; elapsed += 16) {
    driver.advance(16);
    peak = Math.max(peak, state.stretchPx);
  }
  assert.ok(peak > 20, `expected the impact rebound, got ${peak}`);
  assert.ok(state.stretchPx >= -1e-9);
  assert.equal(state.onScrollImpact(20), false);
  driver.advance(3000);
  assert.equal(state.stretchPx, 0);
  assert.equal(state.onScrollImpact(20), false);
  state.resetFlingAbsorbed();
  assert.equal(state.onScrollImpact(20), true);
  state.dispose();
});

// CMP 1.13.0 public source / Gradle jar (`foundation-desktop-1.13.0.jar`):
// - `WindowsWinUIConfig.calculateMouseWheelScroll` (`DesktopScrollable.desktop.kt:77-92`)
//   = totalScrollDelta * (bounds / 20) * -scrollAmount.
// - `PointerEvent.scrollAmount` (`:122-124`) reads AWT `MouseWheelEvent.getScrollAmount()`;
//   OpenJDK Windows defaults scrollUnits to 3 (`awt_Component.cpp`, `SPI_GETWHEELSCROLLLINES`).
// - AWT preciseWheelRotation is 1.0 per notch (`ComposeSceneMediator_desktopKt`).
// - `MouseWheelScrollingLogic.kt:306-311`: threshold 6 dp, speed 1 dp/ms, max duration 100 ms,
//   progress timeout 50 ms; `NonTouchScrollingLogic.isLowScrollingDelta` uses 0.5 px.
// - `MouseWheelScrollingLogic.kt:287-290` (`MouseWheelScrollingLogicImpl.dispatchMouseWheelScroll`)
//   calls `scrollBy(offset, UserInput)`; in the jar `NestedScrollSource$Companion.getWheel`
//   delegates to `getUserInput` (value 1), so `HeroStretchOverscroll.kt:80-87` takes the
//   UserInput snap/resistance branch, not the `flingAbsorbed` bounce branch.
test("compose_wheel_animation_facts_match_cmp_1_13_0", () => {
  assert.equal(COMPOSE_WHEEL_BOUNDS_DIVISOR, 20);
  assert.equal(COMPOSE_WHEEL_AWT_SCROLL_AMOUNT, 3);
  assert.equal(COMPOSE_WHEEL_ANIMATION_THRESHOLD_PX, 6);
  assert.equal(COMPOSE_WHEEL_ANIMATION_SPEED_PX_PER_MS, 1);
  assert.equal(COMPOSE_WHEEL_MAX_ANIMATION_DURATION_MS, 100);
  assert.equal(COMPOSE_WHEEL_SCROLL_PROGRESS_TIMEOUT_MS, 50);
  assert.equal(COMPOSE_WHEEL_LOW_DELTA_PX, 0.5);

  assert.equal(heroStretchWheelNotches(-100, 0), 1);
  assert.equal(heroStretchWheelNotches(-3, 1), 1);
  assert.equal(heroStretchWheelNotches(-1, 2), 1);
  // 900 px viewport: 900 / 20 * 3 = 135 px per notch.
  assert.equal(composeWheelPixelsPerNotch(900), 135);
  assert.equal(composeWheelPixelsPerNotch(800), 120);
  assert.equal(composeWheelDeltaPx(-100, 0, 900), 135);
  assert.equal(composeWheelDeltaPx(-3, 1, 900), 135);
  assert.equal(composeWheelDeltaPx(-1, 2, 900), 135);
  assert.equal(composeWheelDeltaPx(100, 0, 900), -135);
  assert.equal(composeWheelDeltaPx(0, 0, 900), 0);
});

function simulateComposeWheelFlick(notches, { startY = 400, viewportHeight = 900, eventSpacingMs = 30 } = {}) {
  const animation = new ComposeWheelAnimation();
  let virtualScrollTop = startY;
  let time = 0;
  let nextFrame = 16;
  let emitted = 0;
  let chunkCount = 0;
  let maxChunk = 0;
  let peakStretch = 0;
  let stretch = 0;
  let impactAt = null;
  let virtualAtImpact = null;
  const onChunk = (delta) => {
    chunkCount += 1;
    maxChunk = Math.max(maxChunk, Math.abs(delta));
    emitted += delta;
    if (delta <= 0) return delta;
    const consumed = Math.min(virtualScrollTop, delta);
    virtualScrollTop -= consumed;
    const leftover = delta - consumed;
    if (leftover > 0) {
      if (impactAt === null) {
        impactAt = time;
        virtualAtImpact = virtualScrollTop;
      }
      stretch = applyHeroStretch(stretch, leftover);
      peakStretch = Math.max(peakStretch, stretch);
    }
    return delta;
  };
  let eventIndex = 0;
  while (time < 1500) {
    const nextEvent = eventIndex < notches ? eventIndex * eventSpacingMs : Infinity;
    const next = Math.min(nextFrame, nextEvent);
    time = next;
    if (nextEvent <= time) {
      const deltaPx = composeWheelDeltaPx(-100, 0, viewportHeight);
      if (!animation.isRunning(time)) virtualScrollTop = startY;
      animation.push(deltaPx, time, onChunk);
      eventIndex += 1;
    } else {
      animation.advance(time, onChunk);
    }
    if (next === nextFrame) nextFrame += 16;
  }
  return { emitted, chunkCount, maxChunk, peakStretch, impactAt, virtualAtImpact };
}

// Models `MouseWheelScrollingLogic.kt:154-290`: per-notch 135 px at 900 px viewport, queued
// notches accumulate during the linear animation, and residual chunks at the top feed
// `HeroStretchOverscroll.kt:80-87` (`UserInput` snap + resistance; no bounce spring for wheel).
test("compose_wheel_animation_predicts_1_3_and_5_fast_notch_peaks", () => {
  const one = simulateComposeWheelFlick(1);
  assert.equal(one.emitted, 135);
  assert.equal(one.impactAt, null);
  assert.equal(one.peakStretch, 0);
  assert.ok(one.chunkCount > 1, "the 135 px notch is split into animation chunks");
  assert.ok(one.maxChunk > 6, "chunks exceed the 6 px threshold");

  const three = simulateComposeWheelFlick(3);
  assert.equal(three.emitted, 405);
  // 3 * 135 = 405 px target climbs the last 5 px into the top.
  assert.ok(three.impactAt !== null);
  assert.equal(three.virtualAtImpact, 0);
  closeTo(three.peakStretch, 2.75, 1e-9);

  const five = simulateComposeWheelFlick(5);
  assert.equal(five.emitted, 675);
  assert.ok(five.impactAt !== null);
  assert.equal(five.virtualAtImpact, 0);
  // 675 - 400 = 275 px leftover in 20 chunks via snap/resistance: peak stretch 111.4698 px
  // (hero height 640 + 111.4698 = 751.4698).
  closeTo(five.peakStretch, 111.4698, 0.01);
  assert.ok(five.peakStretch <= HERO_STRETCH_MAX);
  assert.ok(five.maxChunk > 50 && five.maxChunk > three.maxChunk, "a fast flick makes larger per-frame chunks");
});

// `HeroStretchOverscroll.kt:80-87,141-148`: wheel/UserInput leftover snaps with resistance and
// settles after 140 ms with ReleaseSpring (stiffness 320), not BounceSpring.
test("hero_stretch_wheel_leftover_snaps_with_resistance_and_releases_after_idle", () => {
  const driver = fakeDriver();
  const state = new HeroStretchState({ isAtTop: () => true, ...driver });
  assert.equal(state.onWheelScrollLeftover(100), 100);
  closeTo(state.stretchPx, 55);
  assert.equal(state.onWheelScrollLeftover(100), 100);
  const second = 55 + 100 * heroStretchResistance(55);
  closeTo(state.stretchPx, second);
  driver.advance(139);
  closeTo(state.stretchPx, second);
  driver.advance(2);
  assert.ok(state.stretchPx < second, "the release spring starts after the 140 ms idle");
  driver.advance(1500);
  assert.equal(state.stretchPx, 0);
  state.dispose();
});

test("hero_stretch_is_wired_on_home_and_details_with_height_zoom_and_wheel", () => {
  const home = readFileSync(new URL("../apps/desktop/ui/src/views/HomeView.svelte", import.meta.url), "utf8");
  assert.ok(home.includes('from "../lib/heroStretch.svelte"'));
  assert.ok(home.includes("new HeroStretchState("));
  assert.ok(home.includes("bindHeroStretchWheel("));
  assert.ok(home.includes("--hero-stretch:${Math.max(0, heroStretchPx)}px"));
  assert.ok(home.includes("--hero-stretch, 0px"));
  assert.ok(home.includes("heroBackdropStretchZoom"));
  assert.ok(home.includes("heroStretchZoom(heroStretchPx * (1 - ultrawide)"));
  assert.ok(home.includes("heroScrollMotion.scale * heroBackdropStretchZoom"));
  assert.ok(home.includes("bindHeroStretchWheel"));

  const details = readFileSync(new URL("../apps/desktop/ui/src/views/DetailsView.svelte", import.meta.url), "utf8");
  assert.ok(details.includes('from "../lib/heroStretch.svelte"'));
  assert.ok(details.includes("new HeroStretchState("));
  assert.ok(details.includes("bindHeroStretchWheel("));
  assert.ok(details.includes("--hero-stretch"));
  assert.ok(details.includes("min-height: calc(660px + var(--hero-stretch, 0px))"));
  assert.ok(details.includes("--backdrop-stretch-scale:${heroStretchZoom("));
  assert.ok(details.includes("cinematicScroll.artworkScale * heroStretchZoom("));
  assert.ok(details.includes("cinematicScroll.motion"));
  assert.ok(details.includes("transform-origin: var(--artwork-origin, center center)"));
  const helper = readFileSync(
    new URL("../apps/desktop/ui/src/lib/heroStretch.svelte.ts", import.meta.url),
    "utf8",
  );
  assert.ok(helper.includes("class ComposeWheelAnimation"));
  assert.ok(helper.includes("composeWheelDeltaPx"));
  assert.ok(helper.includes("onWheelScrollLeftover(leftover)"));
  assert.ok(helper.includes("state.resetFlingAbsorbed()"));
  assert.ok(helper.includes("HERO_STRETCH_FRAME_TO_VELOCITY"));
  assert.ok(helper.includes("HERO_STRETCH_BOUNCE_SPRING"));
});
