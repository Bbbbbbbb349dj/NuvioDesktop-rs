//! Watch progress for NuvioDesktop-rs (`features/watchprogress`, `features/watching/domain`).
//!
//! - [`progress`]: `WatchProgressEntry`, the completion and storage rules and the series and
//!   Continue Watching selections (`WatchProgressModels`, `WatchProgressRules`,
//!   `WatchingPolicies`, `SeriesContinuity`).
//! - [`identity`]: progress keys, freshness and lookups (`WatchProgressIdentity`).
//! - [`continue_watching`]: the Home row's in-progress items and the metadata enrichment of
//!   sparse rows (`ContinueWatchingItem`, `WatchProgressMetadataProjection`).
//! - [`state`]: the stored payload of one profile and every change made to it
//!   (`WatchProgressCodec` and the local half of `WatchProgressRepository`).
//! - [`series`]: episode release and series watched rules (`WatchingPolicies`,
//!   `WatchedEpisodeActions`, `sortedPlayableEpisodes`).
//! - [`preferences`]: the Continue Watching preferences and the row ordering they select
//!   (`ContinueWatchingPreferencesRepository`, `splitUpcomingItems`).
//! - [`primary_action`]: the details screen's series play action (`decideSeriesPrimaryAction`,
//!   `MetaDetails.seriesPrimaryAction`).
//! - [`watched`]: the watched history, its keys and stored payload and the local half of
//!   `WatchedRepository` (`WatchedModels`, `StoredWatchedPayload`).
//!
//! Network and storage access stay in the shell; this crate is pure logic.

pub mod calendar;
pub mod continue_watching;
pub mod identity;
pub mod mdblist;
pub mod next_up;
pub mod preferences;
pub mod primary_action;
pub mod progress;
pub mod related;
pub mod series;
pub mod shuffle;
pub mod simkl;
pub mod state;
pub mod tracking;
pub mod tracking_media;
pub mod trakt;
pub mod trakt_episode_mapping;
pub mod trakt_ids;
pub mod trakt_library;
pub mod trakt_progress;
pub mod trakt_public_list;
pub mod trakt_watched;
pub mod watched;

pub use calendar::{
    CalendarArtwork, CalendarDay, CalendarEntry, CalendarEpisode, CalendarMonth, CalendarSeries,
    CalendarSnapshot, CalendarTarget, CalendarUiState, CalendarViewMode, CalendarWatched,
};
pub use continue_watching::{ContinueWatchingItem, EnrichmentVideo, MetadataEnrichment};
pub use progress::{StreamResumeState, WatchProgressEntry, WatchProgressPlaybackSession};
pub use shuffle::{
    EpisodeShuffle, EpisodeShuffleProfile, EpisodeShuffleSettings, RandomEpisodePicker, ShuffleSurface,
    shuffle_episode_progress, shuffle_primary_action, watched_shuffle_episodes,
};
pub use state::{
    DeltaApplyResult, PlaybackUpsert, RemoteProgressWriteDeduplicator, WatchProgressDeltaDecision,
    WatchProgressDeltaDecisionType, WatchProgressState,
};
pub use watched::{WatchedItem, WatchedState};

/// Kotlin's `String.compareTo`: UTF-16 code unit order, for tie-breaks that must match.
pub(crate) fn kotlin_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
