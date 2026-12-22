//! Continue Watching on Home: its two rows, what a card does and its actions. Source selection
//! still uses the guarded streams page.
use super::{zoom_menu::Row, *};
use crate::locale::tr;
use gpui::{Div, FontWeight, div, px, rgb};
use nuvio_trackers::{
    ContinueWatchingItem,
    preferences::{self, ClickAction},
};

mod card;
mod text;

type Item = ContinueWatchingItem;

#[derive(Clone)]
pub(super) struct Resume {
    pub(super) profile: i32,
    pub(super) parent: String,
    pub(super) video: String,
    pub(super) position: i64,
    pub(super) restart: bool,
    pub(super) fraction: Option<f32>,
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static TEST_BOUNDS: std::cell::RefCell<std::collections::BTreeMap<(usize, usize), gpui::Bounds<gpui::Pixels>>>
        = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
fn remember_test_bounds(group: usize, index: usize, bounds: gpui::Bounds<gpui::Pixels>) {
    TEST_BOUNDS.with(|stored| stored.borrow_mut().insert((group, index), bounds));
}
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) fn test_bounds(index: usize) -> Option<gpui::Bounds<gpui::Pixels>> {
    TEST_BOUNDS.with(|map| map.borrow().get(&(0, index)).copied())
}

pub(super) fn shelf(a: &Desktop, width: f32, pad: f32, cx: &Context<Player>) -> Div {
    let mut section = div().flex().flex_col().min_w_0().gap(px(18.));
    let rows = &a.home.continue_rows;
    for (group, (title, items)) in [
        (
            tr(cx, "compose_settings_page_continue_watching", "Continue Watching"),
            &rows.items,
        ),
        (tr(cx, "upcoming_section_title", "Upcoming"), &rows.upcoming),
    ]
    .into_iter()
    .enumerate()
    {
        if items.is_empty() {
            continue;
        }
        let mut list = div()
            .flex()
            .min_w_0()
            .items_start()
            .px(px(pad))
            .gap(px(card::Layout::new(width).gap));
        for (i, item) in items.iter().take(64).enumerate() {
            list = list.child(card::card(a, item, i, group, width, cx));
        }
        let kind = if group == 0 {
            super::home_scroll::ShelfKey::ContinueWatching
        } else {
            super::home_scroll::ShelfKey::Upcoming
        };
        let list = super::view::home_shelf(("continue-shelf", group), kind, list, pad, a, cx);
        section = section.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .pb(px(12.))
                .child(
                    div()
                        .px(px(pad))
                        .h(px(40.))
                        .flex()
                        .items_center()
                        .text_size(px(19.44))
                        .line_height(px(25.92))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xf5f7f8))
                        .child(title),
                )
                .child(list),
        );
    }
    section
}

impl Player {
    /// The actions of a card (`continueWatchingActionIds`), in the release's order.
    fn open_continue_actions(&mut self, item: Item, source: zoom_menu::Source, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.as_ref() else { return };
        if !matches!(a.page, Page::Section(Section::Home)) {
            return;
        }
        let removal = data.continue_removal(&item).ok().flatten();
        let cloud = text::is_cloud(&item);
        let upcoming = preferences::is_upcoming(&item, services::now());
        let mut rows = Vec::new();
        if !cloud {
            let (kind, id) = (item.parent_meta_type.clone(), item.parent_meta_id.clone());
            rows.push(Row::new(
                "material:info",
                tr(cx, "cw_action_go_to_details", "Go to details"),
                move |v, cx| v.open_details(kind.clone(), id.clone(), cx),
            ));
        }
        if !cloud && !upcoming && data.auto_play().is_some() {
            let item = item.clone();
            rows.push(Row::new(
                "material:playArrow",
                tr(cx, "play_manually", "Play manually"),
                move |v, cx| v.launch_continue_item(item.clone(), false, true, cx),
            ));
        }
        if !item.is_next_up && !upcoming {
            let item = item.clone();
            rows.push(Row::new(
                "material:replay",
                tr(cx, "cw_action_start_from_beginning", "Start from beginning"),
                move |v, cx| v.launch_continue_item(item.clone(), true, false, cx),
            ));
        }
        if let Some(removal) = removal {
            if !item.is_watched && !upcoming {
                let (item, removal) = (item.clone(), removal.clone());
                rows.push(Row::new(
                    "material:checkCircle",
                    tr(cx, "hero_mark_watched", "Mark as watched"),
                    move |v, cx| {
                        let (item, removal) = (item.clone(), removal.clone());
                        v.change_continue_rows(move |data| data.mark_continue_watched(&item, &removal), cx)
                    },
                ));
            }
            let gone = item.clone();
            rows.push(
                Row::new(
                    "material:deleteOutline",
                    tr(cx, "cw_action_remove", "Remove"),
                    move |v, cx| {
                        let (item, removal) = (gone.clone(), removal.clone());
                        v.change_continue_rows(move |data| data.remove_continue_item(&item, &removal), cx)
                    },
                )
                .burning(),
            );
        }
        let subtitle = text::subtitle(&item, cx);
        self.open_zoom_menu(source, item.title, subtitle, rows, cx);
    }

    fn change_continue_rows(
        &mut self,
        change: impl FnOnce(&Data) -> Result<services::continue_watching::Rows> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(async move { change(&data) }, cx, |v, rows, cx| {
            v.show_continue_rows(rows, false, cx)
        });
    }

    fn continue_from_home(&mut self, item: Item, cx: &mut Context<Self>) {
        if item.parent_meta_type.eq_ignore_ascii_case("cloud") || item.parent_meta_id.starts_with("cloud:") {
            self.app().notice =
                Some("This cloud-library recording is not bound to a playable native account.".into());
            cx.notify();
            return;
        }
        let a = self.app();
        let click = a.home.continue_rows.prefs.click_action;
        let upcoming = preferences::is_upcoming(&item, services::now());
        if click == ClickAction::Details || click == ClickAction::DetailsForUpcoming && upcoming {
            self.open_details(item.parent_meta_type, item.parent_meta_id, cx);
            return;
        }
        if upcoming {
            a.notice = Some("This episode hasn't aired yet.".into());
            cx.notify();
            return;
        }
        self.launch_continue_item(item, false, false, cx);
    }

    /// `by_hand` leaves the choice of the source to the user, whatever the profile chooses by itself.
    pub(super) fn launch_continue_item(
        &mut self,
        item: Item,
        restart: bool,
        by_hand: bool,
        cx: &mut Context<Self>,
    ) {
        if item.parent_meta_type.eq_ignore_ascii_case("cloud") || item.parent_meta_id.starts_with("cloud:") {
            self.app().notice =
                Some("This cloud-library recording is not bound to a playable native account.".into());
            cx.notify();
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move {
                let meta = Arc::new(d.meta(&item.parent_meta_type, &item.parent_meta_id).await?);
                let video = services::continue_watching::target(&meta, &item)?;
                let resume = Resume {
                    profile: d.profile,
                    parent: meta.id.clone(),
                    video: video.clone(),
                    position: item.resume_position_ms,
                    restart,
                    fraction: item.resume_progress_fraction,
                };
                Ok((meta, video, resume))
            },
            cx,
            move |v, (meta, video, resume), cx| {
                v.streams(meta, video, cx);
                if by_hand {
                    v.cancel_pending_auto_stream(cx);
                }
                v.app().home.continue_resume = Some(resume);
            },
        );
    }
}

