//! Native library subroutes. No account data is retained outside the active view stack.
use super::view::{button, col, heading, muted, row};
use super::{ActivePlayback, Context, Desktop, Page, Player, rt};
mod arrange;
mod cloud;
mod downloads_button;
mod downloads_view;
pub(in crate::desktop) mod editor;
mod editor_archive;
mod folder;
use folder::source_failure;
pub(super) mod folder_card;
pub(super) mod manage;
mod servers;
use crate::services::{
    self,
    library::{DownloadRow, download_config},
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
    Folder(std::rc::Rc<folder::Folder>),
    Downloads(Arc<Vec<DownloadRow>>, usize),
    DownloadSeries(Arc<Vec<DownloadRow>>, String, String, usize),
    DeleteDownload(DownloadRow, DownloadModalFocus),
    DownloadActions(DownloadRow, DownloadModalFocus),
}

/// The title in the header of a page here, for the ones that have none of their own.
pub(super) fn page_title(page: &Page, cx: &Context<Player>) -> Option<String> {
    let Page::LibraryExtras(screen) = page else {
        return None;
    };
    match screen {
        Screen::Editor(editor::Editor::List(_) | editor::Editor::Import(_)) => {
            Some(crate::locale::tr(cx, "collections_header", "Collections").to_owned())
        }
        _ => None,
    }
}

pub(super) fn view(
    screen: &Screen,
    a: &Desktop,
    width: f32,
    window: &gpui::Window,
    cx: &Context<Player>,
) -> Div {
    match screen {
        Screen::Editor(e) => editor::view(e, a, window, cx),
        Screen::Folder(folder) => folder::view(folder, a, width, cx),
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
/// Whether the page has the window for itself: its own header, scroll and sign of loading.
pub(super) fn own_page(page: &Page) -> bool {
    let Page::LibraryExtras(screen) = page else {
        return false;
    };
    matches!(screen, Screen::Editor(editor::Editor::Open) | Screen::Folder(_))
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

/// `HomeCollectionRowSection`: its title leads nowhere, only its folders open.
pub(super) fn home_collection_row(
    c: &Collection,
    i: usize,
    pad: f32,
    a: &Desktop,
    cx: &Context<Player>,
) -> Div {
    let title = Some(c.title.trim()).filter(|title| !title.is_empty());
    let leads = None::<fn(&mut Player, &mut Context<Player>)>;
    col()
        .gap(px(10.))
        .pb(px(12.))
        .children(title.map(|title| {
            super::poster_shelf::header(("collection-head", i), title.to_owned(), pad, leads, a, cx)
        }))
        .child(folder_card::cards(c, i + 1, pad, a, cx))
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
        self.app().navigate(
            Page::LibraryExtras(Screen::Editor(editor::Editor::List(Arc::default()))),
            true,
        );
        self.job(async move { d.collections() }, cx, |v, collections, _| {
            v.app().page = Page::LibraryExtras(Screen::Editor(editor::Editor::List(Arc::new(collections))))
        });
    }
    pub(super) fn open_downloads(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.app().download_queue.unseen = false;
        self.app()
            .navigate(Page::LibraryExtras(Screen::Downloads(Arc::default(), 40)), true);
        self.job(async move { d.download_rows() }, cx, |v, rows, _| {
            v.app().page = Page::LibraryExtras(Screen::Downloads(Arc::new(rows), 40))
        });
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
                let tracking = d.watch_playback(&session);
                Ok((d, session, cfg, tracking))
            },
            cx,
            |v, (d, s, cfg, tracking), cx| {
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
                        tracking: Some(tracking),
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
    /// A download ended since the downloads were looked at.
    unseen: bool,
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

pub(super) fn stream_download_offered(stream: &nuvio_core::streams::StreamItem, a: &Desktop) -> bool {
    let original = a
        .data
        .as_ref()
        .is_some_and(|d| d.engines.servers.can_play(stream))
        && stream.behavior_hints.clear_keys.is_none();
    original
        || !crate::services::media_servers::Access::recognizes(stream)
            && crate::services::library::transfer_url(stream).is_some()
}

impl Player {
    pub(super) fn download_listed_stream(
        &mut self,
        binding: &super::streams::BoundRow,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        let Some((meta, video, stream)) = binding
            .current(a, false)
            .filter(|(_, _, stream)| stream_download_offered(stream, a))
        else {
            return;
        };
        let (meta, video, stream) = (meta.clone(), video.to_owned(), stream.clone());
        self.queue_download(meta, video, stream, cx);
    }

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
                    match outcome {
                        Ok(Err(reason)) => a.notice = Some(reason),
                        _ => a.download_queue.unseen = true,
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

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
thread_local! {
    static TMDB_FIXTURE_BOUNDS: std::cell::RefCell<std::collections::BTreeMap<String, gpui::Bounds<gpui::Pixels>>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) fn tmdb_fixture_probe(control: gpui::Stateful<Div>, label: &str) -> gpui::Stateful<Div> {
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
mod folder_browse_fixture;
