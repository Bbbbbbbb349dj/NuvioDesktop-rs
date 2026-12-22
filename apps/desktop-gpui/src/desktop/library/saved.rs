mod action_gate;
mod card_intent;
mod expanded;
mod expanded_overlay;
pub(in crate::desktop) use card_intent::Input as SavedInput;
pub(in crate::desktop) use expanded::actions::overlay as expanded_actions_overlay;
use expanded::PREVIEW_LIMIT;
pub(in crate::desktop) use expanded::{SavedSection, render_section};
use super::*;
use gpui::{FontWeight, SharedString, Stateful};
use nuvio_core::library::LibraryItem;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sort {
    #[default]
    AddedDescending,
    AddedAscending,
    TitleAscending,
    TitleDescending,
}
impl Sort {
    fn compare(self, a: &LibraryItem, b: &LibraryItem) -> std::cmp::Ordering {
        let alpha = || {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        };
        match self {
            Sort::AddedDescending => b.saved_at_epoch_ms.cmp(&a.saved_at_epoch_ms).then_with(alpha),
            Sort::AddedAscending => a.saved_at_epoch_ms.cmp(&b.saved_at_epoch_ms).then_with(alpha),
            Sort::TitleAscending => alpha(),
            Sort::TitleDescending => alpha().reverse(),
        }
    }

    const ALL: [Self; 4] = [
        Self::AddedDescending,
        Self::AddedAscending,
        Self::TitleAscending,
        Self::TitleDescending,
    ];
    fn label(self, cx: &gpui::App) -> &'static str {
        let (key, english) = match self {
            Self::AddedDescending => ("library_sort_added_desc", "Recently Added"),
            Self::AddedAscending => ("library_sort_added_asc", "Oldest Added"),
            Self::TitleAscending => ("library_sort_title_asc", "Title A–Z"),
            Self::TitleDescending => ("library_sort_title_desc", "Title Z–A"),
        };
        crate::locale::tr(cx, key, english)
    }
    fn key(self) -> &'static str {
        match self {
            Self::AddedDescending => "ADDED_DESC",
            Self::AddedAscending => "ADDED_ASC",
            Self::TitleAscending => "TITLE_ASC",
            Self::TitleDescending => "TITLE_DESC",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum WatchedFilter {
    #[default]
    All,
    Watched,
    Unwatched,
}
impl WatchedFilter {
    const ALL: [Self; 3] = [Self::All, Self::Watched, Self::Unwatched];
    fn label(self, cx: &Context<Player>) -> &'static str {
        match self {
            Self::All => crate::locale::tr(cx, "library_watched_filter_all", "All"),
            Self::Watched => crate::locale::tr(cx, "library_watched_filter_watched", "Watched"),
            Self::Unwatched => crate::locale::tr(cx, "library_watched_filter_unwatched", "Unwatched"),
        }
    }
}

#[derive(Clone, Default)]
pub(in crate::desktop) struct Display {
    vertical: bool,
    sort: Sort,
    kind: Option<String>,
    favorites_only: bool,
    favorites: BTreeSet<String>,
    watched: WatchedFilter,
    genre: Option<String>,
    year: Option<u16>,
    watched_titles: BTreeSet<String>,
    menu: Option<Menu>,
    cloud: bool,
    pub(super) cloud_view: super::cloud::View,
    batches: BTreeMap<String, usize>,
}
impl Display {
    pub(super) fn enter_cloud(&mut self) -> bool {
        if self.cloud {
            return false;
        }
        self.cloud = true;
        self.cloud_view = Default::default();
        self.menu = None;
        true
    }

    pub(in crate::desktop) fn clear_cloud(&mut self) {
        self.cloud = false;
        self.cloud_view = Default::default();
    }
}

#[derive(Clone)]
enum Menu {
    Sort,
    Type,
    Watched,
    Genre,
    Year,
    Actions,
    Title(Arc<LibraryItem>),
}

const PREFS: &str = "nuvio.libraryDisplaySettings";
const FAVORITES: &str = "native_library_favorites";
fn read_setting(d: &crate::services::Data, key: &str) -> super::super::Result<Option<String>> {
    d.db.get_setting(&nuvio_storage::profile_setting_key(key, d.profile))
        .map_err(|e| e.to_string())
}
fn category(item: &LibraryItem) -> String {
    item.media_category
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(&item.kind)
        .trim()
        .to_ascii_lowercase()
}
fn release_year(item: &LibraryItem) -> Option<u16> {
    let raw = item.release_info.as_deref()?;
    // The Saved projection uses the first four consecutive decimal digits in release information.
    let bytes = raw
        .as_bytes()
        .windows(4)
        .find(|digits| digits.iter().all(u8::is_ascii_digit))?;
    std::str::from_utf8(bytes).ok()?.parse().ok()
}
fn has_genre(item: &LibraryItem, key: &str) -> bool {
    item.genres.iter().any(|g| g.trim().to_lowercase() == key)
}
#[derive(Default)]
struct Facets<'a> {
    genre: Option<&'a str>,
    year: Option<u16>,
    genres: BTreeMap<String, (String, usize)>,
    years: BTreeMap<u16, usize>,
}
impl<'a> Facets<'a> {
    fn new(model: &'a Display, library: &[LibraryItem]) -> Self {
        if !model.vertical {
            return Self::default();
        }
        let mut f = Self::default();
        let selected = effective_kind(model, library);
        let base = library
            .iter()
            .filter(|r| selected.is_none_or(|k| k == category(r)));
        f.genre = model
            .genre
            .as_deref()
            .filter(|g| base.clone().any(|item| has_genre(item, g)));
        f.year = model
            .year
            .filter(|y| base.clone().any(|item| release_year(item) == Some(*y)));
        for item in base {
            let year = release_year(item);
            if f.year.is_none_or(|y| Some(y) == year) {
                for genre in item.genres.iter().map(|g| g.trim()).filter(|g| !g.is_empty()) {
                    let entry = f
                        .genres
                        .entry(genre.to_lowercase())
                        .or_insert_with(|| (genre.to_owned(), 0));
                    entry.1 += 1;
                }
            }
            if let Some(year) = year
                && f.genre.is_none_or(|genre| has_genre(item, genre))
            {
                *f.years.entry(year).or_default() += 1;
            }
        }
        f
    }
    fn matches(&self, item: &LibraryItem) -> bool {
        self.genre.is_none_or(|g| has_genre(item, g))
            && self.year.is_none_or(|y| release_year(item) == Some(y))
    }
}
fn effective_kind<'a>(model: &'a Display, entries: &[LibraryItem]) -> Option<&'a str> {
    model
        .kind
        .as_deref()
        .filter(|selected| entries.iter().any(|entry| category(entry) == *selected))
}
impl Display {
    /// The filters last for the session; the rest is read from the profile.
    pub(in crate::desktop) fn keep_filters(&mut self, shown: &Self) {
        self.watched = shown.watched;
        self.genre = shown.genre.clone();
        self.year = shown.year;
        self.batches = shown.batches.clone();
    }
    pub(in crate::desktop) fn set_watched_titles(&mut self, titles: BTreeSet<String>) {
        self.watched_titles = titles
    }
    pub(in crate::desktop) fn close_menu(&mut self) -> bool {
        self.cloud_view.dismiss_files() || self.menu.take().is_some()
    }
    pub(in crate::desktop) fn load(d: &crate::services::Data) -> super::super::Result<Self> {
        let prefs = read_setting(d, PREFS)?
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .unwrap_or_default();
        let kind = prefs["selected_type"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        Ok(Self {
            vertical: prefs["layout_mode"] == "VERTICAL",
            sort: Sort::ALL
                .into_iter()
                .find(|s| prefs["sort_option"] == s.key())
                .unwrap_or_default(),
            favorites_only: prefs["favorites_only"].as_bool().unwrap_or_default(),
            favorites: read_setting(d, FAVORITES)?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
            kind,
            ..Default::default()
        })
    }
    fn persist(&self, d: &crate::services::Data, save_favorites: bool) -> super::super::Result<()> {
        let (key, value) = if save_favorites {
            (
                FAVORITES,
                serde_json::to_string(&self.favorites).map_err(|e| e.to_string())?,
            )
        } else {
            (
                PREFS,
                json!({"layout_mode":if self.vertical{"VERTICAL"}else{"HORIZONTAL"},
             "sort_option":self.sort.key(),"selected_type":self.kind,"favorites_only":self.favorites_only})
                .to_string(),
            )
        };
        d.db.set_setting(&nuvio_storage::profile_setting_key(key, d.profile), &value)
            .map_err(|e| e.to_string())
    }
    fn sections<'a>(&self, library: &'a [LibraryItem]) -> BTreeMap<String, Vec<&'a LibraryItem>> {
        let mut sections: BTreeMap<String, Vec<_>> = BTreeMap::new();
        let facets = Facets::new(self, library);
        let selected = effective_kind(self, library);
        for item in library {
            let category = category(item);
            if selected.is_some_and(|kind| kind != category)
                || !facets.matches(item)
                || self.favorites_only && !self.favorites.contains(&item.key())
                || self.vertical
                    && match self.watched {
                        WatchedFilter::All => false,
                        WatchedFilter::Watched => !self.watched_titles.contains(&item.key()),
                        WatchedFilter::Unwatched => self.watched_titles.contains(&item.key()),
                    }
            {
                continue;
            }
            sections.entry(category).or_default().push(item);
        }
        for rows in sections.values_mut() {
            self.sort_rows(rows)
        }
        sections
    }
    fn sort_rows(&self, rows: &mut [&LibraryItem]) {
        rows.sort_by(|a, b| self.sort.compare(a, b));
    }
}

