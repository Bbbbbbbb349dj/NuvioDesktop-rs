//! `PlayerScreenRuntimeChapters.kt` (`upstream/Dev` @ `3bc13a527`): reading the container's
//! chapters from libmpv (`chapter-list`), the HUD chapter fields, `selectChapter` and the
//! chapter skip intervals merged into the skip segments.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nuvio_core::PlayerPlaybackSnapshot;
use nuvio_player::chapters::{self, PlayerChapter};
use nuvio_player::next_episode::SkipInterval;
use nuvio_player::skip_sources::chapter_skip_intervals;
use nuvio_player::{NativePlayer, PlayerBackend};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};

use super::{PlayerHost, lock};

/// `CHAPTER_RETRIES`.
const CHAPTER_RETRIES: u32 = 8;
/// The `delay(1_000)` between chapter reads while the list is still empty.
const CHAPTER_RETRY_DELAY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct State {
    /// The source URL of the open player (`playerControllerSourceUrl`).
    source_url: Option<String>,
    /// `PlayerSettingsRepository.androidExoChaptersEnabled` (desktop default true).
    chapters_enabled: bool,
    /// `PlayerSettingsRepository.chapterTitleEnabled` (default true).
    chapter_title_enabled: bool,
    /// `chaptersLoadedForSourceUrl`.
    loaded_for_source_url: Option<String>,
    /// A read is running for `source_url`.
    loading: bool,
    /// `chapters`: the list shown in the HUD (empty while chapters are off).
    chapters: Vec<PlayerChapter>,
    /// `skipDetectionChapters`.
    skip_detection_chapters: Vec<PlayerChapter>,
    /// `skipChaptersComputedForDuration`.
    skip_chapters_computed_for_duration: i64,
}

impl State {
    /// The chapter fields of `PlayerControlsState` (`PlayerScreenRuntimeUi`).
    pub(super) fn controls_fields(&self, labels: &ChapterLabels) -> Map<String, Value> {
        let chapters: Vec<Value> = self
            .chapters
            .iter()
            .enumerate()
            .map(|(index, chapter)| {
                json!({
                    "startMs": chapter.start_ms,
                    "title": chapter
                        .title
                        .clone()
                        .unwrap_or_else(|| labels.chapter_title(index)),
                })
            })
            .collect();
        let mut fields = Map::new();
        fields.insert("chapters".into(), Value::Array(chapters));
        fields.insert("chapterTitleEnabled".into(), self.chapter_title_enabled.into());
        fields.insert("chaptersLabel".into(), json!(labels.chapters_label.clone()));
        fields.insert(
            "chaptersPanelTitle".into(),
            json!(labels.panel_title(self.chapters.len())),
        );
        fields.insert(
            "chapterRemainingTemplate".into(),
            json!(labels.remaining_template.clone()),
        );
        fields.insert("panelCloseLabel".into(), json!(labels.panel_close_label.clone()));
        fields
    }

    /// `tryComputeChapterSkipIntervals`.
    fn try_compute_chapter_skip_intervals(&mut self, duration_ms: i64) -> Option<Vec<SkipInterval>> {
        if self.skip_detection_chapters.len() < 2 || duration_ms <= 0 {
            return None;
        }
        if self.skip_chapters_computed_for_duration == duration_ms {
            return None;
        }
        self.skip_chapters_computed_for_duration = duration_ms;
        Some(chapter_skip_intervals(&self.skip_detection_chapters, duration_ms))
    }
}

/// Localized `PlayerControlsState` chapter texts resolved by the main UI from i18n keys
/// (`compose_player_*`, `action_close`), with the upstream English defaults when absent.
pub(super) struct ChapterLabels {
    chapters_label: String,
    panel_template: String,
    number_template: String,
    remaining_template: String,
    panel_close_label: String,
}

