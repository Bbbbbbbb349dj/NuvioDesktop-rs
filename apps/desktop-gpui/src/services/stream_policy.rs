//! The profile's automatic stream choice (`updateAutoPlayAfterStreamsChanged`).
use super::{
    Data, Result,
    stream_search::{EMBEDDED_GROUP_ID, Group, State},
    usenet,
};
pub use nuvio_core::stream_auto_play::{
    StreamAutoPlayMode as Mode, StreamAutoPlaySettings as Settings, StreamAutoPlaySource as Scope,
};
use nuvio_core::{
    stream_auto_play::{
        AutoPlayRequest, StreamAutoPlayEvaluation, evaluate_auto_play_stream, is_regex_selection_configured,
        keys,
    },
    streams::StreamItem,
};
use nuvio_engines::{debrid::settings::DebridSettings, usenet::streams::BUILT_IN_USENET_GROUP_ID};
use std::{sync::Arc, time::Duration};

/// `STREAM_AUTO_PLAY_TIMEOUT_VALUES`: no limit, with one minute before the list is shown.
const UNLIMITED: i32 = i32::MAX;
const UNLIMITED_FALLBACK: Duration = Duration::from_secs(60);

pub const PRESETS: [(&str, &str); 4] = [
    ("4K", r"(2160p|4k)"),
    ("1080p", r"(1080p|full\s*hd)"),
    ("720p", r"(720p|webrip|web-dl)"),
    ("English", r"(\beng\b|english)"),
];

#[derive(Clone, Copy)]
pub enum Change {
    Manual,
    First,
    Preset(&'static str),
    Scope(Scope),
    Fallback(bool),
}

impl Data {
    pub fn stream_policy(&self) -> Result<Settings> {
        // Loss of the database or malformed values must never opt anybody into autoplay.
        self.preference(keys::MODE)?;
        Ok(Settings::load(|key| self.preference(key).ok().flatten()).0)
    }

    pub fn set_stream_policy(&self, change: Change) -> Result<Settings> {
        let current = self.stream_policy()?;
        let mut next = current.clone();
        match change {
            Change::Manual => next.mode = Mode::Manual,
            Change::First => next.mode = Mode::FirstStream,
            Change::Preset(pattern) => {
                if !PRESETS.iter().any(|(_, known)| *known == pattern) {
                    return Err("Unknown stream match preset.".into());
                }
                // Persist the validated pattern before opting into the rule.
                next.regex = pattern.into();
                next.mode = Mode::RegexMatch;
            }
            Change::Scope(scope) => next.source = scope,
            Change::Fallback(enabled) => next.fallback_on_failure = enabled,
        }
        let mut writes = next.writes(&current);
        writes.sort_by_key(|(key, _)| *key == keys::MODE);
        for (key, value) in writes {
            self.put_preference(key, Some(&value))?;
        }
        self.stream_policy()
    }

    /// The choice to make for a title about to be searched, or `None` when the user picks. A
    /// pattern that was never filled in counts as picking by hand.
    pub(crate) fn auto_play(&self) -> Option<AutoPlay> {
        let settings = self.stream_policy().ok()?;
        let chooses = match settings.mode {
            Mode::Manual => false,
            Mode::FirstStream => true,
            Mode::RegexMatch => is_regex_selection_configured(&settings.regex),
        };
        chooses.then(|| AutoPlay {
            waited: settings.timeout_seconds <= 0 || settings.timeout_seconds == UNLIMITED,
            debrid: self.debrid_settings(),
            settings,
        })
    }
}

/// What the results so far lead to.
#[derive(Debug, PartialEq)]
pub(crate) enum Choice {
    /// Keep looking.
    Wait,
    /// Nothing fits: the user picks from the list.
    List,
    /// The match first, then what else fits, for when it cannot be opened.
    Play(Vec<StreamItem>),
}

pub(crate) struct AutoPlay {
    settings: Settings,
    debrid: Arc<DebridSettings>,
    /// The time to compare sources is over: the first match opens.
    waited: bool,
}

impl AutoPlay {
    /// How many sources may be opened one after the other when playback fails.
    pub(crate) fn fallbacks(&self) -> usize {
        if self.settings.fallback_on_failure {
            usize::try_from(self.settings.fallback_max_sources).unwrap_or_default()
        } else {
            0
        }
    }
    pub(crate) fn startup_seconds(&self) -> u64 {
        u64::try_from(self.settings.fallback_startup_timeout_seconds).unwrap_or(15)
    }

