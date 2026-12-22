//! Scripts pushed into the overlay page and structural de-duplication of controls state.
//!
//! Native → JS contract expected by the unmodified `controls.js`:
//! `window.playerUpdate({...})`, `window.playerControls(nextState)`,
//! `window.nuvioNativeViewportChanged()` and `window.nuvioNativeResizeEnded()`.

use nuvio_core::{MpvTrack, PlayerPlaybackSnapshot};
use serde::Serialize;
use serde_json::Value;

/// Focuses `#playerRoot` without scrolling (`focusNativeControls`).
pub const FOCUS_PLAYER_ROOT_SCRIPT: &str = "(function(){var root=document.getElementById('playerRoot');if(root){root.focus({preventScroll:true});}})()";

/// Sent when an interactive resize starts.
pub const VIEWPORT_CHANGED_SCRIPT: &str = "window.nuvioNativeViewportChanged ? window.nuvioNativeViewportChanged() : document.getElementById('playerRoot')?.classList.add('native-resizing');";

/// Sent when an interactive resize ends.
pub const RESIZE_ENDED_SCRIPT: &str = "window.nuvioNativeResizeEnded ? window.nuvioNativeResizeEnded() : document.getElementById('playerRoot')?.classList.remove('native-resizing');";

/// Payload of `window.playerUpdate(...)` (positions in seconds, like the native bridge).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerUpdate {
    pub duration: f64,
    pub position: f64,
    pub buffered_position: f64,
    pub volume_level: f64,
    pub paused: bool,
    pub loading: bool,
    pub audio_tracks: Vec<MpvTrack>,
    pub subtitle_tracks: Vec<MpvTrack>,
}

impl PlayerUpdate {
    pub fn from_snapshot(snapshot: &PlayerPlaybackSnapshot) -> Self {
        Self {
            duration: snapshot.duration_ms as f64 / 1000.0,
            position: snapshot.position_ms as f64 / 1000.0,
            buffered_position: snapshot.buffered_position_ms as f64 / 1000.0,
            volume_level: snapshot.volume_level,
            paused: snapshot.paused,
            loading: snapshot.loading,
            audio_tracks: snapshot.audio_tracks.clone(),
            subtitle_tracks: snapshot.subtitle_tracks.clone(),
        }
    }

    /// `window.playerUpdate({...})`, guarded so it is harmless before the page is ready.
    pub fn to_script(&self) -> String {
        let json = serde_json::to_string(self).unwrap_or_else(|_| "{}".into());
        format!("window.playerUpdate&&window.playerUpdate({json})")
    }
}

/// Escapes `value` as a double-quoted JavaScript string literal (`javaScriptStringLiteral`).
/// U+2028/U+2029 are escaped too so the literal is valid in every JS engine.
pub fn js_string_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// `window.playerControls(JSON.parse("..."))` exactly as `flushPendingControlsJsonIfReady`.
pub fn player_controls_script(controls_json: &str) -> String {
    format!(
        "(function(){{if(!window.playerControls)return 'missing';window.playerControls(JSON.parse({}));return 'applied';}})()",
        js_string_literal(controls_json)
    )
}

/// Fields that change every frame and must not trigger a structural controls push
/// (`nativeControlsStructureKey()` in `NativePlayerController.kt`).
pub const VOLATILE_CONTROL_FIELDS: [&str; 5] = [
    "isPlaying",
    "isLoading",
    "durationMs",
    "positionMs",
    "bufferedPositionMs",
];

/// De-duplicates `playerControls` pushes by structure, like `NativeControlsStructureKey`.
#[derive(Debug, Default)]
pub struct ControlsDeduper {
    last_key: Option<Value>,
}

impl ControlsDeduper {
    /// Returns `true` when `controls` differs structurally from the last accepted state.
    /// Invalid JSON is always accepted (the page decides what to do with it).
    pub fn should_push(&mut self, controls_json: &str) -> bool {
        let Ok(mut value) = serde_json::from_str::<Value>(controls_json) else {
            self.last_key = None;
            return true;
        };
        if let Value::Object(map) = &mut value {
            for field in VOLATILE_CONTROL_FIELDS {
                map.remove(field);
            }
        }
        if self.last_key.as_ref() == Some(&value) {
            return false;
        }
        self.last_key = Some(value);
        true
    }

    /// Forces the next push (fullscreen change, page reload, image ready...).
    pub fn invalidate(&mut self) {
        self.last_key = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_update_serializes_controls_js_shape() {
        let snapshot = PlayerPlaybackSnapshot {
            duration_ms: 120_000,
            position_ms: 1_500,
            buffered_position_ms: 30_250,
            volume_level: 1.0,
            paused: false,
            loading: false,
            audio_tracks: vec![MpvTrack {
                index: 0,
                id: "1".into(),
                label: "English".into(),
                selected: true,
                ..MpvTrack::default()
            }],
            ..PlayerPlaybackSnapshot::default()
        };
        let script = PlayerUpdate::from_snapshot(&snapshot).to_script();
        assert!(script.starts_with("window.playerUpdate&&window.playerUpdate({"));
        let json: Value = serde_json::from_str(
            script
                .trim_start_matches("window.playerUpdate&&window.playerUpdate(")
                .trim_end_matches(')'),
        )
        .unwrap();
        assert_eq!(json["duration"], 120.0);
        assert_eq!(json["position"], 1.5);
        assert_eq!(json["bufferedPosition"], 30.25);
        assert_eq!(json["volumeLevel"], 1.0);
        assert_eq!(json["paused"], false);
        assert_eq!(json["loading"], false);
        assert_eq!(json["audioTracks"][0]["id"], "1");
        assert_eq!(json["audioTracks"][0]["label"], "English");
        assert!(json["subtitleTracks"].as_array().unwrap().is_empty());
    }

    #[test]
    fn js_string_literal_escapes_everything_dangerous() {
        assert_eq!(js_string_literal(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(js_string_literal("l1\nl2\t\u{1}"), "\"l1\\nl2\\t\\u0001\"");
        assert_eq!(js_string_literal("x\u{2028}y"), "\"x\\u2028y\"");
        assert_eq!(js_string_literal("Ação 🎬"), "\"Ação 🎬\"");
    }

    #[test]
    fn controls_script_round_trips_through_json_parse() {
        let controls = r#"{"title":"He said \"hi\"\n","isFullscreen":true}"#;
        let script = player_controls_script(controls);
        assert!(script.contains("window.playerControls(JSON.parse(\""));
        assert!(script.ends_with("return 'applied';})()"));
        let start = script.find("JSON.parse(").unwrap() + "JSON.parse(".len();
        let end = script.find("));return").unwrap();
        let literal: String = serde_json::from_str(&script[start..end]).unwrap();
        assert_eq!(literal, controls);
    }

    #[test]
    fn deduper_ignores_volatile_fields_only() {
        let mut deduper = ControlsDeduper::default();
        assert!(deduper.should_push(r#"{"title":"A","positionMs":1,"isPlaying":true}"#));
        assert!(!deduper.should_push(r#"{"title":"A","positionMs":9000,"isPlaying":false}"#));
        assert!(deduper.should_push(r#"{"title":"B","positionMs":9000}"#));
        assert!(!deduper.should_push(r#"{"title":"B"}"#));
        deduper.invalidate();
        assert!(deduper.should_push(r#"{"title":"B"}"#));
        assert!(deduper.should_push("not json"));
    }
}
