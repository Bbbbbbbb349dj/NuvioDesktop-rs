//! Release StreamsPanel: a left identity panel, selectable provider tabs and real stream groups.
use super::{
    view::{button, col, muted, row},
    *,
};
use crate::services::settings::{StreamAppearance, StreamBadgePlacement};
use gpui::{Div, FontWeight, ObjectFit, Role, div, linear_color_stop, linear_gradient, px, rgb, rgba};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub(super) mod status;

pub(super) type Route = status::RouteStamp<MetaDetails, nuvio_storage::Database>;

fn route_stamp(a: &Desktop, meta: &Arc<MetaDetails>, video: &str) -> Option<Route> {
    let d = a.data.as_ref()?;
    Some(Route::new(a.generation, meta, video, &d.db, d.profile))
}

pub(super) fn route_matches(a: &Desktop, stamp: &Route) -> bool {
    let Some(d) = a.data.as_ref() else { return false };
    let Page::Streams { meta, video, .. } = &a.page else {
        return false;
    };
    stamp.matches(a.generation, meta, video, &d.db, d.profile)
}

fn action_stamp(a: &Desktop, meta: &Arc<MetaDetails>, video: &str) -> Option<Route> {
    if a.loading {
        return None;
    }
    route_stamp(a, meta, video)
}

#[derive(Clone)]
pub(super) struct BoundRow {
    route: Route,
    witness: status::RowWitness<StreamItem>,
}

impl BoundRow {
    fn new(
        a: &Desktop,
        meta: &Arc<MetaDetails>,
        video: &str,
        index: usize,
        stream: &StreamItem,
    ) -> Option<Self> {
        Some(Self {
            route: action_stamp(a, meta, video)?,
            witness: status::RowWitness::new(index, stream.clone()),
        })
    }

    pub(super) fn current<'a>(
        &self,
        a: &'a Desktop,
        require_menu: bool,
    ) -> Option<(&'a Arc<MetaDetails>, &'a str, &'a StreamItem)> {
        if !route_matches(a, &self.route) {
            return None;
        }
        let Page::Streams { meta, video, rows } = &a.page else {
            return None;
        };
        let row = self.witness.current(rows, a.loading, a.stream_menu, require_menu)?;
        Some((meta, video, row))
    }
}

const VIRTUAL_THRESHOLD: usize = 40;

pub(super) fn provider(result: &StreamItem) -> &str {
    result
        .source_name
        .as_deref()
        .filter(|name| !name.is_empty())
        .unwrap_or(&result.addon_name)
}

#[derive(Default)]
struct Grouping {
    names: Vec<String>,
    rows: Vec<Vec<usize>>,
    by_name: HashMap<String, usize>,
}
impl Grouping {
    fn new(rows: &[StreamItem]) -> Self {
        let mut groups = Self::default();
        for (index, result) in rows.iter().enumerate() {
            let name = provider(result);
            let group = match groups.by_name.get(name) {
                Some(group) => *group,
                None => {
                    let group = groups.names.len();
                    groups.names.push(name.to_owned());
                    groups.rows.push(Vec::new());
                    groups.by_name.insert(name.to_owned(), group);
                    group
                }
            };
            groups.rows[group].push(index);
        }
        groups
    }
    fn selected(&self, name: Option<&str>) -> Option<usize> {
        name.and_then(|name| self.by_name.get(name)).copied()
    }
    fn entries(&self, selected: Option<usize>) -> Vec<Entry> {
        (0..self.names.len())
            .filter(|&group| selected.is_none_or(|selected| selected == group))
            .flat_map(|group| {
                std::iter::once(Entry::Heading(group))
                    .chain(self.rows[group].iter().copied().map(Entry::Result))
            })
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Heading(usize),
    Result(usize),
}

struct Viewport {
    selected: Option<usize>,
    entries: Vec<Entry>,
    row_order: Vec<usize>,
    row_positions: HashMap<usize, (usize, usize)>,
    list: Option<gpui::ListState>,
    measurement: std::cell::Cell<(u32, u32, Option<usize>)>,
}
impl Viewport {
    fn new(grouping: &Grouping, selected: Option<usize>) -> Self {
        let entries = grouping.entries(selected);
        let mut row_order = Vec::new();
        let mut row_positions = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            if let Entry::Result(source) = *entry {
                row_positions.insert(source, (index, row_order.len()));
                row_order.push(source);
            }
        }
        let list = (row_order.len() > VIRTUAL_THRESHOLD).then(|| {
            gpui::ListState::new(entries.len(), gpui::ListAlignment::Top, px(120.))
                .with_uniform_item_height(px(73.))
        });
        Self {
            selected,
            entries,
            row_order,
            row_positions,
            list,
            measurement: Default::default(),
        }
    }

