//! Native profile-scoped Usenet settings. Editing never checks credentials against a server;
//! an explicit source search or selected release is the only network entry point.
use super::view::{button, col, heading, input, muted, row};
use super::*;
use gpui::{Div, px};
use nuvio_engines::usenet::model::{UsenetIndexer, UsenetProvider, UsenetSourceConfiguration};

#[derive(Default)]
pub(super) struct Ui {
    config: Option<UsenetSourceConfiguration>,
    sorting: Option<SortEditor>,
    draft: Option<Draft>,
    input: Option<Control>,
    enable_pending: bool,
    remove_pending: Option<Target>,
    stats_config: Option<UsenetSourceConfiguration>,
    stats_reset: bool,
}
impl Ui {
    pub(super) fn restore_sources(&mut self, config: UsenetSourceConfiguration) {
        self.config = Some(config);
    }
}
#[derive(Clone, Copy)]
enum Target {
    Provider(usize),
    Indexer(usize),
}
#[derive(Clone)]
enum Draft {
    Provider(Option<usize>, UsenetProvider),
    Indexer(Option<usize>, UsenetIndexer),
}
#[derive(Clone, Copy)]
enum Control {
    Name,
    Host,
    Port,
    Connections,
    Priority,
    Username,
    Password,
    Endpoint,
    ApiPath,
    ApiKey,
}
impl Control {
    fn title(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Host => "Provider host",
            Self::Port => "Port",
            Self::Connections => "Concurrent connections",
            Self::Priority => "Priority",
            Self::Username => "Username",
            Self::Password => "Password",
            Self::Endpoint => "Newznab server URL",
            Self::ApiPath => "Newznab API path",
            Self::ApiKey => "API key",
        }
    }

    fn secret(self) -> bool {
        matches!(self, Self::Username | Self::Password | Self::ApiKey)
    }

    fn field(self) -> Field {
        if self.secret() {
            Field::UsenetSecret
        } else {
            Field::UsenetValue
        }
    }

    fn initial(self, draft: &Draft) -> String {
        match (self, draft) {
            (Self::Name, Draft::Provider(_, p)) => p.name.clone(),
            (Self::Name, Draft::Indexer(_, i)) => i.name.clone(),
            (Self::Host, Draft::Provider(_, p)) => p.host.clone(),
            (Self::Port, Draft::Provider(_, p)) => p.port.to_string(),
            (Self::Connections, Draft::Provider(_, p)) => p.connections.to_string(),
            (Self::Priority, Draft::Provider(_, p)) => p.priority.to_string(),
            (Self::Priority, Draft::Indexer(_, i)) => i.priority.to_string(),
            (Self::Endpoint, Draft::Indexer(_, i)) => url::Url::parse(&i.api_url)
                .ok()
                .filter(safe_endpoint)
                .map(|_| i.api_url.clone())
                .unwrap_or_default(),
            (Self::ApiPath, Draft::Indexer(_, i)) => i.api_path.clone(),
            _ => String::new(),
        }
    }

    fn apply(self, draft: &mut Draft, raw: String) -> Result<()> {
        let value = if self.secret() { raw } else { raw.trim().to_owned() };
        let number = || {
            value
                .parse::<i32>()
                .map_err(|_| "Enter a whole number.".to_owned())
        };
        match (self, draft) {
            (Self::Name, Draft::Provider(_, p)) => p.name = value,
            (Self::Name, Draft::Indexer(_, i)) => i.name = value,
            (Self::Host, Draft::Provider(_, p)) => p.host = value,
            (Self::Port, Draft::Provider(_, p)) => p.port = number()?,
            (Self::Connections, Draft::Provider(_, p)) => p.connections = number()?,
            (Self::Priority, Draft::Provider(_, p)) => p.priority = number()?,
            (Self::Priority, Draft::Indexer(_, i)) => i.priority = number()?,
            (Self::Username, Draft::Provider(_, p)) => p.username = value,
            (Self::Password, Draft::Provider(_, p)) => p.password = value,
            (Self::ApiKey, Draft::Indexer(_, i)) => i.api_key = value,
            (Self::Endpoint, Draft::Indexer(_, i)) => {
                if !url::Url::parse(&value)
                    .ok()
                    .is_some_and(|url| safe_endpoint(&url))
                {
                    return Err("Enter an HTTP or HTTPS address without credentials or query parameters. Enter the key separately.".into());
                }
                i.api_url = value;
            }
            (Self::ApiPath, Draft::Indexer(_, i)) => i.api_path = value,
            _ => return Err("This field does not belong to the selected source.".into()),
        }
        Ok(())
    }
}