    /// When [`Self::on_timer`] is due after the search started.
    pub(crate) fn timer(&self) -> Option<Duration> {
        match self.settings.timeout_seconds {
            UNLIMITED => Some(UNLIMITED_FALLBACK),
            seconds => u64::try_from(seconds)
                .ok()
                .filter(|seconds| *seconds > 0)
                .map(Duration::from_secs),
        }
    }

    fn evaluate(&self, state: &State) -> StreamAutoPlayEvaluation {
        // Built-in Usenet rows stand for releases kept elsewhere; the selector has to know them.
        let mut rows = state.rows();
        for row in rows.iter_mut().filter(|row| usenet::Access::is_private_row(row)) {
            row.nzb_url.clone_from(&row.stream_type);
        }
        let installed: Vec<_> = state
            .groups
            .iter()
            .filter(|group| is_installed(group))
            .map(|group| group.name.clone())
            .collect();
        let mut found = evaluate_auto_play_stream(
            &rows,
            &AutoPlayRequest {
                mode: self.settings.mode,
                regex_pattern: &self.settings.regex,
                source: self.settings.source,
                installed_addon_names: &installed,
                selected_addons: &self.settings.selected_addons,
                selected_plugins: &self.settings.selected_plugins,
                preferred_binge_group: None,
                prefer_binge_group_in_selection: false,
                binge_group_only: false,
                debrid_enabled: self.debrid.can_resolve_playable_links(),
                active_resolver_provider_id: self.debrid.active_resolver_provider_id(),
            },
        );
        for row in found.ready_streams.iter_mut().chain(&mut found.stream) {
            if usenet::Access::is_private_row(row) {
                row.nzb_url = None;
            }
        }
        found
    }

    /// `areAutoPlaySourcesLoaded`: every source the choice may come from has answered.
    fn sources_loaded(&self, state: &State) -> bool {
        state.complete
            || !state.groups.iter().any(|group| {
                group.loading
                    && match self.settings.source {
                        Scope::AllSources => true,
                        Scope::InstalledAddonsOnly => is_installed(group),
                        Scope::EnabledPluginsOnly => !is_installed(group),
                    }
            })
    }

    pub(crate) fn on_results(&self, state: &State) -> Choice {
        // A title's own streams are never chosen for the user.
        if state.groups.iter().any(|group| group.id == EMBEDDED_GROUP_ID) {
            return Choice::List;
        }
        if self.waited {
            let found = self.evaluate(state);
            if found.stream.is_some() {
                return settle(found);
            }
        }
        if self.sources_loaded(state) {
            settle(self.evaluate(state))
        } else {
            Choice::Wait
        }
    }