    fn measure(&self, width: f32, height: f32, menu: Option<usize>) {
        let old = self
            .measurement
            .replace((width.to_bits(), height.to_bits(), menu));
        let Some(list) = &self.list else { return };
        if old.0 != width.to_bits() || old.1 != height.to_bits() {
            list.remeasure();
        } else if old.2 != menu {
            for source in [old.2, menu].into_iter().flatten() {
                if let Some((index, _)) = self.row_positions.get(&source) {
                    list.remeasure_items(*index..*index + 1);
                }
            }
        }
    }
}

#[derive(Default)]
struct ResultsCache {
    grouping: Option<Rc<Grouping>>,
    viewport: Option<Rc<Viewport>>,
}

#[derive(Default)]
pub(super) struct Results(RefCell<ResultsCache>);
impl Results {
    pub(super) fn invalidate(&self) {
        *self.0.borrow_mut() = Default::default();
    }
    fn viewport(&self, rows: &[StreamItem], filter: Option<&str>) -> (Rc<Grouping>, Rc<Viewport>) {
        let mut cache = self.0.borrow_mut();
        let groups = cache
            .grouping
            .get_or_insert_with(|| Rc::new(Grouping::new(rows)))
            .clone();
        let selected = groups.selected(filter);
        let viewport = cache
            .viewport
            .get_or_insert_with(|| Rc::new(Viewport::new(&groups, selected)));
        if viewport.selected != selected {
            *viewport = Rc::new(Viewport::new(&groups, selected));
        }
        (groups, viewport.clone())
    }
    fn is_current(&self, viewport: &Rc<Viewport>) -> bool {
        self.0
            .borrow()
            .viewport
            .as_ref()
            .is_some_and(|active| Rc::ptr_eq(active, viewport))
    }
}

