/** `TrailerPlaybackSource`: a video URL and, for separate adaptive streams, the audio URL. */
export interface TrailerPlaybackSource {
  videoUrl: string;
  audioUrl: string | null;
}

/** The fields of `PlayerPlaybackSnapshot` the trailer player reads. */
export interface PlayerPlaybackSnapshot {
  isLoading: boolean;
  isPlaying: boolean;
  isEnded: boolean;
  durationMs: number;
  positionMs: number;
}

export const initialSnapshot = (): PlayerPlaybackSnapshot => ({
  isLoading: true,
  isPlaying: false,
  isEnded: false,
  durationMs: 0,
  positionMs: 0,
});

/** `PlayerEngineController`, as far as the trailer player drives it. */
export interface TrailerController {
  play(): void;
  pause(): void;
  seekTo(positionMs: number): void;
}

/** `TrailerPlaybackState`: survives a presentation change (sheet ↔ fullscreen). */
export class TrailerPlaybackState {
  snapshot = $state<PlayerPlaybackSnapshot>(initialSnapshot());
  playWhenReady = $state(true);
  error = $state<string | null>(null);
  scrubPositionMs = $state<number | null>(null);
  controller: TrailerController | null = null;
  presentationId = $state(0);

  changePresentation() {
    this.controller?.pause();
    this.controller = null;
    this.scrubPositionMs = null;
    this.snapshot = { ...this.snapshot, isLoading: true };
    this.presentationId += 1;
  }

  togglePlayback() {
    if (this.snapshot.isEnded) {
      this.seekTo(0);
      this.playWhenReady = true;
      this.controller?.play();
    } else {
      this.playWhenReady = this.snapshot.isLoading ? !this.playWhenReady : !this.snapshot.isPlaying;
      if (this.playWhenReady) this.controller?.play();
      else this.controller?.pause();
    }
  }

  seekTo(positionMs: number) {
    const position = Math.min(Math.max(positionMs, 0), Math.max(this.snapshot.durationMs, 0));
    this.controller?.seekTo(position);
    this.snapshot = { ...this.snapshot, positionMs: position, isEnded: false };
    this.scrubPositionMs = null;
  }
}

/** `formatPlaybackTime`: `m:ss` padded to `mm:ss`, or `h:mm:ss`. */
export function formatPlaybackTime(positionMs: number): string {
  const totalSeconds = Math.max(0, Math.trunc(positionMs / 1000));
  const seconds = totalSeconds % 60;
  const minutes = Math.trunc(totalSeconds / 60) % 60;
  const hours = Math.trunc(totalSeconds / 3600);
  const pad = (value: number) => String(value).padStart(2, "0");
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${pad(minutes)}:${pad(seconds)}`;
}

/** `PlayerLayoutMetrics.fromWidth` (the fields the trailer controls use). */
export interface PlayerLayoutMetrics {
  horizontalPadding: number;
  verticalPadding: number;
  titleSize: number;
  centerLift: number;
  sliderBottomOffset: number;
  sliderTouchHeight: number;
  sliderScaleY: number;
  timeSize: number;
  headerIconSize: number;
  playButtonPadding: number;
  playIconSize: number;
}

export function playerLayoutMetrics(width: number): PlayerLayoutMetrics {
  if (width >= 1440)
    return { horizontalPadding: 28, verticalPadding: 24, titleSize: 28, centerLift: 24, sliderBottomOffset: 28, sliderTouchHeight: 28, sliderScaleY: 0.72, timeSize: 14, headerIconSize: 24, playButtonPadding: 18, playIconSize: 44 };
  if (width >= 1024)
    return { horizontalPadding: 24, verticalPadding: 20, titleSize: 24, centerLift: 18, sliderBottomOffset: 24, sliderTouchHeight: 26, sliderScaleY: 0.74, timeSize: 13, headerIconSize: 22, playButtonPadding: 16, playIconSize: 42 };
  if (width >= 768)
    return { horizontalPadding: 20, verticalPadding: 16, titleSize: 22, centerLift: 14, sliderBottomOffset: 20, sliderTouchHeight: 24, sliderScaleY: 0.78, timeSize: 12, headerIconSize: 20, playButtonPadding: 15, playIconSize: 38 };
  return { horizontalPadding: 20, verticalPadding: 16, titleSize: 18, centerLift: 10, sliderBottomOffset: 16, sliderTouchHeight: 22, sliderScaleY: 0.82, timeSize: 12, headerIconSize: 20, playButtonPadding: 13, playIconSize: 34 };
}
