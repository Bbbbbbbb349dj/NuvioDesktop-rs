// TST-15: the separate trailer audio plays only while the video plays. Upstream plays both streams
// in one libmpv instance (`NativeMpvSurfacePlayer.kt:131-150`), so the sound never runs ahead of a
// picture that is still buffering.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createAudioFollower, MAX_AUDIO_DRIFT_SECONDS } from "../apps/desktop/ui/src/lib/trailer/audioFollower.ts";

function media(overrides = {}) {
  const element = {
    currentTime: 0,
    paused: true,
    ended: false,
    seeking: false,
    readyState: 4,
    plays: 0,
    pauses: 0,
    seeks: 0,
    play() {
      this.plays += 1;
      this.paused = false;
      return Promise.resolve();
    },
    pause() {
      this.pauses += 1;
      this.paused = true;
    },
    ...overrides,
  };
  let time = element.currentTime;
  Object.defineProperty(element, "currentTime", {
    get: () => time,
    set: (value) => {
      element.seeks += 1;
      time = value;
    },
  });
  return element;
}

test("a buffering video keeps the audio silent and never seeks it (the 0.36 s repeat)", () => {
  // `play()` was called: the video is not paused, but it has no data and its time is frozen.
  const video = media({ paused: false, readyState: 1, currentTime: 10 });
  const audio = media({ paused: true, readyState: 4, currentTime: 10 });
  const follower = createAudioFollower(() => video, () => audio);
  for (let frame = 0; frame < 240; frame += 1) follower.tick();
  assert.equal(audio.plays, 0);
  assert.equal(audio.seeks, 0);
  assert.equal(audio.paused, true);
  assert.equal(follower.videoAdvancing, false);
});

test("before the first `playing` event the audio waits even with data buffered", () => {
  const video = media({ paused: false, readyState: 4, currentTime: 10 });
  const audio = media({ currentTime: 10 });
  const follower = createAudioFollower(() => video, () => audio);
  follower.tick();
  assert.equal(audio.plays, 0);
});

test("`playing` starts the audio at the video position, then small drift is left alone", () => {
  const video = media({ paused: false, readyState: 4, currentTime: 12.5 });
  const audio = media({ currentTime: 10 });
  const follower = createAudioFollower(() => video, () => audio);
  follower.videoPlaying();
  assert.equal(audio.currentTime, 12.5);
  assert.equal(audio.plays, 1);
  const seeks = audio.seeks;
  video.currentTime = 13;
  audio.currentTime = 13 + MAX_AUDIO_DRIFT_SECONDS / 2;
  const seeksBefore = audio.seeks;
  follower.tick();
  assert.equal(audio.seeks, seeksBefore);
  assert.ok(seeks >= 1);
  audio.currentTime = 13 + MAX_AUDIO_DRIFT_SECONDS * 2;
  follower.tick();
  assert.equal(audio.currentTime, 13);
});

test("a mid-play stall pauses the audio until the video plays again", () => {
  const video = media({ paused: false, readyState: 4, currentTime: 20 });
  const audio = media({ currentTime: 20 });
  const follower = createAudioFollower(() => video, () => audio);
  follower.videoPlaying();
  assert.equal(audio.paused, false);
  video.readyState = 2;
  follower.videoWaiting();
  assert.equal(audio.paused, true);
  const plays = audio.plays;
  const seeks = audio.seeks;
  audio.currentTime = 20.8; // a paused element keeps its time; a playing one would run on
  for (let frame = 0; frame < 120; frame += 1) follower.tick();
  assert.equal(audio.plays, plays);
  assert.equal(audio.seeks, seeks + 1);
  // Data arrives but `playing` has not fired yet: still silent.
  video.readyState = 4;
  follower.tick();
  assert.equal(audio.plays, plays);
  follower.videoPlaying();
  assert.equal(audio.plays, plays + 1);
  assert.equal(audio.currentTime, 20);
});

test("seeking pauses the audio; `seeked` moves it and it resumes once the video advances", () => {
  const video = media({ paused: false, readyState: 4, currentTime: 5 });
  const audio = media({ currentTime: 5 });
  const follower = createAudioFollower(() => video, () => audio);
  follower.videoPlaying();
  video.seeking = true;
  follower.videoSeeking();
  assert.equal(audio.paused, true);
  follower.tick();
  assert.equal(audio.paused, true);
  video.currentTime = 40;
  video.seeking = false;
  follower.videoSeeked();
  assert.equal(audio.currentTime, 40);
  follower.tick();
  assert.equal(audio.paused, false);
});

test("pause and end of the video pause the audio", () => {
  const video = media({ paused: false, readyState: 4 });
  const audio = media();
  const follower = createAudioFollower(() => video, () => audio);
  follower.videoPlaying();
  video.paused = true;
  follower.videoStopped();
  assert.equal(audio.paused, true);
  follower.tick();
  assert.equal(audio.paused, true);
  video.paused = false;
  video.ended = true;
  follower.tick();
  assert.equal(audio.paused, true);
});

test("without a separate audio stream nothing happens", () => {
  const video = media({ paused: false });
  const follower = createAudioFollower(() => video, () => null);
  follower.videoPlaying();
  follower.tick();
  assert.equal(video.seeks, 0);
});

test("both trailer surfaces start only the video and let the follower drive the audio", () => {
  for (const file of ["HeroTrailerPlayerSurface.svelte", "TrailerVideoSurface.svelte"]) {
    const source = readFileSync(new URL(`../apps/desktop/ui/src/lib/trailer/${file}`, import.meta.url), "utf8");
    assert.match(source, /createAudioFollower\(/, file);
    assert.doesNotMatch(source, /audio\??\.play\(/, `${file} must not start the audio itself`);
    for (const event of ["onplaying", "onwaiting", "onseeking", "onseeked", "onpause"]) {
      assert.match(source, new RegExp(`${event}=\\{[^}]*audioFollower`, "s"), `${file} ${event}`);
    }
  }
});

test("the hover trailer re-mounts on a new source or start, not on a new object", () => {
  const source = readFileSync(new URL("../apps/desktop/ui/src/lib/home/HomePosterHoverTrailer.svelte", import.meta.url), "utf8");
  assert.doesNotMatch(source, /\{#key playbackSource\}/);
  assert.match(source, /\{#key `\$\{playbackSource\.videoUrl\}/);
});