impl ChapterLabels {
    pub(super) fn from_map(labels: &HashMap<String, String>) -> Self {
        let label = |key: &str, fallback: &str| {
            labels
                .get(key)
                .filter(|value| !value.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| fallback.to_string())
        };
        Self {
            chapters_label: label("compose_player_chapters", "Chapters"),
            panel_template: label("compose_player_panel_chapters", "Chapters (%1$d)"),
            number_template: label("compose_player_chapter_number", "Chapter %1$d"),
            remaining_template: label("compose_player_chapter_remaining", "%1$s left")
                .replace("%1$s", "{time}"),
            panel_close_label: label("action_close", "Close"),
        }
    }

    fn chapter_title(&self, index: usize) -> String {
        self.number_template.replace("%1$d", &(index + 1).to_string())
    }

    fn panel_title(&self, count: usize) -> String {
        self.panel_template.replace("%1$d", &count.to_string())
    }
}

/// `getChapters` of `NativePlayerController`: empty while the setting is off, otherwise the
/// raw `chapter-list` string properties of libmpv (desktop parsing, no trimming).
fn read_chapters(player: &NativePlayer, chapters_enabled: bool) -> Vec<PlayerChapter> {
    if !chapters_enabled {
        return Vec::new();
    }
    chapters::desktop_mpv_chapters(|name| player.string_property(name))
}

impl PlayerHost {
    fn chapter_labels(&self) -> ChapterLabels {
        ChapterLabels::from_map(&lock(&self.stream_info_labels))
    }

    /// Applies a changed "Show Chapter Title" setting to the open player without reopening it.
    pub(super) fn set_chapter_title_enabled(&self, enabled: bool) -> bool {
        let labels = self.chapter_labels();
        let fields = {
            let mut state = lock(&self.chapters);
            if state.source_url.is_none() || state.chapter_title_enabled == enabled {
                return false;
            }
            state.chapter_title_enabled = enabled;
            state.controls_fields(&labels)
        };
        lock(&self.controls).chapter_fields = fields;
        true
    }

    /// The live counterpart of upstream reading `playerSettingsUiState.chapterTitleEnabled`:
    /// catches settings saves and account-sync pulls while the player is open.
    pub(crate) fn sync_chapter_title_from_settings(&self, app: &AppHandle) {
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let Ok(settings) = crate::api::load_player_settings(&api) else {
            return;
        };
        if self.set_chapter_title_enabled(settings.chapter_title_enabled) {
            self.push_controls(false);
        }
    }

    /// Resets the chapter state for a new player session (`activePlaybackKey` change):
    /// `chapters = emptyList()`, `chaptersLoadedForSourceUrl = null`, `clearChapterSkipState()`.
    pub(super) fn reset_chapters(&self, source: &str, chapters_enabled: bool, chapter_title_enabled: bool) {
        let labels = self.chapter_labels();
        let fields = {
            let mut state = lock(&self.chapters);
            *state = State {
                source_url: Some(source.to_string()),
                chapters_enabled,
                chapter_title_enabled,
                ..State::default()
            };
            state.controls_fields(&labels)
        };
        lock(&self.controls).chapter_fields = fields;
        lock(&self.next_episode).set_chapter_skip_intervals(Vec::new());
    }

    /// Clears the chapter state when the player closes.
    pub(super) fn clear_chapters(&self) {
        *lock(&self.chapters) = State::default();
        lock(&self.controls).chapter_fields.clear();
    }

    /// The chapters effect: reads the chapters once per source (8 s of retries while empty) and
    /// recomputes the chapter skip intervals when the duration becomes known.
    pub(super) fn chapters_tick(
        &self,
        app: &AppHandle,
        session: u64,
        player: &Arc<NativePlayer>,
        snapshot: &PlayerPlaybackSnapshot,
    ) {
        self.recompute_chapter_skip_intervals_if_needed(snapshot);
        if snapshot.loading {
            return;
        }
        self.load_chapters_if_needed(app, session, player);
    }

