//! The mouse wheel, as Compose has it on a desktop: a notch moves a list by a part of what the list
//! shows (`WindowsWinUIConfig`), and the list glides there. GPUI goes on by lines of text, at once.
use super::spatial::Spatial;
use gpui::{
    App, Canvas, Modifiers, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, TouchPhase, Window,
    canvas, point, prelude::*, px,
};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

/// A line of the wheel is this part of the list's height.
const LINES: f32 = 20.;
/// The time in which two thirds of the way are done.
const PACE: Duration = Duration::from_millis(55);
/// The first and the longest frame it goes by.
const FRAME: Duration = Duration::from_millis(8);
const SLOWEST: Duration = Duration::from_millis(50);

#[derive(Default)]
struct Way {
    /// What is still to go.
    left: Point<f32>,
    at: Point<Pixels>,
    modifiers: Modifiers,
    /// When it last went on, while it does.
    since: Option<Instant>,
}
impl Way {
    /// Another notch. One the other way ends what was still to go.
    fn add(&mut self, by: Point<f32>) {
        let on = |left: f32, by: f32| if left * by < 0. { by } else { left + by };
        self.left = point(on(self.left.x, by.x), on(self.left.y, by.y));
    }
    /// The part of the way that `elapsed` does, and whether that is all of it.
    fn go(&mut self, elapsed: Duration) -> (Point<f32>, bool) {
        let share = 1. - (-elapsed.as_secs_f32() / PACE.as_secs_f32()).exp();
        let part = point(self.left.x * share, self.left.y * share);
        let rest = point(self.left.x - part.x, self.left.y - part.y);
        if rest.x.abs().max(rest.y.abs()) < 0.5 {
            return (std::mem::take(&mut self.left), true);
        }
        self.left = rest;
        (part, false)
    }
}

#[derive(Clone, Default)]
pub(super) struct Wheel(Rc<RefCell<Way>>);
impl Wheel {
    /// Takes the notches of the wheel over the whole window and gives its lists small steps instead.
    pub(super) fn area(&self, spatial: &Spatial) -> Canvas<()> {
        let (wheel, spatial) = (self.clone(), spatial.clone());
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    let ScrollDelta::Lines(lines) = event.delta else {
                        return;
                    };
                    let keys = event.modifiers;
                    if !phase.capture() || keys.control || keys.platform || keys.alt {
                        return;
                    }
                    cx.stop_propagation();
                    let height = spatial
                        .height_under(event.position)
                        .unwrap_or_else(|| window.viewport_size().height.into());
                    // It comes to rest on a whole pixel of the screen.
                    let scale = window.scale_factor();
                    let step = |lines: f32| (lines * height / LINES * scale).round() / scale;
                    let still = cx.reduce_motion();
                    let started = {
                        let mut way = wheel.0.borrow_mut();
                        way.add(point(step(lines.x), step(lines.y)));
                        way.at = event.position;
                        way.modifiers = keys;
                        let started = way.since.is_none();
                        way.since.get_or_insert_with(Instant::now);
                        started
                    };
                    if started {
                        let wheel = wheel.clone();
                        window.on_next_frame(move |window, cx| wheel.go(still, window, cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    fn go(self, still: bool, window: &mut Window, cx: &mut App) {
        let (event, done) = {
            let mut way = self.0.borrow_mut();
            let now = Instant::now();
            let since = way.since.unwrap_or(now);
            let elapsed = now.saturating_duration_since(since).clamp(FRAME, SLOWEST);
            let (part, done) = if still {
                (std::mem::take(&mut way.left), true)
            } else {
                way.go(elapsed)
            };
            way.since = (!done).then_some(now);
            let event = ScrollEvent {
                position: way.at,
                delta: ScrollDelta::Pixels(point(px(part.x), px(part.y))),
                modifiers: way.modifiers,
                touch_phase: TouchPhase::Moved,
                ..Default::default()
            };
            (event, done)
        };
        window.dispatch_event(PlatformInput::Scroll(event), cx);
        if !done {
            window.on_next_frame(move |window, cx| self.go(still, window, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_is_done_in_steps_that_add_up_to_it() {
        let mut way = Way::default();
        way.add(point(0., -120.));
        let (mut gone, mut frames) = (0., 0);
        loop {
            let (part, done) = way.go(Duration::from_millis(16));
            gone += part.y;
            frames += 1;
            if done {
                break;
            }
        }
        assert!((gone + 120.).abs() < 0.001 && (10..30).contains(&frames));
        assert_eq!(way.left, point(0., 0.));
    }

    #[test]
    fn notches_add_up_and_one_the_other_way_turns_at_once() {
        let mut way = Way::default();
        way.add(point(0., -120.));
        way.add(point(0., -120.));
        assert_eq!(way.left.y, -240.);
        way.add(point(0., 120.));
        assert_eq!(way.left.y, 120.);
    }
}
