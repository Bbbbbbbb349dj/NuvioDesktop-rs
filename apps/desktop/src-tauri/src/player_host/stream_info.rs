//! `StreamInfoOverlay.rememberStreamInfoSections`: the Source / Video / Audio / Subtitle
//! sections pushed to the unmodified player-ui modal, including the media-server summary.

use nuvio_core::player_media_info::{PlayerMediaInfo, mpv_media_info};
use nuvio_player::PlayerBackend;
use serde_json::{Value, json};

use super::{PlayerHost, lock, progress_session};

fn format_resolution(width: i32, height: i32) -> String {
    let max_dimension = width.max(height);
    let label = if max_dimension >= 3600 {
        "4K".to_string()
    } else if max_dimension >= 2400 {
        "1440p".to_string()
    } else if max_dimension >= 1800 {
        "1080p".to_string()
    } else if max_dimension >= 1200 {
        "720p".to_string()
    } else if max_dimension >= 800 {
        "480p".to_string()
    } else {
        format!("{}p", width.min(height))
    };
    format!("{width} × {height} ({label})")
}

fn format_decimal(value: f64, decimals: usize) -> String {
    let factor = 10f64.powi(decimals as i32);
    let rounded = ((value * factor).round() / factor).to_string();
    rounded.strip_suffix(".0").unwrap_or(&rounded).to_string()
}

fn format_bitrate(bits_per_second: i32) -> String {
    let bits = bits_per_second as f64;
    if bits >= 1_000_000.0 {
        format!("{} Mbps", format_decimal(bits / 1_000_000.0, 1))
    } else if bits >= 1_000.0 {
        format!("{} kbps", (bits / 1_000.0).round() as i64)
    } else {
        format!("{} bps", bits_per_second)
    }
}

fn format_channel_layout(channels: i32) -> String {
    match channels {
        1 => "Mono".into(),
        2 => "Stereo".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        other => format!("{other}ch"),
    }
}

fn item(label: &str, value: Option<&str>) -> Option<Value> {
    let value = value?.trim();
    (!value.is_empty()).then(|| json!({ "label": label, "value": value }))
}

fn section(
    title: &str,
    logo: Option<&str>,
    name: Option<&str>,
    subtitle: Option<&str>,
    description: Option<&str>,
    items: Vec<Option<Value>>,
) -> Value {
    let mut value = json!({ "title": title });
    let map = value.as_object_mut().expect("object");
    if let Some(logo) = logo.filter(|value| !value.trim().is_empty()) {
        map.insert("logo".into(), json!(logo));
    }
    if let Some(name) = name.filter(|value| !value.trim().is_empty()) {
        map.insert("name".into(), json!(name));
    }
    if let Some(subtitle) = subtitle.filter(|value| !value.trim().is_empty()) {
        map.insert("subtitle".into(), json!(subtitle));
    }
    if let Some(description) = description.filter(|value| !value.trim().is_empty()) {
        map.insert("description".into(), json!(description.replace('\n', " · ")));
    }
    let items: Vec<Value> = items.into_iter().flatten().collect();
    if !items.is_empty() {
        map.insert("items".into(), Value::Array(items));
    }
    value
}

fn language_label(language: &str) -> String {
    let language = language.trim();
    nuvio_player::languages::language_label(language)
        .map(str::to_string)
        .unwrap_or_else(|| language.to_string())
}

