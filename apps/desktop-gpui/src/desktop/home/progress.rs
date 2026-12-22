//! Continue Watching while Home is open: cards for the next episodes that are looked up, and what
//! changes with time.
use super::*;
use services::continue_watching::{Lookup, Rows};

/// The rows are read again after this long at the latest when an episode is about to air.
const LONGEST: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Default)]
pub(in crate::desktop) struct Progress {
    reading: u64,
    /// What was looked up last, and the task that does it.
    lookup: Option<Lookup>,
    worker: Option<tokio::task::AbortHandle>,
    release: Option<gpui::Task<()>>,
    /// Whether the window was in use when it was last drawn.
    in_use: Option<bool>,
}
impl Progress {
    fn stop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.abort();
        }
    }
}
impl Drop for Progress {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Player {
    /// Reads the rows of Continue Watching again.
    pub(in crate::desktop) fn refresh_continue_watching(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let writes = a.finishing.clone();
        let token = preview_epoch();
        a.home.progress.reading = token;
        let read = rt().spawn(async move {
            futures::future::join_all(writes).await;
            data.continue_watching()
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(rows)) = read.await else { return };
            let _ = this.update(cx, |v, cx| {
                let current = |a: &&mut Desktop| a.home.progress.reading == token;
                if v.desktop.as_mut().filter(current).is_some() {
                    v.show_continue_rows(rows, false, cx);
                }
            });
        })
        .detach();
    }

    /// Shows rows that were just read, and finds what they miss. `refresh` looks up series again
    /// that had no next episode before.
    pub(in crate::desktop) fn show_continue_rows(
        &mut self,
        mut rows: Rows,
        refresh: bool,
        cx: &mut Context<Self>,
    ) {
        let lookup = rows.lookup.take();
        let next_release = rows.next_release(services::now());
        let home = &mut self.app().home;
        home.continue_rows = rows;
        home.progress.reading = preview_epoch();
        home.progress.release = next_release.map(|at| {
            let wait = Duration::from_millis(at.saturating_sub(services::now()).max(0) as u64);
            let wait = (wait + Duration::from_secs(1)).min(LONGEST);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |v, cx| v.refresh_continue_watching(cx));
            })
        });
        self.look_up_next(lookup, refresh, cx);
        cx.notify();
    }

    fn look_up_next(&mut self, lookup: Option<Lookup>, refresh: bool, cx: &mut Context<Self>) {
        let a = self.app();
        let progress = &mut a.home.progress;
        let known = lookup
            .as_ref()
            .zip(progress.lookup.as_ref())
            .is_some_and(|(new, old)| new.repeats(old));
        if known && !refresh {
            return;
        }
        progress.stop();
        progress.lookup.clone_from(&lookup);
        let Some((lookup, data)) = lookup.filter(|lookup| !lookup.is_done()).zip(a.data.clone()) else {
            return;
        };
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let worker = rt().spawn(data.look_up_next(lookup, tx));
        self.app().home.progress.worker = Some(worker.abort_handle());
        cx.spawn(async move |this, cx| {
            while rx.recv().await.is_some() {
                if this.update(cx, |v, cx| v.refresh_continue_watching(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Episodes may have aired while another window was in use.
    pub(in crate::desktop) fn follow_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        let front = window.is_window_active();
        let Some(a) = self.desktop.as_mut() else { return };
        let before = a.home.progress.in_use.replace(front);
        if before == Some(false) && front && matches!(a.page, Page::Section(Section::Home)) {
            self.refresh_continue_watching(cx);
        }
    }
}