fn safe_endpoint(url: &url::Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
}

impl Player {
    pub(super) fn open_usenet_settings(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let a = self.app();
        a.usenet_settings = Ui::default();
        a.navigate(Page::Setting("Usenet".into()), true);
        if !data.db.provider_credentials_available() {
            cx.notify();
            return;
        }
        self.job(async move { data.usenet_profile_config() }, cx, |v, config, _| {
            v.app().usenet_settings.config = Some(config)
        });
    }

    pub(super) fn search_usenet(&mut self, meta: Arc<MetaDetails>, video: String, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { data.builtin_usenet_rows(&meta, &video).await },
            cx,
            |v, found, _| {
                let empty = found.is_empty();
                let a = v.app();
                if let Page::Streams { rows, .. } = &mut a.page {
                    rows.retain(|row| !services::usenet::Access::is_private_row(row));
                    rows.extend(found);
                    a.stream_results.invalidate();
                    a.stream_menu = None;
                    if empty {
                        a.notice = Some("No Usenet releases found on the configured indexers.".into());
                    }
                }
            },
        )
    }

    fn save_usenet(&mut self, config: UsenetSourceConfiguration, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move {
                data.save_usenet_profile_config(&config)?;
                Ok(config)
            },
            cx,
            |v, config, _| {
                let a = v.app();
                a.usenet_settings = Ui {
                    config: Some(config),
                    ..Default::default()
                };
                a.fields.usenet_value.clear();
                a.notice = Some("Usenet settings saved for this profile.".into());
            },
        );
    }

    fn begin_usenet_field(&mut self, entry: Control, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(draft) = a.usenet_settings.draft.as_ref() else {
            return;
        };
        a.fields.usenet_value = entry.initial(draft);
        a.usenet_settings.input = Some(entry);
        a.fields.focus_on(entry.field());
        cx.notify();
    }

    pub(super) fn apply_usenet_field(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        if let Some((draft, entry)) = a.usenet_settings.draft.as_mut().zip(a.usenet_settings.input) {
            match entry.apply(draft, a.fields.usenet_value.clone()) {
                Ok(()) => {
                    a.usenet_settings.input = None;
                    a.fields.usenet_value.clear();
                    a.fields.focus = None;
                    a.fields.marked = None;
                    a.notice = None;
                }
                Err(error) => a.notice = Some(error),
            }
            cx.notify();
        }
    }

    fn confirm_remove_usenet(&mut self, cx: &mut Context<Self>) {
        let state = &self.app().usenet_settings;
        let (Some(mut config), Some(target)) = (state.config.clone(), state.remove_pending) else {
            return;
        };
        match target {
            Target::Provider(i) if i < config.providers.len() => {
                config.providers.remove(i);
            }
            Target::Indexer(i) if i < config.indexers.len() => {
                config.indexers.remove(i);
            }
            _ => return,
        }
        self.save_usenet(config, cx)
    }

    fn confirm_enable_usenet(&mut self, cx: &mut Context<Self>) {
        let state = &self.app().usenet_settings;
        if !state.enable_pending {
            return;
        }
        let Some(mut config) = state.config.clone() else {
            return;
        };
        config.enabled = true;
        config.first_use_accepted = true;
        self.save_usenet(config, cx)
    }

    fn save_usenet_draft(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.app().usenet_settings;
        let (Some(mut config), Some(draft)) = (state.config.clone(), state.draft.clone()) else {
            return;
        };
        match draft {
            Draft::Provider(index, provider) => {
                if let Some(existing) = index.and_then(|i| config.providers.get_mut(i)) {
                    *existing = provider
                } else {
                    config.providers.push(provider);
                }
            }
            Draft::Indexer(index, indexer) => {
                if let Some(existing) = index.and_then(|i| config.indexers.get_mut(i)) {
                    *existing = indexer
                } else {
                    config.indexers.push(indexer);
                }
            }
        }
        self.save_usenet(config, cx)
    }
}

