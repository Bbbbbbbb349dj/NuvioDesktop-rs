//! Explicit Details trailer sheet. No general player handoff or watch-state writes.
use super::{
    view::{button, col, muted, row},
    *,
};
use gpui::{Div, FontWeight, ObjectFit, Role, div, img, px, rgb, rgba};
use nuvio_core::meta::MetaTrailer;

pub(super) struct Modal {
    item: MetaPreview,
    selected: MetaTrailer,
    pub(super) unavailable: bool,
    pub(super) ended: bool,
    fullscreen: bool,
}

impl Modal {
    pub(super) fn matches(&self, page: &Page) -> bool {
        matches!(page, Page::Details(m) if m.id == self.item.id && m.kind == self.item.kind)
    }
}

fn label(t: &MetaTrailer) -> &str {
    t.display_name
        .as_deref()
        .filter(|label| !label.trim().is_empty())
        .or_else(|| (!t.name.trim().is_empty()).then_some(t.name.as_str()))
        .unwrap_or("Trailer")
}

impl Player {
    pub(super) fn open_detail_trailer(&mut self, trailer: MetaTrailer, cx: &mut Context<Self>) {
        let a = self.app();
        let Page::Details(meta) = &a.page else { return };
        // Only accept a selection still present in the visible title.
        if !meta.trailers.contains(&trailer) || nuvio_core::library::is_server_item_id(Some(&meta.id)) {
            return;
        }
        if let Some(url) = services::home::public_trailer_url(std::slice::from_ref(&trailer)) {
            // Fixed destination with a validated video ID and an explicit card click.
            cx.open_url(&url);
            return;
        }
        let Some(data) = a.data.clone() else { return };
        let item = MetaPreview {
            id: meta.id.clone(),
            kind: meta.kind.clone(),
            name: meta.name.clone(),
            ..Default::default()
        };
        self.end_home_preview(cx);
        self.app().home.detail_trailer = Some(Modal {
            item: item.clone(),
            selected: trailer.clone(),
            unavailable: false,
            ended: false,
            fullscreen: false,
        });
        self.request_trailer(item.stable_key(), item, data, Some(trailer), cx);
        cx.notify();
    }

    fn detail_trailer_fullscreen(&mut self, cx: &mut Context<Self>) {
        if let Some(modal) = self.app().home.detail_trailer.as_mut() {
            modal.fullscreen = !modal.fullscreen;
            self.pause_detail_trailer(true, cx);
            cx.notify();
        }
    }

    pub(super) fn detail_trailer_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(modal) = self.app().home.detail_trailer.as_ref() else {
            return false;
        };
        match event.keystroke.key.as_str() {
            "escape" if modal.fullscreen => self.detail_trailer_fullscreen(cx),
            "escape" => self.end_home_preview(cx),
            _ => return true, // the shell must not navigate underneath the trailer
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}

/// Whether the title has a trailer this app can show or open.
pub(super) fn any(m: &MetaDetails) -> bool {
    !nuvio_core::library::is_server_item_id(Some(&m.id))
        && m.trailers
            .iter()
            .any(|t| t.url.is_some() || services::home::public_trailer_url(std::slice::from_ref(t)).is_some())
}

pub(super) fn cards(m: &MetaDetails, a: &Desktop, width: f32, pad: f32, cx: &Context<Player>) -> Div {
    let width = width - pad * 2.;
    let (card, gap, title) = if width >= 1200. {
        (280., 16., 16.)
    } else if width >= 1024. {
        (260., 14., 15.)
    } else if width >= 768. {
        (240., 12., 14.)
    } else {
        (200., 12., 12.)
    };
    let mut rail = div().flex().gap(px(gap)).px(px(pad));
    let image_cache = a.data.as_ref().and_then(|d| d.images.as_ref());
    for (i, t) in m.trailers.iter().enumerate().take(32) {
        let browser = services::home::public_trailer_url(std::slice::from_ref(t)).is_some();
        if t.url.is_none() && !browser {
            continue;
        }
        let trailer = t.clone();
        let mut thumb = div()
            .relative()
            .w(px(card))
            .h(px(card * 9. / 16.))
            .rounded(px(12.))
            .overflow_hidden()
            .bg(rgb(0x28282a));
        // No automatic third-party video thumbnail request.
        if let Some((cache, url)) = image_cache.zip(m.background.as_ref().or(m.poster.as_ref())) {
            thumb = thumb.child(a.artwork.panel(cache.clone(), url.clone(), 480, 12.));
        }
        thumb = thumb.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000033))
                .text_size(px(24.))
                .child(if browser { "↗" } else { "▶" }),
        );
        rail = rail.child(
            col()
                .id(("detail-trailer", i))
                .role(Role::Button)
                .tab_index(0)
                .aria_label(if browser {
                    format!("Open {} in browser", label(t))
                } else {
                    format!("Play {}", label(t))
                })
                .w(px(card))
                .flex_none()
                .gap(px(8.))
                .cursor_pointer()
                .child(thumb)
                .child(
                    div()
                        .text_size(px(title))
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_clamp(2)
                        .child(label(t).to_owned()),
                )
                .on_click(cx.listener(move |v, _, _, cx| v.open_detail_trailer(trailer.clone(), cx))),
        );
    }
    div().child(a.details_ui.rows.shelf(
        "detail-trailers",
        home_scroll::ShelfKey::Collection("title-trailers".into()),
        rail,
        &a.series_ui.page_scroll,
        pad,
        shell::colors(a).background_card.to_rgb_u32(),
        cx.listener(|_, _, _, cx| cx.notify()),
    ))
}

