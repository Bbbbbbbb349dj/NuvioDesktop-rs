use super::*;
use gpui::{FontWeight, Stateful, rgba};
use std::collections::{BTreeMap, BTreeSet};

fn icon(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    symbol: &'static str,
    cx: &Context<Player>,
    handler: impl Fn(&mut Player, &mut gpui::Window, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let control = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .size(px(48.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(0xf7f7f8))
        .hover(|s| s.bg(rgb(0x2a2a2b)).rounded_full())
        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)).rounded_full())
        .child(action_glyph(symbol))
        .on_click(cx.listener(move |v, _, w, cx| {
            cx.stop_propagation();
            handler(v, w, cx)
        }));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let control = if symbol == "overflow" {
        control.relative().child(
            gpui::canvas(|_, _, _| (), |b, _, _, _| TEST_ACTION.set(Some(b)))
                .absolute()
                .inset_0(),
        )
    } else {
        control
    };
    control
}

fn action_glyph(symbol: &'static str) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let color = w.text_style().color;
            let mut rect = |x: f32, y: f32, width: f32, height: f32| {
                let origin = bounds.origin + gpui::point(px(x), px(y));
                w.paint_quad(gpui::fill(
                    gpui::Bounds::new(origin, gpui::size(px(width), px(height))),
                    color,
                ));
            };
            match symbol {
                "folder" => {
                    rect(3., 7., 18., 13.);
                    rect(3., 5., 8., 3.);
                }
                "back" => {
                    rect(5., 11., 15., 1.5);
                    for i in 0..7 {
                        rect(4. + i as f32, 11. - i as f32, 1.5, 1.5);
                        rect(4. + i as f32, 11. + i as f32, 1.5, 1.5);
                    }
                }
                "play" => {
                    for i in 0..8 {
                        let v = i as f32;
                        rect(8. + v, 7. + v * 0.62, 1.35, 10. - v * 1.24);
                    }
                }
                "trash" => {
                    rect(7., 8., 10., 1.4);
                    rect(9., 5., 6., 1.4);
                    rect(8., 10., 1.4, 9.);
                    rect(14.5, 10., 1.4, 9.);
                    rect(8., 18., 8., 1.4);
                }
                "info" => {
                    rect(11.25, 7., 1.5, 1.5);
                    rect(11.25, 10., 1.5, 6.5);
                    rect(7., 5.5, 10., 1.1);
                    rect(7., 17.4, 10., 1.1);
                    rect(5.5, 7., 1.1, 10.);
                    rect(17.4, 7., 1.1, 10.);
                }
                "pause" => {
                    rect(8., 6., 2.5, 12.);
                    rect(14., 6., 2.5, 12.);
                }
                "clapper" => {
                    rect(4., 9., 16., 9.);
                    for x in [4., 9., 14.] {
                        for i in 0..4 {
                            rect(x + i as f32, 5. + i as f32, 2.4, 1.2);
                        }
                    }
                }
                "chevron" => {
                    for i in 0..5 {
                        let v = i as f32;
                        rect(10. + v, 7. + v, 1.6, 1.6);
                        rect(10. + v, 15. - v, 1.6, 1.6);
                    }
                }
                "overflow" => {
                    for y in [4.5, 10.5, 16.5] {
                        rect(10.5, y, 3., 3.)
                    }
                }
                "⛶" => {
                    for (x, y) in [(1., 1.), (15., 1.), (1., 21.), (15., 21.)] {
                        rect(x, y, 8., 1.5)
                    }
                    for (x, y) in [(1., 1.), (21.5, 1.), (1., 15.), (21.5, 15.)] {
                        rect(x, y, 1.5, 7.5)
                    }
                }
                "▦" => {
                    for (x, y) in [(3., 3.), (13., 3.), (3., 13.), (13., 13.)] {
                        rect(x, y, 8., 8.)
                    }
                }
                "▤" => {
                    for y in [4., 11., 18.] {
                        rect(3., y, 18., 3.)
                    }
                }
                "⤓" => {
                    rect(9., 3., 6., 8.);
                    rect(6., 10., 12., 2.);
                    rect(8., 12., 8., 2.);
                    rect(10., 14., 4., 2.);
                    rect(5., 19., 14., 2.)
                }
                _ => {
                    for x in [3., 10.5, 18.] {
                        rect(x, 10.5, 3., 3.)
                    }
                }
            }
        },
    )
    .size(px(24.))
}

