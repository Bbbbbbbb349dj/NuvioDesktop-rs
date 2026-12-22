//! Volatile, selected-profile Usenet measurements. Only numeric aggregate counts,
//! opaque attribution keys and typed engine timing fields are held here.
use super::{Access, now};
use nuvio_engines::usenet::{
    model::{UsenetProvider, UsenetSourceConfiguration},
    source_stats::{UsenetSourceStats, UsenetStatsStorage},
    startup_report::UsenetStartupReport,
    stats_models::{
        ContentKind, IndexerStatsUi, ProviderStatsUi, RequestOutcome, SearchOutcome, StatsContent,
        StatsPeriod, UsenetStatsRecorder,
    },
};
use std::{
    hash::{BuildHasher, RandomState},
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Volatile;
impl UsenetStatsStorage for Volatile {
    fn load(&self) -> Option<String> {
        None
    }
    fn save(&self, _: &str) {}
    fn clear(&self) {}
    fn load_preference(&self, _: &str) -> Option<String> {
        None
    }
    fn save_preference(&self, _: &str, _: &str) {}
}

fn counts() -> UsenetSourceStats {
    UsenetSourceStats::new(
        Arc::new(Volatile),
        Arc::new(now),
        Arc::new(|_| 0),
        Arc::new(|_| {}),
    )
}

pub(super) struct Measurements {
    stats: UsenetSourceStats,
    epoch: u64,
    hash: RandomState,
    report: Option<UsenetStartupReport>,
}

impl Default for Measurements {
    fn default() -> Self {
        Self {
            stats: counts(),
            epoch: 0,
            hash: RandomState::new(),
            report: None,
        }
    }
}

pub(crate) struct Snapshot {
    pub period: StatsPeriod,
    pub content: StatsContent,
    pub indexers: Vec<(usize, IndexerStatsUi)>,
    pub providers: Vec<(usize, ProviderStatsUi)>,
}

pub(super) struct Operation {
    measurements: Arc<Mutex<Measurements>>,
    epoch: u64,
    // These are keyed, process-local identifiers, never original server URLs.
    providers: Vec<(u64, UsenetProvider)>,
}

impl Access {
    pub(super) fn measure(&self, config: &UsenetSourceConfiguration) -> Arc<Operation> {
        let state = self.measurements.lock().unwrap_or_else(|e| e.into_inner());
        let providers = config
            .providers
            .iter()
            .take(32)
            .map(|p| {
                let hash = state.hash.hash_one(p.server_url());
                (
                    hash,
                    UsenetProvider {
                        id: format!("{:016x}", state.hash.hash_one(&p.id)),
                        host: format!("{hash:016x}.invalid"),
                        ..Default::default()
                    },
                )
            })
            .collect::<Vec<_>>();
        Arc::new(Operation {
            measurements: self.measurements.clone(),
            epoch: state.epoch,
            providers,
        })
    }

    pub(crate) fn measurements(&self, config: &UsenetSourceConfiguration) -> Snapshot {
        let state = self.measurements.lock().unwrap_or_else(|e| e.into_inner());
        let stats = &state.stats;
        let (period, content) = (stats.period(), stats.content());
        let indexers = config
            .indexers
            .iter()
            .take(32)
            .enumerate()
            .map(|(i, indexer)| {
                let key = format!("{:016x}", state.hash.hash_one(&indexer.id));
                (
                    i + 1,
                    IndexerStatsUi::new(
                        stats.indexer(&key, period, content),
                        stats.indexer_today(&key, content),
                        stats.indexer_since(&key),
                    ),
                )
            })
            .collect();
        let providers = config
            .providers
            .iter()
            .take(32)
            .enumerate()
            .map(|(i, provider)| {
                let key = format!("{:016x}", state.hash.hash_one(&provider.id));
                (
                    i + 1,
                    ProviderStatsUi::new(stats.provider(&key, period, content), stats.provider_since(&key)),
                )
            })
            .collect();
        Snapshot {
            period,
            content,
            indexers,
            providers,
        }
    }

    pub(crate) fn set_measurement_filters(&self, period: Option<StatsPeriod>, content: Option<StatsContent>) {
        let state = self.measurements.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(period) = period {
            state.stats.set_period(period);
        }
        if let Some(content) = content {
            state.stats.set_content(content);
        }
    }

    pub(crate) fn reset_measurements(&self) {
        let mut state = self.measurements.lock().unwrap_or_else(|e| e.into_inner());
        let (period, content) = (state.stats.period(), state.stats.content());
        state.epoch = state.epoch.wrapping_add(1);
        state.stats = counts();
        state.stats.set_period(period);
        state.stats.set_content(content);
    }

    pub(crate) fn last_startup_report(&self) -> Option<UsenetStartupReport> {
        self.measurements
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .report
            .clone()
    }
}

impl Operation {
    fn with(&self, f: impl FnOnce(&mut Measurements)) {
        let mut state = self.measurements.lock().unwrap_or_else(|e| e.into_inner());
        if state.epoch == self.epoch {
            f(&mut state);
        }
    }

    pub(super) fn received_report(&self, raw: &str) {
        if raw.len() <= 128 * 1024
            && let Some(report) = UsenetStartupReport::parse(raw)
            && report.total_ms.is_some()
        {
            self.with(|state| state.report = Some(report));
        }
    }

    fn result(&self, url: Option<&str>, f: impl FnOnce(&UsenetSourceStats, Option<&str>)) {
        self.with(|s| {
            let key = url.map(|u| format!("{:016x}", s.hash.hash_one(u)));
            f(&s.stats, key.as_deref());
        });
    }
}
impl UsenetStatsRecorder for Operation {
    fn indexer_request(&self, id: &str, kind: Option<ContentKind>, outcome: RequestOutcome, ms: i64) {
        self.with(|s| {
            s.stats
                .indexer_request(&format!("{:016x}", s.hash.hash_one(id)), kind, outcome, ms)
        });
    }
    fn indexer_search(&self, id: &str, kind: ContentKind, outcome: SearchOutcome, releases: i32) {
        self.with(|s| {
            s.stats
                .indexer_search(&format!("{:016x}", s.hash.hash_one(id)), kind, outcome, releases)
        });
    }
    fn remember(&self, urls: &[String], id: &str, kind: Option<ContentKind>) {
        self.with(|s| {
            let keys = urls
                .iter()
                .take(512)
                .map(|url| format!("{:016x}", s.hash.hash_one(url)))
                .collect::<Vec<_>>();
            s.stats
                .remember(&keys, &format!("{:016x}", s.hash.hash_one(id)), kind);
        });
    }
    fn grabbed(&self, url: Option<&str>) {
        self.result(url, |stats, key| stats.grabbed(key));
    }
    fn played(&self, url: Option<&str>) {
        self.result(url, |stats, key| stats.played(key));
    }
    fn unavailable(&self, url: Option<&str>) {
        self.result(url, |stats, key| stats.unavailable(key));
    }
    fn provider_session(
        &self,
        servers: &[String],
        kind: Option<ContentKind>,
        body: &str,
        refused: bool,
        failure: Option<&str>,
    ) {
        if body.len() > 128 * 1024 || servers.len() > 128 {
            return;
        }
        self.with(|s| {
            let providers = self.providers.iter().map(|(_, p)| p.clone()).collect::<Vec<_>>();
            let opaque = servers
                .iter()
                .map(|u| {
                    let key = s.hash.hash_one(u);
                    self.providers
                        .iter()
                        .find(|(hash, _)| *hash == key)
                        .map_or_else(String::new, |(_, p)| p.server_url())
                })
                .collect::<Vec<_>>();
            s.stats.know_providers(&providers);
            s.stats.provider_session(&opaque, kind, body, refused, failure);
        });
    }
}

#[cfg(test)]
pub(crate) fn fixture_sample(access: &Access, config: &UsenetSourceConfiguration) {
    let source = access.measure(config);
    let id = &config.indexers[0].id;
    let urls = vec!["http://127.0.0.1/fixture?nzb=PRIVATE".to_owned()];
    source.indexer_request(id, Some(ContentKind::Movie), RequestOutcome::Answered, 17);
    source.indexer_search(id, ContentKind::Movie, SearchOutcome::Answered, 8);
    source.remember(&urls, id, Some(ContentKind::Movie));
    source.grabbed(Some(&urls[0]));
    source.played(Some(&urls[0]));
    source.received_report(r#"{ "marksMs": {"first_frame": 120}, "untrusted": "PRIVATE" }"#);
    source.provider_session(
        &[config.providers[0].server_url()],
        Some(ContentKind::Movie),
        r#"{"providers":[{"server":0,"articles":3,"bytes":4096,"ttfbMs":23}]}"#,
        false,
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_engines::usenet::model::UsenetIndexer;

    #[test]
    fn aggregate_by_scope_and_reset_discards_in_flight_events() {
        let config = UsenetSourceConfiguration {
            indexers: vec![UsenetIndexer::default()],
            providers: vec![UsenetProvider::default()],
            ..Default::default()
        };
        let current = Access::default();
        let other = Access::default();
        fixture_sample(&current, &config);
        let sample = current.measurements(&config);
        assert_eq!(sample.indexers[0].1.counts.unwrap().played, 1);
        assert_eq!(sample.providers[0].1.counts.unwrap().articles, 3);
        assert_eq!(current.last_startup_report().unwrap().total_ms, Some(120.0));
        assert!(other.measurements(&config).providers[0].1.counts.is_none());
        assert!(other.last_startup_report().is_none());
        current.set_measurement_filters(Some(StatsPeriod::Last7Days), Some(StatsContent::Shows));
        assert!(current.measurements(&config).indexers[0].1.counts.is_none());
        let stale = current.measure(&config);
        current.reset_measurements();
        stale.indexer_search(
            &config.indexers[0].id,
            ContentKind::Show,
            SearchOutcome::Answered,
            7,
        );
        let after = current.measurements(&config);
        assert_eq!(after.period, StatsPeriod::Last7Days);
        assert_eq!(after.content, StatsContent::Shows);
        assert!(after.indexers[0].1.counts.is_none());
        current.set_measurement_filters(None, Some(StatsContent::All));
        assert!(current.measurements(&config).providers[0].1.counts.is_none());
        let typed = serde_json::to_string(&current.last_startup_report()).unwrap();
        assert!(!typed.contains("PRIVATE"));
    }
}