fn put_source(p: Div, draft: &Draft, a: &Desktop, cx: &Context<Player>) -> Div {
    if let Some(entry) = a.usenet_settings.input {
        return p
            .child(heading(entry.title()))
            .when(entry.secret(), |b| {
                b.child(muted(
                    "Keep the saved value by cancelling; enter a replacement, or leave empty to clear it.",
                ))
            })
            .child(input(entry.field(), "usenet-field", entry.title(), a, cx))
            .child(
                row()
                    .child(button(
                        "usenet-apply-field",
                        "Apply",
                        cx,
                        Player::apply_usenet_field,
                    ))
                    .child(button("usenet-cancel-field", "Cancel", cx, |v, cx| {
                        let a = v.app();
                        a.usenet_settings.input = None;
                        a.fields.usenet_value.clear();
                        a.fields.focus = None;
                        a.fields.marked = None;
                        cx.notify()
                    })),
            );
    }
    let (label, enabled, fields) = match draft {
        Draft::Provider(_, p) => (
            "NNTP provider",
            p.enabled,
            &[
                Control::Name,
                Control::Host,
                Control::Port,
                Control::Connections,
                Control::Priority,
                Control::Username,
                Control::Password,
            ][..],
        ),
        Draft::Indexer(_, i) => (
            "Newznab indexer",
            i.enabled,
            &[
                Control::Name,
                Control::Endpoint,
                Control::ApiPath,
                Control::Priority,
                Control::ApiKey,
            ][..],
        ),
    };
    let mut p = p.child(heading(label));
    for (i, key) in fields.iter().copied().enumerate() {
        let value = key.initial(draft);
        let text = if value.is_empty() {
            key.title().to_string()
        } else {
            format!("{} · {value}", key.title())
        };
        p = p.child(button(("usenet-edit-field", i), text, cx, move |v, cx| {
            v.begin_usenet_field(key, cx)
        }));
    }
    if let Draft::Provider(_, provider) = draft {
        p = p.child(button(
            "usenet-tls",
            if provider.tls {
                "TLS encryption: On"
            } else {
                "TLS encryption: Off"
            },
            cx,
            |v, cx| {
                if let Some(Draft::Provider(_, p)) = v.app().usenet_settings.draft.as_mut() {
                    p.tls = !p.tls;
                }
                cx.notify();
            },
        ));
    }
    p.child(button(
        "usenet-source-enabled",
        if enabled {
            "Source enabled: On"
        } else {
            "Source enabled: Off"
        },
        cx,
        |v, cx| {
            match v.app().usenet_settings.draft.as_mut() {
                Some(Draft::Provider(_, p)) => p.enabled = !p.enabled,
                Some(Draft::Indexer(_, i)) => i.enabled = !i.enabled,
                None => {}
            }
            cx.notify()
        },
    ))
    .child(
        row()
            .child(button(
                "usenet-save-draft",
                "Save source",
                cx,
                Player::save_usenet_draft,
            ))
            .child(button("usenet-cancel-draft", "Cancel", cx, |v, cx| {
                let a = v.app();
                a.usenet_settings.draft = None;
                a.fields.usenet_value.clear();
                cx.notify()
            })),
    )
}