pub(super) fn view(
    all: &[DownloadRow],
    limit: usize,
    series: Option<(&str, &str)>,
    active: bool,
    a: &Desktop,
    cx: &Context<Player>,
) -> Div {
    let rows = all
        .iter()
        .filter(|d| series.is_none_or(|(parent, _)| d.parent_kind == "series" && d.parent_id == parent))
        .collect::<Vec<_>>();
    let mut surface = col().gap_0().px(px(16.)).pt(px(10.)).pb(px(18.));
    let header = row()
        .h(px(48.))
        .justify_between()
        .child(
            row()
                .gap(px(8.))
                .child(
                    icon("downloads-back", "Back", "back", cx, |v, _, cx| v.back_screen(cx)).tab_stop(active),
                )
                .child(
                    div()
                        .text_size(px(if series.is_some() { 38.5 } else { 39. }))
                        .when(series.is_some(), |x| x.relative().top(px(-1.)))
                        .line_height(px(48.))
                        .font_weight(FontWeight::BOLD)
                        .child(
                            series
                                .map(|(_, title)| title.to_owned())
                                .unwrap_or_else(|| "Downloads".into()),
                        ),
                ),
        )
        .when(series.is_none(), |header| {
            header.child(
                row()
                    .gap(px(2.))
                    .child(
                        icon("downloads-full-screen", "Fullscreen", "⛶", cx, |_, w, _| {
                            w.toggle_fullscreen()
                        })
                        .tab_stop(active),
                    )
                    .child(
                        icon(
                            "downloads-directory",
                            "Open downloads folder",
                            "folder",
                            cx,
                            |v, _, cx| v.open_download_folder(cx),
                        )
                        .tab_stop(active),
                    ),
            )
        });
    surface = surface.child(header);
    if rows.is_empty() {
        if !a.loading {
            surface = surface.child(
                col()
                    .items_center()
                    .mt(px(120.))
                    .child(heading("No downloads yet"))
                    .child(muted("Downloaded movies and episodes appear here.")),
            );
        }
        return surface;
    }
    let total = rows
        .iter()
        .fold(0_i64, |sum, i| sum.saturating_add(i.downloaded.max(0)));
    let titles = rows.iter().map(|d| title_key(d)).collect::<BTreeSet<_>>().len();
    surface = surface.child(
        div()
            .mt(px(12.))
            .h(px(20.))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(rgb(0xb9bec6))
            .child(summary(
                if series.is_some() { rows.len() } else { titles },
                total,
                if series.is_some() { "episode" } else { "title" },
            )),
    );
    let mut rendered = 0;
    let cutoff = if series.is_some() { rows.len() } else { titles };
    if series.is_some() {
        for (season, entries) in seasons(&rows) {
            if rendered >= limit {
                break;
            }
            let bytes = entries
                .iter()
                .fold(0_i64, |sum, d| sum.saturating_add(d.downloaded.max(0)));
            surface = surface.child(section_header(
                season
                    .map(|n| {
                        if n == 0 {
                            "Specials".into()
                        } else {
                            format!("Season {n}")
                        }
                    })
                    .unwrap_or_else(|| "Other episodes".into()),
                Some(summary(entries.len(), bytes, "episode")),
            ));
            for (i, d) in entries.into_iter().take(limit - rendered).enumerate() {
                surface = surface.child(download_row(d, true, active, a, cx).mt(px(if i == 0 {
                    13.
                } else {
                    12.
                })));
                rendered += 1;
            }
        }
    } else {
        for (done, entries) in [false, true].map(|done| (done, groups(&rows, done))) {
            if entries.is_empty() || rendered >= limit {
                continue;
            }
            surface = surface.child(section_header(
                if done {
                    "Downloaded".into()
                } else {
                    "Active".into()
                },
                None,
            ));
            for entries in entries.into_iter().take(limit - rendered) {
                let d = entries[0];
                if is_series(d) {
                    let bytes = entries
                        .iter()
                        .fold(0_i64, |sum, d| sum.saturating_add(d.downloaded.max(0)));
                    surface =
                        surface.child(series_row(d, entries.len(), bytes, done, active, a, cx).mt(px(12.)));
                } else {
                    surface = surface.child(download_row(d, false, active, a, cx).mt(px(12.)));
                }
                rendered += 1;
            }
        }
    }
    if cutoff > limit && active {
        surface = surface.child(
            button("download-more", "Show more", cx, |v, cx| {
                if let Page::LibraryExtras(
                    Screen::Downloads(_, limit) | Screen::DownloadSeries(_, _, _, limit),
                ) = &mut v.app().page
                {
                    *limit = limit.saturating_add(40);
                }
                cx.notify()
            })
            .mt(px(12.)),
        );
    }
    surface
}

