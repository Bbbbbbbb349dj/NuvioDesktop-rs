//! Native addon management; mutations go through the active profile's repository.
use super::{
    view::{button, col, input, muted, row},
    *,
};
use gpui::{Div, ElementId, FontWeight, Role, Stateful, div, px, rgb, rgba, svg};

pub(super) struct Removal {
    owner: Arc<nuvio_storage::Database>,
    profile: i32,
    addon: nuvio_storage::StoredAddon,
    focus: gpui::FocusHandle,
    no: gpui::FocusHandle,
    yes: gpui::FocusHandle,
    previous: Option<gpui::FocusHandle>,
}

fn on_addons(a: &Desktop) -> bool {
    matches!(&a.page, Page::Section(Section::Addons))
}

impl Player {
    pub(super) fn prefill_manifest(&mut self, manifest: String, cx: &mut Context<Self>) {
        self.section(Section::Addons, cx);
        let a = self.app();
        a.fields.addon = manifest;
        a.fields.focus_on(Field::Addon);
        cx.notify();
    }

    pub(super) fn reorder_addon(&mut self, url: String, earlier: bool, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move {
                d.own_addons()?;
                let repo = d.addons();
                let mut ids = repo
                    .load()
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .map(|a| a.manifest_url)
                    .collect::<Vec<_>>();
                let i = ids
                    .iter()
                    .position(|u| u == &url)
                    .ok_or("That addon is no longer installed.")?;
                let swap = if earlier {
                    i.checked_sub(1)
                } else {
                    (i + 1 < ids.len()).then_some(i + 1)
                };
                if let Some(j) = swap {
                    ids.swap(i, j);
                }
                repo.reorder(&ids).map_err(|_| "Could not reorder addons.".into())
            },
            cx,
            |v, rows, _| v.app().addons = rows,
        )
    }

    fn configure_installed_addon(&mut self, selected: String, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move { d.addon_configuration(&selected) },
            cx,
            |v, page, cx| {
                if matches!(v.app().page, Page::Section(Section::Addons)) {
                    cx.open_url(&page)
                }
            },
        )
    }

    pub(super) fn begin_addon_removal(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.as_ref() else { return };
        if a.loading || !on_addons(a) || data.own_addons().is_err() {
            return;
        }
        let Some(row) = a.addons.iter().find(|row| row.manifest_url == url) else {
            return;
        };
        let dialog = Removal {
            owner: data.db.clone(),
            profile: data.profile,
            addon: nuvio_storage::StoredAddon {
                manifest_url: row.manifest_url.clone(),
                manifest: row.manifest.clone(),
                user_set_name: row.user_set_name.clone(),
                enabled: row.enabled,
            },
            focus: cx.focus_handle(),
            no: cx.focus_handle(),
            yes: cx.focus_handle(),
            previous: window.focused(cx),
        };
        dialog.focus.focus(window, cx);
        a.addon_remove = Some(dialog);
        cx.notify();
    }

    fn close_addon_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Removal> {
        let dialog = self.app().addon_remove.take()?;
        dialog.previous.as_ref().unwrap_or(&self.focus).focus(window, cx);
        cx.notify();
        Some(dialog)
    }

    pub(super) fn addon_removal_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let a = self.app();
        let Some(dialog) = a.addon_remove.as_ref().filter(|_| on_addons(a)) else {
            return false;
        };
        match event.keystroke.key.as_str() {
            "escape" => {
                self.close_addon_removal(window, cx);
            }
            "tab" => {
                let on_no = dialog.no.is_focused(window);
                let on_yes = dialog.yes.is_focused(window);
                let go_yes = if event.keystroke.modifiers.shift {
                    !on_yes
                } else {
                    on_no
                };
                (if go_yes { &dialog.yes } else { &dialog.no }).focus(window, cx);
            }
            "enter" | "space" if !event.is_held && !event.keystroke.modifiers.modified() => {
                if dialog.no.is_focused(window) {
                    self.close_addon_removal(window, cx);
                } else if dialog.yes.is_focused(window) {
                    self.remove_addon(window, cx);
                }
            }
            _ => {}
        }
        cx.stop_propagation();
        true
    }

    pub(super) fn remove_addon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading || !on_addons(a) {
            return;
        }
        let Some(d) = a.data.clone() else { return };
        let Some(dialog) = self.close_addon_removal(window, cx) else {
            return;
        };
        if d.profile != dialog.profile || !Arc::ptr_eq(&d.db, &dialog.owner) || d.own_addons().is_err() {
            return;
        }
        let expected = dialog.addon;
        // An explicit Yes must stop this session from sending any remaining tracking events,
        // even if the underlying row is concurrently changed and the deletion is refused.
        self.app().library_events.revoke(&expected.manifest_url);
        self.job(
            async move {
                d.own_addons()?;
                let removed =
                    d.db.remove_addon_if_unchanged(d.profile, &expected)
                        .map_err(|_| "Could not remove addon.")?;
                Ok((removed, d.addon_list()?))
            },
            cx,
            |v, (removed, rows), _| {
                let a = v.app();
                if !removed {
                    a.notice = Some("The addon changed or was removed. Review the current list.".into());
                }
                a.addons = rows;
            },
        )
    }

    pub(super) fn refresh_native_addon(&mut self, url: String, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        a.library_events.revoke(&url);
        self.job(async move {
            d.own_addons()?;
            // An ordinary provider must not turn into a tracking provider through refresh
            // without repeating the explicit permission step.
            let r=d.addons();
            let old=r.load().map_err(|e|e.to_string())?.into_iter().find(|a|a.manifest_url==url).ok_or("That addon is no longer installed.")?;
            let manifest=d.client.fetch_manifest(&url,true).await.map_err(|_|"Could not refresh addon.")?;
            let allowed=old.manifest.as_ref().is_some_and(|m|m.is_tracking_addon() && m.id==manifest.id);
            if manifest.is_tracking_addon()&&!allowed{return Err("This addon changed its tracking permissions. Remove it and review the new manifest before reinstalling.".into())}
            let mut rows=r.load().map_err(|e|e.to_string())?;
            let current=rows.iter_mut().find(|a|a.manifest_url==url).ok_or("That addon is no longer installed.")?;
            // Another writer may already have removed the consent-bearing manifest.
            if manifest.is_tracking_addon()&&!current.manifest.as_ref().is_some_and(|m|m.is_tracking_addon()&&m.id==manifest.id) {
                return Err("The addon changed. Review its tracking permissions before reinstalling.".into());
            }
            current.manifest=Some(manifest);
            r.replace_all(&rows).map_err(|_|"Could not save refreshed addon.")?;
            Ok(rows)
        },cx,|v,rows,_|v.app().addons=rows);
    }
}
pub(super) fn removal_dialog(a: &Desktop, cx: &Context<Player>) -> Option<Stateful<Div>> {
    let modal = a.addon_remove.as_ref().filter(|_| on_addons(a))?;
    let title = crate::locale::tr(cx, "addons_delete_confirm_title", "Delete addon?");
    let message = crate::locale::tr(
        cx,
        "action_delete_confirm_message",
        "Are you sure you want to delete it?",
    );
    let action = |id, caption, focus: &gpui::FocusHandle, fill, ink| {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(caption)
            .track_focus(focus)
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .h(px(48.))
            .rounded(px(16.))
            .bg(rgb(fill))
            .text_color(rgb(ink))
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(14.))
            .flex()
            .justify_center()
            .items_center()
            .cursor_pointer()
            .focus_visible(|e| e.border_1().border_color(rgb(0xf5f7f8)))
            .child(caption)
    };
    let no = action(
        "cancel-addon-remove",
        crate::locale::tr(cx, "action_no", "No"),
        &modal.no,
        0x2a2a2a,
        0xf5f7f8,
    )
    .on_click(cx.listener(|v, _, w, cx| {
        v.close_addon_removal(w, cx);
    }));
    let yes = action(
        "confirm-addon-remove",
        crate::locale::tr(cx, "action_yes", "Yes"),
        &modal.yes,
        0xe36a8a,
        0x100b0e,
    )
    .on_click(cx.listener(|v, _, w, cx| v.remove_addon(w, cx)));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let (no, yes) = (
        super::catalog_fixture::addon_delete_hit(no, "no"),
        super::catalog_fixture::addon_delete_hit(yes, "yes"),
    );
    Some(
        div()
            .id("addon-removal-modal")
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&modal.focus)
            .tab_group()
            .tab_stop(false)
            .child(
                div()
                    .id("addon-removal-scrim")
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000099))
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.close_addon_removal(w, cx);
                    })),
            )
            .flex()
            .justify_center()
            .items_center()
            .px(px(20.))
            .child(
                div()
                    .id("addon-removal-panel")
                    .relative()
                    .top(px(1.))
                    .role(Role::Dialog)
                    .aria_label(title)
                    .occlude()
                    .w_full()
                    .max_w(px(560.))
                    .rounded(px(28.))
                    .border_1()
                    .border_color(rgb(0x383838))
                    .bg(rgb(0x1a1a1a))
                    .p(px(19.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(19.4))
                            .line_height(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xf5f7f8))
                            .child(title),
                    )
                    .child(
                        div()
                            .mt(px(8.))
                            .relative()
                            .top(px(3.))
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .text_color(rgb(0xb8bec5))
                            .child(message),
                    )
                    .child(row().mt(px(21.)).gap(px(10.)).child(no).child(yes)),
            ),
    )
}

