//! `PlayerScreenRuntimeServerTracks.kt`: media-server track overrides for the embedded player.

use nuvio_core::MpvTrack;
use nuvio_engines::servers::models::ServerTrack;
use nuvio_player::PlayerBackend;
use nuvio_player::track_selection::{
    Track, find_preferred_audio_track, persisted::PersistedTrackPreference,
    persisted::find_persisted_audio_track,
};
use tauri::{AppHandle, Manager};

use super::{PlayerHost, lock};
use crate::servers_playback;

pub(super) fn to_mpv_track(track: &ServerTrack) -> MpvTrack {
    MpvTrack {
        index: track.index,
        id: track.index.to_string(),
        label: track.label.clone(),
        language: track.language.clone().unwrap_or_default(),
        codec: String::new(),
        selected: track.selected,
        forced: false,
        external: false,
    }
}

fn to_selection_track(track: &ServerTrack) -> Track {
    Track {
        id: track.index.to_string(),
        label: (!track.label.trim().is_empty()).then(|| track.label.clone()),
        language: track.language.clone(),
        forced: false,
    }
}

/// `preferredServerAudioIndex`: a persisted title preference wins over the language settings;
/// without a match the server's own default is kept.
pub(super) fn preferred_server_audio_index(
    tracks: &[ServerTrack],
    preference: Option<&PersistedTrackPreference>,
    targets: &[String],
) -> Option<i32> {
    if tracks.is_empty() {
        return None;
    }
    let selection: Vec<Track> = tracks.iter().map(to_selection_track).collect();
    let position = preference
        .and_then(|preference| find_persisted_audio_track(&selection, preference))
        .or_else(|| find_preferred_audio_track(&selection, targets))?;
    tracks.get(position).map(|track| track.index)
}

impl PlayerHost {
    /// Pushes the active server playback's audio/burn-in lists into `window.playerUpdate`,
    /// falling back to libmpv's tracks when the server plays directly or has none.
    pub(super) fn sync_server_track_overrides(
        &self,
        source_url: Option<&str>,
        player: &nuvio_player::NativePlayer,
    ) {
        let (audio_override, subtitle_override) = server_track_overrides(source_url);
        player.set_track_overrides(audio_override, subtitle_override);
    }

    /// `applyPreferredServerAudioTrack`: once per video, switch a transcode session to the
    /// persisted or preferred-language server audio track.
    pub(super) fn apply_preferred_server_audio(
        &self,
        app: &AppHandle,
        progress: &nuvio_trackers::WatchProgressPlaybackSession,
        source_url: &str,
    ) {
        let tracks = servers_playback::audio_tracks(Some(source_url));
        if tracks.is_empty() {
            return;
        }
        let key = format!("{}:{}", progress.parent_meta_id, progress.video_id);
        {
            let mut applied = lock(&self.server_audio_preference_key);
            if applied.as_deref() == Some(key.as_str()) {
                return;
            }
            *applied = Some(key);
        }
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            return;
        };
        let (preference, targets) = crate::player_host::subtitles::server_audio_preferences(&api, progress);
        let Some(index) = preferred_server_audio_index(&tracks, preference.as_ref(), &targets) else {
            return;
        };
        if tracks.iter().any(|track| track.selected && track.index == index) {
            return;
        }
        self.restart_server_stream(app, source_url, ServerTrackKind::Audio(index));
    }

    pub(super) fn mark_server_audio_explicit(&self, progress: &nuvio_trackers::WatchProgressPlaybackSession) {
        // A manual audio pick suppresses the preferred-language pass for this video.
        *lock(&self.server_audio_preference_key) =
            Some(format!("{}:{}", progress.parent_meta_id, progress.video_id));
    }

    pub(super) fn has_burned_in_server_subtitle(&self, source_url: Option<&str>) -> bool {
        servers_playback::burn_in_subtitles(source_url)
            .iter()
            .any(|track| track.selected)
    }

    /// `restartServerStream`: switches the server's audio or burn-in subtitle track by
    /// reopening the stream at the current position.
    pub(super) fn restart_server_stream(&self, app: &AppHandle, source_url: &str, change: ServerTrackKind) {
        let session = self.session.load(std::sync::atomic::Ordering::SeqCst);
        {
            let mut running = lock(&self.server_track_switch);
            if running.is_some() {
                return;
            }
            *running = Some(session);
        }
        let position_ms = self.switch_start_position_ms(session);
        let Some(api) = app.state::<crate::auth::Shell>().active() else {
            *lock(&self.server_track_switch) = None;
            return;
        };
        let url = source_url.to_string();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let playback = match change {
                ServerTrackKind::Audio(index) => servers_playback::switch_audio(&api, &url, index).await,
                ServerTrackKind::Subtitle(index) => {
                    servers_playback::switch_subtitle(&api, &url, index).await
                }
            };
            let host = app.state::<PlayerHost>();
            let finish = |host: &PlayerHost| {
                let mut running = lock(&host.server_track_switch);
                if *running == Some(session) {
                    *running = None;
                }
            };
            if host.session.load(std::sync::atomic::Ordering::SeqCst) != session || !host.is_active() {
                if let Some(playback) = playback {
                    servers_playback::stop(Some(&playback.url));
                }
                finish(&host);
                return;
            }
            let Some(playback) = playback else {
                let key = match change {
                    ServerTrackKind::Audio(_) => "servers_audio_switch_failed",
                    ServerTrackKind::Subtitle(_) => "servers_subtitle_switch_failed",
                };
                crate::servers::emit_server_toast(&app, key);
                finish(&host);
                return;
            };
            let Some(mut replacement) = host.current_open_request(session) else {
                servers_playback::stop(Some(&playback.url));
                finish(&host);
                return;
            };
            replacement.source = playback.url.clone();
            replacement.headers = playback
                .headers
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            replacement.external_subtitles = playback.subtitles.clone();
            replacement.start_position_ms = position_ms;
            replacement.start_progress_fraction = None;
            replacement.is_server_restart = true;
            replacement.reopen = Some(super::lifecycle::Reopen::replacing(session));
            if let Some(progress) = replacement.progress.as_mut() {
                progress.last_source_url = Some(playback.url.clone());
            }
            let open_app = app.clone();
            std::thread::spawn(move || {
                let host = open_app.state::<PlayerHost>();
                let result = host.open(&open_app, replacement);
                let mut running = lock(&host.server_track_switch);
                if *running == Some(session) {
                    *running = None;
                }
                if let Err(error) = result {
                    log::warn!("server track restart failed to open: {error}");
                }
            });
        });
    }
}

