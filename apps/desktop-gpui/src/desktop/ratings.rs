//! What other services think of a title (`DetailRatingsRow.svelte`).
use gpui::{App, Div, FontWeight, ObjectFit, div, img, prelude::*, px, rgb};
use nuvio_core::meta::MetaExternalRating;

const TEXT: f32 = 1.08;
/// The yellow of IMDb's own rating.
const IMDB: u32 = 0xf5c518;

#[derive(Clone, Copy)]
enum Scale {
    Decimal,
    Whole,
    Percent,
}
impl Scale {
    fn show(self, value: f64) -> String {
        match self {
            Self::Decimal => format!("{:.1}", (value * 10.).round() / 10.),
            Self::Whole => format!("{:.0}", value.round()),
            Self::Percent => format!("{:.0}%", value.round()),
        }
    }
}

struct Service {
    key: &'static str,
    name: &'static str,
    /// Without a logo in this repository the service goes by its name.
    logo: Option<(&'static str, f32)>,
    color: u32,
    scale: Scale,
}

fn service(source: &str) -> Option<Service> {
    let (key, name, logo, color, scale) = match source {
        "imdb" => (
            "source_imdb",
            "IMDb",
            Some(("rating-imdb.png", 30.)),
            IMDB,
            Scale::Decimal,
        ),
        "tmdb" => (
            "source_tmdb",
            "TMDB",
            Some(("rating-tmdb.png", 16.)),
            0x01b4e4,
            Scale::Whole,
        ),
        "trakt" => (
            "source_trakt",
            "Trakt",
            Some(("rating-trakt.png", 16.)),
            0xed1c24,
            Scale::Whole,
        ),
        "letterboxd" => (
            "source_letterboxd",
            "Letterboxd",
            Some(("rating-letterboxd.png", 16.)),
            0x00e054,
            Scale::Decimal,
        ),
        "metacritic" => (
            "source_metacritic",
            "Metacritic",
            Some(("rating-metacritic.png", 16.)),
            0xffcc33,
            Scale::Whole,
        ),
        "mal" => ("source_mal", "MyAnimeList", None, 0x2e51a2, Scale::Decimal),
        "tomatoes" => (
            "source_rotten_tomatoes",
            "Rotten Tomatoes",
            None,
            0xfa320a,
            Scale::Percent,
        ),
        "audience" => (
            "rating_audience_score",
            "Audience Score",
            None,
            0xfa320a,
            Scale::Percent,
        ),
        _ => return None,
    };
    Some(Service {
        key,
        name,
        logo,
        color,
        scale,
    })
}

fn logo(path: &'static str, width: f32) -> impl IntoElement {
    img(path)
        .flex_none()
        .w(px(width))
        .h(px(16.))
        .object_fit(ObjectFit::Contain)
}

/// IMDb's logo with its rating (`HeroImdbRating`).
pub(super) fn imdb(rating: String) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .text_color(rgb(IMDB))
        .child(logo("rating-imdb.png", 30.))
        .child(rating)
}

/// The ratings in the order they come in.
pub(super) fn row(ratings: &[MetaExternalRating], cx: &App) -> Div {
    let entries = ratings.iter().filter_map(|rating| {
        let service = service(&rating.source)?;
        let mark = match service.logo {
            Some((path, width)) => logo(path, width).into_any_element(),
            None => div()
                .text_size(px(12. * TEXT))
                .child(crate::locale::tr(cx, service.key, service.name))
                .into_any_element(),
        };
        let value = div()
            .text_size(px(14. * TEXT))
            .line_height(px(20. * TEXT))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(service.color))
            .child(service.scale.show(rating.value));
        let entry = div().flex().flex_none().items_center().gap(px(4.));
        Some(entry.child(mark).child(value))
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(14.))
        .children(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_service_keeps_its_own_scale() {
        let show = |source, value| service(source).unwrap().scale.show(value);
        assert_eq!(show("imdb", 7.449), "7.4");
        assert_eq!(show("letterboxd", 4.), "4.0");
        assert_eq!(show("metacritic", 81.5), "82");
        assert_eq!(show("tomatoes", 93.), "93%");
        assert!(service("other").is_none());
    }
}
