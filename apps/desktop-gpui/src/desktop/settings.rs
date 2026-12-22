//! Native Settings routes. Actions are limited to preferences consumed by this client and
//! account operations backed by the existing isolated Rust repositories.
use super::{
    view::{button, col, heading, muted, row},
    *,
};
use crate::services::{
    Catalog,
    settings::{
        self as service, HomeSetting, PlaybackPreferences, PlaybackSetting, StreamAppearance,
        StreamAppearanceChange, StreamBadgePlacement,
    },
    stream_policy::{self, Change as SourceChange, Mode as SourceMode, Scope as SourceScope},
};
use gpui::{Div, ElementId, FocusHandle, FontWeight, Role, SharedString, Stateful, div, px, rgb};
use nuvio_core::{DecoderPriority, home_catalog::HomeCatalogSettings};
use nuvio_player::next_episode::{self, NextEpisodeThresholdMode};
use nuvio_sync::User;
use std::cell::OnceCell;

#[path = "attributions.rs"]
mod attributions;
mod labels;
#[path = "membership.rs"]
mod membership;
#[path = "meta_layout.rs"]
mod meta_layout;
#[path = "release_check.rs"]
mod release_check;

#[path = "plugin_inventory.rs"]
mod plugin_inventory;

#[derive(Default)]
pub(super) struct Screen {
    category: Category,
    category_focus: OnceCell<[FocusHandle; CATEGORIES.len()]>,
    content_focus: OnceCell<FocusHandle>,
    installed_plugins: Option<crate::services::plugin_inventory::Inventory>,
    plugin_confirmation: Option<plugin_inventory::Confirmation>,
    pub(super) plugin_preview: plugin_inventory::preview::Ui,
    playback: Option<PlaybackPreferences>,
    stream_policy: Option<stream_policy::Settings>,
    pub(super) stream_appearance: Option<StreamAppearance>,
    storage: Option<service::Diagnostics>,
    discord_allowed: Option<bool>,
    tracking: Option<service::TrackingStatus>,
    offline_tracking: Option<crate::services::tracking_cache::OfflineTracking>,
    playback_activity: Option<crate::services::tracking_playback::Status>,
    confirm_activity_send: bool,
    home: Option<HomeSettingsView>,
    hero_sources_expanded: bool,
    pub(super) home_display_editor: Option<String>,
    continue_prefs: Option<nuvio_trackers::preferences::ContinueWatchingPreferences>,
    account: Option<(User, bool)>,
    pub(super) membership: crate::services::membership::Summary,
    confirm_progress_download: bool,
    confirm_playback_download: bool,
    addons: Vec<ManagedAddon>,
    languages: Option<LanguageField>,
    playback_picker: Option<PlaybackPicker>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlaybackPicker {
    Decoder,
    HoldSpeed,
}

impl Screen {
    fn category_focus(&self, cx: &gpui::App) -> &[FocusHandle; CATEGORIES.len()] {
        self.category_focus
            .get_or_init(|| std::array::from_fn(|_| cx.focus_handle().tab_index(0).tab_stop(true)))
    }
    fn content_focus(&self, cx: &gpui::App) -> &FocusHandle {
        self.content_focus
            .get_or_init(|| cx.focus_handle().tab_stop(false))
    }
    pub(super) fn discard_plugin_confirmation(&mut self) -> bool {
        self.plugin_confirmation.take().is_some()
    }
    pub(super) fn account_user(&self) -> Option<&User> {
        self.account.as_ref().map(|(user, _)| user)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Category {
    You,
    #[default]
    Look,
    Watch,
    Services,
    System,
}
const CATEGORIES: [(Category, &str, &str); 5] = [
    (Category::You, "You", "settings-person"),
    (Category::Look, "Look", "settings-palette"),
    (Category::Watch, "Watch", "settings-play"),
    (Category::Services, "Services", "settings-link"),
    (Category::System, "System", "settings-settings"),
];
impl Category {
    fn label(self) -> &'static str {
        CATEGORIES
            .into_iter()
            .find(|(c, _, _)| *c == self)
            .map_or("Look", |(_, label, _)| label)
    }
    fn caption(self, cx: &gpui::App) -> &'static str {
        let key = match self {
            Self::You => "settings_group_you",
            Self::Look => "settings_group_look",
            Self::Watch => "settings_group_watch",
            Self::Services => "settings_group_services",
            Self::System => "settings_group_system",
        };
        crate::locale::tr(cx, key, self.label())
    }
}
fn category_for(name: &str) -> Category {
    match name {
        "Account" | "Profiles" => Category::You,
        plugin_inventory::preview::ROUTE => Category::Services,
        "Appearance"
        | "Detail Page"
        | "Streams"
        | "Poster customization"
        | "Hover preview"
        | "Layout"
        | "Home Layout"
        | "Continue Watching"
        | "Custom color"
        | "App language" => Category::Look,
        "Integrations" | "Tracking" | "Plugins" | "TMDB" | "Metadata" | "Usenet" | "Usenet sorting"
        | "Usenet statistics" | "Usenet diagnostics" | "Debrid" => Category::Services,
        "About"
        | "Advanced"
        | "Notifications"
        | "Gamepad"
        | "Licenses & attributions"
        | "Supporters & contributors" => Category::System,
        _ => Category::Watch,
    }
}
pub(super) fn is_settings_page(page: &Page) -> bool {
    matches!(
        page,
        Page::Section(Section::Settings | Section::Addons) | Page::Setting(_)
    )
}
fn select_category(category: Category, v: &mut Player, cx: &mut Context<Player>) {
    let a = v.app();
    a.native_settings.category = category;
    a.fields.get_mut(Field::SettingsSearch).clear();
    if !matches!(a.page, Page::Section(Section::Settings)) {
        v.section(Section::Settings, cx)
    } else {
        a.fields.focus = None;
        cx.notify();
    }
}
/// Blend the release's white/default 7.5% indicator and 15% inner tint with the active theme.
fn tint(surface: u32, accent: u32, alpha: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |result, shift| {
        let base = ((surface >> shift) & 255) as f32;
        let over = ((accent >> shift) & 255) as f32;
        result | (((base + (over - base) * alpha).round() as u32) << shift)
    })
}

fn category_keys(
    index: usize,
    event: &KeyDownEvent,
    v: &mut Player,
    w: &mut Window,
    cx: &mut Context<Player>,
) {
    if event.keystroke.modifiers.modified() {
        return;
    }
    if activate_key(event) {
        cx.stop_propagation();
        select_category(CATEGORIES[index].0, v, cx);
        return;
    }
    let a = v.app();
    let toward_content = if crate::locale::is_rtl(cx) {
        "left"
    } else {
        "right"
    };
    let index = match event.keystroke.key.as_str() {
        "up" => index.saturating_sub(1),
        "down" => (index + 1).min(CATEGORIES.len() - 1),
        "home" => 0,
        "end" => CATEGORIES.len() - 1,
        key if key == toward_content => {
            if matches!(a.page, Page::Section(Section::Settings))
                && let Some(field) = a
                    .input_handles
                    .as_ref()
                    .and_then(|i| i.handle(Field::SettingsSearch))
            {
                a.fields.focus_on(Field::SettingsSearch);
                field.focus(w, cx);
            } else {
                a.native_settings.content_focus(cx).focus(w, cx);
                w.focus_next(cx);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        _ => return,
    };
    a.native_settings.category_focus(cx)[index].focus(w, cx);
    cx.stop_propagation();
    cx.notify();
}

fn category_button(index: usize, a: &Desktop, selected: bool, cx: &Context<Player>) -> Stateful<Div> {
    let (category, label, icon) = CATEGORIES[index];
    let caption = category.caption(cx);
    let theme = shell::colors(a);
    let accent = theme.secondary.to_rgb_u32();
    let indicator = tint(theme.background_elevated.to_rgb_u32(), accent, 0.075);
    let chip = tint(indicator, accent, 0.15);
    let button = div()
        .id(label)
        .role(Role::Tab)
        .aria_selected(selected)
        .aria_label(caption)
        .track_focus(&a.native_settings.category_focus(cx)[index])
        .cursor_pointer()
        .flex()
        .when(crate::locale::is_rtl(cx), |s| {
            s.flex_row_reverse().text_align(gpui::TextAlign::Right)
        })
        .flex_none()
        .items_center()
        .gap_3()
        .mx_3()
        .my(px(2.))
        .px_4()
        .py_3()
        .rounded(px(10.))
        .font_weight(if selected {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_size(px(15.))
        .text_color(rgb(if selected { 0xf5f7f8 } else { 0x969ca3 }))
        .when(selected, |s| s.bg(rgb(indicator)))
        .hover(|s| s.bg(rgb(0x303030)))
        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)))
        .child(
            div()
                .size(px(32.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .when(selected, |s| s.bg(rgb(chip)))
                .child(gpui::svg().path(icon).size(px(24.)).text_color(rgb(if selected {
                    accent
                } else {
                    0x969ca3
                }))),
        )
        .child(caption)
        .on_click(cx.listener(move |v, _, _, cx| select_category(category, v, cx)))
        .on_key_down(cx.listener(move |v, event, w, cx| category_keys(index, event, v, w, cx)));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let button = button.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| {
                fixture::capture(&caption.into(), bounds);
                // A translated category and a settings row may have the same caption.
                fixture::capture(&format!("category:{label}").into(), bounds);
            },
        )
        .absolute()
        .inset_0(),
    );
    button
}
/// Adapt release SettingsScreen.kt's TabletSettingsScreen geometry to the native shell.
pub(super) fn layout(content: Div, a: &Desktop, available_width: f32, cx: &Context<Player>) -> Div {
    let rtl = crate::locale::is_rtl(cx);
    let wide = available_width >= 960.;
    let selected = match &a.page {
        Page::Setting(name) => category_for(name),
        Page::Section(Section::Addons) => Category::Watch,
        _ => a.native_settings.category,
    };
    let top = if a.appearance.layout == nuvio_core::settings::DesktopNavigationLayout::TopBar {
        60.
    } else {
        112.
    };
    let inset = if wide { 40. } else { 16. };
    let external_header = matches!(&a.page,Page::Setting(name) if !handles(name))
        || matches!(a.page, Page::Section(Section::Addons));
    let scroll_id = match &a.page {
        Page::Setting(name) => format!("settings-scroll-{name}"),
        Page::Section(Section::Addons) => "settings-scroll-addons".into(),
        _ => format!("settings-scroll-{}", selected.label()),
    };
    let pane = col()
        .id(scroll_id)
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .gap(px(18.))
        .px(px(inset))
        .pt(px(if wide { top } else { 12. }))
        .pb(px(40.))
        .overflow_y_scroll()
        .when(wide, |pane| {
            pane.tab_group()
                .tab_stop(false)
                .track_focus(a.native_settings.content_focus(cx))
        })
        .when(external_header && !a.back.is_empty(), |r| {
            r.child(back_button(cx))
        })
        .child(content);
    if !wide {
        return div().size_full().min_h_0().flex().child(pane);
    }
    let mut tab_rows = div()
        .id("settings-categories")
        .role(Role::TabList)
        .flex()
        .flex_none()
        .flex_col()
        .gap_0();
    for (index, (category, _, _)) in CATEGORIES.into_iter().enumerate() {
        tab_rows = tab_rows.child(category_button(index, a, selected == category, cx));
    }
    let surface = rgb(shell::colors(a).background_elevated.to_rgb_u32());
    let sidebar = col()
        .id("settings-category-pane")
        .w(px(280.))
        .h_full()
        .min_h_0()
        .flex_none()
        .gap_0()
        .bg(surface)
        .overflow_y_scroll()
        .pt(px(top))
        .child(
            div()
                .px(px(24.))
                .pb(px(20.))
                .text_size(px(39.))
                .line_height(px(48.))
                .font_weight(FontWeight::BOLD)
                .when(rtl, |s| s.text_align(gpui::TextAlign::Right))
                .child(labels::page(cx, "Settings")),
        )
        .child(div().h(px(1.)).bg(rgb(0x49454f)))
        .child(div().pt(px(10.)).child(tab_rows));
    div()
        .flex()
        .flex_row()
        .when(rtl, |s| s.flex_row_reverse())
        .size_full()
        .min_h_0()
        .child(sidebar)
        .child(pane)
}
fn back_button(cx: &Context<Player>) -> Stateful<Div> {
    let caption = crate::locale::tr(cx, "action_back", "Back");
    let control = div()
        .id("settings-back")
        .role(Role::Button)
        .aria_label(caption)
        .tab_index(0)
        .size(px(36.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded(px(12.))
        .hover(|button| button.bg(gpui::rgba(0xf5f7f814)))
        .focus_visible(|button| button.border_1().border_color(rgb(0xf5f7f8)))
        .child(
            gpui::svg()
                .path(if crate::locale::is_rtl(cx) {
                    "settings-back-rtl"
                } else {
                    "settings-back"
                })
                .size(px(20.))
                .text_color(rgb(0xf5f7f8)),
        )
        .on_click(cx.listener(|v, _, _, cx| v.back_screen(cx)))
        .on_key_down(cx.listener(|v, event: &KeyDownEvent, _, cx| {
            if activate_key(event) {
                v.back_screen(cx);
                cx.stop_propagation();
            }
        }));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let control = control.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| fixture::capture(&caption.into(), bounds),
        )
        .absolute()
        .inset_0(),
    );
    control
}

fn screen_heading(name: &str, a: &Desktop, cx: &Context<Player>) -> Div {
    let mut title = row().when(crate::locale::is_rtl(cx), |s| {
        s.flex_row_reverse().text_align(gpui::TextAlign::Right)
    });
    if !a.back.is_empty() {
        title = title.child(back_button(cx))
    }
    title.child(
        div()
            .text_size(px(27.))
            .line_height(px(33.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.to_owned()),
    )
}

pub(super) fn plugin_catalog_preview_route() -> &'static str {
    plugin_inventory::preview::ROUTE
}

pub(super) fn handles(page: &str) -> bool {
    matches!(
        page,
        "Account"
            | "Home Layout"
            | "Detail Page"
            | "Gamepad"
            | "Continue Watching"
            | "Layout"
            | "Streams"
            | "Custom color"
            | "P2P streaming"
            | "Usenet"
            | "Usenet sorting"
            | "Usenet statistics"
            | "Usenet diagnostics"
            | "Media servers"
            | "Tracking"
            | "Playback"
            | "Stream selection"
            | "Player"
            | "Player interface"
            | "Video"
            | "Audio"
            | "Subtitles"
            | "Up Next"
            | "Skip segments"
            | "Content discovery"
            | "Integrations"
            | "Plugins"
            | plugin_inventory::preview::ROUTE
            | "Advanced"
            | "About"
            | "Licenses & attributions"
            | "Supporters & contributors"
    )
}

type HomeSettingsView = (HomeCatalogSettings, Vec<Catalog>, bool, Vec<String>);
fn load_home(data: &Data) -> Result<HomeSettingsView> {
    let settings = data.native_home_settings()?;
    let mut catalogs: Vec<_> = data
        .catalogs()?
        .into_iter()
        .filter(|c| !c.entry.has_required_extra())
        .collect();
    let hero = data.native_home_hero_sources(&catalogs)?;
    service::order_catalogs(&settings, &mut catalogs);
    Ok((settings, catalogs, data.home_trailer_links()?, hero))
}

pub(super) fn open(view: &mut Player, page: &str, cx: &mut Context<Player>) -> bool {
    if page == "Notifications" {
        view.open_notifications(cx);
        return true;
    }
    if !handles(page) {
        return false;
    }
    let a = view.app();
    let Some(data) = a.data.clone() else { return true };
    let host = a.host.clone();
    a.native_settings.languages = None;
    a.native_settings.playback_picker = None;
    a.native_settings.confirm_progress_download = false;
    a.native_settings.confirm_playback_download = false;
    a.native_settings.confirm_activity_send = false;
    a.native_settings.category = category_for(page);
    a.navigate(Page::Setting(page.into()), true);
    match page {
        "Plugins" => {
            a.native_settings.installed_plugins = None;
            view.job(async move { data.installed_plugins() }, cx, |v, state, _| {
                v.app().native_settings.installed_plugins = Some(state);
            });
        }
        "Stream selection" => {
            a.native_settings.stream_policy = None;
            view.job(async move { data.stream_policy() }, cx, |v, policy, _| {
                v.app().native_settings.stream_policy = Some(policy);
            });
        }
        "Playback" | "Player" | "Player interface" | "Video" | "Audio" | "Subtitles" | "Up Next"
        | "Skip segments" => {
            a.native_settings.playback = None;
            view.job(async move { data.native_playback_settings() }, cx, |v, p, _| {
                v.app().native_settings.playback = Some(p)
            });
        }
        "Streams" => {
            a.native_settings.stream_appearance = None;
            view.job(async move { data.stream_appearance() }, cx, |v, prefs, _| {
                v.app().native_settings.stream_appearance = Some(prefs);
            });
        }
        "Custom color" => {
            *a.fields.get_mut(Field::ThemeColor) =
                nuvio_core::theme::format_hex_color(data.theme.custom_color());
            a.fields.focus_on(Field::ThemeColor);
            cx.notify();
        }
        "Home Layout" => {
            a.native_settings.home = None;
            a.native_settings.hero_sources_expanded = false;
            view.job(async move { load_home(&data) }, cx, |v, p, _| {
                v.app().native_settings.home = Some(p)
            });
        }
        "Continue Watching" => {
            a.native_settings.continue_prefs = None;
            view.job(async move { data.continue_preferences() }, cx, |v, p, _| {
                v.app().native_settings.continue_prefs = Some(p)
            });
        }
        page @ ("Integrations" | "Tracking") => {
            a.native_settings.addons.clear();
            a.native_settings.tracking = None;
            a.native_settings.offline_tracking = None;
            a.native_settings.playback_activity = None;
            let offline = page == "Tracking";
            view.job(
                async move {
                    Ok((
                        data.addon_list()?,
                        data.saved_tracking_status()?,
                        if offline {
                            Some(data.offline_tracking()?)
                        } else {
                            None
                        },
                        if offline {
                            Some(data.playback_activity_status()?)
                        } else {
                            None
                        },
                    ))
                },
                cx,
                |v, (p, status, offline, activity), _| {
                    let setting = &mut v.app().native_settings;
                    setting.addons = p;
                    setting.tracking = Some(status);
                    setting.offline_tracking = offline;
                    setting.playback_activity = activity;
                },
            );
        }
        "Advanced" => {
            a.native_settings.storage = None;
            a.native_settings.discord_allowed = None;
            view.job(
                async move { Ok((data.native_diagnostics().ok(), super::discord::allowed(&data)?)) },
                cx,
                |v, (stats, allowed), _| {
                    let preferences = &mut v.app().native_settings;
                    preferences.storage = stats;
                    preferences.discord_allowed = Some(allowed);
                },
            );
        }
        "Account" => {
            a.native_settings.account = None;
            if let Some(Host::Cloud(accounts)) = host {
                view.job(
                    async move {
                        let user = accounts.current_user().await.ok_or("Sign in again.")?;
                        let profiles = accounts
                            .profile_state()
                            .await
                            .map_err(|_| "Could not load your profile preferences.")?;
                        Ok((user, profiles.remember_last_profile_enabled))
                    },
                    cx,
                    |v, p, _| v.app().native_settings.account = Some(p),
                )
            } else {
                cx.notify()
            }
        }
        _ => cx.notify(),
    }
    true
}

impl Player {
    fn change_stream_policy(&mut self, change: SourceChange, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { data.set_stream_policy(change) },
            cx,
            |v, policy, _| {
                v.app().native_settings.stream_policy = Some(policy);
            },
        );
    }

    fn change_stream_appearance(&mut self, change: StreamAppearanceChange, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { data.set_stream_appearance(change) },
            cx,
            |v, prefs, _| {
                v.app().native_settings.stream_appearance = Some(prefs);
            },
        );
    }

    fn playback_setting(&mut self, change: PlaybackSetting, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        self.job(async move { d.set_native_playback(change) }, cx, |v, p, _| {
            v.app().native_settings.playback = Some(p);
            v.app().native_settings.languages = None;
            v.app().native_settings.playback_picker = None;
        })
    }

    fn home_trailers(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move { d.set_home_trailer_links(enabled) },
            cx,
            |v, enabled, cx| {
                let app = v.app();
                if let Some((_, _, trailers, _)) = &mut app.native_settings.home {
                    *trailers = enabled;
                }
                app.home.trailers = enabled;
                if !enabled {
                    v.end_home_preview(cx);
                }
            },
        )
    }

    pub(super) fn save_home_display_name(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading || !matches!(&a.page, Page::Setting(page) if page == "Home Layout") {
            return;
        }
        let Some(key) = a.native_settings.home_display_editor.clone() else {
            return;
        };
        let Some(d) = a.data.clone() else { return };
        let name = a.fields.home_display_name.clone();
        self.job(
            async move {
                d.set_native_home(HomeSetting::CatalogDisplayName(key, name))?;
                load_home(&d)
            },
            cx,
            |v, values, cx| {
                v.app().native_settings.home = Some(values);
                v.cancel_home_display_name(cx);
            },
        );
    }

    pub(super) fn cancel_home_display_name(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        a.native_settings.home_display_editor = None;
        a.fields.home_display_name.clear();
        if a.fields.focus == Some(Field::HomeDisplayName) {
            a.fields.focus = None;
            a.fields.marked = None;
        }
        cx.notify();
    }

    pub(super) fn home_setting(&mut self, change: HomeSetting, cx: &mut Context<Self>) {
        let refresh_home = matches!(&change, HomeSetting::HeroSource(..));
        if self.app().loading {
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move {
                d.set_native_home(change)?;
                load_home(&d)
            },
            cx,
            move |v, p, _| {
                let a = v.app();
                a.native_settings.home = Some(p);
                if refresh_home {
                    a.home.complete = false;
                }
            },
        )
    }

    fn remember_profile(&mut self, user: User, on: bool, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(account) = self.cloud() else { return };
        self.job(
            async move {
                if account.current_user().await.as_ref() != Some(&user) {
                    return Err("Sign in again.".into());
                }
                let p = account
                    .set_remember_last_profile(on)
                    .await
                    .map_err(|_| "Could not save your profile preference.")?;
                Ok((user, p.remember_last_profile_enabled))
            },
            cx,
            |v, p, _| v.app().native_settings.account = Some(p),
        )
    }

    fn set_discord_presence(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        // Apply revocation to the current session immediately even if disk persistence fails.
        if !enabled {
            self.app().presence.end();
        }
        self.job(
            async move { super::discord::set_allowed(&data, enabled) },
            cx,
            |v, saved, _| {
                v.app().native_settings.discord_allowed = Some(saved);
            },
        );
    }

    fn trim_settings_artwork(&mut self, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(async move { data.trim_artwork_cache() }, cx, |v, stats, cx| {
            let a = v.app();
            a.artwork.clear(cx);
            a.native_settings.storage = Some(stats);
            a.notice = Some("Artwork cache trimmed to its normal storage budget.".into());
        });
    }

    fn change_playback_activity(&mut self, enabled: Option<bool>, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.app().native_settings.confirm_activity_send = false;
        self.job(
            async move {
                if let Some(on) = enabled {
                    data.set_playback_activity(on)
                } else {
                    data.clear_playback_activity()
                }
            },
            cx,
            |v, status, _| {
                v.app().native_settings.playback_activity = Some(status);
            },
        );
    }

    fn send_playback_activity(&mut self, cx: &mut Context<Self>) {
        if self.app().loading || !self.app().native_settings.confirm_activity_send {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.app().native_settings.confirm_activity_send = false;
        self.job(
            async move {
                let result = data.send_trakt_activity().await;
                let status = data.playback_activity_status()?;
                Ok((result, status))
            },
            cx,
            |v, (result, status), _| {
                let a = v.app();
                a.native_settings.playback_activity = Some(status);
                a.notice = Some(match result {
                    Ok(sent) => format!("Sent {sent} movie activity item(s) to Trakt."),
                    Err(message) => message,
                });
            },
        );
    }

    fn download_playback_preferences(&mut self, user: User, cx: &mut Context<Self>) {
        if self.app().loading || !self.app().native_settings.confirm_playback_download {
            return;
        }
        let (Some(data), Some(account)) = (self.app().data.clone(), self.cloud()) else {
            return;
        };
        self.app().native_settings.confirm_playback_download = false;
        self.job(
            async move { data.download_playback_preferences(&account, &user).await },
            cx,
            |v, result, _| {
                let a = v.app();
                a.native_settings.playback = None;
                a.notice = Some(match result {
                    None => "There are no saved cloud preferences for this profile.".into(),
                    Some(0) => "No supported playback preferences changed.".into(),
                    Some(1) => "Updated 1 playback preference for this profile.".into(),
                    Some(count) => format!("Updated {count} playback preferences for this profile."),
                });
            },
        );
    }

    fn download_watch_progress(&mut self, user: User, cx: &mut Context<Self>) {
        if self.app().loading || !self.app().native_settings.confirm_progress_download {
            return;
        }
        let (Some(data), Some(account)) = (self.app().data.clone(), self.cloud()) else {
            return;
        };
        self.app().native_settings.confirm_progress_download = false;
        self.job(
            async move { data.download_watch_progress(&account, &user).await },
            cx,
            |v, count, _| {
                v.app().notice = Some(match count {
                    0 => "No new supported playback progress was found.".into(),
                    1 => "Added 1 playback progress entry to this profile.".into(),
                    n => format!("Added {n} playback progress entries to this profile."),
                });
            },
        );
    }

    fn sync_library(&mut self, user: User, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let (Some(d), Some(account)) = (self.app().data.clone(), self.cloud()) else {
            return;
        };
        self.job(
            async move {
                d.sync_library_now(&account, &user).await?;
                d.library()
            },
            cx,
            |v, items, _| {
                v.app().lib = items;
                v.app().notice = Some("Library synchronized.".into());
            },
        )
    }
}

