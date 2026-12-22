use super::*;
use nuvio_core::meta_screen::{
    EpisodeRatingsVisibility as Ratings, MetaEpisodeCardStyle as Style, MetaScreenBackgroundMode as Mode,
    MetaScreenSectionKey as K, MetaScreenSettingsChange as Change,
};
pub(super) fn screen(mut p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    let Some(d) = a.data.as_ref() else { return p };
    let s = &d.meta_screen;
    p = p.child(muted(crate::locale::resource(
        cx,
        "settings_meta_background_mode",
        "Background",
    )));
    let mut modes = row().flex_wrap();
    for (i, (mode, label)) in [
        (Mode::Normal, "Normal"),
        (Mode::Cinematic, "Cinematic"),
        (Mode::DominantColor, "Dominant color"),
    ]
    .into_iter()
    .enumerate()
    {
        modes = modes.child(button(
            ("details-mode", i),
            format!("{}{}", if s.background_mode == mode { "✓ " } else { "" }, label),
            cx,
            move |v, cx| apply(v, Change::BackgroundMode { mode }, cx),
        ))
    }
    p = p.child(modes).child(toggle(
        "details-rating",
        "Overall ratings",
        "Show the title's ratings in Details",
        s.show_overall_ratings,
        cx,
        |enabled, v, cx| apply(v, Change::ShowOverallRatings { enabled }, cx),
    ));
    p = p.child(muted(crate::locale::resource(
        cx,
        "settings_meta_episode_cards",
        "Episode cards",
    )));
    let mut styles = row();
    for (i, (style, label)) in [(Style::Horizontal, "Horizontal"), (Style::List, "List")]
        .into_iter()
        .enumerate()
    {
        styles = styles.child(button(
            ("episode-style", i),
            format!(
                "{}{}",
                if s.episode_card_style == style { "✓ " } else { "" },
                label
            ),
            cx,
            move |v, cx| apply(v, Change::EpisodeCardStyle { style }, cx),
        ));
    }
    p = p.child(styles).child(toggle(
        "details-episode-spoilers",
        "Blur unwatched episodes",
        "Conceal artwork before watching",
        s.blur_unwatched_episodes,
        cx,
        |enabled, v, cx| apply(v, Change::BlurUnwatchedEpisodes { enabled }, cx),
    ));
    let mut ratings = row().flex_wrap();
    for (i, (visibility, label)) in [
        (Ratings::ShowAll, "Show episode ratings"),
        (Ratings::HideUnwatchedEpisodes, "Only watched"),
        (Ratings::HideEpisodes, "Hide episode ratings"),
    ]
    .into_iter()
    .enumerate()
    {
        ratings = ratings.child(button(
            ("episode-rating", i),
            format!(
                "{}{}",
                if s.episode_ratings_visibility == visibility {
                    "✓ "
                } else {
                    ""
                },
                label
            ),
            cx,
            move |v, cx| apply(v, Change::EpisodeRatingsVisibility { visibility }, cx),
        ));
    }
    p = p.child(ratings).child(muted(crate::locale::resource(
        cx,
        "settings_meta_section_sections",
        "Sections",
    )));
    for (key, label) in [
        (K::Episodes, "Episodes"),
        (K::Cast, "Cast"),
        (K::Production, "Production"),
        (K::Collection, "Collections"),
        (K::MoreLikeThis, "More like this"),
        (K::Details, "Additional info"),
    ] {
        p = p.child(toggle(
            key.name(),
            label,
            "Visible on the title's Details page",
            s.is_enabled(key),
            cx,
            move |enabled, v, cx| apply(v, Change::Enabled { key, enabled }, cx),
        ));
    }
    p
}
fn apply(v: &mut Player, change: Change, cx: &mut Context<Player>) {
    let Some(d) = v.app().data.clone() else { return };
    v.job(async move { d.edit_meta(change) }, cx, |v, next, _| {
        if let Some(d) = v.app().data.as_mut() {
            d.meta_screen = next
        }
    });
}
