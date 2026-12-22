//! Release desktop poster preview. Merely hovering never fetches new catalog metadata, sends
//! tracking events, changes a watched flag, or opens a browser. Artwork shares the guarded cache.
use super::{
    view::{col, row},
    *,
};
use gpui::{
    Bounds, Div, FontWeight, ObjectFit, Pixels, Role, Stateful, canvas, div, linear_color_stop,
    linear_gradient, px, rgb, rgba,
};
use std::{cell::Cell, rc::Rc};
#[derive(Default)]
pub(super) struct Preview {
    sequence: u64,
    selection: Option<(MetaPreview, Bounds<Pixels>)>,
    anchor_hovered: bool,
    card_hovered: bool,
    shown: bool,
    saved: Option<bool>,
    watched: Option<bool>,
    confirm_remove: bool,
    busy: bool,
}
impl Preview {
    pub(super) fn clear(&mut self) {
        let seq = self.sequence.wrapping_add(1);
        *self = Self::default();
        self.sequence = seq;
    }
    pub(super) fn is_shown(&self) -> bool {
        self.shown
    }
    pub(super) fn dismiss(&mut self) -> bool {
        let was = self.shown;
        if was {
            self.clear()
        }
        was
    }
    fn same(&self, item: &MetaPreview) -> bool {
        self.selection
            .as_ref()
            .is_some_and(|(m, _)| m.id == item.id && m.kind == item.kind)
    }
}
pub(super) fn attach(
    card: Stateful<Div>,
    item: &MetaPreview,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    if !a.data.as_ref().is_some_and(|d| d.poster.hover_preview_enabled) {
        return card;
    }
    let item = item.clone();
    let motion_item = item.clone();
    let bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
    let measure = bounds.clone();
    let motion_bounds = bounds.clone();
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let key = item.stable_key();
    card.relative()
        .child(
            canvas(
                move |b, _, _| {
                    measure.set(Some(b));
                    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                    proof::record(&key, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .on_mouse_move(cx.listener(move |v, _, _, cx| {
            if let Some(b) = motion_bounds.get() {
                v.poster_anchor(&motion_item, b, true, cx)
            }
        }))
        .on_hover(cx.listener(move |v, entered, _, cx| {
            if let Some(b) = bounds.get() {
                v.poster_anchor(&item, b, *entered, cx)
            }
        }))
}
#[derive(Clone, Copy)]
enum Action {
    Save,
    Watched,
}
impl Player {
    fn poster_anchor(
        &mut self,
        item: &MetaPreview,
        b: Bounds<Pixels>,
        entered: bool,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        let Some(data) = a.data.as_ref() else { return };
        if !data.poster.hover_preview_enabled {
            return;
        }
        let delay = data.poster.hover_preview_open_delay_millis.clamp(500, 5000) as u64;
        let h = &mut a.preview;
        if !entered {
            if h.same(item) {
                h.anchor_hovered = false;
                self.poster_maybe_close(cx)
            }
            return;
        }
        if h.same(item) && (h.anchor_hovered || h.shown) {
            h.anchor_hovered = true;
            return;
        }
        h.clear();
        h.selection = Some((item.clone(), b));
        h.anchor_hovered = true;
        let token = h.sequence;
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(Duration::from_millis(delay)).await;
            weak.update(cx, |v, cx| {
                let a = v.app();
                if a.preview.sequence != token || !a.preview.anchor_hovered {
                    return;
                }
                a.preview.shown = true;
                cx.notify();
                v.poster_read_badges(token, cx);
            })
            .ok();
        })
        .detach();
    }
    fn poster_read_badges(&mut self, token: u64, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        let Some((m, _)) = &a.preview.selection else {
            return;
        };
        let (kind, id) = (m.kind.clone(), m.id.clone());
        let job = rt().spawn_blocking(move || -> Result<(bool, bool)> {
            let saved =
                d.db.is_in_library(d.profile, &kind, &id)
                    .map_err(|_| "Library unavailable.")?;
            let state = nuvio_trackers::WatchedState::decode(
                d.db.watched_payload(d.profile)
                    .map_err(|_| "History unavailable.")?
                    .as_deref(),
            );
            Ok((
                saved,
                state.is_watched(&id, &kind, None, None) || state.is_fully_watched_series(&id, &kind),
            ))
        });
        cx.spawn(async move |weak, cx| {
            if let Ok(Ok((saved, watched))) = job.await {
                weak.update(cx, |v, cx| {
                    let h = &mut v.app().preview;
                    if h.sequence == token {
                        h.saved = Some(saved);
                        h.watched = Some(watched);
                        cx.notify()
                    }
                })
                .ok();
            }
        })
        .detach();
    }
    fn poster_maybe_close(&mut self, cx: &mut Context<Self>) {
        let h = &mut self.app().preview;
        if h.anchor_hovered || h.card_hovered {
            return;
        }
        if !h.shown {
            h.clear();
            return;
        }
        let token = h.sequence;
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(Duration::from_millis(120)).await;
            weak.update(cx, |v, cx| {
                let h = &mut v.app().preview;
                if h.sequence == token && !h.anchor_hovered && !h.card_hovered {
                    h.clear();
                    cx.notify()
                }
            })
            .ok();
        })
        .detach();
    }
    fn poster_action(&mut self, act: Action, cx: &mut Context<Self>) {
        let a = self.app();
        let h = &mut a.preview;
        if h.busy || !h.shown {
            return;
        }
        let Some((m, _)) = h.selection.clone() else { return };
        let Some(d) = a.data.clone() else { return };
        let Some(saved) = h.saved else { return };
        if matches!(act, Action::Save) && saved && !h.confirm_remove {
            h.confirm_remove = true;
            cx.notify();
            return;
        }
        let token = h.sequence;
        h.busy = true;
        cx.notify();
        let job = rt().spawn(async move {
            match act {
                Action::Save => {
                    // Only mutate the state the user just saw; never invert a change from another window.
                    if d.db
                        .is_in_library(d.profile, &m.kind, &m.id)
                        .map_err(|_| "Library unavailable.")?
                        != saved
                    {
                        return Err("Library changed; reopen the preview.");
                    }
                    if saved {
                        d.db.remove_library_item(d.profile, &m.kind, &m.id)
                            .map_err(|_| "Could not remove from Library.")?;
                    } else {
                        d.db.upsert_library_item(d.profile, &LibraryItem::from_preview(&m, services::now()))
                            .map_err(|_| "Could not save to Library.")?;
                    }
                    d.set_poster_membership(&m.kind, &m.id, !saved);
                }
                Action::Watched => {
                    let meta = d
                        .meta(&m.kind, &m.id)
                        .await
                        .map_err(|_| "Could not load this title.")?;
                    d.toggle_title_watched(&meta, None)
                        .map_err(|_| "Could not change watched status.")?;
                }
            }
            Ok::<(), &'static str>(())
        });
        cx.spawn(async move |weak, cx| {
            let res = job.await.unwrap_or(Err("Could not complete the action."));
            weak.update(cx, |v, cx| {
                let a = v.app();
                if a.preview.sequence != token {
                    return;
                }
                a.preview.busy = false;
                a.preview.confirm_remove = false;
                if let Err(message) = res {
                    a.notice = Some(message.into())
                }
                v.poster_read_badges(token, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
fn preview_control(
    id: &'static str,
    content: impl IntoElement,
    description: impl Into<gpui::SharedString>,
    primary: bool,
    confirm: bool,
    cx: &Context<Player>,
    call: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let d = description.into();
    let control = div()
        .id(id)
        .role(Role::Button)
        .aria_label(d)
        .cursor_pointer()
        .tab_index(0)
        .h(px(40.))
        .flex()
        .items_center()
        .justify_center()
        .when(primary, |control| {
            control
                .flex_1()
                .min_w_0()
                .rounded(px(16.))
                .bg(rgb(0xf5f5f5))
                .text_color(rgb(0x0d0d0d))
                .hover(|q| q.bg(rgb(0xe4e4e4)))
                .focus_visible(|q| q.border_1().border_color(rgb(0x383838)))
        })
        .when(!primary, |control| {
            control
                .flex_none()
                .w(px(if confirm { 76. } else { 40. }))
                .rounded_full()
                .bg(rgb(0x222222))
                .text_color(rgb(0xf5f7f8))
                .hover(|q| q.bg(rgb(0x353535)))
                .focus_visible(|q| q.border_1().border_color(rgb(0xffffff)))
        })
        .on_click(cx.listener(move |v, _, _, cx| {
            cx.stop_propagation();
            call(v, cx)
        }))
        .child(content);
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let control = control.relative().child(
        canvas(|_, _, _| (), move |b, _, _, _| proof::record(id, b))
            .absolute()
            .inset_0(),
    );
    control
}
fn place(anchor: Bounds<Pixels>, width: f32, height: f32, w: f32, h: f32) -> (f32, f32) {
    let x = f32::from(anchor.left()) + (f32::from(anchor.size.width) - w) / 2.;
    (
        x.clamp(16., (width - w - 16.).max(16.)),
        (f32::from(anchor.top()) - 24.).clamp(16., (height - h - 16.).max(16.)),
    )
}
pub(super) fn overlay(a: &Desktop, width: f32, height: f32, cx: &Context<Player>) -> Option<Stateful<Div>> {
    let h = &a.preview;
    if !h.shown {
        return None;
    }
    let (m, b) = h.selection.as_ref()?;
    let data = a.data.as_ref()?;
    let w = (width - 32.).clamp(160., 420.);
    let art_h = ((w - 2.) * 9. / 16.).min((height - 145.).max(80.));
    let desc = m.description.as_deref().filter(|s| !s.trim().is_empty());
    let genres = m
        .genres
        .iter()
        .take(3)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" • ");
    let mut meta = vec![];
    match m.kind.as_str() {
        "movie" => meta.push(crate::locale::tr(cx, "media_movie", "Movie").to_owned()),
        "series" => meta.push(crate::locale::tr(cx, "media_series", "Series").to_owned()),
        _ => {}
    }
    if let Some(s) = m.release_info.as_deref() {
        meta.push(s.to_string())
    }
    if let Some(s) = m.imdb_rating.as_deref() {
        meta.push(format!("IMDb {s}"))
    }
    let body_h = 76.
        + if meta.is_empty() { 0. } else { 20. }
        + if genres.is_empty() { 0. } else { 19. }
        + if desc.is_some() { 54. } else { 0. }
        + if !meta.is_empty() || !genres.is_empty() || desc.is_some() {
            17.
        } else {
            0.
        };
    let (x, y) = place(*b, width, height, w, art_h + body_h);
    let shade = shell::colors(a).background.to_rgb_u32();
    let mut art = div()
        .relative()
        .flex_none()
        .w_full()
        .h(px(art_h))
        .bg(rgb(shell::colors(a).background_elevated.to_rgb_u32()));
    if let Some((cache, url)) = data.images.as_ref().zip(m.banner.as_ref().or(m.poster.as_ref())) {
        art = art.child(
            a.artwork
                .fitted_corners(
                    cache.clone(),
                    url.clone(),
                    640,
                    gpui::Corners {
                        top_left: px(15.),
                        top_right: px(15.),
                        bottom_left: px(0.),
                        bottom_right: px(0.),
                    },
                    ObjectFit::Cover,
                )
                .absolute()
                .inset_0()
                .size_full(),
        )
    }
    // GPUI gradients take two stops. Join two bands at the same opacity so
    // the artwork stays visible through the top 57%, then fades behind text.
    let fade = |from: u32, to: u32| {
        linear_gradient(
            180.,
            linear_color_stop(rgba(shade << 8 | from), 0.),
            linear_color_stop(rgba(shade << 8 | to), 1.),
        )
    };
    art = art
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top_0()
                .h(gpui::relative(0.57))
                .bg(fade(0, 0x14)),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(gpui::relative(0.43))
                .bg(fade(0x14, 0xee)),
        );
    if let Some((cache, url)) = data.images.as_ref().zip(m.logo.as_ref()) {
        art = art.child(
            a.artwork
                .fitted(cache.clone(), url.clone(), 360, 0., ObjectFit::Contain)
                .absolute()
                .left(px(18.))
                .bottom(px(14.))
                .w(px(180.))
                .h(px(52.)),
        );
    } else {
        art = art.child(
            div()
                .absolute()
                .left(px(17.))
                .right(px(17.))
                .bottom(px(17.))
                .text_size(px(26.4))
                .line_height(px(32.))
                .font_weight(FontWeight::BOLD)
                .line_clamp(2)
                .child(m.name.clone()),
        )
    }
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let art = art.child(
        canvas(
            |bounds, _, _| proof::record("preview artwork", bounds),
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0(),
    );
    let key = (m.kind.clone(), m.id.clone());
    let details = key.clone();
    let txt = crate::locale::tr(cx, "home_view_details", "View Details");
    let mut actions = row().gap(px(10.)).child(preview_control(
        "poster-view",
        row()
            .gap(px(8.))
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .child(div().truncate().child(txt))
            .child(div().text_size(px(17.)).child("→")),
        txt,
        true,
        false,
        cx,
        move |v, cx| {
            v.app().preview.clear();
            v.open_details(details.0.clone(), details.1.clone(), cx)
        },
    ));
    if let Some(watched) = h.watched {
        let icon = row()
            .size(px(16.))
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(rgb(0xf5f7f8))
            .when(watched, |mark| mark.bg(rgb(0xf5f7f8)).text_color(rgb(0x222222)))
            .text_size(px(11.))
            .line_height(px(14.))
            .child("✓");
        actions = actions.child(preview_control(
            "poster-watched",
            icon,
            if watched { "Mark unwatched" } else { "Mark watched" },
            false,
            false,
            cx,
            |v, cx| v.poster_action(Action::Watched, cx),
        ))
    }
    if let Some(saved) = h.saved {
        let glyph = if h.confirm_remove {
            "Remove?"
        } else if saved {
            "✓"
        } else {
            "+"
        };
        actions = actions.child(preview_control(
            "poster-save",
            if saved {
                div()
                    .text_size(px(if h.confirm_remove { 13. } else { 21. }))
                    .line_height(px(24.))
                    .child(glyph)
            } else {
                div()
                    .relative()
                    .size(px(14.))
                    .child(
                        div()
                            .absolute()
                            .left(px(1.))
                            .top(px(6.))
                            .w(px(12.))
                            .h(px(2.))
                            .rounded_full()
                            .bg(rgb(0xf5f7f8)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(6.))
                            .top(px(1.))
                            .w(px(2.))
                            .h(px(12.))
                            .rounded_full()
                            .bg(rgb(0xf5f7f8)),
                    )
            },
            if saved {
                "Remove from Library"
            } else {
                "Save to Library"
            },
            false,
            h.confirm_remove,
            cx,
            |v, cx| v.poster_action(Action::Save, cx),
        ))
    }
    let info = col()
        .gap(px(4.))
        .when(!meta.is_empty(), |p| {
            p.child(
                div()
                    .relative()
                    .top(px(-4.))
                    .h(px(20.))
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(0xb7bdc3))
                    .truncate()
                    .child(meta.join(" • ")),
            )
        })
        .when(!genres.is_empty(), |p| p.child(div().text_sm().child(genres)))
        .when_some(desc, |p, s| {
            p.child(div().line_clamp(3).text_sm().child(s.to_owned()))
        });
    let body = col()
        .p(px(17.))
        .gap(px(17.))
        .when(!meta.is_empty() || !m.genres.is_empty() || desc.is_some(), |p| {
            p.child(info)
        })
        .child(actions);
    Some(
        col()
            .id("poster-preview")
            .occlude()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .max_h(px((height - 32.).max(128.)))
            .gap_0()
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(0x3a4040))
            .overflow_hidden()
            .bg(rgb(shade))
            .shadow_lg()
            .on_hover(cx.listener(|v, over, _, cx| {
                v.app().preview.card_hovered = *over;
                if !over {
                    v.poster_maybe_close(cx)
                }
            }))
            .on_scroll(cx.listener(|v, _, _, cx| {
                v.app().preview.clear();
                cx.notify()
            }))
            .on_click(cx.listener(move |v, _, _, cx| {
                v.app().preview.clear();
                v.open_details(key.0.clone(), key.1.clone(), cx)
            }))
            .child(art)
            .child(body),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_bounds_stay_inside_small_and_large_windows() {
        let b = Bounds::new(gpui::point(px(880.), px(670.)), gpui::size(px(144.), px(216.)));
        assert_eq!(place(b, 1024., 768., 420., 340.), (588., 412.));
        let b = Bounds::new(gpui::point(px(3.), px(2.)), gpui::size(px(144.), px(216.)));
        assert_eq!(place(b, 640., 480., 420., 340.), (16., 16.));
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
#[path = "poster_proof.rs"]
pub(super) mod proof;
