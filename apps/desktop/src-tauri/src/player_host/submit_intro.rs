//! The player's Submit Timestamps panel (`PlayerScreenRuntimeUi.kt`: `showSubmitIntro`,
//! `activeSubmitIntroImdbId`, `activeSubmitIntroContentKey`, the `submitIntro*` commands and
//! `submitIntroFromPlayerControls` at `upstream/Dev` @ `3bc13a527`). The panel itself is the
//! ported `controls.js` modal.

use nuvio_player::skip_intro::SkipSegmentsSettings;
use nuvio_player::skip_sources::SubmitIntroRequest;
use nuvio_trackers::WatchProgressPlaybackSession;
use serde_json::{Map, Value};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager};

use super::{PlayerHost, lock};

/// `submitIntro*` runtime state.
pub(super) struct State {
    session: u64,
    show: bool,
    imdb_id: Option<String>,
    season: Option<i32>,
    episode: Option<i32>,
    segment_type: &'static str,
    start_sec: f64,
    end_sec: f64,
    submitting: bool,
    status: Option<String>,
    close_modals_token: u64,
    success_token: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            session: 0,
            show: false,
            imdb_id: None,
            season: None,
            episode: None,
            segment_type: "intro",
            start_sec: 0.0,
            end_sec: 0.0,
            submitting: false,
            status: None,
            close_modals_token: 0,
            success_token: 0,
        }
    }
}

/// `formatPlayerControlsSeconds`: `MM:SS`.
fn format_seconds(seconds: f64) -> String {
    let total = if seconds.is_finite() && seconds >= 0.0 {
        seconds as i64
    } else {
        0
    };
    format!("{:02}:{:02}", total / 60, total % 60)
}

/// `activeSubmitIntroImdbId`: the video id's IMDb part, else the title's.
fn submit_imdb_id(progress: &WatchProgressPlaybackSession) -> Option<String> {
    progress
        .video_id
        .split(':')
        .next()
        .filter(|id| id.starts_with("tt"))
        .or_else(|| Some(progress.parent_meta_id.as_str()).filter(|id| id.starts_with("tt")))
        .map(str::to_string)
}

impl State {
    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("showSubmitIntro".into(), self.show.into());
        fields.insert("submitIntroSegmentType".into(), self.segment_type.into());
        // `activeSubmitIntroContentKey`.
        let content_key = match &self.imdb_id {
            Some(imdb) => format!(
                "{imdb}:{}:{}",
                self.season.map_or("null".into(), |season| season.to_string()),
                self.episode.map_or("null".into(), |episode| episode.to_string())
            ),
            None => String::new(),
        };
        fields.insert("submitIntroContentKey".into(), content_key.into());
        fields.insert(
            "submitIntroStartTime".into(),
            format_seconds(self.start_sec).into(),
        );
        fields.insert("submitIntroEndTime".into(), format_seconds(self.end_sec).into());
        fields.insert("isSubmitIntroSubmitting".into(), self.submitting.into());
        fields.insert(
            "submitIntroStatusMessage".into(),
            self.status.clone().unwrap_or_default().into(),
        );
        fields.insert("closeModalsToken".into(), self.close_modals_token.into());
        fields.insert("submitIntroSuccessToken".into(), self.success_token.into());
        fields
    }
}

impl PlayerHost {
    fn push_submit_intro_fields(&self) {
        let fields = lock(&self.submit_intro).fields();
        lock(&self.controls).submit_intro_fields = fields;
        self.push_controls(false);
    }

