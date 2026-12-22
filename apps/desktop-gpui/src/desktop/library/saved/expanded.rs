//! Virtualized expansion and explicit actions for one exact local Saved section.
pub(in crate::desktop) mod actions;
use super::{Display, Sort, category, category_name, effective_kind, poster_with_height};
use crate::desktop::{
    Desktop, Page, Player, Section, catalog,
    library::Screen,
    view::{col, muted, row},
};
use crate::services::{Data, Result};
use gpui::{
    Context, Div, FocusHandle, KeyDownEvent, Pixels, ScrollStrategy, UniformListScrollHandle, Window, div,
    prelude::*, px, uniform_list,
};
use nuvio_core::library::LibraryItem;
use nuvio_storage::Database;
use std::{cell::Cell, collections::BTreeSet, ops::Range, rc::Rc, sync::Arc};

pub(in crate::desktop) const PREVIEW_LIMIT: usize = 18;
type CardKey = (String, String);

fn key(item: &LibraryItem) -> CardKey {
    (item.kind.clone(), item.id.clone())
}

#[derive(Clone)]
pub(in crate::desktop) struct SavedOwner {
    db: Arc<Database>,
    profile: i32,
    category: String,
    sort: Sort,
    favorites: Option<Arc<BTreeSet<String>>>,
}

impl SavedOwner {
    fn new(data: &Data, display: &Display, category: String) -> Self {
        Self {
            db: data.db.clone(),
            profile: data.profile,
            category,
            sort: display.sort,
            favorites: display
                .favorites_only
                .then(|| Arc::new(display.favorites.clone())),
        }
    }

    fn check_binding(&self, data: &Data) -> Result<()> {
        if self.profile == data.profile && Arc::ptr_eq(&self.db, &data.db) {
            Ok(())
        } else {
            Err("This Saved section belongs to another profile. Reopen Library.".into())
        }
    }

    fn matches(&self, item: &LibraryItem) -> bool {
        category(item) == self.category && self.favorites.as_ref().is_none_or(|f| f.contains(&item.key()))
    }

    fn read(&self, data: &Data) -> Result<Vec<LibraryItem>> {
        self.check_binding(data)?;
        let mut rows = data.db.load_library(data.profile).map_err(|e| e.to_string())?;
        rows.retain(|item| self.matches(item));
        rows.sort_by(|a, b| self.sort.compare(a, b));
        Ok(rows)
    }

