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

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static CUE_BUTTONS: std::cell::RefCell<[Option<gpui::Bounds<gpui::Pixels>>; 2]> = const {
        std::cell::RefCell::new([None, None])
    };
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
fn cue_anchor(index: usize) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, _, _| CUE_BUTTONS.with_borrow_mut(|values| values[index] = Some(bounds)),
    )
    .absolute()
    .inset_0()
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(crate) fn cue_button_center(index: usize) -> gpui::Point<gpui::Pixels> {
    let b = CUE_BUTTONS
        .with_borrow_mut(|values| values[index].take())
        .expect("visible cue button");
    gpui::point(b.origin.x + b.size.width / 2., b.origin.y + b.size.height / 2.)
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
                .when(
                    cfg!(all(test, feature = "offscreen-fixtures", target_os = "linux"))
                        && id == "caption-captured-cues"
                        && index == 0,
                    |row| {
                        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                        let row = row.relative().child(cue_anchor(1));
                        row
                    },
                )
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
                            view.panel = None;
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
    fn subtitles(&self, width: f32, height: f32, cx: &Context<Self>) -> Div {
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
            label: "Off".into(),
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
        let timing = height >= 108. && tracks.iter().any(|t| t.selected);
        let local = self.local_sync.media.is_some();
        let capture_available = timing
            && height >= 148.
            && !self.output.subtitles_hidden
            && selected.is_some_and(|track| track.external);
        let capture = self
            .output
            .subtitle_cue_capture
            .as_ref()
            .filter(|_| capture_available);
        let cue_height = if capture.is_some() {
            (height - 156.).clamp(48., 136.)
        } else {
            0.
        };
        let list_height =
            (height - cue_height - if timing { 50. } else { 0. } - if local { 44. } else { 0. }).max(60.);
        let left = if width >= DESKTOP { 200. } else { 180. };
        let right = if width >= DESKTOP { 300. } else { 260. };
        let column = |title: &'static str, w: f32, choices| {
            div()
                .min_w_0()
                .w(px(w))
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgba(0xffffff99))
                        .child(title),
                )
                .child(list(title, choices, (list_height - 20.).max(42.), "None", cx))
        };
        let tracks_layout = div()
            .flex()
            .gap(px(14.))
            .h(px(list_height))
            .child(column("Languages", left, languages))
            .child(
                div()
                    .child(column("Subtitles", right, lines))
                    .when_some(self.addon_subtitle_status(), |d, status| {
                        d.child(div().text_sm().text_color(rgba(0xffffff99)).child(status))
                    }),
            );
        div()
            .flex()
            .flex_col()
            .h(px(height))
            .child(tracks_layout)
            .when(local, |panel| {
                panel.child(
                    row()
                        .gap_2()
                        .h(px(44.))
                        .flex_none()
                        .text_size(px(13.))
                        .child(
                            button(
                                "caption-align-local",
                                "Align local SRT to embedded subtitle timing",
                                cx,
                                |v, _, cx| {
                                    cx.stop_propagation();
                                    v.pick_local_sync(cx);
                                },
                            )
                            .h(px(34.))
                            .px_3()
                            .tab_stop(true)
                            .bg(rgba(0xffffff21))
                            .child("Align local SRT…"),
                        )
                        .when_some(self.local_sync.message, |row, label| {
                            row.child(div().text_color(rgba(0xffffff99)).truncate().child(label))
                        }),
                )
            })
            .when(timing, |panel| {
                let action = |id, label, name, command| {
                    button(id, name, cx, move |v, _, cx| {
                        cx.stop_propagation();
                        v.send(command);
                    })
                    .h(px(34.))
                    .min_w(px(36.))
                    .px_3()
                    .tab_stop(true)
                    .focus(|style| style.border_1().border_color(rgb(0xf5f5f5)))
                    .bg(rgba(0xffffff21))
                    .child(label)
                };
                panel.child(
                    row()
                        .gap_2()
                        .h(px(50.))
                        .flex_none()
                        .text_size(px(13.))
                        .child("Subtitle Delay")
                        .child(action(
                            "caption-time-less",
                            "−",
                            "Show subtitles 100 ms earlier",
                            Command::SubtitleDelayBy(-100),
                        ))
                        .child(
                            div()
                                .w(px(59.))
                                .text_center()
                                .child(format!("{:+.3}s", self.output.subtitle_delay_ms as f64 / 1000.)),
                        )
                        .child(action(
                            "caption-time-more",
                            "+",
                            "Show subtitles 100 ms later",
                            Command::SubtitleDelayBy(100),
                        ))
                        .child(action(
                            "caption-time-reset",
                            "Reset",
                            "Reset subtitle timing",
                            Command::ResetSubtitleDelay,
                        ))
                        .when(capture_available, |row| {
                            row.child(
                                button("caption-capture-cue", "Capture subtitle time", cx, |v, _, cx| {
                                    cx.stop_propagation();
                                    v.send(Command::CaptureSubtitleCue);
                                    v.interact(cx);
                                })
                                .h(px(34.))
                                .px_3()
                                .tab_stop(true)
                                .bg(rgba(0xffffff21))
                                .child("Capture")
                                .when(
                                    cfg!(all(test, feature = "offscreen-fixtures", target_os = "linux")),
                                    |button| {
                                        #[cfg(all(
                                            test,
                                            feature = "offscreen-fixtures",
                                            target_os = "linux"
                                        ))]
                                        let button = button.relative().child(cue_anchor(0));
                                        button
                                    },
                                ),
                            )
                        }),
                )
            })
            .when_some(capture, |panel, capture| {
                let choices = capture
                    .cues
                    .iter()
                    .map(|cue| Choice {
                        label: format!("{} · {}", cue.time_label, cue.text.replace('\n', " ")),
                        selected: false,
                        selection: Selection::Command(Command::ApplySubtitleCue(capture.id, cue.index)),
                    })
                    .collect();
                panel.child(list(
                    "caption-captured-cues",
                    choices,
                    cue_height,
                    "No readable subtitle lines. Captions must be no larger than 256 KiB.",
                    cx,
                ))
            })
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
            Panel::Audio => "Audio Tracks",
            Panel::Speed => "Playback Speed",
            Panel::Subtitles => "Subtitles",
            Panel::Chapters => "Chapters",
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
            if narrow { 454. } else { 514. }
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
