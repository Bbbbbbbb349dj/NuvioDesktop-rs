//! Search with Discover, and the page of one catalog (`CatalogScreen`), whose rows are drawn only
//! while they are visible. Raw addon counts drive skip; duplicate items do not shift page boundaries.
use super::*;
use crate::locale::tr;
use gpui::{Div, UniformListScrollHandle, div, prelude::*, px, uniform_list};
use services::Catalog;
use std::collections::VecDeque;
mod discover;
mod popup;
mod search;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) use search::{SEARCH_RESULT, SearchCompletion};
pub(super) use search::{kind_label, search_view};

const SCALE: f32 = 1.08;
/// Between cards, and between their rows.
const GAP: f32 = 12.;
const ROW_GAP: f32 = 18.;

#[derive(Default)]
pub(super) struct Discovery {
    search: search::Search,
    discover: discover::Discover,
    popup: Option<popup::Popup>,
    /// The tab was opened, which puts the cursor in its field.
    opened: std::cell::Cell<bool>,
    catalog_screens: VecDeque<CatalogScreen>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CatalogKey {
    source: String,
    query: String,
    genre: Option<String>,
}

impl CatalogKey {
    fn new(rail: &Rail) -> Self {
        Self {
            source: services::settings::catalog_key(&rail.catalog),
            query: rail.query.clone(),
            genre: rail.genre.clone(),
        }
    }
}

struct CatalogScreen {
    key: CatalogKey,
    rail: Arc<Rail>,
    title: String,
    scroll: UniformListScrollHandle,
    failed: bool,
    duplicate_pages: u8,
}

impl Discovery {
    pub(super) fn menu_open(&self) -> bool {
        self.popup.is_some()
    }
    pub(super) fn open(&self) {
        self.opened.set(true)
    }
    pub(super) fn clear_menu(&mut self) {
        self.popup = None
    }
    fn catalog_screen(&self, rail: &Rail) -> Option<&CatalogScreen> {
        let target = CatalogKey::new(rail);
        self.catalog_screens.iter().find(|state| state.key == target)
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
impl Discovery {
    pub(super) fn catalog_fixture_state(&self, rail: &Rail) -> (gpui::Pixels, bool) {
        let state = self.catalog_screen(rail).expect("catalog fixture screen missing");
        assert!(
            std::ptr::eq(state.rail.as_ref(), rail),
            "page and navigation cache must share the same catalog snapshot"
        );
        (state.scroll.0.borrow().base_handle.offset().y, state.failed)
    }
    pub(super) fn completed_search(&self) -> Option<SearchCompletion> {
        self.search.completion
    }
    pub(super) fn discover_settled(&self) -> bool {
        self.discover.settled()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    Kind,
    Catalog,
    Genre,
}

/// `GridCells.FixedSize`: how many cards of the user's size stand beside each other, and how far
/// their rows are apart.
#[derive(Clone, Copy)]
struct Cells {
    pad: f32,
    look: poster_card::Look,
    columns: usize,
    pitch: f32,
}
impl Cells {
    fn new(a: &Desktop, rail: &Rail, width: f32) -> Self {
        let pad = home::padding(width);
        let look = poster_shelf::look(a);
        let room = (width - pad * 2.).max(0.);
        let columns = (((room + GAP) / (look.width + GAP)) as usize).max(1);
        let named = !a.data.as_ref().is_some_and(|d| d.poster.hide_labels_enabled);
        let dated = !look.landscape && rail.items.iter().any(|item| item.release_info.is_some());
        let text = match (named, dated) {
            (false, _) => 0.,
            (_, false) => 6. + 21.6,
            _ => 6. + 21.6 + 6. + 17.28,
        };
        Self {
            pad,
            look,
            columns,
            pitch: look.height + text + ROW_GAP,
        }
    }
}

/// `posterGridColumnCountForViewport`.
fn skeleton_columns(width: f32, height: f32, poster: f32) -> usize {
    let by_width = |width: f32| match width {
        w if w >= 1400. => 7,
        w if w >= 1200. => 6,
        w if w >= 1000. => 5,
        w if w >= 840. => 4,
        _ => 3,
    };
    let own = by_width(width);
    let wide = ((width / height.max(1.) - 16. / 9.) / (32. / 9. - 16. / 9.)).clamp(0., 1.);
    if wide <= 0. {
        return own;
    }
    let reference = width.min(height * 16. / 9.);
    let columns = by_width(reference);
    let room = (reference - 32.).max(0.);
    let edge = (room - GAP * (columns - 1) as f32) / columns as f32;
    let target = edge + (poster - edge) * wide;
    let room = (width - 32.).max(0.);
    own.max(((room + GAP) / (target + GAP)).round() as usize)
}

fn grid(a: &Desktop, rail: &Arc<Rail>, cells: Cells, cx: &Context<Player>) -> Option<Div> {
    let state = a.discovery.catalog_screen(rail)?;
    let columns = cells.columns;
    let auto =
        (!a.loading && rail.more && !state.failed).then(|| (state.key.clone(), a.generation, rail.skip));
    let (count, weak, items) = (rail.items.len(), cx.weak_entity(), rail.clone());
    let list = uniform_list("catalog-grid", count.div_ceil(columns), move |rows, _, app| {
        if let Some((key, generation, skip)) = &auto
            && count.saturating_sub(rows.end * columns) <= (columns * 3).max(18)
        {
            let probe = (key.clone(), *generation, *skip);
            let target = weak.clone();
            // The render callback can run for measurement as well. Coalesce on a current
            // route/generation/cursor and never mutate state during layout.
            app.defer(move |app| {
                let _ = target.update(app, |v, cx| v.more_catalog(Some(probe), cx));
            });
        }
        weak.update(app, |v, cx| {
            let Some(a) = v.desktop.as_ref() else {
                return vec![];
            };
            rows.map(|row| {
                let mut strip = div().flex().items_start().gap(px(GAP)).h(px(cells.pitch));
                let cards = items.items.iter().enumerate().skip(row * columns);
                for (n, item) in cards.take(columns) {
                    let card = poster_card::card(("grid-card", n), item, cells.look, a, cx);
                    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                    let card = super::catalog_fixture::catalog_hit(card, n);
                    strip = strip.child(card);
                }
                strip
            })
            .collect()
        })
        .unwrap_or_default()
    })
    .track_scroll(&state.scroll)
    .size_full();
    let bar = scrollbar::vertical("catalog-scrollbar", &state.scroll, scrollbar::Tone::themed(a));
    // The bar is at the window's edge, past the page's own padding.
    let bar = div().absolute().inset_0().right(px(-cells.pad)).child(bar);
    Some(div().relative().size_full().child(list).child(bar))
}

pub(in crate::desktop) fn header(title: String, subtitle: Option<String>, cx: &Context<Player>) -> Div {
    let back = div()
        .id("catalog-back")
        .role(gpui::Role::Button)
        .aria_label(tr(cx, "action_back", "Back"))
        .tab_index(0)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .size(px(48.))
        .rounded_full()
        .hover(|style| style.bg(gpui::rgb(0x232323)))
        .focus_visible(|style| style.border_2().border_color(gpui::rgb(0xf5f7f8)))
        .child(
            gpui::svg()
                .path("nav-back")
                .size(px(24.))
                .text_color(gpui::rgb(0xf5f7f8)),
        )
        .on_click(cx.listener(|v, _, _, cx| v.back_screen(cx)))
        .on_key_down(cx.listener(|v, e: &gpui::KeyDownEvent, _, cx| {
            if !e.is_held && !e.keystroke.modifiers.modified()
                && matches!(e.keystroke.key.as_str(), "enter" | "space")
            {
                cx.stop_propagation();
                v.back_screen(cx);
            }
        }));
    div()
        .flex()
        .flex_col()
        .items_start()
        .flex_none()
        .pt(px(32.))
        .pb(px(24.))
        .child(back)
        .child(
            div()
                .mt(px(16.))
                .text_color(gpui::rgb(0xf5f7f8))
                .text_size(px(36. * SCALE))
                .line_height(px(44. * SCALE))
                .line_clamp(2)
                // Letters reach below their line, which the clamp would cut.
                .pb(px(8.))
                .mb(px(-8.))
                .child(title),
        )
        .children(subtitle.filter(|s| !s.trim().is_empty()).map(|subtitle| {
            div()
                .mt(px(6.))
                .text_color(gpui::rgb(0x969ca3))
                .text_size(px(14. * SCALE))
                .line_height(px(20. * SCALE))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(subtitle)
        }))
}

pub(super) fn screen(a: &Desktop, rail: &Arc<Rail>, width: f32, height: f32, cx: &Context<Player>) -> Div {
    let cells = Cells::new(a, rail, width);
    let status = a.discovery.catalog_screen(rail);
    let failed = status.is_some_and(|state| state.failed);
    let title = status.map_or_else(|| rail.catalog.entry.name.clone(), |state| state.title.clone());
    let head = header(title, Some(rail.catalog.manifest.name.clone()), cx);
    let again: fn(&mut Player, &mut Context<Player>) = |v, cx| v.more_catalog(None, cx);
    let body = if !rail.items.is_empty() {
        grid(a, rail, cells, cx).unwrap_or_else(div)
    } else if a.loading {
        // `CatalogSkeletonTile`.
        let tiles = skeleton_columns(width, height, poster_shelf::poster_look(a).width) * 3;
        let ground = shell::colors(a).background_elevated.to_rgb_u32();
        let radius = a
            .data
            .as_ref()
            .map_or(12, |d| d.poster.corner_radius_dp)
            .clamp(0, 32) as f32;
        let tall = cells.look.width / if cells.look.landscape { 1.77 } else { 0.68 };
        let tile = || {
            div()
                .flex_none()
                .w(px(cells.look.width))
                .h(px(tall.round()))
                .rounded(px(radius))
                .bg(gpui::rgb(ground))
        };
        div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_wrap()
            .content_start()
            .gap_x(px(GAP))
            .gap_y(px(ROW_GAP))
            .children((0..tiles).map(|_| tile()))
    } else if failed {
        let title = tr(cx, "catalog_load_failed_title", "Couldn’t load this catalog");
        let message = tr(cx, "catalog_load_failed", "Unable to load catalog items.");
        search::state_card(title, message, Some(again), a, cx)
    } else {
        let title = tr(cx, "catalog_empty_title", "No titles found");
        let message = tr(
            cx,
            "catalog_empty_message",
            "This catalog did not return any items.",
        );
        search::state_card(title, message, None, a, cx)
    };
    let more = !rail.items.is_empty();
    let footer = (more && a.loading).then(|| {
        div()
            .absolute()
            .bottom(px(12.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(toast::indicator("catalog-more", 22., Duration::ZERO, a))
    });
    let retry = (more && failed && !a.loading).then(|| {
        let label = tr(cx, "action_retry", "Retry");
        div()
            .absolute()
            .bottom(px(16.))
            .right(px(cells.pad))
            .child(super::view::button("catalog-more", label, cx, move |v, cx| {
                again(v, cx)
            }))
    });
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .px(px(cells.pad))
        .child(head)
        .child(div().flex_1().min_h_0().w_full().child(body))
        .children(footer)
        .children(retry)
}

impl Player {
    pub(super) fn catalog_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        width: f32,
        cx: &mut Context<Self>,
    ) -> bool {
        let a = self.app();
        let Page::Catalog(rail) = &a.page else {
            return false;
        };
        let Some(state) = a.discovery.catalog_screen(rail) else {
            return false;
        };
        let scroll = state.scroll.clone();
        let failed = state.failed;
        let cells = Cells::new(a, rail, width);
        let rows = rail.items.len().div_ceil(cells.columns);
        let (offset, tall) = {
            let list = &scroll.0.borrow().base_handle;
            (f32::from(list.offset().y), f32::from(list.bounds().size.height))
        };
        let page = (tall / cells.pitch).floor().max(1.) as usize;
        let mut current = (-offset / cells.pitch).floor().max(0.) as usize;
        match event.keystroke.key.as_str() {
            "pageup" => current = current.saturating_sub(page),
            "pagedown" if failed => {
                self.more_catalog(None, cx);
                cx.stop_propagation();
                return true;
            }
            "pagedown" if current.saturating_add(page) >= rows.saturating_sub(1) => {
                if !a.loading {
                    self.more_catalog(None, cx)
                }
                current = rows.saturating_sub(1);
            }
            "pagedown" => current = current.saturating_add(page),
            "home" => current = 0,
            "end" => current = rows.saturating_sub(1),
            _ => return false,
        };
        if rows > 0 {
            scroll.scroll_to_item_strict(current, gpui::ScrollStrategy::Top)
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(super) fn open_catalog(&mut self, rail: impl Into<Arc<Rail>>, cx: &mut Context<Self>) {
        let rail = rail.into();
        let a = self.app();
        let target = CatalogKey::new(&rail);
        let title = if matches!(a.page, Page::Section(Section::Home)) {
            home::row_title(&rail, &a.home.settings, cx)
        } else {
            rail.catalog.entry.name.clone()
        };
        let mut state = match a
            .discovery
            .catalog_screens
            .iter()
            .position(|state| state.key == target)
        {
            Some(index) => a.discovery.catalog_screens.remove(index).unwrap(),
            None => CatalogScreen {
                key: target,
                rail,
                title: title.clone(),
                scroll: Default::default(),
                failed: false,
                duplicate_pages: 0,
            },
        };
        state.title = title;
        let snapshot = state.rail.clone();
        a.discovery.catalog_screens.push_back(state);
        if a.discovery.catalog_screens.len() > 8 {
            a.discovery.catalog_screens.pop_front();
        }
        a.navigate(Page::Catalog(snapshot), true);
        cx.notify();
    }

    fn more_catalog(&mut self, probe: Option<(CatalogKey, u64, u32)>, cx: &mut Context<Self>) {
        let a = self.app();
        let Page::Catalog(rail) = &a.page else { return };
        let Some(state) = a.discovery.catalog_screen(rail) else {
            return;
        };
        if a.loading || !rail.more && !state.failed {
            return;
        }
        if let Some((target, generation, skip)) = probe
            && (target != state.key || generation != a.generation || skip != rail.skip || state.failed)
        {
            return;
        }
        let Some(data) = a.data.clone() else { return };
        let mut current = rail.clone();
        let target = state.key.clone();
        self.job(
            async move {
                let result = data
                    .page(
                        current.catalog.clone(),
                        &current.query,
                        current.genre.clone(),
                        current.skip,
                    )
                    .await;
                let added = result.map(|page| {
                    let previous = current.items.len();
                    // Only a successful fetched page forks the snapshot, off the UI thread.
                    Arc::make_mut(&mut current).append(page);
                    current.items.len() > previous
                });
                Ok((current, added))
            },
            cx,
            move |v, (mut result, added), _| {
                let a = v.app();
                let Some(state) = a
                    .discovery
                    .catalog_screens
                    .iter_mut()
                    .find(|state| state.key == target)
                else {
                    return;
                };
                let Ok(added) = added else {
                    state.failed = true;
                    return;
                };
                state.failed = false;
                state.duplicate_pages = if added {
                    0
                } else {
                    state.duplicate_pages.saturating_add(1)
                };
                if state.duplicate_pages >= 3 {
                    Arc::make_mut(&mut result).more = false;
                }
                state.rail = result.clone();
                a.page = Page::Catalog(result);
            },
        );
    }

    pub(super) fn dismiss_discover_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        popup::dismiss(self, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_very_wide_window_waits_with_more_columns() {
        assert_eq!(skeleton_columns(1_280., 720., 176.), 6);
        assert_eq!(skeleton_columns(700., 900., 176.), 3);
        assert_eq!(skeleton_columns(3_440., 1_440., 176.), 11);
    }
}
