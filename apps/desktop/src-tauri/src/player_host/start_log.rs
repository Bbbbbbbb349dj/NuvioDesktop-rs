//! What `nuvio-rs.log` says about the start of a player session (TST-37): what it opened, when its
//! first frame came and, when none did, what was known about the source by then. libmpv keeps a
//! source that ends early or never answers to itself, so without these lines a session that showed
//! nothing looks like one that played. Numbers and protocol words only (LOG-01..LOG-09): no URL, no
//! name of a release, addon or server.

use std::sync::LazyLock;
use std::time::Instant;

use nuvio_core::PlayerPlaybackSnapshot;
use nuvio_player::{NativePlayer, PlayerBackend};
use regex::Regex;

use super::{PlayerHost, PlayerOpenRequest, lifecycle::Reopen, lock};

static RECONNECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Will reconnect at (\d+) in \d+ second\(s\)(?:, error=([^.]+))?").expect("reconnect regex")
});
static EARLY_END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Stream ends prematurely at (\d+), should be (\d+)").expect("early end regex")
});

#[derive(Debug, Default)]
pub(super) struct State {
    session: u64,
    opened_at: Option<Instant>,
    first_frame: bool,
    source: SourceTrouble,
}

/// What libmpv's log told about the source.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct SourceTrouble {
    http_status: Option<i32>,
    reconnects: u32,
    /// The byte the last reconnect continued from, and why the connection was gone.
    reconnect_at: Option<u64>,
    reconnect_reason: Option<String>,
    /// The connection closed at this byte of that many.
    early_end: Option<(u64, u64)>,
    not_media: bool,
}

impl SourceTrouble {
    fn on_log(&mut self, text: &str) {
        if let Some(status) = nuvio_player::mpv_errors::mpv_http_status_code(Some(text)) {
            self.http_status = Some(status);
        }
        if let Some(found) = RECONNECT.captures(text) {
            self.reconnects += 1;
            self.reconnect_at = found[1].parse().ok();
            if let Some(reason) = found.get(2) {
                self.reconnect_reason = Some(reason.as_str().trim().to_owned());
            }
        }
        if let Some(found) = EARLY_END.captures(text) {
            self.early_end = found[1].parse().ok().zip(found[2].parse().ok());
        }
        if text.contains("Failed to recognize file format") {
            self.not_media = true;
        }
    }

    fn describe(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if let Some(status) = self.http_status {
            parts.push(format!("HTTP {status}"));
        }
        if self.not_media {
            parts.push("the answer is not a media file".into());
        }
        if let Some((at, total)) = self.early_end {
            parts.push(format!("the connection ended at byte {at} of {total}"));
        }
        if self.reconnects > 0 {
            let mut part = format!("{} reconnects", self.reconnects);
            if let Some(at) = self.reconnect_at {
                part.push_str(&format!(", the last at byte {at}"));
            }
            if let Some(reason) = &self.reconnect_reason {
                part.push_str(&format!(" ({reason})"));
            }
            parts.push(part);
        }
        parts
    }
}

/// `m:ss` or `h:mm:ss`.
fn clock(position_ms: i64) -> String {
    let seconds = position_ms.max(0) / 1_000;
    let (hours, minutes, seconds) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Where the session stands: still opening, loading, paused or at the end, and where.
fn progress_text(snapshot: &PlayerPlaybackSnapshot, container: Option<&str>) -> String {
    let Some(container) = container else {
        return "the source did not open".into();
    };
    let state = if snapshot.ended {
        "at the end"
    } else if snapshot.loading {
        "loading"
    } else if snapshot.paused {
        "paused"
    } else {
        "playing"
    };
    format!(
        "{state} at {} of {}, {container}, {} s buffered",
        clock(snapshot.position_ms),
        clock(snapshot.duration_ms),
        (snapshot.buffered_position_ms - snapshot.position_ms).max(0) / 1_000
    )
}

/// What the request asks the player to open.
fn origin(request: &PlayerOpenRequest, reopen: Option<&Reopen>) -> &'static str {
    if reopen.is_some_and(|reopen| reopen.user_agent.is_some()) {
        "the same source with the other User-Agent"
    } else if request.torrent.is_some() {
        "a torrent"
    } else if request.source_from_link_cache {
        "the link kept by Reuse Last Link"
    } else if request.source_fallback_attempts > 0 {
        "the next source after a failed one"
    } else if request.is_auto_play {
        "the next episode"
    } else if request.source_auto_selected {
        "the source auto-play picked"
    } else if reopen.is_some() {
        "another source in the open player"
    } else {
        "the source the user picked"
    }
}

/// Whether the video output runs, or the file has no video to show.
fn shows_video(player: &NativePlayer) -> bool {
    player.string_property("vo-configured").as_deref() == Some("yes")
        || (player.string_property("vid").as_deref() == Some("no")
            && player.string_property("aid").is_some_and(|audio| audio != "no"))
}

