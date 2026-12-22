//! Native library subroutes. No account data is retained outside the active view stack.
use super::view::{button, card, col, heading, muted, row};
use super::{ActivePlayback, Context, Desktop, Page, Player, Section, rt};
mod cloud;
mod downloads_view;
pub(in crate::desktop) mod editor;
mod editor_archive;
use crate::services::{
    self,
    library::{DownloadRow, FolderPage, download_config, folder_sources},
};
use gpui::{Div, Role, ScrollHandle, div, prelude::*, px, rgb};
use nuvio_core::{
    collections::{Collection, CollectionFolder},
    downloads::DownloadStatus,
};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone)]
pub(super) struct DownloadModalFocus {
    under: Option<gpui::FocusHandle>,
    sheet: gpui::FocusHandle,
}

impl DownloadModalFocus {
    fn open(w: &mut gpui::Window, cx: &mut Context<Player>) -> Self {
        let under = w.focused(cx);
        let sheet = cx.focus_handle().tab_stop(false);
        sheet.focus(w, cx);
        Self { under, sheet }
    }
}

#[derive(Clone)]
pub(super) enum Screen {
    Editor(editor::Editor),
    Collections(Arc<Vec<Collection>>),
    Collection(Arc<Collection>),
    Folder(std::rc::Rc<FolderLayout>),
    Downloads(Arc<Vec<DownloadRow>>, usize),
    DownloadSeries(Arc<Vec<DownloadRow>>, String, String, usize),
    DeleteDownload(DownloadRow, DownloadModalFocus),
    DownloadActions(DownloadRow, DownloadModalFocus),
    SavedSection(saved::SavedSection),
    RemoveSaved(Arc<nuvio_core::library::LibraryItem>),
}

#[derive(Clone)]
pub(super) struct FolderLayout {
    title: String,
    owner: FolderSourceOwner,
    rows: bool,
    expanded: bool,
    pub(super) scroll: ScrollHandle,
    active: usize,
    groups: Vec<FolderGroup>,
}

#[derive(Clone)]
pub(super) struct FolderSourceOwner {
    collection: String,
    folder: String,
    expected: Arc<[nuvio_core::collections::CollectionSource]>,
    binding: Option<(Arc<nuvio_storage::Database>, i32)>,
}

impl FolderLayout {
    pub(super) fn tmdb_card_owner(&self, kind: &str, id: &str) -> Option<FolderSourceOwner> {
        self.groups
            .iter()
            .enumerate()
            .any(|(i, g)| {
                (self.rows || self.active == i)
                    && g.page.as_ref().is_some_and(|p| {
                        p.tmdb_items.iter().any(|(k, i)| k == kind && i == id)
                            && p.items.iter().take(g.limit).any(|m| m.kind == kind && m.id == id)
                    })
            })
            .then(|| self.owner.clone())
    }
}

impl FolderSourceOwner {
    fn check_binding(&self, data: &services::Data) -> services::Result<()> {
        self.binding
            .as_ref()
            .filter(|(db, profile)| *profile == data.profile && Arc::ptr_eq(db, &data.db))
            .map(|_| ())
            .ok_or_else(|| "This folder belongs to a different profile session. Reopen it.".into())
    }

    pub(super) fn check_card(&self, data: &services::Data) -> services::Result<()> {
        self.check_binding(data)?;
        data.check_tmdb_folder_item(&self.collection, &self.folder, &self.expected)
    }

    fn check_snapshot(&self, data: &services::Data) -> services::Result<()> {
        self.check_binding(data)?;
        data.check_folder_snapshot(&self.collection, &self.folder, &self.expected)
    }

    async fn load(
        &self,
        data: &services::Data,
        sources: Vec<(nuvio_core::collections::CollectionSource, u32)>,
    ) -> services::Result<FolderPage> {
        self.check_binding(data)?;
        data.collection_folder_page(&self.collection, &self.folder, &self.expected, sources)
            .await
    }
}

#[derive(Clone)]
struct FolderGroup {
    label: String,
    sources: Vec<(nuvio_core::collections::CollectionSource, u32)>,
    page: Option<FolderPage>,
    limit: usize,
}
impl FolderGroup {
    fn new(label: String, sources: Vec<(nuvio_core::collections::CollectionSource, u32)>) -> Self {
        Self {
            label,
            sources,
            page: None,
            limit: 40,
        }
    }
}

fn folder_layout(collection: &Collection, folder: &CollectionFolder, all: &str) -> FolderLayout {
    let sources = folder_sources(folder);
    let rows = collection.view_mode == "ROWS";
    let mut groups = Vec::new();
    if !rows && collection.show_all_tab && sources.len() > 1 {
        groups.push(FolderGroup::new(all.into(), sources.clone()));
    }
    groups.extend(sources.into_iter().map(|(src, skip)| {
        let label = src
            .title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| src.addon_catalog_source().map(|one| one.catalog_id))
            .unwrap_or_else(|| "Collection source".into());
        FolderGroup::new(label, vec![(src, skip)])
    }));
    FolderLayout {
        title: folder.title.clone(),
        owner: FolderSourceOwner {
            collection: collection.id.clone(),
            folder: folder.id.clone(),
            expected: folder.resolved_sources().into(),
            binding: None,
        },
        rows,
        expanded: false,
        scroll: ScrollHandle::new(),
        active: 0,
        groups,
    }
}