    /// `loadChaptersIfNeeded`.
    fn load_chapters_if_needed(&self, app: &AppHandle, session: u64, player: &Arc<NativePlayer>) {
        let (source_url, chapters_enabled) = {
            let mut state = lock(&self.chapters);
            let Some(source_url) = state.source_url.clone() else {
                return;
            };
            if state.loaded_for_source_url.as_ref() == Some(&source_url) || state.loading {
                return;
            }
            state.loading = true;
            (source_url, state.chapters_enabled)
        };
        let app = app.clone();
        let player = Arc::clone(player);
        std::thread::spawn(move || {
            let mut loaded = chapters::normalize(read_chapters(&player, chapters_enabled));
            let mut attempts = 0_u32;
            while loaded.is_empty() && attempts < CHAPTER_RETRIES {
                std::thread::sleep(CHAPTER_RETRY_DELAY);
                if !chapters_source_matches(&app, session, &source_url) {
                    return;
                }
                loaded = chapters::normalize(read_chapters(&player, chapters_enabled));
                attempts += 1;
            }
            if !chapters_source_matches(&app, session, &source_url) {
                return;
            }
            let host = app.state::<PlayerHost>();
            host.finish_chapters_load(&source_url, loaded, chapters_enabled);
        });
    }

    /// `onChaptersLoaded`: stores the chapters for the HUD and for skip detection, then
    /// computes the chapter skip intervals when skip intro is on.
    fn finish_chapters_load(&self, source_url: &str, loaded: Vec<PlayerChapter>, chapters_enabled: bool) {
        let labels = self.chapter_labels();
        let skip_intro_enabled = lock(&self.next_episode).skip_intro_enabled();
        let duration_ms = self
            .current()
            .map(|player| player.snapshot().duration_ms)
            .unwrap_or(0);
        let (fields, intervals) = {
            let mut state = lock(&self.chapters);
            if state.source_url.as_deref() != Some(source_url) {
                return;
            }
            state.loading = false;
            state.loaded_for_source_url = Some(source_url.to_string());
            state.chapters = if chapters_enabled {
                loaded.clone()
            } else {
                Vec::new()
            };
            state.skip_detection_chapters = loaded;
            state.skip_chapters_computed_for_duration = 0;
            let intervals = if skip_intro_enabled {
                state.try_compute_chapter_skip_intervals(duration_ms)
            } else {
                None
            };
            (state.controls_fields(&labels), intervals)
        };
        lock(&self.controls).chapter_fields = fields;
        if let Some(intervals) = intervals {
            lock(&self.next_episode).set_chapter_skip_intervals(intervals);
        }
        self.push_controls(false);
    }

    /// `recomputeChapterSkipIntervalsIfNeeded`: called from the playback tick; retries until the
    /// duration is known.
    fn recompute_chapter_skip_intervals_if_needed(&self, snapshot: &PlayerPlaybackSnapshot) {
        if !lock(&self.next_episode).skip_intro_enabled() {
            return;
        }
        let intervals = {
            let mut state = lock(&self.chapters);
            if state.skip_chapters_computed_for_duration > 0 {
                return;
            }
            state.try_compute_chapter_skip_intervals(snapshot.duration_ms)
        };
        if let Some(intervals) = intervals {
            lock(&self.next_episode).set_chapter_skip_intervals(intervals);
        }
    }

    /// `selectChapter`: seeks to the chapter and schedules the post-seek sync.
    pub(super) fn select_chapter(&self, app: &AppHandle, player: &NativePlayer, index: usize) {
        let Some(chapter) = lock(&self.chapters).chapters.get(index).cloned() else {
            return;
        };
        // `selectChapter`: `lastManualSkipSeekPositions = playbackSnapshot.positionMs to chapter.startMs`.
        let from_ms = player.snapshot().position_ms;
        self.record_manual_skip_seek(from_ms, chapter.start_ms);
        player.seek_to(chapter.start_ms);
        super::schedule_progress_sync_after_seek(app, self);
        let changed = {
            let mut controls = lock(&self.controls);
            let changed = !controls.controls_visible;
            controls.controls_visible = true;
            changed
        };
        if changed {
            self.push_controls(false);
        }
    }
}