fn summary(n: usize, bytes: i64, kind: &str) -> String {
    format!(
        "{n} {kind}{} • {}",
        if n == 1 { "" } else { "s" },
        format_size(bytes)
    )
}

fn is_series(d: &DownloadRow) -> bool {
    d.parent_kind == "series" && !d.parent_id.is_empty()
}

fn title_key(d: &DownloadRow) -> (bool, &str) {
    (is_series(d), if is_series(d) { &d.parent_id } else { &d.id })
}

/// Preserve repository ordering for titles; an active episode moves its parent into Active.
fn groups<'a>(rows: &[&'a DownloadRow], completed: bool) -> Vec<Vec<&'a DownloadRow>> {
    let mut positions = BTreeMap::new();
    let mut ordered: Vec<Vec<&DownloadRow>> = Vec::new();
    for &d in rows {
        let i = *positions.entry(title_key(d)).or_insert_with(|| {
            ordered.push(Vec::new());
            ordered.len() - 1
        });
        ordered[i].push(d);
    }
    ordered
        .into_iter()
        .filter(|entries| entries.iter().all(|d| d.status == DownloadStatus::Completed) == completed)
        .collect()
}

fn seasons<'a>(rows: &[&'a DownloadRow]) -> Vec<(Option<i32>, Vec<&'a DownloadRow>)> {
    let mut ordered = BTreeMap::<_, Vec<_>>::new();
    for &d in rows {
        ordered
            .entry((d.season_number.is_none(), d.season_number))
            .or_default()
            .push(d);
    }
    ordered
        .into_iter()
        .map(|((_, season), mut entries)| {
            entries.sort_by_cached_key(|d| {
                (
                    d.episode_number.is_none(),
                    d.episode_number,
                    d.episode.as_deref().unwrap_or("").trim().to_lowercase(),
                    d.title.to_lowercase(),
                    &d.id,
                )
            });
            (season, entries)
        })
        .collect()
}

fn section_header(caption: String, meta: Option<String>) -> Div {
    let y = if meta.is_some() { 4. } else { 2. };
    row()
        .justify_between()
        .mt(px(17.))
        .h(px(20.))
        .line_height(px(20.))
        .text_size(px(13.))
        .relative()
        .top(px(y))
        .text_color(rgb(0x9ca0a6))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(caption),
        )
        .when_some(meta, |r, m| r.child(m))
}

fn series_row(
    d: &DownloadRow,
    count: usize,
    bytes: i64,
    completed: bool,
    active: bool,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let id = d.parent_id.clone();
    let name = d.title.clone();
    row()
        .id(gpui::SharedString::from(format!("downloaded-series:{}", id)))
        .role(Role::Button)
        .aria_label(format!("Open downloads for {name}"))
        .tab_index(0)
        .tab_stop(active)
        .cursor_pointer()
        .w_full()
        .h(px(72.))
        .gap(px(12.))
        .rounded(px(12.))
        .child(art(d, false, a))
        .child(
            col()
                .gap_0()
                .relative()
                .top(px(3.))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(17.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(name.clone()),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .text_color(rgb(0xb9bec6))
                        .child(format!(
                            "{} • {}",
                            if completed { "Series" } else { "Series · Active" },
                            summary(count, bytes, "episode")
                        )),
                ),
        )
        .child(
            div()
                .size(px(48.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(0x9ca0a6))
                .child(action_glyph("chevron")),
        )
        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)))
        .on_click(cx.listener(move |v, _, _, cx| {
            let a = v.app();
            if let Page::LibraryExtras(Screen::Downloads(rows, _)) = &a.page {
                let rows = rows.clone();
                a.navigate(
                    Page::LibraryExtras(Screen::DownloadSeries(rows, id.clone(), name.clone(), 40)),
                    true,
                );
                cx.notify();
            }
        }))
}