pub(super) fn navigate_virtual(a: &Desktop, key: &str, window: &Window) -> bool {
    if !matches!(a.page, Page::Streams { .. })
        || a.stream_menu.is_some()
        || !matches!(key, "up" | "down" | "pageup" | "pagedown" | "home" | "end")
    {
        return false;
    }
    let Some(source) = a
        .spatial
        .selected(window)
        .and_then(|id| id.strip_prefix("stream:")?.parse::<usize>().ok())
    else {
        return false;
    };
    let viewport = a.stream_results.0.borrow().viewport.clone();
    let Some(viewport) = viewport else { return false };
    let Some(list) = viewport.list.as_ref() else {
        return false;
    };
    let Some((_, ordinal)) = viewport.row_positions.get(&source).copied() else {
        return false;
    };
    let last = viewport.row_order.len() - 1;
    let page = ((f32::from(list.viewport_bounds().size.height) / 73.).floor() as usize).max(1);
    let next = match key {
        "up" => match ordinal.checked_sub(1) {
            Some(previous) => previous,
            None => return false,
        },
        "down" => ordinal.saturating_add(1).min(last),
        "pageup" => ordinal.saturating_sub(page),
        "pagedown" => ordinal.saturating_add(page).min(last),
        "home" => 0,
        "end" => last,
        _ => return false,
    };
    let target = viewport.row_order[next];
    if target != source {
        let (index, _) = viewport.row_positions[&target];
        if matches!(key, "home" | "end") || list.bounds_for_item(index).is_none() {
            list.scroll_to(gpui::ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
        } else {
            list.scroll_to_reveal_item(index);
        }
        // Paint establishes the real GPUI focus handle, including after a jump to an
        // item that has never been materialized.
        a.spatial.reveal_focus(format!("stream:{target}"));
    }
    true
}

fn row_tags(stream: &StreamItem, prefs: StreamAppearance) -> Vec<String> {
    let size = prefs
        .sizes
        .then(|| {
            stream
                .behavior_hints
                .video_size
                .and_then(nuvio_core::badges::format_file_size)
        })
        .flatten();
    size.into_iter()
        .chain(stream.badges.iter().take(12).filter_map(|badge| {
            let name: String = badge
                .name
                .trim()
                .chars()
                .filter(|ch| !ch.is_control())
                .take(48)
                .collect();
            (!name.is_empty()).then_some(name)
        }))
        .collect()
}

fn tag_row(tags: Vec<String>) -> Div {
    row()
        .gap(px(5.))
        .flex_wrap()
        .children(tags.into_iter().map(|name| {
            div()
                .rounded(px(5.))
                .px(px(6.))
                .py(px(2.))
                .text_size(px(11.))
                .bg(rgba(0xffffff21))
                .child(name)
        }))
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    pub(super) static TEST_FIRST_STREAM_OPTIONS: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
    pub(super) static SERVER_DOWNLOAD_BUTTON: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>
        = const { std::cell::Cell::new(None) };
}

pub(super) fn screen(
    m: &Arc<MetaDetails>,
    vid: &str,
    streams: &[StreamItem],
    a: &Desktop,
    width: f32,
    height: f32,
    cx: &Context<Player>,
) -> Div {
    let appearance = a.native_settings.stream_appearance.unwrap_or_default();
    let ep = m.videos.iter().find(|e| e.id == vid);
    let is_episode = m.kind != "movie" && ep.is_some();
    let (narrow, left, hero_height) = match status::layout(width, height, is_episode) {
        status::Layout::Compact { hero_height } => (true, 0., hero_height),
        status::Layout::Wide { pane_left } => (false, pane_left, 0.),
    };
    let mut scene = div()
        .relative()
        .w_full()
        .h(px(height))
        .overflow_hidden()
        .bg(rgb(0x171b20));
    if let Some((c, url)) = a
        .data
        .as_ref()
        .and_then(|d| d.images.as_ref())
        .zip(m.background.as_ref().or(m.poster.as_ref()))
    {
        scene = scene.child(
            a.artwork
                .panel(c.clone(), url.clone(), 1920, 0.)
                .absolute()
                .inset_0()
                .size_full(),
        )
    }
    scene = scene.child(div().absolute().inset_0().bg(linear_gradient(
        180.,
        linear_color_stop(rgba(0x00000033), 0.),
        linear_color_stop(rgba(0x00000099), 1.),
    )));
    if !narrow {
        let mut identity = col()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(px(left))
            .p(px(24.))
            .items_center()
            .justify_center()
            .text_center();
        if let Some((cache, url)) = a
            .data
            .as_ref()
            .and_then(|d| d.images.as_ref())
            .zip(m.logo.as_ref())
        {
            identity = identity.child(
                a.artwork
                    .fitted(cache.clone(), url.clone(), 560, 0., ObjectFit::Contain)
                    .w(px((left - 48.) * 0.8))
                    .h(px(120.)),
            )
        } else {
            identity = identity.child(
                div()
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_size(px(32. * 1.055))
                    .line_height(px(42. * 1.08))
                    .line_clamp(3)
                    .child(m.name.clone()),
            )
        }
        if let Some(e) = ep
            && m.kind != "movie"
        {
            let caption = match (e.season, e.episode) {
                (Some(s), Some(n)) => crate::locale_format::text(
                    cx,
                    "streams_episode_title_with_name",
                    "S%1$d E%2$d   %3$s",
                    &[
                        crate::locale_format::Arg::Number(s),
                        crate::locale_format::Arg::Number(n),
                        crate::locale_format::Arg::Text(&e.title),
                    ],
                ),
                _ => e.title.clone(),
            };
            identity = identity.child(muted(caption))
        }
        scene = scene.child(identity)
    } else {
        let header = col().absolute().top_0().left_0().w_full().h(px(hero_height));
        let header = if let Some(e) = ep.filter(|_| is_episode) {
            let caption = match (e.season, e.episode) {
                (Some(s), Some(n)) => crate::locale_format::text(
                    cx,
                    "streams_episode_badge",
                    "S%1$d E%2$d",
                    &[
                        crate::locale_format::Arg::Number(s),
                        crate::locale_format::Arg::Number(n),
                    ],
                ),
                _ => String::new(),
            };
            header
                .justify_end()
                .px(px(16.))
                .pb(px(12.))
                .gap(px(2.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).child(caption))
                .child(div().text_size(px(24.)).font_weight(FontWeight::BOLD).line_clamp(2).child(e.title.clone()))
                .child(muted(m.name.clone()).text_size(px(13.)).line_clamp(1))
        } else {
            let movie = header.items_center().justify_center().text_center();
            if let Some((cache, url)) = a
                .data
                .as_ref()
                .and_then(|d| d.images.as_ref())
                .zip(m.logo.as_ref())
            {
                movie.child(
                    a.artwork
                        .fitted(cache.clone(), url.clone(), 560, 0., ObjectFit::Contain)
                        .w(px(width * 0.85))
                        .h(px(80.)),
                )
            } else {
                movie.child(
                    div().px(px(20.)).font_weight(FontWeight::EXTRA_BOLD)
                        .text_size(px(28.)).line_clamp(2).child(m.name.clone()),
                )
            }
        };
        scene = scene.child(header);
    }
    let mut pane = col()
        .absolute()
        .left(px(left))
        .right(px(if narrow { 0. } else { 12. }))
        .top(px(if narrow { hero_height } else { 60. }))
        .bottom(px(if narrow { 0. } else { 12. }))
        .p(px(if narrow { 0. } else { 16. }))
        .gap_0()
        .overflow_hidden()
        .when(!narrow, |node| node.rounded(px(24.)).bg(rgba(0x10121866)));
    if a.stream_opening && a.loading && a.auto_stream.is_none() {
        pane = pane.child(row().px(px(12.)).pb_2().child(muted(crate::locale::tr(
            cx,
            "player_loading_preparing",
            "Preparing playback…",
        ))));
    }
    if a.auto_stream.is_some() {
        pane = pane.child(
            row()
                .pb_2()
                .flex_wrap()
                .child(muted("Opening an automatic match…"))
                .child(button(
                    "cancel-stream-autoplay",
                    "Choose manually",
                    cx,
                    |v, cx| v.cancel_pending_auto_stream(cx),
                )),
        );
    }
    if let Some(search_usenet) = super::usenet::search_action(a, m, vid, cx) {
        pane = pane.child(row().pb_2().child(search_usenet));
    }
    let (groups, viewport) = a.stream_results.viewport(streams, a.stream_filter.as_deref());
    viewport.measure(width, height, a.stream_menu);
    let mut chips = row()
        .id("stream-providers")
        .px(px(12.))
        .h(px(52.))
        .gap(px(8.))
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .flex_none();
    let refresh_stamp = route_stamp(a, m, vid);
    let refresh_key = refresh_stamp.clone();
    let refresh = div()
        .id("refresh-streams")
        .role(Role::Button)
        .aria_label(crate::locale::tr(cx, "streams_refresh", "Refresh streams"))
        .tab_index(0)
        .cursor_pointer()
        .w(px(48.))
        .h(px(36.))
        .rounded_full()
        .bg(rgba(0xffffff17))
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui::svg()
                .path("nav-refresh")
                .size(px(20.))
                .text_color(rgb(0xf5f5f5)),
        )
        .on_click(cx.listener(move |v, _, _, cx| {
            if let Some(stamp) = &refresh_stamp {
                v.refresh_visible_streams(stamp, cx);
            }
        }));
    let refresh = if refresh_key.is_some() {
        super::spatial::target(refresh, "streams:refresh".into(), a, cx, move |v, cx| {
            if let Some(stamp) = &refresh_key {
                v.refresh_visible_streams(stamp, cx);
            }
        })
    } else {
        refresh
    };
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let refresh = {
        let caption = crate::locale::tr(cx, "streams_refresh", "Refresh streams");
        refresh.relative().child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, _, _| super::localized_stream_details_fixture::record(caption, bounds),
            )
            .absolute()
            .inset_0(),
        )
    };
    chips = chips.child(refresh);
    let filter_stamp = action_stamp(a, m, vid);
    for (i, key) in std::iter::once(None)
        .chain(groups.names.iter().map(Some))
        .enumerate()
    {
        let label = key.cloned().unwrap_or_else(|| {
            crate::locale::tr(cx, "collections_tab_all", "All").to_owned()
        });
        let key = key.cloned();
        let stamp = filter_stamp.clone();
        let selected = viewport.selected == i.checked_sub(1);
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let caption = label.clone();
        chips = chips.child(
            button(("stream-tab", i), label, cx, move |v, cx| {
                let Some(stamp) = &stamp else { return };
                let a = v.app();
                if !route_matches(a, stamp) {
                    return;
                }
                let Page::Streams { rows, .. } = &a.page else { return };
                if !status::filter_present(key.as_deref(), rows.iter().map(provider), a.loading) {
                    return;
                }
                a.stream_filter = key.clone();
                a.stream_menu = None;
                cx.notify()
            })
            .when(true, |node| {
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let node = node.relative().child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, _, _| {
                            super::localized_stream_details_fixture::record(&caption, bounds)
                        },
                    )
                    .absolute()
                    .inset_0(),
                );
                node
            })
            .h(px(36.))
            .px(px(14.25))
            .text_size(px(15.45))
            .py_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgba(if selected { 0xfffffff0 } else { 0xffffff17 }))
            .text_color(rgb(if selected { 0x151515 } else { 0xf6f6f6 })),
        )
    }
    pane = pane.child(chips);
    if let Some(list_state) = viewport.list.as_ref() {
        let weak = cx.weak_entity();
        let results = viewport.clone();
        let virtual_list = gpui::list(list_state.clone(), move |index, _, app| {
            let Some(entry) = results.entries.get(index).copied() else {
                return div().into_any_element();
            };
            weak.update(app, |v, cx| {
                let Some(a) = v
                    .desktop
                    .as_ref()
                    .filter(|a| a.stream_results.is_current(&results))
                else {
                    return div().into_any_element();
                };
                let Page::Streams { meta, video, rows } = &a.page else {
                    return div().into_any_element();
                };
                let mut item = col().w_full().pb(px(5.));
                match entry {
                    Entry::Heading(group) => item = item.child(heading(group, &groups)),
                    Entry::Result(i) => {
                        let Some(stream) = rows.get(i) else {
                            return div().into_any_element();
                        };
                        let (result, menu) = result_row(i, stream, meta, video, a, appearance, cx);
                        item = item.child(result);
                        if let Some(menu) = menu {
                            item = item.child(div().pt(px(5.)).child(menu));
                        }
                    }
                }
                item.into_any_element()
            })
            .unwrap_or_else(|_| div().into_any_element())
        })
        .flex_1()
        .min_h_0()
        .w_full()
        .px(px(12.));
        return scene.child(pane.child(virtual_list));
    }
    let mut list = col()
        .id("stream-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .restrict_scroll_to_axis()
        .px(px(12.))
        .pt(px(12.))
        .gap(px(5.));
    if streams.is_empty() {
        let state = if a.stream_fetch == status::FetchState::Loading && !a.loading {
            status::FetchState::Failed
        } else {
            a.stream_fetch.visible(0)
        };
        list = list.children(status::block(
            state,
            status::Palette {
                accent: rgb(0xf5f5f5),
                muted: rgb(0xc3c5cd),
            },
            |key, fallback| crate::locale::tr(cx, key, fallback).to_owned().into(),
        ));
    }
    for entry in &viewport.entries {
        match *entry {
            Entry::Heading(group) => list = list.child(heading(group, &groups)),
            Entry::Result(i) => {
                let (result, menu) = result_row(i, &streams[i], m, vid, a, appearance, cx);
                list = list.child(result).children(menu);
            }
        }
    }
    scene.child(pane.child(list))
}

