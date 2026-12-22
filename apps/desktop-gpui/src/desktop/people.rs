//! Native people, credits, production companies, networks and related collections.
use super::{
    view::{button, card, col, heading, input, muted, row},
    *,
};
use gpui::{Div, FontWeight, Role, div, px, rgb};
use nuvio_metadata::tmdb::{
    TmdbSettingsPatch,
    metadata::{PersonDetail, TmdbEntityBrowseData, TmdbEntityKind, TmdbEntityMediaType, TmdbEntityRailType},
};

#[derive(Clone)]
pub(super) enum Query {
    Person {
        id: i64,
        label: String,
        prefer_crew: bool,
    },
    Entity {
        id: i64,
        label: String,
        kind: TmdbEntityKind,
        source: String,
    },
    Collection {
        label: String,
        items: Arc<Vec<MetaPreview>>,
    },
}
impl Query {
    fn label(&self) -> &str {
        match self {
            Self::Person { label, .. } | Self::Entity { label, .. } | Self::Collection { label, .. } => label,
        }
    }
}

#[derive(Clone)]
enum Status {
    Loading,
    Person(Box<PersonDetail>),
    Entity(TmdbEntityBrowseData),
    Collection(Arc<Vec<MetaPreview>>),
    Unavailable(String),
}

#[derive(Clone)]
pub(super) struct BrowsePage {
    query: Query,
    status: Status,
}

impl Player {
    pub(super) fn open_people(&mut self, query: Query, cx: &mut Context<Self>) {
        self.start_people(query, true, cx)
    }
    fn start_people(&mut self, query: Query, push: bool, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.app().navigate(
            Page::People(Arc::new(BrowsePage {
                query: query.clone(),
                status: Status::Loading,
            })),
            push,
        );
        if let Query::Collection { items, .. } = &query {
            self.app().page = Page::People(Arc::new(BrowsePage {
                query: query.clone(),
                status: Status::Collection(items.clone()),
            }));
            cx.notify();
            return;
        }
        let job = query.clone();
        self.job(
            async move {
                let result = match &job {
                    Query::Person { id, prefer_crew, .. } => data
                        .person_metadata(*id, *prefer_crew)
                        .await
                        .map(|p| Status::Person(Box::new(p))),
                    Query::Entity {
                        id,
                        label,
                        kind,
                        source,
                    } => data
                        .entity_metadata(*kind, *id, source, label)
                        .await
                        .map(Status::Entity),
                    Query::Collection { items, .. } => Ok(Status::Collection(items.clone())),
                };
                Ok(result.unwrap_or_else(Status::Unavailable))
            },
            cx,
            move |v, status, cx| {
                v.app().page = Page::People(Arc::new(BrowsePage { query, status }));
                cx.notify()
            },
        );
    }

    fn next_entity_page(&mut self, index: usize, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        let Page::People(view) = a.page.clone() else {
            return;
        };
        let Query::Entity { id, kind, .. } = view.query else {
            return;
        };
        let Status::Entity(ref current) = view.status else {
            return;
        };
        let Some(rail) = current.rails.get(index) else {
            return;
        };
        if a.loading || !rail.has_more || rail.current_page >= 10 {
            return;
        }
        let (media, rail_type, page) = (rail.media_type, rail.rail_type, rail.current_page + 1);
        self.job(
            async move { data.entity_rail_page(kind, id, media, rail_type, page).await },
            cx,
            move |v, next, cx| {
                let Page::People(ref mut page_data) = v.app().page else {
                    return;
                };
                let Status::Entity(ref mut view) = Arc::make_mut(page_data).status else {
                    return;
                };
                let Some(rail) = view.rails.get_mut(index) else {
                    return;
                };
                let mut ids = rail
                    .items
                    .iter()
                    .map(|p| (p.kind.clone(), p.id.clone()))
                    .collect::<std::collections::BTreeSet<_>>();
                let before = rail.items.len();
                rail.items.extend(
                    next.items
                        .into_iter()
                        .filter(|p| ids.insert((p.kind.clone(), p.id.clone()))),
                );
                rail.current_page = page;
                rail.has_more = next.has_more && page < 10 && rail.items.len() > before;
                cx.notify()
            },
        );
    }

