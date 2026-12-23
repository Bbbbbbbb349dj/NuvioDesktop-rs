//! What stands near the window. Home, Search and Library can have dozens of rows with hundreds of
//! cards each, of which only those are drawn; room of the same size stands for the others.
use gpui::{Canvas, Div, ScrollHandle, canvas, div, prelude::*, px};
use std::{cell::RefCell, collections::HashMap, ops::Range, rc::Rc};

/// How far beyond the window's edge cards and rows are drawn: about four posters, or two rows. The
/// release keeps 360 dp ahead of the page (`LazyLayoutCacheWindow`); the arrows need the next row too.
const BEYOND: f32 = 750.;
/// The cards of a row that are drawn, and the room before and after them.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Part {
    pub(super) cards: Range<usize>,
    pub(super) before: f32,
    pub(super) after: f32,
}

/// Which cards of these widths, `gap` apart after `pad`, stand near a window that is `width` wide,
/// for a row scrolled by `offset`.
pub(super) fn cards(
    offset: f32,
    width: f32,
    (pad, gap): (f32, f32),
    widths: impl IntoIterator<Item = f32>,
) -> Part {
    let (from, to) = (offset - BEYOND, offset + width + BEYOND);
    let mut part = Part {
        cards: 0..0,
        before: 0.,
        after: 0.,
    };
    let mut left = pad;
    for (i, card) in widths.into_iter().enumerate() {
        let next = left + card + gap;
        if left + card < from {
            part.cards = i + 1..i + 1;
            part.before = next - pad;
        } else if left <= to {
            part.cards.end = i + 1;
        } else {
            part.after += card + gap;
        }
        left = next;
    }
    part
}

/// A row, by where its content is kept: other content has another place.
pub(super) type RowKey = (usize, usize);

/// What the height of every row depends on: the width of the posters, whether they are wide and whether
/// they have no names.
pub(super) type Look = (i32, bool, bool);

#[derive(Default)]
struct Known {
    /// Where the first row begins on the page.
    top: f32,
    /// What the heights below were measured with.
    look: Look,
    heights: HashMap<RowKey, f32>,
}

/// How tall the rows of a page are, once they were drawn.
#[derive(Clone, Default)]
pub(super) struct Rows(Rc<RefCell<Known>>);

/// Goes down the rows of a frame.
pub(super) struct Walk {
    rows: Rows,
    page: ScrollHandle,
    /// Where the next row begins, and the room between two.
    at: f32,
    gap: f32,
    first: bool,
    /// The part of the page that is drawn.
    near: Range<f32>,
    /// The heights of the rows in this frame.
    heights: HashMap<RowKey, f32>,
}

impl Rows {
    /// Goes down the rows of a page that are `gap` apart. `ahead` is where the page is on its way to:
    /// the arrows go on from there, faster than it scrolls.
    pub(super) fn walk(&self, page: &ScrollHandle, ahead: Option<f32>, look: Look, gap: f32) -> Walk {
        let mut known = self.0.borrow_mut();
        if known.look != look {
            known.look = look;
            known.heights.clear();
        }
        let height = f32::from(page.bounds().size.height);
        let at = -f32::from(page.offset().y);
        let ahead = ahead.unwrap_or(at);
        Walk {
            rows: self.clone(),
            page: page.clone(),
            at: known.top,
            gap,
            first: true,
            near: at.min(ahead) - BEYOND..at.max(ahead) + height + BEYOND,
            heights: std::mem::take(&mut known.heights),
        }
    }
}

impl Walk {
    /// The row, or its room while it is far from the window. One that was never drawn is.
    pub(super) fn row(&mut self, key: RowKey, draw: impl FnOnce() -> Option<Div>) -> Option<Div> {
        let known = self.heights.get(&key).copied();
        let far = known.filter(|height| self.at + height < self.near.start || self.at > self.near.end);
        let row = match far {
            Some(height) => {
                self.rows.0.borrow_mut().heights.insert(key, height);
                div().flex_none().w_full().h(px(height))
            }
            None => draw()?.child(self.rows.measure(key, known)),
        };
        self.at += known.unwrap_or(0.) + self.gap;
        if std::mem::take(&mut self.first) {
            return Some(row.relative().child(self.rows.begin(self.page.clone())));
        }
        Some(row.relative())
    }
}

