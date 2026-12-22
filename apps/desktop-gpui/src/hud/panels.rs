//! Native counterparts of controls.html's player-rail-modal and stream-info-modal.
use super::*;

use crate::player::SPEEDS;

const UNKNOWN: &str = "und";

fn subtitle_language_key(language: &str) -> String {
    let code = nuvio_core::languages::normalize_language_code(language);
    match code.as_deref() {
        None | Some("" | "und" | "unk" | "unknown") => UNKNOWN.to_owned(),
        Some("pt-br" | "es-419") => code.unwrap_or_default(),
        Some(key) => key.split('-').next().unwrap_or(UNKNOWN).to_owned(),
    }
}

fn visible_subtitle_language(language: &str, active: Option<&str>, preferred: &[String]) -> bool {
    preferred.is_empty()
        || language == UNKNOWN
        || active == Some(language)
        || preferred
            .iter()
            .any(|target| subtitle_language_key(target) == language)
}

#[cfg(test)]
#[test]
fn preferred_language_filter_keeps_active_and_unknown_but_not_unrelated() {
    let desired = vec!["en-US".to_owned(), "pt-BR".to_owned()];
    let visible = |lang, current| visible_subtitle_language(&subtitle_language_key(lang), current, &desired);
    assert!(visible("eng", None));
    assert!(visible("pob", None));
    assert!(!visible("por", None));
    assert!(visible("unk", None));
    assert!(!visible("fra", None));
    assert!(visible("fra", Some("fr")));
    assert!(visible_subtitle_language("fr", None, &[]));
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static SUBTITLE_PICKER_BOUNDS: std::cell::RefCell<std::collections::BTreeMap<(String,String), gpui::Bounds<gpui::Pixels>>>
        = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
impl Player {
    pub(crate) fn subtitle_picker_bounds(
        clear: bool,
    ) -> std::collections::BTreeMap<(String, String), gpui::Bounds<gpui::Pixels>> {
        SUBTITLE_PICKER_BOUNDS.with_borrow_mut(|b| if clear { std::mem::take(b) } else { b.clone() })
    }
}

enum Selection {
    Command(Command),
    Language(String),
    Addon(usize),
    Chapter(i64),
}

struct Choice {
    label: String,
    selected: bool,
    selection: Selection,
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static TRACK_FIXTURE_BOUNDS: std::cell::RefCell<std::collections::BTreeMap<(&'static str, usize), gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(crate) fn track_fixture_bounds(list: &'static str, index: usize) -> Option<gpui::Bounds<gpui::Pixels>> {
    TRACK_FIXTURE_BOUNDS.with_borrow_mut(|bounds| bounds.remove(&(list, index)))
}

fn list(
    id: &'static str,
    choices: Vec<Choice>,
    height: f32,
    empty: &'static str,
    cx: &Context<Player>,
) -> Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .max_h(px(height))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .py(px(8.))
        .gap(px(6.))
        .when(choices.is_empty(), |list| {
            list.child(
                row()
                    .justify_center()
                    .text_sm()
                    .h(px(42.))
                    .text_color(rgba(0xffffff99))
                    .child(empty),
            )
        })
        .children(choices.into_iter().enumerate().map(|(index, item)| {
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let marker = item.label.clone();
            let item = row()
                .id((id, index))
                .role(Role::Button)
                .tab_stop(true)
                .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)))
                .aria_label(item.label.clone())
                .cursor_pointer()
                .flex_none()
                .h(px(42.))
                .px(px(13.))
                .gap(px(8.))
                .rounded(px(12.))
                .text_size(px(16.))
                .line_height(px(20.))
                .child(div().flex_1().min_w_0().truncate().child(item.label))
                .when(item.selected, |row| {
                    row.bg(rgb(0xf5f5f5))
                        .text_color(rgb(0x0d0d0d))
                        .font_weight(FontWeight::BOLD)
                        .child(icon("icon-check", 18.).text_color(rgb(0x0d0d0d)))
                })
                .when(!item.selected, |row| {
                    row.text_color(rgba(0xffffffe6)).hover(|s| s.bg(rgba(0xf5f5f557)))
                })
                .on_click(cx.listener(move |view, _, window, cx| {
                    cx.stop_propagation();
                    match &item.selection {
                        Selection::Language(lang) => view.subtitle_language = Some(lang.clone()),
                        Selection::Addon(i) => view.choose_addon_subtitle(*i, cx),
                        Selection::Chapter(ms) => {
                            if !view.party_timeline_locked() && view.has_playback_chapters() {
                                view.send(Command::SeekTo(*ms));
                                view.panel = None;
                                view.focus.focus(window, cx);
                            }
                        }
                        Selection::Command(cmd) => {
                            if matches!(cmd, Command::Subtitle(_)) {
                                view.cancel_subtitle_request();
                            }
                            if let Command::Speed(speed) = cmd {
                                view.set_speed(*speed, cx);
                            } else {
                                view.send(*cmd);
                            }
                            // The subtitles panel stays, to try another one or change the style.
                            if !matches!(cmd, Command::Subtitle(_) | Command::ApplySubtitleCue(..)) {
                                view.panel = None;
                            }
                        }
                    }
                    view.interact(cx);
                }));
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let item = item.relative().child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        TRACK_FIXTURE_BOUNDS.with_borrow_mut(|map| {
                            map.insert((id, index), bounds);
                        })
                    },
                )
                .absolute()
                .inset_0(),
            );
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let item = item.when(matches!(id, "Languages" | "Subtitles"), |row| {
                row.relative().child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, _, _| {
                            SUBTITLE_PICKER_BOUNDS.with_borrow_mut(|b| {
                                b.insert((id.to_owned(), marker.clone()), bounds);
                            });
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            });
            item
        }))
}