fn download_row(
    d: &DownloadRow,
    episode: bool,
    active: bool,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let completed = d.status == DownloadStatus::Completed;
    let title = if episode {
        episode_title(d)
    } else {
        d.title.clone()
    };
    let owned = a.download_queue.owns(&d.id);
    let running = owned && a.download_queue.running();
    let status = match d.status {
        DownloadStatus::Completed => {
            if d.parent_kind == "series" {
                "Series"
            } else {
                "Movie"
            }
        }
        DownloadStatus::Downloading if running => "Downloading",
        DownloadStatus::Downloading | DownloadStatus::Paused => "Paused",
        DownloadStatus::Failed => "Failed",
    };
    let written = format_size(d.downloaded);
    let bytes = if completed {
        written
    } else if let Some(total) = d.total.filter(|&n| n > 0) {
        format!("{written} / {}", format_size(total))
    } else {
        written
    };
    let mut copy = col()
        .gap_0()
        .when(!episode, |x| x.relative().top(px(3.)))
        .min_w_0()
        .flex_1()
        .child(
            div()
                .truncate()
                .text_size(px(if episode { 17.1 } else { 17. }))
                .line_height(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.clone()),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(rgb(0xb9bec6))
                .child(if episode && completed {
                    bytes
                } else {
                    format!("{status} • {bytes}")
                }),
        );
    if !completed && let Some(n) = d.total.filter(|&n| n > 0) {
        let portion = (d.downloaded as f32 / n as f32).clamp(0., 1.);
        copy = copy.child(
            div()
                .mt(px(5.))
                .w(px(180.))
                .h(px(3.))
                .rounded_full()
                .bg(rgb(0x383838))
                .child(
                    div()
                        .size_full()
                        .w(px(portion * 180.))
                        .rounded_full()
                        .bg(rgb(0xf0f0f0)),
                ),
        );
    }
    let more = d.clone();
    let context = d.clone();
    let play = d.id.clone();
    let mut line = row()
        .id(gpui::SharedString::from(format!("downloaded-item:{}", d.id)))
        .w_full()
        .h(px(if episode { 54. } else { 72. }))
        .gap(px(12.))
        .rounded(px(12.))
        .child(art(d, episode, a))
        .child(copy)
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |v, _, w, cx| v.open_download_actions(context.clone(), w, cx)),
        );
    if completed {
        line = line
            .role(Role::Button)
            .aria_label(format!("Play {title}"))
            .tab_index(0)
            .tab_stop(active)
            .cursor_pointer()
            .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)))
            .on_click(cx.listener(move |v, _, _, cx| v.play_download(play.clone(), cx)));
    } else if owned && active {
        let id = d.id.clone();
        line = line.child(button(
            gpui::SharedString::from(format!("transfer-toggle:{}", d.id)),
            if running {
                "Pause"
            } else if d.status == DownloadStatus::Failed {
                "Retry"
            } else {
                "Resume"
            },
            cx,
            move |v, cx| v.toggle_download(&id, cx),
        ));
    }
    line.child(
        icon(
            gpui::SharedString::from(format!("download-actions:{}", d.id)),
            format!("Actions for {title}"),
            "overflow",
            cx,
            move |v, w, cx| v.open_download_actions(more.clone(), w, cx),
        )
        .tab_stop(active)
        .text_color(rgb(0xb9bec6)),
    )
}

fn episode_title(d: &DownloadRow) -> String {
    match (
        d.episode_number,
        d.episode.as_deref().filter(|s| !s.trim().is_empty()),
    ) {
        (Some(n), Some(title)) => format!("E{n} • {title}"),
        (Some(n), None) => format!("Episode {n}"),
        (None, Some(title)) => title.to_owned(),
        (None, None) => "Episode".into(),
    }
}