pub(super) fn render(a: &Desktop, cx: &Context<Player>) -> Div {
    let mut p = col().max_w(px(620.));
    let Some(data) = &a.data else { return p };
    if !data.db.provider_credentials_available() {
        return p.child(muted(
            "Unlock the operating system credential store and restart Nuvio to configure Usenet sources.",
        ));
    }
    if !data.engines.usenet.installed() {
        p = p.child(muted("Playback requires the installed Nuvio Usenet engine."));
    }
    let s = &a.usenet_settings;
    let Some(config) = &s.config else { return p };
    if let Some(draft) = &s.draft {
        return put_source(p, draft, a, cx);
    }
    if s.remove_pending.is_none() && !s.enable_pending {
        p = p.child(super::settings::settings_row(
            "usenet-sorting",
            "Sorting",
            "Change search result priorities",
            "›",
            cx,
            Player::open_usenet_sorting,
        ));
        p = p
            .child(super::settings::settings_row(
                "usenet-statistics",
                "Statistics",
                "Indexer and provider activity",
                "›",
                cx,
                |v, cx| v.open_usenet_measurements("Usenet statistics", cx),
            ))
            .child(super::settings::settings_row(
                "usenet-diagnostics",
                "Diagnostics",
                "Timings for the last Usenet startup",
                "›",
                cx,
                |v, cx| v.open_usenet_measurements("Usenet diagnostics", cx),
            ));
    }
    if s.remove_pending.is_some() {
        return p
            .child(muted(
                "Remove this source and its saved credentials from this profile?",
            ))
            .child(
                row()
                    .child(button(
                        "usenet-confirm-remove",
                        "Remove source",
                        cx,
                        Player::confirm_remove_usenet,
                    ))
                    .child(button("usenet-cancel-remove", "Cancel", cx, |v, cx| {
                        v.app().usenet_settings.remove_pending = None;
                        cx.notify();
                    })),
            );
    }
    if s.enable_pending {
        return p.child(muted("An explicit Usenet search sends the selected title to your configured indexers. Playing a release connects to your configured news providers. Enabling this setting alone makes no connection."))
            .child(row().child(button("usenet-accept","Enable Usenet",cx,Player::confirm_enable_usenet))
            .child(button("usenet-cancel-enable","Cancel",cx,|v,cx|{v.app().usenet_settings.enable_pending=false;cx.notify();})));
    }
    p=p.child(button("usenet-enabled",if config.enabled {"Usenet enabled: On"} else {"Usenet enabled: Off"},cx,|v,cx| {
        let Some(mut config)=v.app().usenet_settings.config.clone()else{return};
        if config.enabled{config.enabled=false;v.save_usenet(config,cx);}
        else{v.app().usenet_settings.enable_pending=true;cx.notify();}
    })).child(muted("Add at least one enabled news provider and one Newznab indexer. Stored credentials stay in this profile."))
        .child(heading("News providers"));
    for (i, provider) in config.providers.iter().enumerate() {
        p = p.child(
            row()
                .child(button(
                    ("usenet-provider", i),
                    if provider.name.is_empty() {
                        String::from("News provider")
                    } else {
                        provider.name.clone()
                    },
                    cx,
                    move |v, cx| {
                        let state = &mut v.app().usenet_settings;
                        if let Some(source) = state.config.as_ref().and_then(|c| c.providers.get(i)).cloned()
                        {
                            state.draft = Some(Draft::Provider(Some(i), source));
                            cx.notify();
                        }
                    },
                ))
                .child(button(
                    ("usenet-remove-provider", i),
                    "Remove…",
                    cx,
                    move |v, cx| {
                        v.app().usenet_settings.remove_pending = Some(Target::Provider(i));
                        cx.notify()
                    },
                )),
        );
    }
    p = p
        .child(button("usenet-new-provider", "Add provider", cx, |v, cx| {
            v.app().usenet_settings.draft = Some(Draft::Provider(None, UsenetProvider::default()));
            cx.notify()
        }))
        .child(heading("Indexers"));
    for (i, indexer) in config.indexers.iter().enumerate() {
        p = p.child(
            row()
                .child(button(
                    ("usenet-indexer", i),
                    if indexer.name.is_empty() {
                        String::from("Newznab indexer")
                    } else {
                        indexer.name.clone()
                    },
                    cx,
                    move |v, cx| {
                        let state = &mut v.app().usenet_settings;
                        if let Some(source) = state.config.as_ref().and_then(|c| c.indexers.get(i)).cloned() {
                            state.draft = Some(Draft::Indexer(Some(i), source));
                            cx.notify();
                        }
                    },
                ))
                .child(button(
                    ("usenet-remove-indexer", i),
                    "Remove…",
                    cx,
                    move |v, cx| {
                        v.app().usenet_settings.remove_pending = Some(Target::Indexer(i));
                        cx.notify()
                    },
                )),
        );
    }
    p.child(button("usenet-new-indexer", "Add indexer", cx, |v, cx| {
        v.app().usenet_settings.draft = Some(Draft::Indexer(None, UsenetIndexer::default()));
        cx.notify()
    }))
}