#[cfg(test)]
#[test]
fn native_collection_layout_uses_actual_saved_view_and_all_tab() {
    let c: Collection=serde_json::from_value(serde_json::json!({"id":"c","title":"Folder layouts",
        "viewMode":"TABBED_GRID","showAllTab":true,"folders":[{"id":"f","title":"Folder",
        "catalogSources":[{"addonId":"a","type":"movie","catalogId":"one"},{"addonId":"a","type":"movie","catalogId":"two"}]
    }]})).unwrap();
    let f = &c.folders[0];
    let tabs = folder_layout(&c, f, "All");
    assert!(!tabs.rows && tabs.groups.len() == 3 && tabs.groups[0].sources.len() == 2);
    let hidden = folder_layout(
        &Collection {
            show_all_tab: false,
            ..c.clone()
        },
        f,
        "All",
    );
    assert_eq!(
        hidden.groups.iter().map(|g| g.label.as_str()).collect::<Vec<_>>(),
        ["one", "two"]
    );
    let rows = folder_layout(
        &Collection {
            view_mode: "ROWS".into(),
            ..c.clone()
        },
        f,
        "All",
    );
    assert!(rows.rows && rows.groups.iter().all(|g| g.sources.len() == 1));
}

fn folder_media_type(kind: &str, cx: &Context<Player>) -> String {
    use crate::locale::tr;
    match kind {
        "movie" => tr(cx, "media_movies", "Movies").into(),
        "series" => tr(cx, "media_series", "Series").into(),
        "anime" => tr(cx, "media_anime", "Anime").into(),
        "channel" => tr(cx, "media_channels", "Channels").into(),
        "tv" => tr(cx, "media_tv", "TV").into(),
        _ => kind.chars().next().map_or_else(String::new, |first| {
            format!("{}{}", first.to_uppercase(), &kind[first.len_utf8()..])
        }),
    }
}

fn label_folder_addons(
    layout: &mut FolderLayout,
    catalogs: &[services::Catalog],
    show_type: bool,
    cx: &Context<Player>,
) {
    use crate::locale_format::{Arg, text};
    for g in &mut layout.groups {
        let [(source, _)] = &g.sources[..] else { continue };
        let Some(s) = source.addon_catalog_source() else {
            continue;
        };
        let title = catalogs
            .iter()
            .find(|c| c.manifest.id == s.addon_id && c.entry.id == s.catalog_id && c.entry.kind == s.kind)
            .map(|c| c.entry.name.as_str())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(&s.catalog_id);
        let title = s
            .genre
            .as_ref()
            .map_or_else(|| title.to_owned(), |g| format!("{title} · {g}"));
        let kind = folder_media_type(&s.kind, cx);
        g.label = if show_type && !kind.is_empty() {
            text(
                cx,
                "home_catalog_default_title",
                "%1$s - %2$s",
                &[Arg::Text(&title), Arg::Text(&kind)],
            )
        } else {
            title
        };
    }
}

// Matches the release HomeCatalogSection expansion policy, using the active profile's poster
// width and landscape setting. A source must have actual visible items to expand from Rows.
fn folder_preview_limit(width: f32, style: &nuvio_core::poster::PosterCardStyle) -> usize {
    let pad = if width >= 1440. {
        32.
    } else if width >= 1024. {
        28.
    } else if width >= 768. {
        24.
    } else {
        16.
    };
    let poster = (style.width_dp.max(1) as f32 * 1.4).round();
    let poster = if style.catalog_landscape_mode_enabled {
        poster * (180. / 110.)
    } else {
        poster
    };
    let visible = ((width - 2. * pad).max(0.) + 10.) / (poster + 10.);
    18.max(visible.ceil() as usize)
}

fn can_expand_folder_source(page: &FolderPage, limit: usize) -> bool {
    !page.items.is_empty() && (page.items.len() > limit || !page.next.is_empty())
}

