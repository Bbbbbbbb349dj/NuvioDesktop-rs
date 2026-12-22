//! Debug-level cache diagnostics for memory investigations: entry counts and approximate bytes,
//! never URLs, paths or tokens.

use std::time::Duration;
use tauri::{AppHandle, Manager};

fn format_stats(stats: &[(&str, usize, usize)]) -> String {
    stats
        .iter()
        .map(|(name, entries, bytes)| format!("{name}={entries}/{bytes}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn log_memory_stats(app: &AppHandle) {
    let mut stats = Vec::new();
    if let Some(api) = app.state::<crate::auth::Shell>().active() {
        stats.extend(api.memory_stats());
    }
    stats.extend(app.state::<crate::mdblist::MdbListTracker>().memory_stats());
    stats.extend(
        app.state::<crate::mdblist_tracking::MdbListTracking>()
            .memory_stats(),
    );
    stats.extend(app.state::<crate::simkl::SimklShell>().memory_stats());
    stats.extend(app.state::<crate::simkl_library::SimklLibrary>().memory_stats());
    stats.extend(app.state::<crate::simkl_tracking::SimklTracking>().memory_stats());
    stats.extend(app.state::<crate::trakt_library::TraktLibrary>().memory_stats());
    if let Some(api) = app.state::<crate::auth::Shell>().active() {
        stats.extend(
            app.state::<crate::trakt_progress::TraktProgress>()
                .memory_stats(api.profile()),
        );
    }
    stats.extend(
        app.state::<crate::trakt_episode_mapping::TraktEpisodeMapping>()
            .memory_stats(),
    );
    stats.extend(app.state::<crate::player_host::PlayerHost>().memory_stats());
    log::debug!(target: "NuvioMem", "cache_stats {}", format_stats(&stats));
}

/// Logs cache diagnostics every 5 minutes while the app runs.
pub(crate) fn start_periodic(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(300));
        interval.tick().await;
        loop {
            interval.tick().await;
            log_memory_stats(&app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_format_lists_names_counts_and_bytes_only() {
        let line = format_stats(&[("meta_cache", 12, 4096), ("tmdb.enrichment", 3, 1024)]);
        assert_eq!(line, "meta_cache=12/4096 tmdb.enrichment=3/1024");
    }
}