    pub(super) fn open_metadata_preferences(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let a = self.app();
        a.metadata_preferences = None;
        a.fields.metadata_key.clear();
        a.navigate(Page::MetadataPreferences, true);
        self.job(async move { data.metadata_preferences() }, cx, |v, prefs, cx| {
            v.app().metadata_preferences = Some(prefs);
            cx.notify()
        });
    }
    fn apply_metadata_patch(&mut self, patch: TmdbSettingsPatch, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        if !matches!(a.page, Page::MetadataPreferences) || a.loading {
            return;
        }
        self.job(
            async move { data.change_metadata_preferences(patch) },
            cx,
            |v, prefs, cx| {
                v.app().metadata_preferences = Some(prefs);
                cx.notify()
            },
        );
    }
    pub(super) fn save_metadata_key(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let value = std::mem::take(&mut a.fields.metadata_key);
        if value.trim().is_empty() {
            return;
        }
        a.fields.focus = None;
        self.apply_metadata_patch(
            TmdbSettingsPatch {
                api_key: Some(value.trim().to_owned()),
                ..Default::default()
            },
            cx,
        );
    }
}

pub(super) fn preferences(a: &Desktop, cx: &Context<Player>) -> Div {
    let mut surface = col()
        .max_w(px(680.))
        .gap_4()
        .child(heading("TMDB Enrichment"))
        .child(muted(
            "Use TMDB for cast, credits, company and network pages, recommendations and artwork.",
        ));
    if let Some(prefs) = &a.metadata_preferences {
        let enabled = prefs.enabled;
        surface = surface
            .child(button(
                "tmdb-enable",
                if enabled {
                    "TMDB enrichment: On"
                } else {
                    "TMDB enrichment: Off"
                },
                cx,
                move |v, cx| {
                    v.apply_metadata_patch(
                        TmdbSettingsPatch {
                            enabled: Some(!enabled),
                            ..Default::default()
                        },
                        cx,
                    )
                },
            ))
            .child(muted(format!(
                "Metadata language: {}",
                if prefs.language.is_empty() {
                    "Default"
                } else {
                    &prefs.language
                }
            )))
            .child(muted(if prefs.has_personal_key {
                "A personal key is saved for this profile."
            } else if prefs.has_bundled_key {
                "Using the bundled TMDB key."
            } else {
                "No TMDB API key is configured."
            }));
        surface = surface
            .child(input(
                Field::MetadataKey,
                "tmdb-secret",
                "Personal TMDB API key",
                a,
                cx,
            ))
            .child(
                row()
                    .child(button("tmdb-save", "Save key", cx, |v, cx| {
                        v.save_metadata_key(cx)
                    }))
                    .when(prefs.has_personal_key, |r| {
                        r.child(button("tmdb-clear", "Remove personal key", cx, |v, cx| {
                            v.apply_metadata_patch(
                                TmdbSettingsPatch {
                                    api_key: Some(String::new()),
                                    ..Default::default()
                                },
                                cx,
                            )
                        }))
                    }),
            );
    }
    surface
}