fn art(d: &DownloadRow, episode: bool, a: &Desktop) -> Div {
    let (width, height) = if episode { (96., 54.) } else { (48., 72.) };
    let mut poster = div()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .rounded(px(12.))
        .overflow_hidden()
        .bg(rgb(if episode { 0x222222 } else { 0x1b1b1c }));
    let url = if episode {
        d.thumbnail.as_ref()
    } else {
        d.poster.as_ref()
    };
    if let Some((cache, url)) = a.data.as_ref().and_then(|d| d.images.clone()).zip(url) {
        return poster.child(a.artwork.panel(cache, url.clone(), 192, 12.).size_full());
    }
    let mut fallback = col()
        .size_full()
        .items_center()
        .gap_0()
        .pt(px(2.))
        .text_size(px(16.))
        .line_height(px(22.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0x9ca0a6));
    if episode {
        fallback = fallback.justify_center().child(action_glyph("clapper"));
    } else {
        let letters = d.title.chars().take(6).collect::<Vec<_>>();
        if is_series(d) {
            for (i, bound) in [(0, 1), (1, 3), (3, 4)] {
                let mut part = letters.iter().skip(i).take(bound - i).collect::<String>();
                if i == 3 && letters.len() > 4 {
                    part.push('…')
                }
                if !part.is_empty() {
                    fallback = fallback.child(part)
                }
            }
        } else {
            for glyph in letters.into_iter().take(2) {
                fallback = fallback.child(glyph.to_string())
            }
        }
    }
    poster = poster.child(fallback);
    poster
}