    /// The panel's state for a newly opened title: `showSubmitIntro` needs a series, submission
    /// on, an IntroDB API key and an IMDb id.
    pub(super) fn init_submit_intro(
        &self,
        session: u64,
        progress: &WatchProgressPlaybackSession,
        settings: &SkipSegmentsSettings,
    ) {
        {
            let mut state = lock(&self.submit_intro);
            let tokens = (state.close_modals_token, state.success_token);
            let imdb_id = submit_imdb_id(progress);
            *state = State {
                session,
                show: progress.parent_meta_type == "series"
                    && settings.intro_submit_enabled
                    && !settings.intro_db_api_key.trim().is_empty()
                    && imdb_id.is_some(),
                imdb_id,
                season: progress.season_number,
                episode: progress.episode_number,
                close_modals_token: tokens.0,
                success_token: tokens.1,
                ..State::default()
            };
            lock(&self.controls).submit_intro_fields = state.fields();
        }
        self.push_controls(false);
    }

    /// `"submitIntroSegment"` / `"submitIntroStart"` / `"submitIntroEnd"` / `"submitIntroCommit"`.
    pub(super) fn handle_submit_intro(&self, app: &AppHandle, name: &str, value: f64) {
        let seconds = if value.is_finite() && value >= 0.0 {
            value
        } else {
            0.0
        };
        {
            let mut state = lock(&self.submit_intro);
            match name {
                "submitIntroSegment" => {
                    state.segment_type = match value as i64 {
                        1 => "recap",
                        2 => "outro",
                        _ => "intro",
                    };
                    state.status = None;
                }
                "submitIntroStart" => {
                    state.start_sec = seconds;
                    state.status = None;
                }
                "submitIntroEnd" => {
                    state.end_sec = seconds;
                    state.status = None;
                }
                "submitIntroCommit" => {}
                _ => return,
            }
        }
        if name == "submitIntroCommit" {
            self.submit_intro_commit(app);
        } else {
            self.push_submit_intro_fields();
        }
    }

    /// `submitIntroFromPlayerControls`.
    fn submit_intro_commit(&self, app: &AppHandle) {
        let request = {
            let mut state = lock(&self.submit_intro);
            if state.submitting {
                return;
            }
            match (state.imdb_id.clone(), state.season, state.episode) {
                (Some(imdb), Some(season), Some(episode)) if state.end_sec > state.start_sec => {
                    state.submitting = true;
                    state.status = None;
                    SubmitIntroRequest::new(
                        &imdb,
                        season,
                        episode,
                        state.start_sec,
                        state.end_sec,
                        state.segment_type,
                    )
                }
                _ => {
                    state.status = Some("Check the start and end times.".into());
                    drop(state);
                    self.push_submit_intro_fields();
                    return;
                }
            }
        };
        self.push_submit_intro_fields();
        let session = lock(&self.submit_intro).session;
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let result = match app.state::<crate::auth::Shell>().active() {
                Some(api) => {
                    let settings = crate::api::load_skip_segments_settings(&api).unwrap_or_default();
                    crate::skip_segments::submit_intro(&api, &settings, &request).await
                }
                None => false,
            };
            let host = app.state::<PlayerHost>();
            {
                let mut state = lock(&host.submit_intro);
                if state.session != session || host.session.load(Ordering::SeqCst) != session {
                    return;
                }
                state.submitting = false;
                if result {
                    state.start_sec = 0.0;
                    state.end_sec = 0.0;
                    state.segment_type = "intro";
                    state.status = None;
                    state.close_modals_token += 1;
                    state.success_token += 1;
                } else {
                    state.status = Some("Unable to submit timestamps.".into());
                }
            }
            host.push_submit_intro_fields();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_finds_the_imdb_id() {
        assert_eq!(format_seconds(83.9), "01:23");
        assert_eq!(format_seconds(-1.0), "00:00");
        let progress = WatchProgressPlaybackSession {
            video_id: "tt0944947:1:2".into(),
            parent_meta_id: "tmdb:1399".into(),
            ..WatchProgressPlaybackSession::default()
        };
        assert_eq!(submit_imdb_id(&progress).as_deref(), Some("tt0944947"));
        let progress = WatchProgressPlaybackSession {
            video_id: "kitsu:1:2".into(),
            parent_meta_id: "kitsu:1".into(),
            ..WatchProgressPlaybackSession::default()
        };
        assert_eq!(submit_imdb_id(&progress), None);
    }
}