/// Builds the `window.playerUpdate` track override lists for the active server playback:
/// `None` lets libmpv report its own tracks (direct play or no server tracks).
pub(super) fn server_track_overrides(
    source_url: Option<&str>,
) -> (Option<Vec<MpvTrack>>, Option<Vec<MpvTrack>>) {
    let audio = servers_playback::audio_tracks(source_url);
    let subtitles = servers_playback::burn_in_subtitles(source_url);
    overrides_from_server_tracks(&audio, &subtitles)
}

pub(super) fn overrides_from_server_tracks(
    audio: &[ServerTrack],
    subtitles: &[ServerTrack],
) -> (Option<Vec<MpvTrack>>, Option<Vec<MpvTrack>>) {
    (
        (!audio.is_empty()).then(|| audio.iter().map(to_mpv_track).collect()),
        (!subtitles.is_empty()).then(|| subtitles.iter().map(to_mpv_track).collect()),
    )
}

#[derive(Debug, Clone, Copy)]
pub(super) enum ServerTrackKind {
    Audio(i32),
    Subtitle(Option<i32>),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(index: i32, label: &str, language: &str, selected: bool) -> ServerTrack {
        ServerTrack {
            index,
            label: label.into(),
            language: Some(language.into()),
            selected,
        }
    }

    fn tracks() -> Vec<ServerTrack> {
        vec![
            track(1, "English - AC3 - 5.1 - Default", "eng", true),
            track(2, "Japanese - AAC - Stereo", "jpn", false),
        ]
    }

    #[test]
    fn title_preference_wins_over_language_settings() {
        let preference = PersistedTrackPreference {
            audio_language: Some("jpn".into()),
            audio_name: Some("Japanese - AAC - Stereo".into()),
            ..PersistedTrackPreference::default()
        };
        assert_eq!(
            preferred_server_audio_index(&tracks(), Some(&preference), &["en".into()]),
            Some(2)
        );
    }

    #[test]
    fn falls_back_to_preferred_languages() {
        assert_eq!(
            preferred_server_audio_index(&tracks(), None, &["fr".into(), "ja".into(), "en".into()]),
            Some(2)
        );
    }

    #[test]
    fn keeps_server_default_without_a_match() {
        assert_eq!(
            preferred_server_audio_index(&tracks(), None, &["fr".into()]),
            None
        );
        assert_eq!(preferred_server_audio_index(&[], None, &["en".into()]), None);
    }

    #[test]
    fn server_track_overrides_map_tracks_and_keep_empty_as_none() {
        let (audio, subtitles) = overrides_from_server_tracks(&[], &[]);
        assert!(audio.is_none());
        assert!(subtitles.is_none());
        let tracks = tracks();
        let subtitles = vec![track(3, "English - PGSSUB", "eng", true)];
        let (audio_override, subtitle_override) = overrides_from_server_tracks(&tracks, &subtitles);
        let audio_override = audio_override.unwrap();
        assert_eq!(audio_override.len(), 2);
        assert_eq!(audio_override[0].index, 1);
        assert_eq!(audio_override[0].id, "1");
        assert_eq!(audio_override[0].label, "English - AC3 - 5.1 - Default");
        assert_eq!(audio_override[0].language, "eng");
        assert!(audio_override[0].selected);
        assert!(!audio_override[0].forced);
        assert!(!audio_override[0].external);
        let subtitle_override = subtitle_override.unwrap();
        assert_eq!(subtitle_override[0].index, 3);
        assert!(subtitle_override[0].selected);
    }
}
