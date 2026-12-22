export type LogKind = "control" | "playback" | "state" | "mpv" | "info" | "error";

export interface LogEntry {
  id: number;
  time: string;
  kind: LogKind;
  text: string;
}

export interface LaunchOptions {
  source: string;
  title: string;
  startSeconds: number;
  decoderPriority: "hardwareOnly" | "auto" | "software";
  rtxSuperResolution: boolean;
  rtxHdr: boolean;
}
