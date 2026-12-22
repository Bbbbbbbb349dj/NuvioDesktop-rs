use super::*;
use crate::services::{Data, library::history::Record};
use gpui::{FontWeight, Stateful};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Source {
    #[default]
    All,
    Playback,
    Watched,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Media {
    #[default]
    All,
    Movies,
    Series,
}

#[derive(Default)]
pub(in crate::desktop) struct History {
    rows: Vec<Record>,
    source: Source,
    media: Media,
    oldest: bool,
    visible: usize,
    confirmation: Option<Record>,
}

impl History {
    #[cfg(all(test, feature = "offscreen-fixtures"))]
    pub(super) fn count(&self) -> usize {
        self.rows.len()
    }
    #[cfg(all(test, feature = "offscreen-fixtures"))]
    pub(super) fn awaiting_confirmation(&self) -> bool {
        self.confirmation.is_some()
    }
    #[cfg(all(test, feature = "offscreen-fixtures"))]
    pub(super) fn filtered_ids(&self) -> Vec<String> {
        self.shown()
            .into_iter()
            .map(|r| r.kind_and_id().1.to_owned())
            .collect()
    }
    fn shown(&self) -> Vec<&Record> {
        let mut rows = self
            .rows
            .iter()
            .filter(|r| {
                let (kind, _) = r.kind_and_id();
                let source = match self.source {
                    Source::All => true,
                    Source::Playback => matches!(r, Record::Progress(_)),
                    Source::Watched => matches!(r, Record::Watched(_)),
                };
                let media = match self.media {
                    Media::All => true,
                    Media::Movies => kind.eq_ignore_ascii_case("movie"),
                    Media::Series => nuvio_trackers::progress::is_series_like(kind, true),
                };
                source && media
            })
            .collect::<Vec<_>>();
        rows.sort_by_cached_key(|r| {
            (
                if self.oldest {
                    r.timestamp().saturating_neg()
                } else {
                    r.timestamp()
                },
                r.key(),
            )
        });
        rows.reverse();
        rows
    }

    pub(in crate::desktop) fn dismiss(&mut self, pending: bool) -> bool {
        if self.confirmation.is_none() {
            return false;
        }
        if !pending {
            self.confirmation = None
        }
        true
    }
}

fn selected(
    id: impl Into<gpui::ElementId>,
    label: &str,
    selected: bool,
    cx: &Context<Player>,
    handler: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    button(
        id,
        format!("{}{}", if selected { "✓ " } else { "" }, label),
        cx,
        handler,
    )
    .rounded_full()
    .bg(rgb(if selected { 0x2d2d2e } else { 0x1d1d21 }))
}

fn episode_label(r: &Record) -> Option<String> {
    let (season, episode) = r.season_and_episode();
    match (season, episode) {
        (Some(s), Some(e)) => Some(format!("S{s} E{e}")),
        (None, Some(e)) => Some(format!("Episode {e}")),
        _ => None,
    }
}

fn descriptor(r: &Record) -> String {
    let source = match r {
        Record::Progress(p) if p.is_completed => "Playback completed".into(),
        Record::Progress(p) if p.duration_ms > 0 => {
            let pct = ((p.last_position_ms.max(0) as f64 / p.duration_ms as f64) * 100.).clamp(0., 100.);
            format!("{pct:.0}% played")
        }
        Record::Progress(_) => "Playback progress".into(),
        Record::Watched(_) => "Marked watched".into(),
    };
    let elapsed = crate::services::now().saturating_sub(r.timestamp()).max(0) / 86_400_000;
    let when = match elapsed {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        2.. if r.timestamp() > 0 => format!("{elapsed} days ago"),
        _ => "Date unknown".into(),
    };
    episode_label(r)
        .or_else(|| match r {
            Record::Progress(p) => p.episode_title.clone(),
            _ => None,
        })
        .map_or_else(
            || format!("{source} • {when}"),
            |ep| format!("{ep} • {source} • {when}"),
        )
}

fn history_row(a: &Desktop, r: &Record, cx: &Context<Player>) -> Div {
    let key = gpui::SharedString::from(r.key());
    let mut poster = div()
        .w(px(45.))
        .h(px(67.))
        .flex_none()
        .rounded(px(9.))
        .overflow_hidden()
        .bg(rgb(0x232326));
    if let Some((cache, url)) = a.data.as_ref().and_then(|d| d.images.clone()).zip(r.poster()) {
        poster = poster.child(a.artwork.panel(cache, url.to_owned(), 135, 9.).size_full());
    } else {
        poster = poster.child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.))
                .text_color(rgb(0x9ca0a6))
                .child(r.title().chars().next().unwrap_or('·').to_string()),
        );
    }
    let (kind, id) = r.kind_and_id();
    let (kind, id) = (kind.to_owned(), id.to_owned());
    let remove = r.clone();
    row()
        .gap(px(12.))
        .py_2()
        .px_3()
        .rounded(px(12.))
        .bg(rgb(0x18181a))
        .child(poster)
        .child(
            col()
                .gap_0()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(r.title().to_owned()),
                )
                .child(muted(descriptor(r)).truncate()),
        )
        .when(!id.is_empty() && !kind.is_empty(), |r| {
            r.child(button(
                gpui::SharedString::from(format!("history-details:{key}")),
                "Details",
                cx,
                move |v, cx| v.open_details(kind.clone(), id.clone(), cx),
            ))
        })
        .child(button(
            gpui::SharedString::from(format!("history-remove:{key}")),
            if matches!(r, Record::Watched(_)) {
                "Unmark…"
            } else {
                "Remove…"
            },
            cx,
            move |v, cx| {
                v.app().history.confirmation = Some(remove.clone());
                cx.notify()
            },
        ))
}