fn section(name: &str) -> Div {
    col().gap_1().child(
        div()
            .mt_2()
            .mb_1()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0xbdbdbd))
            .child(name.to_owned()),
    )
}
pub(super) fn activate_key(event: &KeyDownEvent) -> bool {
    let mods = event.keystroke.modifiers;
    !event.is_held
        && !mods.platform
        && !mods.control
        && !mods.alt
        && !mods.shift
        && matches!(event.keystroke.key.as_str(), "enter" | "space")
}

pub(super) fn page_caption<'a>(page: &'a str, cx: &gpui::App) -> &'a str {
    labels::page(cx, page)
}

pub(super) fn settings_row(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    trailing: impl Into<SharedString>,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let title = title.into();
    let description: SharedString = description.into();
    let trailing: SharedString = trailing.into();
    let action = std::rc::Rc::new(action);
    let rtl = crate::locale::is_rtl(cx);
    let click = action.clone();
    let button = div()
        .id(id)
        .role(Role::Button)
        .aria_label(title.clone())
        .aria_description(description.clone())
        .tab_index(0)
        .cursor_pointer()
        .flex()
        .flex_none()
        .when(rtl, |s| s.flex_row_reverse().text_align(gpui::TextAlign::Right))
        .items_center()
        .justify_between()
        .gap_4()
        .w_full()
        .min_h(px(64.))
        .px_4()
        .py_2()
        .rounded(px(10.))
        .bg(rgb(shell::palette().background_card.to_rgb_u32()))
        .hover(|s| s.bg(rgb(0x303030)))
        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)))
        .child(
            col()
                .gap_1()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title.clone()))
                .child(muted(description).text_sm()),
        )
        .child(div().flex_none().text_sm().text_color(rgb(0xbdbdbd)).child(
            if rtl && trailing.as_ref() == "›" {
                SharedString::from("‹")
            } else {
                trailing.clone()
            },
        ))
        .on_click(cx.listener(move |v, _, _, cx| click(v, cx)))
        .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
            if activate_key(event) {
                cx.stop_propagation();
                action(v, cx);
            }
        }));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let button = button.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| fixture::capture(&title, bounds),
        )
        .absolute()
        .inset_0(),
    );
    button
}
fn link(
    id: impl Into<ElementId>,
    page: &'static str,
    desc: &'static str,
    cx: &Context<Player>,
) -> Stateful<Div> {
    settings_row(
        id,
        labels::page(cx, page),
        labels::description(cx, page, desc),
        "›",
        cx,
        move |v, cx| v.open_setting(page, cx),
    )
}
fn toggle(
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    on: bool,
    cx: &Context<Player>,
    change: impl Fn(bool, &mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    settings_row(
        id,
        title,
        desc,
        if on {
            crate::locale::tr(cx, "compose_action_on", "On")
        } else {
            crate::locale::tr(cx, "compose_action_off", "Off")
        },
        cx,
        move |v, cx| change(!on, v, cx),
    )
    .role(Role::Switch)
    .aria_toggled(if on {
        gpui::Toggled::True
    } else {
        gpui::Toggled::False
    })
}
struct CaptionStyleStep {
    id: &'static str,
    title: &'static str,
    value: i32,
    bounds: std::ops::RangeInclusive<i32>,
    step: i32,
    change: fn(i32) -> PlaybackSetting,
}

impl CaptionStyleStep {
    fn render(self, cx: &Context<Player>) -> impl IntoElement {
        let value = self.value;
        let change = self.change;
        let lower = (value - self.step).max(*self.bounds.start());
        let upper = (value + self.step).min(*self.bounds.end());
        let mut controls = row().gap_2().items_center();
        if lower != value {
            controls = controls.child(button((self.id, 0usize), "−", cx, move |v, cx| {
                v.playback_setting(change(lower), cx)
            }));
        }
        controls = controls.child(div().child(value.to_string()));
        if upper != value {
            controls = controls.child(button((self.id, 1usize), "+", cx, move |v, cx| {
                v.playback_setting(change(upper), cx)
            }));
        }
        row()
            .px_4()
            .py_2()
            .justify_between()
            .gap_3()
            .child(self.title)
            .child(controls)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Page(&'static str),
    Addons,
    Collections,
    WatchParty,
}
impl Target {
    fn open(self, v: &mut Player, cx: &mut Context<Player>) {
        match self {
            Self::Page(p) => v.open_setting(p, cx),
            Self::Addons => v.section(Section::Addons, cx),
            Self::Collections => v.open_collections(cx),
            Self::WatchParty => v.open_party(None, cx),
        }
    }
}
#[derive(Clone, Copy)]
struct SettingsHit {
    label: &'static str,
    desc: &'static str,
    target: Target,
    account_only: bool,
}
impl SettingsHit {
    const fn page(name: &'static str, desc: &'static str) -> Self {
        Self {
            label: name,
            desc,
            target: Target::Page(name),
            account_only: false,
        }
    }
}
const SEARCH_INDEX: &[SettingsHit] = &[
    SettingsHit::page("Gamepad", "Optional foreground-only physical controller input"),
    SettingsHit::page("Account", "Sign out, remember your profile, or sync your library"),
    SettingsHit::page("Hover preview", "Poster preview and opening delay"),
    SettingsHit::page(
        "Poster customization",
        "Poster width, landscape, labels and corner radius",
    ),
    SettingsHit::page("Appearance", "AMOLED, navigation layout and navigation style"),
    SettingsHit::page("Home Layout", "Hero, catalog visibility and order"),
    SettingsHit::page(
        "Continue Watching",
        "Card style, thumbnails, spoilers, and what opens on click",
    ),
    SettingsHit::page("Custom color", "Custom accent color for the current profile"),
    SettingsHit::page(
        "Detail Page",
        "Background, ratings, episode spoilers and sections",
    ),
    SettingsHit::page("Streams", "File-size badges, addon logos and badge position"),
    SettingsHit::page("Layout", "Home settings and navigation"),
    SettingsHit::page("P2P streaming", "Optional torrent playback; it connects to peers"),
    SettingsHit::page("Usenet", "Newznab indexers and private NNTP providers"),
    SettingsHit::page(
        "Media servers",
        "Browse private Jellyfin, Emby and saved Plex libraries",
    ),
    SettingsHit::page(
        "Tracking",
        "Read-only saved connections for Trakt, Simkl and MDBList",
    ),
    SettingsHit::page(
        "Content discovery",
        "Manage catalogs, collections, search and addons",
    ),
    SettingsHit::page("Search history", "Remember or clear recent searches"),
    SettingsHit::page(
        "Playback",
        "Decoder priority, audio, subtitles and episode controls",
    ),
    SettingsHit::page("Player interface", "Loading, pause, chapters and hold to speed"),
    SettingsHit::page("Video", "Decoder priority and video decoding"),
    SettingsHit::page("Stream selection", "Manual or automatic source choice and retry"),
    SettingsHit::page("Audio", "Preferred and secondary audio languages"),
    SettingsHit::page("Subtitles", "Preferred subtitle language"),
    SettingsHit::page("Skip segments", "Skip intro and chapters"),
    SettingsHit::page("Up Next", "Next episode timing, percentage and minutes"),
    SettingsHit::page("Plugins", "Installed repositories and saved fallback permissions"),
    SettingsHit::page("Integrations", "Addon management and saved tracking connections"),
    SettingsHit::page(
        "Notifications",
        "In-app episode release alerts and upcoming dates",
    ),
    SettingsHit::page("Advanced", "Artwork cache, diagnostics, usage and data"),
    SettingsHit::page(
        "Licenses & attributions",
        "Open source notices, data partners and the full application license",
    ),
    SettingsHit::page("About", "Information, version and platform"),
    SettingsHit {
        label: "Profiles",
        desc: "Switch or manage profiles",
        target: Target::Page("Profiles"),
        account_only: true,
    },
    SettingsHit {
        label: "Addons",
        desc: "Install, enable or disable content and stream providers",
        target: Target::Addons,
        account_only: false,
    },
    SettingsHit {
        label: "Collections",
        desc: "Browse saved groups of catalogs",
        target: Target::Collections,
        account_only: false,
    },
    SettingsHit {
        label: "Watch party",
        desc: "Host or join a synchronized watch party",
        target: Target::WatchParty,
        account_only: true,
    },
];
fn matching_with(
    query: &str,
    cloud: bool,
    presentation: impl Fn(SettingsHit) -> (&'static str, &'static str),
) -> Vec<SettingsHit> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return vec![];
    }
    let tokens: Vec<_> = query.split_whitespace().collect();
    let mut ranked: Vec<_> = SEARCH_INDEX
        .iter()
        .copied()
        .filter(|hit| cloud || !hit.account_only)
        .filter_map(|hit| {
            let (translated, summary) = presentation(hit);
            let name = translated.to_lowercase();
            let canonical = hit.label.to_lowercase();
            let summary = summary.to_lowercase();
            let english = hit.desc.to_lowercase();
            tokens
                .iter()
                .all(|word| {
                    name.contains(word)
                        || canonical.contains(word)
                        || summary.contains(word)
                        || english.contains(word)
                })
                .then(|| {
                    let priority = if name == query {
                        0
                    } else if canonical == query {
                        1
                    } else if name.starts_with(&query) {
                        2
                    } else if canonical.starts_with(&query) {
                        3
                    } else if tokens
                        .iter()
                        .all(|word| name.contains(word) || canonical.contains(word))
                    {
                        4
                    } else {
                        5
                    };
                    (priority, hit)
                })
        })
        .collect();
    ranked.sort_by_key(|(priority, _)| *priority);
    ranked.into_iter().map(|(_, hit)| hit).collect()
}
fn matching(query: &str, cloud: bool, cx: &gpui::App) -> Vec<SettingsHit> {
    matching_with(query, cloud, |hit| {
        (
            labels::page(cx, hit.label),
            labels::description(cx, hit.label, hit.desc),
        )
    })
}
pub(super) fn submit_search(v: &mut Player, cx: &mut Context<Player>) {
    let a = v.app();
    if matches!(a.page, Page::Section(Section::Settings))
        && let Some(hit) = matching(
            a.fields.get(Field::SettingsSearch),
            matches!(a.host, Some(Host::Cloud(_))),
            cx,
        )
        .first()
    {
        hit.target.open(v, cx);
    }
}

fn root_group(a: &Desktop) -> Div {
    col()
        .gap_0()
        .rounded(px(24.))
        .overflow_hidden()
        .bg(rgb(shell::colors(a).background_elevated.to_rgb_u32()))
}
fn root_divider(wide: bool) -> Div {
    div()
        .h(px(1.))
        .ml(px(if wide { 78. } else { 66. }))
        .bg(rgb(0x1f2222))
}

fn root_row(
    title: &'static str,
    desc: &'static str,
    icon: &'static str,
    target: Target,
    wide: bool,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let label = labels::page(cx, title);
    let desc = labels::description(cx, title, desc);
    let item = row()
        .id(title)
        .role(Role::Button)
        .aria_label(label)
        .aria_description(desc)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .min_h(px(if wide { 74. } else { 68. }))
        .px(px(if wide { 20. } else { 16. }))
        .gap(px(if wide { 16. } else { 14. }))
        .py_2()
        .w_full()
        .hover(|r| r.bg(rgb(0x282828)))
        .focus(|r| r.border_1().border_color(rgb(0xf5f5f5)))
        .child(
            div()
                .size(px(if wide { 42. } else { 36. }))
                .flex_none()
                .rounded(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(0x343434))
                .child(gpui::svg().path(icon).size(px(24.)).text_color(rgb(0xf5f5f5))),
        )
        .child(
            col()
                .gap_0()
                .child(div().text_size(px(16.)).line_height(px(21.)).child(label))
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(rgb(0x989d9f))
                        .child(desc),
                ),
        )
        .on_click(cx.listener(move |v, _, _, cx| target.open(v, cx)))
        .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
            if activate_key(event) {
                cx.stop_propagation();
                target.open(v, cx);
            }
        }));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let item = item.relative().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, _, _| fixture::capture(&label.into(), bounds),
        )
        .absolute()
        .inset_0(),
    );
    item
}
fn root_group_rows(category: Category, cloud: bool, wide: bool, a: &Desktop, cx: &Context<Player>) -> Div {
    let g = root_group(a);
    match category {
        Category::You => {
            let mut rows = g.child(root_row(
                "Account",
                "Account and sync status",
                "settings-person",
                Target::Page("Account"),
                wide,
                cx,
            ));
            if cloud {
                rows = rows
                    .child(root_divider(wide))
                    .child(root_row(
                        "Switch Profile",
                        "Change to a different profile.",
                        "settings-person",
                        Target::Page("Profiles"),
                        wide,
                        cx,
                    ))
                    .child(root_divider(wide))
                    .child(root_row(
                        "Watch party",
                        "Join friends with a party code",
                        "settings-link",
                        Target::WatchParty,
                        wide,
                        cx,
                    ));
            }
            rows
        }
        Category::Look => g
            .child(root_row(
                "Appearance",
                "Appearance and navigation style",
                "settings-palette",
                Target::Page("Appearance"),
                wide,
                cx,
            ))
            .child(root_divider(wide))
            .child(root_row(
                "Layout",
                "Home layout and navigation",
                "settings-layout",
                Target::Page("Layout"),
                wide,
                cx,
            )),
        Category::Watch => g
            .child(root_row(
                "Content & Discovery",
                "Manage addons and discovery sources.",
                "settings-discover",
                Target::Page("Content discovery"),
                wide,
                cx,
            ))
            .child(root_divider(wide))
            .child(root_row(
                "Playback",
                "Decoding, audio, subtitles and episode controls",
                "settings-play",
                Target::Page("Playback"),
                wide,
                cx,
            )),
        Category::Services => g
            .child(root_row(
                "Integrations",
                "Manage installed integrations and content providers",
                "settings-link",
                Target::Page("Integrations"),
                wide,
                cx,
            ))
            .child(root_divider(wide))
            .child(root_row(
                "Tracking",
                "View saved tracking connections",
                "settings-link",
                Target::Page("Tracking"),
                wide,
                cx,
            )),
        Category::System => g
            .child(root_row(
                "Notifications",
                "Episode releases for this profile",
                "settings-settings",
                Target::Page("Notifications"),
                wide,
                cx,
            ))
            .child(root_divider(wide))
            .child(root_row(
                "Advanced",
                "Artwork cache and local data usage",
                "settings-settings",
                Target::Page("Advanced"),
                wide,
                cx,
            ))
            .child(root_divider(wide))
            .child(root_row(
                "About",
                "Version and platform",
                "settings-person",
                Target::Page("About"),
                wide,
                cx,
            )),
    }
}

pub(super) fn root(a: &Desktop, available_width: f32, cx: &Context<Player>) -> Div {
    let wide = available_width >= 960.;
    let cloud = matches!(a.host, Some(Host::Cloud(_)));
    let field = Field::SettingsSearch;
    let query = a.fields.get(field);
    let search = super::view::input(
        field,
        "settings-search",
        crate::locale::tr(cx, "settings_search_placeholder", "Search settings..."),
        a,
        cx,
    )
    .flex_1()
    .max_w_full()
    .py(px(15.))
    .rounded(px(16.))
    .pl(px(51.))
    .bg(rgb(shell::colors(a).background_card.to_rgb_u32()))
    .border_color(rgb(if a.fields.focus == Some(field) {
        0xf5f5f5
    } else {
        0x282828
    }))
    .relative()
    .child(
        gpui::svg()
            .path("nav-search")
            .absolute()
            .left(px(14.))
            .top(px(17.))
            .size(px(22.))
            .text_color(rgb(0x989d9f)),
    );
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let search = search.relative().child(
        gpui::canvas(
            |_, _, _| (),
            |bounds, _, _, _| fixture::capture(&"Search settings".into(), bounds),
        )
        .absolute()
        .inset_0(),
    );
    let title = if wide && query.trim().is_empty() {
        a.native_settings.category.caption(cx)
    } else {
        labels::page(cx, "Settings")
    };
    let head = if wide {
        screen_heading(title, a, cx)
    } else {
        div()
            .when(crate::locale::is_rtl(cx), |s| {
                s.text_align(gpui::TextAlign::Right)
            })
            .text_size(px(40.))
            .line_height(px(44.))
            .font_weight(FontWeight::BOLD)
            .child(title)
    };
    let mut body = col()
        .gap(px(if wide { 18. } else { 12. }))
        .child(row().child(search).when(!query.is_empty(), |r| {
            r.child(button(
                "settings-search-clear",
                crate::locale::tr(cx, "action_clear", "Clear"),
                cx,
                move |v, cx| {
                    v.app().fields.get_mut(field).clear();
                    v.app().fields.focus_on(field);
                    cx.notify()
                },
            ))
        }));
    if !query.trim().is_empty() {
        let mut results = section(crate::locale::tr(
            cx,
            "settings_search_results_section",
            "Search results",
        ));
        let matches = matching(query, cloud, cx);
        if matches.is_empty() {
            results = results.child(muted(crate::locale::tr(
                cx,
                "settings_search_empty",
                "No matching settings.",
            )))
        }
        for (i, hit) in matches.into_iter().enumerate() {
            results = results.child(settings_row(
                ("setting-hit", i),
                labels::page(cx, hit.label),
                labels::description(cx, hit.label, hit.desc),
                "›",
                cx,
                move |v, cx| hit.target.open(v, cx),
            ));
        }
        body = body.child(results);
    } else if wide {
        body = body.child(root_group_rows(a.native_settings.category, cloud, wide, a, cx));
    } else {
        for (category, _, _) in CATEGORIES {
            body = body.child(root_group_rows(category, cloud, wide, a, cx));
        }
    }
    col().w_full().gap(px(18.)).child(head).child(body)
}

