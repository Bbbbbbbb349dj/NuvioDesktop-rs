// Trailers with separate adaptive streams play the video in a `<video>` and the audio in an
// `<audio>`. Upstream plays both in one libmpv instance (`loadfile … audio-files-append`,
// `NativeMpvSurfacePlayer.kt:131-150`), so the audio waits for the picture by construction. Two
// media elements do not: the small audio stream buffered first and played while the video was
// still loading, and snapping it back to the frozen video time every 0.3 s repeated the same
// fraction of a second until the first frame (TST-15). The audio here only plays while the video
// really plays; while it buffers or seeks, the audio is paused and starts again in step with it.

/** The media element fields this module reads and writes (an `HTMLMediaElement`). */
export interface FollowedMedia {
  currentTime: number;
  readonly paused: boolean;
  readonly ended: boolean;
  readonly seeking: boolean;
  readonly readyState: number;
  play(): Promise<void> | void;
  pause(): void;
}

/** Audio drifting further than this from the video is moved back in step. */
export const MAX_AUDIO_DRIFT_SECONDS = 0.3;
/** `HTMLMediaElement.HAVE_FUTURE_DATA`. */
const HAVE_FUTURE_DATA = 3;

export interface AudioFollower {
  /** The video's `playing` event: the picture moves, the audio may follow. */
  videoPlaying(): void;
  /** The video's `waiting` event: it ran out of data, the audio pauses until `playing`. */
  videoWaiting(): void;
  /** The video's `seeking` event: the audio pauses while the video seeks. */
  videoSeeking(): void;
  /** The video's `seeked` event: the audio moves to the new position. */
  videoSeeked(): void;
  /** The video's `pause` or `ended` event. */
  videoStopped(): void;
  /** Once per frame: pause, start or re-sync the audio. */
  tick(): void;
  /** True while the video is playing frames (not paused, buffering or seeking). */
  readonly videoAdvancing: boolean;
}

export function createAudioFollower(
  getVideo: () => FollowedMedia | null,
  getAudio: () => FollowedMedia | null,
): AudioFollower {
  // `waiting` until the video reports `playing`: `play()` alone does not mean a frame moves.
  let waiting = true;

  const advancing = (video: FollowedMedia) =>
    !waiting && !video.paused && !video.ended && !video.seeking && video.readyState >= HAVE_FUTURE_DATA;

  function pauseAudio() {
    const audio = getAudio();
    if (audio && !audio.paused) audio.pause();
  }

  function resync() {
    const video = getVideo();
    const audio = getAudio();
    if (video && audio && Math.abs(audio.currentTime - video.currentTime) > 0.001) {
      audio.currentTime = video.currentTime;
    }
  }

  function tick() {
    const video = getVideo();
    const audio = getAudio();
    if (!video || !audio) return;
    if (!advancing(video)) {
      pauseAudio();
      return;
    }
    if (Math.abs(audio.currentTime - video.currentTime) > MAX_AUDIO_DRIFT_SECONDS) {
      audio.currentTime = video.currentTime;
    }
    if (audio.paused) void Promise.resolve(audio.play()).catch(() => {});
  }

  return {
    videoPlaying() {
      waiting = false;
      resync();
      tick();
    },
    videoWaiting() {
      waiting = true;
      pauseAudio();
    },
    videoSeeking() {
      pauseAudio();
    },
    videoSeeked() {
      resync();
    },
    videoStopped() {
      pauseAudio();
    },
    tick,
    get videoAdvancing() {
      const video = getVideo();
      return video !== null && advancing(video);
    },
  };
}