pub(super) fn sheet(a: &Desktop, width: f32, height: f32, cx: &Context<Player>) -> Option<Div> {
    let modal = a.home.detail_trailer.as_ref()?;
    if !modal.matches(&a.page) {
        return None;
    }
    let preview = &a.home.trailer_preview;
    let card = if modal.fullscreen {
        width
    } else {
        (width - 32.).clamp(1., 960.)
    };
    let video_height = (card * 9. / 16.).min((height - 110.).max(40.));
    let name = label(&modal.selected);
    let kind = if modal.selected.kind.trim().is_empty() {
        "Trailer"
    } else {
        modal.selected.kind.as_str()
    };
    let subtitle = if kind.eq_ignore_ascii_case(name) {
        modal.item.name.clone()
    } else {
        format!("{name} • {}", modal.item.name)
    };
    let selected = modal.selected.clone();
    let mut video = div()
        .w_full()
        .h(px(video_height))
        .rounded(px(18.))
        .overflow_hidden()
        .bg(rgb(0))
        .flex()
        .items_center()
        .justify_center();
    if let Some(frame) = &preview.frame {
        video = video.child(img(frame.clone()).size_full().object_fit(ObjectFit::Contain));
    } else if modal.ended || modal.unavailable {
        video = video.child(
            col()
                .items_center()
                .child(muted(if modal.ended {
                    "Trailer finished"
                } else {
                    "This trailer cannot be played here."
                }))
                .child(button(
                    "retry-detail-trailer",
                    if modal.ended { "Replay" } else { "Retry" },
                    cx,
                    move |v, cx| v.open_detail_trailer(selected.clone(), cx),
                )),
        );
    } else {
        video = video.child(muted("Loading trailer…"));
    }
    let mut controls = row().flex_wrap().justify_between().w_full().child(
        col()
            .gap_1()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(kind.to_owned()),
            )
            .child(muted(subtitle).truncate()),
    );
    let mut actions = row();
    if preview.frame.is_some() {
        let paused = preview.paused;
        actions = actions.child(button(
            "detail-trailer-play-pause",
            if paused { "Play" } else { "Pause" },
            cx,
            move |v, cx| v.pause_detail_trailer(!paused, cx),
        ));
        actions = actions.child(button(
            "detail-trailer-mute",
            if preview.muted { "Unmute" } else { "Mute" },
            cx,
            |v, cx| v.toggle_preview_audio(cx),
        ));
    }
    controls = controls.child(
        actions
            .child(button(
                "detail-trailer-fullscreen",
                if modal.fullscreen {
                    "Exit fullscreen"
                } else {
                    "Fullscreen"
                },
                cx,
                |v, cx| v.detail_trailer_fullscreen(cx),
            ))
            .child(button("detail-trailer-close", "Close", cx, |v, cx| {
                v.end_home_preview(cx);
                cx.notify();
            })),
    );
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .bg(rgba(0x000000a0))
            .child(
                col()
                    .w(px(card))
                    .p_4()
                    .gap_3()
                    .rounded_t(px(24.))
                    .bg(rgb(0x1b1b1e))
                    .child(controls)
                    .child(video),
            ),
    )
}