pub(super) fn theme_picker(a: &Desktop, cx: &Context<Player>) -> Div {
    use nuvio_core::theme::{AppTheme, CustomThemeColors, palette_for};
    let mut group = section("Theme");
    let Some(data) = a.data.as_ref() else { return group };
    let config = &data.theme;
    let mut chips = row().flex_wrap();
    for (i, option) in config.options.iter().copied().enumerate() {
        let t = palette_for(option, &CustomThemeColors::solid(config.custom_color()));
        let current = option == config.selected;
        let first = t
            .accent_gradient
            .first()
            .copied()
            .unwrap_or(t.secondary)
            .to_rgb_u32();
        let last = t
            .accent_gradient
            .last()
            .copied()
            .unwrap_or(t.secondary)
            .to_rgb_u32();
        let icon = if current { "✓" } else { " " };
        let chip = button(("theme-color", i), icon, cx, move |v, cx| {
            if option == AppTheme::Custom {
                v.open_setting("Custom color", cx)
            } else {
                v.apply_native_theme(option, cx)
            }
        })
        .aria_label(format!("{} theme", option.label()))
        .w(px(52.))
        .h(px(48.))
        .p_0()
        .bg(gpui::linear_gradient(
            45.,
            gpui::linear_color_stop(rgb(first), 0.),
            gpui::linear_color_stop(rgb(last), 1.),
        ))
        .text_color(rgb(t.on_secondary.to_rgb_u32()))
        .when(current, |c| {
            c.border_2().border_color(rgb(t.focus_ring.to_rgb_u32()))
        });
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let chip = chip.relative().child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, _, _| fixture::capture(&format!("{} theme", option.label()).into(), bounds),
            )
            .absolute()
            .inset_0(),
        );
        chips = chips.child(
            col()
                .gap_1()
                .items_center()
                .child(chip)
                .child(muted(option.label()).text_xs()),
        );
    }
    group = group.child(chips);
    group
}
impl Player {
    fn apply_native_theme(&mut self, theme: nuvio_core::theme::AppTheme, cx: &mut Context<Self>) {
        if self.app().loading {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(async move { data.set_native_theme(theme) }, cx, |v, theme, _| {
            if let Some(data) = v.app().data.as_mut() {
                data.theme = theme;
            }
        })
    }
}
pub(super) fn submit_theme_color(v: &mut Player, cx: &mut Context<Player>) {
    if v.app().loading {
        return;
    }
    let Some(data) = v.app().data.clone() else { return };
    let color = nuvio_core::theme::parse_hex_color(v.app().fields.get(Field::ThemeColor));
    let Some(color) = color else {
        v.app().notice = Some("Enter a six-digit RGB color such as #B75AFF.".into());
        cx.notify();
        return;
    };
    v.job(
        async move { data.set_native_custom_theme(color) },
        cx,
        move |v, theme, _| {
            let a = v.app();
            *a.fields.get_mut(Field::ThemeColor) = nuvio_core::theme::format_hex_color(color);
            a.fields.focus_on(Field::ThemeColor);
            if let Some(data) = a.data.as_mut() {
                data.theme = theme;
            }
            a.notice = Some("Custom color applied to this profile.".into());
        },
    )
}

pub(super) fn render(page: &str, a: &Desktop, available_width: f32, cx: &Context<Player>) -> Div {
    let title = labels::page(cx, page);
    let p = col()
        .when(page != "Home Layout", |p| p.max_w(px(760.)))
        .when(page == "Home Layout", |p| p.w_full().min_w_0())
        .child(screen_heading(title, a, cx));
    let playable = a.native_settings.playback.as_ref();
    match page {
        "Account" => account(p, a, cx),
        "Home Layout" => home(p, a, available_width >= 960., cx),
        "Continue Watching" => continue_preferences(p, a, cx),
        "Detail Page" => meta_layout::screen(p, a, cx),
        "Streams" => stream_appearance(p, a, cx),
        "Layout" => p
            .child(link(
                "stream-layout",
                "Streams",
                "Badges and addon logos in stream results",
                cx,
            ))
            .child(link(
                "details-layout",
                "Detail Page",
                "Appearance and sections of the title details screen",
                cx,
            ))
            .child(link(
                "home-screen",
                "Home Layout",
                "Adjust featured titles and catalog visibility",
                cx,
            ))
            .child(link(
                "layout-navigation",
                "Appearance",
                "Choose sidebar or top navigation",
                cx,
            )),
        "Custom color" => {
            let field = super::view::input(Field::ThemeColor, "custom-hex", "Hex color", a, cx);
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let field = field.relative().child(
                gpui::canvas(
                    |_, _, _| (),
                    |bounds, _, _, _| fixture::capture(&"Hex color".into(), bounds),
                )
                .absolute()
                .inset_0(),
            );
            p.child(muted("Set a solid accent color for this profile."))
                .child(field)
                .child(button("apply-theme-color", "Apply", cx, submit_theme_color))
        }
        "P2P streaming" => p2p(p, a, cx),
        "Usenet" => p.child(super::usenet::render(a, cx)),
        "Usenet sorting" => p.child(super::usenet::render_sorting(a, cx)),
        "Usenet statistics" => p.child(super::usenet::render_statistics(a, cx)),
        "Usenet diagnostics" => p.child(super::usenet::render_diagnostics(a)),
        "Media servers" => p.child(super::media_servers::render(a, cx)),
        "Tracking" => tracking(p, a, cx),

        "Content discovery" => p
            .child(link(
                "content-media-servers",
                "Media servers",
                "Browse Jellyfin, Emby and saved Plex",
                cx,
            ))
            .child(link(
                "home-catalogs",
                "Home Layout",
                "Catalogs enabled on Home",
                cx,
            ))
            .child(link(
                "recent-searches",
                "Search history",
                "Manage recent searches",
                cx,
            ))
            .child(settings_row(
                "content-collections",
                "Collections",
                "Browse catalogs grouped into collections",
                "›",
                cx,
                |v, cx| v.open_collections(cx),
            ))
            .child(settings_row(
                "content-addons",
                "Addons",
                "Content and stream providers",
                "›",
                cx,
                |v, cx| v.section(Section::Addons, cx),
            )),
        "Gamepad" => {
            if !super::controller::SUPPORTED {
                return p.child(muted("Physical gamepad input is not implemented on this platform. Keyboard directional navigation is still available."));
            }
            let enabled = a.data.as_ref().is_some_and(|d| d.controller_enabled);
            p.child(muted("Off by default. Enabling this profile allows Nuvio to read supported connected controllers. Only the active main window responds; Nuvio does not grab input or send system-wide keystrokes."))
                .child(toggle("gpui-gamepad",crate::locale::tr(cx,"settings_advanced_controller_input","Controller Input"),crate::locale::tr(cx,"settings_advanced_controller_input_description","Use a gamepad to navigate and control playback."),enabled,cx,|enable,v,cx|{
                    if v.app().loading {return}
                    let Some(data)=v.app().data.clone()else{return};
                    if !enable {
                        let a=v.app();
                        a.controller=None;
                        if let Some(data)=a.data.as_mut(){data.controller_enabled=false}
                    }
                    v.job(async move {data.set_controller_enabled(enable)},cx,|v,enabled,_|{
                        let a=v.app();
                        if let Some(data)=a.data.as_mut(){data.controller_enabled=enabled}
                        if !enabled{a.controller=None;}
                    });
                }))
        }
        "Stream selection" => stream_selection(p, a, cx),
        "Playback" => playback_root(p, a, cx),
        "Player" => {
            let mut p = p;
            if let Some(prefs) = playable {
                let enabled = prefs.external_local_enabled;
                let mut external = section("External player").child(settings_row(
                    "external-player-enable",
                    "Use installed external players",
                    "Only sends the local file you select. No stream URL or account credentials are passed.",
                    if enabled { "On" } else { "Off" },
                    cx,
                    move |v, cx| v.playback_setting(PlaybackSetting::ExternalLocal(!enabled), cx),
                ));
                if enabled {
                    if prefs.external_players.is_empty() {
                        external =
                            external.child(muted("No recognized local mpv or VLC installation found."));
                    }
                    for kind in prefs.external_players.iter().copied() {
                        external = external.child(settings_row(
                            kind.key(),
                            format!("Open local video with {}", kind.label()),
                            "Select a file to open in another app",
                            "›",
                            cx,
                            move |v, cx| v.pick_external_local(kind, cx),
                        ));
                    }
                }
                p = p.child(external);
            }
            p.child(button("open-local", "Open local video", cx, |v, cx| v.pick(cx)))
        }
        "Player interface" => match playable {
            Some(prefs) => playback_interface(p, prefs, a, cx),
            None => p,
        },
        "Video" => match playable {
            Some(prefs) => playback_video(p, prefs, a, cx),
            None => p,
        },
        "Audio" => {
            let Some(prefs) = playable else { return p };
            if let Some(f @ (LanguageField::Audio | LanguageField::SecondaryAudio)) =
                a.native_settings.languages
            {
                return choices(p, f, prefs, cx);
            }
            p.child(language_row(
                LanguageField::Audio,
                "Preferred audio language",
                Some(&prefs.primary_audio),
                cx,
            ))
            .child(language_row(
                LanguageField::SecondaryAudio,
                "Secondary preferred audio language",
                prefs.secondary_audio.as_deref(),
                cx,
            ))
        }
        "Subtitles" => {
            let Some(prefs) = playable else { return p };
            if let Some(f @ (LanguageField::Subtitle | LanguageField::SecondarySubtitle)) =
                a.native_settings.languages
            {
                return choices(p, f, prefs, cx);
            }
            p.child(language_row(
                LanguageField::Subtitle,
                "Preferred subtitle language",
                Some(&prefs.primary_subtitle),
                cx,
            ))
            .child(language_row(
                LanguageField::SecondarySubtitle,
                "Secondary preferred subtitle language",
                prefs.secondary_subtitle.as_deref(),
                cx,
            ))
            .child(toggle(
                "subtitle-strip-sdh",
                crate::locale::tr(cx, "settings_playback_subtitle_strip_sdh", "Strip SDH"),
                crate::locale::tr(
                    cx,
                    "settings_playback_subtitle_strip_sdh_description",
                    "Remove SDH annotations from subtitles",
                ),
                prefs.subtitle_strip_sdh,
                cx,
                |on, v, cx| v.playback_setting(PlaybackSetting::SubtitleStripSdh(on), cx),
            ))
            .child(toggle(
                "subtitle-use-forced",
                crate::locale::tr(
                    cx,
                    "settings_playback_subtitle_use_forced",
                    "Use Forced Subtitles",
                ),
                crate::locale::tr(
                    cx,
                    "settings_playback_subtitle_use_forced_description",
                    "Use forced captions when audio matches the preferred subtitle language",
                ),
                prefs.subtitle_use_forced,
                cx,
                |on, v, cx| v.playback_setting(PlaybackSetting::SubtitleUseForced(on), cx),
            ))
            .child({
                let title = crate::locale::tr(
                    cx,
                    "settings_playback_subtitle_show_preferred_only",
                    "Show Only Preferred Languages",
                );
                if prefs.can_filter_captions() {
                    toggle(
                        "subtitle-show-preferred",
                        title,
                        crate::locale::tr(
                            cx,
                            "settings_playback_subtitle_show_preferred_only_description",
                            "Only show preferred languages in the subtitle picker",
                        ),
                        prefs.subtitle_show_preferred,
                        cx,
                        |on, v, cx| v.playback_setting(PlaybackSetting::SubtitleShowPreferred(on), cx),
                    )
                    .into_any_element()
                } else {
                    div()
                        .px_4()
                        .py_3()
                        .child(title)
                        .child(muted(crate::locale::tr(
                            cx,
                            "settings_playback_subtitle_show_preferred_only_needs_language",
                            "Choose a preferred subtitle language first",
                        )))
                        .into_any_element()
                }
            })
            .child({
                use nuvio_core::subtitle_style::{BOTTOM_OFFSET_MAX, FONT_SIZE_MAX_SP, FONT_SIZE_MIN_SP};
                let plain = &prefs.plain_subtitle_style;
                let rendering = crate::locale::tr(
                    cx,
                    "settings_playback_section_subtitle_rendering",
                    "Subtitle rendering",
                );
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().px_4().pt_4().child(rendering))
                    .child(
                        div()
                            .px_4()
                            .child(muted("Applies to plain subtitles on the next video.")),
                    )
                    .child(
                        CaptionStyleStep {
                            id: "subtitle-font-size",
                            title: crate::locale::tr(cx, "settings_playback_subtitle_size", "Subtitle size"),
                            value: plain.font_size_sp,
                            bounds: FONT_SIZE_MIN_SP..=FONT_SIZE_MAX_SP,
                            step: 2,
                            change: PlaybackSetting::SubtitleFontSize,
                        }
                        .render(cx),
                    )
                    .child(toggle(
                        "subtitle-bold",
                        crate::locale::tr(cx, "settings_playback_subtitle_bold", "Bold subtitles"),
                        "Use heavier lettering for plain subtitles",
                        plain.bold,
                        cx,
                        |on, v, cx| v.playback_setting(PlaybackSetting::SubtitleBold(on), cx),
                    ))
                    .child(
                        CaptionStyleStep {
                            id: "subtitle-offset",
                            title: crate::locale::tr(
                                cx,
                                "settings_playback_subtitle_vertical_offset",
                                "Vertical offset",
                            ),
                            value: plain.bottom_offset,
                            bounds: 0..=BOTTOM_OFFSET_MAX,
                            step: 5,
                            change: PlaybackSetting::SubtitleBottomOffset,
                        }
                        .render(cx),
                    )
            })
        }
        "Skip segments" => {
            let Some(prefs) = playable else { return p };
            p.child(toggle(
                "skip-intro",
                "Skip intro",
                "Show Skip intro when an intro segment is available",
                prefs.skip_intro,
                cx,
                |on, v, cx| v.playback_setting(PlaybackSetting::SkipIntro(on), cx),
            ))
            .child(toggle("introdb-consent", "Use IntroDB",
                "Send the public IMDb ID and episode numbers to IntroDB for skip times. Local chapters do not require this.",
                prefs.introdb, cx, |on, v, cx| v.playback_setting(PlaybackSetting::IntroDbLookup(on), cx)))
            .child(toggle(
                "chapters",
                "Chapters",
                "Enable chapter navigation and markers",
                prefs.chapters,
                cx,
                |on, v, cx| v.playback_setting(PlaybackSetting::Chapters(on), cx),
            ))
        }
        "Up Next" => {
            let Some(prefs) = playable else { return p };
            up_next(p, prefs, cx)
        }
        "Advanced" => advanced(p, a, cx),
        "Plugins" => plugin_inventory::screen(p, a, cx),
        plugin_inventory::preview::ROUTE => plugin_inventory::preview::screen(p, a, cx),
        "Integrations" => integrations(p, a, cx),
        "About" => release_check::about(p, cx)
            .child(link(
                "open-supporters",
                "Supporters & contributors",
                "Membership status and profile personalization",
                cx,
            ))
            .child(link(
                "open-licenses",
                "Licenses & attributions",
                "Application, service and playback notices",
                cx,
            )),
        "Supporters & contributors" => membership::view(p, a, cx),
        "Licenses & attributions" => attributions::screen(p, a, cx),

        _ => p,
    }
}

/// The desktop release lists the actual feature routes together; external
/// playback and optional native integrations stay discoverable elsewhere.
fn playback_root(p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    let tr = |key, fallback| crate::locale::tr(cx, key, fallback);
    // Keep the release's real descriptions where the native settings implement them.
    // Other rows describe the controls actually present, not the original's unsupported options.
    let routes = [
        (
            "playback-player",
            "Player",
            "Built-in playback and external players for local files",
        ),
        (
            "playback-source-selection",
            "Stream selection",
            tr(
                "settings_playback_page_stream_selection_description",
                "Choose streams automatically or reuse the last link",
            ),
        ),
        (
            "up-next",
            "Up Next",
            tr(
                "settings_playback_page_up_next_description",
                "Next episode autoplay and when to show the prompt",
            ),
        ),
        (
            "skip-segments",
            "Skip segments",
            "Intro skipping and chapter navigation",
        ),
        (
            "playback-interface",
            "Player interface",
            "Controls, overlays, chapters and hold to speed",
        ),
        ("audio", "Audio", "Preferred audio languages"),
        (
            "subtitles",
            "Subtitles",
            "Preferred subtitle languages and rendering",
        ),
        ("playback-video", "Video", "Video decoder priority"),
        ("playback-torrent", "P2P streaming", "Optional torrent playback"),
    ];
    let colors = shell::colors(a);
    let release_neutral = colors.background.to_rgb_u32() == 0x0d0d0d;
    let surface = rgb(if release_neutral {
        0x1a1a1a
    } else {
        colors.background_card.to_rgb_u32()
    });
    let text = rgb(0xf5f7f8);
    let subtitle = rgb(if release_neutral { 0x8d9399 } else { 0xbdbdbd });
    let mut group = col()
        .mt(px(7.))
        .mx(px(1.))
        .gap_0()
        .rounded(px(18.))
        .overflow_hidden()
        .bg(surface);
    for (index, (id, route, description)) in routes.into_iter().enumerate() {
        let title = labels::page(cx, route).to_owned();
        let tile = col()
            .id(id)
            .role(Role::Button)
            .aria_label(title.clone())
            .aria_description(description)
            .tab_index(0)
            .cursor_pointer()
            .flex_none()
            .w_full()
            .min_h(px(if index == 8 { 69. } else { 72. }))
            .px(px(20.))
            .pt(px(13.))
            .pb(px(10.))
            .gap_0()
            .hover(|tile| tile.bg(gpui::rgba(0xffffff0c)))
            .focus_visible(|tile| tile.bg(gpui::rgba(0xffffff17)))
            .child(
                div()
                    .text_size(px(16.))
                    .line_height(px(21.))
                    .text_color(text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.clone()),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .text_color(subtitle)
                    .child(description),
            )
            .on_click(cx.listener(move |v, _, _, cx| v.open_setting(route, cx)))
            .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
                if activate_key(event) {
                    v.open_setting(route, cx);
                    cx.stop_propagation();
                }
            }))
            .when(index != 8, |tile| {
                tile.relative().child(
                    div()
                        .absolute()
                        .left(px(20.))
                        .right_0()
                        .bottom_0()
                        .h(px(1.))
                        .bg(rgb(if release_neutral {
                            0x1b1d1d
                        } else {
                            colors.background_elevated.to_rgb_u32()
                        })),
                )
            });
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let title: SharedString = title.into();
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let tile = tile.relative().child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, _, _| fixture::capture(&title, bounds),
            )
            .absolute()
            .inset_0(),
        );
        group = group.child(tile);
    }
    p.child(group)
}

fn playback_video(p: Div, prefs: &PlaybackPreferences, a: &Desktop, cx: &Context<Player>) -> Div {
    let title = crate::locale::tr(cx, "settings_playback_decoder_priority", "Decoder Priority");
    let selection = |priority| match priority {
        DecoderPriority::Auto => "Automatic",
        DecoderPriority::Software => "Software only",
        DecoderPriority::HardwareOnly => "Hardware only (saved; native uses Automatic)",
    };
    let mut group = section(title).child(settings_row(
        "video-decoder-picker",
        title,
        "Applies to the next catalog stream or local video opened in Nuvio",
        selection(prefs.decoder_priority),
        cx,
        |v, cx| {
            let state = &mut v.app().native_settings.playback_picker;
            *state = (*state != Some(PlaybackPicker::Decoder)).then_some(PlaybackPicker::Decoder);
            cx.notify();
        },
    ));
    if a.native_settings.playback_picker == Some(PlaybackPicker::Decoder) {
        for (i, priority) in [DecoderPriority::Auto, DecoderPriority::Software]
            .into_iter()
            .enumerate()
        {
            group = group.child(settings_row(
                ("dec", i),
                selection(priority),
                "",
                if prefs.decoder_priority == priority {
                    "✓"
                } else {
                    ""
                },
                cx,
                move |v, cx| v.playback_setting(PlaybackSetting::Decoder(priority), cx),
            ));
        }
    }
    p.child(group)
}

fn playback_interface(p: Div, prefs: &PlaybackPreferences, a: &Desktop, cx: &Context<Player>) -> Div {
    type Change = fn(bool) -> PlaybackSetting;
    let ui = prefs.interface;
    let tr = |key, fallback| crate::locale::tr(cx, key, fallback);
    let controls: [(&str, &str, &str, bool, Change); 4] = [
        (
            "player-loading-overlay",
            tr("settings_playback_show_loading_overlay", "Show loading overlay"),
            "Show the opening overlay until the first frame",
            ui.loading_overlay,
            PlaybackSetting::LoadingOverlay,
        ),
        (
            "player-loading-status",
            tr("playback_show_loading_status", "Show player loading status"),
            "Show status text while the opening overlay is visible",
            ui.loading_status,
            PlaybackSetting::LoadingStatus,
        ),
        (
            "player-pause-overlay",
            tr("settings_playback_pause_overlay", "Pause overlay"),
            "Show the title while playback is paused",
            ui.pause_overlay,
            PlaybackSetting::PauseOverlay,
        ),
        (
            "player-hold-speed",
            tr("settings_playback_hold_to_speed", "Hold to speed"),
            "Hold the left mouse button on playing video to temporarily change speed",
            ui.hold_speed_enabled,
            PlaybackSetting::HoldSpeedEnabled,
        ),
    ];
    let mut group = section(tr("settings_playback_page_interface", "Player interface"));
    for (id, title, desc, value, change) in controls {
        group = group.child(toggle(id, title, desc, value, cx, move |on, v, cx| {
            v.playback_setting(change(on), cx)
        }));
    }
    if ui.hold_speed_enabled {
        group = group.child(settings_row(
            "player-hold-speed-picker",
            tr("settings_playback_hold_speed", "Hold speed"),
            "Temporary rate while holding the video",
            format!("{}x", ui.hold_speed),
            cx,
            |v, cx| {
                let state = &mut v.app().native_settings.playback_picker;
                *state = (*state != Some(PlaybackPicker::HoldSpeed)).then_some(PlaybackPicker::HoldSpeed);
                cx.notify();
            },
        ));
        if a.native_settings.playback_picker == Some(PlaybackPicker::HoldSpeed) {
            for (i, speed) in service::HOLD_SPEED_OPTIONS.into_iter().enumerate() {
                group = group.child(settings_row(
                    ("hold-speed-value", i),
                    format!("{speed}x"),
                    "",
                    if ui.hold_speed == speed { "✓" } else { "" },
                    cx,
                    move |v, cx| v.playback_setting(PlaybackSetting::HoldSpeed(speed), cx),
                ));
            }
        }
    }
    group = group.child(toggle(
        "player-chapters",
        tr("settings_playback_exo_chapters", "Chapters"),
        "Show chapter navigation and markers",
        prefs.chapters,
        cx,
        |on, v, cx| v.playback_setting(PlaybackSetting::Chapters(on), cx),
    ));
    if prefs.chapters {
        group = group.child(toggle(
            "player-chapter-title",
            tr("settings_playback_chapter_title", "Show chapter title"),
            "Show the current chapter name with the player controls",
            ui.chapter_title,
            cx,
            |on, v, cx| v.playback_setting(PlaybackSetting::ChapterTitle(on), cx),
        ));
    }
    p.child(group)
}

