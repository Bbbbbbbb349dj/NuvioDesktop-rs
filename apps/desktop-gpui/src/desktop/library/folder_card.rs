//! The folders of a collection as cards (`HomeCollectionRowSection.kt`, `CollectionFolderCard`).
use super::super::{motion, poster_card, shell, spatial, view::home_shelf};
use super::*;
use gpui::{ElementId, ObjectFit, RenderImage, SharedString, canvas};
use nuvio_net::ImageCache;
use std::{cell::RefCell, rc::Rc};

const TEXT: f32 = 1.08;
const GAP: f32 = 10.;
/// Larger moving covers stay still: every picture of one is kept in memory while it plays.
const LARGEST: usize = 8 * 1024 * 1024;
const KEPT: usize = 2;

/// A moving cover by its address; it has no picture while it is on its way or when it has none.
type Cover = (String, Option<Arc<RenderImage>>);

/// The moving covers that played last.
#[derive(Clone, Default)]
pub(in crate::desktop) struct Covers(Rc<RefCell<Vec<Cover>>>);
impl Covers {
    fn get(&self, url: &str) -> Option<Arc<RenderImage>> {
        let covers = self.0.borrow();
        covers.iter().find(|(known, _)| known == url)?.1.clone()
    }
    fn load(&self, url: String, cache: ImageCache, cx: &mut gpui::App) {
        let mut covers = self.0.borrow_mut();
        if covers.iter().any(|(known, _)| *known == url) {
            return;
        }
        if covers.len() >= KEPT
            && let (_, Some(old)) = covers.remove(0)
        {
            cx.defer(move |cx| cx.drop_image(old, None));
        }
        covers.push((url.clone(), None));
        let (weak, svg) = (Rc::downgrade(&self.0), cx.svg_renderer());
        let address = url.clone();
        let read = rt().spawn(async move {
            let file = cache.get(&address).await.ok()?;
            let format = match file.bytes.get(..4)? {
                b"GIF8" => gpui::ImageFormat::Gif,
                b"RIFF" => gpui::ImageFormat::Webp,
                _ => return None,
            };
            (file.bytes.len() <= LARGEST).then_some(())?;
            let decode = move || gpui::Image::from_bytes(format, file.bytes).to_image_data(svg);
            tokio::task::spawn_blocking(decode).await.ok()?.ok()
        });
        cx.spawn(async move |cx| {
            let picture = read.await.ok().flatten();
            let Some(covers) = weak.upgrade() else { return };
            cx.update(|cx| {
                if let Some(cover) = covers.borrow_mut().iter_mut().find(|(known, _)| *known == url) {
                    cover.1 = picture;
                    cx.refresh_windows();
                }
            });
        })
        .detach();
    }
}

fn given(url: Option<&String>) -> Option<&str> {
    url.map(|url| url.trim()).filter(|url| !url.is_empty())
}

/// `collectionFolderCardLayers`: the still cover, and the moving one with whether it always plays.
fn layers(folder: &CollectionFolder) -> (Option<&str>, Option<(&str, bool)>) {
    let still = given(folder.cover_image_url.as_ref());
    let moving = given(folder.focus_gif_url.as_ref()).filter(|_| folder.mobile_focus_gif_enabled);
    (still, moving.map(|url| (url, still.is_none())))
}

/// `collectionFolderCardSize`: as wide as the shelf's posters, or as its wide cards.
fn size(shape: &str, poster: i32, landscape: bool) -> (f32, f32) {
    let base = (poster as f32 * 1.4).round();
    let shape = shape.to_ascii_lowercase();
    match shape.as_str() {
        _ if landscape => (base * 180. / 110., 1.77),
        "landscape" | "wide" => (base * 180. / 110., 1.77),
        "square" => (base, 1.),
        _ => (base, 0.675),
    }
}

pub(super) fn cards(c: &Collection, key: usize, pad: f32, a: &Desktop, cx: &Context<Player>) -> Div {
    let mut cards = div().flex().items_start().gap(px(GAP)).px(px(pad));
    for (i, folder) in c.folders.iter().enumerate() {
        let card = card(c, folder, (key, i), a, cx);
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let card = tmdb_fixture_probe(card, &format!("folder-{i}"));
        cards = cards.child(card);
    }
    let cards = if matches!(a.page, Page::Section(Section::Home)) {
        home_shelf(
            ("collection-shelf", key),
            super::super::home_scroll::ShelfKey::Collection(c.id.clone()),
            cards,
            pad,
            a,
            cx,
        )
    } else {
        cards.id(("collection-shelf", key)).overflow_x_scroll()
    };
    div().child(cards)
}