impl PlayerHost {
    /// A label resolved by the main UI from its i18n key (`stream_info_labels`), or `fallback`.
    pub(super) fn stream_info_label(&self, key: &str, fallback: &str) -> String {
        lock(&self.stream_info_labels)
            .get(key)
            .cloned()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| fallback.to_string())
    }

    /// `rememberStreamInfoSections`: builds and pushes the modal sections on `streamInfo`.
    pub(super) fn refresh_stream_info(&self, player: &nuvio_player::NativePlayer) {
        let meta = lock(&self.badge_meta).clone().unwrap_or_default();
        let labels = lock(&self.stream_info_labels).clone();
        let info: PlayerMediaInfo = mpv_media_info(|name| player.string_property(name));
        let snapshot = player.snapshot();
        let session = self.session.load(std::sync::atomic::Ordering::SeqCst);
        let progress = progress_session(self, session);
        let source_url = progress
            .as_ref()
            .and_then(|progress| progress.last_source_url.clone())
            .or_else(|| self.current_open_request(session).map(|request| request.source));
        let server_playback =
            crate::servers_playback::playback_session(source_url.as_deref()).map(|playback| {
                crate::servers_playback::summarize_playback_with(
                    playback.play_method,
                    &playback.transcode_reasons,
                    |key| labels.get(key).cloned(),
                )
            });

        // Track selection mirrors upstream PlayerScreenRuntimeUi: the overlay reads the player's
        // own mpv tracks and the active add-on subtitle, never the server override lists;
        // `selectServerSubtitleTrack` clears the mpv selection.
        let selected_audio = snapshot
            .audio_tracks
            .iter()
            .find(|track| track.selected)
            .map(|track| track.language.clone());
        let addon_subtitle = self.selected_addon_subtitle();
        let subtitle_track = snapshot.subtitle_tracks.iter().find(|track| track.selected);
        let (subtitle_name, subtitle_language, subtitle_source) = if let Some(addon) = addon_subtitle {
            (Some(addon.0), Some(addon.1), Some("Addon"))
        } else if let Some(track) = subtitle_track {
            (
                Some(track.label.clone()),
                Some(track.language.clone()),
                Some("Embedded"),
            )
        } else {
            (None, None, None)
        };

        let audio_language = selected_audio
            .filter(|language| !language.trim().is_empty())
            .map(|language| language_label(&language));
        let mut sections = Vec::new();
        let source_title = self.stream_info_label("stream_info_section_source", "SOURCE");
        sections.push(section(
            &source_title,
            meta.addon_logo.as_deref(),
            Some(&meta.addon_name),
            (meta.stream_title != meta.addon_name).then_some(meta.stream_title.as_str()),
            meta.stream_description.as_deref(),
            vec![item(
                &self.stream_info_label("stream_info_server", "Server"),
                server_playback.as_deref(),
            )],
        ));
        if info.video_codec.is_some() || info.video_width.is_some() || info.video_frame_rate.is_some() {
            let resolution = info
                .video_width
                .zip(info.video_height)
                .map(|(w, h)| format_resolution(w, h));
            let frame_rate = info
                .video_frame_rate
                .map(|rate| format!("{} fps", format_decimal(rate as f64, 3)));
            let bitrate = info.video_bitrate.map(format_bitrate);
            sections.push(section(
                &self.stream_info_label("stream_info_section_video", "VIDEO"),
                None,
                None,
                None,
                None,
                vec![
                    item(
                        &self.stream_info_label("stream_info_codec", "Codec"),
                        info.video_codec.as_deref(),
                    ),
                    item(
                        &self.stream_info_label("stream_info_resolution", "Resolution"),
                        resolution.as_deref(),
                    ),
                    item(
                        &self.stream_info_label("stream_info_frame_rate", "Frame Rate"),
                        frame_rate.as_deref(),
                    ),
                    item(
                        &self.stream_info_label("stream_info_bitrate", "Bitrate"),
                        bitrate.as_deref(),
                    ),
                ],
            ));
        }
        if info.audio_codec.is_some() || info.audio_channels.is_some() || audio_language.is_some() {
            let channels = info.audio_channels.map(format_channel_layout);
            let sample_rate = info
                .audio_sample_rate
                .map(|rate| format!("{} kHz", format_decimal(rate as f64 / 1000.0, 1)));
            sections.push(section(
                &self.stream_info_label("stream_info_section_audio", "AUDIO"),
                None,
                None,
                None,
                None,
                vec![
                    item(
                        &self.stream_info_label("stream_info_codec", "Codec"),
                        info.audio_codec.as_deref(),
                    ),
                    item(
                        &self.stream_info_label("stream_info_channels", "Channels"),
                        channels.as_deref(),
                    ),
                    item(
                        &self.stream_info_label("stream_info_sample_rate", "Sample Rate"),
                        sample_rate.as_deref(),
                    ),
                    item(
                        &self.stream_info_label("stream_info_language", "Language"),
                        audio_language.as_deref(),
                    ),
                ],
            ));
        }
        if subtitle_name.is_some() || subtitle_track.is_some() {
            let language = subtitle_language
                .clone()
                .filter(|language| !language.trim().is_empty())
                .map(|language| language_label(&language));
            let subtitle_source_label = self.stream_info_label(
                if subtitle_source == Some("Addon") {
                    "stream_info_subtitle_source_addon"
                } else {
                    "stream_info_subtitle_source_embedded"
                },
                subtitle_source.unwrap_or("Embedded"),
            );
            sections.push(section(
                &self.stream_info_label("stream_info_section_subtitle", "SUBTITLE"),
                None,
                None,
                None,
                None,
                vec![
                    item(
                        &self.stream_info_label("stream_info_name", "Name"),
                        subtitle_name.as_deref(),
                    ),
                    item(
                        &self.stream_info_label("stream_info_language", "Language"),
                        language.as_deref(),
                    ),
                    item(
                        &self.stream_info_label("stream_info_source", "Source"),
                        Some(&subtitle_source_label),
                    ),
                ],
            ));
        }
        // Upstream desktop PlayerEngineController.playbackEngine defaults to null (PlayerEngine.kt),
        // so no Player Engine item is emitted on desktop.
        self.set_overrides(&[("streamInfoSections", Value::Array(sections))]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_info_values_match_the_overlay_formats() {
        assert_eq!(format_resolution(3840, 2160), "3840 × 2160 (4K)");
        assert_eq!(format_resolution(1920, 1080), "1920 × 1080 (1080p)");
        assert_eq!(format_resolution(720, 576), "720 × 576 (576p)");
        assert_eq!(format_bitrate(1_500_000), "1.5 Mbps");
        assert_eq!(format_bitrate(48_000), "48 kbps");
        assert_eq!(format_bitrate(900), "900 bps");
        assert_eq!(format_channel_layout(1), "Mono");
        assert_eq!(format_channel_layout(2), "Stereo");
        assert_eq!(format_channel_layout(6), "5.1");
        assert_eq!(format_channel_layout(8), "7.1");
        assert_eq!(format_channel_layout(4), "4ch");
        assert_eq!(format_decimal(2.0, 3), "2");
        assert_eq!(format_decimal(1.25, 1), "1.3");
    }
}
