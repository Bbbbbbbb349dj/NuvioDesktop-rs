//! Streams' in-route fetch status. Count only actually attempted, eligible providers.
use gpui::ParentElement;
use gpui::{
    Div, FontWeight, PathBuilder, Rgba, SharedString, Styled, canvas, div, point, px, relative, rgba,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FetchState {
    #[default]
    Settled,
    Loading,
    Unavailable,
    Failed,
    Empty,
}
impl FetchState {
    pub(crate) fn completed(rows: usize, attempted: usize, failed: usize) -> Self {
        if rows > 0 {
            Self::Settled
        } else if attempted == 0 {
            Self::Unavailable
        } else if failed == attempted {
            Self::Failed
        } else {
            Self::Empty
        }
    }

    pub(crate) fn visible(self, rows: usize) -> Self {
        // Old fixture/direct routes with no explicit status are ordinary empty results;
        // never obscure legitimate results with a stale terminal state.
        if rows > 0 {
            Self::Settled
        } else if self == Self::Settled {
            Self::Empty
        } else {
            self
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub accent: Rgba,
    pub muted: Rgba,
}
impl Palette {
    fn muted_alpha(self, multiplier: f32) -> Rgba {
        Rgba {
            a: self.muted.a * multiplier,
            ..self.muted
        }
    }
}

// Independently drawn search-off glyph: the artwork is just vector strokes.
fn no_results_icon(color: Rgba) -> impl gpui::IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
            let mut path = PathBuilder::stroke(px(3.));
            // Open ring, diagonal handle and strike-through.
            for i in 0..=32 {
                let t = -0.75 * std::f32::consts::PI + (i as f32 / 32.) * 1.77 * std::f32::consts::PI;
                let p = at(20. + 12. * t.cos(), 19. + 12. * t.sin());
                if i == 0 {
                    path.move_to(p);
                } else {
                    path.line_to(p);
                }
            }
            path.move_to(at(29., 28.));
            path.line_to(at(40., 39.));
            path.move_to(at(6., 6.));
            path.line_to(at(42., 42.));
            if let Ok(path) = path.build() {
                w.paint_path(path, color);
            }
        },
    )
    .size(px(48.))
    .flex_none()
}

pub(crate) fn block(
    state: FetchState,
    theme: Palette,
    tr: impl Fn(&'static str, &'static str) -> SharedString,
) -> Option<Div> {
    let line = |fraction, h| {
        div()
            .w(relative(fraction))
            .h(px(h))
            .rounded(px(4.))
            .bg(rgba(0xffffff19))
    };
    if state == FetchState::Loading {
        return Some(
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(10.))
                .child(
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(theme.accent)
                        .child(tr("streams_finding_streams", "Finding streams…")),
                )
                .children((0..4).map(|_| {
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .h(px(68.))
                        .flex_none()
                        .rounded(px(12.))
                        .bg(rgba(0xffffff0d))
                        .p(px(14.))
                        .justify_center()
                        .gap(px(8.))
                        .child(line(0.55, 14.))
                        .child(line(0.85, 10.))
                })),
        );
    }
    let (title, message) = match state {
        FetchState::Unavailable => (
            tr("playback_unavailable", "Playback unavailable"),
            tr(
                "playback_unavailable_message",
                "No compatible playback sources are available.",
            ),
        ),
        FetchState::Failed => (
            tr("streams_empty_load_failed_title", "Could not load streams"),
            tr("streams_empty_load_failed_message", "Try refreshing the streams."),
        ),
        FetchState::Empty => (
            tr("compose_player_no_streams_found", "No streams found"),
            tr(
                "streams_empty_no_streams_message",
                "No streams available for this title.",
            ),
        ),
        FetchState::Loading | FetchState::Settled => return None,
    };
    Some(
        div()
            .flex()
            .flex_col()
            .w_full()
            .p(px(32.))
            .gap(px(8.))
            .items_center()
            .text_center()
            .child(no_results_icon(theme.muted_alpha(0.5)))
            .child(div().h(px(8.)).flex_none())
            .child(
                div()
                    .w_full()
                    .text_size(px(16.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted)
                    .child(title),
            )
            .child(
                div()
                    .w_full()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(theme.muted_alpha(0.7))
                    .child(message),
            ),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Layout {
    Compact { hero_height: f32 },
    Wide { pane_left: f32 },
}
pub(crate) fn layout(width: f32, height: f32, episode: bool) -> Layout {
    if width < 768. {
        Layout::Compact {
            hero_height: if episode { 220. } else { 140. },
        }
    } else {
        let baseline = (height * (16. / 9.)).min(width);
        let results = if width >= height * 2. {
            baseline * 0.6
        } else {
            width * 0.6
        };
        Layout::Wide {
            pane_left: width - results,
        }
    }
}

/// Identifies the exact rendered request and profile session without keeping the database
/// or metadata alive merely because an old visual event listener still exists.
pub(crate) struct RouteStamp<M, D> {
    generation: u64,
    meta: std::sync::Weak<M>,
    db: std::sync::Weak<D>,
    video: String,
    profile: i32,
}
impl<M, D> Clone for RouteStamp<M, D> {
    fn clone(&self) -> Self {
        Self {
            generation: self.generation,
            meta: self.meta.clone(),
            db: self.db.clone(),
            video: self.video.clone(),
            profile: self.profile,
        }
    }
}
impl<M, D> RouteStamp<M, D> {
    pub(crate) fn new(
        generation: u64,
        meta: &std::sync::Arc<M>,
        video: &str,
        db: &std::sync::Arc<D>,
        profile: i32,
    ) -> Self {
        Self {
            generation,
            meta: std::sync::Arc::downgrade(meta),
            db: std::sync::Arc::downgrade(db),
            video: video.to_owned(),
            profile,
        }
    }
    pub(crate) fn matches(
        &self,
        generation: u64,
        meta: &std::sync::Arc<M>,
        video: &str,
        db: &std::sync::Arc<D>,
        profile: i32,
    ) -> bool {
        self.generation == generation
            && self.video == video
            && self.profile == profile
            && self.meta.ptr_eq(&std::sync::Arc::downgrade(meta))
            && self.db.ptr_eq(&std::sync::Arc::downgrade(db))
    }
}

/// Snapshot witness is for identity checking only; the caller acts on the current row.
/// The expected immutable value can be shared by sibling visual event handlers.
pub(crate) struct RowWitness<T> {
    index: usize,
    expected: std::sync::Arc<T>,
}
impl<T> Clone for RowWitness<T> {
    fn clone(&self) -> Self {
        Self {
            index: self.index,
            expected: self.expected.clone(),
        }
    }
}
impl<T: PartialEq> RowWitness<T> {
    pub(crate) fn new(index: usize, snapshot: T) -> Self {
        Self {
            index,
            expected: std::sync::Arc::new(snapshot),
        }
    }
    pub(crate) fn index(&self) -> usize {
        self.index
    }
    pub(crate) fn current<'a>(
        &self,
        rows: &'a [T],
        loading: bool,
        menu: Option<usize>,
        require_menu: bool,
    ) -> Option<&'a T> {
        if loading || (require_menu && menu != Some(self.index)) {
            return None;
        }
        rows.get(self.index).filter(|row| *row == self.expected.as_ref())
    }
}

pub(crate) fn filter_present<'a>(
    selected: Option<&str>,
    mut available: impl Iterator<Item = &'a str>,
    loading: bool,
) -> bool {
    !loading && selected.is_none_or(|key| available.any(|name| name == key))
}