/// The read is still for the open session and source (`playerControllerSourceUrl != sourceUrl
/// || playerController !== controller` in the upstream loop).
fn chapters_source_matches(app: &AppHandle, session: u64, source_url: &str) -> bool {
    let host = app.state::<PlayerHost>();
    if host.session.load(std::sync::atomic::Ordering::SeqCst) != session {
        return false;
    }
    lock(&host.chapters).source_url.as_deref() == Some(source_url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::natives::NativeLocator;

    fn pt_labels() -> HashMap<String, String> {
        HashMap::from([
            ("compose_player_chapters".into(), "Capítulos".into()),
            ("compose_player_panel_chapters".into(), "Capítulos (%1$d)".into()),
            ("compose_player_chapter_number".into(), "Capítulo %1$d".into()),
            ("compose_player_chapter_remaining".into(), "%1$s restantes".into()),
            ("action_close".into(), "Fechar".into()),
        ])
    }

    #[test]
    fn chapter_hud_labels_are_localized_and_format_placeholders() {
        let state = State {
            chapters: vec![
                PlayerChapter {
                    start_ms: 0,
                    title: None,
                },
                PlayerChapter {
                    start_ms: 60_000,
                    title: Some("Abertura".into()),
                },
            ],
            chapter_title_enabled: true,
            ..State::default()
        };
        let fields = state.controls_fields(&ChapterLabels::from_map(&pt_labels()));
        assert_eq!(fields["chaptersLabel"], json!("Capítulos"));
        assert_eq!(fields["chaptersPanelTitle"], json!("Capítulos (2)"));
        assert_eq!(fields["chapterRemainingTemplate"], json!("{time} restantes"));
        assert_eq!(fields["panelCloseLabel"], json!("Fechar"));
        assert_eq!(fields["chapters"][0]["title"], json!("Capítulo 1"));
        assert_eq!(fields["chapters"][1]["title"], json!("Abertura"));

        let fallback = ChapterLabels::from_map(&HashMap::new());
        let fields = state.controls_fields(&fallback);
        assert_eq!(fields["chaptersLabel"], json!("Chapters"));
        assert_eq!(fields["chaptersPanelTitle"], json!("Chapters (2)"));
        assert_eq!(fields["chapterRemainingTemplate"], json!("{time} left"));
        assert_eq!(fields["panelCloseLabel"], json!("Close"));
        assert_eq!(fields["chapters"][0]["title"], json!("Chapter 1"));
    }

    #[test]
    fn host_reset_chapters_uses_the_ui_localized_labels() {
        let host = PlayerHost::new(NativeLocator::discover(None));
        *lock(&host.stream_info_labels) = pt_labels();
        host.reset_chapters("https://example.invalid/episode.mkv", true, true);
        let fields = lock(&host.controls).chapter_fields.clone();
        assert_eq!(fields["chaptersLabel"], json!("Capítulos"));
        assert_eq!(fields["chaptersPanelTitle"], json!("Capítulos (0)"));
        assert_eq!(fields["chapterRemainingTemplate"], json!("{time} restantes"));
        assert_eq!(fields["panelCloseLabel"], json!("Fechar"));
    }

    #[test]
    fn chapter_title_toggle_updates_the_open_player_fields() {
        let host = PlayerHost::new(NativeLocator::discover(None));
        host.reset_chapters("https://example.invalid/episode.mkv", true, true);
        assert_eq!(
            lock(&host.controls).chapter_fields["chapterTitleEnabled"],
            json!(true)
        );
        assert!(!host.set_chapter_title_enabled(true));
        assert!(host.set_chapter_title_enabled(false));
        assert_eq!(
            lock(&host.controls).chapter_fields["chapterTitleEnabled"],
            json!(false)
        );
        assert!(!host.set_chapter_title_enabled(false));
    }
}
