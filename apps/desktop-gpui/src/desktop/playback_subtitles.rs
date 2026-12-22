//! Add-on text captions are admitted and retrieved through guarded shared HTTP settings, not
//! through mpv's network client. An owner-only temp file holds each selected caption for this
//! decoder session; never retain subtitle links or request credentials in playback progress.
use super::*;
use nuvio_core::streams::AddonSubtitle;
use nuvio_net::{HttpClient, NetConfig, target_guard::LocalTargetGuard};
use std::io::Write;
use url::Url;
const LIMIT: usize = 96;

type CaptionResult = std::result::Result<tempfile::NamedTempFile, &'static str>;

#[derive(Default)]
pub(super) struct AddonCaptions {
    begun: bool,
    generation: u64,
    request: u64,
    choices: Vec<AddonSubtitle>,
    transport: Option<Transport>,
    episode: Option<(i32, i32)>,
    fetch: Option<Work>,
    attach: Option<Work>,
    selected: Option<usize>,
    message: Option<&'static str>,
}

struct Work {
    abort: tokio::task::AbortHandle,
    _ui: gpui::Task<()>,
}
impl Drop for Work {
    fn drop(&mut self) {
        self.abort.abort();
    }
}

#[derive(Clone)]
struct Transport {
    client: nuvio_addons::AddonClient,
    guard: Arc<LocalTargetGuard>,
    repository: nuvio_addons::AddonRepository,
}
impl Transport {
    fn new(data: &Data) -> Result<Self> {
        let allow = data.addons();
        let guard = LocalTargetGuard::with_source(Arc::new(move || {
            allow
                .active_addons()
                .unwrap_or_default()
                .into_iter()
                .map(|a| a.manifest_url)
                .collect()
        }));
        let http = HttpClient::guarded(NetConfig::default(), &guard)
            .map_err(|_| "Couldn't start the subtitle connection.".to_owned())?;
        Ok(Self {
            client: nuvio_addons::AddonClient::new(http),
            guard,
            repository: data.addons(),
        })
    }
    fn permits(&self, raw: &str) -> bool {
        Url::parse(raw).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none()
                && self.guard.check_url(&url).is_ok()
        })
    }
    async fn captions(&self, data: &Data, kind: &str, video: &str) -> Result<Vec<AddonSubtitle>> {
        use futures::{StreamExt, stream};
        let addons = data.addon_list()?;
        let requests = nuvio_addons::subtitles::requests(&addons, kind, video, &Default::default(), "");
        let choices = stream::iter(requests.into_iter().filter(|r| self.permits(&r.url)).take(24))
            .map(|r| async move { r.fetch(&self.client).await })
            .buffered(4)
            .collect::<Vec<_>>()
            .await;
        let mut unique = std::collections::HashSet::new();
        Ok(choices
            .into_iter()
            .flatten()
            .filter(|r| self.permits(&r.url))
            .filter(|r| unique.insert((r.source.clone(), r.id.clone(), r.url.clone())))
            .take(LIMIT)
            .collect())
    }
    async fn retrieve(self, raw: String, episode: Option<(i32, i32)>) -> CaptionResult {
        if self.repository.active_addons().is_err() || !self.permits(&raw) {
            return Err("This subtitle address isn’t allowed.");
        }
        let downloaded = nuvio_addons::subtitles::download(&self.client, &raw, episode)
            .await
            .ok_or("Couldn’t load that add-on subtitle.")?;
        tokio::task::spawn_blocking(move || stage(downloaded))
            .await
            .unwrap_or(Err("Subtitle loading stopped."))
    }
}

fn preferred_choices(data: &Data, choices: Vec<AddonSubtitle>) -> Vec<AddonSubtitle> {
    let Ok(prefs) = data.native_playback_settings() else {
        return choices;
    };
    if !prefs.subtitle_show_preferred {
        return choices;
    }
    // The selection model is separate from the guarded transport model. Project only
    // the language plus a stable index so the shared filter needn't copy any URLs.
    let projected: Vec<_> = choices
        .iter()
        .enumerate()
        .map(|(index, choice)| nuvio_player::track_selection::AddonSubtitle {
            id: index.to_string(),
            language: choice.language.clone(),
            url: String::new(),
            display: String::new(),
            addon_name: String::new(),
        })
        .collect();
    let mut visible = nuvio_player::track_selection::filter_addon_subtitles(
        &projected,
        true,
        &prefs.caption_filter_targets(),
    )
    .into_iter()
    .filter_map(|row| row.id.parse::<usize>().ok())
    .peekable();
    choices
        .into_iter()
        .enumerate()
        .filter_map(|(index, choice)| {
            if visible.peek() == Some(&index) {
                visible.next();
                Some(choice)
            } else {
                None
            }
        })
        .collect()
}