impl PlayerHost {
    pub(super) fn begin_start_log(&self, session: u64, request: &PlayerOpenRequest, reopen: Option<&Reopen>) {
        *lock(&self.start_log) = State {
            session,
            opened_at: Some(Instant::now()),
            ..State::default()
        };
        let resume = match (request.start_position_ms, request.start_progress_fraction) {
            (position, _) if position > 0 => format!(", resuming at {}", clock(position)),
            (_, Some(fraction)) if fraction > 0.0 => format!(", resuming at {:.0}%", fraction * 100.0),
            _ => String::new(),
        };
        log::info!(
            "player session {session} opens {}{resume}",
            origin(request, reopen)
        );
    }

    pub(super) fn note_source_log(&self, text: &str) {
        lock(&self.start_log).source.on_log(text);
    }

    /// Called when playback is not loading: the first time with a picture ends the start.
    pub(super) fn note_first_frame(&self, session: u64) {
        let waiting = {
            let state = lock(&self.start_log);
            state.session == session && !state.first_frame
        };
        if !waiting || !self.current().is_some_and(|player| shows_video(&player)) {
            return;
        }
        let mut state = lock(&self.start_log);
        if state.session == session && !state.first_frame {
            state.first_frame = true;
            let elapsed = state.opened_at.map_or(0, |at| at.elapsed().as_millis());
            log::info!("player session {session} showed its first frame after {elapsed} ms");
        }
    }

    /// Whether `session` has shown a video frame, a still one at a false end included.
    pub(super) fn showed_a_frame(&self, session: u64, player: &NativePlayer) -> bool {
        let first_frame = {
            let state = lock(&self.start_log);
            state.session == session && state.first_frame
        };
        first_frame || shows_video(player)
    }

    /// Why `session` has shown no frame so far; `None` once it has.
    pub(super) fn missing_first_frame(&self, session: u64, player: &NativePlayer) -> Option<String> {
        let (source, elapsed) = {
            let state = lock(&self.start_log);
            if state.session != session || state.first_frame {
                return None;
            }
            (state.source.clone(), state.opened_at?.elapsed())
        };
        // At a false end `keep-open` may still draw one frame: that is no start either.
        let snapshot = player.snapshot();
        if !snapshot.ended && shows_video(player) {
            return None;
        }
        let container = player.string_property("file-format");
        let mut parts = vec![progress_text(&snapshot, container.as_deref())];
        if shows_video(player) {
            parts.push("only a still frame".into());
        }
        let trouble = source.describe();
        if trouble.is_empty() {
            parts.push("no error from the source".into());
        }
        parts.extend(trouble);
        Some(format!("{:.1} s, {}", elapsed.as_secs_f32(), parts.join("; ")))
    }

    /// The source's part of a load error (`mpv_error`), if libmpv's log told any.
    pub(super) fn source_trouble(&self, session: u64) -> Option<String> {
        let state = lock(&self.start_log);
        let trouble = state.source.describe();
        (state.session == session && !trouble.is_empty()).then(|| format!(" ({})", trouble.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trouble(lines: &[&str]) -> String {
        let mut trouble = SourceTrouble::default();
        for line in lines {
            trouble.on_log(line);
        }
        trouble.describe().join("; ")
    }

    #[test]
    fn a_host_that_keeps_closing_the_connection_is_told_with_the_byte() {
        assert_eq!(
            trouble(&[
                "https: Will reconnect at 256620 in 0 second(s), error=End of file.",
                "https: Will reconnect at 256620 in 0 second(s).",
                "https: Will reconnect at 256620 in 1 second(s).",
            ]),
            "3 reconnects, the last at byte 256620 (End of file)"
        );
    }

    #[test]
    fn a_page_instead_of_a_video_and_a_refusal_are_told() {
        assert_eq!(
            trouble(&["Failed to recognize file format."]),
            "the answer is not a media file"
        );
        assert_eq!(trouble(&["https: HTTP error 403 Forbidden"]), "HTTP 403");
        assert_eq!(
            trouble(&["http: Stream ends prematurely at 3145728, should be 263366489"]),
            "the connection ended at byte 3145728 of 263366489"
        );
        assert_eq!(trouble(&["hls: Packet corrupt"]), "");
    }

    #[test]
    fn the_state_of_a_session_without_a_picture_reads_like_the_player() {
        let snapshot = PlayerPlaybackSnapshot {
            loading: true,
            paused: false,
            ended: false,
            position_ms: 15_000,
            duration_ms: 1_885_000,
            buffered_position_ms: 485_000,
            ..PlayerPlaybackSnapshot::default()
        };
        assert_eq!(
            progress_text(&snapshot, Some("mkv")),
            "loading at 0:15 of 31:25, mkv, 470 s buffered"
        );
        assert_eq!(progress_text(&snapshot, None), "the source did not open");
        let ended = PlayerPlaybackSnapshot {
            loading: false,
            paused: true,
            ended: true,
            position_ms: 3_725_000,
            duration_ms: 3_725_000,
            buffered_position_ms: 0,
            ..snapshot
        };
        assert_eq!(
            progress_text(&ended, Some("mkv")),
            "at the end at 1:02:05 of 1:02:05, mkv, 0 s buffered"
        );
    }
}
