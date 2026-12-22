//! Messages posted by `controls.js` / `party.js` (`postMessage({ type, value })`).
//!
//! Routing mirrors `handleWebMessage` in `windows/player_bridge.cpp`: a few messages are
//! handled inside the bridge with zero latency, everything else is forwarded to Rust.

use nuvio_core::player::events;
use serde_json::Value;

/// A decoded overlay message.
#[derive(Debug, Clone, PartialEq)]
pub struct WebMessage {
    pub kind: String,
    pub value: f64,
}

/// What the bridge does with a message.
#[derive(Debug, Clone, PartialEq)]
pub enum WebMessageRoute {
    /// The page finished loading: flush buffered `playerControls` and push `playerUpdate`.
    ControlsReady,
    /// Play/pause from the overlay; handled natively and also forwarded.
    SetPlaybackState { should_play: bool, quiet: bool },
    /// Select a built-in subtitle track by libmpv id (negative disables subtitles).
    SelectSubtitleTrack(i32),
    /// Start a native title-bar drag of the root window.
    DragWindow,
    /// Start a native border resize (`WM_NCLBUTTONDOWN` hit-test 10..=17).
    ResizeWindow(u32),
    /// Ignored (e.g. an out-of-range resize hit-test).
    Ignore,
    /// Forwarded to the session controller.
    Forward,
}

impl WebMessage {
    /// Parses `WebMessageAsJson` output. Returns `None` without a non-empty string `type`.
    /// The value is coerced like the native bridge: numbers as-is, booleans as 1/0, numeric
    /// strings parsed, anything else 0.
    pub fn parse(json: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(json).ok()?;
        let kind = value.get("type")?.as_str()?.to_string();
        if kind.is_empty() {
            return None;
        }
        let number = match value.get("value") {
            Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
            Some(Value::Bool(flag)) => f64::from(u8::from(*flag)),
            Some(Value::String(text)) => text.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        };
        Some(Self {
            kind,
            value: if number.is_finite() { number } else { 0.0 },
        })
    }

    /// Decides how the bridge handles this message.
    pub fn route(&self) -> WebMessageRoute {
        match self.kind.as_str() {
            events::CONTROLS_READY => WebMessageRoute::ControlsReady,
            events::SELECT_SUBTITLE_TRACK => WebMessageRoute::SelectSubtitleTrack(self.value.round() as i32),
            events::SET_PLAYBACK_STATE | events::SET_PLAYBACK_STATE_QUIET => {
                WebMessageRoute::SetPlaybackState {
                    should_play: self.value >= 0.5,
                    quiet: self.kind == events::SET_PLAYBACK_STATE_QUIET,
                }
            }
            events::DRAG_WINDOW => WebMessageRoute::DragWindow,
            events::RESIZE_WINDOW => {
                let hit_test = self.value.round() as i64;
                if (10..=17).contains(&hit_test) {
                    WebMessageRoute::ResizeWindow(hit_test as u32)
                } else {
                    WebMessageRoute::Ignore
                }
            }
            _ => WebMessageRoute::Forward,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(json: &str) -> WebMessageRoute {
        WebMessage::parse(json).unwrap().route()
    }

    #[test]
    fn parses_numbers_booleans_and_strings() {
        let message = WebMessage::parse(r#"{"type":"seekForward","value":10000}"#).unwrap();
        assert_eq!(message.kind, "seekForward");
        assert_eq!(message.value, 10000.0);
        assert_eq!(
            WebMessage::parse(r#"{"type":"x","value":true}"#).unwrap().value,
            1.0
        );
        assert_eq!(
            WebMessage::parse(r#"{"type":"x","value":" 2.5 "}"#)
                .unwrap()
                .value,
            2.5
        );
        assert_eq!(WebMessage::parse(r#"{"type":"x"}"#).unwrap().value, 0.0);
        assert_eq!(
            WebMessage::parse(r#"{"type":"x","value":null}"#).unwrap().value,
            0.0
        );
    }

    #[test]
    fn rejects_messages_without_type() {
        assert!(WebMessage::parse(r#"{"value":1}"#).is_none());
        assert!(WebMessage::parse(r#"{"type":""}"#).is_none());
        assert!(WebMessage::parse(r#"{"type":5}"#).is_none());
        assert!(WebMessage::parse("not json").is_none());
        assert!(WebMessage::parse(r#""controlsReady""#).is_none());
    }

    #[test]
    fn routes_bridge_internal_messages() {
        assert_eq!(
            route(r#"{"type":"controlsReady","value":0}"#),
            WebMessageRoute::ControlsReady
        );
        assert_eq!(
            route(r#"{"type":"setPlaybackState","value":1}"#),
            WebMessageRoute::SetPlaybackState {
                should_play: true,
                quiet: false
            }
        );
        assert_eq!(
            route(r#"{"type":"setPlaybackStateQuiet","value":0}"#),
            WebMessageRoute::SetPlaybackState {
                should_play: false,
                quiet: true
            }
        );
        assert_eq!(
            route(r#"{"type":"selectSubtitleTrack","value":-1}"#),
            WebMessageRoute::SelectSubtitleTrack(-1)
        );
        assert_eq!(
            route(r#"{"type":"dragWindow","value":0}"#),
            WebMessageRoute::DragWindow
        );
        assert_eq!(
            route(r#"{"type":"resizeWindow","value":17}"#),
            WebMessageRoute::ResizeWindow(17)
        );
        assert_eq!(
            route(r#"{"type":"resizeWindow","value":2}"#),
            WebMessageRoute::Ignore
        );
    }

    #[test]
    fn everything_else_is_forwarded() {
        for kind in [
            "back",
            "toggleFullscreen",
            "partyChatSend:aGk",
            "selectAudioTrack",
        ] {
            assert_eq!(
                route(&format!(r#"{{"type":"{kind}","value":0}}"#)),
                WebMessageRoute::Forward
            );
        }
    }
}