fn account(mut p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    if !matches!(a.host, Some(Host::Cloud(_))) {
        return p
            .child(muted(
                "This installation uses local storage. Account sign-in and cloud sync are not configured.",
            ))
            .child(settings_row(
                "edit-local-profile",
                "Edit profile",
                "Name and avatar color on this device",
                "›",
                cx,
                |v, cx| v.profile_editor(false, cx),
            ));
    }
    let Some((user, remember)) = a.native_settings.account.as_ref() else {
        return p;
    };
    p = p
        .child(muted(if user.is_anonymous {
            "Guest profile".to_owned()
        } else {
            user.email.clone().unwrap_or_else(|| "Signed in".into())
        }))
        .child(link("account-profiles", "Profiles", "Choose a profile", cx))
        .child(settings_row(
            "edit-profile",
            "Edit profile",
            "Name, avatar color and addon inheritance",
            "›",
            cx,
            |v, cx| v.profile_editor(false, cx),
        ));
    let owner = user.clone();
    p = p.child(toggle(
        "remember-profile",
        "Remember last profile",
        "Auto-select the last profile when the app opens",
        *remember,
        cx,
        move |on, v, cx| v.remember_profile(owner.clone(), on, cx),
    ));
    if !user.is_anonymous {
        let owner = user.clone();
        p = p.child(settings_row(
            "sync-library",
            "Sync library now",
            "Send pending library changes and fetch changes from your account",
            "↻",
            cx,
            move |v, cx| v.sync_library(owner.clone(), cx),
        ));
        if a.native_settings.confirm_progress_download {
            let owner = user.clone();
            p = p.child(muted("Add supported movie and episode progress from this account. Existing entries stay unchanged. Nothing is uploaded."))
                .child(settings_row("confirm-progress-download", "Download and add", "Only this profile’s public IMDb playback entries", "↓", cx,
                    move |v, cx| v.download_watch_progress(owner.clone(), cx),
                ))
                .child(settings_row("cancel-progress-download", "Cancel", "", "", cx, |v, cx| {
                    v.app().native_settings.confirm_progress_download = false;
                    cx.notify();
                }));
        } else if !a.loading {
            p = p.child(settings_row(
                "progress-download",
                "Download playback progress",
                "Add missing progress saved to this profile in your account",
                "↓",
                cx,
                |v, cx| {
                    let a = v.app();
                    a.notice = None;
                    a.native_settings.confirm_playback_download = false;
                    a.native_settings.confirm_progress_download = true;
                    cx.notify();
                },
            ));
        }
        if a.native_settings.confirm_playback_download {
            let owner = user.clone();
            p = p
                .child(muted("Replace matching audio and subtitle languages, subtitle switches, intro skipping and chapter preferences for this profile. Nothing will be uploaded."))
                .child(settings_row(
                    "confirm-playback-download", "Download and apply", "Only this profile’s supported playback preferences", "↓", cx,
                    move |v, cx| v.download_playback_preferences(owner.clone(), cx),
                ))
                .child(settings_row("cancel-playback-download", "Cancel", "", "", cx, |v, cx| {
                    v.app().native_settings.confirm_playback_download = false;
                    cx.notify();
                }));
        } else if !a.loading {
            p = p.child(settings_row(
                "playback-download",
                "Download playback preferences",
                "Restore supported preferences saved to this profile in your account",
                "↓",
                cx,
                |v, cx| {
                    let a = v.app();
                    a.notice = None;
                    a.native_settings.confirm_progress_download = false;
                    a.native_settings.confirm_playback_download = true;
                    cx.notify();
                },
            ));
        }
    } else {
        p = p.child(muted("Guest profiles are stored on this device only."));
    }
    p.child(settings_row(
        "sign-out",
        "Sign out",
        "Return to the sign-in screen",
        "›",
        cx,
        |v, cx| {
            v.app().navigate(Page::ConfirmLogout, true);
            cx.notify();
        },
    ))
}

fn continue_preferences(mut p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    use crate::services::continue_watching::Setting;
    use nuvio_trackers::preferences::{ClickAction, SectionStyle, SortMode};
    let Some(prefs) = &a.native_settings.continue_prefs else {
        return p;
    };
    for (id, name, desc, value, make) in [
        (
            "cw-visible",
            "Show Continue Watching",
            "Display the shelf in Home",
            prefs.is_visible,
            Setting::Visible as fn(bool) -> Setting,
        ),
        (
            "cw-thumbnails",
            "Episode thumbnails",
            "Use an episode’s own artwork when available",
            prefs.use_episode_thumbnails,
            Setting::Thumbnails,
        ),
        (
            "cw-spoilers",
            "Hide spoiler images",
            "Use series artwork for unwatched episodes",
            prefs.blur_next_up,
            Setting::Spoilers,
        ),
        (
            "cw-unaired",
            "Show unaired episodes",
            "Include upcoming episodes from the saved Next Up cache",
            prefs.show_unaired_next_up,
            Setting::Unaired,
        ),
        (
            "cw-furthest",
            "Next up from furthest episode",
            "Prefer the furthest episode you completed",
            prefs.up_next_from_furthest_episode,
            Setting::Furthest,
        ),
    ] {
        p = p.child(toggle(id, name, desc, value, cx, move |on, v, cx| {
            update_continue(v, make(on), cx)
        }));
    }
    let (style, next_style) = match prefs.style {
        SectionStyle::Card => ("Card", SectionStyle::Wide),
        SectionStyle::Wide => ("Wide", SectionStyle::Poster),
        SectionStyle::Poster => ("Poster", SectionStyle::Card),
    };
    let (sort, next_sort) = match prefs.sort_mode {
        SortMode::Default => ("Recent first", SortMode::StreamingStyle),
        SortMode::StreamingStyle => ("Released first", SortMode::SplitUpcoming),
        SortMode::SplitUpcoming => ("Separate upcoming", SortMode::Default),
    };
    let (click, next_click) = match prefs.click_action {
        ClickAction::Stream => ("Streams", ClickAction::Details),
        ClickAction::Details => ("Details", ClickAction::DetailsForUpcoming),
        ClickAction::DetailsForUpcoming => ("Details for upcoming", ClickAction::Stream),
    };
    for (id, label, value, change) in [
        ("cw-style", "Card style", style, Setting::Style(next_style)),
        ("cw-sort", "Sort order", sort, Setting::Sort(next_sort)),
        ("cw-click", "Open on click", click, Setting::Click(next_click)),
    ] {
        p = p.child(settings_row(
            id,
            label,
            "Click to change",
            value,
            cx,
            move |v, cx| update_continue(v, change, cx),
        ));
    }
    p
}

fn update_continue(
    v: &mut Player,
    setting: crate::services::continue_watching::Setting,
    cx: &mut Context<Player>,
) {
    if v.app().loading {
        return;
    }
    let Some(data) = v.app().data.clone() else { return };
    v.job(
        async move {
            let prefs = data.set_continue_preference(setting)?;
            let rows = data.continue_watching()?;
            Ok((prefs, rows))
        },
        cx,
        |v, (prefs, rows), _| {
            v.app().native_settings.continue_prefs = Some(prefs);
            v.app().home.continue_rows = rows;
        },
    );
}