impl Rows {
    fn measure(&self, key: RowKey, known: Option<f32>) -> Canvas<()> {
        let rows = self.clone();
        // It stays known when the frame is given up before it is painted.
        if let Some(height) = known {
            rows.0.borrow_mut().heights.insert(key, height);
        }
        canvas(
            |_, _, _| (),
            move |bounds, (), _, _| {
                let height = f32::from(bounds.size.height);
                rows.0.borrow_mut().heights.insert(key, height);
            },
        )
        .absolute()
        .inset_0()
    }
    /// Learns where the rows begin, and draws again with that when it is somewhere else.
    fn begin(&self, page: ScrollHandle) -> Canvas<()> {
        let rows = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let top = f32::from(bounds.origin.y - page.bounds().origin.y - page.offset().y);
                let before = std::mem::replace(&mut rows.0.borrow_mut().top, top);
                if (before - top).abs() > 1. {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_draws_the_cards_near_the_window_only() {
        let row = |offset| cards(offset, 1200., (28., 10.), std::iter::repeat_n(176., 255));
        let start = row(0.);
        assert_eq!((start.cards.clone(), start.before), (0..11, 0.));
        let all = 255. * 186.;
        for offset in [0., 1_888., 20_000., all] {
            let part = row(offset);
            let drawn = part.cards.len() as f32 * 186.;
            assert_eq!(part.before + drawn + part.after, all, "{offset}");
            assert!(part.cards.len() < 18);
            // All that is on screen is there.
            assert!(part.before + 28. <= offset.max(28.));
        }
        // Further than its end, as after a row has become shorter.
        let beyond = row(99_999.);
        assert_eq!((beyond.cards, beyond.before, beyond.after), (255..255, all, 0.));
        assert_eq!(cards(0., 1200., (28., 10.), [176.; 3]).cards, 0..3);
        assert_eq!(cards(0., 1200., (28., 10.), []).cards, 0..0);
    }

    #[test]
    fn cards_of_different_widths_keep_their_places() {
        let widths = [288., 176., 288., 176., 288., 176., 288., 176., 288., 176.];
        let part = cards(1_800., 400., (28., 10.), widths);
        let left = |n: usize| 28. + widths[..n].iter().map(|w| w + 10.).sum::<f32>();
        assert_eq!(part.before + 28., left(part.cards.start));
        assert!(left(part.cards.start) + widths[part.cards.start] >= 1_050.);
    }

    #[test]
    fn a_row_far_from_the_window_is_only_room() {
        let rows = Rows::default();
        let page = ScrollHandle::new();
        let look = (126, false, true);
        rows.0.borrow_mut().look = look;
        rows.0.borrow_mut().top = 700.;
        rows.0.borrow_mut().heights = (0..10).map(|n| ((n, 0), 400.)).collect();
        let drawn = |ahead, look| {
            let mut walk = rows.walk(&page, ahead, look, 18.);
            let mut drawn = Vec::new();
            for n in 0..10 {
                walk.row((n, 0), || {
                    drawn.push(n);
                    Some(div())
                });
            }
            drawn
        };
        // The rows begin at 700 and are 418 apart; without a window only `BEYOND` counts.
        assert_eq!(drawn(None, look), [0]);
        assert_eq!(drawn(Some(1_000.), look), [0, 1, 2]);
        page.set_offset(gpui::point(px(0.), px(-2_000.)));
        assert_eq!(drawn(None, look), [1, 2, 3, 4]);
        // With another look they have other heights.
        assert_eq!(drawn(None, (200, false, true)).len(), 10);
    }
}