impl Player {
    fn subtitles(&self, width: f32, height: f32, cx: &Context<Self>) -> Stateful<Div> {
        let tracks = &self.output.playback.subtitle_tracks;
        let addon = self.addon_subtitles();
        let selected = tracks.iter().find(|t| t.selected);
        let language_key = subtitle_language_key;
        let preferred = self.playback_caption_languages();
        let selected_language = selected.map(|track| language_key(&track.language));
        let visible =
            |language: &str| visible_subtitle_language(language, selected_language.as_deref(), preferred);
        let display = |language: &str| {
            nuvio_core::languages::language_label(language)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if language == UNKNOWN {
                        "Unknown".to_owned()
                    } else {
                        language.to_owned()
                    }
                })
        };
        let current = self
            .subtitle_language
            .clone()
            .filter(|language| visible(language))
            .or_else(|| selected_language.clone())
            .or_else(|| {
                tracks
                    .iter()
                    .filter(|t| !t.external)
                    .map(|t| language_key(&t.language))
                    .find(|key| visible(key))
            })
            .or_else(|| {
                addon
                    .iter()
                    .map(|t| language_key(&t.language))
                    .find(|key| visible(key))
            });
        let mut languages = vec![Choice {
            label: crate::locale::tr(cx, "compose_action_off", "Off").into(),
            selected: selected.is_none(),
            selection: Selection::Command(Command::Subtitle(-1)),
        }];
        let mut seen = std::collections::HashSet::new();
        let mut lines = vec![];
        for track in tracks.iter().filter(|t| !t.external) {
            let language = language_key(&track.language);
            if !visible(&language) {
                continue;
            }
            let active = current.as_ref() == Some(&language);
            if seen.insert(language.clone()) {
                languages.push(Choice {
                    label: display(&language),
                    selected: active && (selected.is_some() || self.subtitle_language.is_some()),
                    selection: Selection::Language(language.to_owned()),
                });
            }
            if active && let Ok(id) = track.id.parse() {
                lines.push(Choice {
                    label: track.label.clone(),
                    selected: track.selected,
                    selection: Selection::Command(Command::Subtitle(id)),
                });
            }
        }
        for (i, t) in addon.iter().enumerate() {
            let language = language_key(&t.language);
            if !visible(&language) {
                continue;
            }
            let active = current.as_ref() == Some(&language);
            if seen.insert(language.clone()) {
                languages.push(Choice {
                    label: display(&language),
                    selected: active && (selected.is_some() || self.subtitle_language.is_some()),
                    selection: Selection::Language(language.to_owned()),
                });
            }
            if active {
                lines.push(Choice {
                    label: t.display.clone(),
                    selected: self.addon_subtitle_selected(i),
                    selection: Selection::Addon(i),
                });
            }
        }
        let list_height = height.max(60.);
        let (left, right, side) = if width >= DESKTOP {
            (200., 300., 280.)
        } else {
            (180., 260., 260.)
        };
        let title = |key, fallback: &'static str| {
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgba(0xffffff99))
                .child(crate::locale::tr(cx, key, fallback))
        };
        let inner = (list_height - 20.).max(42.);
        let none = crate::locale::tr(cx, "compose_player_none", "None");
        let style = selected.and_then(|_| self.caption_style(inner, cx));
        div()
            .id("subtitle-rails")
            .flex()
            .gap(px(14.))
            .h(px(list_height))
            .overflow_x_scroll()
            .child(
                div()
                    .flex_none()
                    .w(px(left))
                    .child(title("compose_player_languages", "Languages"))
                    .child(list("Languages", languages, inner, none, cx)),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(right))
                    .child(title("compose_player_subtitles", "Subtitles"))
                    .child(list("Subtitles", lines, inner, none, cx))
                    .when_some(self.addon_subtitle_status(), |d, status| {
                        d.child(div().text_sm().text_color(rgba(0xffffff99)).child(status))
                    })
                    // Without a subtitle there is no style column to hold it.
                    .when(style.is_none(), |rail| rail.children(self.local_sync_button(cx))),
            )
            .children(style.map(|style| {
                div()
                    .flex_none()
                    .w(px(side))
                    .child(title("compose_player_style", "Style"))
                    .child(style)
            }))
    }

    /// Aligning a subtitle file of this computer to the video's own subtitles.
    fn local_sync_button(&self, cx: &Context<Self>) -> Option<Div> {
        self.local_sync.media.as_ref()?;
        Some(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .child(caption_style::panel_button(
                    "caption-align-local",
                    "Align local SRT to embedded subtitle timing",
                    "Align local SRT…",
                    false,
                    cx,
                    |v, cx| v.pick_local_sync(cx),
                ))
                .when_some(self.local_sync.message, |column, label| {
                    column.child(div().text_size(px(13.)).text_color(rgba(0xffffff99)).child(label))
                }),
        )
    }

    /// The line spoken now sets the delay of an external subtitle.
    pub(super) fn caption_sync_section(&self, cx: &Context<Self>) -> Option<Div> {
        let external = !self.output.subtitles_hidden
            && self
                .output
                .playback
                .subtitle_tracks
                .iter()
                .any(|track| track.selected && track.external);
        let local = self.local_sync_button(cx);
        if !external && local.is_none() {
            return None;
        }
        let capture = crate::locale::tr(cx, "compose_player_capture_line", "Capture");
        let cues = self
            .output
            .subtitle_cue_capture
            .as_ref()
            .filter(|_| external)
            .map(|capture| {
                let choices = capture
                    .cues
                    .iter()
                    .map(|cue| Choice {
                        label: format!("{} · {}", cue.time_label, cue.text.replace('\n', " ")),
                        selected: false,
                        selection: Selection::Command(Command::ApplySubtitleCue(capture.id, cue.index)),
                    })
                    .collect();
                list(
                    "caption-captured-cues",
                    choices,
                    136.,
                    "No readable subtitle lines. Captions must be no larger than 256 KiB.",
                    cx,
                )
                .w_full()
            });
        Some(
            caption_style::section(crate::locale::tr(cx, "compose_player_auto_sync", "Auto Sync"))
                .when(external, |section| {
                    section.child(caption_style::panel_button(
                        "caption-capture-cue",
                        capture,
                        capture,
                        false,
                        cx,
                        |v, _| v.send(Command::CaptureSubtitleCue),
                    ))
                })
                .children(cues)
                .children(local),
        )
    }

    fn info(&self) -> Div {
        use crate::player::video_diagnostics::Decoder;
        let video = &self.output.video;
        let decode = match &video.decoder {
            Decoder::Unknown => "Unknown".into(),
            Decoder::Software => "Software".into(),
            Decoder::Hardware(name) => format!("Hardware reported ({name})"),
        };
        let dims = video.decoded_size.map(|[w, h]| format!("{w} × {h}"));
        let field = |key: &'static str, value: Option<&str>| {
            div()
                .min_w_0()
                .flex()
                .gap_2()
                .flex_wrap()
                .child(div().text_color(rgba(0xffffff99)).child(key))
                .child(div().child(value.unwrap_or("Unknown").to_owned()))
        };
        let heading = |label: &'static str| {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(12.))
                .line_height(px(16.))
                .mb(px(4.))
                .text_color(rgba(0xffffff80))
                .child(label)
        };
        div()
            .absolute()
            .left(px(44.))
            .right(px(44.))
            .bottom(px(20.))
            .text_size(px(16.))
            .line_height(px(20.))
            .child(heading("VIDEO"))
            .child(field("Codec", video.codec.as_deref()))
            .child(field("Decoded resolution", dims.as_deref()))
            .child(field("Video decoding", Some(&decode)))
            .child(field("Decoded pixel format", video.pixel_format.as_deref()))
            .when_some(video.hardware_pixel_format.as_deref(), |v, format| {
                v.child(field("Hardware pixel format", Some(format)))
            })
            .child(
                row()
                    .gap_4()
                    .flex_wrap()
                    .child(field("Transfer", video.transfer.as_deref()))
                    .child(field("Primaries", video.primaries.as_deref()))
                    .child(field("Matrix", video.matrix.as_deref()))
                    .child(field("Range", video.range.as_deref())),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_size(px(13.))
                    .text_color(rgba(0xffffffb0))
                    .child("Color values are reported by mpv and may be inferred."),
            )
            .child(div().text_size(px(13.)).text_color(rgba(0xffffffb0)).child(
                "Presentation: software frame conversion and GPUI atlas upload. Display HDR: not verified.",
            ))
            .when(
                video.audio_codec.is_some() || video.audio_channels.is_some(),
                |panel| {
                    let channels = video.audio_channels.map(|n| n.to_string());
                    panel
                        .child(div().mt(px(10.)).child(heading("AUDIO")))
                        .child(field("Codec", video.audio_codec.as_deref()))
                        .child(field("Channels", channels.as_deref()))
                },
            )
    }

    pub(super) fn choices(&self, panel: Panel, width: f32, height: f32, cx: &Context<Self>) -> Stateful<Div> {
        let info = panel == Panel::Info;
        let overlay = div()
            .id("overlay")
            .absolute()
            .size_full()
            .occlude()
            .bg(rgba(0x00000057))
            .child(div().absolute().size_full().bg(linear_gradient(
                90.,
                linear_color_stop(rgba(0x000000e0), 0.),
                linear_color_stop(rgba(0), if info { 1. } else { 0.82 }),
            )))
            .child(div().absolute().size_full().bg(linear_gradient(
                if info { 0. } else { 180. },
                linear_color_stop(rgba(0x00000099), 0.),
                linear_color_stop(rgba(0), 1.),
            )))
            .on_click(cx.listener(|view, _, _, cx| {
                view.panel = None;
                view.interact(cx);
                cx.stop_propagation();
            }));
        if info {
            return overlay.child(self.info());
        }
        let state = &self.output.playback;
        let title = match panel {
            Panel::Audio => crate::locale::tr(cx, "compose_player_audio_tracks", "Audio Tracks"),
            Panel::Speed => crate::locale::tr(cx, "compose_player_speed", "Playback speed"),
            Panel::Subtitles => crate::locale::tr(cx, "compose_player_subtitles", "Subtitles"),
            Panel::Chapters => crate::locale::tr(cx, "compose_player_chapters", "Chapters"),
            Panel::Info => unreachable!(),
        };
        let narrow = width < DESKTOP;
        let short = height <= 680.;
        let left = if narrow {
            24.
        } else {
            (width * 0.04).clamp(28., 52.)
        };
        let top = if short {
            24.
        } else if narrow {
            28.
        } else {
            left
        };
        let clearance = metrics(width).bottom + 90.;
        let bottom = if short || narrow {
            clearance
        } else {
            clearance.max((height * 0.11).clamp(64., 124.))
        };
        let heading = if short { 38. } else { 46. };
        let available = (height - top - bottom - heading).max(64.);
        let max_width = width - 2. * left;
        let w = if panel == Panel::Subtitles {
            // `style-visible`: the style column only shows with a subtitle on.
            let styled = self.captions.is_some() && state.subtitle_tracks.iter().any(|track| track.selected);
            match (narrow, styled) {
                (true, false) => 454.,
                (false, false) => 514.,
                (true, true) => 728.,
                (false, true) => 808.,
            }
        } else {
            444.
        };
        let sheet = div()
            .absolute()
            .left(px(left))
            .bottom(px(bottom))
            .w(px(max_width.min(w)))
            .child(
                div()
                    .h(px(heading))
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(if short { 24. } else { 28. }))
                    .line_height(px(if short { 30. } else { 34. }))
                    .child(title),
            );
        if panel == Panel::Subtitles {
            return overlay.child(sheet.child(self.subtitles(width, available, cx)));
        }
        if panel == Panel::Chapters {
            use nuvio_player::chapters::index_at;
            if self.party_timeline_locked() {
                return overlay.child(sheet.child(div().child("Only the party host can select chapters.")));
            }
            let chapters = &self.output.chapters;
            let position = index_at(chapters, state.position_ms);
            let choices = chapters
                .iter()
                .enumerate()
                .map(|(index, chapter)| {
                    let seconds = chapter.start_ms / 1000;
                    Choice {
                        label: format!(
                            "{:02}:{:02}  {}",
                            seconds / 60,
                            seconds % 60,
                            chapter.title.as_deref().unwrap_or("Chapter")
                        ),
                        selected: i32::try_from(index).ok() == Some(position),
                        selection: Selection::Chapter(chapter.start_ms),
                    }
                })
                .collect();
            return overlay.child(sheet.child(list(
                "chapter-choices",
                choices,
                available,
                "No chapters available",
                cx,
            )));
        }
        let choices = if panel == Panel::Audio {
            state
                .audio_tracks
                .iter()
                .filter_map(|track| {
                    Some(Choice {
                        label: track.label.clone(),
                        selected: track.selected,
                        selection: Selection::Command(Command::Audio(track.id.parse().ok()?)),
                    })
                })
                .collect()
        } else {
            SPEEDS
                .iter()
                .map(|&speed| Choice {
                    label: format!("{speed}x"),
                    selected: state.speed == speed as f32,
                    selection: Selection::Command(Command::Speed(speed)),
                })
                .collect()
        };
        overlay.child(sheet.child(list(
            "tracks",
            choices,
            available,
            "No audio tracks available",
            cx,
        )))
    }
}
