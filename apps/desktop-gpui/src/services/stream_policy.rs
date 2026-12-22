//! Shared profile policy; native autoplay is restricted to enabled installed direct addon media.
use super::{Data, Result, engine::Prepared, err, network_source};
pub use nuvio_core::stream_auto_play::{
    StreamAutoPlayMode as Mode, StreamAutoPlaySettings as Settings, StreamAutoPlaySource as Scope,
};
use nuvio_core::{
    addons::AddonManifest,
    stream_auto_play::{AutoPlayRequest, evaluate_auto_play_stream, is_regex_selection_configured, keys},
    streams::StreamItem,
};
use nuvio_engines::servers::{models::is_same_server_origin, relay};
use std::collections::HashSet;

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

    pub fn auto_streams(&self, streams: &[StreamItem]) -> Result<(Settings, Vec<StreamItem>)> {
        let policy = self.stream_policy()?;
        if policy.mode == Mode::Manual {
            return Ok((policy, vec![]));
        }
        let installed = self.addons().active_manifests().map_err(err)?;
        let rows = candidates(streams, &installed, &policy);
        Ok((policy, rows))
    }

    pub async fn prepare_auto_stream(&self, row: &StreamItem) -> Result<Prepared> {
        let addons = self.addons().active_manifests().map_err(err)?;
        let (origin, source) = authorized_source(row, &addons)
            .ok_or("That source is no longer eligible for automatic playback.")?;
        let lease = relay::open_installed_addon(origin, source)
            .await
            .map_err(|_| "The automatic source could not be opened.")?;
        Ok(Prepared {
            url: lease.url().into(),
            headers: vec![],
            torrent: None,
            usenet: None,
            server: Some(lease),
        })
    }
}

fn authorized_source<'a>(row: &'a StreamItem, addons: &'a [AddonManifest]) -> Option<(&'a str, &'a str)> {
    let source = network_source(row)?;
    if row.behavior_hints.clear_keys.is_some()
        || row.needs_server_preparation()
        || row.is_usenet()
        || row.is_addon_debrid_candidate()
        || !row.request_headers().is_empty()
    {
        return None;
    }
    let url = url::Url::parse(source).ok()?;
    if url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    addons
        .iter()
        .find(|addon| {
            super::stream_search::addon_instance_id(addon) == row.addon_id
                && is_same_server_origin(&addon.transport_url, source)
        })
        .map(|addon| (addon.transport_url.as_str(), source))
}

fn candidates(streams: &[StreamItem], installed: &[AddonManifest], policy: &Settings) -> Vec<StreamItem> {
    if policy.mode == Mode::Manual
        || policy.source == Scope::EnabledPluginsOnly
        || (policy.mode == Mode::RegexMatch
            && (policy.regex.len() > 512 || !is_regex_selection_configured(&policy.regex)))
    {
        return vec![];
    }
    let eligible: Vec<_> = streams
        .iter()
        .take(256)
        .filter(|row| authorized_source(row, installed).is_some())
        .cloned()
        .collect();
    // Every eligible row comes from an installed addon, under the name the user sees for it.
    let installed_names: Vec<_> = eligible.iter().map(|row| row.addon_name.clone()).collect();
    let mut seen = HashSet::new();
    evaluate_auto_play_stream(
        &eligible,
        &AutoPlayRequest {
            mode: policy.mode,
            regex_pattern: &policy.regex,
            source: policy.source,
            installed_addon_names: &installed_names,
            selected_addons: &policy.selected_addons,
            selected_plugins: &policy.selected_plugins,
            preferred_binge_group: None,
            prefer_binge_group_in_selection: false,
            binge_group_only: false,
            debrid_enabled: false,
            active_resolver_provider_id: None,
        },
    )
    .ready_streams
    .into_iter()
    .filter(|row| network_source(row).is_some_and(|url| seen.insert(url.to_owned())))
    .take(if policy.fallback_on_failure {
        policy.fallback_max_sources as usize
    } else {
        1
    })
    .collect()
}

#[test]
fn filters_disallowed_paths_before_shared_selector_and_respects_profile_rule() {
    let origin = "http://127.0.0.1:8420";
    let addon = nuvio_addons::parse_manifest(
        &format!("{origin}/manifest.json"),
        r#"{"id":"fixture.auto","name":"Fixture","version":"1.0.0","resources":["stream"],"types":["movie"]}"#,
    ).unwrap();
    let row = |name: &str, url: &str| StreamItem {
        name: Some(name.into()),
        url: Some(url.into()),
        addon_name: addon.name.clone(),
        addon_id: super::stream_search::addon_instance_id(&addon),
        ..Default::default()
    };
    let mut protected = row("1080p protected", &format!("{origin}/protected.mp4"));
    protected.behavior_hints.clear_keys = Some("fixture".into());
    let mut unknown = row("1080p uninstalled", &format!("{origin}/unknown.mp4"));
    unknown.addon_id = "uninstalled".into();
    let good = row("1080p eligible", &format!("{origin}/eligible.mp4"));
    let other = row("4k eligible", &format!("{origin}/other.mp4"));
    let streams = vec![
        row(
            "1080p never follow another port",
            "http://127.0.0.1:8421/off-origin.mp4",
        ),
        protected,
        unknown,
        good.clone(),
        good.clone(),
        other.clone(),
    ];
    let mut p = Settings::default();
    let addons = [addon];
    assert!(candidates(&streams, &addons, &p).is_empty());
    p.mode = Mode::FirstStream;
    assert_eq!(
        candidates(&streams, &addons, &p).as_slice(),
        std::slice::from_ref(&good)
    );
    p.fallback_on_failure = true;
    assert_eq!(candidates(&streams, &addons, &p), [good.clone(), other]);
    p.mode = Mode::RegexMatch;
    p.regex = PRESETS[1].1.into();
    assert_eq!(candidates(&streams, &addons, &p), [good]);
    p.source = Scope::EnabledPluginsOnly;
    assert!(candidates(&streams, &addons, &p).is_empty());
}