fn heading(group: usize, groups: &Grouping) -> gpui::Stateful<Div> {
    div()
        .id(("result-heading", group))
        .pt(px(17.))
        .pl(px(12.))
        .font_weight(FontWeight::BOLD)
        .text_size(px(15.))
        .child(groups.names[group].clone())
}

fn result_row(
    i: usize,
    stream: &StreamItem,
    m: &Arc<MetaDetails>,
    vid: &str,
    a: &Desktop,
    appearance: StreamAppearance,
    cx: &Context<Player>,
) -> (Div, Option<Div>) {
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    fixture::materialized(i);
    let label = stream
        .name
        .as_deref()
        .filter(|x| !x.is_empty())
        .or(stream.title.as_deref())
        .unwrap_or(crate::locale::tr(cx, "stream_default_name", "Stream"))
        .to_owned();
    let title = stream
        .title
        .as_ref()
        .filter(|t| t.as_str() != label)
        .or(stream.description.as_ref())
        .cloned();
    let binding = BoundRow::new(a, m, vid, i, stream);
    let pointer_stamp = binding.clone();
    let keyboard_stamp = binding.clone();
    let tags = row_tags(stream, appearance);
    let mut desc = col().gap(px(4.)).flex_1().min_w_0();
    if !tags.is_empty() && appearance.placement == StreamBadgePlacement::Top {
        desc = desc.child(tag_row(tags.clone()));
    }
    desc = desc.child(
        div()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .line_clamp(2)
            .child(label.clone()),
    );
    if let Some(t) = title {
        desc = desc.child(muted(t).text_size(px(13.)).line_clamp(3))
    }
    if !tags.is_empty() && appearance.placement == StreamBadgePlacement::Bottom {
        desc = desc.child(tag_row(tags));
    }
    let logo = if appearance.logos {
        a.data
            .as_ref()
            .and_then(|d| d.images.as_ref())
            .zip(stream.addon_logo.as_ref())
            .map(|(cache, url)| {
                a.artwork
                    .fitted(cache.clone(), url.clone(), 48, 0., ObjectFit::Contain)
                    .size(px(28.))
                    .flex_none()
            })
    } else {
        None
    };
    let main = div()
        .id(("stream", i))
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .flex()
        .flex_1()
        .min_w_0()
        .min_h(px(68.))
        .items_center()
        .pl(px(14.))
        .py(px(8.))
        .gap(px(10.))
        .children(logo)
        .child(desc)
        .on_click(cx.listener(move |v, _, _, cx| {
            if let Some(stamp) = &pointer_stamp {
                v.play_visible_stream(stamp, cx);
            }
        }));
    let main = super::spatial::target(main, format!("stream:{i}"), a, cx, move |v, cx| {
        if let Some(stamp) = &keyboard_stamp {
            v.play_visible_stream(stamp, cx);
        }
    });
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let main = if crate::services::media_servers::Access::recognizes(stream) {
        main.relative()
            .child(super::media_servers::tests::saved_provider_fixture::mark((
                "source", i,
            )))
    } else {
        main
    };
    let more_binding = binding.clone();
    let more = button(("stream-options", i), "⋯", cx, move |v, cx| {
        let Some(binding) = &more_binding else { return };
        let s = v.app();
        if binding.current(s, false).is_none() {
            return;
        }
        let index = binding.witness.index();
        s.stream_menu = (s.stream_menu != Some(index)).then_some(index);
        cx.notify()
    })
    .aria_label(crate::locale::tr(
        cx,
        "details_actions_menu_label",
        "Stream actions",
    ))
    .rounded_full();

    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let more = if i == 0 {
        more.relative().child(
            gpui::canvas(|_, _, _| (), |b, _, _, _| TEST_FIRST_STREAM_OPTIONS.set(Some(b)))
                .absolute()
                .inset_0(),
        )
    } else {
        more
    };
    let result = row()
        .gap_1()
        .w_full()
        .pr(px(6.))
        .rounded(px(14.))
        .bg(rgba(0xffffff0d))
        .child(main)
        .child(more);
    let menu = (a.stream_menu == Some(i)).then(|| {
        let download = super::library::stream_download(stream, i, binding.clone(), a, cx);
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let download = download.map(|button| {
            if crate::services::media_servers::Access::recognizes(stream) {
                button.relative().child(
                    gpui::canvas(
                        |_, _, _| (),
                        |bounds, _, _, _| SERVER_DOWNLOAD_BUTTON.set(Some(bounds)),
                    )
                    .absolute()
                    .inset_0(),
                )
            } else {
                button
            }
        });
        row()
            .flex_wrap()
            .children(download)
            .child(super::party::stream_action(m, vid, binding, cx))
    });
    (result, menu)
}

