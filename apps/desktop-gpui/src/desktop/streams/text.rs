//! Text as the release sets it: sizes in `sp`, which its desktop theme makes 8 % larger.
use super::super::{shell, *};
use gpui::{Div, Rgba, div, prelude::*, px, rgb};

/// The app's text scale over the release's `sp`.
const SP: f32 = 1.08;
const TEXT: u32 = 0xf5f7f8;
const MUTED: u32 = 0x969ca3;

/// Lines of `line` sp with letters of `size` sp.
pub(super) fn text(size: f32, line: f32) -> Div {
    div()
        .flex_none()
        .lines(size * SP, line * SP)
        .text_color(rgb(TEXT))
}

/// Text over a picture with its shadow, `down` below it (`Shadow(blurRadius = 4)`). GPUI has none for
/// text, so faint copies around it stand for the blur.
pub(super) fn shadowed(down: f32, draw: impl Fn() -> Div) -> Div {
    let around = [
        (0., -1.),
        (-1., 0.),
        (1., 0.),
        (0., 1.),
        (-1.5, 1.5),
        (1.5, 1.5),
        (0., 2.),
    ];
    let shadow = around.map(|(x, y)| {
        div()
            .absolute()
            .top(px(down + y))
            .left(px(x))
            .w_full()
            .opacity(0.22)
            .child(draw().text_color(rgb(0)))
    });
    div().relative().children(shadow).child(draw())
}

/// `onSurfaceVariant`.
pub(super) fn muted(alpha: f32) -> Rgba {
    faded(MUTED, alpha)
}
pub(super) fn bright(alpha: f32) -> Rgba {
    faded(TEXT, alpha)
}
/// `primary`, and what is written on it.
pub(super) fn accent(a: &Desktop) -> (Rgba, Rgba) {
    let palette = shell::colors(a);
    let color = |color: nuvio_core::theme::Rgba| rgb(color.to_rgb_u32());
    (color(palette.secondary), color(palette.on_secondary))
}
/// `surfaceVariant`.
pub(super) fn card(a: &Desktop, alpha: f32) -> Rgba {
    faded(shell::colors(a).background_card.to_rgb_u32(), alpha)
}
fn faded(color: u32, alpha: f32) -> Rgba {
    Rgba {
        a: alpha,
        ..rgb(color)
    }
}