pub(in crate::desktop) fn render(a: &Desktop, cx: &Context<Player>) -> Div {
    let h = &a.history;
    if let Some(target) = &h.confirmation {
        let r = target.clone();
        let is_mark = matches!(target, Record::Watched(_));
        return col().max_w(px(580.)).p_4().rounded(px(16.)).bg(rgb(0x18181a))
            .child(heading(if is_mark{"Remove watched mark?"}else{"Remove playback progress?"}))
            .child(format!("{}{}",target.title(),episode_label(target).map(|p|format!(" · {p}")).unwrap_or_default()))
            .child(muted(if is_mark {
                "This removes the selected watched mark from this profile on this device. Saved titles, playback progress and provider history are unchanged."
            } else {
                "This clears only the selected playback record for this profile on this device. Its resume position will be lost. Watched marks and saved titles are unchanged."
            }))
            .child(row().child(button("history-cancel","Cancel",cx,|v,cx|{
                let a=v.app();
                if a.history.dismiss(a.loading){cx.notify()}
            })).child(button("history-confirm",if is_mark{"Remove watched mark"}else{"Remove playback progress"},cx,
                move|v,cx|v.confirm_history_removal(r.clone(),cx))));
    }
    let mut surface = col()
        .child(heading("Watch history"))
        .child(muted("Activity stored for this profile on this device."));
    let mut source = row().flex_wrap();
    for (i, (value, label)) in [
        (Source::All, "All activity"),
        (Source::Playback, "Playback"),
        (Source::Watched, "Watched"),
    ]
    .into_iter()
    .enumerate()
    {
        source = source.child(selected(
            ("history-source", i),
            label,
            h.source == value,
            cx,
            move |v, cx| {
                let h = &mut v.app().history;
                h.source = value;
                h.visible = 0;
                cx.notify()
            },
        ));
    }
    surface = surface.child(source);
    let mut media = row().flex_wrap();
    for (i, (value, label)) in [
        (Media::All, "All types"),
        (Media::Movies, "Movies"),
        (Media::Series, "Series"),
    ]
    .into_iter()
    .enumerate()
    {
        media = media.child(selected(
            ("history-media", i),
            label,
            h.media == value,
            cx,
            move |v, cx| {
                let h = &mut v.app().history;
                h.media = value;
                h.visible = 0;
                cx.notify()
            },
        ));
    }
    surface = surface.child(media.child(button(
        "history-sort",
        if h.oldest { "Oldest first" } else { "Newest first" },
        cx,
        |v, cx| {
            let h = &mut v.app().history;
            h.oldest = !h.oldest;
            h.visible = 0;
            cx.notify()
        },
    )));
    let rows = h.shown();
    if rows.is_empty() && !a.loading {
        return surface.child(muted(if h.rows.is_empty() {
            "No watch history for this profile."
        } else {
            "No history matches these filters."
        }));
    }
    let visible = h.visible.max(36);
    for r in rows.iter().take(visible) {
        surface = surface.child(history_row(a, r, cx));
    }
    if rows.len() > visible {
        surface = surface.child(button("history-show-more", "Show more", cx, move |v, cx| {
            v.app().history.visible = visible.saturating_add(36);
            cx.notify()
        }))
    }
    surface
}

impl Player {
    pub(in crate::desktop) fn open_history(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        a.library_display.close_menu();
        a.navigate(Page::Section(super::super::Section::History), true);
        self.load_local_history(d, cx)
    }
    pub(in crate::desktop) fn load_local_history(&mut self, d: Data, cx: &mut Context<Self>) {
        self.app().history = History::default();
        self.refresh_local_history(d, cx)
    }
    pub(in crate::desktop) fn refresh_local_history(&mut self, d: Data, cx: &mut Context<Self>) {
        let pending = self.app().finishing.clone();
        self.job(
            async move {
                futures::future::join_all(pending).await;
                d.local_history()
            },
            cx,
            |v, rows, _| v.app().history.rows = rows,
        );
    }
    fn confirm_history_removal(&mut self, target: Record, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading
            || !a
                .history
                .confirmation
                .as_ref()
                .is_some_and(|r| r.same_snapshot(&target))
        {
            return;
        }
        let Some(d) = a.data.clone() else { return };
        self.job(
            async move {
                d.remove_local_history(&target)?;
                Ok((d.local_history()?, d.library_watch_flags(&d.library()?)?))
            },
            cx,
            |v, (rows, flags), cx| {
                let a = v.app();
                a.history.rows = rows;
                a.history.confirmation = None;
                a.library_display.set_watched_titles(flags);
                a.notice = Some("Local history updated.".into());
                cx.notify()
            },
        );
    }
}