    pub(crate) fn on_timer(&mut self, state: &State) -> Choice {
        if std::mem::replace(&mut self.waited, true) {
            return settle(self.evaluate(state));
        }
        let found = self.evaluate(state);
        // With nothing yet, or a torrent still being checked, the next answer decides.
        if found.stream.is_some()
            || (!found.has_pending_debrid_candidate && state.groups.iter().any(|g| !g.streams.is_empty()))
        {
            settle(found)
        } else {
            Choice::Wait
        }
    }
}

/// Built-in Usenet counts as an installed addon.
fn is_installed(group: &Group) -> bool {
    group.id.starts_with("addon:") || group.id == BUILT_IN_USENET_GROUP_ID
}

fn settle(found: StreamAutoPlayEvaluation) -> Choice {
    if found.stream.is_some() {
        Choice::Play(found.ready_streams)
    } else {
        Choice::List
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(id: &str, name: &str, streams: &[&str], loading: bool) -> Group {
        let row = |label: &&str| StreamItem {
            name: Some((*label).into()),
            url: Some(format!("https://media.example.invalid/{name}/{label}.mp4")),
            addon_name: name.into(),
            addon_id: id.into(),
            ..Default::default()
        };
        Group {
            id: id.into(),
            name: name.into(),
            streams: Arc::new(streams.iter().map(row).collect()),
            loading,
            failed: false,
        }
    }
    fn state(groups: Vec<Group>) -> State {
        let mut state = State::default();
        state.groups = groups;
        state
    }
    fn policy(edit: impl FnOnce(&mut Settings)) -> AutoPlay {
        let mut settings = Settings {
            mode: Mode::FirstStream,
            ..Default::default()
        };
        edit(&mut settings);
        AutoPlay {
            waited: settings.timeout_seconds <= 0 || settings.timeout_seconds == UNLIMITED,
            debrid: Arc::default(),
            settings,
        }
    }
    fn names(choice: Choice) -> Vec<String> {
        match choice {
            Choice::Play(rows) => rows.into_iter().filter_map(|row| row.name).collect(),
            other => panic!("expected a match, got {other:?}"),
        }
    }

    #[test]
    fn sources_get_time_to_answer_before_the_first_match_opens() {
        let fast = || group("addon:fast", "Fast", &["1080p", "720p"], false);
        let partial = state(vec![group("addon:slow", "Slow", &[], true), fast()]);
        let mut choice = policy(|_| ());
        assert_eq!(choice.timer(), Some(Duration::from_secs(3)));
        assert_eq!(choice.on_results(&partial), Choice::Wait);
        assert_eq!(names(choice.on_timer(&partial)), ["1080p", "720p"]);
        // The slow source answered in time: the installed order decides.
        let whole = state(vec![group("addon:slow", "Slow", &["4k"], false), fast()]);
        assert_eq!(names(policy(|_| ()).on_results(&whole))[0], "4k");
        // Without a wait the first answer with a match is enough, and an empty one is not.
        let instant = policy(|settings| settings.timeout_seconds = 0);
        assert_eq!(instant.timer(), None);
        assert_eq!(names(instant.on_results(&partial))[0], "1080p");
        let nothing = state(vec![group("addon:slow", "Slow", &[], true)]);
        assert_eq!(instant.on_results(&nothing), Choice::Wait);
        // After the wait the next answer decides, and the end of the search shows the list.
        assert_eq!(choice.on_timer(&nothing), Choice::List);
        let mut late = policy(|_| ());
        assert_eq!(late.on_timer(&nothing), Choice::Wait);
        assert_eq!(names(late.on_results(&partial))[0], "1080p");
        assert_eq!(policy(|_| ()).on_results(&state(vec![])), Choice::List);
    }

    #[test]
    fn the_rule_and_the_allowed_sources_decide_what_matches() {
        let sources = |loading| {
            state(vec![
                group("addon:a", "Addon", &["720p", "1080p"], false),
                group("plugin:p", "Plugin", &["1080p plugin"], loading),
            ])
        };
        let rule = |source| {
            policy(|settings| {
                settings.mode = Mode::RegexMatch;
                settings.regex = PRESETS[1].1.into();
                settings.source = source;
            })
        };
        assert_eq!(names(rule(Scope::AllSources).on_results(&sources(false))), [
            "1080p",
            "1080p plugin"
        ]);
        // A plugin still running does not hold back a choice limited to addons.
        assert_eq!(names(rule(Scope::InstalledAddonsOnly).on_results(&sources(true))), [
            "1080p"
        ]);
        assert_eq!(rule(Scope::AllSources).on_results(&sources(true)), Choice::Wait);
        assert_eq!(names(rule(Scope::EnabledPluginsOnly).on_results(&sources(false))), [
            "1080p plugin"
        ]);
        let none = policy(|settings| {
            settings.mode = Mode::RegexMatch;
            settings.regex = PRESETS[0].1.into();
        });
        assert_eq!(none.on_results(&sources(false)), Choice::List);
    }
}
