//! The mouse wheel, as Compose has it on a desktop: a notch moves a list by a part of what the list
//! shows (`WindowsWinUIConfig`), and the list goes there at an even pace (`MouseWheelScrollingLogic`).
//! GPUI goes on by lines of text, at once.
use super::{frame_clock, spatial::Spatial};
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
/// What Windows makes of a notch.
const NOTCH: f32 = 3.;
/// `AnimationThreshold`: this much of the way is done at once.
const JUMP: f32 = 6.;
/// `MaxAnimationDuration`. A shorter way takes a millisecond for each pixel (`AnimationSpeed`).
const LONGEST: f32 = 100.;

/// The way from the last notch on.
struct Run {
    since: Instant,
    length: Duration,
    /// What was to go at its start, without the jump.
    from: Point<f32>,
}

#[derive(Default)]
struct Way {
    /// What is still to go.
    left: Point<f32>,
    at: Point<Pixels>,
    modifiers: Modifiers,
    run: Option<Run>,
}
impl Way {
    /// Another notch. What was still to go is added to it.
    fn add(&mut self, by: Point<f32>, now: Instant) {
        self.left = point(self.left.x + by.x, self.left.y + by.y);
        let far = self.left.x.abs().max(self.left.y.abs());
        let rest = (1. - JUMP / far.max(JUMP)).max(0.);
        self.run = Some(Run {
            since: now,
            length: Duration::from_millis((far * rest).round().min(LONGEST) as u64),
            from: point(self.left.x * rest, self.left.y * rest),
        });
    }
    /// The next part of the way, and whether that is all of it.
    fn go(&mut self, now: Instant) -> (Point<f32>, bool) {
        let Some(run) = &self.run else {
            return (std::mem::take(&mut self.left), true);
        };
        let gone = now.saturating_duration_since(run.since);
        if gone >= run.length {
            self.run = None;
            return (std::mem::take(&mut self.left), true);
        }
        let rest = 1. - gone.as_secs_f32() / run.length.as_secs_f32();
        let left = point(run.from.x * rest, run.from.y * rest);
        let part = point(self.left.x - left.x, self.left.y - left.y);
        self.left = left;
        (part, false)
    }
}

/// How far a notch moves a list of this height.
pub(super) fn notch(height: f32) -> f32 {
    height * NOTCH / LINES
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
                        let started = way.run.is_none();
                        way.add(point(step(lines.x), step(lines.y)), frame_clock::now());
                        way.at = event.position;
                        way.modifiers = keys;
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
        frame_clock::begin();
        let (event, done) = {
            let mut way = self.0.borrow_mut();
            if still {
                way.run = None;
            }
            let (part, done) = way.go(frame_clock::now());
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

    const FRAME: Duration = Duration::from_micros(16_667);

    #[test]
    fn a_notch_goes_at_an_even_pace_and_ends_where_it_should() {
        let (mut way, start) = (Way::default(), Instant::now());
        way.add(point(0., -120.), start);
        let mut parts = Vec::new();
        for n in 1.. {
            let (part, done) = way.go(start + FRAME * n);
            parts.push(part.y);
            if done {
                break;
            }
        }
        assert!((parts.iter().sum::<f32>() + 120.).abs() < 0.001);
        // 6 at once, and 114 in 100 ms: 19 in each frame.
        assert!(parts.len() == 6 || parts.len() == 7);
        assert!((parts[0] + 25.).abs() < 0.01);
        assert!(parts[1..5].iter().all(|part| (part + 19.).abs() < 0.01));
        assert!(way.run.is_none() && way.left == point(0., 0.));
    }

    #[test]
    fn notches_add_up_and_a_small_one_is_done_at_once() {
        let (mut way, start) = (Way::default(), Instant::now());
        way.add(point(0., -120.), start);
        way.go(start + FRAME);
        way.add(point(0., -120.), start + FRAME);
        assert!((way.left.y + 215.).abs() < 0.01);
        assert_eq!(way.run.as_ref().unwrap().length, Duration::from_millis(100));
        way.add(point(0., 175.), start + FRAME);
        assert_eq!(way.run.as_ref().unwrap().length, Duration::from_millis(34));
        let mut small = Way::default();
        small.add(point(0., 5.), start);
        assert_eq!(small.go(start), (point(0., 5.), true));
    }
}