fn sheet_button(
    id: &'static str,
    text: &'static str,
    glyph: &'static str,
    cx: &Context<Player>,
    handler: impl Fn(&mut Player, &mut gpui::Window, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let control = row()
        .id(id)
        .role(Role::Button)
        .aria_label(text)
        .tab_index(0)
        .cursor_pointer()
        .h(px(56.))
        .gap(px(14.))
        .rounded(px(10.))
        .hover(|s| s.bg(rgb(0x242424)))
        .focus(|s| s.border_1().border_color(rgb(0xb9bec6)))
        .child(
            div()
                .size(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .bg(rgb(0x3c3c3c))
                .child(if glyph == "×" {
                    div().child(glyph)
                } else {
                    div().child(action_glyph(glyph))
                }),
        )
        .child(div().text_size(px(16.)).child(text))
        .on_click(cx.listener(move |v, _, w, cx| handler(v, w, cx)));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let control = if matches!(
        id,
        "download-delete-button" | "download-delete-confirm" | "download-start-over"
    ) {
        control.relative().child(
            gpui::canvas(
                |_, _, _| (),
                move |b, _, _, _| match id {
                    "download-delete-button" => TEST_DELETE.set(Some(b)),
                    "download-delete-confirm" => TEST_CONFIRM.set(Some(b)),
                    _ => TEST_RETRY.set(Some(b)),
                },
            )
            .absolute()
            .inset_0(),
        )
    } else {
        control
    };
    control
}

pub(super) fn can_delete(a: &Desktop, row: &DownloadRow) -> bool {
    crate::services::library::delete::SUPPORTED
        && (row.status == DownloadStatus::Completed
            || matches!(row.status, DownloadStatus::Paused | DownloadStatus::Failed)
                && !(a.download_queue.owns(&row.id) && a.download_queue.running()))
}

fn actions(d: &DownloadRow, a: &Desktop, cx: &Context<Player>) -> Div {
    let title = if is_series(d) {
        episode_title(d)
    } else {
        d.title.clone()
    };
    let details = match (d.provider.trim().is_empty(), d.downloaded > 0) {
        (true, _) => format_size(d.downloaded),
        (false, true) => format!("{} • {}", format_size(d.downloaded), d.provider),
        (false, false) => d.provider.clone(),
    };
    let mut view = col()
        .gap_0()
        .child(
            row()
                .h(px(98.))
                .gap(px(14.))
                .relative()
                .top(px(-5.))
                .child(art(d, false, a))
                .child(
                    col()
                        .gap_0()
                        .child(
                            div()
                                .text_size(px(19.25))
                                .line_height(px(26.))
                                .font_weight(FontWeight::BOLD)
                                .truncate()
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .line_height(px(18.))
                                .text_color(rgb(0x9ca0a6))
                                .truncate()
                                .child(details),
                        ),
                ),
        )
        .child(div().h(px(1.)).bg(rgb(0x202020)));
    let id = d.id.clone();
    if d.status == DownloadStatus::Completed {
        view = view.child(sheet_button(
            "download-action-play",
            "Play",
            "play",
            cx,
            move |v, w, cx| {
                if v.dismiss_download_modal(w, cx) {
                    v.play_download(id.clone(), cx)
                }
            },
        ));
    } else if a.download_queue.owns(&d.id) {
        let label = if a.download_queue.running() {
            "Pause"
        } else if d.status == DownloadStatus::Failed {
            "Retry"
        } else {
            "Resume"
        };
        view = view.child(sheet_button(
            "download-action-toggle",
            label,
            if label == "Pause" { "pause" } else { "play" },
            cx,
            move |v, w, cx| {
                if v.dismiss_download_modal(w, cx) {
                    v.toggle_download(&id, cx)
                }
            },
        ));
    } else {
        if matches!(d.status, DownloadStatus::Paused | DownloadStatus::Failed)
            && !d.parent_id.is_empty()
            && !nuvio_core::library::is_server_item_id(Some(&d.parent_id))
            && !a.download_queue.running()
        {
            view = view.child(sheet_button(
                "download-start-over",
                "Choose source to start over",
                "play",
                cx,
                move |v, w, cx| {
                    if v.dismiss_download_modal(w, cx) {
                        v.choose_fresh_download_source(id.clone(), cx)
                    }
                },
            ));
        }
        view = view.child(
            muted("A newly selected source starts at zero; it does not append to your old partial.").py_2(),
        );
    }
    if !d.parent_kind.is_empty() && !d.parent_id.is_empty() {
        let (kind, id) = (d.parent_kind.clone(), d.parent_id.clone());
        view = view.child(sheet_button(
            "download-action-details",
            "Go to details",
            "info",
            cx,
            move |v, w, cx| {
                if v.dismiss_download_modal(w, cx) {
                    v.open_details(kind.clone(), id.clone(), cx)
                }
            },
        ));
    }
    if can_delete(a, d) {
        let selected = d.clone();
        view = view.child(sheet_button(
            "download-delete-button",
            "Delete",
            "trash",
            cx,
            move |v, w, cx| v.open_download_confirmation(selected.clone(), w, cx),
        ));
    }
    if d.status != DownloadStatus::Completed && !a.download_queue.owns(&d.id) && d.parent_id.is_empty() {
        view = view.child(sheet_button(
            "download-dismiss",
            "Cancel",
            "×",
            cx,
            |v, w, cx| {
                v.dismiss_download_modal(w, cx);
            },
        ));
    }
    view
}

pub(in crate::desktop) fn downloads_overlay(a: &Desktop, cx: &Context<Player>) -> Option<Stateful<Div>> {
    let (content, confirm, focus) = match &a.page {
        Page::LibraryExtras(Screen::DownloadActions(item, f)) => (actions(item, a, cx), false, &f.sheet),
        Page::LibraryExtras(Screen::DeleteDownload(d, f)) => {
            let id = d.id.clone();
            (col().gap(px(12.)).p_2()
                .child(heading(format!("Delete {}?", if is_series(d){episode_title(d)}else{d.title.clone()})))
                .child(if d.status == DownloadStatus::Completed {
                    "This permanently removes the completed video from the managed Downloads folder on this device. It doesn’t remove the title from your library."
                } else {
                    "This removes the interrupted transfer and its managed incomplete file from this device. It doesn’t remove the title from your library."
                })
                .child(row().justify_end()
                    .child(sheet_button("download-delete-cancel","Cancel","×",cx,|v,w,cx|{v.dismiss_download_modal(w,cx);}))
                    .child(sheet_button("download-delete-confirm","Delete download","trash",cx,move|v,_,cx|v.confirm_download_delete(id.clone(),cx)))),true,&f.sheet)
        }
        _ => return None,
    };
    let panel = col()
        .id("download-modal-panel")
        .role(Role::Dialog)
        .tab_group()
        .tab_stop(false)
        .track_focus(focus)
        .aria_label(if confirm {
            "Confirm download deletion"
        } else {
            "Download actions"
        })
        .w_full()
        .max_w(px(if confirm { 500. } else { 620. }))
        .px(px(15.))
        .pb(px(15.))
        .pt(px(9.))
        .rounded(px(28.))
        .border_1()
        .border_color(rgb(0x383838))
        .bg(rgb(0x191919))
        .gap_0()
        .occlude()
        .when(!confirm, |p| {
            p.child(
                div()
                    .mx_auto()
                    .w(px(36.))
                    .h(px(4.))
                    .mb(px(10.))
                    .rounded_full()
                    .bg(rgb(0x383d3d)),
            )
        })
        .child(content);
    Some(
        div()
            .id("download-modal")
            .absolute()
            .inset_0()
            .occlude()
            .child(
                div()
                    .id("download-modal-scrim")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x0000008f))
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.dismiss_download_modal(w, cx);
                    })),
            )
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .right(px(10.))
                    .flex()
                    .justify_center()
                    .when(confirm, |s| s.top_0().bottom_0().items_center())
                    .when(!confirm, |s| s.bottom(px(10.)))
                    .child(panel),
            ),
    )
}

