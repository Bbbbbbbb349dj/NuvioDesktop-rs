//! Private media-server search cards never enter the addon catalog or art loader.
use super::row as flex_row;
use super::{Context, Desktop, Page, Player, Section, col, kind_label, px};
use crate::services::media_servers::SearchSection;
use gpui::{Div, FontWeight, Role, div, prelude::*, rgb};
use nuvio_engines::servers::models::ServerItemRef;
use std::sync::Arc;

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    pub(in crate::desktop) static SEARCH_RESULT: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::Cell::new(None) };
}

pub(super) fn row(
    index: usize,
    section: &SearchSection,
    request: &Arc<()>,
    a: &Desktop,
    cx: &Context<Player>,
) -> Div {
    let source = if section.name.is_empty() {
        section.provider
    } else {
        &section.name
    };
    let kind = kind_label(section.kind.content_type());
    let card_tint = rgb(super::super::shell::colors(a).background_card.to_rgb_u32());
    let mut list = flex_row().id(("server-search-shelf", index)).overflow_x_scroll();
    for (item_index, item) in section.items.iter().enumerate() {
        let Some(reference) = ServerItemRef::parse(Some(&item.id)) else {
            continue;
        };
        let request = request.clone();
        let card_key = index * 30 + item_index;
        let name = item.name.clone();
        let activate = move |player: &mut Player, cx: &mut Context<Player>| {
            let a = player.app();
            if matches!(a.page, Page::Section(Section::Search))
                && a.discovery
                    .search_request
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(active, &request))
            {
                player.open_server_item(reference.clone(), cx);
            }
        };
        let pointer = activate.clone();
        let card = col()
            .id(("private-search-result", card_key))
            .role(Role::Button)
            .aria_label(name.clone())
            .tab_index(0)
            .cursor_pointer()
            .flex_none()
            .w(px(144.))
            .gap_1()
            .hover(|card| card.opacity(0.86))
            .child(div().w_full().h(px(216.)).rounded(px(12.)).bg(card_tint))
            .child(div().text_sm().truncate().child(name))
            .on_click(cx.listener(move |player, _, _, cx| pointer(player, cx)));
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let card = if card_key == 0 {
            card.relative().child(
                gpui::canvas(|_, _, _| (), |bounds, _, _, _| SEARCH_RESULT.set(Some(bounds)))
                    .absolute()
                    .inset_0(),
            )
        } else {
            card
        };
        list = list.child(super::super::spatial::target(
            card,
            format!("private-search:{card_key}"),
            a,
            cx,
            activate,
        ));
    }
    col()
        .gap_2()
        .pb_4()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{source} · {kind}")),
        )
        .child(list)
}