#[cfg(test)]
#[test]
fn stream_tags_respect_known_positive_sizes_and_keep_addon_labels() {
    let mut stream = StreamItem::default();
    stream.behavior_hints.video_size = Some(1_610_612_736);
    stream.badges.push(nuvio_core::badges::StreamBadge {
        name: " 1080p ".into(),
        ..Default::default()
    });
    let mut prefs = StreamAppearance::default();
    assert_eq!(row_tags(&stream, prefs), ["1.5 GB", "1080p"]);
    prefs.sizes = false;
    assert_eq!(row_tags(&stream, prefs), ["1080p"]);
    prefs.sizes = true;
    stream.behavior_hints.video_size = Some(0);
    assert_eq!(row_tags(&stream, prefs), ["1080p"]);
}

#[cfg(test)]
#[test]
fn stream_grouping_preserves_first_provider_and_source_order() {
    let source = |explicit: Option<&str>, addon: &str| StreamItem {
        source_name: explicit.map(str::to_owned),
        addon_name: addon.into(),
        ..Default::default()
    };
    let rows = [
        source(Some("B"), "ignored"),
        source(None, "A"),
        source(Some(""), "B"),
        source(Some("A"), "another"),
        source(None, "C"),
        source(None, "A"),
    ];
    let groups = Grouping::new(&rows);
    use Entry::{Heading as H, Result as R};
    assert_eq!(groups.names, ["B", "A", "C"]);
    assert_eq!(
        groups.entries(groups.selected(Some("uninstalled"))),
        [H(0), R(0), R(2), H(1), R(1), R(3), R(5), H(2), R(4)]
    );
    assert_eq!(
        groups.entries(groups.selected(Some("A"))),
        [H(1), R(1), R(3), R(5)]
    );
    let cache = Results::default();
    let (_, first) = cache.viewport(&rows, None);
    assert!(first.list.is_none());
    assert!(cache.is_current(&first));
    let (_, filtered) = cache.viewport(&rows, Some("A"));
    assert!(!cache.is_current(&first));
    assert!(cache.is_current(&filtered));
    cache.invalidate();
    assert!(!cache.is_current(&filtered));
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod fixture {
    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, size};
    use std::{
        collections::BTreeSet,
        path::PathBuf,
        time::{Duration, Instant},
    };

    thread_local! {
        static LIVE: RefCell<BTreeSet<usize>> = const { RefCell::new(BTreeSet::new()) };
    }
    pub(super) fn materialized(index: usize) {
        LIVE.with_borrow_mut(|seen| {
            seen.insert(index);
        });
    }

    fn selected(app: &mut HeadlessAppContext, win: WindowHandle<Player>) -> Option<String> {
        app.update_window(win.into(), |root, w, cx| {
            root.downcast::<Player>()
                .ok()
                .unwrap()
                .read(cx)
                .desktop
                .as_ref()?
                .spatial
                .selected(w)
        })
        .unwrap()
    }
    fn press(app: &mut HeadlessAppContext, win: WindowHandle<Player>, key: &'static str) {
        app.update_window(win.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
        })
        .unwrap();
        app.run_until_parked();
    }
    fn wait_selected(app: &mut HeadlessAppContext, win: WindowHandle<Player>, wanted: &str) {
        let start = Instant::now();
        loop {
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            app.run_until_parked();
            if selected(app, win).as_deref() == Some(wanted) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "wanted {wanted}, got {:?}",
                selected(app, win)
            );
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_large_stream_results_materialize_visible_rows_and_reach_tail() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.desktop = Some(Desktop::new());
                    let meta = Arc::new(MetaDetails {
                        id: "fixture".into(),
                        name: "Large stream fixture".into(),
                        kind: "movie".into(),
                        ..Default::default()
                    });
                    let rows = (0..640)
                        .map(|i| StreamItem {
                            name: Some(format!("Generated source {i:03}")),
                            description: (i % 3 == 0)
                                .then(|| "Second line for variable result height\nThird line".into()),
                            addon_name: format!("Provider {}", i % 8),
                            url: Some(format!("http://127.0.0.1:9/nonexistent/{i}.mp4")),
                            ..Default::default()
                        })
                        .collect();
                    v.app().navigate(
                        Page::Streams {
                            meta,
                            video: "fixture".into(),
                            rows,
                        },
                        false,
                    );
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.);
        LIVE.with_borrow_mut(BTreeSet::clear);
        app.update_window(win.into(), |root, w, cx| {
            w.activate_window();
            root.downcast::<Player>()
                .ok()
                .unwrap()
                .read(cx)
                .focus
                .clone()
                .focus(w, cx);
            w.draw(cx).clear(cx);
        })
        .unwrap();
        let initial = LIVE.with_borrow(Clone::clone);
        assert!(
            initial.len() >= 3 && initial.len() < 30,
            "materialized {} of 640 rows",
            initial.len()
        );
        assert!(initial.contains(&0));
        assert!(!initial.contains(&639));
        press(&mut app, win, "down");
        wait_selected(&mut app, win, "stream:0");
        LIVE.with_borrow_mut(BTreeSet::clear);
        press(&mut app, win, "end");
        wait_selected(&mut app, win, "stream:639");
        let tail = LIVE.with_borrow(Clone::clone);
        assert!(
            tail.contains(&639) && tail.len() < 40,
            "tail materialization visited {} rows",
            tail.len()
        );
        press(&mut app, win, "up");
        wait_selected(&mut app, win, "stream:631");
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("streams-virtual-tail.png"))
            .unwrap();
        eprintln!(
            "Streams: materialized {} initially and {} during End jump of 640 synthetic rows",
            initial.len(),
            tail.len()
        );
    }
}
