use super::*;
use crate::services::plugin_inventory::preview::{Policy, Prepared, Preview};

pub(in crate::desktop) const ROUTE: &str = "Plugin catalog preview";

#[derive(Default)]
pub(in crate::desktop) struct Ui {
    pub(in crate::desktop) policy: Policy,
    pending: Option<Prepared>,
    result: Option<Preview>,
}

impl Ui {
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    pub(in crate::desktop) fn reviewed_for_test(&self) -> bool {
        self.result.as_ref().is_some_and(|p| {
            p.title == "Fixture catalog" && p.providers.len() == 1 && p.providers[0].title == "Demo provider"
        })
    }

    pub(in crate::desktop) fn clear(&mut self) {
        self.pending = None;
        self.result = None;
    }
}

impl Player {
    pub(in crate::desktop) fn open_plugin_catalog_preview(
        &mut self,
        repo: Option<RepositoryKey>,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        if a.loading
            || !matches!(&a.page, Page::Setting(s) if s == "Plugins")
            || a.native_settings
                .installed_plugins
                .as_ref()
                .is_none_or(|i| i.inherited)
        {
            return;
        }
        let Some(data) = a.data.clone() else { return };
        let policy = a.native_settings.plugin_preview.policy.clone();
        let pending = match repo {
            Some(repo) => match data.prepare_installed_plugin_preview(&repo, policy) {
                Ok(target) => Some(target),
                Err(message) => {
                    a.notice = Some(message);
                    cx.notify();
                    return;
                }
            },
            None => None,
        };
        a.fields.plugin_repository.clear();
        a.native_settings.plugin_preview.clear();
        a.native_settings.plugin_preview.pending = pending;
        a.navigate(Page::Setting(ROUTE.into()), true);
        cx.notify();
    }

    pub(in crate::desktop) fn review_plugin_catalog_url(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading || !matches!(&a.page, Page::Setting(s) if s == ROUTE) {
            return;
        }
        let Some(data) = a.data.clone() else { return };
        let policy = a.native_settings.plugin_preview.policy.clone();
        match data.prepare_plugin_preview(&a.fields.plugin_repository, policy) {
            Ok(pending) => {
                a.fields.plugin_repository.clear();
                a.fields.focus = None;
                a.fields.marked = None;
                a.native_settings.plugin_preview.pending = Some(pending);
                a.notice = None;
            }
            Err(message) => a.notice = Some(message),
        }
        cx.notify();
    }

    fn fetch_plugin_catalog_preview(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading || !matches!(&a.page, Page::Setting(s) if s == ROUTE) {
            return;
        }
        let (Some(data), Some(plan)) = (a.data.clone(), a.native_settings.plugin_preview.pending.take())
        else {
            return;
        };
        self.job(
            async move { data.fetch_plugin_preview(plan).await },
            cx,
            |v, result, _| {
                if matches!(&v.app().page, Page::Setting(s) if s == ROUTE) {
                    v.app().native_settings.plugin_preview.result = Some(result);
                }
            },
        );
    }
}

pub(in crate::desktop) fn screen(p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    let mut p = p.child(muted(
        "Preview the public repository manifest only. Nothing is installed, saved, or run.",
    ));
    let preview = &a.native_settings.plugin_preview;
    if let Some(result) = &preview.result {
        p = p
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(result.title.clone()),
            )
            .child(muted(match &result.version {
                Some(version) => format!("{} · Version {version}", result.host),
                None => result.host.clone(),
            }))
            .child(muted(format!(
                "{} declared providers (not installed)",
                result.total
            )));
        for provider in &result.providers {
            p = p
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(provider.title.clone()),
                )
                .child(muted(format!(
                    "{}{}",
                    provider.version.as_deref().unwrap_or(""),
                    if provider.media.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", provider.media.join(", "))
                    }
                )));
        }
        if result.total > result.providers.len() {
            p = p.child(muted("Only the first 48 provider labels are shown."));
        }
        return p.child(settings_row(
            "reset-plugin-preview",
            "Preview another URL",
            "",
            "",
            cx,
            |v, cx| {
                v.app().native_settings.plugin_preview.clear();
                cx.notify();
            },
        ));
    }
    if a.loading {
        return p.child(muted("Reading repository metadata…"));
    }
    if let Some(target) = &preview.pending {
        return p
            .child(muted(format!("Request manifest from {}?", target.host())))
            .child(settings_row(
                "fetch-plugin-preview",
                "Fetch metadata",
                "One read-only request; redirects are not followed",
                "",
                cx,
                Player::fetch_plugin_catalog_preview,
            ))
            .child(settings_row(
                "cancel-plugin-preview",
                "Cancel preview",
                "",
                "",
                cx,
                |v, cx| {
                    v.app().native_settings.plugin_preview.clear();
                    cx.notify();
                },
            ));
    }
    let field = view::input(
        Field::PluginRepository,
        "plugin-manifest-url",
        "https://example.com/plugins",
        a,
        cx,
    );
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let field = field.relative().child(
        gpui::canvas(
            |_, _, _| (),
            |bounds, _, _, _| {
                crate::desktop::settings::fixture::capture(&"Plugin repository URL".into(), bounds);
            },
        )
        .absolute()
        .inset_0(),
    );
    p.child(field).child(settings_row(
        "review-plugin-preview",
        "Review repository URL",
        "Check the address before any request",
        "",
        cx,
        Player::review_plugin_catalog_url,
    ))
}