fn stage(body: nuvio_addons::subtitles::SubtitleBody) -> CaptionResult {
    // Limit this path to textual subtitle formats; do not let an add-on smuggle a playlist or
    // complex media container into mpv through a mislabeled .srt URL.
    let bytes = &body.bytes;
    let text = if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let little = bytes[0] == 0xFF;
        let (encoded, extra) = bytes[2..].as_chunks::<2>();
        if !extra.is_empty() {
            return Err("Unsupported subtitle text encoding.");
        }
        let wide = encoded
            .iter()
            .map(|p| {
                if little {
                    u16::from_le_bytes(*p)
                } else {
                    u16::from_be_bytes(*p)
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&wide).map_err(|_| "Unsupported subtitle text encoding.")?
    } else {
        std::str::from_utf8(bytes)
            .map_err(|_| "Unsupported subtitle text encoding.")?
            .trim_start_matches('\u{feff}')
            .to_owned()
    };
    if text.contains('\0') {
        return Err("Unsupported subtitle text encoding.");
    }
    let lead = text
        .trim_start()
        .chars()
        .take(24)
        .collect::<String>()
        .to_ascii_lowercase();
    let timed = text
        .lines()
        .take(64)
        .any(|l| l.contains("-->") && l.chars().any(|c| c.is_ascii_digit()));
    let extension = match body.extension.as_str() {
        "srt" if timed && (lead.starts_with(|c: char| c.is_ascii_digit())) => ".srt",
        "vtt" if lead.starts_with("webvtt") => ".vtt",
        "ass" | "ssa" if lead.starts_with("[script info]") || lead.starts_with("[events]") => ".ass",
        _ => return Err("This subtitle is not supported text."),
    };
    let mut file = tempfile::Builder::new()
        .prefix("nuvio-caption-")
        .suffix(extension)
        .tempfile()
        .map_err(|_| "Couldn’t open a private subtitle file.")?;
    file.write_all(text.as_bytes())
        .map_err(|_| "Couldn’t save subtitle text.")?;
    file.flush().map_err(|_| "Couldn’t save subtitle text.")?;
    Ok(file)
}

impl Player {
    pub(crate) fn reset_playback_subtitles(&mut self) {
        if let Some(a) = self.desktop.as_mut() {
            let state = &mut a.playback_navigation.subtitles;
            let generation = state.generation.wrapping_add(1);
            *state = AddonCaptions {
                generation,
                ..Default::default()
            };
        }
    }
    pub(crate) fn discover_playback_subtitles(&mut self, cx: &mut Context<Self>) {
        if self.output.playback.loading || self.output.error.is_some() {
            return;
        }
        let Some((meta, video, _)) = self.playback_route() else {
            return;
        };
        let (kind, video, ep) = (
            meta.kind.clone(),
            video.to_owned(),
            meta.videos
                .iter()
                .find(|e| e.id == video)
                .and_then(|e| e.season.zip(e.episode)),
        );
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let state = &mut a.playback_navigation.subtitles;
        if state.begun {
            return;
        }
        state.begun = true;
        if nuvio_core::library::is_server_item_id(Some(&video)) {
            state.message = Some("External add-on captions are not available for private server items.");
            return;
        }
        state.episode = ep;
        let generation = state.generation;
        let task = rt().spawn(async move {
            let transport = Transport::new(&data)?;
            let choices = preferred_choices(&data, transport.captions(&data, &kind, &video).await?);
            Ok::<_, String>((choices, transport))
        });
        let abort = task.abort_handle();
        let ui = cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, move |v, cx| {
                let Some(a) = v.desktop.as_mut() else { return };
                let state = &mut a.playback_navigation.subtitles;
                if state.generation != generation {
                    return;
                }
                state.fetch = None;
                match outcome {
                    Ok(Ok((choices, transport))) => {
                        state.choices = choices;
                        state.transport = Some(transport);
                    }
                    _ => state.message = Some("Couldn’t find add-on subtitles."),
                }
                cx.notify()
            });
        });
        state.fetch = Some(Work { abort, _ui: ui });
    }
    pub(crate) fn addon_subtitles(&self) -> &[AddonSubtitle] {
        self.desktop
            .as_ref()
            .map(|a| a.playback_navigation.subtitles.choices.as_slice())
            .unwrap_or_default()
    }
    pub(crate) fn addon_subtitle_status(&self) -> Option<&'static str> {
        let s = &self.desktop.as_ref()?.playback_navigation.subtitles;
        if s.attach.is_some() {
            Some("Loading subtitle…")
        } else if s.fetch.is_some() {
            Some("Looking for add-on subtitles…")
        } else {
            s.message
        }
    }
    pub(crate) fn addon_subtitle_selected(&self, index: usize) -> bool {
        self.desktop
            .as_ref()
            .is_some_and(|a| a.playback_navigation.subtitles.selected == Some(index))
            && self
                .output
                .playback
                .subtitle_tracks
                .iter()
                .any(|t| t.selected && t.external)
    }
    pub(crate) fn cancel_subtitle_request(&mut self) {
        if let Some(a) = self.desktop.as_mut() {
            let s = &mut a.playback_navigation.subtitles;
            s.attach = None;
            s.request = s.request.wrapping_add(1);
            s.selected = None;
            s.message = None;
        }
    }
    pub(crate) fn choose_addon_subtitle(&mut self, index: usize, cx: &mut Context<Self>) {
        self.local_sync.cancel();
        let Some(a) = self.desktop.as_mut() else { return };
        let s = &mut a.playback_navigation.subtitles;
        let (Some(choice), Some(transport)) = (s.choices.get(index), s.transport.clone()) else {
            return;
        };
        let raw = choice.url.clone();
        let (label, lang) = (choice.display.clone(), choice.language.clone());
        let episode = s.episode;
        let generation = s.generation;
        s.attach = None;
        s.request = s.request.wrapping_add(1);
        let request = s.request;
        s.message = None;
        let task = rt().spawn(transport.retrieve(raw, episode));
        let abort = task.abort_handle();
        let ui = cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, move |v, cx| {
                let Some(a) = v.desktop.as_mut() else { return };
                let s = &mut a.playback_navigation.subtitles;
                if s.generation != generation || s.request != request {
                    return;
                }
                s.attach = None;
                match result {
                    Ok(Ok(file)) => {
                        let accepted = v
                            .commands
                            .as_ref()
                            .is_some_and(|conn| conn.attach_caption(file, label, lang).is_ok());
                        if accepted {
                            s.selected = Some(index)
                        } else {
                            s.message = Some("The player couldn’t attach this subtitle.")
                        }
                    }
                    Ok(Err(message)) => s.message = Some(message),
                    Err(_) => s.message = Some("Subtitle loading stopped."),
                }
                cx.notify()
            });
        });
        s.attach = Some(Work { abort, _ui: ui });
        cx.notify()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferred_addon_filter_is_profile_scoped_and_keeps_unknown() {
        use crate::services::settings::PlaybackSetting;
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let primary = crate::services::library::test_profile_data(db.clone(), 1).unwrap();
        let other = crate::services::library::test_profile_data(db, 2).unwrap();
        let fixture = || {
            ["eng", "fra", "und"]
                .into_iter()
                .map(|lang| AddonSubtitle {
                    id: lang.into(),
                    url: format!("https://example.invalid/{lang}.srt"),
                    language: lang.into(),
                    display: lang.into(),
                    source: "Fixture".into(),
                    label: None,
                    title: None,
                })
                .collect::<Vec<_>>()
        };
        let updated = primary
            .set_native_playback(PlaybackSetting::SubtitleShowPreferred(true))
            .unwrap();
        assert!(!updated.can_filter_captions());
        assert_eq!(preferred_choices(&primary, fixture()).len(), 3);
        let updated = primary
            .set_native_playback(PlaybackSetting::SecondarySubtitle(Some("en")))
            .unwrap();
        assert!(updated.can_filter_captions()); // Off still allows a secondary list filter, not startup captions.
        let visible = preferred_choices(&primary, fixture());
        assert_eq!(
            visible.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(),
            ["eng", "und"]
        );
        assert_eq!(preferred_choices(&other, fixture()).len(), 3);
        let changed = primary
            .set_native_playback(PlaybackSetting::SubtitleStripSdh(true))
            .unwrap();
        assert!(changed.subtitle_strip_sdh);
        assert!(changed.subtitle_use_forced);
        assert!(
            !primary
                .set_native_playback(PlaybackSetting::SubtitleUseForced(false))
                .unwrap()
                .subtitle_use_forced
        );
        assert!(!other.native_playback_settings().unwrap().subtitle_strip_sdh);
    }
    #[test]
    fn only_actual_timed_subtitle_text_is_admitted() {
        use nuvio_addons::subtitles::SubtitleBody;
        let body = |bytes: &str| SubtitleBody {
            bytes: bytes.as_bytes().to_vec(),
            extension: "srt".into(),
        };
        assert!(stage(body("#EXTM3U\n/opt/private")).is_err());
        let file = stage(body("1\n00:00:01,000 --> 00:00:03,000\nCaption")).unwrap();
        assert_eq!(file.path().extension().unwrap(), "srt");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(file.as_file().metadata().unwrap().permissions().mode() & 0o077, 0);
        }
    }
}
