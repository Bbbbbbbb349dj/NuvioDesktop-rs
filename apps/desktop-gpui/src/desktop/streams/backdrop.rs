//! The title's picture behind its sources (`StreamDestination.kt`). A window wider than 16:9 has it
//! at the left, and it fades into a color of its own under the list.
use super::super::{
    art::Pan,
    backdrop::{side_shade, stripes},
    details::backdrop_tint,
    shell, *,
};
use gpui::{Div, div, linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba};

/// `STREAM_RESULTS_WIDE_ASPECT`: a wider window crops the picture.
const CROPPED: f32 = 26. / 9.;
/// The side the list is on.
const LIST_SIDE: [(f32, f32); 6] = [
    (0., 0.),
    (0.14, 0.06),
    (0.38, 0.35),
    (0.66, 0.82),
    (0.88, 0.98),
    (1., 1.),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Frame {
    Window,
    /// The whole picture, or what covers this width of the window.
    Left {
        width: f32,
        whole: bool,
    },
}
fn frame(width: f32, height: f32) -> Frame {
    let aspect = width / height.max(1.);
    if aspect <= 16. / 9. {
        return Frame::Window;
    }
    let wide = height * 16. / 9. + (width - height * CROPPED).max(0.);
    Frame::Left {
        width: wide.min(width),
        whole: aspect <= CROPPED,
    }
}

/// How wide the side with the title is: over the whole picture once the window is twice as wide as
/// it is tall, and what the list leaves otherwise.
pub(super) fn title_width(width: f32, height: f32, left: f32) -> f32 {
    match frame(width, height) {
        Frame::Left { width: wide, .. } if width >= height * 2. => wide,
        _ => left,
    }
}

pub(super) fn view(m: &MetaDetails, a: &Desktop, (width, height): (f32, f32)) -> Div {
    let base = shell::colors(a).background.to_rgb_u32();
    let picture = m.background.as_ref().or(m.poster.as_ref());
    let cache = a.data.as_ref().and_then(|data| data.images.as_ref());
    let shown = cache.zip(picture);
    let frame = frame(width, height);
    let (wide, whole) = match frame {
        Frame::Window => (width, false),
        Frame::Left { width, whole } => (width, whole),
    };
    let art = shown.map(|(cache, url)| {
        let (cache, url) = (cache.clone(), url.clone());
        let art = if whole {
            a.artwork.whole(cache, url)
        } else {
            let pan = Pan {
                x: 0.,
                y: 0.,
                zoom: 1.,
                from_top: false,
            };
            a.artwork.banner(cache, url, pan, (0., height))
        };
        art.absolute().inset_0().size_full()
    });
    let layer = div().absolute().inset_0().overflow_hidden();
    let place = div().absolute().top_0().left_0().bottom_0().w(px(wide));
    if frame == Frame::Window {
        // From 20 to 60 % black.
        let shade = linear_gradient(
            180.,
            linear_color_stop(rgba(0x33), 0.),
            linear_color_stop(rgba(0x99), 1.),
        );
        let shade = div().absolute().inset_0().bg(shade);
        return layer.bg(rgb(base)).child(place.children(art)).child(shade);
    }
    let swatch = shown.and_then(|(_, url)| a.artwork.detail_swatch(url));
    let color = backdrop_tint(swatch, base);
    let side = side_shade(stripes(height, false, 1.), wide, color, &LIST_SIDE, 1.);
    let side = side.absolute().inset_0().size_full();
    layer.bg(rgb(color)).child(place.children(art).child(side))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_window_has_the_picture_at_its_left() {
        assert_eq!(frame(1_600., 900.), Frame::Window);
        let left = |width, whole| Frame::Left { width, whole };
        assert_eq!(frame(2_100., 900.), left(1_600., true));
        assert_eq!(frame(3_200., 900.), left(2_200., false));
        // The title is over the picture, which goes on under the list.
        assert_eq!(title_width(2_100., 900., 1_140.), 1_600.);
        assert_eq!(title_width(1_700., 900., 680.), 680.);
        assert_eq!(title_width(1_200., 900., 480.), 480.);
    }
}
