use super::*;
use nuvio_core::library::is_server_item_id;
use nuvio_net::{HttpClient, NetConfig, target_guard::LocalTargetGuard};
use nuvio_player::{
    next_episode::SkipInterval,
    skip_intro::{IntroDbSegmentsResponse, introdb_segments_url},
    skip_sources::{SKIP_INTERVAL_RESOLVE_TIMEOUT_MS, is_imdb_id, merge_skip_intervals},
};
use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_LOOKUP: AtomicU64 = AtomicU64::new(1);

#[derive(PartialEq, Eq, Clone)]
struct Query {
    imdb: String,
    episode: Option<(i32, i32)>,
}
impl Query {
    fn new(meta: &MetaDetails, video: &str) -> Option<Self> {
        if is_server_item_id(Some(&meta.id)) || is_server_item_id(Some(video)) {
            return None;
        }
        let public = |id: &str| id.len() <= 16 && is_imdb_id(id);
        let (imdb, episode) = match meta.kind.as_str() {
            "movie" => ([meta.id.as_str(), video].into_iter().find(|id| public(id))?, None),
            "series" if public(&meta.id) => {
                let item = meta
                    .videos
                    .iter()
                    .find(|item| item.id == video && super::series::available(item))?;
                let (season, ep) = (item.season?, item.episode?);
                if season < 0 || ep <= 0 || video != format!("{}:{season}:{ep}", meta.id) {
                    return None;
                }
                (meta.id.as_str(), Some((season, ep)))
            }
            _ => return None,
        };
        Some(Self {
            imdb: imdb.into(),
            episode,
        })
    }
}

#[derive(Default)]
pub(super) struct Lookup {
    request: Option<tokio::task::AbortHandle>,
    generation: Option<u64>,
    intervals: Vec<SkipInterval>,
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(super) endpoint: Option<std::net::SocketAddr>,
}

impl Lookup {
    pub(super) fn clear(&mut self) {
        if let Some(task) = self.request.take() {
            task.abort();
        }
        self.generation = None;
        self.intervals.clear();
    }

    fn destination(&self) -> Option<(String, Arc<LocalTargetGuard>)> {
        #[cfg(not(test))]
        {
            Some(("https://api.introdb.app/".into(), LocalTargetGuard::new()))
        }
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        {
            let socket = self.endpoint.filter(|addr| addr.ip().is_loopback())?;
            let base = format!("http://{socket}/");
            let allow = base.clone();
            Some((
                base,
                LocalTargetGuard::with_source(Arc::new(move || vec![allow.clone()])),
            ))
        }
        #[cfg(all(test, not(all(feature = "offscreen-fixtures", target_os = "linux"))))]
        {
            None
        }
    }

    pub(super) fn combine<'a>(
        &'a self,
        chapters: &'a [SkipInterval],
        movie: bool,
        duration_ms: i64,
    ) -> Cow<'a, [SkipInterval]> {
        if self.intervals.is_empty() {
            return Cow::Borrowed(chapters);
        }
        let mut valid = self.intervals.clone();
        valid.retain(|i| {
            i.start_time >= 0. && i.end_time > i.start_time && i.end_time * 1000. <= duration_ms as f64
        });
        Cow::Owned(merge_skip_intervals(&valid, chapters, movie))
    }
}
impl Drop for Lookup {
    fn drop(&mut self) {
        self.clear();
    }
}

async fn read(base: &str, guard: &Arc<LocalTargetGuard>, query: &Query) -> Option<Vec<SkipInterval>> {
    let url = introdb_segments_url(base, &query.imdb, query.episode)?;
    let http = HttpClient::guarded_no_redirect(NetConfig::default(), guard).ok()?;
    let response = http
        .request_raw_bytes(
            "GET",
            &url,
            &[("Accept".into(), "application/json".into())],
            "",
            64 * 1024,
            Some(Duration::from_millis(SKIP_INTERVAL_RESOLVE_TIMEOUT_MS)),
        )
        .await
        .ok()?;
    if response.status != 200 || response.truncated || response.url != url {
        return None;
    }
    let body: IntroDbSegmentsResponse = serde_json::from_slice(&response.bytes).ok()?;
    Some(if query.episode.is_some() {
        body.episode_intervals()
    } else {
        body.movie_intervals()
    })
}

impl Player {
    pub(super) fn update_introdb(&mut self, cx: &mut Context<Self>) {
        if self.commands.is_none() || self.output.error.is_some() {
            if let Some(a) = self.desktop.as_mut() {
                a.playback_navigation.intro_lookup.clear();
            }
            return;
        }
        // Shared skip actions suppress short placeholder content.
        if self.output.playback.loading || self.output.playback.duration_ms <= 120_999 {
            return;
        }
        let Some(a) = self.desktop.as_ref() else {
            return;
        };
        let nav = &a.playback_navigation;
        if !nav.preferences.introdb_allowed() || nav.intro_lookup.generation.is_some() {
            return;
        }
        let Some((base, guard)) = nav.intro_lookup.destination() else {
            return;
        };
        let Some((meta, video, _)) = self.playback_route() else {
            return;
        };
        let Some(query) = Query::new(meta, video) else {
            return;
        };
        let Some(data) = a.data.clone() else {
            return;
        };
        let profile = data.profile;
        let generation = NEXT_LOOKUP.fetch_add(1, Ordering::Relaxed);
        let expected = query.clone();
        let task = rt().spawn(async move {
            if !data.introdb_allowed().unwrap_or(false) {
                return vec![];
            }
            let intervals = read(&base, &guard, &query).await.unwrap_or_default();
            if data.introdb_allowed().unwrap_or(false) {
                intervals
            } else {
                vec![]
            }
        });
        let lookup = &mut self.app().playback_navigation.intro_lookup;
        lookup.generation = Some(generation);
        lookup.request = Some(task.abort_handle());
        cx.spawn(async move |entity, cx| {
            let Ok(intervals) = task.await else {
                return;
            };
            let _ = entity.update(cx, |v, cx| {
                if v.commands.is_none()
                    || v.output.error.is_some()
                    || v.playback_route()
                        .and_then(|(meta, video, _)| Query::new(meta, video))
                        != Some(expected)
                {
                    return;
                }
                let Some(a) = v.desktop.as_mut() else {
                    return;
                };
                if a.data.as_ref().is_none_or(|d| d.profile != profile)
                    || !a.playback_navigation.preferences.introdb_allowed()
                {
                    return;
                }
                let state = &mut a.playback_navigation.intro_lookup;
                if state.generation != Some(generation) {
                    return;
                }
                state.request = None;
                state.intervals = intervals;
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_private_or_unrecognized_identity_before_lookup() {
        let mut movie = MetaDetails {
            kind: "movie".into(),
            id: "srv1:private".into(),
            ..Default::default()
        };
        assert!(Query::new(&movie, "tt0000123").is_none());
        movie.id = "tt0000123".into();
        assert!(Query::new(&movie, "srv1:private").is_none());
        assert_eq!(Query::new(&movie, "tt0000123").unwrap().imdb, "tt0000123");
        movie.id = "tt0000123?token=forbidden".into();
        assert!(Query::new(&movie, "not-an-imdb-id").is_none());
    }
}
