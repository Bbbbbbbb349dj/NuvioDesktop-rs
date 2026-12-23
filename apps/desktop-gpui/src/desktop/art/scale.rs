//! Makes pictures smaller and larger without steps in their lines. `thumbnail` of `image` takes the
//! nearest pixel when it makes one larger, by up to twice, and a title's logo has 500.
use image::{DynamicImage, RgbaImage, imageops::FilterType};

/// The size of a picture that fits in `room`, whatever its own size is.
pub(super) fn fit((width, height): (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let by = (f64::from(room.0) / f64::from(width.max(1))).min(f64::from(room.1) / f64::from(height.max(1)));
    let to = |side: u32| ((f64::from(side) * by).round() as u32).max(1);
    (to(width), to(height))
}

/// What is clear has a color too, which must not get into the edges: it is taken out before and put
/// back after.
fn colors_by_alpha(picture: &mut RgbaImage, change: impl Fn(u32, u32) -> u32) {
    for pixel in picture.pixels_mut() {
        let alpha = u32::from(pixel.0[3]);
        for color in &mut pixel.0[..3] {
            *color = change(u32::from(*color), alpha).min(255) as u8;
        }
    }
}

pub(super) fn scaled(picture: DynamicImage, (width, height): (u32, u32)) -> RgbaImage {
    let from = (picture.width(), picture.height());
    if from == (width, height) {
        return picture.into_rgba8();
    }
    let clear = picture.color().has_alpha();
    let mut picture = if clear {
        let mut picture = picture.into_rgba8();
        colors_by_alpha(&mut picture, |color, alpha| (color * alpha + 127) / 255);
        DynamicImage::from(picture)
    } else {
        DynamicImage::from(picture.into_rgb8())
    };
    // Most of a much larger picture goes the quick way, down to twice the size.
    let near = (width.saturating_mul(2), height.saturating_mul(2));
    if from.0 > near.0 && from.1 > near.1 {
        picture = picture.thumbnail_exact(near.0, near.1);
    }
    let larger = width > from.0 || height > from.1;
    let filter = if larger {
        FilterType::CatmullRom
    } else {
        FilterType::Lanczos3
    };
    let mut picture = picture.resize_exact(width, height, filter).into_rgba8();
    if clear {
        colors_by_alpha(&mut picture, |color, alpha| {
            (color * 255 + alpha / 2) / alpha.max(1)
        });
    }
    picture
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn a_picture_fits_its_room_and_keeps_its_shape() {
        assert_eq!(fit((500, 80), (742, 159)), (742, 119));
        assert_eq!(fit((500, 400), (742, 160)), (200, 160));
        assert_eq!(fit((1_280, 720), (1_920, 1_920)), (1_920, 1_080));
        assert_eq!(fit((4_000, 1), (100, 100)), (100, 1));
    }

    /// A white slanted line on clear black, as in a logo.
    fn line(width: u32, height: u32) -> DynamicImage {
        let drawn = |x: u32, y: u32| {
            (f64::from(x) / f64::from(width) - f64::from(y) / f64::from(height)).abs() < 0.06
        };
        let pixel = |x, y| if drawn(x, y) { Rgba([255; 4]) } else { Rgba([0; 4]) };
        RgbaImage::from_fn(width, height, pixel).into()
    }

    #[test]
    fn a_line_stays_white_and_gets_no_steps() {
        for to in [(150, 60), (45, 18), (30, 12)] {
            let made = scaled(line(100, 40), to);
            assert_eq!(made.dimensions(), to);
            // Its edges are clear in part, and white all the same.
            let edges = || made.pixels().filter(|pixel| (40..215).contains(&pixel.0[3]));
            assert!(edges().count() as u32 > to.1 / 2, "{to:?}: {}", edges().count());
            assert!(
                edges().all(|pixel| pixel.0[..3].iter().all(|color| *color > 245)),
                "{to:?}"
            );
        }
    }
}
