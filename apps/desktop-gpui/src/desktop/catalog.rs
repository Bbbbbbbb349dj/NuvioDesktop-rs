//! Search/Discover and shared virtualized grids. A row is materialized by GPUI only while visible.
//! Raw addon counts drive skip; duplicate items do not shift page boundaries.
use super::{
    view::{button, col, heading, muted, row},
    *,
};
use gpui::{Div, UniformListScrollHandle, div, px, uniform_list};
use services::Catalog;
use std::collections::VecDeque;
mod popup;
mod private_search;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) use private_search::SEARCH_RESULT;
#[derive(Default)]
pub(super) struct Discovery {
    sources: Vec<Catalog>,
    selected: Option<String>,
    kind: Option<String>,
    genre: Option<String>,
    result: Option<Arc<Rail>>,
    /// The rows of the last search.
    pub(super) rails: Vec<Arc<Rail>>,
    shelves: super::home_scroll::HomeScroll,
    popup: Option<popup::Popup>,
    pub(super) search_tick: u64,
    search_query: Option<String>,
    search_request: Option<Arc<()>>,
    search_completion: Option<SearchCompletion>,
    search_abort: Option<tokio::task::AbortHandle>,
    server_sections: Vec<services::media_servers::SearchSection>,
    grid: UniformListScrollHandle,
    catalog_screens: VecDeque<CatalogScreen>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchCompletion {
    Results,
    Empty,
    NoSearchCatalogs,
    Failed,
}

fn complete_search(addons: &Browse, private_has_results: bool, private_failures: usize) -> SearchCompletion {
    if private_has_results || addons.rails.iter().any(|r| !r.items.is_empty()) {
        SearchCompletion::Results
    } else if addons.failed > 0 || private_failures > 0 {
        SearchCompletion::Failed
    } else if addons.rails.is_empty() {
        // No successful public searchable catalog. The existing private search contract
        // does not expose a count of successful empty sources, so don't invent one.
        SearchCompletion::NoSearchCatalogs
    } else {
        SearchCompletion::Empty
    }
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
            source: key(&rail.catalog),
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

impl Drop for Discovery {
    fn drop(&mut self) {
        if let Some(task) = self.search_abort.take() {
            task.abort();
        }
    }
}

impl Discovery {
    pub(super) fn menu_open(&self) -> bool {
        self.popup.is_some()
    }
    pub(super) fn clear_menu(&mut self) {
        self.popup = None
    }

    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) fn catalog_fixture_state(&self, rail: &Rail) -> (gpui::Pixels, bool) {
        let state = self.catalog_screen(rail).expect("catalog fixture screen missing");
        assert!(
            std::ptr::eq(state.rail.as_ref(), rail),
            "page and navigation cache must share the same catalog snapshot"
        );
        (state.scroll.0.borrow().base_handle.offset().y, state.failed)
    }
    /// Whether the tab already shows that a search or the first Discover page is loading.
    pub(super) fn pending(&self, query: &str) -> bool {
        if query.trim().is_empty() {
            self.result.is_none()
        } else {
            self.search_completion.is_none()
        }
    }
    fn clear_search_results(&mut self) {
        if let Some(task) = self.search_abort.take() {
            task.abort();
        }
        self.search_query = None;
        self.search_request = None;
        self.search_completion = None;
        self.rails.clear();
        self.server_sections.clear();
    }
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) fn completed_search(&self) -> Option<SearchCompletion> {
        self.search_completion
    }
    fn catalog_screen(&self, rail: &Rail) -> Option<&CatalogScreen> {
        let target = CatalogKey::new(rail);
        self.catalog_screens.iter().find(|state| state.key == target)
    }
}

const HEADER_CONTENT_HEIGHT: f32 = 192.;
pub(super) fn artwork_height(edge: f32) -> f32 {
    edge * (261. / 176.)
}
/// The artwork, its name and date, and the space to the next row.
fn card_row_height(edge: f32) -> f32 {
    artwork_height(edge) + CARD_TEXT + 18.
}
const CARD_TEXT: f32 = 6. + 21.6 + 6. + 17.28;