fn folder_contents(layout: &FolderLayout, a: &Desktop, width: f32, cx: &Context<Player>) -> Div {
    let style = a.data.as_ref().map(|d| d.poster.clone()).unwrap_or_default();
    let preview_limit = folder_preview_limit(width, &style);
    let mut view = col().child(heading(layout.title.clone()));
    if layout.expanded {
        let back = button(
            "folder-view-all-back",
            crate::locale::tr(cx, "action_back", "Back"),
            cx,
            |v, cx| v.back_screen(cx),
        );
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let back = tmdb_fixture_probe(back, "expanded-back");
        view = view.child(row().child(back));
    }
    if layout.groups.is_empty() {
        return view.child(muted("No catalog sources in this folder."));
    }
    if !layout.rows && layout.groups.len() > 1 {
        view = view.child(
            layout
                .groups
                .iter()
                .enumerate()
                .fold(row().flex_wrap(), |tabs, (i, group)| {
                    tabs.child(
                        button(("folder-source", i), group.label.clone(), cx, move |v, cx| {
                            v.select_folder_source(i, cx)
                        })
                        .role(gpui::Role::Tab)
                        .on_key_down(cx.listener(move |v, event: &gpui::KeyDownEvent, _, cx| {
                            if !event.keystroke.modifiers.modified()
                                && matches!(event.keystroke.key.as_str(), "enter" | "space")
                            {
                                v.select_folder_source(i, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .aria_selected(i == layout.active),
                    )
                }),
        );
    }
    for (i, group) in layout
        .groups
        .iter()
        .enumerate()
        .filter(|(i, _)| layout.rows || *i == layout.active)
    {
        let Some(page) = group.page.as_ref() else { continue };
        if layout.rows {
            let mut line = row().child(heading(group.label.clone()));
            if can_expand_folder_source(page, preview_limit) {
                let show = button(
                    ("folder-view-all", i),
                    crate::locale::tr(cx, "home_view_all", "View All"),
                    cx,
                    move |v, cx| v.expand_folder_source(i, preview_limit, cx),
                )
                .aria_label(format!(
                    "{}: {}",
                    crate::locale::tr(cx, "home_view_all", "View All"),
                    group.label
                ))
                .on_key_down(cx.listener(move |v, e: &gpui::KeyDownEvent, _, cx| {
                    if !e.is_held
                        && !e.keystroke.modifiers.modified()
                        && matches!(e.keystroke.key.as_str(), "enter" | "space")
                    {
                        cx.stop_propagation();
                        v.expand_folder_source(i, preview_limit, cx);
                    }
                }));
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let show = tmdb_fixture_probe(show, &format!("expand-{i}"));
                line = line.child(show);
            }
            view = view.child(line);
            let cards = page.items.iter().take(group.limit).enumerate().fold(
                row().id(("folder-source-shelf", i)).overflow_x_scroll(),
                |lane, (n, m)| {
                    lane.child(card(
                        ("collection-item", i * 10_000 + n),
                        (&m.name, &m.kind, &m.id, m.poster.as_deref()),
                        a,
                        cx,
                    ))
                },
            );
            view = view.child(cards);
        } else {
            let cards =
                page.items
                    .iter()
                    .take(group.limit)
                    .enumerate()
                    .fold(row().flex_wrap(), |grid, (n, m)| {
                        let control = card(
                            ("collection-item", n),
                            (&m.name, &m.kind, &m.id, m.poster.as_deref()),
                            a,
                            cx,
                        );
                        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                        let control = tmdb_fixture_probe(control, &format!("item-{n}"));
                        grid.child(control)
                    });
            view = view.child(cards);
        }
        if page.items.is_empty() && !a.loading {
            view = view.child(muted("No titles in this source."));
        }
        if page.unavailable != 0 {
            view = view.child(muted("A collection source is unavailable. Check installed addons. Trakt list browsing isn't supported in this frontend."));
        }
        if page.tmdb_setup_required {
            view = view.child(muted(
                "Enable TMDB Enrichment and configure a TMDB API key in Settings to use this source.",
            ));
        }
        if !page.failed.is_empty() {
            view = view.child(button(
                ("collection-retry", i),
                "Retry sources",
                cx,
                move |v, cx| v.continue_folder(i, true, cx),
            ));
        }
        if (page.items.len() > group.limit
            && (!layout.rows || !can_expand_folder_source(page, preview_limit)))
            || (!page.next.is_empty() && (!layout.rows || page.items.is_empty()))
        {
            let more = button(("collection-more", i), "Load more", cx, move |v, cx| {
                v.continue_folder(i, false, cx)
            });
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let more = tmdb_fixture_probe(more, "more");
            view = view.child(more);
        }
    }
    view
}

pub(super) fn actions(cx: &Context<Player>) -> Div {
    row()
        .flex_wrap()
        .child(button(
            "library-calendar",
            crate::locale::tr(cx, "calendar_title", "Calendar"),
            cx,
            Player::open_calendar,
        ))
        .child(button(
            "library-collections",
            crate::locale::tr(cx, "collections_header", "Collections"),
            cx,
            Player::open_collections,
        ))
        .child(button(
            "media-servers",
            crate::locale::tr(cx, "compose_settings_page_media_servers", "Media servers"),
            cx,
            |v, cx| v.open_setting("Media servers", cx),
        ))
        .child(button(
            "library-downloads",
            crate::locale::tr(cx, "compose_settings_root_downloads_title", "Downloads"),
            cx,
            Player::open_downloads,
        ))
}

pub(super) fn view(screen: &Screen, a: &Desktop, width: f32, height: f32, cx: &Context<Player>) -> Div {
    match screen {
        Screen::Editor(e) => editor::view(e, a, cx),
        Screen::Collections(list) => {
            let mut view = col()
                .child(heading(crate::locale::tr(
                    cx,
                    "collections_header",
                    "Collections",
                )))
                .child(button("manage-collections", "Manage collections", cx, |v, cx| {
                    v.editor_open(editor::Place::List, cx)
                }));
            if list.is_empty() && !a.loading {
                view = view.child(muted("No collections have been configured for this profile."));
            }
            for (i, c) in list.iter().enumerate() {
                let collection = Arc::new(c.clone());
                let control = button(("collection", i), c.title.clone(), cx, move |v, cx| {
                    v.app()
                        .navigate(Page::LibraryExtras(Screen::Collection(collection.clone())), true);
                    cx.notify()
                });
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let control = tmdb_fixture_probe(control, &format!("collection-{i}"));
                view = view.child(control);
            }
            view
        }
        Screen::Collection(c) => {
            let title = if let Some((cache, url)) = a
                .data
                .as_ref()
                .and_then(|d| d.images.clone())
                .zip(c.backdrop_image_url.as_ref())
            {
                div()
                    .relative()
                    .h(px(180.))
                    .w_full()
                    .overflow_hidden()
                    .child(a.artwork.panel(cache, url.clone(), 768, 0.).absolute().inset_0())
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .p_3()
                            .bg(rgb(0x0d0d0d))
                            .child(heading(c.title.clone())),
                    )
            } else {
                heading(c.title.clone())
            };
            let mut view = col().child(title);
            if c.folders.is_empty() {
                view = view.child(muted("This collection has no folders."));
            }
            view.child(folder_cards(c, 0, a, cx))
        }

        Screen::Folder(layout) => folder_contents(layout, a, width, cx),
        Screen::SavedSection(section) => saved::render_section(section, a, width, height, cx),
        Screen::RemoveSaved(item) => {
            let selected = item.clone();
            col()
                .max_w(px(520.))
                .child(heading(format!("Remove {} from Saved?", item.name)))
                .child("This removes the local library entry, not its watch history or downloaded files.")
                .child(
                    row()
                        .child(button("saved-remove-cancel", "Cancel", cx, Player::back_screen))
                        .child(button("saved-remove-confirm", "Remove", cx, move |v, cx| {
                            v.remove_saved_title(selected.clone(), cx)
                        })),
                )
        }
        Screen::DeleteDownload(..) | Screen::DownloadActions(..) => a
            .back
            .iter()
            .rev()
            .find_map(|page| match page {
                Page::LibraryExtras(Screen::Downloads(rows, limit)) => {
                    Some(downloads_view::view(rows, *limit, None, false, a, cx))
                }
                Page::LibraryExtras(Screen::DownloadSeries(rows, parent, title, limit)) => Some(
                    downloads_view::view(rows, *limit, Some((parent, title)), false, a, cx),
                ),
                _ => None,
            })
            .unwrap_or_else(div),
        Screen::Downloads(rows, limit) => downloads_view::view(rows, *limit, None, true, a, cx),
        Screen::DownloadSeries(rows, parent, title, limit) => {
            downloads_view::view(rows, *limit, Some((parent, title)), true, a, cx)
        }
    }
}
pub(super) fn editor_full_window(page: &Page) -> bool {
    matches!(
        page,
        Page::LibraryExtras(Screen::Editor(
            editor::Editor::Collection(_) | editor::Editor::Folder(..)
        ))
    )
}
pub(super) fn downloads_full_window(page: &Page) -> bool {
    matches!(
        page,
        Page::LibraryExtras(
            Screen::Downloads(..)
                | Screen::DownloadSeries(..)
                | Screen::DownloadActions(..)
                | Screen::DeleteDownload(..)
        )
    )
}
pub(super) fn downloads_own_header(page: &Page) -> bool {
    downloads_full_window(page)
}
pub(super) use downloads_view::downloads_overlay;

impl Player {
    pub(super) fn dismiss_download_modal(&mut self, w: &mut gpui::Window, cx: &mut Context<Self>) -> bool {
        let under = match &self.app().page {
            Page::LibraryExtras(Screen::DownloadActions(_, focus) | Screen::DeleteDownload(_, focus)) => {
                focus.under.clone()
            }
            _ => return false,
        };
        if !self.app().loading {
            self.back_screen(cx);
            let restored = match &self.app().page {
                Page::LibraryExtras(Screen::DownloadActions(_, focus) | Screen::DeleteDownload(_, focus)) => {
                    focus.sheet.clone()
                }
                _ => under.unwrap_or_else(|| self.focus.clone()),
            };
            restored.focus(w, cx);
        }

        true
    }
}

fn folder_cards(c: &Collection, key: usize, a: &Desktop, cx: &Context<Player>) -> Div {
    let mut cards = row().items_start();
    for (i, f) in c.folders.iter().enumerate() {
        let folder = f.clone();
        let collection = c.clone();
        // CollectionFolderCard: poster width 110*1.4, wide width scaled by 180/110.
        let (width, ratio) = match f.tile_shape.to_ascii_lowercase().as_str() {
            "square" => (154., 1.),
            "wide" | "landscape" => (252., 1.77),
            _ => (154., 0.675),
        };
        let mut cover = div()
            .w_full()
            .h(px(width / ratio))
            .rounded(px(12.))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(48.))
            .bg(rgb(super::shell::palette().background_card.to_rgb_u32()));
        if let Some((cache, url)) = a
            .data
            .as_ref()
            .and_then(|d| d.images.clone())
            .zip(f.cover_image_url.as_ref().filter(|url| !url.trim().is_empty()))
        {
            cover = cover.child(a.artwork.panel(cache, url.clone(), 384, 12.).size_full());
        } else if let Some(emoji) = &f.cover_emoji {
            cover = cover.child(emoji.clone());
        }
        let folder_card = col()
            .id((gpui::SharedString::from(format!("collection-folder-{key}")), i))
            .w(px(width))
            .flex_none()
            .gap_1()
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(f.title.clone())
            .tab_index(0)
            .hover(|s| s.opacity(0.86))
            .child(cover)
            .when(!f.hide_title, |c| {
                c.child(div().truncate().child(f.title.clone()))
            })
            .on_click(cx.listener(move |v, _, _, cx| {
                v.open_collection_folder(collection.clone(), folder.clone(), cx)
            }));
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let folder_card = tmdb_fixture_probe(folder_card, &format!("folder-{i}"));
        cards = cards.child(folder_card);
    }

    let cards = if matches!(a.page, Page::Section(Section::Home)) {
        super::view::home_shelf(
            ("collection-shelf", key),
            super::home_scroll::ShelfKey::Collection(c.id.clone()),
            cards,
            a,
            cx,
        )
    } else {
        cards.id(("collection-shelf", key)).overflow_x_scroll()
    };
    div().child(cards)
}
pub(super) fn home_collection_row(c: &Collection, i: usize, a: &Desktop, cx: &Context<Player>) -> Div {
    let collection = Arc::new(c.clone());
    col()
        .child(row().child(div().text_xl().child(c.title.clone())).child(button(
            ("see-collection", i),
            "See all",
            cx,
            move |v, cx| {
                v.app()
                    .navigate(Page::LibraryExtras(Screen::Collection(collection.clone())), true);
                cx.notify()
            },
        )))
        .child(folder_cards(c, i + 1, a, cx))
}
fn format_size(bytes: i64) -> String {
    let n = bytes.max(0) as f64;
    if n >= 1_073_741_824. {
        format!("{:.1} GiB", n / 1_073_741_824.)
    } else if n >= 1_048_576. {
        format!("{:.1} MiB", n / 1_048_576.)
    } else if n >= 1024. {
        format!("{:.1} KiB", n / 1024.)
    } else {
        format!("{bytes} B", bytes = bytes.max(0))
    }
}

impl Player {
    pub(super) fn open_collections(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.app()
            .navigate(Page::LibraryExtras(Screen::Collections(Arc::default())), true);
        self.job(async move { d.collections() }, cx, |v, collections, _| {
            v.app().page = Page::LibraryExtras(Screen::Collections(Arc::new(collections)))
        });
    }
    pub(super) fn open_downloads(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.app()
            .navigate(Page::LibraryExtras(Screen::Downloads(Arc::default(), 40)), true);
        self.job(async move { d.download_rows() }, cx, |v, rows, _| {
            v.app().page = Page::LibraryExtras(Screen::Downloads(Arc::new(rows), 40))
        });
    }
    fn open_collection_folder(
        &mut self,
        collection: Collection,
        f: CollectionFolder,
        cx: &mut Context<Self>,
    ) {
        let Some(data) = self.app().data.as_ref() else {
            return;
        };
        let mut l = folder_layout(
            &collection,
            &f,
            crate::locale::tr(cx, "collections_tab_all", "All"),
        );
        l.owner.binding = Some((data.db.clone(), data.profile));

        let requested = if l.rows {
            (0..l.groups.len()).collect()
        } else if l.groups.is_empty() {
            vec![]
        } else {
            vec![0]
        };
        self.app()
            .navigate(Page::LibraryExtras(Screen::Folder(std::rc::Rc::new(l))), true);
        self.load_folder_groups(requested, cx);
    }

    fn expand_folder_source(&mut self, index: usize, limit: usize, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.as_ref() else { return };
        let Page::LibraryExtras(Screen::Folder(layout)) = &a.page else {
            return;
        };
        if !layout.rows || a.loading {
            return;
        }
        let Some(group) = layout.groups.get(index).filter(|g| {
            g.sources.len() == 1
                && g.page
                    .as_ref()
                    .is_some_and(|p| can_expand_folder_source(p, limit))
        }) else {
            return;
        };
        if let Err(message) = layout.owner.check_snapshot(data) {
            a.notice = Some(message);
            cx.notify();
            return;
        }
        let expanded = FolderLayout {
            title: group.label.clone(),
            owner: layout.owner.clone(),
            rows: false,
            expanded: true,
            scroll: ScrollHandle::new(),
            active: 0,
            groups: vec![group.clone()],
        };
        a.navigate(
            Page::LibraryExtras(Screen::Folder(std::rc::Rc::new(expanded))),
            true,
        );
        cx.notify();
    }

    fn select_folder_source(&mut self, index: usize, cx: &mut Context<Self>) {
        let Page::LibraryExtras(Screen::Folder(layout)) = &mut self.app().page else {
            return;
        };
        let l = std::rc::Rc::make_mut(layout);
        if l.rows || index >= l.groups.len() {
            return;
        }
        l.active = index;
        self.load_folder_groups(vec![index], cx);
    }

    fn load_folder_groups(&mut self, requested: Vec<usize>, cx: &mut Context<Self>) {
        use futures::{StreamExt, stream};
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let Page::LibraryExtras(Screen::Folder(l)) = &a.page else {
            return;
        };
        let owner = l.owner.clone();
        let requests: Vec<_> = requested
            .into_iter()
            .filter_map(|i| {
                l.groups
                    .get(i)
                    .filter(|g| g.page.is_none())
                    .map(|g| (i, g.sources.clone()))
            })
            .collect();
        if requests.is_empty() {
            a.cancel();
            cx.notify();
            return;
        }
        self.job(
            async move {
                let labels = data
                    .catalogs()
                    .ok()
                    .zip(data.native_home_settings().ok())
                    .map(|(catalogs, settings)| (catalogs, settings.show_catalog_type));
                let pages = stream::iter(requests.into_iter().map(|(i, src)| {
                    let d = data.clone();
                    let owner = owner.clone();
                    async move { (i, owner.load(&d, src).await) }
                }))
                .buffered(4)
                .collect::<Vec<_>>()
                .await;
                Ok((pages, labels))
            },
            cx,
            |v, (pages, labels), cx| {
                let a = v.app();
                let Page::LibraryExtras(Screen::Folder(l)) = &mut a.page else {
                    return;
                };
                let layout = std::rc::Rc::make_mut(l);
                if let Some((catalogs, show_type)) = labels {
                    label_folder_addons(layout, &catalogs, show_type, cx);
                }
                for (i, page) in pages {
                    if let Some(group) = layout.groups.get_mut(i) {
                        match page {
                            Ok(page) => group.page = Some(page),
                            Err(reason) => a.notice = Some(reason),
                        }
                    }
                }
            },
        );
    }

    fn continue_folder(&mut self, index: usize, retry: bool, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let Page::LibraryExtras(Screen::Folder(l)) = &mut a.page else {
            return;
        };
        let owner = l.owner.clone();
        let Some(group) = std::rc::Rc::make_mut(l).groups.get_mut(index) else {
            return;
        };
        let Some(page) = group.page.as_ref() else { return };
        if !retry && page.items.len() > group.limit {
            group.limit = group.limit.saturating_add(40);
            cx.notify();
            return;
        }
        let sources = if retry {
            page.failed.clone()
        } else {
            page.next.clone()
        };
        self.job(
            async move { owner.load(&data, sources).await },
            cx,
            move |v, fresh, _| {
                let Page::LibraryExtras(Screen::Folder(l)) = &mut v.app().page else {
                    return;
                };
                let Some(group) = std::rc::Rc::make_mut(l).groups.get_mut(index) else {
                    return;
                };
                let Some(page) = group.page.as_mut() else { return };
                let mut seen: std::collections::HashSet<_> =
                    page.items.iter().map(|m| m.stable_key()).collect();
                page.items
                    .extend(fresh.items.into_iter().filter(|m| seen.insert(m.stable_key())));
                if retry {
                    page.failed = fresh.failed;
                    page.next.extend(fresh.next);
                } else {
                    page.next = fresh.next;
                    page.failed.extend(fresh.failed);
                }
                page.unavailable = page.unavailable.saturating_add(fresh.unavailable);
                page.tmdb_setup_required |= fresh.tmdb_setup_required;
                page.tmdb_items.extend(fresh.tmdb_items);
                group.limit = group.limit.saturating_add(40);
            },
        );
    }

    fn choose_fresh_download_source(&mut self, id: String, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        if a.loading || a.download_queue.running() {
            return;
        }
        self.clear_auto_stream();
        self.job(async move { data.interrupted_fresh_choices(&id).await }, cx,
            |v, (meta, video, rows, ticket), cx| {
                let a = v.app();
                a.download_queue.restart = Some((Arc::downgrade(&meta), video.clone(), ticket));
                a.stream_menu = None;
                a.stream_filter = None;
                a.navigate(Page::Streams { meta, video, rows }, true);
                a.notice = Some("Choose Download on a source to start a new copy from zero. The previous partial is kept until you remove it.".into());
                cx.notify();
            });
    }

    fn open_download_confirmation(
        &mut self,
        d: DownloadRow,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        if !downloads_view::can_delete(a, &d) {
            return;
        }
        let focus = DownloadModalFocus::open(window, cx);
        self.app()
            .navigate(Page::LibraryExtras(Screen::DeleteDownload(d, focus)), true);
        cx.notify();
    }
    fn confirm_download_delete(&mut self, id: String, cx: &mut Context<Self>) {
        let a = self.app();
        let Page::LibraryExtras(Screen::DeleteDownload(selected, _)) = &a.page else {
            return;
        };
        if a.loading || selected.id != id || !downloads_view::can_delete(a, selected) {
            return;
        }
        let status = selected.status;
        let Some(d) = a.data.clone() else { return };
        let removing_id = id.clone();
        self.job(
            async move {
                let root = crate::services::app_data_root()?.join("downloads");
                if status == nuvio_core::downloads::DownloadStatus::Completed {
                    d.delete_completed_download(&id, &root)
                } else {
                    d.delete_interrupted_download(&id, status, &root)
                }
            },
            cx,
            move |v, rows, cx| {
                let a = v.app();
                if a.download_queue.owns(&removing_id) && !a.download_queue.running() {
                    a.download_queue = Default::default();
                }
                let rows = Arc::new(rows);
                let mut next = None;
                while let Some(previous) = a.back.pop() {
                    match previous {
                        Page::LibraryExtras(Screen::Downloads(_, limit)) => {
                            next = Some(Screen::Downloads(rows.clone(), limit));
                            break;
                        }
                        Page::LibraryExtras(Screen::DownloadSeries(_, parent, title, limit))
                            if rows
                                .iter()
                                .any(|r| r.parent_kind == "series" && r.parent_id == parent) =>
                        {
                            next = Some(Screen::DownloadSeries(rows.clone(), parent, title, limit));
                            break;
                        }
                        _ => {}
                    }
                }
                for previous in &mut a.back {
                    if let Page::LibraryExtras(Screen::Downloads(r, _) | Screen::DownloadSeries(r, ..)) =
                        previous
                    {
                        *r = rows.clone();
                    }
                }
                a.navigate(
                    Page::LibraryExtras(next.unwrap_or(Screen::Downloads(rows, 40))),
                    false,
                );
                a.notice = Some("Download deleted.".into());
                cx.notify();
            },
        );
    }
    fn play_download(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        let writes = self.app().finishing.clone();
        self.job(
            async move {
                futures::future::join_all(writes).await;
                let root = crate::services::app_data_root()?.join("downloads");
                let (path, session) = d.downloaded_playback(&id, &root)?;
                let cfg = download_config(&path, &root, d.resume(&session)?)?;
                Ok((d, session, cfg))
            },
            cx,
            |v, (d, s, cfg), cx| {
                let title = s.title.clone();
                v.open_config(cfg, title, cx);
                if v.commands.is_some() {
                    let (tx, mut rx) = tokio::sync::watch::channel(None);
                    let writer = rt().spawn(async move {
                        while rx.changed().await.is_ok() {
                            let sample = rx.borrow_and_update().clone();
                            if let Some(p) = sample
                                && d.record(&s, &p).is_err()
                            {
                                eprintln!("Nuvio could not save offline playback progress.");
                            }
                        }
                    });
                    v.app().active = Some(ActivePlayback {
                        writer,
                        sink: tx,
                        tracking: None,
                        last: Instant::now(),
                        paused: false,
                        _torrent: None,
                        usenet: None,
                        usenet_started: false,
                        _server: None,
                    });
                }
            },
        );
    }
}

/// Transfer ownership is the active profile's lifetime. Leaving the Downloads or Streams screen
/// does not abort it; retiring this profile does. No runtime credentials leave this object.
#[derive(Default)]
pub(super) struct DownloadQueue {
    source: Option<crate::services::library::TransferSource>,
    task: Option<ActiveDownload>,
    pausing: bool,
    run: u64,
    restart: Option<(
        std::sync::Weak<nuvio_core::meta::MetaDetails>,
        String,
        crate::services::library::RestartTicket,
    )>,
}
struct ActiveDownload {
    task: tokio::task::JoinHandle<()>,
    pause: nuvio_net::media_download::TransferPause,
}
impl Drop for ActiveDownload {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl DownloadQueue {
    /// Whether this title's list was opened to restart an interrupted download.
    pub(super) fn restarts(&self, title: &Arc<nuvio_core::meta::MetaDetails>) -> bool {
        self.restart
            .as_ref()
            .is_some_and(|(meta, _, _)| meta.ptr_eq(&Arc::downgrade(title)))
    }
    fn running(&self) -> bool {
        self.pausing || self.task.as_ref().is_some_and(|slot| !slot.task.is_finished())
    }
    fn owns(&self, id: &str) -> bool {
        self.source.as_ref().is_some_and(|source| source.id() == id)
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static TEST_DIRECT_DOWNLOAD: std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
}

fn stream_download_offer(stream: &nuvio_core::streams::StreamItem, a: &Desktop) -> Option<&'static str> {
    let original = a
        .data
        .as_ref()
        .is_some_and(|d| d.engines.servers.can_play(stream))
        && stream.behavior_hints.clear_keys.is_none();
    if original {
        return Some("Download original file");
    }
    if crate::services::media_servers::Access::recognizes(stream) {
        return None;
    }
    crate::services::library::transfer_url(stream)?;
    Some("Download")
}

pub(super) fn stream_download(
    stream: &nuvio_core::streams::StreamItem,
    index: usize,
    binding: Option<super::streams::BoundRow>,
    a: &Desktop,
    cx: &Context<Player>,
) -> Option<gpui::Stateful<Div>> {
    let label = stream_download_offer(stream, a)?;
    let control = button(("download-stream", index), label, cx, move |v, cx| {
        let Some(binding) = &binding else { return };
        let a = v.app();
        let Some((meta, video, stream)) = binding.current(a, true) else {
            return;
        };
        if stream_download_offer(stream, a).is_none() {
            return;
        }
        let (meta, video, stream) = (meta.clone(), video.to_owned(), stream.clone());
        v.queue_download(meta, video, stream, cx);
    });
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let control = control.relative().child(
        gpui::canvas(|_, _, _| (), |b, _, _, _| TEST_DIRECT_DOWNLOAD.set(Some(b)))
            .absolute()
            .inset_0(),
    );
    Some(control)
}

impl Player {
    fn queue_download(
        &mut self,
        meta: Arc<nuvio_core::meta::MetaDetails>,
        video: String,
        stream: nuvio_core::streams::StreamItem,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        if a.loading {
            return;
        }
        if a.download_queue.running() {
            a.notice =
                Some("One download is already running. Pause it in Downloads to start another.".into());
            cx.notify();
            return;
        }
        let root = match crate::services::app_data_root() {
            Ok(dir) => dir.join("downloads"),
            Err(reason) => {
                a.notice = Some(reason);
                cx.notify();
                return;
            }
        };
        let ticket = a.download_queue.restart.as_ref().and_then(|(owner, target, ticket)| {
            (target == &video && owner.upgrade().is_some_and(|m| Arc::ptr_eq(&m, &meta))
                && matches!(&a.page, Page::Streams { meta: m, video: current, .. } if Arc::ptr_eq(m, &meta) && current == &video))
                .then(|| ticket.clone())
        });
        self.job(
            async move {
                let item = if let Some(ticket) = ticket {
                    d.prepare_replacement_download(&ticket, &meta, &video, &stream)?
                } else {
                    d.prepare_download(&meta, &video, &stream).await?
                };
                Ok((d, item))
            },
            cx,
            move |v, (d, s), cx| {
                v.app().notice = Some("Download started. You can manage it in Library → Downloads.".into());
                v.start_download(d, s, root, cx);
            },
        );
    }

    fn start_download(
        &mut self,
        d: crate::services::Data,
        s: crate::services::library::TransferSource,
        root: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) {
        let id = s.id().to_owned();
        let queue = &mut self.app().download_queue;
        queue.source = Some(s.clone());
        queue.run = queue.run.wrapping_add(1);
        let run = queue.run;
        let (tx, mut rx) = tokio::sync::watch::channel(None);
        let (done, finish) = tokio::sync::oneshot::channel();
        let pause = nuvio_net::media_download::TransferPause::default();
        let control = pause.clone();
        let task = rt().spawn(async move {
            let outcome = d.transfer(s, root, tx, control).await;
            let _ = done.send(outcome);
        });
        self.app().download_queue.task = Some(ActiveDownload { task, pause });
        cx.spawn(async move |entity, cx| {
            while rx.changed().await.is_ok() {
                let latest = rx.borrow_and_update().clone();
                if let Some(row) = latest
                    && entity
                        .update(cx, |v, cx| v.download_update(&id, row, cx))
                        .is_err()
                {
                    return;
                }
            }
            let outcome = finish.await;
            let _ = entity.update(cx, |v, cx| {
                let a = v.app();
                if a.download_queue.run == run && a.download_queue.owns(&id) {
                    a.download_queue.pausing = false;
                    a.download_queue.task = None;
                    if let Ok(Err(reason)) = outcome {
                        a.notice = Some(reason)
                    }
                    cx.notify()
                }
            });
        })
        .detach();
    }

    fn download_update(&mut self, id: &str, row: DownloadRow, cx: &mut Context<Self>) {
        let a = self.app();
        if !a.download_queue.owns(id) {
            return;
        }
        for page in std::iter::once(&mut a.page).chain(a.back.iter_mut()) {
            match page {
                Page::LibraryExtras(Screen::Downloads(rows, _) | Screen::DownloadSeries(rows, ..)) => {
                    let rows = Arc::make_mut(rows);
                    if let Some(existing) = rows.iter_mut().find(|r| r.id == row.id) {
                        *existing = row.clone();
                    } else {
                        rows.insert(0, row.clone());
                    }
                }
                Page::LibraryExtras(Screen::DownloadActions(chosen, _)) if chosen.id == row.id => {
                    *chosen = row.clone()
                }
                _ => {}
            }
        }
        cx.notify();
    }

    fn toggle_download(&mut self, id: &str, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        let Some(s) = a.download_queue.source.clone().filter(|s| s.id() == id) else {
            return;
        };
        if a.download_queue.pausing {
            return;
        }
        let root = match crate::services::app_data_root() {
            Ok(dir) => dir.join("downloads"),
            Err(reason) => {
                a.notice = Some(reason);
                cx.notify();
                return;
            }
        };
        if !a.download_queue.running() {
            self.start_download(d, s, root, cx);
            return;
        }
        let Some(slot) = &a.download_queue.task else {
            return;
        };
        a.download_queue.pausing = true;
        slot.pause.request();
        cx.notify();
    }
}

pub(super) mod saved;

pub(super) mod history;

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static TMDB_FIXTURE_BOUNDS: std::cell::RefCell<std::collections::BTreeMap<String, gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
fn tmdb_fixture_probe(control: gpui::Stateful<Div>, label: &str) -> gpui::Stateful<Div> {
    let label = label.to_owned();
    control.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| {
                TMDB_FIXTURE_BOUNDS.with_borrow_mut(|seen| seen.insert(label.clone(), bounds));
            },
        )
        .absolute()
        .inset_0(),
    )
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) fn tmdb_fixture_position(label: &str) -> gpui::Point<gpui::Pixels> {
    TMDB_FIXTURE_BOUNDS
        .with_borrow(|seen| *seen.get(label).expect(label))
        .center()
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
impl FolderLayout {
    pub(super) fn tmdb_fixture_page(&self) -> Option<&FolderPage> {
        self.groups.first().and_then(|g| g.page.as_ref())
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod folder_browse_fixture;