impl Player {
    fn open_download_actions(&mut self, d: DownloadRow, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if !matches!(
            self.app().page,
            Page::LibraryExtras(Screen::Downloads(..) | Screen::DownloadSeries(..))
        ) {
            return;
        }
        let focus = DownloadModalFocus::open(window, cx);
        self.app()
            .navigate(Page::LibraryExtras(Screen::DownloadActions(d, focus)), true);
        cx.notify();
    }
    fn open_download_folder(&mut self, cx: &mut Context<Self>) {
        let dir = crate::services::app_data_root().map(|root| root.join("downloads"));
        self.job(
            async move {
                let folder = dir?;
                if !std::fs::symlink_metadata(&folder).is_ok_and(|m| m.file_type().is_dir()) {
                    return Err("The managed Downloads folder is not available yet.".into());
                }
                Ok(folder)
            },
            cx,
            |_, folder, cx| cx.open_with_system(&folder),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(
        id: &str,
        parent_kind: &str,
        season: Option<i32>,
        ep: Option<i32>,
        status: DownloadStatus,
    ) -> DownloadRow {
        DownloadRow {
            id: id.into(),
            title: "Fixture".into(),
            episode: ep.map(|n| format!("Episode {n}")),
            season_number: season,
            episode_number: ep,
            parent_kind: parent_kind.into(),
            parent_id: "parent".into(),
            status,
            downloaded: 4,
            total: Some(4),
            provider: String::new(),
            thumbnail: None,
            poster: None,
        }
    }

    #[test]
    fn groups_series_by_parent_and_episode_not_title_or_movie_id() {
        let late = entry("s2e1", "series", Some(2), Some(1), DownloadStatus::Completed);
        let s1e2 = entry("s1e2", "series", Some(1), Some(2), DownloadStatus::Paused);
        let s1e1 = entry("s1e1", "series", Some(1), Some(1), DownloadStatus::Completed);
        let other = entry("unknown", "series", None, None, DownloadStatus::Completed);
        let movie = entry("parent", "movie", None, None, DownloadStatus::Completed);
        let rows = [&late, &s1e2, &s1e1, &movie, &other];
        let pending = groups(&rows, false);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].len(), 4);
        assert_eq!(groups(&rows, true)[0][0].id, "parent");
        let grouped = seasons(&pending[0]);
        assert_eq!(
            grouped.iter().map(|(season, _)| *season).collect::<Vec<_>>(),
            [Some(1), Some(2), None]
        );
        assert_eq!(
            grouped[0].1.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
            ["s1e1", "s1e2"]
        );
        assert_eq!(episode_title(&s1e2), "E2 • Episode 2");
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    pub(super) static TEST_RETRY: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
    pub(super) static TEST_ACTION: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
    pub(super) static TEST_DELETE: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
    pub(super) static TEST_CONFIRM: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
}