fn hero_sources(
    settings: &HomeCatalogSettings,
    catalogs: &[Catalog],
    selected: &[String],
    a: &Desktop,
    wide: bool,
    cx: &Context<Player>,
) -> Option<Div> {
    use crate::{
        locale::tr,
        locale_format::{Arg, text},
    };
    let mut counts = std::collections::BTreeMap::new();
    for catalog in catalogs {
        *counts.entry(service::catalog_key(catalog)).or_insert(0_u32) += 1;
    }
    let catalogs: Vec<_> = catalogs
        .iter()
        .filter(|c| {
            let key = service::catalog_key(c);
            !key.starts_with("collection_") && counts[&key] == 1
        })
        .collect();
    if !settings.hero_enabled || catalogs.is_empty() {
        return None;
    }
    let cap = nuvio_core::home_catalog::HERO_SOURCE_SELECTION_LIMIT;
    let expanded = a.native_settings.hero_sources_expanded;
    let name = |c: &Catalog| {
        let key = service::catalog_key(c);
        if let Some(title) = settings
            .items
            .iter()
            .find(|row| row.key == key)
            .map(|row| row.custom_title.trim())
            .filter(|title| !title.is_empty())
        {
            return title.to_owned();
        }
        let clean = if c.entry.name.trim().is_empty() {
            c.manifest.name.trim()
        } else {
            c.entry.name.trim()
        };
        let kind = match c.entry.kind.as_str() {
            "movie" => tr(cx, "media_movies", "Movies"),
            "series" => tr(cx, "media_series", "Series"),
            other => other,
        };
        if kind.is_empty() {
            clean.into()
        } else {
            format!("{clean} - {kind}")
        }
    };
    let active = catalogs
        .iter()
        .filter(|c| selected.contains(&service::catalog_key(c)))
        .map(|c| name(c))
        .collect::<Vec<_>>();
    let summary = if active.is_empty() {
        tr(
            cx,
            "settings_homescreen_no_sources_selected",
            "No hero sources selected",
        )
        .to_owned()
    } else {
        active.join(", ")
    };
    let count = text(
        cx,
        "settings_homescreen_selected_count",
        "%1$d of %2$d selected",
        &[Arg::Number(active.len() as i32), Arg::Number(cap as i32)],
    );
    let rtl = crate::locale::is_rtl(cx);
    let muted_ink = rgb(nuvio_core::theme::TEXT_MUTED.to_rgb_u32());
    let primary_ink = rgb(nuvio_core::theme::TEXT_PRIMARY.to_rgb_u32());
    let palette = shell::colors(a);
    let border = rgb(0x252525);
    let flip = |v: &mut Player, cx: &mut Context<Player>| {
        let settings = &mut v.app().native_settings;
        settings.hero_sources_expanded = !settings.hero_sources_expanded;
        cx.notify();
    };
    let expander = div()
        .id("hero-sources")
        .role(Role::Button)
        .tab_index(0)
        .aria_label(count.clone())
        .aria_description(summary.clone())
        .aria_expanded(expanded)
        .cursor_pointer()
        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)))
        .flex()
        .flex_none()
        .when(rtl, |s| s.flex_row_reverse().text_align(gpui::TextAlign::Right))
        .items_start()
        .justify_between()
        .w_full()
        .min_h(px(66.))
        .px(px(15.))
        .py(px(12.))
        .gap_3()
        .child(
            col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .text_color(primary_ink)
                        .text_size(px(16.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(count),
                )
                .child(
                    div()
                        .text_color(muted_ink)
                        // The release and GPUI use different text shapers at fractional size.
                        // Match the summary advance without changing its 18 px line box.
                        .text_size(px(13.32))
                        .line_height(px(18.))
                        .relative()
                        .top(px(0.5))
                        .child(summary),
                ),
        )
        .child(
            gpui::svg()
                .flex_none()
                .size(px(24.))
                .mt(px(2.))
                .text_color(muted_ink)
                .path(if expanded {
                    "hero-source-up"
                } else {
                    "hero-source-down"
                }),
        )
        .on_click(cx.listener(move |v, _, _, cx| flip(v, cx)))
        .on_key_down(cx.listener(move |v, e: &KeyDownEvent, _, cx| {
            if activate_key(e) {
                cx.stop_propagation();
                flip(v, cx);
            }
        }));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let expander = expander.relative().child(
        gpui::canvas(
            |_, _, _| (),
            |bounds, _, _, _| {
                fixture::capture(&"hero-source-expander".into(), bounds);
            },
        )
        .absolute()
        .inset_0(),
    );
    let mut surface = col()
        .gap_0()
        .w_full()
        .rounded(px(24.))
        .border_1()
        .border_color(border)
        .overflow_hidden()
        .bg(rgb(palette.background_elevated.to_rgb_u32()))
        .child(expander);
    if expanded {
        for catalog in catalogs {
            let key = service::catalog_key(catalog);
            let on = selected.contains(&key);
            let locked = !on && active.len() >= cap;
            let subtitle = if locked {
                text(
                    cx,
                    "settings_homescreen_limit_reached",
                    "%1$s • Limit reached (max %2$d)",
                    &[Arg::Text(&catalog.manifest.name), Arg::Number(cap as i32)],
                )
            } else {
                catalog.manifest.name.clone()
            };
            let title = name(catalog);
            let indent = px(if wide { 77. } else { 65. });
            let divider = div()
                .h(px(1.))
                .bg(border)
                .flex_none()
                .when(rtl, |s| s.mr(indent))
                .when(!rtl, |s| s.ml(indent));
            let knob = div()
                .size(px(if on { 24. } else { 16. }))
                .rounded_full()
                .bg(if on {
                    rgb(palette.on_secondary.to_rgb_u32())
                } else {
                    muted_ink
                });
            let switch = row()
                .w(px(52.))
                .h(px(32.))
                .gap_0()
                .flex_none()
                .rounded_full()
                .when(on != rtl, |s| s.justify_end())
                .when(on == rtl, |s| s.justify_start())
                .px(px(if on { 4. } else { 8. }))
                .bg(if on {
                    rgb(palette.secondary.to_rgb_u32())
                } else {
                    rgb(0x242829)
                })
                .when(locked, |s| {
                    s.bg(gpui::rgba(0)).border_1().border_color(rgb(0x46484a))
                })
                .child(if locked { knob.opacity(0.55) } else { knob });
            let enabled = !locked && !a.loading;
            let apply = key.clone();
            let switch_row = row()
                .id(format!("hero-source:{key}"))
                .role(Role::Switch)
                .aria_label(title.clone())
                .aria_description(subtitle.clone())
                .aria_toggled(if on {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .when(rtl, |s| s.flex_row_reverse().text_align(gpui::TextAlign::Right))
                .w_full()
                .flex_none()
                .min_h(px(if wide { 80. } else { 76. }))
                .py(px(if wide { 16. } else { 14. }))
                .px(px(if wide { 19. } else { 15. }))
                .justify_between()
                .child(
                    col()
                        .min_w_0()
                        .flex_1()
                        .gap_1()
                        .when(locked, |c| c.opacity(0.70))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(primary_ink)
                                .text_size(px(16.))
                                .line_height(px(24.))
                                .relative()
                                .top(px(2.))
                                .child(title),
                        )
                        .child(
                            div()
                                .text_color(muted_ink)
                                .text_size(px(15.))
                                .line_height(px(20.))
                                .child(subtitle),
                        ),
                )
                .child(switch)
                .when(enabled, |r| {
                    let click = apply.clone();
                    r.cursor_pointer()
                        .tab_index(0)
                        .focus(|s| s.border_1().border_color(rgb(0xf5f5f5)))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.home_setting(HomeSetting::HeroSource(click.clone(), !on), cx)
                        }))
                        .on_key_down(cx.listener(move |v, e: &KeyDownEvent, _, cx| {
                            if activate_key(e) {
                                cx.stop_propagation();
                                v.home_setting(HomeSetting::HeroSource(apply.clone(), !on), cx);
                            }
                        }))
                });
            #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
            let switch_row = switch_row.relative().child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        fixture::capture(&format!("hero-source:{key}").into(), bounds);
                    },
                )
                .absolute()
                .inset_0(),
            );
            surface = surface.child(divider).child(switch_row);
        }
    }
    let heading = crate::locale::resource(cx, "settings_homescreen_section_hero_sources", "Hero catalogs");
    Some(
        col()
            .w_full()
            .gap(px(if wide { 12. } else { 10. }))
            .child(
                div()
                    .px(px(24.))
                    .text_size(px(14.))
                    .line_height(px(16.))
                    .relative()
                    .top(px(1.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(muted_ink)
                    .when(rtl, |s| s.text_align(gpui::TextAlign::Right))
                    .child(heading.to_uppercase()),
            )
            .child(surface),
    )
}

fn home(mut p: Div, a: &Desktop, wide: bool, cx: &Context<Player>) -> Div {
    let Some((settings, catalogs, trailers, hero)) = a.native_settings.home.as_ref() else {
        return p;
    };
    p = p
        .gap(px(18.))
        .child(super::home_layout::group(a, settings, wide, cx));
    if let Some(picker) = hero_sources(settings, catalogs, hero, a, wide, cx) {
        p = p.child(picker);
    }
    // Preserve native-only capabilities without mixing them into the release's Home Layout group.
    p = p
        .child(toggle(
            "home-trailers",
            "Hero trailers",
            "Play supported trailers muted in the Home banner. Watch pages open only on request.",
            *trailers,
            cx,
            |on, v, cx| v.home_trailers(on, cx),
        ))
        .child(link(
            "home-continue",
            "Continue Watching",
            "Cards, progress, and next episodes",
            cx,
        ));
    p = p.child(toggle(
        "home-order",
        "Follow addon order",
        "Show catalogs in the order of the installed addons",
        settings.follow_addons_order,
        cx,
        |on, v, cx| v.home_setting(HomeSetting::FollowAddons(on), cx),
    ));
    if catalogs.is_empty() {
        return p.child(muted(
            "No installed addon has a catalog that can be shown on Home.",
        ));
    }
    let mut list = section("Catalogs shown on Home");
    for (i, c) in catalogs.iter().enumerate() {
        let key = service::catalog_key(c);
        let on = settings
            .items
            .iter()
            .find(|p| p.key == key)
            .is_none_or(|p| p.enabled);
        let title = if c.entry.name.trim().is_empty() {
            c.manifest.name.clone()
        } else {
            c.entry.name.clone()
        };
        let desc = format!("{} · {}", c.manifest.name, c.entry.kind);
        let apply_key = key.clone();
        let tile = settings_row(
            ("catalog", i),
            title,
            desc,
            if on { "On" } else { "Off" },
            cx,
            move |v, cx| v.home_setting(HomeSetting::CatalogEnabled(apply_key.clone(), !on), cx),
        )
        .w_auto()
        .flex_1()
        .min_w_0();
        let edit_key = key.clone();
        let current_name = settings
            .items
            .iter()
            .find(|p| p.key == key)
            .map(|p| p.custom_title.clone())
            .unwrap_or_default();
        let name_label = if current_name.is_empty() {
            "Display Name".into()
        } else {
            format!("Display Name: {current_name}")
        };
        let edit_button = button(("edit-catalog-name", i), name_label, cx, move |v, cx| {
            let a = v.app();
            if !a.loading {
                a.native_settings.home_display_editor = Some(edit_key.clone());
                a.fields.home_display_name = current_name.clone();
                a.fields.focus_on(Field::HomeDisplayName);
                cx.notify();
            }
        });
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let edit_button = edit_button.relative().child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, _, _| {
                    fixture::capture(&SharedString::from("Edit catalog display name"), bounds)
                },
            )
            .absolute()
            .inset_0(),
        );
        let mut line = row().child(tile).child(edit_button);
        let editing = a.native_settings.home_display_editor.as_ref() == Some(&key);
        if !settings.follow_addons_order {
            let prev = key.clone();
            if i > 0 {
                line = line.child(
                    button(("move-catalog-up", i), "↑", cx, move |v, cx| {
                        v.home_setting(HomeSetting::MoveCatalog(prev.clone(), true), cx)
                    })
                    .aria_label("Move catalog earlier"),
                );
            }
            if i + 1 < catalogs.len() {
                line = line.child(
                    button(("move-catalog-down", i), "↓", cx, move |v, cx| {
                        v.home_setting(HomeSetting::MoveCatalog(key.clone(), false), cx)
                    })
                    .aria_label("Move catalog later"),
                );
            }
        }
        list = list.child(line).when(editing, |list| {
            list.child(
                row()
                    .child(
                        super::view::input(
                            Field::HomeDisplayName,
                            "home-display-name",
                            "Default catalog name",
                            a,
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(button(
                        "save-home-display-name",
                        "Save",
                        cx,
                        Player::save_home_display_name,
                    ))
                    .child(button(
                        "cancel-home-display-name",
                        "Cancel",
                        cx,
                        Player::cancel_home_display_name,
                    )),
            )
        });
    }
    p.child(list)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LanguageField {
    Audio,
    SecondaryAudio,
    Subtitle,
    SecondarySubtitle,
}
const LANGUAGES: &[&str] = &[
    "ar", "bn", "bg", "ca", "zh-cn", "zh-tw", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "de", "el",
    "he", "hi", "hu", "id", "it", "ja", "ko", "lv", "lt", "ms", "no", "fa", "pl", "pt", "pt-br", "ro", "ru",
    "sr", "sk", "sl", "es", "es-419", "sw", "sv", "ta", "th", "tr", "uk", "ur", "vi",
];
fn language_label(code: Option<&str>) -> String {
    match code {
        None | Some("none") => "None".into(),
        Some("device") => "Device language".into(),
        Some("original") => "Original".into(),
        Some("default") => "Default track".into(),
        Some("forced") => "Forced only".into(),
        Some(code) => nuvio_player::languages::language_label(code)
            .unwrap_or(code)
            .into(),
    }
}
fn language_row(
    field: LanguageField,
    title: &'static str,
    code: Option<&str>,
    cx: &Context<Player>,
) -> Stateful<Div> {
    settings_row(
        title,
        title,
        "Applies to the next catalog stream",
        language_label(code),
        cx,
        move |v, cx| {
            v.app().native_settings.languages = Some(field);
            cx.notify();
        },
    )
}
fn stream_selection(mut p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    let Some(policy) = &a.native_settings.stream_policy else {
        return p.child(muted(if a.loading {
            "Loading source preferences…"
        } else {
            "Source preferences unavailable."
        }));
    };
    let mode = policy.mode;
    p = p
        .child(section("Selection mode"))
        .child(settings_row(
            "stream-manual-mode",
            "Manual",
            "Choose the stream yourself (default)",
            if mode == SourceMode::Manual {
                "Selected"
            } else {
                ""
            },
            cx,
            |v, cx| v.change_stream_policy(SourceChange::Manual, cx),
        ))
        .child(settings_row(
            "stream-first-mode",
            "First eligible stream",
            "Try the first supported media source after the cancellation window",
            if mode == SourceMode::FirstStream {
                "Selected"
            } else {
                ""
            },
            cx,
            |v, cx| v.change_stream_policy(SourceChange::First, cx),
        ))
        .child(section("Match preset"));
    for (i, (name, pattern)) in stream_policy::PRESETS.into_iter().enumerate() {
        p = p.child(settings_row(
            ("stream-match-preset", i),
            name,
            "Use a saved regular-expression rule",
            if mode == SourceMode::RegexMatch && policy.regex == pattern {
                "Selected"
            } else {
                ""
            },
            cx,
            move |v, cx| v.change_stream_policy(SourceChange::Preset(pattern), cx),
        ));
    }
    if mode == SourceMode::RegexMatch
        && !stream_policy::PRESETS
            .iter()
            .any(|(_, pattern)| policy.regex == *pattern)
    {
        p = p.child(muted(
            "This profile has a custom match rule saved by another client.",
        ));
    }
    if mode != SourceMode::Manual {
        let installed_only = policy.source == SourceScope::InstalledAddonsOnly;
        p = p
            .child(section("Automatic playback"))
            .child(settings_row(
                "stream-scope",
                "Source scope",
                "Only eligible direct installed addons can launch automatically in this app",
                match policy.source {
                    SourceScope::AllSources => "All supported",
                    SourceScope::InstalledAddonsOnly => "Installed addons",
                    SourceScope::EnabledPluginsOnly => "Plugins only (unavailable)",
                },
                cx,
                move |v, cx| {
                    v.change_stream_policy(
                        SourceChange::Scope(if installed_only {
                            SourceScope::AllSources
                        } else {
                            SourceScope::InstalledAddonsOnly
                        }),
                        cx,
                    )
                },
            ))
            .child(toggle(
                "stream-fallback",
                "Try another match",
                "If the stream fails before its first video frame",
                policy.fallback_on_failure,
                cx,
                |on, v, cx| v.change_stream_policy(SourceChange::Fallback(on), cx),
            ));
    }
    p
}

fn stream_appearance(p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    let Some(prefs) = a.native_settings.stream_appearance else {
        return p.child(muted(if a.loading {
            "Loading stream preferences…"
        } else {
            "Stream preferences unavailable."
        }));
    };
    let top = prefs.placement == StreamBadgePlacement::Top;
    p.child(section("Badges"))
        .child(toggle(
            "stream-size-badges",
            "File-size badges",
            "Show the size when provided by the source",
            prefs.sizes,
            cx,
            |on, v, cx| v.change_stream_appearance(StreamAppearanceChange::Sizes(on), cx),
        ))
        .child(settings_row(
            "stream-badge-position",
            "Badge position",
            "Place badges above or below the stream name",
            if top { "Top" } else { "Bottom" },
            cx,
            move |v, cx| {
                v.change_stream_appearance(
                    StreamAppearanceChange::Placement(if top {
                        StreamBadgePlacement::Bottom
                    } else {
                        StreamBadgePlacement::Top
                    }),
                    cx,
                )
            },
        ))
        .child(section("Display"))
        .child(toggle(
            "stream-addon-logos",
            "Addon logo",
            "Show the source logo when one is available",
            prefs.logos,
            cx,
            |on, v, cx| v.change_stream_appearance(StreamAppearanceChange::Logos(on), cx),
        ))
        .child(settings_row(
            "reset-stream-display",
            "Reset stream display",
            "Restore the default badge position, sizes and logos",
            "",
            cx,
            |v, cx| v.change_stream_appearance(StreamAppearanceChange::Reset, cx),
        ))
}

fn choices(mut p: Div, field: LanguageField, prefs: &PlaybackPreferences, cx: &Context<Player>) -> Div {
    p = p.child(button("cancel-language", "Cancel", cx, |v, cx| {
        v.app().native_settings.languages = None;
        cx.notify()
    }));
    let (active, options): (_, &[Option<&'static str>]) = match field {
        LanguageField::Audio => (
            Some(prefs.primary_audio.as_str()),
            &[Some("device"), Some("default"), Some("original")],
        ),
        LanguageField::SecondaryAudio => (
            prefs.secondary_audio.as_deref(),
            &[None, Some("device"), Some("original")],
        ),
        LanguageField::Subtitle => (
            Some(prefs.primary_subtitle.as_str()),
            &[Some("none"), Some("device"), Some("forced")],
        ),
        LanguageField::SecondarySubtitle => (prefs.secondary_subtitle.as_deref(), &[None]),
    };
    let mut tiles = row().flex_wrap();
    for (i, option) in options
        .iter()
        .copied()
        .chain(LANGUAGES.iter().copied().map(Some))
        .enumerate()
    {
        let same = active == option;
        let label = language_label(option);
        tiles = tiles.child(button(
            ("language", i),
            if same { format!("✓ {label}") } else { label },
            cx,
            move |v, cx| {
                let change = match field {
                    LanguageField::Audio => {
                        PlaybackSetting::PrimaryAudio(option.expect("required audio setting"))
                    }
                    LanguageField::SecondaryAudio => PlaybackSetting::SecondaryAudio(option),
                    LanguageField::SecondarySubtitle => PlaybackSetting::SecondarySubtitle(option),
                    LanguageField::Subtitle => {
                        PlaybackSetting::Subtitle(option.expect("required subtitle setting"))
                    }
                };
                v.playback_setting(change, cx)
            },
        ))
    }
    p.child(tiles)
}
fn up_next(p: Div, prefs: &PlaybackPreferences, cx: &Context<Player>) -> Div {
    let mode = prefs.threshold.threshold_mode;
    let is_pct = mode == NextEpisodeThresholdMode::Percentage;
    let (value, min, max, suffix) = if is_pct {
        (
            prefs.threshold.threshold_percent,
            next_episode::MIN_THRESHOLD_PERCENT,
            next_episode::MAX_THRESHOLD_PERCENT,
            " %",
        )
    } else {
        (
            prefs.threshold.threshold_minutes_before_end,
            next_episode::MIN_THRESHOLD_MINUTES,
            next_episode::MAX_THRESHOLD_MINUTES,
            " min",
        )
    };
    let label = if is_pct {
        "Percentage watched"
    } else {
        "Minutes before the end"
    };
    let alt = if is_pct {
        NextEpisodeThresholdMode::MinutesBeforeEnd
    } else {
        NextEpisodeThresholdMode::Percentage
    };
    let step = |id: &'static str, label: &'static str, delta: f32| {
        button(id, label, cx, move |v, cx| {
            let next = (value + delta).clamp(min, max);
            if next != value {
                v.playback_setting(
                    if is_pct {
                        PlaybackSetting::UpNextPercent(next)
                    } else {
                        PlaybackSetting::UpNextMinutes(next)
                    },
                    cx,
                )
            }
        })
    };
    let autoplay = prefs.threshold.auto_play_next_episode_enabled;
    let still_watching = prefs.threshold.still_watching_enabled;
    let still_after = prefs.threshold.still_watching_episode_threshold;
    p.child(settings_row(
        "next-auto",
        "Auto-play next episode",
        "Start an aired episode when exactly one eligible direct source is available",
        if autoplay { "On" } else { "Off" },
        cx,
        move |v, cx| v.playback_setting(PlaybackSetting::UpNextAuto(!autoplay), cx),
    ))
    .when(autoplay, |p| {
        p.child(settings_row(
            "still-watching",
            "Are you still watching?",
            "Pause after consecutive automatic episodes to confirm you want to continue",
            if still_watching { "On" } else { "Off" },
            cx,
            move |v, cx| v.playback_setting(PlaybackSetting::StillWatching(!still_watching), cx),
        ))
    })
    .when(autoplay && still_watching, |p| {
        p.child(
            row()
                .child(button("still-fewer", "−", cx, move |v, cx| {
                    if still_after > next_episode::MIN_STILL_WATCHING_EPISODE_THRESHOLD {
                        v.playback_setting(PlaybackSetting::StillWatchingThreshold(still_after - 1), cx)
                    }
                }))
                .child(heading(format!("After {still_after} automatic episodes")))
                .child(button("still-more", "+", cx, move |v, cx| {
                    if still_after < next_episode::MAX_STILL_WATCHING_EPISODE_THRESHOLD {
                        v.playback_setting(PlaybackSetting::StillWatchingThreshold(still_after + 1), cx)
                    }
                })),
        )
    })
    .child(settings_row(
        "threshold-mode",
        "Show next episode control",
        "Choose how its appearance is timed",
        label,
        cx,
        move |v, cx| v.playback_setting(PlaybackSetting::UpNextMode(alt), cx),
    ))
    .child(
        row()
            .child(step("next-less", "−", -0.5))
            .child(heading(format!("{value}{suffix}")))
            .child(step("next-more", "+", 0.5)),
    )
}

fn advanced(mut p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    if matches!(a.host, Some(Host::Cloud(_))) {
        p = p.child(section("Startup").child(link(
            "advanced-account",
            "Account",
            "Remember the last selected profile",
            cx,
        )));
    }
    if let Some(enabled) = a.native_settings.discord_allowed {
        p = p.child(section(crate::locale::tr(cx, "settings_advanced_section_discord", "Discord")).child(toggle(
            "discord-rich-presence",
            crate::locale::tr(cx, "settings_advanced_discord_rich_presence", "Discord Rich Presence"),
            "Share only “Watching a movie” or “Watching a series” with the local Discord app. No title, time, art or browsing activity is shared.",
            enabled,
            cx,
            |on, v, cx| v.set_discord_presence(on, cx),
        )));
    }
    p = p.child(section("Privacy").child(link(
        "advanced-search",
        "Search history",
        "View or clear recent searches",
        cx,
    )));
    p = p.child(
        section(crate::locale::tr(
            cx,
            "settings_advanced_section_controller",
            "Controller",
        ))
        .child(settings_row(
            "advanced-controller",
            crate::locale::tr(cx, "settings_advanced_controller_input", "Controller Input"),
            crate::locale::tr(
                cx,
                "settings_advanced_controller_input_description",
                "Use a gamepad to navigate and control playback.",
            ),
            "›",
            cx,
            |v, cx| v.open_setting("Gamepad", cx),
        )),
    );
    if let Some(stats) = a.native_settings.storage.as_ref() {
        let figures = section("Local storage")
            .child(muted(format!(
                "{} saved items · {} addons",
                stats.library, stats.addons
            )))
            .child(muted(format!(
                "{} artwork files · {:.1} MiB on disk",
                stats.artwork_entries,
                stats.artwork_bytes as f64 / (1024. * 1024.)
            )));
        p = p.child(figures);
        if let Some(path) = stats.artwork_path.as_ref() {
            p=p.child(section("Artwork cache").child(muted(path.display().to_string()))
                .child(settings_row("trim-artwork","Trim artwork cache","Clear artwork from memory and evict old disk entries above its budget. Does not delete watch history or downloads.","›",cx,|v,cx|v.trim_settings_artwork(cx))));
        }
    }
    p
}

fn p2p(p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    let Some(data) = a.data.as_ref() else { return p };
    if !data.engines.torrent_available() {
        return p.child(muted("The torrent engine is not installed in this build."));
    }
    p.child(toggle(
        "torrent-playback",
        "Torrent playback",
        "Play torrent sources by connecting to peers. Uploads follow the profile’s saved P2P preference.",
        data.engines.torrent_enabled(),
        cx,
        |enabled, v, cx| {
            if v.app().loading {
                return;
            }
            let Some(data) = v.app().data.clone() else { return };
            v.job(
                async move { data.set_torrent_enabled(enabled) },
                cx,
                |v, access, _| {
                    if let Some(data) = v.app().data.as_mut() {
                        data.engines = access;
                    }
                },
            );
        },
    ))
}

fn integrations(mut p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    p = p.child(link(
        "playback-usenet",
        "Usenet",
        "Configure private providers and Newznab indexers",
        cx,
    ));
    p = p
        .child(link(
            "installed-plugins",
            "Plugins",
            "Installed repositories and saved fallback permissions",
            cx,
        ))
        .child(settings_row(
            "manage-integrations",
            "Addons",
            "Review, enable or disable installed providers",
            "›",
            cx,
            |v, cx| v.section(Section::Addons, cx),
        ));
    if matches!(a.host, Some(Host::Cloud(_))) {
        p = p.child(settings_row(
            "watch-party",
            "Watch Party",
            "Create or join a synchronized watch party",
            "›",
            cx,
            |v, cx| v.open_party(None, cx),
        ));
    }
    p = p.child(settings_row(
        "tmdb-metadata",
        "TMDB enrichment",
        "People, production metadata and related titles",
        "›",
        cx,
        |v, cx| v.open_metadata_preferences(cx),
    ));
    p.child(link(
        "saved-tracking",
        "Tracking",
        "View saved tracking connections and tracking addons",
        cx,
    ))
}

fn tracking(mut p: Div, a: &Desktop, cx: &Context<Player>) -> Div {
    if let Some(activity) = &a.native_settings.playback_activity {
        p = p.child(section("Playback activity"))
            .child(muted("Optional capture for this profile’s catalog playback. Saves public IMDb IDs, progress and playback actions on this device. Nothing is sent automatically."))
            .child(toggle("capture-playback-activity", "Capture playback activity",
                "Turning this off clears the playback activity queue", activity.enabled, cx, |on, v, cx| {
                    v.change_playback_activity(Some(on), cx)
                }))
            .child(muted(format!("Recent activity queued on this device: {}", activity.queued)));
        if activity.queued > 0 {
            p = p.child(settings_row(
                "clear-playback-activity",
                "Clear queued activity",
                "Remove captured events on this device",
                "",
                cx,
                |v, cx| v.change_playback_activity(None, cx),
            ));
        }
        if activity.can_send && !a.loading {
            if a.native_settings.confirm_activity_send {
                p = p.child(muted("Send recent movie start, pause and stop actions with IMDb ID and progress to the same connected Trakt account. Trakt records their receipt now."))
                    .child(settings_row("confirm-trakt-activity", "Send movie activity", "Up to 12 items per request", "›", cx, Player::send_playback_activity))
                    .child(settings_row("cancel-trakt-activity", "Cancel", "", "", cx, |v, cx| {
                        v.app().native_settings.confirm_activity_send = false;
                        cx.notify();
                    }));
            } else {
                p = p.child(settings_row(
                    "send-trakt-activity",
                    "Send queued movie activity to Trakt",
                    "Only sends events captured for this same connection",
                    "›",
                    cx,
                    |v, cx| {
                        v.app().native_settings.confirm_activity_send = true;
                        cx.notify();
                    },
                ));
            }
        }
    }
    if let Some(status) = a.native_settings.tracking {
        let mut providers = section("Tracking providers");
        for (name, saved) in [
            ("Trakt", status.trakt),
            ("Simkl", status.simkl),
            ("MDBList", status.mdblist),
        ] {
            providers = providers.child(
                row()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .rounded(px(10.))
                    .bg(rgb(shell::colors(a).background_card.to_rgb_u32()))
                    .child(name)
                    .child(muted(if saved {
                        "Saved connection"
                    } else {
                        "No saved connection"
                    })),
            );
        }
        p=p.child(providers.child(muted("Status reflects this profile’s saved connections. Provider sign-in, automatic scrobbling and provider sync are not available in the native client.")));
    }
    if let Some(snapshot) = &a.native_settings.offline_tracking {
        use crate::services::tracking_cache::{CacheStatus, Cached};
        fn records<T>(
            title: &'static str,
            source: Option<&Cached<T>>,
            local: &'static str,
            name: impl Fn(&T) -> String,
        ) -> Div {
            let group = section(title);
            let Some(source) = source else {
                return group.child(muted(local));
            };
            let description = match source.status {
                CacheStatus::Disconnected => "No saved connection. Private cached records are hidden.",
                CacheStatus::Unavailable => {
                    "No compatible saved snapshot is available. Remote data may still exist."
                }
                CacheStatus::Unverified => "The saved snapshot could not be tied to the saved connection.",
                CacheStatus::Cached if source.rows.is_empty() => {
                    "No matching records in the saved snapshot. It has not been refreshed here."
                }
                CacheStatus::Cached => "Saved snapshot. It may be out of date.",
            };
            let mut group = group.child(muted(format!(
                "{} • {description}",
                source.provider.display_name()
            )));
            for value in source.rows.iter().take(100) {
                group = group.child(div().py_2().px_4().child(name(value)));
            }
            if source.rows.len() > 100 {
                group = group.child(muted(format!(
                    "Showing 100 of {} saved records.",
                    source.rows.len()
                )));
            }
            group
        }
        p = p
            .child(records(
                "Continue Watching source",
                snapshot.progress.as_ref(),
                "Nuvio progress. See Home.",
                |entry| entry.title.clone(),
            ))
            .child(records(
                "Watched history source",
                snapshot.watched.as_ref(),
                "Nuvio progress. See History.",
                |entry| match (entry.season, entry.episode) {
                    (Some(season), Some(episode)) => format!("{} · S{season:02}E{episode:02}", entry.name),
                    _ => entry.name.clone(),
                },
            ))
            .child(records(
                "Library source",
                snapshot.library.as_ref(),
                "Local library. See Library.",
                |entry| entry.name.clone(),
            ));
    }
    let mut tracking = section("Tracking addons");
    let mut available = false;
    for addon in &a.native_settings.addons {
        if addon.manifest.as_ref().is_some_and(|m| m.is_tracking_addon()) {
            available = true;
            tracking = tracking.child(row().child(addon.display_title()).child(muted(if addon.enabled {
                "Enabled"
            } else {
                "Disabled"
            })));
        }
    }
    if !available {
        tracking = tracking.child(muted("No tracking addon is installed."))
    }
    p.child(tracking)
}

#[cfg(test)]
#[test]
fn settings_search_ranks_actual_pages_and_respects_profile_availability() {
    let matching = |query: &str, cloud: bool| matching_with(query, cloud, |hit| (hit.label, hit.desc));
    assert_eq!(matching("  AUDIO ", false)[0].target, Target::Page("Audio"));
    assert_eq!(
        matching("clear searches", false)[0].target,
        Target::Page("Search history")
    );
    assert!(matching("watch party", false).is_empty());
    assert_eq!(matching("watch party", true)[0].target, Target::WatchParty);
    assert!(matching("   ", true).is_empty());
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(super) mod fixture {
    use super::*;
    use gpui::{Bounds, HeadlessAppContext, Pixels, SharedString, WindowHandle, point, size};
    use std::{cell::RefCell, collections::BTreeMap, path::PathBuf};
    thread_local! {
        static POSITIONS: RefCell<BTreeMap<String, Bounds<Pixels>>> = const { RefCell::new(BTreeMap::new()) };
    }
    pub(in crate::desktop) fn capture(label: &SharedString, bounds: Bounds<Pixels>) {
        POSITIONS.with_borrow_mut(|seen| {
            seen.insert(label.to_string(), bounds);
        });
    }
    fn update<R>(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        action: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(win.into(), |root, _, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, action)
        })
        .unwrap()
    }
    fn wait(app: &mut HeadlessAppContext, win: WindowHandle<Player>, wanted: impl Fn(&Desktop) -> bool) {
        let start = Instant::now();
        loop {
            app.run_until_parked();
            if update(app, win, |v, _| wanted(v.app())) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "Settings operation timed out"
            );
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    fn draw(app: &mut HeadlessAppContext, win: WindowHandle<Player>) {
        POSITIONS.with_borrow_mut(BTreeMap::clear);
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
    }
    fn press(app: &mut HeadlessAppContext, win: WindowHandle<Player>, label: &str) {
        let viewport = app
            .update_window(win.into(), |_, w, _| w.viewport_size())
            .unwrap();
        let mut retries = 0;
        let position = loop {
            draw(app, win);
            let b = POSITIONS.with_borrow(|seen| {
                *seen
                    .get(label)
                    .unwrap_or_else(|| panic!("Missing settings row: {label}"))
            });
            let center = point(b.left() + b.size.width * 0.5, b.top() + b.size.height * 0.5);
            if center.y > px(4.) && center.y < viewport.height - px(4.) {
                break center;
            }
            assert!(
                retries < 10,
                "{label} remained outside the scrollable Settings viewport at {center:?}"
            );
            retries += 1;
            app.update_window(win.into(), |_, w, cx| {
                let pointer = point(
                    center.x.max(px(4.)).min(viewport.width - px(4.)),
                    viewport.height * 0.72,
                );
                let delta = (viewport.height * 0.5 - center.y)
                    .max(-viewport.height * 0.70)
                    .min(viewport.height * 0.70);
                w.simulate_mouse_move(pointer, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                        position: pointer,
                        delta: gpui::ScrollDelta::Pixels(point(px(0.), delta)),
                        modifiers: Default::default(),
                        source: gpui::ScrollSource::Pointer,
                        touch_phase: gpui::TouchPhase::Moved,
                    }),
                    cx,
                );
            })
            .unwrap();
            app.run_until_parked();
        };
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(position, cx);
            w.draw(cx).clear(cx);
            w.dispatch_event(
                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                    button: gpui::MouseButton::Left,
                    position,
                    modifiers: Default::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            w.dispatch_event(
                gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                    button: gpui::MouseButton::Left,
                    position,
                    modifiers: Default::default(),
                    click_count: 1,
                }),
                cx,
            );
        })
        .unwrap();
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and isolated storage"]
    fn real_desktop_account_progress_explicit_cancel_mismatch_and_download() {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            net::TcpListener,
        };
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("account-progress-local");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let (accounts, user) =
            nuvio_sync::Accounts::offscreen_progress_account(listener.local_addr().unwrap().port()).unwrap();
        let db = rt()
            .block_on(accounts.with_account_data(&user, nuvio_storage::Database::session_handle))
            .unwrap();
        let db = Arc::new(db);
        let current = crate::services::library::test_profile_data(db.clone(), 2).unwrap();
        let sibling = crate::services::library::test_profile_data(db, 3).unwrap();
        let cloud = Host::Cloud(Arc::new(accounts));

        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1100.), px(860.)), move |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        press(&mut app, win, "You");
        press(&mut app, win, "Account");
        wait(&mut app, win, |a| {
            matches!(&a.page, Page::Setting(name) if name == "Account") && !a.loading
        });
        let visible = |label: &str| POSITIONS.with_borrow(|seen| seen.contains_key(label));
        let no_connection = || {
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        };
        draw(&mut app, win);
        assert!(!visible("Download playback progress"));
        let install_screen = |app: &mut HeadlessAppContext, screen_user: User| {
            update(app, win, |v, cx| {
                let a = v.app();
                a.host = Some(cloud.clone());
                a.native_settings.account = Some((screen_user, false));
                a.data = Some(current.clone());
                cx.notify();
            });
            draw(app, win);
        };
        // Exercise the real Account view with injected guest and registered screen sessions.
        // Auth/onboarding/profile unlock are outside this fixture.
        install_screen(
            &mut app,
            User {
                is_anonymous: true,
                ..user.clone()
            },
        );
        assert!(!visible("Download playback progress"));
        no_connection();
        install_screen(&mut app, user.clone());
        press(&mut app, win, "Download playback progress");
        draw(&mut app, win);
        assert!(visible("Download and add"));
        no_connection();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("account-progress-confirm-native.png"))
            .unwrap();
        press(&mut app, win, "Cancel");
        draw(&mut app, win);
        assert!(!visible("Download and add"));
        no_connection();
        assert!(current.progress().unwrap().entries().is_empty());

        install_screen(
            &mut app,
            User {
                id: "different-fixture-user".into(),
                ..user.clone()
            },
        );
        press(&mut app, win, "Download playback progress");
        press(&mut app, win, "Download and add");
        wait(&mut app, win, |a| {
            !a.loading && a.notice.as_deref().is_some_and(|s| s.starts_with("Sign in"))
        });
        no_connection();
        assert!(current.progress().unwrap().entries().is_empty());

        let server = std::thread::spawn(move || {
            let at = Instant::now();
            let socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && at.elapsed() < Duration::from_secs(8) =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => panic!("Fixture HTTP accept: {e}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reader = BufReader::new(socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "POST /rest/v1/rpc/sync_pull_watch_progress HTTP/1.1");
            let mut length: Option<usize> = None;
            let mut bearer = false;
            loop {
                line.clear();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line.trim().is_empty() {
                    break;
                }
                let (name, value) = line.trim().split_once(':').unwrap();
                if name.eq_ignore_ascii_case("content-length") {
                    length = Some(value.trim().parse().unwrap());
                } else if name.eq_ignore_ascii_case("authorization") {
                    bearer = value.trim() == "Bearer synthetic-progress-token";
                }
            }
            assert!(bearer);
            let mut body = vec![0; length.filter(|n| *n <= 1024).unwrap()];
            reader.read_exact(&mut body).unwrap();
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                serde_json::json!({"p_profile_id":2})
            );
            let response = r#"[{"content_id":"tt1234567","content_type":"movie","video_id":"tt1234567","position":35000,"duration":2500000,"last_watched":1730000000000}]"#;
            write!(reader.get_mut(), "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
        });
        install_screen(&mut app, user);
        press(&mut app, win, "Download playback progress");
        press(&mut app, win, "Download and add");
        wait(&mut app, win, |a| {
            !a.loading && a.notice.as_deref() == Some("Added 1 playback progress entry to this profile.")
        });
        server.join().unwrap();
        let progress = current.progress().unwrap();
        assert_eq!(progress.entry("tt1234567").unwrap().last_position_ms, 35_000);
        assert!(progress.dirty_keys().is_empty());
        assert!(sibling.progress().unwrap().entries().is_empty());
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("account-progress-complete-native.png"))
            .unwrap();
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and isolated storage"]
    fn real_desktop_usenet_statistics_filters_resets_and_shows_measured_diagnostics() {
        use nuvio_engines::usenet::model::{UsenetIndexer, UsenetProvider, UsenetSourceConfiguration};
        use nuvio_storage::secrets::{AesGcmCipher, SecretProtection};
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let db = nuvio_storage::Database::open_in_memory_with_protection(SecretProtection::required(Some(
            Arc::new(AesGcmCipher::new(&[0x5a; 32])),
        )))
        .unwrap();
        let host = Host::Local(Arc::new(db));
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1100.), px(860.)), move |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Ok(host), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        let config = UsenetSourceConfiguration {
            indexers: vec![UsenetIndexer {
                name: "Synthetic only".into(),
                api_url: "http://127.0.0.1:8000".into(),
                api_key: "fixture-private".into(),
                ..Default::default()
            }],
            providers: vec![UsenetProvider {
                name: "Synthetic only".into(),
                host: "127.0.0.1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        update(&mut app, win, |v, cx| {
            let data = v.app().data.as_ref().unwrap();
            data.save_usenet_profile_config(&config).unwrap();
            crate::services::usenet::measurements::fixture_sample(&data.engines.usenet, &config);
            v.open_setting("Usenet", cx);
        });
        wait(&mut app, win, |a| {
            !a.loading && matches!(&a.page, Page::Setting(s) if s == "Usenet")
        });
        press(&mut app, win, "Statistics");
        wait(&mut app, win, |a| {
            !a.loading && matches!(&a.page, Page::Setting(s) if s == "Usenet statistics")
        });
        let read = |app: &mut HeadlessAppContext| {
            update(app, win, |v, _| {
                v.app()
                    .data
                    .as_ref()
                    .unwrap()
                    .engines
                    .usenet
                    .measurements(&config)
            })
        };
        assert_eq!(read(&mut app).providers[0].1.counts.unwrap().bytes, 4096);
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("usenet-statistics-native.png"))
            .unwrap();
        press(&mut app, win, "TV shows");
        assert!(read(&mut app).indexers[0].1.counts.is_none());
        press(&mut app, win, "Movies");
        assert_eq!(read(&mut app).indexers[0].1.counts.unwrap().searches, 1);
        press(&mut app, win, "Reset statistics");
        press(&mut app, win, "Cancel reset");
        assert_eq!(read(&mut app).indexers[0].1.counts.unwrap().searches, 1);
        press(&mut app, win, "Reset statistics");
        press(&mut app, win, "Clear statistics");
        assert!(read(&mut app).indexers[0].1.counts.is_none());
        update(&mut app, win, |v, cx| v.back_screen(cx));
        wait(&mut app, win, |a| {
            !a.loading && matches!(&a.page, Page::Setting(s) if s == "Usenet")
        });
        press(&mut app, win, "Diagnostics");
        wait(
            &mut app,
            win,
            |a| matches!(&a.page, Page::Setting(s) if s == "Usenet diagnostics"),
        );
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("usenet-diagnostics-native.png"))
            .unwrap();
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and isolated storage"]
    fn real_desktop_usenet_sorting_reorders_preview_and_persists_only_after_save() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        use nuvio_storage::secrets::{AesGcmCipher, SecretProtection};
        let store = nuvio_storage::Database::open_in_memory_with_protection(SecretProtection::required(
            Some(Arc::new(AesGcmCipher::new(&[0x49; 32]))),
        ))
        .unwrap();
        let host = Host::Local(Arc::new(store));
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1100.), px(860.)), move |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Ok(host), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        // The parent Usenet route is opened on synthetic standalone storage; the
        // sorting destination and every edit below use actual painted controls.
        update(&mut app, win, |v, cx| v.open_setting("Usenet", cx));
        wait(&mut app, win, |a| {
            !a.loading && matches!(&a.page, Page::Setting(s) if s == "Usenet")
        });
        press(&mut app, win, "Sorting");
        wait(&mut app, win, |a| {
            !a.loading && matches!(&a.page, Page::Setting(s) if s == "Usenet sorting")
        });
        let read = |app: &mut HeadlessAppContext| {
            update(app, win, |v, _| {
                v.app().data.as_ref().unwrap().usenet_sorting().unwrap()
            })
        };
        let initial = read(&mut app);
        press(&mut app, win, "Move Size up");
        press(&mut app, win, "1. Size");
        assert_eq!(read(&mut app), initial);
        press(&mut app, win, "Discard sorting changes");
        assert_eq!(read(&mut app), initial);
        draw(&mut app, win);
        assert!(POSITIONS.with_borrow(|seen| seen.contains_key("1. Resolution")));
        press(&mut app, win, "Move Size up");
        press(&mut app, win, "1. Size");
        press(&mut app, win, "Save sorting");
        wait(&mut app, win, |a| {
            !a.loading && a.notice.as_deref() == Some("Usenet sorting saved for this profile.")
        });
        let ranking = read(&mut app).ranking.profile().unwrap();
        assert_eq!(
            ranking.sort[0],
            nuvio_engines::usenet::ranking::profile::StreamRankingSort::ascending(
                nuvio_engines::usenet::ranking::profile::StreamRankingKey::Size
            )
        );
        assert!(
            crate::services::usenet::sorting_preview(&ranking)
                .unwrap()
                .results[0]
                .title
                .contains("1080p")
        );
        press(&mut app, win, "Preview sorting");
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("usenet-sorting-native.png"))
            .unwrap();
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and isolated storage"]
    fn real_desktop_plugin_catalog_preview_is_explicit_and_never_fetches_code() {
        use gpui::EntityInputHandler;
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let port = socket.local_addr().unwrap().port();
        let address = format!("http://127.0.0.1:{port}/fixture");
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let host = Host::Local(db.clone());
        let scope = nuvio_core::plugins::stored_plugin_state_key(1);
        let raw = r#"{"pluginsEnabled":false,"repositories":[],"scrapers":[],"opaque":{"keep":true}}"#;
        db.set_setting(&scope, raw).unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1100.), px(860.)), move |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Ok(host), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        update(&mut app, win, |v, cx| {
            v.app().native_settings.plugin_preview.policy.literal_fixture_port = Some(port);
            v.open_setting("Plugins", cx);
        });
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.installed_plugins.is_some()
        });
        assert_eq!(
            socket.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        press(&mut app, win, "Preview repository metadata");
        let prepare = |app: &mut HeadlessAppContext| {
            press(app, win, "Plugin repository URL");
            app.update_window(win.into(), |v, w, cx| {
                v.downcast::<Player>().ok().unwrap().update(cx, |v, cx| {
                    assert_eq!(v.app().fields.focus, Some(Field::PluginRepository));
                    v.replace_text_in_range(None, &address, w, cx);
                });
            })
            .unwrap();
            press(app, win, "Review repository URL");
            draw(app, win);
            assert!(POSITIONS.with_borrow(|seen| seen.contains_key("Fetch metadata")));
        };
        prepare(&mut app);
        assert_eq!(
            socket.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        press(&mut app, win, "Cancel preview");
        assert_eq!(
            socket.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        prepare(&mut app);
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("plugin-catalog-consent-native.png"))
            .unwrap();
        let server = std::thread::spawn(move || {
            let start = Instant::now();
            let (mut conn, _) = loop {
                match socket.accept() {
                    Ok(ok) => break ok,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            && start.elapsed() < Duration::from_secs(8) =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => panic!("Plugin fixture accept: {e}"),
                }
            };
            conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reader = BufReader::new(&conn);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "GET /fixture/manifest.json HTTP/1.1");
            loop {
                line.clear();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line.trim().is_empty() {
                    break;
                }
            }
            let body = r#"{"name":"Fixture catalog","version":"1.0","scrapers":[{"id":"demo","name":"Demo provider","version":"2.0","filename":"do-not-fetch.js","logo":"http://127.0.0.1:1/do-not-load.png"}]}"#;
            write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            socket
        });
        press(&mut app, win, "Fetch metadata");
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.plugin_preview.reviewed_for_test()
        });
        draw(&mut app, win);
        assert!(POSITIONS.with_borrow(|seen| seen.contains_key("Preview another URL")));
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("plugin-catalog-preview-native.png"))
            .unwrap();
        let socket = server.join().unwrap();
        assert_eq!(
            socket.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert_eq!(db.get_setting(&scope).unwrap().as_deref(), Some(raw));
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and isolated storage"]
    fn real_desktop_plugins_inventory_and_fallback_revoke() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("stored-plugin-ui");
        let data = rt()
            .block_on(Host::configured(&root, "", "").unwrap().select(1, ""))
            .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let repo = format!(
            "http://{}/manifest.json?secret=private-fixture",
            listener.local_addr().unwrap()
        );
        let installed = serde_json::json!({
            "pluginsEnabled":true, "groupStreamsByRepository":true,
            "repositories":[{"name":"Owner repository","manifestUrl":repo,"version":"1.0.0"}],
            "scrapers":[{"id":"owner_provider","repositoryUrl":repo,"name":"Owner provider","version":"1.0.0",
                "manifestEnabled":true,"enabled":true,"hasSettings":true,"supportedTypes":["movie","anime"],
                "code":"inert legacy fixture is never evaluated","futureDetail":{"keep":true}}],
            "futureField":{"keep":12}
        });
        let key = nuvio_core::plugins::stored_plugin_state_key(1);
        data.db.set_setting(&key, &installed.to_string()).unwrap();

        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1100.), px(860.)), move |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        press(&mut app, win, "Services");
        press(&mut app, win, "Integrations");
        wait(&mut app, win, |a| !a.loading);
        press(&mut app, win, "Plugins");
        wait(&mut app, win, |a| {
            !a.loading
                && a.native_settings
                    .installed_plugins
                    .as_ref()
                    .is_some_and(|p| p.repositories.len() == 1)
        });
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("plugins-inventory.png"))
            .unwrap();
        press(&mut app, win, "Turn off all fallback plugins");
        press(&mut app, win, "Cancel");
        assert!(data.installed_plugins().unwrap().fallback_enabled);
        press(&mut app, win, "Owner provider");
        press(&mut app, win, "Revoke permission");
        wait(&mut app, win, |a| {
            !a.loading
                && a.native_settings
                    .installed_plugins
                    .as_ref()
                    .is_some_and(|p| !p.repositories[0].providers[0].fallback_enabled)
        });
        let after: serde_json::Value =
            serde_json::from_str(&data.db.get_setting(&key).unwrap().unwrap()).unwrap();
        assert_eq!(after["scrapers"][0]["enabled"], false);
        assert_eq!(after["scrapers"][0]["code"], installed["scrapers"][0]["code"]);
        assert_eq!(
            after["scrapers"][0]["futureDetail"],
            installed["scrapers"][0]["futureDetail"]
        );
        assert_eq!(after["futureField"], installed["futureField"]);
        assert!(data.installed_plugins().unwrap().fallback_enabled);
        press(&mut app, win, "Turn off all fallback plugins");
        press(&mut app, win, "Revoke permission");
        wait(&mut app, win, |a| {
            !a.loading
                && a.native_settings
                    .installed_plugins
                    .as_ref()
                    .is_some_and(|p| !p.fallback_enabled)
        });
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("plugins-permissions-revoked.png"))
            .unwrap();
        press(&mut app, win, "Remove Owner repository…");
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("plugins-remove-confirmation.png"))
            .unwrap();
        press(&mut app, win, "Cancel");
        assert_eq!(data.installed_plugins().unwrap().repositories.len(), 1);
        press(&mut app, win, "Remove Owner repository…");
        press(&mut app, win, "Remove repository");
        wait(&mut app, win, |a| {
            !a.loading
                && a.native_settings
                    .installed_plugins
                    .as_ref()
                    .is_some_and(|plugins| plugins.repositories.is_empty())
        });
        let value: serde_json::Value =
            serde_json::from_str(&data.db.get_setting(&key).unwrap().unwrap()).unwrap();
        assert_eq!(value["repositories"], serde_json::json!([]));
        assert_eq!(value["scrapers"], serde_json::json!([]));
        assert_eq!(value["pluginsEnabled"], false);
        assert_eq!(value["futureField"], installed["futureField"]);
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_dutch_settings_search_routes() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("dutch-settings-ui");
        std::fs::create_dir_all(&root).unwrap();
        let locale = crate::locale::Locale::load(root.join("fixture-language"), "en".into())
            .save("nl")
            .unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| {
            crate::assets::load_fonts(cx);
            cx.set_global(locale);
        });
        let win = app
            .open_window(size(px(1100.), px(860.)), |w, cx| {
                cx.new(|cx| {
                    let mut player = Player::new(w, cx);
                    player.start_host(move || Host::configured(&root, "", ""), cx);
                    player
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        press(&mut app, win, "Diensten");
        assert!(update(&mut app, win, |v, _| v.app().native_settings.category
            == Category::Services));
        draw(&mut app, win);
        assert!(POSITIONS.with_borrow(|seen| seen.contains_key("Integraties")));
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("settings-dutch-services.png"))
            .unwrap();

        // The text enters through the native field and Enter opens the canonical route, not
        // a second ad-hoc translated page ID.
        press(&mut app, win, "Search settings");
        draw(&mut app, win);
        app.update_window(win.into(), |_, w, cx| {
            for key in ["g", "e", "a", "v", "a", "n", "c", "e", "e", "r", "d", "enter"] {
                w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        })
        .unwrap();
        wait(&mut app, win, |a| {
            matches!(&a.page,Page::Setting(s) if s=="Advanced") && !a.loading
        });
        assert_eq!(
            update(&mut app, win, |_, cx| labels::page(cx, "Advanced")),
            "Geavanceerd"
        );

        press(&mut app, win, "Systeem");
        press(&mut app, win, "Search settings");
        draw(&mut app, win);
        app.update_window(win.into(), |_, w, cx| {
            for key in ["g", "a", "m", "e", "p", "a", "d"] {
                w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        })
        .unwrap();
        assert_eq!(
            update(&mut app, win, |_, cx| labels::page(cx, "Gamepad")),
            "Controller Input"
        );
        press(&mut app, win, "Controller Input");
        wait(&mut app, win, |a| {
            matches!(&a.page,Page::Setting(s) if s=="Gamepad") && !a.loading
        });
        assert!(!update(&mut app, win, |v, _| v
            .app()
            .data
            .as_ref()
            .unwrap()
            .controller_enabled));
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("settings-dutch-english-fallback.png"))
            .unwrap();
    }
    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_discord_profile_consent_advanced_route() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("discord-profile-ui");
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1100.), px(860.)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        update(&mut app, win, |v, cx| v.open_setting("Advanced", cx));
        wait(&mut app, win, |a| {
            a.native_settings.discord_allowed == Some(false)
        });
        press(&mut app, win, "Discord Rich Presence");
        wait(&mut app, win, |a| a.native_settings.discord_allowed == Some(true));
        assert!(update(&mut app, win, |v, _| super::super::discord::allowed(
            v.app().data.as_ref().unwrap()
        )
        .unwrap()));
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("discord-advanced-opted-in.png"))
            .unwrap();
        press(&mut app, win, "Discord Rich Presence");
        wait(&mut app, win, |a| {
            a.native_settings.discord_allowed == Some(false)
        });
        assert!(!update(&mut app, win, |v, _| super::super::discord::allowed(
            v.app().data.as_ref().unwrap()
        )
        .unwrap()));
        // Merely opting in without decoded public playback never constructs the IPC worker.
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_stream_appearance_settings() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("stream-display-ui");
        let data = rt()
            .block_on(Host::configured(&root, "", "").unwrap().select(1, ""))
            .unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1100.), px(860.)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        press(&mut app, win, "Look");
        press(&mut app, win, "Layout");
        press(&mut app, win, "Streams");
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.stream_appearance.is_some()
        });
        press(&mut app, win, "File-size badges");
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.stream_appearance.is_some_and(|p| !p.sizes)
        });
        press(&mut app, win, "Badge position");
        wait(&mut app, win, |a| {
            !a.loading
                && a.native_settings
                    .stream_appearance
                    .is_some_and(|p| p.placement == StreamBadgePlacement::Top)
        });
        press(&mut app, win, "Addon logo");
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.stream_appearance.is_some_and(|p| p.logos)
        });
        let saved = data.stream_appearance().unwrap();
        assert!(!saved.sizes && saved.logos && saved.placement == StreamBadgePlacement::Top);
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("stream-appearance.png"))
            .unwrap();
        let meta = Arc::new(MetaDetails {
            kind: "movie".into(),
            id: "fixture:display".into(),
            name: "Stream display fixture".into(),
            ..Default::default()
        });
        let stream = StreamItem {
            name: Some("Synthetic 1080p source".into()),
            addon_name: "Fixture provider".into(),
            behavior_hints: nuvio_core::streams::StreamBehaviorHints {
                video_size: Some(1_610_612_736),
                ..Default::default()
            },
            badges: vec![nuvio_core::badges::StreamBadge {
                name: "1080p".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let open_streams = |v: &mut Player, _: &mut Context<Player>| {
            v.app().navigate(
                Page::Streams {
                    meta: meta.clone(),
                    video: meta.id.clone(),
                    rows: vec![stream.clone()],
                },
                true,
            );
        };
        update(&mut app, win, open_streams);
        draw(&mut app, win);
        let customized = app.capture_screenshot(win.into()).unwrap();
        customized
            .save(scratch.join("stream-results-customized.png"))
            .unwrap();
        update(&mut app, win, |v, cx| v.open_setting("Streams", cx));
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.stream_appearance.is_some()
        });
        press(&mut app, win, "Reset stream display");
        wait(&mut app, win, |a| {
            !a.loading
                && a.native_settings
                    .stream_appearance
                    .is_some_and(|p| p.sizes && !p.logos && p.placement == StreamBadgePlacement::Bottom)
        });
        let defaults = data.stream_appearance().unwrap();
        assert!(defaults.sizes && !defaults.logos && defaults.placement == StreamBadgePlacement::Bottom);
        update(&mut app, win, open_streams);
        draw(&mut app, win);
        let reset = app.capture_screenshot(win.into()).unwrap();
        assert!(
            customized.as_raw() != reset.as_raw(),
            "saved settings must change native stream rendering"
        );
        reset.save(scratch.join("stream-results-default.png")).unwrap();
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_tracking_shows_selected_offline_snapshot() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("tracking-cache-ui");
        let fixture = rt()
            .block_on(Host::configured(&root, "", "").unwrap().select(1, ""))
            .unwrap();
        let write = |key, value| {
            fixture
                .db
                .set_setting(&nuvio_storage::profile_setting_key(key, fixture.profile), value)
                .unwrap()
        };
        write(
            "trakt_settings",
            r#"{"watchProgressSource":"NUVIO_SYNC","librarySourceMode":"TRAKT"}"#,
        );
        write(
            "trakt_auth_state",
            r#"{"accessToken":"fake","refreshToken":"fake"}"#,
        );
        let tab = nuvio_trackers::trakt_library::watchlist_tab();
        let bucket = tab.key.clone();
        let payload = serde_json::json!({"listTabs":[tab],"entriesByList":{(bucket):[{
            "id": "tt1234567", "type": "movie", "name": "Private Trakt Fixture"
        }]}});
        write("trakt_library", &payload.to_string());

        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1100.), px(900.)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        // Tracking caches are not loaded by startup.
        assert!(update(&mut app, win, |v, _| v
            .app()
            .native_settings
            .offline_tracking
            .is_none()));
        update(&mut app, win, |v, cx| v.open_setting("Tracking", cx));
        wait(&mut app, win, |a| a.native_settings.offline_tracking.is_some());
        update(&mut app, win, |v, _| {
            let cache = v.app().native_settings.offline_tracking.as_ref().unwrap();
            assert!(cache.progress.is_none());
            assert_eq!(
                cache.library.as_ref().unwrap().rows[0].name,
                "Private Trakt Fixture"
            );
        });
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("tracking-cache.png"))
            .unwrap();
    }
    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and isolated storage"]
    fn real_desktop_local_profile_edit_restarts_and_does_not_mutate_sibling() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("local-profile-edit");
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let open = |app: &mut HeadlessAppContext| {
            let root = root.clone();
            let win = app
                .open_window(size(px(1100.), px(860.)), move |w, cx| {
                    cx.new(|cx| {
                        let mut view = Player::new(w, cx);
                        view.start_host(move || Host::configured(&root, "", ""), cx);
                        view
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.0);
            wait(app, win, |a| a.data.is_some() && !a.loading);
            win
        };
        let open_edit = |app: &mut HeadlessAppContext, win| {
            press(app, win, "Edit profile");
            wait(app, win, |a| matches!(a.page, Page::EditProfile(_)) && !a.loading);
        };
        let enter = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, keys: &[&'static str]| {
            app.update_window(win.into(), |_, w, cx| {
                for key in keys {
                    w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
                }
            })
            .unwrap();
            app.run_until_parked();
        };
        let win = open(&mut app);
        let data = update(&mut app, win, |v, cx| {
            assert_eq!(v.app().profile_name, "Local");
            v.section(Section::Settings, cx);
            v.app().data.clone().unwrap()
        });
        let sibling = crate::services::library::test_profile_data(data.db.clone(), 2).unwrap();
        let scoped_key = nuvio_storage::profile_setting_key("native_standalone_profile_identity", 2);
        sibling.db.set_setting(&scoped_key, "sibling-sentinel").unwrap();
        press(&mut app, win, "You");
        press(&mut app, win, "Account");
        open_edit(&mut app, win);
        press(&mut app, win, "#43A047");
        press(&mut app, win, "Cancel local profile");
        assert_eq!(data.local_profile_identity().unwrap().color_rgb(), None);
        open_edit(&mut app, win);
        press(&mut app, win, "#43A047");
        press(&mut app, win, "Local profile name");
        enter(&mut app, win, &["ctrl-a", "c", "i", "n", "e"]);
        assert_eq!(update(&mut app, win, |v, _| v.app().fields.name.clone()), "cine");
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("local-profile-edit-native.png"))
            .unwrap();
        enter(&mut app, win, &["enter"]);
        wait(&mut app, win, |a| {
            !a.loading && a.profile_name == "cine" && matches!(&a.page, Page::Setting(s) if s == "Account")
        });
        assert_eq!(data.local_profile_identity().unwrap().color_rgb(), Some(0x43a047));
        assert_eq!(
            sibling.db.get_setting(&scoped_key).unwrap().as_deref(),
            Some("sibling-sentinel")
        );
        assert!(
            sibling
                .save_local_profile_identity("cannot-write", "#43A047")
                .is_err()
        );
        let restarted = open(&mut app);
        assert!(update(&mut app, restarted, |v, _| {
            let a = v.app();
            a.profile_name == "cine" && a.local_profile_color == Some(0x43a047)
        }));
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and isolated storage"]
    fn real_desktop_arabic_settings_switches_split_geometry_and_focus_direction() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("arabic-settings-native");
        std::fs::create_dir_all(&root).unwrap();
        let preferences = root.join("language-fixture");
        let locale = crate::locale::Locale::load(preferences.clone(), "en-US".into());
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| {
            crate::assets::load_fonts(cx);
            cx.set_global(locale);
        });
        let win = app
            .open_window(size(px(1100.), px(860.)), move |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        draw(&mut app, win);
        POSITIONS.with_borrow(|seen| {
            assert!(seen["category:Look"].right() < seen["Search settings"].left());
        });

        super::super::language::ARABIC_BUTTON.set(None);
        update(&mut app, win, |v, cx| v.open_setting("App language", cx));
        draw(&mut app, win);
        let point = super::super::language::ARABIC_BUTTON
            .get()
            .expect("Arabic option was painted");
        assert!(point.0 > 0. && point.0 < 1100. && point.1 > 0. && point.1 < 860.);
        let position = gpui::point(px(point.0), px(point.1));
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(position, cx);
            w.draw(cx).clear(cx);
            w.dispatch_event(
                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                    button: gpui::MouseButton::Left,
                    position,
                    click_count: 1,
                    modifiers: Default::default(),
                    first_mouse: false,
                }),
                cx,
            );
            w.dispatch_event(
                gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                    button: gpui::MouseButton::Left,
                    position,
                    click_count: 1,
                    modifiers: Default::default(),
                }),
                cx,
            );
        })
        .unwrap();
        wait(&mut app, win, |a| {
            !a.loading && nuvio_storage::app_language::load(&preferences).as_deref() == Some("ar")
        });
        let look = update(&mut app, win, |v, cx| {
            assert!(crate::locale::is_rtl(cx));
            v.section(Section::Settings, cx);
            Category::Look.caption(cx)
        });
        assert_ne!(look, "Look");
        draw(&mut app, win);
        POSITIONS.with_borrow(|seen| {
            let category = seen["category:Look"];
            let search = seen["Search settings"];
            assert!(
                search.right() < category.left(),
                "Arabic Search field {search:?} should be left of the visible Look category {category:?}"
            );
            assert_ne!(
                seen[look], category,
                "the Arabic Appearance row and Look category share a caption but are distinct controls"
            );
        });
        press(&mut app, win, "category:Look");
        app.update_window(win.into(), |entity, w, cx| {
            entity.downcast::<Player>().ok().unwrap().update(cx, |v, cx| {
                v.app().native_settings.category_focus(cx)[1].focus(w, cx);
            });
            w.draw(cx).clear(cx);
            w.dispatch_keystroke(gpui::Keystroke::parse("left").unwrap(), cx);
        })
        .unwrap();
        assert!(
            app.update_window(win.into(), |entity, w, cx| {
                entity.downcast::<Player>().ok().unwrap().update(cx, |v, _| {
                    let a = v.app();
                    a.fields.focus == Some(Field::SettingsSearch)
                        && a.input_handles
                            .as_ref()
                            .and_then(|handles| handles.handle(Field::SettingsSearch))
                            .is_some_and(|handle| handle.is_focused(w))
                })
            })
            .unwrap()
        );

        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("arabic-settings-native.png"))
            .unwrap();
    }

    #[test]
    #[ignore = "real native Settings, guarded loopback artwork and Home; use verify-desktop.sh"]
    fn real_desktop_home_background_modes_change_visible_home_and_reopen_scoped() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            sync::atomic::{AtomicBool, Ordering},
        };
        let base = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = base.join("home-backdrop-modes");
        std::fs::create_dir_all(&root).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let background = format!("{origin}/backdrop.png");
        let body = format!(
            r#"{{"metas":[{{"id":"tt0000011","type":"movie","name":"Backdrop movie","background":"{background}","poster":"{background}"}}]}}"#
        );
        let mut png = Vec::new();
        let mut art = image::RgbaImage::from_pixel(320, 180, image::Rgba([90, 140, 214, 255]));
        for y in 0..180 {
            for x in 0..80 {
                art.put_pixel(x, y, image::Rgba([203, 125, 75, 255]));
            }
        }
        art.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let finished = Arc::new(AtomicBool::new(false));
        let stop = finished.clone();
        let worker = std::thread::spawn(move || {
            let since = Instant::now();
            while !stop.load(Ordering::Acquire) && since.elapsed() < Duration::from_secs(30) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or_default() == 0 {
                    continue;
                }
                let route = line.split_whitespace().nth(1).unwrap_or_default().to_owned();
                while {
                    line.clear();
                    reader.read_line(&mut line).unwrap_or_default() != 0 && !line.trim().is_empty()
                } {}
                let (status, kind, data): (&str, &str, &[u8]) = match route.as_str() {
                    "/backdrop.png" => ("200 OK", "image/png", &png),
                    "/catalog/movie/fixture.json" => ("200 OK", "application/json", body.as_bytes()),
                    _ => ("404 Not Found", "application/json", b"{}"),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = stream.write_all(data);
            }
        });
        let store = || Host::configured(&root, "", "").unwrap();
        let host = store();
        let Host::Local(db) = &host else {
            panic!("Expected an isolated local storage fixture")
        };
        let owning = rt().block_on(host.select(1, "")).unwrap();
        let sibling = crate::services::library::test_profile_data(db.clone(), 2).unwrap();
        let key = nuvio_storage::profile_setting_key("poster_card_style", 1);
        owning
            .db
            .set_setting(&key, r#"{"unknownFutureFlag":42}"#)
            .unwrap();
        let addon = nuvio_addons::parse_manifest(&format!("{origin}/manifest.json"),
            r#"{"id":"fixture.backdrop","name":"Backdrop fixture","version":"1.0.0","types":["movie"],"resources":["catalog"],"catalogs":[{"type":"movie","id":"fixture","name":"Backdrop"}]}"#).unwrap();
        owning.addons().install_inspected(addon, true).unwrap();

        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let open = |app: &mut HeadlessAppContext| {
            let root = root.clone();
            let win = app
                .open_window(size(px(1100.), px(860.)), move |w, cx| {
                    cx.new(|cx| {
                        let mut view = Player::new(w, cx);
                        view.start_host(move || Host::configured(&root, "", ""), cx);
                        view
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.);
            wait(app, win, |a| {
                !a.loading && a.home.complete && !a.home.slides.is_empty()
            });
            win
        };
        let win = open(&mut app);
        let shot = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, file: &str| {
            draw(app, win);
            let path = root.join(file);
            app.capture_screenshot(win.into()).unwrap().save(&path).unwrap();
            image::open(path).unwrap().to_rgb8()
        };
        let wait_on_art = |app: &mut HeadlessAppContext, win, variant| {
            let started = Instant::now();
            loop {
                draw(app, win);
                if update(app, win, |v, _| v.app().artwork.has_variant(&background, variant)) {
                    break;
                }
                app.run_until_parked();
                assert!(
                    started.elapsed() < Duration::from_secs(8),
                    "No guarded native artwork at edge {variant}"
                );
                std::thread::sleep(Duration::from_millis(8));
            }
        };
        let choose = |app: &mut HeadlessAppContext, id, mode| {
            update(app, win, |v, cx| v.open_setting("Home Layout", cx));
            wait(app, win, |a| !a.loading && a.native_settings.home.is_some());
            press(app, win, id);
            wait(app, win, |a| {
                !a.loading
                    && a.data
                        .as_ref()
                        .is_some_and(|d| d.poster.home_background_mode == mode)
            });
            update(app, win, |v, cx| v.back_screen(cx));
            wait(app, win, |a| {
                !a.loading && matches!(a.page, Page::Section(Section::Home))
            });
        };
        wait_on_art(&mut app, win, 1920);
        let normal = shot(&mut app, win, "home-backdrop-normal-native.png");
        choose(&mut app, "Dominant Color", "DominantColor");
        let dominant = shot(&mut app, win, "home-backdrop-dominant-native.png");
        let rgb = update(&mut app, win, |v, _| {
            super::super::home::hero_background_color(v.app())
        });
        assert_ne!(rgb, 0x0d0d0d);
        assert_ne!(normal.get_pixel(1080, 845), dominant.get_pixel(1080, 845));
        choose(&mut app, "Cinematic", "Cinematic");
        // Paint both native layers; the blur has its own existing guarded cache variant.
        let started = Instant::now();
        loop {
            draw(&mut app, win);
            let cinematic = shot(&mut app, win, "home-backdrop-cinematic-native.png");
            let blurred = update(&mut app, win, |v, _| {
                v.app().artwork.has_blurred_variant(&background, 384)
            });
            let changed = (800..850).step_by(4).any(|y| {
                (950..1090)
                    .step_by(4)
                    .any(|x| dominant.get_pixel(x, y) != cinematic.get_pixel(x, y))
            });
            if blurred && changed {
                break;
            }
            app.run_until_parked();
            assert!(
                started.elapsed() < Duration::from_secs(8),
                "Cinematic did not change the actual frame"
            );
            std::thread::sleep(Duration::from_millis(8));
        }
        let reloaded = open(&mut app);
        assert_eq!(
            update(&mut app, reloaded, |v, _| v
                .app()
                .data
                .as_ref()
                .unwrap()
                .poster
                .home_background_mode
                .clone()),
            "Cinematic"
        );
        assert_eq!(sibling.poster.home_background_mode, "Normal");
        let doc: serde_json::Value =
            serde_json::from_str(&owning.db.get_setting(&key).unwrap().unwrap()).unwrap();
        assert_eq!(doc["unknownFutureFlag"], 42);
        assert_eq!(doc["homeBackgroundMode"], "Cinematic");
        finished.store(true, Ordering::Release);
        worker.join().unwrap();
    }

    #[test]
    #[ignore = "real native Settings/picker, FFmpeg and libmpv; use tools/verify-desktop.sh"]
    fn real_desktop_preferred_captions_filter_embedded_picker_after_reopen() {
        nuvio_player::mpv_ffi::init_linux_locale();
        let root = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"))
            .join("preferred-captions-picker");
        std::fs::create_dir_all(&root).unwrap();
        let clip = root.join("three-captions.mkv");
        let srt = root.join("caption.srt");
        std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:10,000\nFixture dialogue\n").unwrap();
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=black:s=128x72:r=5:d=12"
                ])
                .arg("-i")
                .arg(&srt)
                .args([
                    "-map",
                    "0:v",
                    "-map",
                    "1:s",
                    "-map",
                    "1:s",
                    "-map",
                    "1:s",
                    "-c:v",
                    "mpeg4",
                    "-c:s",
                    "srt",
                    "-metadata:s:s:0",
                    "language=eng",
                    "-metadata:s:s:0",
                    "title=English fixture",
                    "-metadata:s:s:1",
                    "language=fra",
                    "-metadata:s:s:1",
                    "title=French fixture",
                    "-metadata:s:s:2",
                    "language=und",
                    "-metadata:s:s:2",
                    "title=Unknown fixture"
                ])
                .arg(&clip)
                .status()
                .unwrap()
                .success()
        );
        let load = || Host::configured(&root, "", "").unwrap();
        let host = load();
        let Host::Local(db) = &host else {
            panic!("Expected an isolated local storage fixture")
        };
        let data = rt().block_on(host.select(1, "")).unwrap();
        let sibling = crate::services::library::test_profile_data(db.clone(), 2).unwrap();
        data.set_native_playback(PlaybackSetting::Subtitle("en")).unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let open = |app: &mut HeadlessAppContext| {
            let root = root.clone();
            let win = app
                .open_window(size(px(1024.), px(576.)), move |w, cx| {
                    cx.new(|cx| {
                        let mut view = Player::new(w, cx);
                        view.start_host(move || Host::configured(&root, "", ""), cx);
                        view
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.);
            app.update_window(win.into(), |_, w, _| w.activate_window())
                .unwrap();
            wait(app, win, |a| a.data.is_some() && !a.loading);
            win
        };
        let settings = open(&mut app);
        update(&mut app, settings, |v, cx| v.open_setting("Subtitles", cx));
        wait(&mut app, settings, |a| {
            !a.loading && a.native_settings.playback.is_some()
        });
        let caption = update(&mut app, settings, |_, cx| {
            crate::locale::tr(
                cx,
                "settings_playback_subtitle_show_preferred_only",
                "Show Only Preferred Languages",
            )
            .to_owned()
        });
        press(&mut app, settings, &caption);
        wait(&mut app, settings, |a| {
            !a.loading
                && a.native_settings
                    .playback
                    .as_ref()
                    .is_some_and(|p| p.subtitle_show_preferred)
        });
        assert!(
            rt().block_on(load().select(1, ""))
                .unwrap()
                .native_playback_settings()
                .unwrap()
                .subtitle_show_preferred
        );
        assert!(
            !sibling
                .native_playback_settings()
                .unwrap()
                .subtitle_show_preferred
        );

        let player = open(&mut app);
        update(&mut app, player, |v, cx| v.open(clip.to_str().unwrap(), cx));
        let until = |app: &mut HeadlessAppContext, wanted: fn(&Player) -> bool| {
            let start = Instant::now();
            while !update(app, player, |v, _| wanted(v)) {
                app.run_until_parked();
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "Timed out waiting for real libmpv subtitle state"
                );
                std::thread::sleep(Duration::from_millis(8));
            }
        };
        until(&mut app, |v| {
            v.output.frame.is_some() && v.output.playback.subtitle_tracks.len() == 3
        });
        let show = |app: &mut HeadlessAppContext| {
            draw(app, player);
            app.update_window(player.into(), |_, w, cx| {
                w.dispatch_keystroke(gpui::Keystroke::parse("s").unwrap(), cx);
            })
            .unwrap();
        };
        let labels = |app: &mut HeadlessAppContext| {
            Player::subtitle_picker_bounds(true);
            draw(app, player);
            Player::subtitle_picker_bounds(false)
        };
        let tap = |app: &mut HeadlessAppContext, section: &str, label: &str| {
            let choices = labels(app);
            let mut matching = choices
                .iter()
                .filter(|((group, name), _)| group == section && name.contains(label));
            let (key, bounds) = matching
                .next()
                .unwrap_or_else(|| panic!("Missing {section}/{label}: {choices:?}"));
            assert!(matching.next().is_none(), "Ambiguous native control {key:?}");
            let p = bounds.center();
            app.update_window(player.into(), |_, w, cx| {
                w.simulate_mouse_move(p, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        button: gpui::MouseButton::Left,
                        position: p,
                        modifiers: Default::default(),
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        button: gpui::MouseButton::Left,
                        position: p,
                        modifiers: Default::default(),
                        click_count: 1,
                    }),
                    cx,
                );
            })
            .unwrap();
        };
        show(&mut app);
        let keys = labels(&mut app);
        let language = |name| ("Languages".to_owned(), name);
        assert!(keys.contains_key(&language("Off".to_owned())));
        assert!(keys.contains_key(&language("English".to_owned())));
        assert!(keys.contains_key(&language("Unknown".to_owned())));
        assert!(
            !keys
                .keys()
                .any(|(section, name)| section == "Languages" && (name == "French" || name == "fr"))
        );
        app.capture_screenshot(player.into())
            .unwrap()
            .save(root.join("preferred-captions-picker-native.png"))
            .unwrap();
        tap(&mut app, "Languages", "Unknown");
        tap(&mut app, "Subtitles", "Unknown fixture");
        until(&mut app, |v| {
            v.output
                .playback
                .subtitle_tracks
                .iter()
                .any(|r| r.selected && r.label.contains("Unknown fixture"))
        });
        show(&mut app);
        tap(&mut app, "Languages", "Off");
        until(&mut app, |v| {
            v.output.playback.subtitle_tracks.iter().all(|r| !r.selected)
        });
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and isolated storage"]
    fn real_desktop_home_hero_picker_changes_and_clears_actual_home_sources() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            sync::atomic::{AtomicBool, Ordering},
        };
        let base = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let finished = Arc::new(AtomicBool::new(false));
        let stopped = finished.clone();
        let server = std::thread::spawn(move || {
            let at = Instant::now();
            while !stopped.load(Ordering::Acquire) && at.elapsed() < Duration::from_secs(30) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or_default() == 0 {
                    continue;
                }
                let route = line.split_whitespace().nth(1).unwrap_or_default().to_owned();
                while {
                    line.clear();
                    reader.read_line(&mut line).unwrap_or_default() != 0 && !line.trim().is_empty()
                } {}
                let (status, body) = match route.as_str() {
                    "/catalog/movie/first.json" => (
                        "200 OK",
                        r#"{"metas":[{"id":"tt0000011","type":"movie","name":"First fixture movie"}]}"#,
                    ),
                    "/catalog/movie/second.json" => (
                        "200 OK",
                        r#"{"metas":[{"id":"tt0000022","type":"movie","name":"Second fixture movie"}]}"#,
                    ),
                    "/catalog/movie/third.json" => (
                        "200 OK",
                        r#"{"metas":[{"id":"tt0000033","type":"movie","name":"Third fixture movie"}]}"#,
                    ),
                    _ => ("404 Not Found", "{}"),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let open = |app: &mut HeadlessAppContext, host: &Host, width, height| {
            let host = host.clone();
            let win = app
                .open_window(size(px(width), px(height)), move |w, cx| {
                    cx.new(|cx| {
                        let mut v = Player::new(w, cx);
                        v.start_host(move || Ok(host), cx);
                        v
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.);
            wait(app, win, |a| !a.loading && a.home.complete);
            win
        };
        let current = |app: &mut HeadlessAppContext, win: WindowHandle<Player>| {
            update(app, win, |v, _| {
                v.app()
                    .home
                    .slides
                    .iter()
                    .map(|m| m.id.clone())
                    .collect::<std::collections::BTreeSet<_>>()
            })
        };
        let expected = |ids: &[&str]| {
            ids.iter()
                .map(|id| (*id).into())
                .collect::<std::collections::BTreeSet<String>>()
        };
        let current_shelves = |app: &mut HeadlessAppContext, win: WindowHandle<Player>| {
            update(app, win, |v, _| {
                v.app()
                    .rails
                    .iter()
                    .map(|r| r.catalog.entry.id.clone())
                    .collect::<Vec<_>>()
            })
        };
        let picker = |app: &mut HeadlessAppContext, win: WindowHandle<Player>| {
            update(app, win, |v, cx| v.open_setting("Home Layout", cx));
            wait(app, win, |a| !a.loading && a.native_settings.home.is_some());
        };
        // Match the reference gesture: scroll down in the Settings content pane
        // before capturing the collapsed/expanded states. Never assign scroll
        // offsets, transfer pixels, or change live layout for the fixture.
        let wheel = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, delta: Pixels| {
            draw(app, win);
            app.update_window(win.into(), |_, w, cx| {
                let viewport = w.viewport_size();
                let pointer = point(viewport.width - px(120.), viewport.height - px(60.));
                w.simulate_mouse_move(pointer, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                        position: pointer,
                        delta: gpui::ScrollDelta::Pixels(point(px(0.), delta)),
                        modifiers: Default::default(),
                        source: gpui::ScrollSource::Pointer,
                        touch_phase: gpui::TouchPhase::Moved,
                    }),
                    cx,
                );
                w.simulate_mouse_move(point(viewport.width - px(8.), px(30.)), cx);
            })
            .unwrap();
            app.run_until_parked();
            draw(app, win);
        };
        let reveal = |app: &mut HeadlessAppContext, win, viewport, expanded| {
            wheel(app, win, px(-850.));
            // GPUI and Compose have a different count/height of neighboring
            // sections. Use ordinary wheel input to inspect the same content
            // at the same useful viewport band instead of assuming their
            // absolute scroll positions are comparable.
            let expected = match (viewport, expanded) {
                ("wide", false) => 640.,
                ("wide", true) => 512.,
                ("narrow", false) => 491.,
                ("narrow", true) => 262.,
                _ => unreachable!(),
            };
            for _ in 0..3 {
                let row_top = POSITIONS.with_borrow(|seen| seen["hero-source-expander"].top());
                let delta = px(expected) - row_top;
                if delta >= px(-1.) && delta <= px(1.) {
                    break;
                }
                wheel(app, win, delta);
            }
            let actual_top = POSITIONS.with_borrow(|seen| seen["hero-source-expander"].top());
            eprintln!("{viewport} expanded={expanded}: actual expander top {actual_top:?}");
        };
        let save = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, file: &str| {
            app.update_window(win.into(), |_, w, cx| {
                let viewport = w.viewport_size();
                w.simulate_mouse_move(point(viewport.width - px(8.), px(30.)), cx);
            })
            .unwrap();
            draw(app, win);
            app.capture_screenshot(win.into())
                .unwrap()
                .save(base.join(file))
                .unwrap();
        };

        for (viewport, width, height) in [("wide", 1100., 860.), ("narrow", 1024., 576.)] {
            let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
            let host = Host::Local(db.clone());
            let data = rt().block_on(host.select(1, "")).unwrap();
            let sibling = crate::services::library::test_profile_data(db, 2).unwrap();
            let manifest = nuvio_addons::parse_manifest(&format!("{origin}/manifest.json"),
                r#"{"id":"fixture.hero","name":"Hero fixture","version":"1.0.0","types":["movie"],"resources":["catalog"],"catalogs":[{"type":"movie","id":"first","name":"First catalog"},{"type":"movie","id":"second","name":"Second catalog"},{"type":"movie","id":"third","name":"Third catalog"}]}"#).unwrap();
            data.addons().install_inspected(manifest, true).unwrap();
            data.db.set_setting("home_catalog_settings",
                r#"{"items":[{"key":"fixture.hero:movie:first","enabled":false,"heroSourceEnabled":true,"order":0}]}"#).unwrap();
            let win = open(&mut app, &host, width, height);
            assert_eq!(current(&mut app, win), expected(&["tt0000011", "tt0000022"]));
            assert_eq!(current_shelves(&mut app, win), ["second", "third"]);
            let selected = |expected: &[&str]| {
                assert_eq!(
                    data.native_home_hero_sources(&data.catalogs().unwrap()).unwrap(),
                    expected
                        .iter()
                        .map(|id| format!("fixture.hero:movie:{id}"))
                        .collect::<Vec<_>>(),
                );
            };
            let capture = |app: &mut HeadlessAppContext, phase| {
                save(app, win, &format!("hero-sources-{viewport}-{phase}-native.png"));
            };
            let set = |app: &mut HeadlessAppContext, id, count| {
                press(app, win, id);
                wait(app, win, |a| {
                    !a.loading
                        && a.native_settings
                            .home
                            .as_ref()
                            .is_some_and(|p| p.3.len() == count)
                });
            };
            picker(&mut app, win);
            reveal(&mut app, win, viewport, false);
            selected(&["first", "second"]);
            capture(&mut app, "collapsed");

            press(&mut app, win, "hero-source-expander");
            reveal(&mut app, win, viewport, true);
            press(&mut app, win, "hero-source:fixture.hero:movie:third");
            selected(&["first", "second"]);
            capture(&mut app, "capped");

            set(&mut app, "hero-source:fixture.hero:movie:first", 1);
            set(&mut app, "hero-source:fixture.hero:movie:third", 2);
            selected(&["second", "third"]);
            capture(&mut app, "replaced");

            set(&mut app, "hero-source:fixture.hero:movie:second", 1);
            set(&mut app, "hero-source:fixture.hero:movie:third", 0);
            selected(&[]);
            capture(&mut app, "cleared");

            // Check the perturbed native content and reload separately from
            // Settings photography, then restore the replacement for Home.
            update(&mut app, win, |v, cx| v.back_screen(cx));
            wait(&mut app, win, |a| {
                !a.loading && a.home.complete && matches!(a.page, Page::Section(Section::Home))
            });
            assert!(current(&mut app, win).is_empty());
            assert_eq!(current_shelves(&mut app, win), ["second", "third"]);
            assert!(sibling.native_home_settings().unwrap().items.is_empty());
            let reopened = open(&mut app, &host, width, height);
            assert!(current(&mut app, reopened).is_empty());
            picker(&mut app, reopened);
            reveal(&mut app, reopened, viewport, false);
            press(&mut app, reopened, "hero-source-expander");
            reveal(&mut app, reopened, viewport, true);
            for (id, count) in [
                ("hero-source:fixture.hero:movie:second", 1),
                ("hero-source:fixture.hero:movie:third", 2),
            ] {
                press(&mut app, reopened, id);
                wait(&mut app, reopened, |a| {
                    !a.loading
                        && a.native_settings
                            .home
                            .as_ref()
                            .is_some_and(|p| p.3.len() == count)
                });
            }
            selected(&["second", "third"]);
            update(&mut app, reopened, |v, cx| v.back_screen(cx));
            wait(&mut app, reopened, |a| {
                !a.loading && a.home.complete && matches!(a.page, Page::Section(Section::Home))
            });
            assert_eq!(current(&mut app, reopened), expected(&["tt0000022", "tt0000033"]));
            assert_eq!(current_shelves(&mut app, reopened), ["second", "third"]);
            save(
                &mut app,
                reopened,
                &format!("hero-sources-{viewport}-selected-home-native.png"),
            );
        }
        finished.store(true, Ordering::Release);
        server.join().unwrap();
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_settings_category_navigation() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("settings-navigation-local");
        std::fs::create_dir_all(&root).unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let open = |app: &mut HeadlessAppContext, width, height| {
            let root = root.clone();
            let win = app
                .open_window(size(px(width), px(height)), move |w, cx| {
                    cx.new(|cx| {
                        let mut view = Player::new(w, cx);
                        view.start_host(move || Host::configured(&root, "", ""), cx);
                        view
                    })
                })
                .unwrap();
            app.simulate_window_scale_factor_change(win.into(), 1.0);
            wait(app, win, |a| a.data.is_some() && !a.loading);
            update(app, win, |v, cx| v.section(Section::Settings, cx));
            win
        };
        let wide = open(&mut app, 1100., 860.);
        let key = |app: &mut HeadlessAppContext, win: WindowHandle<Player>, key: &'static str| {
            draw(app, win);
            app.update_window(win.into(), |_, w, cx| {
                w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            })
            .unwrap();
            app.run_until_parked();
        };
        press(&mut app, wide, "Look");
        key(&mut app, wide, "up");
        key(&mut app, wide, "up");
        draw(&mut app, wide);
        assert!(
            app.update_window(wide.into(), |entity, w, cx| {
                entity.downcast::<Player>().ok().unwrap().update(cx, |v, cx| {
                    v.app().native_settings.category_focus(cx)[0].is_focused(w)
                        && v.app().native_settings.category == Category::Look
                })
            })
            .unwrap(),
            "category arrows should move focus, stop at the edge, and not apply selection"
        );
        key(&mut app, wide, "down");
        key(&mut app, wide, "down");
        key(&mut app, wide, "enter");
        assert!(update(&mut app, wide, |v, _| v.app().native_settings.category
            == Category::Watch));
        key(&mut app, wide, "right");
        assert!(update(&mut app, wide, |v, _| v.app().fields.focus
            == Some(Field::SettingsSearch)));
        press(&mut app, wide, "Watch");
        app.update_window(wide.into(), |entity, w, cx| {
            entity.downcast::<Player>().ok().unwrap().update(cx, |v, cx| {
                v.focus.clone().focus(w, cx);
                w.simulate_mouse_move(point(px(1060.), px(840.)), cx);
            });
        })
        .unwrap();
        draw(&mut app, wide);
        app.capture_screenshot(wide.into())
            .unwrap()
            .save(scratch.join("settings-watch-native.png"))
            .unwrap();
        press(&mut app, wide, "Playback");
        wait(&mut app, wide, |a| {
            matches!(&a.page,Page::Setting(s) if s=="Playback") && !a.loading
        });
        key(&mut app, wide, "escape");
        assert!(update(&mut app, wide, |v, _| matches!(
            v.app().page,
            Page::Section(Section::Settings)
        ) && v
            .app()
            .native_settings
            .category
            == Category::Watch));
        press(&mut app, wide, "System");
        assert!(update(&mut app, wide, |v, _| v.app().native_settings.category
            == Category::System));

        let narrow = open(&mut app, 1024., 576.);
        draw(&mut app, narrow);
        assert!(POSITIONS.with_borrow(|seen| !seen.contains_key("Look")
            && !seen.contains_key("Watch")
            && seen["Account"].top() < seen["Appearance"].top()
            && seen["Appearance"].top() < seen["Layout"].top()));
        app.capture_screenshot(narrow.into())
            .unwrap()
            .save(scratch.join("settings-root-narrow-native.png"))
            .unwrap();
        press(&mut app, narrow, "Appearance");
        wait(
            &mut app,
            narrow,
            |a| matches!(&a.page,Page::Setting(s) if s=="Appearance"),
        );
        key(&mut app, narrow, "escape");
        assert!(update(&mut app, narrow, |v, _| matches!(
            v.app().page,
            Page::Section(Section::Settings)
        )));
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts"]
    fn real_desktop_settings_persist_native_actions() {
        let scratch = PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = scratch.join("settings-fixture");
        std::fs::create_dir_all(&root).unwrap();
        let data = rt()
            .block_on(Host::configured(&root, "", "").unwrap().select(1, ""))
            .unwrap();
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let wide_root = root.clone();
        let win = app
            .open_window(size(px(1100.), px(860.)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&wide_root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(point(px(1060.), px(840.)), cx)
        })
        .unwrap();
        // Installing locally through the actual repository does not contact the synthetic URL.
        let manifest=nuvio_addons::parse_manifest("https://fixture.invalid/manifest.json",
              r#"{"id":"test.setting","name":"Settings fixture","version":"1.0.0","resources":["catalog"],"types":["movie"],"catalogs":[{"type":"movie","id":"one","name":"Fixture catalog"}]}"#)
            .unwrap();
        data.addons().install_inspected(manifest, true).unwrap();
        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        draw(&mut app, win);
        let first = POSITIONS.with_borrow(|seen| seen["You"]);
        // Source-derived viewport anchors, not a screenshot comparison: 68 px app rail,
        // Release divider y=180, then 1 px divider + 10 px gap + 2 px row inset.
        assert!((f32::from(first.left()) - 80.).abs() <= 2.);
        assert!((f32::from(first.top()) - 193.).abs() <= 2.);
        assert!((f32::from(first.size.height) - 56.).abs() <= 2.);
        let img = app.capture_screenshot(win.into()).unwrap();
        assert_eq!(img.dimensions(), (1100, 860));
        img.save(scratch.join("settings-root-full.png")).unwrap();
        press(&mut app, win, "Watch");
        press(&mut app, win, "Playback");
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.playback.is_some()
        });
        draw(&mut app, win);
        let titles = update(&mut app, win, |_, cx| {
            [
                "Player",
                "Stream selection",
                "Up Next",
                "Skip segments",
                "Player interface",
                "Audio",
                "Subtitles",
                "Video",
                "P2P streaming",
            ]
            .map(|route| labels::page(cx, route))
        });
        POSITIONS.with_borrow(|seen| {
            assert!(
                titles
                    .windows(2)
                    .all(|pair| seen[pair[0]].top() < seen[pair[1]].top())
            );
            assert!(!seen.contains_key("Use installed external players"));
        });
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("settings-playback-root-native.png"))
            .unwrap();
        press(&mut app, win, "Video");
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.playback.is_some()
        });
        press(&mut app, win, "Decoder Priority");
        press(&mut app, win, "Software only");
        wait(&mut app, win, |a| {
            a.native_settings
                .playback
                .as_ref()
                .is_some_and(|p| p.decoder_priority == DecoderPriority::Software)
        });
        assert_eq!(
            data.native_playback_settings().unwrap().decoder_priority,
            DecoderPriority::Software
        );
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("settings-playback.png"))
            .unwrap();
        let back_at = |app: &mut HeadlessAppContext| {
            draw(app, win);
            POSITIONS.with_borrow(|seen| seen["Back"])
        };
        let video_back = back_at(&mut app);
        assert_eq!(video_back.size.width, px(36.));
        assert_eq!(video_back.size.height, px(36.));
        press(&mut app, win, "Back");
        wait(
            &mut app,
            win,
            |a| matches!(&a.page, Page::Setting(s) if s == "Playback"),
        );
        press(&mut app, win, "Audio");
        wait(&mut app, win, |a| {
            matches!(&a.page, Page::Setting(s) if s == "Audio") && !a.loading
        });
        let audio_back = back_at(&mut app);
        assert_eq!(
            audio_back, video_back,
            "child routes use the same Back control geometry"
        );
        press(&mut app, win, "Back");
        wait(
            &mut app,
            win,
            |a| matches!(&a.page, Page::Setting(s) if s == "Playback"),
        );
        press(&mut app, win, "Back");
        wait(&mut app, win, |a| {
            matches!(a.page, Page::Section(Section::Settings))
        });
        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        press(&mut app, win, "Look");
        press(&mut app, win, "Layout");
        press(&mut app, win, "Home Layout");
        wait(&mut app, win, |a| !a.loading && a.native_settings.home.is_some());
        press(&mut app, win, "Fixture catalog");
        wait(&mut app, win, |a| {
            a.native_settings
                .home
                .as_ref()
                .is_some_and(|(x, _, _, _)| x.items.iter().any(|p| !p.enabled))
        });
        assert!(data.home_catalogs(data.catalogs().unwrap()).unwrap().is_empty());
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("settings-home.png"))
            .unwrap();
        press(&mut app, win, "Edit catalog display name");
        draw(&mut app, win);
        app.update_window(win.into(), |_, w, cx| {
            for key in ["f", "i", "l", "m", "enter"] {
                w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        })
        .unwrap();
        wait(&mut app, win, |a| {
            !a.loading && a.native_settings.home_display_editor.is_none()
        });
        assert!(
            data.native_home_settings()
                .unwrap()
                .items
                .iter()
                .any(|row| row.key == "test.setting:movie:one" && row.custom_title == "film" && !row.enabled)
        );

        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        press(&mut app, win, "Search settings");
        draw(&mut app, win);
        app.update_window(win.into(), |_, w, cx| {
            for key in ["a", "u", "d", "i", "o", "enter"] {
                w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        })
        .unwrap();
        wait(&mut app, win, |a| {
            matches!(&a.page,Page::Setting(s) if s=="Audio") && !a.loading
        });
        assert_eq!(
            update(&mut app, win, |v, _| v
                .app()
                .fields
                .get(Field::SettingsSearch)
                .to_owned()),
            "audio"
        );
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("settings-audio.png"))
            .unwrap();
        update(&mut app, win, |v, cx| v.open_setting("Layout", cx));
        press(&mut app, win, "Detail Page");
        wait(
            &mut app,
            win,
            |a| matches!(&a.page,Page::Setting(s) if s=="Detail Page"),
        );
        press(&mut app, win, "Overall ratings");
        wait(&mut app, win, |a| {
            !a.loading
                && a.data
                    .as_ref()
                    .is_some_and(|d| !d.meta_screen.show_overall_ratings)
        });
        let stored = data
            .db
            .get_setting(&nuvio_storage::profile_setting_key(
                nuvio_core::meta_screen::STORAGE_KEY,
                data.profile,
            ))
            .unwrap();
        assert!(!nuvio_core::meta_screen::MetaScreenSettings::decode(stored.as_deref()).show_overall_ratings);
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("native-detail-preferences.png"))
            .unwrap();
        update(&mut app, win, |v, cx| v.open_setting("About", cx));
        press(&mut app, win, "Licenses & attributions");
        wait(
            &mut app,
            win,
            |a| matches!(&a.page,Page::Setting(s) if s=="Licenses & attributions"),
        );
        draw(&mut app, win);
        app.capture_screenshot(win.into())
            .unwrap()
            .save(scratch.join("native-attributions.png"))
            .unwrap();
        update(&mut app, win, |v, cx| v.back_screen(cx));
        wait(
            &mut app,
            win,
            |a| matches!(&a.page,Page::Setting(s) if s=="About"),
        );
        update(&mut app, win, |v, cx| v.open_setting("Appearance", cx));
        press(&mut app, win, "Ocean theme");
        wait(&mut app, win, |a| {
            a.data
                .as_ref()
                .is_some_and(|d| d.theme.selected == nuvio_core::theme::AppTheme::Ocean)
        });
        assert_eq!(
            service::ThemeProfile::load(&data.db, data.profile)
                .unwrap()
                .selected,
            nuvio_core::theme::AppTheme::Ocean
        );
        press(&mut app, win, "Custom theme");
        wait(
            &mut app,
            win,
            |a| matches!(&a.page,Page::Setting(page) if page=="Custom color"),
        );
        press(&mut app, win, "Hex color");
        draw(&mut app, win);
        app.update_window(win.into(), |_, w, cx| {
            for key in ["ctrl-a", "1", "2", "3", "a", "b", "c", "enter"] {
                w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        })
        .unwrap();
        wait(&mut app, win, |a| {
            a.data
                .as_ref()
                .is_some_and(|d| d.theme.selected == nuvio_core::theme::AppTheme::Custom)
        });
        assert_eq!(
            service::ThemeProfile::load(&data.db, data.profile)
                .unwrap()
                .custom_color(),
            0x123abc
        );
        // Keep the compact capture in the same default palette as the packaged reference.
        data.set_native_theme(nuvio_core::theme::AppTheme::White).unwrap();
        let win = app
            .open_window(size(px(1024.), px(576.)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |a| !a.loading && a.data.is_some());
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(point(px(990.), px(551.)), cx)
        })
        .unwrap();
        update(&mut app, win, |v, cx| v.section(Section::Settings, cx));
        draw(&mut app, win);
        let (account, appearance) = POSITIONS.with_borrow(|seen| (seen["Account"], seen["Appearance"]));
        assert_eq!(
            account.left(),
            appearance.left(),
            "Compact Settings stacks categories in one full-width list"
        );
        assert!(
            appearance.top() > account.top(),
            "Appearance occurs after Account in compact form"
        );
        let shot = app.capture_screenshot(win.into()).unwrap();
        assert_eq!(shot.dimensions(), (1024, 576));
        shot.save(scratch.join("settings-compact.png")).unwrap();
    }
}