pub(super) fn search_action(
    a: &Desktop,
    meta: &Arc<MetaDetails>,
    video: &str,
    cx: &Context<Player>,
) -> Option<impl IntoElement> {
    let d = a.data.as_ref()?;
    if !d.engines.usenet.installed() || !d.engines.usenet.configured() {
        return None;
    }
    let metadata = meta.clone();
    let video = video.to_string();
    Some(button(
        "search-built-in-usenet",
        "Search my Usenet indexers",
        cx,
        move |v, cx| v.search_usenet(metadata.clone(), video.clone(), cx),
    ))
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod tests {
    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, px, size};

    fn act<R>(
        app: &mut HeadlessAppContext,
        w: WindowHandle<Player>,
        action: impl FnOnce(&mut Player, &mut Window, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(w.into(), |root, win, cx| {
            root.downcast::<Player>()
                .ok()
                .unwrap()
                .update(cx, |v, cx| action(v, win, cx))
        })
        .unwrap()
    }
    fn wait(app: &mut HeadlessAppContext, w: WindowHandle<Player>, check: impl Fn(&Desktop) -> bool) {
        let now = Instant::now();
        loop {
            app.run_until_parked();
            if act(app, w, |v, _, _| check(v.app())) {
                return;
            }
            assert!(
                now.elapsed() < Duration::from_secs(8),
                "Usenet settings did not settle"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts and disposable database"]
    fn real_desktop_usenet_private_profile_editor() {
        use gpui::EntityInputHandler;
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = base.join("usenet-profile");
        let open_root = root.clone();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), move |w, cx| {
                cx.new(|cx| {
                    let mut player = Player::new(w, cx);
                    player.start_host(move || Host::configured(&open_root, "", ""), cx);
                    player
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| a.data.is_some() && !a.loading);
        act(&mut app, win, |v, _, cx| v.open_setting("Usenet", cx));
        wait(&mut app, win, |a| {
            a.usenet_settings.config.is_some() && !a.loading
        });
        act(&mut app, win, |v, w, cx| {
            let a = v.app();
            a.usenet_settings.draft = Some(Draft::Provider(
                None,
                UsenetProvider {
                    name: "Fixture news server".into(),
                    host: "never-connect.invalid".into(),
                    ..Default::default()
                },
            ));
            v.begin_usenet_field(Control::Password, cx);
            let secret = "generated-smoke-value";
            v.replace_text_in_range(None, secret, w, cx);
            let mut range = None;
            let protected = v.text_for_range(0..secret.len(), &mut range, w, cx).unwrap();
            assert!(protected.chars().all(|c| c == '•'));
            v.apply_usenet_field(cx);
            v.save_usenet_draft(cx);
        });
        wait(&mut app, win, |a| {
            !a.loading
                && a.usenet_settings
                    .config
                    .as_ref()
                    .is_some_and(|c| c.providers.len() == 1)
        });
        act(&mut app, win, |v, _, cx| {
            v.app().usenet_settings.draft = Some(Draft::Indexer(
                None,
                UsenetIndexer {
                    name: "Fixture indexer".into(),
                    api_url: "https://never-connect.invalid".into(),
                    api_key: "generated-indexer-key".into(),
                    ..Default::default()
                },
            ));
            v.save_usenet_draft(cx);
        });
        wait(&mut app, win, |a| {
            !a.loading
                && a.usenet_settings
                    .config
                    .as_ref()
                    .is_some_and(|c| c.indexers.len() == 1)
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        let screenshot = app.capture_screenshot(win.into()).unwrap();
        assert_eq!(screenshot.dimensions(), (1024, 576));
        screenshot.save(base.join("usenet-settings.png")).unwrap();
        let reopened = Host::configured(&root, "", "").unwrap();
        let data = rt().block_on(reopened.select(1, "")).unwrap();
        let config = data.usenet_profile_config().unwrap();
        assert!(
            !config.enabled && !config.first_use_accepted,
            "Saving a draft never opts in or contacts it."
        );
        assert_eq!(config.providers[0].password, "generated-smoke-value");
        assert_eq!(config.indexers[0].api_key, "generated-indexer-key");
    }
}

use crate::services::usenet::{Sorting, sorting_preview};
use nuvio_engines::usenet::ranking::{
    editing::{RankingPreview, starting_draft},
    profile::{StreamRankingKey, StreamRankingProfile},
};

struct SortEditor {
    baseline: Sorting,
    draft: StreamRankingProfile,
    dirty: bool,
    preview: Option<RankingPreview>,
}
impl SortEditor {
    fn new(baseline: Sorting) -> Self {
        Self {
            draft: starting_draft(&baseline.ranking, baseline.sort),
            baseline,
            dirty: false,
            preview: None,
        }
    }
}

impl Player {
    pub(super) fn open_usenet_sorting(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        a.usenet_settings.sorting = None;
        a.navigate(Page::Setting("Usenet sorting".into()), true);
        self.job(async move { data.usenet_sorting() }, cx, |v, sorting, _| {
            v.app().usenet_settings.sorting = Some(SortEditor::new(sorting));
        });
    }

    fn edit_usenet_priorities(
        &mut self,
        change: impl FnOnce(&mut StreamRankingProfile),
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        if !matches!(&a.page, Page::Setting(s) if s == "Usenet sorting") || a.loading {
            return;
        }
        if let Some(editor) = a.usenet_settings.sorting.as_mut() {
            change(&mut editor.draft);
            editor.preview = None;
            editor.dirty = true;
            cx.notify();
        }
    }

    fn save_usenet_priorities(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        if !matches!(&a.page, Page::Setting(s) if s == "Usenet sorting") || a.loading {
            return;
        }
        let (Some(data), Some(editor)) = (a.data.clone(), a.usenet_settings.sorting.as_ref()) else {
            return;
        };
        let (baseline, draft) = (editor.baseline.clone(), editor.draft.clone());
        self.job(
            async move { data.save_usenet_sorting(&baseline, draft) },
            cx,
            |v, sorting, _| {
                if let Some(config) = v.app().usenet_settings.config.as_mut() {
                    config.sort = sorting.sort;
                    config.ranking = sorting.ranking.clone();
                }
                v.app().usenet_settings.sorting = Some(SortEditor::new(sorting));
                v.app().notice = Some("Usenet sorting saved for this profile.".into());
            },
        );
    }
}

fn priority_label(key: StreamRankingKey) -> &'static str {
    match key {
        StreamRankingKey::Tier => "Tier",
        StreamRankingKey::Score => "Score",
        StreamRankingKey::Language => "Language",
        StreamRankingKey::Resolution => "Resolution",
        StreamRankingKey::Quality => "Quality",
        StreamRankingKey::Size => "Size",
        StreamRankingKey::Age => "Age",
        StreamRankingKey::Indexer => "Indexer",
        StreamRankingKey::SizePreference => "Preferred size",
    }
}

pub(super) fn render_sorting(a: &Desktop, cx: &Context<Player>) -> Div {
    use super::settings::settings_row;
    let mut group = col().max_w(px(620.)).gap_2();
    let Some(editor) = &a.usenet_settings.sorting else {
        return group;
    };
    group = group.child(heading("Sort priorities")).child(muted(
        "Earlier priorities are applied first. Changes take effect on the next Usenet search after saving.",
    ));
    for (i, priority) in editor.draft.sort.iter().enumerate() {
        let label = priority_label(priority.key);
        let direction = if priority.descending {
            "Descending"
        } else {
            "Ascending"
        };
        group = group.child(settings_row(
            ("usenet-priority", i),
            format!("{}. {label}", i + 1),
            direction,
            "⇅",
            cx,
            move |v, cx| {
                v.edit_usenet_priorities(
                    |draft| {
                        if let Some(item) = draft.sort.get_mut(i) {
                            item.descending = !item.descending;
                        }
                    },
                    cx,
                );
            },
        ));
        if i > 0 {
            group = group.child(settings_row(
                ("usenet-raise", i),
                format!("Move {label} up"),
                "",
                "↑",
                cx,
                move |v, cx| {
                    v.edit_usenet_priorities(
                        |draft| {
                            if i < draft.sort.len() {
                                draft.sort.swap(i - 1, i);
                            }
                        },
                        cx,
                    );
                },
            ));
        }
        if i + 1 < editor.draft.sort.len() {
            group = group.child(settings_row(
                ("usenet-lower", i),
                format!("Move {label} down"),
                "",
                "↓",
                cx,
                move |v, cx| {
                    v.edit_usenet_priorities(
                        |draft| {
                            if i + 1 < draft.sort.len() {
                                draft.sort.swap(i, i + 1);
                            }
                        },
                        cx,
                    );
                },
            ));
        }
    }
    if editor.dirty && !a.loading {
        group = group
            .child(settings_row(
                "usenet-save-sorting",
                "Save sorting",
                "Use this custom priority order",
                "",
                cx,
                Player::save_usenet_priorities,
            ))
            .child(settings_row(
                "usenet-discard-sorting",
                "Discard sorting changes",
                "",
                "",
                cx,
                |v, cx| {
                    if let Some(editor) = v.app().usenet_settings.sorting.as_mut() {
                        *editor = SortEditor::new(editor.baseline.clone());
                        cx.notify();
                    }
                },
            ));
    }
    group = group.child(settings_row(
        "usenet-preview-sorting",
        "Preview sorting",
        "Rank local samples without contacting an indexer",
        "",
        cx,
        |v, cx| {
            let a = v.app();
            let Some(editor) = a.usenet_settings.sorting.as_mut() else {
                return;
            };
            match sorting_preview(&editor.draft) {
                Ok(preview) => editor.preview = Some(preview),
                Err(error) => a.notice = Some(error),
            }
            cx.notify();
        },
    ));
    if let Some(preview) = &editor.preview {
        for (i, result) in preview.results.iter().enumerate() {
            group = group.child(muted(format!("{}. {}", i + 1, result.title)));
        }
        if !preview.excluded.is_empty() {
            group = group.child(muted(format!(
                "{} excluded by this profile",
                preview.excluded.len()
            )));
        }
    }
    group
}

use nuvio_engines::usenet::stats_models::{StatsContent, StatsPeriod};

impl Player {
    pub(super) fn open_usenet_measurements(&mut self, name: &str, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        a.usenet_settings.stats_config = None;
        a.usenet_settings.stats_reset = false;
        a.navigate(Page::Setting(name.into()), true);
        if name == "Usenet statistics" {
            self.job(async move { data.usenet_profile_config() }, cx, |v, config, _| {
                v.app().usenet_settings.stats_config = Some(config);
            });
        }
        cx.notify();
    }
}

fn measurement_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> gpui::Stateful<Div> {
    let label = label.into();
    let control = button(id, label.clone(), cx, action);
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let control = control.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| super::settings::fixture::capture(&label, bounds),
        )
        .absolute()
        .inset_0(),
    );
    control
}
pub(super) fn render_statistics(a: &Desktop, cx: &Context<Player>) -> Div {
    let mut p = col().max_w(px(620.)).gap_2();
    let (Some(data), Some(config)) = (&a.data, &a.usenet_settings.stats_config) else {
        return p;
    };
    let snapshot = data.engines.usenet.measurements(config);
    p = p.child(muted("Activity measured in this profile session. No release names, source addresses or credentials are kept."));
    let mut periods = row().flex_wrap();
    for (i, (period, label)) in [
        (StatsPeriod::Last7Days, "Last 7 days"),
        (StatsPeriod::Last30Days, "Last 30 days"),
        (StatsPeriod::AllTime, "All time"),
    ]
    .into_iter()
    .enumerate()
    {
        let label = if snapshot.period == period {
            format!("{label} •")
        } else {
            label.to_owned()
        };
        periods = periods.child(measurement_button(
            ("usenet-stat-period", i),
            label,
            cx,
            move |v, cx| {
                if let Some(data) = &v.app().data {
                    data.engines.usenet.set_measurement_filters(Some(period), None);
                }
                cx.notify();
            },
        ));
    }
    let mut content = row().flex_wrap();
    for (i, (kind, label)) in [
        (StatsContent::All, "All"),
        (StatsContent::Movies, "Movies"),
        (StatsContent::Shows, "TV shows"),
    ]
    .into_iter()
    .enumerate()
    {
        let label = if snapshot.content == kind {
            format!("{label} •")
        } else {
            label.to_owned()
        };
        content = content.child(measurement_button(
            ("usenet-stat-content", i),
            label,
            cx,
            move |v, cx| {
                if let Some(data) = &v.app().data {
                    data.engines.usenet.set_measurement_filters(None, Some(kind));
                }
                cx.notify();
            },
        ));
    }
    p = p.child(periods).child(content).child(heading("Indexers"));
    if snapshot.indexers.is_empty() {
        p = p.child(muted("No indexers configured."));
    }
    for (i, stat) in snapshot.indexers {
        p = p.child(heading(format!("Indexer {i}")));
        if let Some(c) = stat.counts {
            p = p
                .child(muted(format!(
                    "{} searches · {} releases · {} empty · {} failed · {} paused",
                    c.searches, c.releases, c.empty_searches, c.failed_searches, c.paused_searches
                )))
                .child(muted(format!(
                    "{} requests · {} failed · {} limited · {} NZB downloads · {} played · {} unavailable",
                    c.requests, c.failed_requests, c.limited_requests, c.grabs, c.played, c.unavailable
                )));
            if let Some(ms) = stat.average_response_ms {
                p = p.child(muted(format!("Average response: {ms} ms")));
            }
        } else {
            p = p.child(muted("No recorded activity for this selection."));
        }
    }
    p = p.child(heading("Providers"));
    if snapshot.providers.is_empty() {
        p = p.child(muted("No providers configured."));
    }
    for (i, stat) in snapshot.providers {
        p = p.child(heading(format!("Provider {i}")));
        if let Some(c) = stat.counts {
            p = p.child(muted(format!(
                "{} sessions · {} articles · {} bytes · {} missing · {} errors · {} failed opens",
                c.sessions, c.articles, c.bytes, c.missing, c.errors, c.failed_opens
            )));
            if let Some(v) = stat.completion {
                p = p.child(muted(format!("Article completion: {v:.1}%")));
            }
            if let Some(ms) = stat.average_first_byte_ms {
                p = p.child(muted(format!("Average first byte: {ms} ms")));
            }
        } else {
            p = p.child(muted("No completed session activity for this selection."));
        }
    }
    if a.usenet_settings.stats_reset {
        p.child(muted(
            "Clear this profile session’s counts? Your filters and diagnostics will stay.",
        ))
        .child(
            row()
                .child(measurement_button(
                    "usenet-stats-cancel",
                    "Cancel reset",
                    cx,
                    |v, cx| {
                        v.app().usenet_settings.stats_reset = false;
                        cx.notify();
                    },
                ))
                .child(measurement_button(
                    "usenet-stats-confirm",
                    "Clear statistics",
                    cx,
                    |v, cx| {
                        let a = v.app();
                        if a.usenet_settings.stats_reset
                            && matches!(&a.page, Page::Setting(s) if s == "Usenet statistics")
                            && let Some(data) = &a.data
                        {
                            data.engines.usenet.reset_measurements();
                        }
                        a.usenet_settings.stats_reset = false;
                        cx.notify();
                    },
                )),
        )
    } else {
        p.child(measurement_button(
            "usenet-stats-reset",
            "Reset statistics",
            cx,
            |v, cx| {
                v.app().usenet_settings.stats_reset = true;
                cx.notify();
            },
        ))
    }
}

pub(super) fn render_diagnostics(a: &Desktop) -> Div {
    let mut p = col()
        .max_w(px(620.))
        .gap_2()
        .child(heading("Last Usenet startup"));
    let Some(data) = &a.data else { return p };
    if !data.engines.usenet.installed() {
        p = p.child(muted("The local Usenet engine is not installed."));
    }
    let Some(report) = data.engines.usenet.last_startup_report() else {
        return p.child(muted(
            "No measured startup in this profile session. Start a Usenet release to record timings.",
        ));
    };
    for (label, elapsed) in [
        ("First frame", report.total_ms),
        ("Engine start", report.engine_boot_ms),
        ("Open session", report.session_ms),
        ("Handoff", report.handoff_ms),
        ("Player to first frame", report.player_ms),
        ("Decoder setup", report.decoder_setup_ms),
        ("NZB loading", report.nzb_load_ms),
        ("Article first bytes", report.first_media_bytes_ms),
        ("NZB parse", report.nzb_parse_ms),
    ] {
        let value = elapsed.map_or_else(|| "Not measured".to_owned(), |ms| format!("{ms:.0} ms"));
        p = p.child(muted(format!("{label}: {value}")));
    }
    p.child(muted(
        "Stages can overlap. Opening Diagnostics does not run a connection test.",
    ))
}