fn icon_action(
    id: impl Into<ElementId>,
    name: String,
    icon: &'static str,
    tint: u32,
    cx: &Context<Player>,
    call: impl Fn(&mut Player, &mut Window, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .size(px(44.))
        .rounded(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(rgb(0x282828)))
        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)))
        .child(svg().path(icon).size(px(22.)).text_color(rgb(tint)))
        .on_click(cx.listener(move |v, _, w, cx| call(v, w, cx)))
}
fn label(t: &'static str) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(15.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(0x989d9f))
        .child(t)
}
pub(super) fn render(a: &Desktop, cx: &Context<Player>) -> Div {
    let c = super::shell::colors(a);
    let surface = rgb(c.background_elevated.to_rgb_u32());
    let card = rgb(c.background_card.to_rgb_u32());
    let can_edit = a.data.as_ref().is_some_and(|d| d.own_addons().is_ok());
    let active = a.addons.iter().filter(|x| x.is_active()).count();
    let catalogs = a
        .addons
        .iter()
        .filter(|x| x.is_active())
        .filter_map(|x| x.manifest.as_ref())
        .map(|m| m.catalogs.len())
        .sum::<usize>();
    let title = row()
        .h(px(54.))
        .gap(px(12.))
        .child(icon_action(
            "addon-back",
            "Back to Settings".into(),
            "addon-arrowBack",
            0xf5f5f5,
            cx,
            |v, _, cx| v.section(Section::Settings, cx),
        ))
        .child(
            div()
                .text_size(px(40.))
                .line_height(px(48.))
                .font_weight(FontWeight::BOLD)
                .child(crate::locale::tr(cx, "addons_overview_addons", "Addons")),
        );
    let mut p = col()
        .px(px(16.))
        .pt(px(8.))
        .pb_4()
        .gap(px(12.))
        .child(title)
        .child(label(crate::locale::tr(
            cx,
            "addons_section_overview",
            "Overview",
        )));
    let mut summary = row().h(px(100.)).gap_0().rounded(px(24.)).bg(surface);
    for (i, (value, title)) in [
        (
            a.addons.len(),
            crate::locale::tr(cx, "addons_overview_addons", "Addons"),
        ),
        (active, crate::locale::tr(cx, "addons_overview_active", "Active")),
        (
            catalogs,
            crate::locale::tr(cx, "addons_overview_catalogs", "Catalogs"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        if i > 0 {
            summary = summary.child(div().w(px(1.)).h(px(64.)).bg(card));
        }
        summary = summary.child(
            col()
                .flex_1()
                .gap_0()
                .items_center()
                .child(
                    div()
                        .text_size(px(26.))
                        .line_height(px(29.))
                        .font_weight(FontWeight::BOLD)
                        .child(value.to_string()),
                )
                .child(muted(title)),
        );
    }
    p = p.child(summary);
    if can_edit {
        let field = input(
            Field::Addon,
            "addon-url",
            crate::locale::tr(cx, "addons_input_placeholder", "Addon URL"),
            a,
            cx,
        )
        .max_w_full()
        .py(px(15.))
        .rounded(px(12.))
        .bg(card);
        let ready = !a.fields.addon.trim().is_empty() && !a.loading;
        let mut submit = div()
            .flex()
            .justify_center()
            .items_center()
            .h(px(52.))
            .rounded(px(16.))
            .font_weight(FontWeight::SEMIBOLD);
        let add = if ready {
            submit = submit
                .bg(rgb(c.secondary.to_rgb_u32()))
                .text_color(rgb(c.on_secondary.to_rgb_u32()));
            submit
                .id("install-addon")
                .role(Role::Button)
                .aria_label(crate::locale::tr(cx, "addons_install_button", "Install Addon"))
                .tab_index(0)
                .cursor_pointer()
                .on_click(cx.listener(|v, _, _, cx| v.install(cx)))
                .child(crate::locale::tr(cx, "addons_install_button", "Install Addon"))
        } else {
            submit
                .bg(rgb(0x707070))
                .text_color(rgb(0x444444))
                .id("install-disabled")
                .child(crate::locale::tr(cx, "addons_install_button", "Install Addon"))
        };
        p = p
            .child(label(crate::locale::tr(
                cx,
                "addons_section_add_addon",
                "Add Addon",
            )))
            .child(
                col()
                    .p(px(18.))
                    .gap(px(18.))
                    .rounded(px(24.))
                    .bg(surface)
                    .child(field)
                    .child(add),
            );
    } else {
        p = p.child(muted(
            "This profile inherits addons. Manage them from the primary profile.",
        ));
    }
    p = p.child(label(crate::locale::tr(
        cx,
        "addons_section_installed",
        "Installed Addons",
    )));
    if a.addons.is_empty() && !a.loading {
        p = p.child(muted(crate::locale::tr(
            cx,
            "addons_empty_title",
            "No addons installed yet.",
        )))
    }
    for (i, addon) in a.addons.iter().enumerate() {
        let name = addon.display_title();
        let caption = addon.manifest.as_ref().map_or_else(
            || "Manifest unavailable".into(),
            |m| format!("Version {}", m.version),
        );
        let base = addon.clone();
        let mut header = row()
            .items_start()
            .child(
                div()
                    .size(px(64.))
                    .rounded(px(20.))
                    .bg(card)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path("addon-extension")
                            .size(px(32.))
                            .text_color(rgb(0x74bcdf)),
                    ),
            )
            .child(
                col()
                    .flex_1()
                    .gap_0()
                    .child(
                        div()
                            .text_size(px(26.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name.clone()),
                    )
                    .child(muted(caption)),
            );
        if can_edit {
            header = header.child(
                div()
                    .id(("addon-enabled", i))
                    .role(Role::Button)
                    .aria_label(format!(
                        "{} {name}",
                        if addon.enabled { "Disable" } else { "Enable" }
                    ))
                    .tab_index(0)
                    .cursor_pointer()
                    .rounded_full()
                    .w(px(52.))
                    .h(px(32.))
                    .mt_2()
                    .flex()
                    .items_center()
                    .when(addon.enabled, |x| x.justify_end())
                    .px(px(4.))
                    .bg(rgb(if addon.enabled {
                        c.secondary.to_rgb_u32()
                    } else {
                        0x464646
                    }))
                    .child(div().size(px(24.)).rounded_full().bg(rgb(if addon.enabled {
                        c.on_secondary.to_rgb_u32()
                    } else {
                        0xb3b3b3
                    })))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if !v.app().loading {
                            v.toggle_addon(base.clone(), cx)
                        }
                    })),
            )
        }
        let mut body = col()
            .p(px(18.))
            .gap_3()
            .rounded(px(24.))
            .bg(surface)
            .child(header);
        if addon.manifest.as_ref().is_some_and(|m| m.is_tracking_addon()) {
            body = body.child(muted("Tracking enabled by consent for this addon."));
        }
        if can_edit {
            let mut tools = row().justify_end();
            for (earlier, label) in [(true, "Move up"), (false, "Move down")] {
                if (earlier && i == 0) || (!earlier && i + 1 == a.addons.len()) {
                    continue;
                }
                let url = addon.manifest_url.clone();
                tools = tools.child(
                    button(
                        (label, i),
                        if earlier { "↑" } else { "↓" },
                        cx,
                        move |v, cx| v.reorder_addon(url.clone(), earlier, cx),
                    )
                    .aria_label(format!("{label}: {name}")),
                );
            }
            let refresh = addon.manifest_url.clone();
            let remove = refresh.clone();
            tools = tools.child(icon_action(
                ("refresh-addon", i),
                format!("Refresh {name}"),
                "addon-refresh",
                0xf5f5f5,
                cx,
                move |v, _, cx| v.refresh_native_addon(refresh.clone(), cx),
            ));
            if services::addon_config::configurable(addon) {
                let selected = addon.manifest_url.clone();
                let label = crate::locale::tr(cx, "addons_configure", "Configure");
                tools = tools.child(icon_action(
                    ("configure-addon", i),
                    format!("{label}: {name}"),
                    "settings-settings",
                    0x9bd5ea,
                    cx,
                    move |v, _, cx| v.configure_installed_addon(selected.clone(), cx),
                ));
            }
            let delete = icon_action(
                ("remove-addon", i),
                format!("Remove {name}"),
                "addon-delete",
                0xe15d87,
                cx,
                move |v, w, cx| v.begin_addon_removal(&remove, w, cx),
            );
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let delete = super::catalog_fixture::addon_delete_hit(delete, "trash");
            tools = tools.child(delete);
            body = body.child(tools);
        }
        p = p.child(body)
    }
    p
}