fn card(
    c: &Collection,
    folder: &CollectionFolder,
    place: (usize, usize),
    a: &Desktop,
    cx: &Context<Player>,
) -> gpui::Stateful<Div> {
    let style = a.data.as_ref().map(|d| &d.poster);
    let (width, ratio) = size(
        &folder.tile_shape,
        style.map_or(126, |style| style.width_dp),
        style.is_some_and(|style| style.catalog_landscape_mode_enabled),
    );
    let height = width / ratio;
    let radius = style.map_or(12., |style| style.corner_radius_dp.clamp(0, 32) as f32);
    let palette = shell::colors(a);
    let key = format!("folder:{}:{}:{}", place.0, c.id, folder.id);
    let (grown, growing) = a.hovers.share(&key, cx);
    let growth = poster_card::GROWTH * grown / 2.;
    let mut cover = div()
        .absolute()
        .left(px(-width * growth))
        .right(px(-width * growth))
        .top(px(-height * growth))
        .bottom(px(-height * growth))
        .rounded(px(radius))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(palette.background_card.to_rgb_u32()));
    let (still, moving) = layers(folder);
    let cache = a.data.as_ref().and_then(|d| d.images.clone());
    if let Some((cache, url)) = cache.clone().zip(still) {
        let picture = a.artwork.panel(cache, url.to_owned(), 512, radius);
        cover = cover.child(picture.absolute().inset_0().size_full());
    } else if moving.is_none() {
        let emoji = given(folder.cover_emoji.as_ref());
        let sign = emoji.map_or_else(
            || {
                let sign = folder.title.chars().take(2).collect::<String>().to_uppercase();
                div()
                    .text_size(px(24. * TEXT))
                    .text_color(rgb(0x969ca3))
                    .child(sign)
            },
            |emoji| div().text_size(px(36. * TEXT)).child(emoji.to_owned()),
        );
        cover = cover.child(sign);
    }
    if let Some((cache, (url, _))) = cache.zip(moving.filter(|(_, always)| *always || grown > 0.)) {
        cover = match a.covers.get(url) {
            Some(picture) => cover.child(
                gpui::img(picture)
                    .id("moving-cover")
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(ObjectFit::Cover),
            ),
            None => {
                let (covers, url) = (a.covers.clone(), url.to_owned());
                cover.child(
                    canvas(
                        |_, _, _| (),
                        move |_, (), _, cx| {
                            covers.load(url, cache, cx);
                        },
                    )
                    .absolute()
                    .size_0(),
                )
            }
        };
    }
    cover = cover
        .children(poster_card::depth(
            a,
            radius,
            a.data.as_ref().is_some_and(|d| d.card_depth.posters_enabled),
        ))
        .child(
            a.spatial
                .ring(key.clone(), radius, palette.focus_ring.to_rgb_u32()),
        );
    let (collection, target) = (c.clone(), folder.clone());
    let open = move |v: &mut Player, cx: &mut Context<Player>| {
        v.open_collection_folder(collection.clone(), target.clone(), cx)
    };
    let clicked = open.clone();
    let card = div()
        .id((
            SharedString::from(format!("collection-folder-{}", place.0)),
            place.1,
        ))
        .w_full()
        .flex()
        .flex_col()
        .gap(px(6.))
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(folder.title.clone())
        .tab_index(0)
        .child(div().relative().w_full().h(px(height)).child(cover))
        .when(!folder.hide_title, |card| {
            card.child(
                div()
                    .text_size(px(14. * TEXT))
                    .line_height(px(20. * TEXT))
                    .truncate()
                    .child(folder.title.clone()),
            )
        })
        .on_click(cx.listener(move |v, _, _, cx| clicked(v, cx)));
    let card = spatial::bare_target(card, key.clone(), a, cx, open);
    let frame = ElementId::from((SharedString::from(key.clone()), 0_usize));
    div()
        .id(frame)
        .flex_none()
        .w(px(width))
        .on_hover(cx.listener(move |v, over: &bool, _, cx| {
            v.app().hovers.enter(&key, *over);
            cx.notify();
        }))
        .children(motion::next_frame(growing))
        .child(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(still: Option<&str>, moving: Option<&str>, plays: bool) -> CollectionFolder {
        let raw = serde_json::json!({
            "id": "f", "title": "Folder", "coverImageUrl": still, "focusGifUrl": moving,
            "mobileFocusGifEnabled": plays,
        });
        serde_json::from_value(raw).unwrap()
    }

    #[test]
    fn the_moving_cover_plays_over_the_still_one() {
        assert_eq!(
            layers(&folder(Some("a.png"), Some("b.gif"), true)),
            (Some("a.png"), Some(("b.gif", false)))
        );
        assert_eq!(
            layers(&folder(None, Some("b.gif"), true)),
            (None, Some(("b.gif", true)))
        );
        assert_eq!(layers(&folder(Some("a.png"), Some("b.gif"), false)).1, None);
        assert_eq!(layers(&folder(Some(" "), Some(""), true)), (None, None));
    }

    #[test]
    fn a_card_has_the_size_of_its_shelf() {
        assert_eq!(size("POSTER", 126, false), (176., 0.675));
        assert_eq!(size("square", 126, false), (176., 1.));
        assert_eq!(size("wide", 126, false), (288., 1.77));
        assert_eq!(size("poster", 126, true), (288., 1.77));
    }
}
