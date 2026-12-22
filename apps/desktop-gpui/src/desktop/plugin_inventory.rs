use super::*;
use crate::services::plugin_inventory::{Inventory, RepositoryKey, Revoke};
#[path = "plugin_inventory/preview.rs"]
pub(super) mod preview;

#[derive(Clone)]
pub(super) struct Confirmation {
    target: Change,
    name: String,
}

#[derive(Clone)]
enum Change {
    Revoke(Revoke),
    Remove(RepositoryKey),
}

impl Player {
    fn request_plugin_revoke(&mut self, target: Revoke, name: String, cx: &mut Context<Self>) {
        self.request_plugin_change(Change::Revoke(target), name, cx);
    }

    fn request_plugin_change(&mut self, target: Change, name: String, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading || !matches!(&a.page, Page::Setting(name) if name == "Plugins") {
            return;
        }
        a.native_settings.plugin_confirmation = Some(Confirmation { target, name });
        cx.notify();
    }

    fn confirm_plugin_change(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading || !matches!(&a.page, Page::Setting(name) if name == "Plugins") {
            return;
        }
        let Some(pending) = a.native_settings.plugin_confirmation.take() else {
            return;
        };
        let Some(data) = a.data.clone() else { return };
        let removing = matches!(pending.target, Change::Remove(_));
        self.job(
            async move {
                match pending.target {
                    Change::Remove(key) => data.remove_plugin_repository(key),
                    Change::Revoke(target) => data.revoke_plugin_consent(target),
                }
            },
            cx,
            move |v, state, _| {
                let a = v.app();
                a.native_settings.installed_plugins = Some(state);
                a.notice = Some(
                    if removing {
                        "Repository and providers removed on this device. No plugin ran."
                    } else {
                        "Saved fallback permissions updated. No plugin ran."
                    }
                    .into(),
                );
            },
        );
    }
}

pub(super) fn screen(mut p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    p = p.child(muted("Plugins do not run in this app. This page shows the current profile's saved plugin inventory and fallback permissions."));
    let Some(Inventory {
        fallback_enabled,
        group_by_repository,
        inherited,
        repositories,
        capped,
    }) = a.native_settings.installed_plugins.as_ref()
    else {
        return p.child(muted(if a.loading {
            "Reading installed plugin metadata…"
        } else {
            "The plugin inventory is unavailable."
        }));
    };
    if *inherited {
        p = p.child(muted("This profile inherits the primary profile's plugins. Switch to the primary profile to revoke saved permissions."));
    }
    if !*inherited {
        p = p.child(settings_row(
            "plugin-catalog-preview",
            "Preview repository metadata",
            "Read a public manifest without installing its providers",
            "›",
            cx,
            |v, cx| v.open_plugin_catalog_preview(None, cx),
        ));
    }
    if repositories.is_empty() {
        return p.child(muted("No installed plugin repositories in this profile."));
    }
    p = p
        .child(section("Overview"))
        .child(muted(if *fallback_enabled {
            "Saved fallback permission: On"
        } else {
            "Saved fallback permission: Off"
        }))
        .child(muted(if *group_by_repository {
            "Fallback stream grouping: By repository"
        } else {
            "Fallback stream grouping: By provider"
        }));
    if let Some(pending) = &a.native_settings.plugin_confirmation {
        let (question, description, confirm, detail) = match pending.target {
            Change::Revoke(_) => (
                format!("Revoke fallback permission for {}?", pending.name),
                "This writes only the saved fallback preference. It does not remove any repository, settings or code. Close and reopen the fallback app if it is running.",
                "Revoke permission",
                "Turn off the saved fallback permission",
            ),
            Change::Remove(_) => (
                format!("Remove {}?", pending.name),
                "The repository and its providers will be removed from this profile on this device. Cached files and preferences stay. Close and reopen the fallback if it is running.",
                "Remove repository",
                "This does not contact the repository or change the cloud copy",
            ),
        };
        return p.child(
            col()
                .p_3()
                .gap_2()
                .rounded(px(8.))
                .bg(rgb(0x28282d))
                .child(div().child(question))
                .child(muted(description))
                .child(settings_row(
                    "cancel-plugin-revoke",
                    "Cancel",
                    "",
                    "",
                    cx,
                    |v, cx| {
                        v.app().native_settings.plugin_confirmation = None;
                        cx.notify();
                    },
                ))
                .child(settings_row(
                    "confirm-plugin-change",
                    confirm,
                    detail,
                    "",
                    cx,
                    Player::confirm_plugin_change,
                )),
        );
    }
    if *fallback_enabled && !*inherited {
        p = p.child(settings_row(
            "disable-all-fallback-plugins",
            "Turn off all fallback plugins",
            "Revoke the saved global permission for this profile",
            "",
            cx,
            |v, cx| {
                v.request_plugin_revoke(Revoke::All, "all plugins".into(), cx);
            },
        ));
    }
    if *capped {
        p = p.child(muted(
            "Only the first 64 repositories and 256 providers are shown.",
        ));
    }
    p = p.child(section("Installed repositories"));
    for (group, repo) in repositories.iter().enumerate() {
        let mut detail = repo.host.clone();
        if let Some(v) = &repo.version {
            detail.push_str(&format!(" · Version {v}"));
        }
        p = p
            .child(div().font_weight(FontWeight::SEMIBOLD).child(repo.title.clone()))
            .child(muted(detail));
        if let Some(target) = &repo.removal {
            let saved = target.clone();
            p = p.child(settings_row(
                ("review-saved-plugin-repo", group),
                "Review saved repository metadata",
                "Check the current manifest without updating the fallback inventory",
                "",
                cx,
                move |v, cx| v.open_plugin_catalog_preview(Some(saved.clone()), cx),
            ));
            let target = target.clone();
            let name = repo.title.clone();
            let label = format!("Remove {name}…");
            p = p.child(settings_row(
                ("remove-plugin-repository", group),
                label,
                "Remove the saved repository and its providers from this profile",
                "",
                cx,
                move |v, cx| v.request_plugin_change(Change::Remove(target.clone()), name.clone(), cx),
            ));
        }
        if repo.providers.is_empty() {
            p = p.child(muted("No supported provider records."));
        }
        for (i, provider) in repo.providers.iter().enumerate() {
            let mut description = if !provider.in_manifest {
                "Unavailable in saved manifest"
            } else if provider.fallback_enabled {
                "Saved provider permission: On"
            } else {
                "Saved provider permission: Off"
            }
            .to_owned();
            if let Some(v) = &provider.version {
                description.push_str(&format!(" · Version {v}"));
            }
            if !provider.kinds.is_empty() {
                description.push_str(&format!(" · {}", provider.kinds.join(", ")));
            }
            if provider.exposes_settings {
                description.push_str(" · Dynamic settings available only in the fallback");
            }
            if provider.fallback_enabled && !*inherited {
                let key = provider.key.clone();
                let name = provider.title.clone();
                p = p.child(settings_row(
                    ("revoke-plugin", group * 256 + i),
                    provider.title.clone(),
                    description,
                    "Revoke…",
                    cx,
                    move |v, cx| v.request_plugin_revoke(Revoke::Provider(key.clone()), name.clone(), cx),
                ));
            } else {
                p = p.child(
                    col()
                        .p_3()
                        .gap_1()
                        .rounded(px(8.))
                        .bg(rgb(0x202126))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(provider.title.clone()),
                        )
                        .child(muted(description)),
                );
            }
        }
    }
    p
}