fn artwork(a: &Desktop, url: Option<&str>, edge: f32) -> Div {
    let square = div()
        .size(px(edge))
        .flex_none()
        .bg(rgb(0x262626))
        .rounded(px(18.))
        .overflow_hidden();
    square.when_some(
        a.data.as_ref().and_then(|d| d.images.as_ref()).zip(url),
        |s, (cache, url)| s.child(a.artwork.panel(cache.clone(), url.into(), 384, 18.).size_full()),
    )
}
fn shelf(title: &str, items: &[MetaPreview], index: usize, a: &Desktop, cx: &Context<Player>) -> Div {
    let mut cards = row().id(("metadata-rail", index)).overflow_x_scroll();
    for (i, p) in items.iter().take(200).enumerate() {
        cards = cards.child(card(
            ("metadata-card", index * 1000 + i),
            (&p.name, &p.kind, &p.id, p.poster.as_deref()),
            a,
            cx,
        ))
    }
    col()
        .child(
            div()
                .text_size(px(23.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .child(cards)
}
fn rail_title(media: TmdbEntityMediaType, rail: TmdbEntityRailType) -> &'static str {
    match (media, rail) {
        (TmdbEntityMediaType::Movie, TmdbEntityRailType::Popular) => "Popular movies",
        (TmdbEntityMediaType::Movie, TmdbEntityRailType::TopRated) => "Top-rated movies",
        (TmdbEntityMediaType::Movie, TmdbEntityRailType::Recent) => "Recent movies",
        (TmdbEntityMediaType::Tv, TmdbEntityRailType::Popular) => "Popular series",
        (TmdbEntityMediaType::Tv, TmdbEntityRailType::TopRated) => "Top-rated series",
        (TmdbEntityMediaType::Tv, TmdbEntityRailType::Recent) => "Recent series",
    }
}
pub(super) fn render(view: &BrowsePage, a: &Desktop, cx: &Context<Player>) -> Div {
    let mut page = col().w_full().gap(px(26.));
    match &view.status {
        Status::Loading => page
            .child(heading(view.query.label().to_owned()))
            .child(muted("Loading metadata…")),
        Status::Unavailable(reason) => {
            let query = view.query.clone();
            page.child(heading(view.query.label().to_owned()))
                .child(muted(reason.clone()))
                .child(
                    row()
                        .child(button("metadata-retry", "Try again", cx, move |v, cx| {
                            v.start_people(query.clone(), false, cx)
                        }))
                        .child(button("metadata-configure", "TMDB settings", cx, |v, cx| {
                            v.open_metadata_preferences(cx)
                        })),
                )
        }
        Status::Person(p) => {
            let mut labels = col().gap_1().child(heading(p.name.clone()));
            for detail in [&p.known_for, &p.place_of_birth, &p.birthday, &p.deathday]
                .into_iter()
                .flatten()
            {
                labels = labels.child(muted(detail.clone()))
            }
            page = page.child(
                row()
                    .gap(px(30.))
                    .child(artwork(a, p.profile_photo.as_deref(), 142.))
                    .child(labels),
            );
            if let Some(bio) = &p.biography {
                page = page.child(div().max_w(px(920.)).child(bio.clone()))
            }
            if !p.movie_credits.is_empty() {
                page = page.child(shelf("Movies", &p.movie_credits, 0, a, cx))
            }
            if !p.tv_credits.is_empty() {
                page = page.child(shelf("Series", &p.tv_credits, 1, a, cx))
            }
            if p.movie_credits.is_empty() && p.tv_credits.is_empty() {
                page = page.child(muted("No credits listed."))
            }
            page
        }
        Status::Entity(data) => {
            let h = &data.header;
            let mut labels = col().gap_1().child(heading(h.name.clone()));
            for detail in [&h.origin_country, &h.secondary_label].into_iter().flatten() {
                labels = labels.child(muted(detail.clone()))
            }
            page = page.child(
                row()
                    .gap(px(30.))
                    .child(artwork(a, h.logo.as_deref(), 124.))
                    .child(labels),
            );
            if let Some(desc) = &h.description {
                page = page.child(div().max_w(px(920.)).child(desc.clone()))
            }
            for (i, r) in data.rails.iter().enumerate() {
                if r.items.is_empty() {
                    continue;
                }
                page = page.child(shelf(rail_title(r.media_type, r.rail_type), &r.items, i, a, cx));
                if r.has_more && r.current_page < 10 {
                    page = page.child(button(("entity-more", i), "Load more", cx, move |v, cx| {
                        v.next_entity_page(i, cx)
                    }));
                }
            }
            page
        }
        Status::Collection(items) => page.child(heading(view.query.label().to_owned())).child(shelf(
            "Movies in this collection",
            items,
            0,
            a,
            cx,
        )),
    }
}

pub(super) fn entity_link(
    label: String,
    id: Option<i64>,
    kind: TmdbEntityKind,
    source: &str,
    index: usize,
    cx: &Context<Player>,
) -> Div {
    let Some(id) = id.filter(|id| *id > 0) else {
        return muted(label);
    };
    let query = Query::Entity {
        id,
        label: label.clone(),
        kind,
        source: source.into(),
    };
    div().child(
        div()
            .id(("metadata-entity", index))
            .role(Role::Button)
            .aria_label(label.clone())
            .tab_stop(true)
            .cursor_pointer()
            .text_color(rgb(0xf5f7f8))
            .hover(|s| s.underline())
            .child(label)
            .on_click(cx.listener(move |v, _, _, cx| v.open_people(query.clone(), cx))),
    )
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
impl BrowsePage {
    pub(super) fn test_unavailable(&self) -> bool {
        matches!(&self.status, Status::Unavailable(reason) if reason.contains("Turn on"))
    }
    pub(super) fn test_entity(&self, label: &str, page: u32) -> bool {
        matches!(&self.status, Status::Entity(entity) if entity.header.name == label
            && entity.rails.len() == 1
            && entity.rails[0].current_page == page
            && entity.rails[0].items.len() == page as usize
            && entity.rails[0].has_more == (page == 1))
    }
    pub(super) fn test_credit(&self, id: &str) -> bool {
        matches!(&self.status, Status::Person(p) if p.name == "Fixture actor"
            && p.biography.as_deref() == Some("A loopback-only biography.")
            && p.movie_credits.iter().any(|m| m.id == id))
    }
}