    pub(in crate::desktop) fn check_card(&self, data: &Data, kind: &str, id: &str) -> Result<()> {
        self.check_binding(data)?;
        // A single profile-local payload is sufficient for membership plus exact category.
        // This runs in the existing Details job, never in the render/input thread.
        if data
            .db
            .load_library_item(data.profile, kind, id)
            .map_err(|e| e.to_string())?
            .is_some_and(|item| item.kind == kind && item.id == id && self.matches(&item))
        {
            Ok(())
        } else {
            Err("This title is no longer in this Saved section.".into())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct GridLayout {
    pad: f32,
    cell: f32,
    artwork: f32,
    columns: usize,
    pitch: f32,
}

impl GridLayout {
    fn for_data(width: f32, data: Option<&Data>) -> Self {
        let style = data.map(|d| &d.poster);
        Self::new(
            width,
            style.map_or(126., |s| s.width_dp as f32),
            style.is_some_and(|s| s.catalog_landscape_mode_enabled),
        )
    }

    fn new(width: f32, base_width: f32, landscape: bool) -> Self {
        let pad = if width >= 1440. {
            32.
        } else if width >= 1024. {
            28.
        } else if width >= 768. {
            24.
        } else {
            16.
        };
        let available = (width - 2. * pad).max(1.);
        let base = (base_width.max(1.) * 1.4).round();
        let wanted = if landscape { base * 180. / 110. } else { base };
        let cell = wanted.min(available).max(1.);
        let artwork = if landscape {
            (cell / 1.77).round()
        } else {
            (cell * 1.47).round()
        };
        let columns = ((available + 12.) / (cell + 12.)).floor().max(1.) as usize;
        // The existing Saved card has a title and optional release year. Make every row
        // uniformly tall enough for both labels, with the release's 18px vertical gap.
        let pitch = artwork + 5. + 20. + 5. + 18. + 18.;
        Self {
            pad,
            cell,
            artwork,
            columns,
            pitch,
        }
    }
}

#[derive(Clone, Default)]
struct RouteEpoch(Rc<Cell<u64>>);

#[derive(Clone)]
struct RefreshTicket {
    route: RouteEpoch,
    generation: u64,
}

impl RouteEpoch {
    fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
    fn issue(&self) -> RefreshTicket {
        let generation = self.0.get().wrapping_add(1);
        self.0.set(generation);
        RefreshTicket {
            route: self.clone(),
            generation,
        }
    }
    fn accepts(&self, ticket: &RefreshTicket) -> bool {
        self.same(&ticket.route) && self.0.get() == ticket.generation
    }
}

#[derive(Clone)]
pub(in crate::desktop) struct SavedSection {
    owner: SavedOwner,
    rows: Arc<Vec<LibraryItem>>,
    route: RouteEpoch,
    layout: Cell<GridLayout>,
    scroll: UniformListScrollHandle,
    // At most one explicit focus handle for this route, irrespective of library size.
    focus: FocusHandle,
    cursor: Option<CardKey>,
    activated: Option<CardKey>,
    focus_pending: bool,
    actions: actions::Actions,
}

impl SavedSection {
    fn bound(&self, app: &Desktop) -> bool {
        app.data
            .as_ref()
            .is_some_and(|data| self.owner.check_binding(data).is_ok())
    }

    fn visible(&self) -> Range<usize> {
        let layout = self.layout.get();
        let state = self.scroll.0.borrow();
        let Some(viewport) = state.last_item_size else {
            return 0..0;
        };
        let height = f32::from(viewport.item.height);
        if height <= 0. || self.rows.is_empty() {
            return 0..0;
        }
        let offset = (-f32::from(state.base_handle.offset().y)).max(0.);
        let first = ((offset / layout.pitch).floor() as usize).saturating_mul(layout.columns);
        let last = (((offset + height) / layout.pitch).ceil() as usize).saturating_mul(layout.columns);
        first.min(self.rows.len())..last.min(self.rows.len())
    }

    fn index_of(&self, wanted: &CardKey) -> Option<usize> {
        self.rows
            .iter()
            .position(|item| item.kind == wanted.0 && item.id == wanted.1)
    }

    fn visible_index(&self, kind: &str, id: &str) -> Option<usize> {
        self.visible().find(|&index| {
            let item = &self.rows[index];
            item.kind == kind && item.id == id && self.owner.matches(item)
        })
    }

    pub(in crate::desktop) fn card_owner(&self, app: &Desktop, kind: &str, id: &str) -> Option<SavedOwner> {
        (!app.loading && self.bound(app) && self.visible_index(kind, id).is_some())
            .then(|| self.owner.clone())
    }

    // Only call after card_owner succeeds; no unbound or invisible key is retained.
    pub(in crate::desktop) fn note_activation(&mut self, kind: &str, id: &str) {
        if self.visible_index(kind, id).is_some() {
            let target = (kind.to_owned(), id.to_owned());
            self.activated = Some(target.clone());
            self.cursor = Some(target);
            self.focus_pending = true;
        }
    }

    fn select_index(&mut self, index: usize) {
        let Some(item) = self.rows.get(index) else {
            return;
        };
        self.cursor = Some(key(item));
        self.focus_pending = true;
        self.scroll
            .scroll_to_item(index / self.layout.get().columns, ScrollStrategy::Top);
    }

    fn owns_refresh(&self, ticket: &RefreshTicket, active: Option<&Data>) -> bool {
        self.route.accepts(ticket) && active.is_some_and(|d| self.owner.check_binding(d).is_ok())
    }

    fn restore(&mut self, rows: Vec<LibraryItem>, offset: gpui::Point<Pixels>) {
        self.rows = Arc::new(rows);
        self.scroll.0.borrow().base_handle.set_offset(offset);
        // Keep the activated title and its scroll position where possible. If it was removed,
        // select the nearest surviving row at the prior offset, not a stale title.
        let layout = self.layout.get();
        let fallback = (((-f32::from(offset.y)).max(0.) / layout.pitch).floor() as usize)
            .saturating_mul(layout.columns)
            .min(self.rows.len().saturating_sub(1));
        let target = self
            .activated
            .as_ref()
            .and_then(|k| self.index_of(k))
            .unwrap_or(fallback);
        self.activated = None;
        self.cursor = None;
        self.focus_pending = false;
        if let Some(item) = self.rows.get(target) {
            self.cursor = Some(key(item));
            self.focus_pending = true;
            let top = (-f32::from(offset.y)).max(0.);
            let height = self
                .scroll
                .0
                .borrow()
                .last_item_size
                .map_or(0., |size| f32::from(size.item.height));
            let row = target / layout.columns;
            let row_top = row as f32 * layout.pitch;
            // A partially visible pointer-selected row must also retain its exact offset.
            // Non-strict scroll_to_item still moves a partially clipped row, so only
            // request scrolling if the target has actually left the previous viewport.
            if !(height > 0. && row_top < top + height && row_top + layout.pitch > top) {
                self.scroll.scroll_to_item(row, ScrollStrategy::Top);
            }
        }
    }
}

pub(in crate::desktop) fn render_section(
    section: &SavedSection,
    app: &Desktop,
    width: f32,
    _height: f32,
    cx: &Context<Player>,
) -> Div {
    let layout = GridLayout::for_data(width, app.data.as_ref());
    if !section.bound(app) {
        return col()
            .size_full()
            .child(
                catalog::header(
                    crate::locale::tr(cx, "compose_nav_library", "Library").into(),
                    None,
                    cx,
                )
                .px(px(layout.pad)),
            )
            .child(muted("Reopen Library to view this Saved section.").px(px(layout.pad)));
    }
    section.layout.set(layout);
    let mut surface = col().size_full().gap_0().child(
        catalog::header(
            category_name(&section.owner.category, app, cx),
            Some(crate::locale::tr(cx, "compose_catalog_subtitle_library", "Library").into()),
            cx,
        )
        .px(px(layout.pad))
        .flex_none(),
    );
    if app.loading {
        return surface;
    }
    if section.rows.is_empty() {
        return surface.child(muted("No saved titles remain in this section.").px(px(layout.pad)));
    }
    let count = section.rows.len();
    let route = section.route.clone();
    let snapshot = section.rows.clone();
    let scroll = section.scroll.clone();
    let entity = cx.weak_entity();
    let nrows = count.div_ceil(layout.columns);
    let list_id = ("saved-section-grid", Rc::as_ptr(&route.0) as usize);
    let list = uniform_list(list_id, nrows, move |range, _, app| {
        entity
            .update(app, |v, cx| {
                let a = v.app();
                let Page::LibraryExtras(Screen::SavedSection(s)) = &a.page else {
                    return vec![];
                };
                if !s.route.same(&route) || !Arc::ptr_eq(&s.rows, &snapshot) || !s.bound(a) || a.loading {
                    return vec![];
                }
                range
                    .map(|r| {
                        let mut strip = row().gap(px(12.)).h(px(layout.pitch)).items_start();
                        for index in r.saturating_mul(layout.columns)
                            ..(r.saturating_add(1).saturating_mul(layout.columns)).min(count)
                        {
                            if let Some(item) = s.rows.get(index) {
                                let card =
                                    poster_with_height(a, item, Some(layout.cell), Some(layout.artwork), cx)
                                        .when(
                                            s.cursor
                                                .as_ref()
                                                .is_some_and(|k| item.kind == k.0 && item.id == k.1),
                                            |e| e.track_focus(&s.focus),
                                        );
                                strip = strip.child(card);
                            }
                        }
                        strip
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
    .track_scroll(&scroll)
    .size_full();
    let bar = crate::desktop::scrollbar::vertical(
        "saved-section-scrollbar",
        &scroll,
        crate::desktop::scrollbar::Tone::themed(app),
    );
    surface = surface.child(
        div()
            .relative()
            .px(px(layout.pad))
            .pt(px(12.))
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .child(bar),
    );
    surface
}

impl Player {
    pub(in crate::desktop) fn open_saved_section(&mut self, kind: String, cx: &mut Context<Self>) {
        let app = self.app();
        let Some(data) = app.data.clone() else { return };
        let p = &app.library_display;
        if app.loading
            || !matches!(app.page, Page::Section(Section::Library))
            || p.vertical
            || p.cloud
            || effective_kind(p, &app.lib).is_some_and(|selected| selected != kind.as_str())
            || app
                .lib
                .iter()
                .filter(|item| {
                    category(item) == kind && (!p.favorites_only || p.favorites.contains(&item.key()))
                })
                .nth(PREVIEW_LIMIT)
                .is_none()
        {
            return;
        }
        let owner = SavedOwner::new(&data, p, kind);
        self.job(
            async move {
                let rows = owner.read(&data)?;
                if rows.len() <= PREVIEW_LIMIT {
                    return Err("This Saved section changed. Reopen Library.".into());
                }
                Ok((owner, rows))
            },
            cx,
            |v, (owner, rows), cx| {
                let app = v.app();
                if !matches!(app.page, Page::Section(Section::Library))
                    || !app.data.as_ref().is_some_and(|d| owner.check_binding(d).is_ok())
                {
                    return;
                }
                let cursor = rows.first().map(key);
                app.library_display.menu = None;
                app.navigate(
                    Page::LibraryExtras(Screen::SavedSection(SavedSection {
                        owner,
                        rows: Arc::new(rows),
                        route: Default::default(),
                        layout: Cell::new(GridLayout::new(1024., 126., false)),
                        scroll: UniformListScrollHandle::new(),
                        focus: cx.focus_handle(),
                        cursor,
                        activated: None,
                        focus_pending: true,
                        actions: actions::Actions::new(cx),
                    })),
                    true,
                );
                cx.notify();
            },
        );
    }

    pub(in crate::desktop) fn refresh_saved_section(&mut self, cx: &mut Context<Self>) {
        let app = self.app();
        let Some(data) = app.data.clone() else { return };
        let Page::LibraryExtras(Screen::SavedSection(section)) = &mut app.page else {
            return;
        };
        if section.owner.check_binding(&data).is_err() {
            return;
        }
        section.reset_actions();
        let owner = section.owner.clone();
        let ticket = section.route.issue();
        let prior_offset = section.scroll.0.borrow().base_handle.offset();
        section.rows = Arc::new(Vec::new());
        section.focus_pending = false;
        self.job(async move { owner.read(&data) }, cx, move |v, rows, cx| {
            let app = v.app();
            let active = app.data.as_ref();
            let Page::LibraryExtras(Screen::SavedSection(section)) = &mut app.page else {
                return;
            };
            // Route instance, latest request, and DB/profile identity independently match.
            if !section.owns_refresh(&ticket, active) {
                return;
            }
            section.restore(rows, prior_offset);
            cx.notify();
        });
    }

    // Call once at the beginning of desktop rendering, before borrowing Desktop immutably.
    pub(in crate::desktop) fn apply_saved_section_focus(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let app = self.app();
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut app.page else {
            return;
        };
        if !app
            .data
            .as_ref()
            .is_some_and(|d| s.owner.check_binding(d).is_ok())
        {
            s.reset_actions();
            s.focus_pending = false;
            s.cursor = None;
            s.activated = None;
            if window.focused(cx).as_ref() == Some(&s.focus) {
                window.blur(cx);
            }
            return;
        }
        if s.set_menu_focus(window, cx) {
            return;
        }
        if !app.loading && std::mem::take(&mut s.focus_pending) && s.cursor.is_some() {
            // Details can be resized while the Saved route is mounted only in Back history.
            // Relocate the target using the new column geometry, never reuse an old row index.
            let layout = GridLayout::for_data(window.viewport_size().width.into(), app.data.as_ref());
            if layout != s.layout.get() {
                s.layout.set(layout);
                if let Some(index) = s.cursor.as_ref().and_then(|k| s.index_of(k)) {
                    s.scroll
                        .scroll_to_item(index / layout.columns, ScrollStrategy::Top);
                }
            }
            s.focus.focus(window, cx);
        }
    }

    // The card handler supplies its exact visible identity; root fallback handles navigation
    // when wheel scrolling has unmounted the previously focused card.
    pub(in crate::desktop) fn saved_section_key(
        &mut self,
        from: Option<(&str, &str)>,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = event.keystroke.modifiers;
        let options = !event.is_held && event.keystroke.key == "f10" && modifiers.shift
            && !modifiers.control && !modifiers.alt && !modifiers.platform;
        if modifiers.modified() && !options {
            return false;
        }
        let app = self.app();
        if app.loading {
            return false;
        }
        let Page::LibraryExtras(Screen::SavedSection(s)) = &mut app.page else {
            return false;
        };
        if !app
            .data
            .as_ref()
            .is_some_and(|d| s.owner.check_binding(d).is_ok())
            || s.rows.is_empty()
        {
            return false;
        }
        let layout = s.layout.get();
        let visible = s.visible();
        if visible.is_empty() {
            return false;
        }
        let start = match from {
            Some((kind, id)) => match s.visible_index(kind, id) {
                Some(i) => i,
                None => return false,
            },
            None => s
                .cursor
                .as_ref()
                .and_then(|key| s.visible_index(&key.0, &key.1))
                .unwrap_or(visible.start),
        };
        if options {
            let item = &s.rows[start];
            let (kind, id) = (item.kind.clone(), item.id.clone());
            self.open_saved_section_actions(kind, id, cx);
            cx.stop_propagation();
            return true;
        }
        let max = s.rows.len() - 1;
        let page_rows = (visible.len() / layout.columns).max(1);
        let index = match event.keystroke.key.as_str() {
            "left" => start.saturating_sub(1),
            "right" => start.saturating_add(1).min(max),
            "up" => start.saturating_sub(layout.columns),
            "down" => start.saturating_add(layout.columns).min(max),
            "home" => 0,
            "end" => max,
            "pageup" => start.saturating_sub(page_rows.saturating_mul(layout.columns)),
            "pagedown" => start
                .saturating_add(page_rows.saturating_mul(layout.columns))
                .min(max),
            _ => return false,
        };
        s.select_index(index);
        cx.notify();
        cx.stop_propagation();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_epoch_rejects_another_route_and_older_request() {
        let a = RouteEpoch::default();
        let b = RouteEpoch::default();
        let t1 = a.issue();
        let t2 = a.issue();
        assert!(!b.accepts(&t2));
        assert!(!a.accepts(&t1));
        assert!(a.accepts(&t2));
        assert!(a.clone().accepts(&t2));
    }

    #[test]
    fn release_insets_and_landscape_width_drive_columns() {
        let p = GridLayout::new(1440., 126., false);
        assert_eq!((p.pad, p.cell, p.columns), (32., 176., 7));
        let l = GridLayout::new(1440., 126., true);
        assert_eq!(l.pad, 32.);
        assert!((l.cell - 288.).abs() < 1.);
        assert_eq!(l.columns, 4);
        assert_eq!(GridLayout::new(700., 126., false).pad, 16.);
    }
}