fn catalog_width(width: f32) -> (f32, f32, usize) {
    let pad = if width >= 1440. {
        32.
    } else if width >= 1024. {
        28.
    } else if width >= 768. {
        24.
    } else {
        16.
    };
    // Default release poster width plus desktop scale; 12 dp horizontal spacing.
    let cell = 176.0_f32.min((width - 2. * pad).max(64.));
    let cols = ((width - 2. * pad + 12.) / (cell + 12.)).floor().clamp(1., 32.) as usize;
    (pad, cell, cols)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    Kind,
    Catalog,
    Genre,
}
fn key(c: &Catalog) -> String {
    services::settings::catalog_key(c)
}
fn first_genre(c: &Catalog) -> Option<String> {
    c.entry
        .extra("genre")
        .filter(|e| e.is_required)
        .and_then(|e| e.options.first().cloned())
}
fn usable(c: &Catalog) -> bool {
    !c.entry
        .extra
        .iter()
        .any(|e| e.is_required && !(e.name == "skip" || e.name == "genre" && !e.options.is_empty()))
}
#[derive(Clone, Copy)]
enum Grid {
    Catalog,
    Discover,
}
fn grid(a: &Desktop, kind: Grid, width: f32, height: f32, cx: &Context<Player>) -> Div {
    let (active, columns, edge, scroll, auto) = match kind {
        Grid::Discover => {
            let columns = ((width + 12.) / (175. + 12.)).floor().clamp(1., 4.) as usize;
            let edge = ((width + 12.) / columns as f32 - 12.).clamp(120., 260.);
            (
                a.discovery.result.as_deref(),
                columns,
                edge,
                a.discovery.grid.clone(),
                None,
            )
        }
        Grid::Catalog => {
            let Page::Catalog(rail) = &a.page else {
                return div();
            };
            let (_, edge, columns) = catalog_width(width);
            let Some(state) = a.discovery.catalog_screen(rail) else {
                return div();
            };
            let next = (!a.loading && rail.more && !state.failed)
                .then(|| (state.key.clone(), a.generation, rail.skip));
            (Some(rail.as_ref()), columns, edge, state.scroll.clone(), next)
        }
    };
    let n = active.map_or(0, |rail| rail.items.len());
    let weak = cx.weak_entity();
    let row_height = if matches!(kind, Grid::Catalog) {
        card_row_height(edge)
    } else {
        edge * 1.5 + CARD_TEXT + 18.
    };
    let list_id = if matches!(kind, Grid::Catalog) {
        "catalog-grid"
    } else {
        "discover-grid"
    };
    let list = uniform_list(list_id, n.div_ceil(columns), move |rows, _, app| {
        if let Some((key, generation, skip)) = &auto
            && n.saturating_sub(rows.end * columns) <= (columns * 3).max(18)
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
            let active = match kind {
                Grid::Discover => a.discovery.result.as_deref(),
                Grid::Catalog => match &a.page {
                    Page::Catalog(rail) => Some(rail.as_ref()),
                    _ => None,
                },
            };
            let Some(active) = active else { return vec![] };
            rows.map(|r| {
                let mut strip = row().gap(px(12.)).h(px(row_height)).items_start();
                for i in r * columns..((r + 1) * columns).min(n) {
                    if let Some(m) = active.items.get(i) {
                        let look = super::poster_card::Look {
                            width: edge,
                            height: if matches!(kind, Grid::Catalog) {
                                artwork_height(edge)
                            } else {
                                edge * 1.5
                            },
                            landscape: false,
                        };
                        let tile = super::poster_card::card(("grid-card", i), m, look, a, cx);
                        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                        let tile = if matches!(kind, Grid::Catalog) {
                            super::catalog_fixture::catalog_hit(tile, i)
                        } else {
                            tile
                        };
                        strip = strip.child(tile);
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
    let bar = super::scrollbar::vertical("catalog-scrollbar", &scroll, super::scrollbar::Tone::themed(a));
    div()
        .relative()
        .h(px(height.max(130.)))
        .min_h(px(100.))
        .w_full()
        .child(list)
        .child(bar)
}

pub(in crate::desktop) fn header(title: String, subtitle: Option<String>, cx: &Context<Player>) -> Div {
    let back = div()
        .id("catalog-back")
        .role(gpui::Role::Button)
        .aria_label(crate::locale::tr(cx, "action_back", "Back"))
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
    col()
        .gap_0()
        .flex_none()
        .pt(px(32.))
        .pb(px(23.))
        .child(back)
        .child(
            div()
                .mt(px(16.))
                .font_family("DejaVu Sans")
                .text_color(gpui::rgb(0xf5f7f8))
                .text_size(px(36.))
                .line_height(px(44.))
                .line_clamp(2)
                .child(title),
        )
        .when_some(subtitle.filter(|s| !s.trim().is_empty()), |head, subtitle| {
            head.child(
                muted(subtitle)
                    .mt(px(9.))
                    .font_family("DejaVu Sans")
                    .text_color(gpui::rgb(0x969ca3))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(gpui::FontWeight::MEDIUM),
            )
        })
}

pub(super) fn screen(a: &Desktop, rail: &Rail, width: f32, height: f32, cx: &Context<Player>) -> Div {
    let (pad, _, _) = catalog_width(width);
    let status = a.discovery.catalog_screen(rail);
    let failed = status.is_some_and(|state| state.failed);
    let title = status.map_or_else(|| rail.catalog.entry.name.clone(), |state| state.title.clone());
    let head = header(title, Some(rail.catalog.manifest.name.clone()), cx);
    let mut body = col().relative().gap_0().px(px(pad)).size_full().child(head);
    if rail.items.is_empty() {
        let text = if failed {
            "This catalog could not be loaded."
        } else if a.loading {
            "Loading catalog…"
        } else {
            "No results in this catalog."
        };
        body = body.child(muted(text));
    } else {
        body = body.child(grid(a, Grid::Catalog, width, height - HEADER_CONTENT_HEIGHT, cx));
    }
    if failed {
        body = body.child(row().absolute().bottom(px(16.)).right(px(pad)).child(button(
            "catalog-more",
            "Retry",
            cx,
            |v, cx| v.more_catalog(None, cx),
        )));
    } else if a.loading {
        body = body.child(
            super::toast::indicator("catalog-more", 28., Duration::ZERO, a)
                .absolute()
                .bottom(px(16.))
                .right(px(pad)),
        );
    }
    body
}

impl Player {
    pub(super) fn catalog_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        width: f32,
        height: f32,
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
        let (_, edge, columns) = catalog_width(width);
        let rows = rail.items.len().div_ceil(columns);
        let pitch = card_row_height(edge);
        let page = ((height - HEADER_CONTENT_HEIGHT) / pitch).floor().max(1.) as usize;
        let offset = f32::from(scroll.0.borrow().base_handle.offset().y);
        let mut current = (-offset / pitch).floor().max(0.) as usize;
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
            services::home::shelf_title(&rail, &a.home.settings)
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

    pub(super) fn start_discover(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { Ok(d.catalogs()?.into_iter().filter(usable).collect::<Vec<_>>()) },
            cx,
            |v, sources, cx| {
                let disc = &mut v.app().discovery;
                let selected = disc.selected.clone();
                disc.sources = sources;
                let choice = disc
                    .sources
                    .iter()
                    .find(|c| Some(key(c)) == selected)
                    .or_else(|| disc.sources.first())
                    .cloned();
                if let Some(choice) = choice {
                    let genre = if selected.as_deref() == Some(key(&choice).as_str()) {
                        disc.genre.clone().or_else(|| first_genre(&choice))
                    } else {
                        first_genre(&choice)
                    };
                    v.discover_page(choice, genre, false, cx)
                }
            },
        )
    }
    pub(super) fn discover_page(
        &mut self,
        catalog: Catalog,
        genre: Option<String>,
        more: bool,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        let disc = &mut a.discovery;
        let old = more.then(|| disc.result.clone()).flatten();
        let skip = old.as_ref().map_or(0, |r| r.skip);
        disc.selected = Some(key(&catalog));
        disc.kind = Some(catalog.entry.kind.clone());
        disc.genre = genre.clone();
        disc.popup = None;
        if !more {
            disc.result = None;
            disc.grid = UniformListScrollHandle::new()
        }
        self.job(
            async move {
                let mut p = d.page(catalog, "", genre, skip).await?;
                if let Some(old) = old {
                    let mut all = Arc::unwrap_or_clone(old);
                    all.append(p);
                    p = all
                }
                Ok(p)
            },
            cx,
            |v, result, _| v.app().discovery.result = Some(Arc::new(result)),
        )
    }
    /// Back on the tab: the results or the Discover grid are still there, unless the addon they came
    /// from is gone.
    pub(super) fn resume_search(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        let query = a.fields.search.trim();
        let disc = &a.discovery;
        let kept = if query.is_empty() {
            disc.result.is_some()
        } else {
            disc.search_completion.is_some() && disc.search_query.as_deref() == Some(query)
        };
        if !kept {
            return self.start_search(cx);
        }
        let shown = if query.is_empty() {
            disc.selected.clone().into_iter().collect()
        } else {
            disc.rails.iter().map(|r| key(&r.catalog)).collect::<Vec<_>>()
        };
        self.job(
            async move {
                let catalogs = d.catalogs()?;
                let known = shown.iter().all(|k| catalogs.iter().any(|c| key(c) == *k));
                let sources: Vec<_> = catalogs.into_iter().filter(usable).collect();
                Ok((d.search_history()?, sources, known))
            },
            cx,
            |v, (searches, sources, known), cx| {
                let a = v.app();
                a.searches = searches;
                a.discovery.sources = sources;
                if !known {
                    v.start_search(cx);
                }
            },
        );
    }
    pub(super) fn start_search(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        a.discovery.clear_search_results();
        a.discovery.search_tick = a.discovery.search_tick.wrapping_add(1);
        let has_query = a.fields.search.trim().encode_utf16().count() >= 2;
        self.job(async move { d.search_history() }, cx, move |v, rows, cx| {
            v.app().searches = rows;
            if has_query {
                v.search(cx)
            } else {
                v.start_discover(cx)
            }
        });
    }
    pub(super) fn on_query_edit(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        if !matches!(a.page, Page::Section(Section::Search)) {
            return;
        }
        let q = a.fields.search.trim().to_owned();
        a.discovery.clear_menu();
        a.discovery.search_tick = a.discovery.search_tick.wrapping_add(1);
        let tick = a.discovery.search_tick;
        a.cancel();
        a.discovery.clear_search_results();
        if q.is_empty() {
            if a.discovery.result.is_none() {
                self.start_discover(cx)
            }
            cx.notify();
            return;
        }
        if q.encode_utf16().count() < 2 {
            cx.notify();
            return;
        }
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(Duration::from_millis(350)).await;
            let _ = weak.update(cx, |v, cx| {
                if v.desktop.as_ref().is_some_and(|a| {
                    matches!(a.page, Page::Section(Section::Search))
                        && a.discovery.search_tick == tick
                        && a.fields.marked.is_none()
                        && a.fields.search.trim() == q
                        && a.discovery.search_query.as_deref() != Some(&q)
                }) {
                    v.search(cx)
                }
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn search(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        let query = a.fields.search.trim().to_owned();
        if a.fields.marked.is_some() || query.encode_utf16().count() < 2 {
            return;
        }
        a.discovery.clear_search_results();
        a.discovery.search_query = Some(query.clone());
        let request = Arc::new(());
        a.discovery.search_request = Some(request.clone());
        if nuvio_engines::servers::models::ServerItemRef::is_server_id(Some(&query)) {
            // Keep the existing refusal a refusal, rather than a synthetic provider result.
            a.discovery.search_request = None;
            a.cancel();
            cx.notify();
            return;
        }
        self.job(
            async move {
                let (addons, servers) = tokio::join!(d.browse(&query), d.search_media_servers(&query));
                let b = addons.unwrap_or(Browse {
                    rails: Vec::new(),
                    failed: 1,
                });
                let (servers, failures) = servers.unwrap_or((Vec::new(), 1));
                if !servers.is_empty() || b.rails.iter().any(|r| !r.items.is_empty()) {
                    d.remember_search(&query)?;
                }
                Ok((b, servers, failures, d.search_history()?))
            },
            cx,
            move |v, (b, servers, failures, history), _| {
                let a = v.app();
                if !matches!(a.page, Page::Section(Section::Search))
                    || a.discovery
                        .search_request
                        .as_ref()
                        .is_none_or(|active| !Arc::ptr_eq(active, &request))
                {
                    return;
                }
                let completion = complete_search(&b, !servers.is_empty(), failures);
                v.show_rails(b);
                let a = v.app();
                a.discovery.search_completion = Some(completion);
                a.searches = history;
                a.discovery.server_sections = servers;
                a.discovery.search_abort = None;
                if failures > 0 && a.notice.is_none() {
                    a.notice = Some("Some media servers could not be searched.".into());
                }
            },
        );
        let a = self.app();
        // Profile/account replacement can drop the whole Desktop without another navigation.
        a.discovery.search_abort = a.job.clone();
    }
    pub(super) fn remove_recent(&mut self, q: String, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move {
                d.db.remove_search_query(d.profile, &q)
                    .map_err(|e| e.to_string())?;
                d.search_history()
            },
            cx,
            |v, h, cx| {
                let a = v.app();
                a.searches = h;
                if a.fields.search.trim().is_empty() && a.discovery.result.is_none() {
                    v.start_discover(cx)
                }
            },
        );
    }
    pub(super) fn dismiss_discover_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        popup::dismiss(self, window, cx)
    }
}
fn kind_label(kind: &str) -> &str {
    match kind {
        "movie" => "Movies",
        "series" => "Series",
        "anime" => "Anime",
        "channel" => "Channels",
        other => other,
    }
}

pub(super) fn public_search_shelf_title(rail: &Rail) -> String {
    let kind = kind_label(&rail.catalog.entry.kind);
    format!("{} • {kind}", rail.catalog.entry.name)
}

fn empty_search_card(result: SearchCompletion, inset: f32, a: &Desktop, cx: &Context<Player>) -> Div {
    let (keys, title, caption) = match result {
        SearchCompletion::Empty => (
            [
                "compose_search_empty_no_results_title",
                "compose_search_empty_no_results_message",
            ],
            "No results found",
            "Installed searchable catalogs did not return any matches for this query.",
        ),
        SearchCompletion::NoSearchCatalogs => (
            [
                "compose_search_empty_no_search_catalogs_title",
                "compose_search_empty_no_search_catalogs_message",
            ],
            "No searchable catalogs",
            "Your enabled addons do not support catalog search.",
        ),
        SearchCompletion::Failed => (
            [
                "compose_search_empty_failed_title",
                "compose_search_empty_failed_message",
            ],
            "Search failed",
            "Installed addons failed to return valid search results.",
        ),
        SearchCompletion::Results => unreachable!("a populated search renders its rows"),
    };
    let title = crate::locale::tr(cx, keys[0], title);
    let caption = crate::locale::tr(cx, keys[1], caption);
    let retry = crate::locale::tr(cx, "action_retry", "Retry");
    col().pt(px(10.)).px(px(inset)).child(
        col()
            .w_full()
            .rounded(px(24.))
            .p(px(18.))
            .gap(px(8.))
            .bg(gpui::rgb(
                super::shell::colors(a).background_elevated.to_rgb_u32(),
            ))
            .child(
                div()
                    .text_size(px(19.45))
                    .line_height(px(22.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(0xf5f7f8))
                    .child(title),
            )
            .child(
                div()
                    // Match the released body-large measure without changing its baseline.
                    .text_size(px(16.125))
                    .line_height(px(20.))
                    .text_color(gpui::rgb(0x969ca3))
                    .child(caption),
            )
            .when(result == SearchCompletion::Failed, |card| {
                card.child(row().pt(px(8.)).child(
                    button("search-retry", retry, cx, Player::search).on_key_down(cx.listener(
                        |v, event: &KeyDownEvent, _, cx| {
                            if !event.is_held
                                && !event.keystroke.modifiers.modified()
                                && matches!(event.keystroke.key.as_str(), "enter" | "space")
                            {
                                cx.stop_propagation();
                                v.search(cx);
                            }
                        },
                    )),
                ))
            }),
    )
}

fn search_loading(inset: f32, a: &Desktop) -> Div {
    let fill = gpui::rgb(super::shell::colors(a).background_elevated.to_rgb_u32());
    let card = || {
        div()
            .w(px(144.))
            .h(px(216.))
            .flex_none()
            .rounded(px(12.))
            .bg(fill)
    };
    col()
        .pt(px(10.))
        .px(px(inset))
        .overflow_hidden()
        .child(div().w(px(126.)).h(px(20.)).rounded(px(6.)).bg(fill))
        .child(row().child(card()).child(card()).child(card()).child(card()))
}

pub(super) fn search_view(a: &Desktop, width: f32, height: f32, cx: &Context<Player>) -> Div {
    let q = a.fields.search.trim();
    let input = super::view::input(
        Field::Search,
        "search-query",
        crate::locale::tr(cx, "compose_search_placeholder", "Search movies, shows..."),
        a,
        cx,
    )
    .flex_1()
    .max_w_full()
    .py(px(15.))
    .when(!q.is_empty(), |input| input.pr(px(48.)))
    .rounded(px(16.))
    .bg(gpui::rgb(super::shell::colors(a).background_card.to_rgb_u32()));
    let mut p = col()
        .px(px(16.))
        .pt(px(8.))
        .pb_4()
        .gap_0()
        .child(
            div()
                .text_size(px(40.))
                .font_weight(gpui::FontWeight::BOLD)
                .line_height(px(48.))
                .child(crate::locale::tr(cx, "compose_nav_search", "Search")),
        )
        .child(
            row()
                .relative()
                .mt(px(12.))
                .gap_0()
                .child(input)
                .when(!q.is_empty(), |r| {
                    let clear = crate::locale::tr(cx, "action_clear", "Clear");
                    r.child(
                        div()
                            .id("clear-query")
                            .role(gpui::Role::Button)
                            .aria_label(clear)
                            .tab_index(0)
                            .absolute()
                            .right_0()
                            .top_0()
                            .bottom_0()
                            .w(px(48.))
                            .rounded(px(16.))
                            .cursor_pointer()
                            .flex()
                            .justify_center()
                            .items_center()
                            .hover(|b| b.bg(gpui::rgba(0xffffff12)))
                            .focus(|b| b.border_1().border_color(gpui::rgb(0x969ca3)))
                            .child(
                                gpui::svg()
                                    .path("nav-close")
                                    .size(px(24.))
                                    .text_color(gpui::rgb(0x969ca3)),
                            )
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.app().fields.search.clear();
                                v.app().fields.focus_on(Field::Search);
                                v.on_query_edit(cx)
                            })),
                    )
                }),
        );
    if q.is_empty() {
        if !a.searches.is_empty() {
            let mut recent = col().mt_4().child(heading("Recent searches"));
            for (i, text) in a.searches.iter().enumerate() {
                let t = text.clone();
                let remove = t.clone();
                recent = recent.child(
                    row()
                        .child(button(("query", i), t.clone(), cx, move |v, cx| {
                            v.app().fields.search = t.clone();
                            v.search(cx)
                        }))
                        .child(
                            button(("remove-query", i), "×", cx, move |v, cx| {
                                v.remove_recent(remove.clone(), cx)
                            })
                            .aria_label(format!("Remove recent search {text}")),
                        ),
                );
            }
            p = p.child(recent)
        }
        return p.child(render(a, width, height, cx).mt(px(30.)));
    }
    let fresh = a.discovery.search_query.as_deref() == Some(q);
    let shown = a.discovery.rails.iter().filter(|r| !r.items.is_empty());
    let shelf_inset = (super::home::padding(width + 32.) - 16.).max(0.);
    let mut results = col().mt_4();
    if q.encode_utf16().count() < 2 {
        results = results.child(muted("Enter at least 2 characters."));
    } else if !fresh || (a.discovery.search_completion.is_none() && a.loading) {
        results = results.child(search_loading(shelf_inset, a));
    } else if let Some(result) = a.discovery.search_completion.or_else(|| {
        a.discovery
            .search_request
            .is_some()
            .then_some(SearchCompletion::Failed)
    }) && result != SearchCompletion::Results
    {
        results = results.child(empty_search_card(result, shelf_inset, a, cx));
    } else if fresh {
        for (i, r) in shown.enumerate() {
            // The rows go on to the window's edge, past the page's own padding.
            let room = super::poster_shelf::Room {
                width: width + 32.,
                pad: shelf_inset + 16.,
                scrolls: &a.discovery.shelves,
                page: &a.search_scroll,
            };
            results = results.child(
                super::poster_shelf::rail(r, i, public_search_shelf_title(r), room, a, cx)
                    .mx(px(-16.))
                    .when(i == 0, |row| row.pt(px(10.))),
            );
        }
        if let Some(request) = a.discovery.search_request.as_ref() {
            for (index, section) in a.discovery.server_sections.iter().enumerate() {
                results = results.child(private_search::row(index, section, request, a, cx));
            }
        }
    }
    p.child(results)
}

pub(super) fn render(a: &Desktop, width: f32, height: f32, cx: &Context<Player>) -> Div {
    let d = &a.discovery;
    let selected = d.sources.iter().find(|c| Some(key(c)) == d.selected);
    let mut p = col().gap(px(12.)).child(
        div()
            .text_size(px(36.))
            .line_height(px(44.))
            .child(crate::locale::tr(cx, "compose_search_discover_title", "Discover")),
    );
    let mut choices = row()
        .id("discover-filters")
        .w_full()
        .gap(px(8.))
        .overflow_x_scroll()
        .restrict_scroll_to_axis();
    for (i, (filter, label)) in [
        (Filter::Kind, d.kind.as_deref().map_or("Type", kind_label)),
        (
            Filter::Catalog,
            selected.map_or("Catalog", |c| c.entry.name.as_str()),
        ),
        (Filter::Genre, d.genre.as_deref().unwrap_or("All Genres")),
    ]
    .into_iter()
    .enumerate()
    {
        choices = choices.child(popup::chip(a, filter, i, label, cx));
    }
    p = p.child(choices);
    if let Some(result) = &d.result {
        p = p.child(
            muted(format!(
                "{} • {}",
                result.catalog.manifest.name,
                kind_label(&result.catalog.entry.kind)
            ))
            .line_height(px(18.)),
        );
        if result.items.is_empty() && !a.loading {
            p = p.child(muted("No results for these filters."))
        } else {
            p = p.child(grid(a, Grid::Discover, width, height - 215., cx));
        }
        if result.more {
            let cat = result.catalog.clone();
            let g = d.genre.clone();
            p = p.child(button("discover-more", "Load more", cx, move |v, cx| {
                v.discover_page(cat.clone(), g.clone(), true, cx)
            }))
        }
    } else if !a.loading && d.sources.is_empty() {
        p = p.child(muted("No enabled addon provides a discover catalog."))
    }
    p
}
