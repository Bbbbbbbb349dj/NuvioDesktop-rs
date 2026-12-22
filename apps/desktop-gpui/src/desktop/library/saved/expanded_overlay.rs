//! Native centered Saved action overlay, intended as child `saved/expanded_overlay.rs`.
//! Caller owns scoped MenuSnapshot/route and refuses interactions while initial
//! pointer release is pending. No new Details/Favorite/cloud action is introduced.
use super::card_intent::Input;
use crate::desktop::{
    Desktop, Player, shell,
    view::{button, col},
};
use gpui::{
    Context, Div, FocusHandle, FontWeight, MouseButton, Stateful, div, prelude::*, px, rgb, rgba,
};
use nuvio_core::library::LibraryItem;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::desktop) enum Choice {
    Remove,
    Watched(bool),
}

/// Read-only state for rendering the modal; the controller owns the mutation gate.
pub(super) struct OverlayState<'a> {
    pub item: &'a LibraryItem,
    pub watched: bool,
    pub can_watch: bool,
    pub can_remove: bool,
    pub enabled: bool,
    pub selected: usize,
    pub focus: &'a FocusHandle,
}
/// Geometry follows release 0.1.44-beta overlay's poster aspect and 44% viewport
/// maximum height; actual zoom/haze/disintegration animations need separate
/// native visual verification. Use one fixed menu focus handle per route.
pub(super) fn render(
    a: &Desktop,
    state: OverlayState<'_>,
    width: f32,
    height: f32,
    aspect: f32,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let OverlayState {
        item,
        watched,
        can_watch,
        can_remove,
        enabled,
        selected,
        focus,
    } = state;
    let theme = shell::colors(a);
    let aspect = aspect.clamp(0.35, 2.4);
    let poster_w_limit = width * if aspect >= 1. { 0.8 } else { 0.6 };
    let poster_h = (poster_w_limit / aspect).min(height * 0.44).max(1.);
    let poster_w = poster_h * aspect;
    let menu_w = 280f32.min((width - 48.).max(1.));
    let title_w = poster_w.max(menu_w);
    let mut image = div()
        .w(px(poster_w))
        .h(px(poster_h))
        .rounded(px(12.))
        .overflow_hidden()
        .bg(rgb(theme.background_card.to_rgb_u32()));
    if let Some((cache, url)) = a
        .data
        .as_ref()
        .and_then(|d| d.images.clone())
        .zip(item.poster.as_ref())
    {
        image = image.child(a.artwork.panel(cache, url.clone(), 384, 12.).size_full());
    }
    let mut content = col()
        .w(px(title_w))
        .items_center()
        .gap_0()
        .occlude()
        .child(image)
        .child(
            div()
                .mt(px(18.))
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .max_w(px(title_w))
                .truncate()
                .child(item.name.clone()),
        )
        .child(
            div()
                .mt(px(4.))
                .text_size(px(14.))
                .text_color(rgb(0x9ca0a6))
                .child(
                    item.release_info
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| item.kind.clone()),
                ),
        );
    let mut panel = col()
        .w(px(menu_w))
        .mt(px(14.))
        .gap_0()
        .rounded(px(20.))
        .overflow_hidden()
        .bg(rgb(theme.background_card.to_rgb_u32()));
    let remove = crate::locale::tr(cx, "hero_remove_from_library", "Remove from Library");
    let mark = if watched {
        crate::locale::tr(cx, "hero_mark_unwatched", "Mark as unwatched")
    } else {
        crate::locale::tr(cx, "hero_mark_watched", "Mark as watched")
    };
    panel = panel
        .child(action_row(
            "saved-section-remove",
            remove,
            true,
            enabled && can_remove,
            selected == 0,
            Choice::Remove,
            cx,
        ))
        .child(div().h(px(1.)).bg(rgba(0xffffff14)))
        .child(action_row(
            "saved-section-watched",
            mark,
            false,
            enabled && can_watch,
            selected == 1,
            Choice::Watched(!watched),
            cx,
        ));
    if !can_watch || !can_remove {
        panel = panel.child(
            div()
                .px(px(12.))
                .pb(px(10.))
                .text_size(px(12.))
                .text_color(rgb(0x9ca0a6))
                .child("Unavailable actions require a verified local source and state."),
        );
    }
    content = content.child(panel);
    // Distinct backdrop and centered occluding panel: outside click only closes,
    // never passes to the underlying Saved grid; opening release is swallowed by
    // the caller before any choice can run.
    div()
        .id("saved-section-action-overlay")
        .absolute()
        .inset_0()
        .occlude()
        .track_focus(focus)
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|v, _, _, cx| v.saved_card_up(None, Input::Primary, cx)),
        )
        .on_mouse_up(
            MouseButton::Right,
            cx.listener(|v, _, _, cx| v.saved_card_up(None, Input::Secondary, cx)),
        )
        .child(
            div()
                .id("saved-section-action-backdrop")
                .absolute()
                .inset_0()
                .bg(rgba(0x00000073))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.dismiss_saved_section_actions(cx);
                })),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(content),
        )
}

fn action_row(
    id: &'static str,
    label: &'static str,
    danger: bool,
    enabled: bool,
    selected: bool,
    choice: Choice,
    cx: &Context<Player>,
) -> Stateful<Div> {
    button(id, label, cx, move |v, cx| {
        if enabled {
            v.choose_saved_section_action(choice, cx)
        }
    })
    .w_full()
    .rounded(px(0.))
    .px(px(18.))
    .py(px(16.))
    .text_color(rgb(if !enabled {
        0x777777
    } else if danger {
        0xe76b6b
    } else {
        0xf6f6f7
    }))
    .when(selected && enabled, |b| {
        b.border_1().border_color(rgb(0xf5f2fb))
    })
}