fn category_name(kind: &str, a: &Desktop, cx: &gpui::App) -> String {
    // A provider category is opaque text, even when it happens to match a known media kind.
    if let Some(name) = a
        .lib
        .iter()
        .filter_map(|i| i.media_category.as_deref())
        .find(|name| !name.is_empty() && name.eq_ignore_ascii_case(kind))
    {
        return name.to_owned();
    }
    let (key, english) = match kind {
        "movie" => ("media_movies", "Movies"),
        "series" => ("media_series", "TV Shows"),
        "anime" => ("media_anime", "Anime"),
        "" => ("library_other", "Other"),
        _ => return kind.to_owned(),
    };
    crate::locale::tr(cx, key, english).to_owned()
}

pub(super) fn action_glyph(symbol: &'static str) -> gpui::Canvas<()> {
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

fn icon(
    id: &'static str,
    label: &'static str,
    symbol: &'static str,
    cx: &Context<Player>,
    handler: impl Fn(&mut Player, &mut gpui::Window, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .size(px(50.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(23.))
        .text_color(rgb(0x9ca0a6))
        .hover(|s| s.text_color(rgb(0xffffff)))
        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)).rounded(px(9.)))
        .on_click(cx.listener(move |v, _, w, cx| handler(v, w, cx)))
        .child(action_glyph(symbol))
}
fn chip(
    id: &'static str,
    name: &'static str,
    selected: bool,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    button(id, name, cx, action)
        .role(Role::Tab)
        .aria_selected(selected)
        .h(px(31.))
        .min_w(px(70.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .px(px(9.))
        .py_0()
        .text_size(px(13.))
        .border_1()
        .border_color(rgb(if selected { 0x838388 } else { 0x1d1d21 }))
        .bg(rgb(if selected { 0x2d2d2e } else { 0x1d1d21 }))
        .text_color(rgb(if selected { 0xf6f6f7 } else { 0x9ca0a6 }))
        .font_weight(if selected {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        })
}
fn filter_chip(
    id: &'static str,
    label: String,
    cx: &Context<Player>,
    click: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    button(id, label, cx, click)
        .h(px(34.))
        .flex()
        .items_center()
        .justify_between()
        .px(px(12.))
        .py_0()
        .gap(px(8.))
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().text_size(px(13.)).text_color(rgb(0x9ca0a6)).child("⌄"))
        .bg(rgb(0x1b1b1c))
}
fn popup(id: &'static str) -> Stateful<Div> {
    col()
        .id(id)
        .absolute()
        .top(px(34.))
        .left_0()
        .w(px(180.))
        .max_h(px(320.))
        .gap_0()
        .py(px(8.))
        .bg(rgb(0x222222))
        .rounded(px(12.))
        .overflow_y_scroll()
        .occlude()
}
fn popup_option(
    id: (&'static str, usize),
    label: String,
    chosen: bool,
    cx: &Context<Player>,
    click: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    button(id, label, cx, click)
        .h(px(48.))
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .px(px(12.))
        .py_0()
        .rounded(px(0.))
        .bg(rgb(0x222222))
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .when(chosen, |row| row.child(div().mr(px(5.)).child("✓")))
}
fn toggle_menu(v: &mut Player, kind: Menu, cx: &mut Context<Player>) {
    let p = &mut v.app().library_display;
    p.menu = if p
        .menu
        .as_ref()
        .is_some_and(|open| std::mem::discriminant(open) == std::mem::discriminant(&kind))
    {
        None
    } else {
        Some(kind)
    };
    cx.notify()
}
fn facet_value(label: &str, count: usize) -> String {
    format!("{label} ({count})")
}
pub(in crate::desktop) fn render(a: &Desktop, width: f32, narrow: bool, cx: &Context<Player>) -> Div {
    let p = &a.library_display;
    // The global screen gutter is 32 px at desktop widths. The release Library uses 16.
    let inset = if narrow { 0. } else { -16. };
    let mut surface = col()
        .mx(px(inset))
        .mt(px(if narrow { -6. } else { -22. }))
        .gap_0();
    let actions = row()
        .gap_0()
        .child(icon(
            "library-fullscreen",
            crate::locale::tr(cx, "action_fullscreen", "Fullscreen"),
            "⛶",
            cx,
            |_, w, _| w.toggle_fullscreen(),
        ))
        .when(!p.cloud, |actions| {
            actions
                .child(icon(
                    "library-layout",
                    if p.vertical {
                        crate::locale::tr(cx, "library_layout_show_horizontal", "Show horizontal shelves")
                    } else {
                        crate::locale::tr(cx, "library_layout_show_vertical", "Show vertical grid")
                    },
                    if p.vertical { "▤" } else { "▦" },
                    cx,
                    |v, _, cx| v.change_library_display(false, |p| p.vertical = !p.vertical, cx),
                ))
                .child(icon(
                    "library-menu",
                    "Library menu: collections, history and filters",
                    "⋯",
                    cx,
                    |v, _, cx| {
                        let p = &mut v.app().library_display;
                        p.menu = if matches!(p.menu, Some(Menu::Actions)) {
                            None
                        } else {
                            Some(Menu::Actions)
                        };
                        cx.notify()
                    },
                ))
        })
        .child(icon(
            "library-downloads",
            crate::locale::tr(cx, "compose_settings_root_downloads_title", "Downloads"),
            "⤓",
            cx,
            |v, _, cx| v.open_downloads(cx),
        ));
    surface = surface.child(
        row()
            .h(px(48.))
            .gap_0()
            .justify_between()
            .child(
                div()
                    .text_size(px(38.5))
                    .mt(px(1.))
                    .line_height(px(48.))
                    .font_weight(FontWeight::BOLD)
                    .child(crate::locale::tr(cx, "compose_nav_library", "Library")),
            )
            .child(actions),
    );
    surface = surface.child(
        row()
            .id("library-source-tabs")
            .role(Role::TabList)
            .gap(px(8.))
            .mt(px(4.))
            .child(chip(
                "library-saved",
                crate::locale::tr(cx, "library_source_saved", "Saved"),
                !p.cloud,
                cx,
                |v, cx| {
                    if v.app().library_display.cloud {
                        v.app().library_display.clear_cloud();
                        v.app().fields.clear_cloud_library_search();
                        v.section(crate::desktop::Section::Library, cx);
                    }
                },
            ))
            .child(chip(
                "library-cloud",
                crate::locale::tr(cx, "library_source_cloud", "Cloud"),
                p.cloud,
                cx,
                Player::open_cloud_library,
            )),
    );
    if let Some(Menu::Actions) = p.menu {
        let mut choices = col().mt(px(12.)).rounded(px(12.)).p_3().bg(rgb(0x1d1d1f));
        choices = choices.child(
            row()
                .flex_wrap()
                .child(super::actions(cx))
                .child(button("watch-history", "Watch history", cx, Player::open_history))
                .child(button(
                    "library-favorite-filter",
                    if p.favorites_only {
                        "Show all saved"
                    } else {
                        "Show favorites"
                    },
                    cx,
                    |v, cx| v.change_library_display(false, |p| p.favorites_only = !p.favorites_only, cx),
                )),
        );
        let mut kinds: BTreeSet<String> = a
            .lib
            .iter()
            .map(|i| {
                i.media_category
                    .as_ref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&i.kind)
                    .to_ascii_lowercase()
            })
            .collect();
        kinds.insert(String::new());
        let mut filters = row().flex_wrap();
        for (i, key) in kinds.into_iter().enumerate() {
            let name = if key.is_empty() {
                crate::locale::tr(cx, "library_filter_all_types", "All types").into()
            } else {
                category_name(&key, a, cx)
            };
            let selected = p.kind.as_deref().unwrap_or("") == key;
            filters = filters.child(button(
                ("library-filter", i),
                format!("{}{}", if selected { "✓ " } else { "" }, name),
                cx,
                move |v, cx| {
                    let key = (!key.is_empty()).then(|| key.clone());
                    v.change_library_display(false, move |p| p.kind = key, cx)
                },
            ));
        }
        surface = surface.child(choices.child(filters));
    }
    if p.cloud {
        return div().child(surface.child(super::cloud::view(&p.cloud_view, a, cx)));
    }
    let mut toolbar = row().gap(px(8.)).mt(px(18.));
    if p.vertical {
        let all = crate::locale::tr(cx, "library_filter_all_types", "All Types");
        let label = effective_kind(p, &a.lib)
            .map(|k| category_name(k, a, cx))
            .unwrap_or_else(|| all.into());
        let mut control = div().relative().flex_none().child(
            filter_chip("library-type", label, cx, |v, cx| toggle_menu(v, Menu::Type, cx)).w(px(112.)),
        );
        if matches!(p.menu, Some(Menu::Type)) {
            let mut types = a
                .lib
                .iter()
                .map(category)
                .filter(|k| !k.is_empty())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            types.sort_by_key(|key| {
                ["movie", "series", "tv", "show", "anime"]
                    .iter()
                    .position(|k| *k == key.as_str())
                    .unwrap_or(5)
            });
            let mut choices = popup("library-type-popup");
            for (i, key) in std::iter::once(String::new()).chain(types).enumerate() {
                let chosen = effective_kind(p, &a.lib).unwrap_or("") == key;
                let label = if key.is_empty() {
                    all.into()
                } else {
                    category_name(&key, a, cx)
                };
                choices = choices.child(popup_option(
                    ("library-vertical-type", i),
                    label,
                    chosen,
                    cx,
                    move |v, cx| {
                        let value = (!key.is_empty()).then(|| key.clone());
                        v.change_library_display(
                            false,
                            move |p| {
                                p.kind = value;
                                p.menu = None;
                            },
                            cx,
                        );
                    },
                ));
            }
            control = control.child(gpui::deferred(choices));
        }
        toolbar = toolbar.child(control);
    }
    let mut sort = div().relative().flex_none().child(
        filter_chip("library-sort", p.sort.label(cx).to_owned(), cx, |v, cx| {
            toggle_menu(v, Menu::Sort, cx)
        })
        .w(px(162.)),
    );
    if matches!(p.menu, Some(Menu::Sort)) {
        let mut choices = popup("library-sort-popup");
        for (i, value) in Sort::ALL.into_iter().enumerate() {
            choices = choices.child(popup_option(
                ("library-sort-option", i),
                value.label(cx).into(),
                p.sort == value,
                cx,
                move |v, cx| {
                    v.change_library_display(
                        false,
                        move |p| {
                            p.sort = value;
                            p.menu = None;
                        },
                        cx,
                    )
                },
            ));
        }
        sort = sort.child(gpui::deferred(choices));
    }
    surface = surface.child(toolbar.child(sort));
    if p.vertical {
        let all = crate::locale::tr(cx, "library_type_all", "All");
        let facets = Facets::new(p, &a.lib);
        let mut filters = row().gap(px(8.)).mt(px(8.)).w_full();
        if !facets.genres.is_empty() {
            let selected = facets
                .genre
                .and_then(|k| facets.genres.get(k))
                .map(|(label, _)| label.as_str())
                .unwrap_or(all);
            let name = crate::locale::tr(cx, "library_filter_genre", "Genre");
            let mut control = div().relative().flex_1().min_w_0().child(
                filter_chip("library-genre", format!("{name}: {selected}"), cx, |v, cx| {
                    toggle_menu(v, Menu::Genre, cx)
                })
                .w_full(),
            );
            if matches!(p.menu, Some(Menu::Genre)) {
                let mut choices = popup("library-genre-popup");
                let genres = std::iter::once((None, all.to_owned())).chain(
                    facets
                        .genres
                        .iter()
                        .map(|(key, (label, count))| (Some(key.clone()), facet_value(label, *count))),
                );
                for (i, (value, label)) in genres.enumerate() {
                    let chosen = value.as_deref() == facets.genre;
                    choices = choices.child(popup_option(
                        ("library-genre-option", i),
                        label,
                        chosen,
                        cx,
                        move |v, cx| {
                            let p = &mut v.app().library_display;
                            p.genre = value.clone();
                            p.menu = None;
                            p.batches.clear();
                            cx.notify()
                        },
                    ));
                }
                control = control.child(gpui::deferred(choices));
            }
            filters = filters.child(control);
        }
        if !facets.years.is_empty() {
            let selected = facets
                .year
                .map(|year| year.to_string())
                .unwrap_or_else(|| all.into());
            let name = crate::locale::tr(cx, "library_filter_year", "Year");
            let mut control = div().relative().flex_1().min_w_0().child(
                filter_chip("library-year", format!("{name}: {selected}"), cx, |v, cx| {
                    toggle_menu(v, Menu::Year, cx)
                })
                .w_full(),
            );
            if matches!(p.menu, Some(Menu::Year)) {
                let mut choices = popup("library-year-popup");
                let years = std::iter::once((None, all.to_owned())).chain(
                    facets
                        .years
                        .iter()
                        .rev()
                        .map(|(key, count)| (Some(*key), facet_value(&key.to_string(), *count))),
                );
                for (i, (value, label)) in years.enumerate() {
                    choices = choices.child(popup_option(
                        ("library-year-option", i),
                        label,
                        value == facets.year,
                        cx,
                        move |v, cx| {
                            let p = &mut v.app().library_display;
                            p.year = value;
                            p.menu = None;
                            p.batches.clear();
                            cx.notify()
                        },
                    ));
                }
                control = control.child(gpui::deferred(choices));
            }
            filters = filters.child(control);
        }
        let mut watched_control = div().relative().flex_1().min_w_0().child(
            filter_chip(
                "library-watched-filter",
                format!(
                    "{}: {}",
                    crate::locale::tr(cx, "library_filter_watched", "Watched"),
                    p.watched.label(cx)
                ),
                cx,
                |v, cx| {
                    let p = &mut v.app().library_display;
                    p.menu = if matches!(p.menu, Some(Menu::Watched)) {
                        None
                    } else {
                        Some(Menu::Watched)
                    };
                    cx.notify()
                },
            )
            .w_full(),
        );
        if matches!(p.menu, Some(Menu::Watched)) {
            let mut opts = col()
                .id("library-watched-popup")
                .absolute()
                .top(px(34.))
                .left_0()
                .w(px(180.))
                .gap_0()
                .py(px(8.))
                .bg(rgb(0x222222))
                .rounded(px(12.))
                .occlude();
            for (i, key) in WatchedFilter::ALL.into_iter().enumerate() {
                opts = opts.child(
                    button(("library-watched-option", i), key.label(cx), cx, move |v, cx| {
                        let a = v.app();
                        a.library_display.menu = None;
                        a.library_display.watched = key;
                        a.library_display.batches.clear();
                        let Some(d) = a.data.clone() else { return };
                        let lib = a.lib.clone();
                        v.job(async move { d.library_watch_flags(&lib) }, cx, |v, titles, _| {
                            v.app().library_display.set_watched_titles(titles)
                        });
                        cx.notify()
                    })
                    .h(px(48.))
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(12.))
                    .py_0()
                    .rounded(px(0.))
                    .bg(rgb(0x222222))
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(key == p.watched, |r| r.child(div().mr(px(5.)).child("✓"))),
                );
            }
            watched_control = watched_control.child(gpui::deferred(opts));
        }
        surface = surface.child(filters.child(watched_control));
    }
    if let Some(Menu::Title(item)) = &p.menu {
        let key = item.key();
        let favorite = p.favorites.contains(&key);
        let idname = item.id.clone();
        let kind = item.kind.clone();
        let mut actions = row()
            .flex_wrap()
            .gap_2()
            .mt(px(12.))
            .child(div().child(item.name.clone()))
            .child(button(
                "favorite-title",
                if favorite { "Remove favorite" } else { "Favorite" },
                cx,
                move |v, cx| {
                    let key = key.clone();
                    v.change_library_display(
                        true,
                        move |p| {
                            if !p.favorites.remove(&key) {
                                p.favorites.insert(key);
                            }
                            p.menu = None;
                        },
                        cx,
                    )
                },
            ));
        actions = actions.child(button("library-title-details", "Details", cx, move |v, cx| {
            v.open_details(kind.clone(), idname.clone(), cx)
        }));
        let remove = item.clone();
        actions = actions.child(button(
            "library-remove-title",
            "Remove from Saved…",
            cx,
            move |v, cx| {
                v.app().navigate(
                    Page::LibraryExtras(super::Screen::RemoveSaved(remove.clone())),
                    true,
                );
                cx.notify()
            },
        ));
        surface = surface.child(actions);
    }
    let sections = p.sections(&a.lib);
    if !a.loading && sections.is_empty() {
        surface = surface.child(
            muted(if a.lib.is_empty() {
                crate::locale::tr(cx, "library_empty_title", "Your library is empty.")
            } else {
                "No saved titles match these filters."
            })
            .mt(px(16.)),
        );
    }
    if p.vertical {
        let mut items = sections.into_values().flatten().collect::<Vec<_>>();
        p.sort_rows(&mut items);
        let columns = ((width + 12.) / 196.).floor().clamp(2., 8.);
        let poster_width = ((width - (columns - 1.) * 12.) / columns).floor();
        let start = p
            .batches
            .get("vertical-grid")
            .copied()
            .unwrap_or_default()
            .min(items.len().saturating_sub(1) / BATCH * BATCH);
        let mut grid = row()
            .id("library-vertical-grid")
            .items_start()
            .gap(px(12.))
            .flex_wrap()
            .mt(px(12.));
        for item in items.iter().skip(start).take(BATCH) {
            grid = grid.child(poster(a, item, Some(poster_width), cx));
        }
        surface = surface.child(grid);
        if items.len() > BATCH {
            let mut paging = row().mt(px(12.));
            if start > 0 {
                paging = paging.child(button(
                    "library-vertical-prev",
                    crate::locale::tr(cx, "action_previous", "Previous"),
                    cx,
                    move |v, cx| v.saved_page("vertical-grid".into(), start.saturating_sub(BATCH), cx),
                ));
            }
            if start + BATCH < items.len() {
                paging = paging.child(button(
                    "library-vertical-next",
                    crate::locale::tr(cx, "action_next", "Next"),
                    cx,
                    move |v, cx| v.saved_page("vertical-grid".into(), start + BATCH, cx),
                ));
            }
            surface = surface.child(paging);
        }
        return div().child(surface);
    }
    for (i, (kind, items)) in sections.into_iter().enumerate() {
        let mut shelf = row()
            .id(("library-shelf", i))
            .items_start()
            .gap(px(14.))
            .when(p.vertical, |s| s.flex_wrap())
            .when(!p.vertical, |s| s.overflow_x_scroll());
        for item in items.iter().take(PREVIEW_LIMIT) {
            shelf = shelf.child(poster(a, item, None, cx));
        }
        let heading = div()
            .text_size(px(19.))
            .line_height(px(26.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(category_name(&kind, a, cx));
        let mut header = row().justify_between().child(heading);
        if items.len() > PREVIEW_LIMIT {
            let click_kind = kind.clone();
            let key_kind = kind.clone();
            let theme = crate::desktop::shell::colors(a);
            let ring = rgb(theme.focus_ring.to_rgb_u32());
            let name = crate::locale::tr(cx, "home_view_all", "View All");
            let pill = div()
                .id(("saved-view-all", i))
                .role(Role::Button)
                .aria_label(format!("{name}: {}", category_name(&kind, a, cx)))
                .tab_index(0)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(32.))
                .rounded_full()
                .bg(rgb(theme.background_card.to_rgb_u32()))
                .focus_visible(move |s| s.border_2().border_color(ring))
                .cursor_pointer()
                .child(
                    gpui::svg()
                        .path(if crate::locale::is_rtl(cx) { "saved-chevron-left" } else { "saved-chevron-right" })
                        .size(px(16.))
                        .text_color(rgb(0x9ca0a6)),
                )
                .on_click(cx.listener(move |v, _, _, cx| v.open_saved_section(click_kind.clone(), cx)))
                .on_key_down(cx.listener(move |v, e: &gpui::KeyDownEvent, _, cx| {
                    if !e.is_held && !e.keystroke.modifiers.modified()
                        && matches!(e.keystroke.key.as_str(), "enter" | "space")
                    {
                        cx.stop_propagation();
                        v.open_saved_section(key_kind.clone(), cx);
                    }
                }));
            header = header.child(pill);
        }
        surface = surface.child(col().gap(px(12.)).mt(px(16.)).child(header).child(shelf));
    }
    div().child(surface)
}
const BATCH: usize = 36;

fn poster(a: &Desktop, item: &LibraryItem, grid: Option<f32>, cx: &Context<Player>) -> Stateful<Div> {
    poster_with_height(a, item, grid, None, cx)
}

fn poster_with_height(
    a: &Desktop,
    item: &LibraryItem,
    grid: Option<f32>,
    art_height: Option<f32>,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let expanded = matches!(a.page, Page::LibraryExtras(super::Screen::SavedSection(_)));
    let info = item.clone();
    let keys = info.clone();
    let (kind, id) = (item.kind.clone(), item.id.clone());
    let left_down = (kind.clone(), id.clone());
    let right_down = left_down.clone();
    let left_up = left_down.clone();
    let right_up = left_down.clone();
    let mut art = div()
        .w_full()
        .h(px(art_height.unwrap_or_else(|| grid.map(|w| (w * 1.47).round()).unwrap_or(261.))))
        .relative()
        .rounded(px(12.))
        .overflow_hidden()
        .bg(rgb(0x222222));
    if let Some((cache, url)) = a
        .data
        .as_ref()
        .and_then(|d| d.images.clone())
        .zip(item.poster.as_ref())
    {
        art = art.child(a.artwork.panel(cache, url.clone(), 384, 12.).size_full());
    }
    if a.library_display.watched_titles.contains(&item.key()) {
        art = art.child(
            div()
                .absolute()
                .right(px(8.))
                .top(px(8.))
                .size(px(24.))
                .rounded_full()
                .bg(rgb(0x151515))
                .text_color(rgb(0xf5f5f5))
                .text_size(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .child("✓"),
        );
    }
    col()
        .id(SharedString::from(format!("saved:{}", item.key())))
        .gap(px(5.))
        .w(px(grid.unwrap_or(176.)))
        .flex_none()
        .role(Role::Button)
        .aria_label(item.name.clone())
        .tab_index(0)
        .cursor_pointer()
        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)).rounded(px(12.)))
        .child(art)
        .child(
            div()
                .text_size(px(if grid.is_some() { 16. } else { 15. }))
                .when(grid.is_some(), |d| d.font_weight(FontWeight::SEMIBOLD))
                .line_height(px(20.))
                .truncate()
                .child(item.name.clone()),
        )
        .when_some(grid.and_then(|_| release_year(item)), |p, year| {
            p.child(
                div()
                    .text_size(px(14.))
                    .line_height(px(18.))
                    .text_color(rgb(0x9ca0a6))
                    .child(year.to_string()),
            )
        })
        .when(expanded, |p| {
            p.on_mouse_down(gpui::MouseButton::Left, cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                v.saved_card_down(&left_down.0, &left_down.1, SavedInput::Primary, e.position, cx);
                cx.stop_propagation();
            }))
            .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                v.saved_card_down(&right_down.0, &right_down.1, SavedInput::Secondary, e.position, cx);
                cx.stop_propagation();
            }))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(move |v, _, _, cx| {
                v.saved_card_up(Some((&left_up.0, &left_up.1)), SavedInput::Primary, cx);
                cx.stop_propagation();
            }))
            .on_mouse_up(gpui::MouseButton::Right, cx.listener(move |v, _, _, cx| {
                v.saved_card_up(Some((&right_up.0, &right_up.1)), SavedInput::Secondary, cx);
                cx.stop_propagation();
            }))
        })
        .when(!expanded, |p| {
            p.on_click(cx.listener(move |v, _, _, cx| v.open_details(kind.clone(), id.clone(), cx)))
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |v, _, _, cx| {
                    v.app().library_display.menu = Some(Menu::Title(Arc::new(info.clone())));
                    cx.notify()
                }),
            )
        })
        .on_key_down(cx.listener(move |v, e: &gpui::KeyDownEvent, _, cx| {
            if expanded && (v.saved_section_action_key(e, cx) || v.saved_section_key(Some((&keys.kind, &keys.id)), e, cx)) {
                return;
            }
            if !e.is_held && !e.keystroke.modifiers.modified()
                && matches!(e.keystroke.key.as_str(), "enter" | "space")
            {
                cx.stop_propagation();
                v.open_details(keys.kind.clone(), keys.id.clone(), cx);
            } else if !expanded && e.keystroke.key == "f10" && e.keystroke.modifiers.shift {
                v.app().library_display.menu = Some(Menu::Title(Arc::new(keys.clone())));
                cx.notify();
                cx.stop_propagation();
            }
        }))
}
impl Player {
    fn saved_page(&mut self, section: String, start: usize, cx: &mut Context<Self>) {
        self.app().library_display.batches.insert(section, start);
        cx.notify();
    }
    pub(super) fn remove_saved_title(&mut self, item: Arc<LibraryItem>, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        if self.app().loading {
            return;
        }
        self.job(
            async move {
                d.db.remove_library_item(d.profile, &item.kind, &item.id)
                    .map_err(|e| e.to_string())?;
                d.library()
            },
            cx,
            |v, items, cx| {
                v.app().lib = items;
                v.app().library_display.menu = None;
                v.back_screen(cx);
                v.app().notice = Some("Removed from Saved.".into());
                cx.notify()
            },
        );
    }
    fn change_library_display(
        &mut self,
        favorites: bool,
        change: impl FnOnce(&mut Display),
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self.app().data.clone() else { return };
        let mut model = self.app().library_display.clone();
        change(&mut model);
        model.batches.clear();
        self.job(
            async move {
                model.persist(&d, favorites)?;
                Ok(model)
            },
            cx,
            |v, model, _| v.app().library_display = model,
        );
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;
    #[test]
    fn favorite_and_type_preferences_stay_with_their_profile() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let d = crate::services::library::test_profile_data(db.clone(), 1).unwrap();
        let other = crate::services::library::test_profile_data(db, 2).unwrap();
        let mut state = Display {
            kind: Some("series".into()),
            sort: Sort::TitleDescending,
            favorites_only: true,
            ..Default::default()
        };
        state.favorites.insert("series:fav".into());
        state.persist(&d, false).unwrap();
        state.persist(&d, true).unwrap();
        let mine = Display::load(&d).unwrap();
        let theirs = Display::load(&other).unwrap();
        let items = [
            LibraryItem {
                id: "fav".into(),
                kind: "series".into(),
                name: "Favorite".into(),
                ..Default::default()
            },
            LibraryItem {
                id: "ordinary".into(),
                kind: "series".into(),
                name: "Ordinary".into(),
                ..Default::default()
            },
            LibraryItem {
                id: "movie".into(),
                kind: "movie".into(),
                name: "Movie".into(),
                ..Default::default()
            },
        ];
        assert_eq!(mine.sections(&items)["series"][0].id, "fav");
        assert_eq!(mine.sections(&items)["series"].len(), 1);
        assert!(theirs.favorites.is_empty() && !theirs.favorites_only);
        assert_eq!(theirs.sections(&items)["series"].len(), 2);
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod tests {
    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, px, size};
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };
    fn action<R>(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        call: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(win.into(), |root, _, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, call)
        })
        .unwrap()
    }
    fn wait(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        target: &str,
        predicate: impl Fn(&mut Player) -> bool,
    ) {
        let start = Instant::now();
        loop {
            app.run_until_parked();
            if action(app, win, |p, _| predicate(p)) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "No Library state change: {target}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn click(app: &mut HeadlessAppContext, win: WindowHandle<Player>, x: f32, y: f32) {
        app.update_window(win.into(), |_, w, cx| {
            let position = gpui::point(px(x), px(y));
            w.simulate_mouse_move(position, cx);
            w.draw(cx).clear(cx);
            w.dispatch_event(
                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                    button: gpui::MouseButton::Left,
                    position,
                    modifiers: Default::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            w.dispatch_event(
                gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                    button: gpui::MouseButton::Left,
                    position,
                    modifiers: Default::default(),
                    click_count: 1,
                }),
                cx,
            );
        })
        .unwrap();
    }
    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_interrupted_native_download_cleanup_after_restart() {
        interrupted_download(false);
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_interrupted_download_fresh_source_starts_from_zero() {
        interrupted_download(true);
    }

    fn interrupted_download(restart: bool) {
        use super::super::downloads_view::{TEST_ACTION, TEST_CONFIRM, TEST_DELETE, TEST_RETRY};
        use crate::{desktop::Section, services::Host};
        use nuvio_core::{downloads::DownloadStatus, meta::MetaDetails, streams::StreamItem};
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let base = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let managed = crate::services::app_data_root().unwrap().join("downloads");
        assert!(managed.starts_with(&base));
        std::fs::create_dir_all(&managed).unwrap();
        let dbdir = base.join(if restart {
            "interrupted-download-fresh"
        } else {
            "interrupted-download-reopen"
        });
        std::fs::create_dir_all(&dbdir).unwrap();
        let host = Host::configured(&dbdir, "", "").unwrap();
        let data = rt().block_on(host.select(1, "")).unwrap();
        let wire = TcpListener::bind("127.0.0.1:0").unwrap();
        let source_root = format!("http://{}", wire.local_addr().unwrap());
        let manifest = nuvio_addons::parse_manifest(&format!("{source_root}/manifest.json"),
            r#"{"id":"fixture.cleanup","name":"Local transfer","version":"1.0.0","types":["movie"],"resources":["meta","stream"]}"#).unwrap();
        data.addons().install_inspected(manifest, true).unwrap();
        let (release, hold) = std::sync::mpsc::channel::<()>();
        let service_root = source_root.clone();
        let worker = std::thread::spawn(move || {
            let (mut client, _) = wire.accept().unwrap();
            client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&client);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("GET /interrupted.mp4 HTTP/1.1"));
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                    break;
                }
                assert!(!line.to_ascii_lowercase().starts_with("range:"));
            }
            client
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\npart")
                .unwrap();
            let _ = hold.recv_timeout(Duration::from_secs(10));
            drop(client);
            if restart {
                wire.set_nonblocking(true).unwrap();
                for expected in [
                    "/meta/movie/tt0000334.json",
                    "/stream/movie/tt0000334.json",
                    "/fresh.mp4?token=fixture-only",
                ] {
                    let started = Instant::now();
                    let mut stream = loop {
                        match wire.accept() {
                            Ok((stream, _)) => break stream,
                            Err(e)
                                if e.kind() == std::io::ErrorKind::WouldBlock
                                    && started.elapsed() < Duration::from_secs(10) =>
                            {
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            Err(e) => panic!("missing local request {expected}: {e}"),
                        }
                    };
                    stream.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
                    let mut reader = BufReader::new(&stream);
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    assert_eq!(line.split_whitespace().nth(1), Some(expected));
                    loop {
                        line.clear();
                        if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                            break;
                        }
                        assert!(!line.to_ascii_lowercase().starts_with("range:"));
                    }
                    let body = match expected {
                        "/meta/movie/tt0000334.json" => serde_json::json!({"meta":{"id":"tt0000334","type":"movie","name":"Interrupted fixture"}}).to_string(),
                        "/stream/movie/tt0000334.json" => serde_json::json!({"streams":[{"name":"Fresh fixture","url":format!("{service_root}/fresh.mp4?token=fixture-only")}]}).to_string(),
                        _ => "all-new!".to_owned(),
                    };
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                }
            }
        });
        let meta = MetaDetails {
            kind: "movie".into(),
            id: "tt0000334".into(),
            name: "Interrupted fixture".into(),
            ..Default::default()
        };
        let row = StreamItem {
            addon_id: "fixture.cleanup".into(),
            addon_name: "Local transfer".into(),
            url: Some(format!("{source_root}/interrupted.mp4")),
            ..Default::default()
        };
        let transfer = data.prepare_transfer(&meta, &meta.id, &row).unwrap();
        let id = transfer.id().to_owned();
        let key = nuvio_storage::profile_setting_key("downloads", 1);
        let raw = data.db.get_setting(&key).unwrap().unwrap();
        let payload: nuvio_core::downloads::StoredDownloadsPayload = serde_json::from_str(&raw).unwrap();
        let saved = payload.items.iter().find(|row| row.id == id).unwrap();
        assert!(saved.source_url.is_empty() && saved.source_headers.is_empty());
        let partial = managed.join(format!("{}.part", saved.file_name));
        let final_file = managed.join(&saved.file_name);
        let pause = nuvio_net::media_download::TransferPause::default();
        let (updates, _) = tokio::sync::watch::channel(None);
        let task = rt().spawn(
            data.clone()
                .transfer(transfer, managed.clone(), updates, pause.clone()),
        );
        let start = Instant::now();
        while !std::fs::metadata(&partial).is_ok_and(|m| m.len() == 4) {
            assert!(
                start.elapsed() < Duration::from_secs(6),
                "local transfer did not write the first bytes"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        pause.request();
        rt().block_on(task).unwrap().unwrap();
        let _ = release.send(());
        assert_eq!(std::fs::read(&partial).unwrap(), b"part");
        assert!(!final_file.exists());
        drop(data);
        drop(host);

        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), move |w, cx| {
                cx.new(|cx| {
                    let mut p = Player::new(w, cx);
                    p.start_host(move || Host::configured(&dbdir, "", ""), cx);
                    p
                })
            })
            .unwrap();
        wait(&mut app, win, "reopened owned profile", |v| {
            v.app().data.is_some() && !v.app().loading
        });
        click(&mut app, win, 34., 316.);
        wait(&mut app, win, "Library visible", |v| {
            matches!(v.app().page, Page::Section(Section::Library)) && !v.app().loading
        });
        click(&mut app, win, 983., 34.);
        wait(
            &mut app,
            win,
            "paused transfer loaded without runtime source",
            |v| {
                matches!(&v.app().page, Page::LibraryExtras(super::super::Screen::Downloads(rows, _))
                if rows.iter().any(|r| r.id==id && r.status==DownloadStatus::Paused))
            },
        );
        let press = |app: &mut HeadlessAppContext,
                     probe: &'static std::thread::LocalKey<
            std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>,
        >| {
            probe.set(None);
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            let b = probe.get().expect("native Downloads control");
            click(
                app,
                win,
                f32::from(b.left() + b.size.width * 0.5),
                f32::from(b.top() + b.size.height * 0.5),
            );
        };
        press(&mut app, &TEST_ACTION);
        wait(&mut app, win, "owned paused-row action sheet", |v| {
            matches!(&v.app().page,
            Page::LibraryExtras(super::super::Screen::DownloadActions(r, _)) if r.id == id)
        });
        if restart {
            press(&mut app, &TEST_RETRY);
            wait(&mut app, win, "real fresh-source picker, exact title", |v| {
                matches!(&v.app().page,
                Page::Streams{meta,video,rows} if meta.id == "tt0000334" && video == "tt0000334" && rows.len() == 1)
            });
            assert_eq!(std::fs::read(&partial).unwrap(), b"part");
            assert!(!final_file.exists());
            let scoped = action(&mut app, win, |v, _| v.app().data.clone().unwrap());
            assert_eq!(scoped.download_rows().unwrap().len(), 1);
            action(&mut app, win, |v, cx| {
                v.app().stream_menu = Some(0);
                cx.notify();
            });
            press(&mut app, &crate::desktop::streams::TEST_DOWNLOAD_ITEM);
            wait(&mut app, win, "new clean download completed", |v| {
                v.app().data.as_ref().unwrap().download_rows().is_ok_and(|rows| {
                    rows.iter()
                        .any(|r| r.id != id && r.status == DownloadStatus::Completed)
                })
            });
            let raw = scoped.db.get_setting(&key).unwrap().unwrap();
            assert!(!raw.contains("fixture-only"));
            let payload: nuvio_core::downloads::StoredDownloadsPayload = serde_json::from_str(&raw).unwrap();
            let replacement = payload
                .items
                .iter()
                .find(|r| r.id != id && r.status == DownloadStatus::Completed)
                .unwrap();
            assert_eq!(
                std::fs::read(managed.join(&replacement.file_name)).unwrap(),
                b"all-new!"
            );
            assert_eq!(std::fs::read(&partial).unwrap(), b"part");
            assert!(!final_file.exists());
            worker.join().unwrap();
            return;
        }
        worker.join().unwrap();
        press(&mut app, &TEST_DELETE);
        wait(&mut app, win, "interrupted delete confirmation", |v| {
            matches!(&v.app().page,
            Page::LibraryExtras(super::super::Screen::DeleteDownload(r, _)) if r.id == id)
        });
        app.update_window(win.into(), |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        })
        .unwrap();
        wait(&mut app, win, "Escape preserves transfer data", |v| {
            matches!(
                v.app().page,
                Page::LibraryExtras(super::super::Screen::DownloadActions(..))
            )
        });
        assert_eq!(std::fs::read(&partial).unwrap(), b"part");
        press(&mut app, &TEST_DELETE);
        press(&mut app, &TEST_CONFIRM);
        wait(&mut app, win, "owned partial removed from Downloads", |v| {
            matches!(&v.app().page,
            Page::LibraryExtras(super::super::Screen::Downloads(rows, _)) if rows.iter().all(|r| r.id != id))
        });
        assert!(!partial.exists() && !final_file.exists());
    }

    fn provider() -> (String, std::thread::JoinHandle<()>) {
        provider_with_timeout(Duration::from_secs(8))
    }
    fn provider_with_timeout(budget: Duration) -> (String, std::thread::JoinHandle<()>) {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let sock = TcpListener::bind("127.0.0.1:0").unwrap();
        sock.set_nonblocking(true).unwrap();
        let base = format!("http://{}", sock.local_addr().unwrap());
        let image = image::RgbaImage::from_pixel(160, 240, image::Rgba([82, 151, 196, 255]));
        let mut png = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let handle = std::thread::spawn(move || {
            let manifest=br#"{"id":"fixture.library","name":"Fixture","version":"1.0.0","resources":["meta"],"types":["movie"]}"#;
            for (route, mime, body) in [
                ("/manifest.json", "application/json", manifest.as_slice()),
                ("/poster.png", "image/png", png.as_slice()),
            ] {
                let deadline = Instant::now() + budget;
                let mut stream = loop {
                    match sock.accept() {
                        Ok((c, _)) => break c,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(5))
                        }
                        Err(e) => panic!("missing HTTP reference fixture {route}: {e}"),
                    }
                };
                stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                assert_eq!(line.split_whitespace().nth(1), Some(route));
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        (base, handle)
    }

    #[test]
    #[ignore = "run with real offscreen GPUI and disposable Saved rows"]
    fn real_desktop_saved_genre_year_and_sort() {
        let base =
            PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use tools/verify-desktop.sh"));
        let root = base.join(format!("saved-facets-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let host = crate::services::Host::configured(&root, "", "").unwrap();
        let d = rt().block_on(host.select(1, "")).unwrap();
        for (index, (id, name, kind, genre, release)) in [
            ("fixture-a", "Older Drama", "movie", "Drama", "2020–2021"),
            ("fixture-b", "Newer Drama", "movie", "drama", "2023"),
            ("fixture-c", "Mystery series", "series", "Mystery", "2020"),
        ]
        .into_iter()
        .enumerate()
        {
            d.db.upsert_library_item(
                1,
                &LibraryItem {
                    id: id.into(),
                    kind: kind.into(),
                    name: name.into(),
                    genres: vec![genre.into()],
                    release_info: Some(release.into()),
                    saved_at_epoch_ms: index as i64 + 1,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        d.db.upsert_library_item(
            2,
            &LibraryItem {
                id: "profile-two".into(),
                kind: "movie".into(),
                name: "Other profile title".into(),
                genres: vec!["Animation".into()],
                release_info: Some("2010".into()),
                ..Default::default()
            },
        )
        .unwrap();
        d.db.set_setting(PREFS, r#"{"layout_mode":"VERTICAL"}"#).unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), |w, cx| {
                cx.new(|cx| {
                    let mut p = Player::new(w, cx);
                    p.start_host(move || crate::services::Host::configured(&root, "", ""), cx);
                    p
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, "local profile", |v| {
            v.desktop.as_ref().is_some_and(|a| a.data.is_some() && !a.loading)
        });
        click(&mut app, win, 34., 316.);
        wait(&mut app, win, "active profile facets", |v| {
            let a = v.app();
            let f = Facets::new(&a.library_display, &a.lib);
            a.library_display.vertical
                && f.genres.get("drama").is_some_and(|(_, n)| *n == 2)
                && !f.genres.contains_key("animation")
        });
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(gpui::point(px(1000.), px(551.)), cx);
            w.draw(cx).clear(cx)
        })
        .unwrap();
        wait(&mut app, win, "rail collapsed before selecting facets", |v| {
            !v.app().nav_hovered
        });
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("saved-facets-native.png"))
            .unwrap();
        click(&mut app, win, 190., 170.);
        wait(&mut app, win, "anchored genre popup", |v| {
            matches!(v.app().library_display.menu, Some(Menu::Genre))
        });
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(gpui::point(px(1000.), px(551.)), cx);
            w.draw(cx).clear(cx);
        })
        .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("saved-genre-native.png"))
            .unwrap();
        click(&mut app, win, 150., 268.);
        wait(&mut app, win, "two Drama movies only", |v| {
            let a = v.app();
            a.library_display.genre.as_deref() == Some("drama")
                && a.library_display.sections(&a.lib).values().flatten().count() == 2
        });
        click(&mut app, win, 535., 170.);
        wait(&mut app, win, "anchored year popup", |v| {
            matches!(v.app().library_display.menu, Some(Menu::Year))
        });
        click(&mut app, win, 455., 316.);
        wait(&mut app, win, "only 2020 Drama", |v| {
            let a = v.app();
            let ids = a
                .library_display
                .sections(&a.lib)
                .values()
                .flatten()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>();
            a.library_display.year == Some(2020) && ids == ["fixture-a"]
        });
        click(&mut app, win, 263., 128.);
        wait(&mut app, win, "anchored sort popup", |v| {
            matches!(v.app().library_display.menu, Some(Menu::Sort))
        });
        app.update_window(win.into(), |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        })
        .unwrap();
        wait(
            &mut app,
            win,
            "Escape cancels sort independently of facets",
            |v| {
                let a = v.app();
                matches!(a.page, Page::Section(super::super::super::Section::Library))
                    && a.library_display.menu.is_none()
                    && a.library_display.year == Some(2020)
            },
        );
        click(&mut app, win, 263., 128.);
        click(&mut app, win, 263., 226.);
        wait(
            &mut app,
            win,
            "sort persisted independently of runtime facets",
            |v| v.app().library_display.sort == Sort::AddedAscending,
        );
        let persisted = read_setting(&d, PREFS).unwrap().unwrap();
        assert!(
            persisted.contains("ADDED_ASC") && !persisted.contains("drama") && !persisted.contains("2020")
        );
    }

    #[test]
    #[ignore = "run with the real offscreen renderer and isolated profile storage"]
    fn real_desktop_history_watched_filter_and_removal() {
        use nuvio_trackers::{WatchProgressEntry, WatchProgressState, WatchedItem, WatchedState};
        let base =
            PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use tools/verify-desktop.sh"));
        let root = base.join(format!("history-fixture-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let host = crate::services::Host::configured(&root, "", "").unwrap();
        let data = rt().block_on(host.select(1, "")).unwrap();
        let visual =
            std::env::var_os("NUVIO_HISTORY_VISUAL_PROOF").as_deref() == Some(std::ffi::OsStr::new("1"));
        let artwork = visual.then(|| {
            let (origin, server) = provider_with_timeout(Duration::from_secs(60));
            rt().block_on(
                data.addons()
                    .install(&data.client, &format!("{origin}/manifest.json"), true),
            )
            .unwrap();
            (format!("{origin}/poster.png"), server)
        });
        let movie = LibraryItem {
            id: "tt0000001".into(),
            kind: "movie".into(),
            name: "Fixture movie".into(),
            poster: artwork.as_ref().map(|(url, _)| url.clone()),
            ..Default::default()
        };
        data.db.upsert_library_item(1, &movie).unwrap();
        data.db
            .set_setting(PREFS, r#"{"layout_mode":"VERTICAL"}"#)
            .unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), |w, cx| {
                cx.new(|cx| {
                    let mut p = Player::new(w, cx);
                    p.start_host(move || crate::services::Host::configured(&root, "", ""), cx);
                    p
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, "local profile", |v| {
            v.desktop.as_ref().is_some_and(|a| a.data.is_some() && !a.loading)
        });
        click(&mut app, win, 34., 316.);
        wait(&mut app, win, "vertical saved library", |v| {
            v.app().lib.len() == 1 && v.app().library_display.vertical
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        if visual {
            let start = Instant::now();
            while !action(&mut app, win, |v, _| v.app().artwork.has_image()) {
                app.run_until_parked();
                app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                    .unwrap();
                assert!(
                    start.elapsed() < Duration::from_secs(25),
                    "Synthetic poster texture unavailable"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(gpui::point(px(1000.), px(551.)), cx);
            w.draw(cx).clear(cx)
        })
        .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("library-vertical-native.png"))
            .unwrap();
        if let Some((_, server)) = artwork {
            server.join().unwrap();
        }

        let watched = WatchedItem::new(&movie.id, &movie.kind, &movie.name, None, None);
        let mut progress = WatchProgressEntry::new(
            "series",
            "show:fixture",
            "series",
            "show:fixture:1:2",
            "Fixture series",
        );
        progress.season_number = Some(1);
        progress.episode_number = Some(2);
        progress.last_updated_epoch_ms = crate::services::now();
        progress.last_position_ms = 30_000;
        progress.duration_ms = 120_000;
        data.db
            .update_watched(1, |_| {
                let mut state = WatchedState::default();
                state.mark(std::slice::from_ref(&watched), crate::services::now() - 2000);
                (Some(state.encode()), ())
            })
            .unwrap();
        data.db
            .update_watch_progress(1, |_| {
                let mut state = WatchProgressState::default();
                state.apply_external_progress(vec![progress.clone()]);
                (Some(state.encode()), ())
            })
            .unwrap();
        click(&mut app, win, 986., 170.);
        wait(&mut app, win, "native Watched dropdown open", |v| {
            matches!(v.app().library_display.menu, Some(Menu::Watched))
        });
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(gpui::point(px(1000.), px(551.)), cx);
            w.draw(cx).clear(cx);
        })
        .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("library-watched-native.png"))
            .unwrap();
        // The middle option selects Watched and reloads the actual profile data.
        click(&mut app, win, 144., 268.);
        wait(&mut app, win, "Watched fixture is selected from SQLite", |v| {
            let a = v.app();
            a.library_display.watched == WatchedFilter::Watched
                && a.library_display.watched_titles.contains(&movie.key())
        });

        action(&mut app, win, Player::open_history);
        wait(&mut app, win, "history loaded both independent stores", |v| {
            v.app().history.count() == 2
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("history-native.png"))
            .unwrap();
        assert_eq!(
            action(&mut app, win, |v, _| v.app().history.filtered_ids()),
            ["show:fixture", "tt0000001"]
        );
        click(&mut app, win, 400., 193.);
        wait(&mut app, win, "History filter selects watched only", |v| {
            v.app().history.filtered_ids() == ["tt0000001"]
        });
        click(&mut app, win, 930., 322.);
        wait(&mut app, win, "selected mark opens confirmation", |v| {
            v.app().history.awaiting_confirmation()
        });
        assert_eq!(data.local_history().unwrap().len(), 2);
        app.update_window(win.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx);
        })
        .unwrap();
        wait(&mut app, win, "Escape cancels history removal", |v| {
            !v.app().history.awaiting_confirmation()
        });
        assert_eq!(data.local_history().unwrap().len(), 2);
        click(&mut app, win, 930., 322.);
        wait(&mut app, win, "watched confirmation restored", |v| {
            v.app().history.awaiting_confirmation()
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("history-confirm-native.png"))
            .unwrap();
        click(&mut app, win, 290., 284.);
        wait(&mut app, win, "only selected watched mark gone", |v| {
            v.app().history.count() == 1 && !v.app().history.awaiting_confirmation()
        });
        assert!(data.library_watch_flags(&[movie]).unwrap().is_empty());
        assert!(matches!(
            &data.local_history().unwrap()[0],
            crate::services::library::history::Record::Progress(_)
        ));
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and headless rendering"]
    fn real_desktop_library_sort_and_paging() {
        let base =
            PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use tools/verify-desktop.sh"));
        let root = base.join(format!("isolated-library-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let dbdir = root.clone();
        let seed = crate::services::Host::configured(&root, "", "").unwrap();
        let data = rt().block_on(seed.select(1, "")).unwrap();
        let (origin, server) = provider();
        rt().block_on(
            data.addons()
                .install(&data.client, &format!("{origin}/manifest.json"), true),
        )
        .unwrap();
        data.db
            .upsert_library_item(
                1,
                &LibraryItem {
                    id: "tt0000001".into(),
                    kind: "movie".into(),
                    name: "Fixture movie".into(),
                    poster: Some(format!("{origin}/poster.png")),
                    ..Default::default()
                },
            )
            .unwrap();
        let local = crate::services::app_data_root().unwrap().join("downloads");
        assert!(
            local.starts_with(base.join("config")),
            "test must not use a production downloads root"
        );
        std::fs::create_dir_all(&local).unwrap();
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let delete_id = format!("12345678_{nonce}");
        let filename = format!("Fixture_{nonce}.mp4");
        let downloaded = local.join(&filename);
        std::fs::write(&downloaded, b"four").unwrap();
        data.db
            .update_downloads(1, |payload| {
                payload.items.push(nuvio_core::downloads::DownloadItem {
                    id: delete_id.clone(),
                    title: "Completed fixture".into(),
                    parent_meta_type: "movie".into(),
                    parent_meta_id: "tt0000001".into(),
                    provider_name: "Fixture catalog".into(),
                    file_name: filename,
                    status: DownloadStatus::Completed,
                    downloaded_bytes: 4,
                    total_bytes: Some(4),
                    local_file_uri: Some(url::Url::from_file_path(&downloaded).unwrap().to_string()),
                    ..Default::default()
                });
                Ok(())
            })
            .unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), |w, cx| {
                cx.new(|cx| {
                    let mut p = Player::new(w, cx);
                    p.start_host(move || crate::services::Host::configured(&dbdir, "", ""), cx);
                    p
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, "local profile", |v| {
            v.desktop.as_ref().is_some_and(|a| a.data.is_some() && !a.loading)
        });
        click(&mut app, win, 34., 316.);
        wait(&mut app, win, "matched fixture loaded", |v| {
            v.app().lib.len() == 1
        });
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(gpui::point(px(1000.), px(551.)), cx);
            w.draw(cx).clear(cx)
        })
        .unwrap();
        wait(&mut app, win, "poster ready", |v| v.app().artwork.has_image());
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        let screenshot = app.capture_screenshot(win.into()).unwrap();
        assert_eq!(screenshot.dimensions(), (1024, 576));
        assert!(screenshot.pixels().any(|p| p.0[..3] == [82, 151, 196]));
        screenshot.save(base.join("library-release-state.png")).unwrap();
        server.join().unwrap();
        for i in 0..79 {
            data.db
                .upsert_library_item(
                    1,
                    &LibraryItem {
                        id: format!("movie:{i:03}"),
                        kind: "movie".into(),
                        name: format!("Movie {i:03}"),
                        saved_at_epoch_ms: i,
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        click(&mut app, win, 34., 316.);
        wait(&mut app, win, "full library loaded", |v| v.app().lib.len() == 80);
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(gpui::point(px(1000.), px(551.)), cx);
            w.draw(cx).clear(cx)
        })
        .unwrap();
        wait(&mut app, win, "rail collapsed", |v| !v.app().nav_hovered);
        click(&mut app, win, 165., 128.);
        wait(&mut app, win, "sort menu opened", |v| {
            matches!(v.app().library_display.menu, Some(Menu::Sort))
        });
        app.update_window(win.into(), |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        })
        .unwrap();
        wait(&mut app, win, "Escape closes only the sort popup", |v| {
            matches!(v.app().page, Page::Section(super::super::super::Section::Library))
                && v.app().library_display.menu.is_none()
        });
        click(&mut app, win, 165., 128.);
        wait(&mut app, win, "reopened sort menu", |v| {
            matches!(v.app().library_display.menu, Some(Menu::Sort))
        });
        click(&mut app, win, 162., 226.);
        wait(&mut app, win, "Oldest Added persisted", |v| {
            v.app().library_display.sort == Sort::AddedAscending
        });
        assert!(read_setting(&data, PREFS).unwrap().unwrap().contains("ADDED_ASC"));
        click(&mut app, win, 978., 180.);
        wait(&mut app, win, "expanded local Saved movie catalog", |v| {
            matches!(v.app().page, Page::LibraryExtras(super::super::Screen::SavedSection(_)))
        });
        app.update_window(win.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            w.dispatch_keystroke(gpui::Keystroke::parse("end").unwrap(), cx)
        }).unwrap();
        wait(&mut app, win, "keyboard reaches last sorted movie in virtual grid", |v| {
            let a = v.app();
            matches!(&a.page, Page::LibraryExtras(super::super::Screen::SavedSection(section))
                if section.card_owner(a, "movie", "movie:078").is_some())
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        assert_eq!(
            app.capture_screenshot(win.into()).unwrap().dimensions(),
            (1024, 576)
        );
        app.update_window(win.into(), |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        }).unwrap();
        wait(&mut app, win, "Back restores the Saved shelf sort", |v| {
            matches!(v.app().page, Page::Section(super::super::super::Section::Library))
                && v.app().library_display.sort == Sort::AddedAscending
        });
        click(&mut app, win, 983., 34.);
        wait(
            &mut app,
            win,
            "completed Download visible",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::Downloads(items,_)) if items.len()==1),
        );
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("downloads-managed-test.png"))
            .unwrap();
        click(&mut app, win, 984., 176.);
        wait(&mut app, win, "real Downloads overflow action", |v| {
            matches!(
                v.app().page,
                Page::LibraryExtras(super::super::Screen::DownloadActions(..))
            )
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("downloads-actions-test.png"))
            .unwrap();
        app.update_window(win.into(), |root, w, cx| {
            let model = root.downcast::<Player>().ok().unwrap();
            let focus = model.update(cx, |v, _| match &v.app().page {
                Page::LibraryExtras(super::super::Screen::DownloadActions(_, focus)) => focus.sheet.clone(),
                _ => panic!("Downloads actions sheet expected"),
            });
            assert_eq!(w.focused(cx).as_ref(), Some(&focus), "focus enters the sheet");
            w.dispatch_keystroke(gpui::Keystroke::parse("tab").unwrap(), cx);
            assert!(focus.contains_focused(w, cx), "Tab stays within the sheet");
            assert_ne!(w.focused(cx).as_ref(), Some(&focus), "Tab reaches a sheet action");
        })
        .unwrap();
        app.update_window(win.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        })
        .unwrap();
        wait(&mut app, win, "overflow dismissed", |v| {
            matches!(
                v.app().page,
                Page::LibraryExtras(super::super::Screen::Downloads(..))
            )
        });
        let confirm = |app: &mut HeadlessAppContext| {
            app.update_window(win.into(), |root, w, cx| {
                root.downcast::<Player>().ok().unwrap().update(cx, |v, cx| {
                    let Page::LibraryExtras(super::super::Screen::Downloads(items, _)) = &v.app().page else {
                        panic!("Downloads route unavailable")
                    };
                    let selected = items[0].clone();
                    v.open_download_confirmation(selected, w, cx);
                });
                w.draw(cx).clear(cx);
            })
            .unwrap();
        };
        confirm(&mut app);
        assert!(
            downloaded.is_file(),
            "A confirmation dialog must not delete files"
        );
        app.update_window(win.into(), |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        })
        .unwrap();
        wait(
            &mut app,
            win,
            "cancelled without deleting",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::Downloads(items,_)) if items.len()==1),
        );
        assert!(downloaded.is_file());
        confirm(&mut app);
        action(&mut app, win, |v, cx| {
            v.confirm_download_delete(delete_id.clone(), cx)
        });
        wait(
            &mut app,
            win,
            "confirmed completed file removed",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::Downloads(items,_)) if items.is_empty()),
        );
        assert!(!downloaded.exists());
        let episodes = (1..=3)
            .map(|n| {
                let uid = uuid::Uuid::new_v4().simple().to_string();
                let id = format!("12345678_{uid}");
                let name = format!("Episode_{uid}.mp4");
                let path = local.join(&name);
                std::fs::write(&path, b"four").unwrap();
                (
                    nuvio_core::downloads::DownloadItem {
                        id,
                        title: "Series fixture".into(),
                        parent_meta_type: "series".into(),
                        parent_meta_id: "tt0000002".into(),
                        provider_name: "Fixture catalog".into(),
                        content_type: "series".into(),
                        video_id: format!("tt0000002:1:{n}"),
                        season_number: Some(1),
                        episode_number: Some(n),
                        episode_title: Some(format!("Episode {n}")),
                        file_name: name,
                        status: DownloadStatus::Completed,
                        downloaded_bytes: 4,
                        total_bytes: Some(4),
                        local_file_uri: Some(url::Url::from_file_path(&path).unwrap().to_string()),
                        ..Default::default()
                    },
                    path,
                )
            })
            .collect::<Vec<_>>();
        data.db
            .update_downloads(1, |queue| {
                queue
                    .items
                    .extend(episodes.iter().rev().map(|(item, _)| item.clone()));
                // The test intentionally stores episode records out of display order.
                Ok(())
            })
            .unwrap();
        action(&mut app, win, Player::back_screen);
        action(&mut app, win, Player::open_downloads);
        wait(
            &mut app,
            win,
            "profile's three managed series episodes loaded",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::Downloads(items,_)) if items.len()==3),
        );
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("downloads-series-test.png"))
            .unwrap();
        click(&mut app, win, 210., 175.);
        wait(
            &mut app,
            win,
            "series row opens season view",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::DownloadSeries(_,id,_,_)) if id=="tt0000002"),
        );
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("downloads-series-detail-test.png"))
            .unwrap();
        click(&mut app, win, 984., 166.);
        wait(
            &mut app,
            win,
            "season's first displayed episode owns its action sheet",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::DownloadActions(item,_)) if item.id==episodes[0].0.id),
        );
        click(&mut app, win, 301., 519.);
        wait(
            &mut app,
            win,
            "actual Delete row opens a second confirmation",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::DeleteDownload(item,_)) if item.id==episodes[0].0.id),
        );
        assert!(episodes.iter().all(|(_, p)| p.is_file()));
        app.update_window(win.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            w.dispatch_keystroke(gpui::Keystroke::parse("escape").unwrap(), cx)
        })
        .unwrap();
        wait(
            &mut app,
            win,
            "Escape from confirmation restores episode sheet",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::DownloadActions(item,_)) if item.id==episodes[0].0.id),
        );
        assert!(episodes.iter().all(|(_, p)| p.is_file()));
        click(&mut app, win, 301., 519.);
        wait(&mut app, win, "episode confirmation reopened", |v| {
            matches!(
                &v.app().page,
                Page::LibraryExtras(super::super::Screen::DeleteDownload(_, _))
            )
        });
        let id = episodes[0].0.id.clone();
        action(&mut app, win, move |v, cx| {
            v.confirm_download_delete(id.clone(), cx)
        });
        wait(
            &mut app,
            win,
            "confirmed episode deletion returns to same series",
            |v| matches!(&v.app().page,Page::LibraryExtras(super::super::Screen::DownloadSeries(items,id,_,_)) if items.len()==2 && id=="tt0000002"),
        );
        assert!(!episodes[0].1.exists());
        assert!(episodes[1..].iter().all(|(_, p)| p.is_file()));
    }
}
