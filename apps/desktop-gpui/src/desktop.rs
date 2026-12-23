//! Full-application entry point and navigation. The same Player entity owns the mpv HUD,
//! including its PiP window, so switching views never starts a second decoder.
mod account;
mod account_sync;
mod account_view;
mod addons;
mod art;
mod ash;
mod auth;
mod auth_interaction;
mod auth_semantics;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod auth_semantics_checks;
mod backdrop;
mod calendar;
pub(crate) mod caption_sync;
mod catalog;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod catalog_fixture;
mod comments;
mod continue_watching;
mod controller;
mod controller_sounds;
use spatial::{Reach, field_name, modal};
mod detail_trailer;
mod details;
mod dialog;
mod discord;
mod drag_scroll;
mod dropdown;
mod edit;
mod external_player;
mod fling;
mod focus;
mod hero_fade;
mod hero_placeholder;
mod home;
mod home_index;
mod home_scroll;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod home_scroll_checks;
mod home_scroll_router;
mod jelly;
mod library;
mod library_lists;
mod links;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod localized_stream_details_fixture;
mod media_servers;
mod motion;
mod navigation;
mod next_episode;
mod parts;
mod party;
pub(crate) use playback_navigation::Prompts;

impl Desktop {
    /// Something was asked for, and what comes of it may be a video.
    pub(crate) fn opens_something(&self) -> bool {
        self.loading || self.auto_stream.is_some()
    }
}

pub(crate) fn loading_indicator(color: gpui::Rgba, id: &'static str, size: f32) -> gpui::Div {
    toast::indicator_in(color, id, size, Duration::ZERO)
}
pub(crate) fn palette_of(a: &Desktop) -> &nuvio_core::theme::ThemePalette {
    shell::colors(a)
}
/// The theme's accent, the stronger one under the pointer, and the colour of text on them.
pub(crate) fn accent_colors(a: &Desktop) -> (u32, u32, u32) {
    let colors = shell::colors(a);
    (
        colors.secondary.to_rgb_u32(),
        colors.secondary_variant.to_rgb_u32(),
        colors.on_secondary.to_rgb_u32(),
    )
}
mod people;
pub(crate) mod playback_navigation;
pub(crate) mod playback_subtitles;
mod player_details;
mod player_drawers;
mod poster_actions;
mod poster_card;
mod poster_grid;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
use player_drawers::drawer_source;
mod player_badges;
mod player_overlays;
mod poster_preview;
mod poster_shelf;
mod profile_editor;
mod profile_picker;
mod profile_switcher;
mod rating_sheet;
mod ratings;
mod resume_launch;
mod scrollbar;
mod series;
mod settings;
mod shell;
mod shuffle;
mod skip_segments;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod smoke;
mod smooth_scroll;
mod source_policy;
mod spatial;
mod startup;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod startup_fixture;
mod state_card;
mod streams;
mod stretch;
mod submit_segment;
mod text_field;
mod toast;
mod tooltip;
mod topbar;
mod trailer;
mod usenet;
mod view;
mod zoom_menu;
use crate::{
    Player,
    services::{self, Data, Host, Rail},
};
pub(crate) use account_sync::settle_accounts;
use futures::FutureExt;
use gpui::{Context, KeyDownEvent, Window, prelude::*};
use nuvio_core::{
    addons::ManagedAddon,
    library::LibraryItem,
    meta::{MetaDetails, MetaPreview},
    streams::StreamItem,
};
use nuvio_sync::{Accounts, ProfileState};
use nuvio_trackers::WatchProgressPlaybackSession;
use std::{
    future::Future,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
pub use view::render;
pub type Result<T> = services::Result<T>;
type ProgressBarrier = futures::future::Shared<futures::future::BoxFuture<'static, ()>>;
fn rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("native application runtime")
    })
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Home,
    Search,
    Library,
    Addons,
    Settings,
}
impl Section {
    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Search => "Search",
            Self::Library => "Library",
            Self::Addons => "Addons",
            Self::Settings => "Settings",
        }
    }
    fn caption(self, cx: &gpui::App) -> &'static str {
        let key = match self {
            Self::Home => "compose_nav_home",
            Self::Search => "compose_nav_search",
            Self::Library => "compose_nav_library",
            Self::Settings => "compose_nav_settings",
            Self::Addons => "addon_title",
        };
        crate::locale::tr(cx, key, self.label())
    }
}
#[derive(Clone)]
enum Page {
    People(Arc<people::BrowsePage>),
    MetadataPreferences,
    Calendar,
    Starting,
    Party,
    LibraryExtras(library::Screen),
    Auth,
    Profiles(ProfileState),
    Section(Section),
    Opening(Arc<details::open::Opening>),
    Details(Arc<MetaDetails>),
    Streams {
        meta: Arc<MetaDetails>,
        video: String,
        rows: Vec<StreamItem>,
    },
    Catalog(Arc<Rail>),
    Setting(String),
    EditProfile(nuvio_sync::ProfileDraft),
    TrackingConsent(Arc<nuvio_core::addons::AddonManifest>, bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    ServerAddress,
    ServerUsername,
    ServerPassword,
    UsenetValue,
    UsenetSecret,
    SettingText,
    SettingSecret,
    SettingsSearch,
    HomeDisplayName,
    CloudLibrarySearch,
    PluginRepository,
    /// A place in the form that is open: what stands there is up to the form.
    Form(u8),
    ThemeColor,
    PartyCode,
    PartyMessage,
    PlaybackPartyMessage,
    SegmentStart,
    SegmentEnd,
    Email,
    Password,
    Pin,
    Search,
    Addon,
    Name,
    ProfileAvatar,
    MetadataKey,
}
/// How many fields a form can have.
const FORM: usize = 29;
#[derive(Default)]
struct Fields {
    auth_edit_epoch: auth_interaction::EditEpoch,
    pending_focus: std::rc::Rc<std::cell::Cell<bool>>,
    server_address: String,
    server_username: String,
    server_password: String,
    usenet_value: String,
    setting_value: String,
    theme_color: String,
    settings_search: String,
    home_display_name: String,
    cloud_library_search: String,
    plugin_repository: String,
    form: [String; FORM],
    party_code: String,
    party_message: String,
    playback_party_message: String,
    segment_start: String,
    segment_end: String,
    reversed: bool,
    layout: std::rc::Rc<std::cell::RefCell<Option<text_field::Layout>>>,
    selection: std::ops::Range<usize>,
    marked: Option<std::ops::Range<usize>>,
    focus: Option<Field>,
    email: String,
    password: String,
    pin: String,
    search: String,
    addon: String,
    name: String,
    profile_avatar: String,
    metadata_key: String,
}
impl Fields {
    fn blur_cloud_library_search(&mut self) {
        if self.focus == Some(Field::CloudLibrarySearch) {
            self.focus = None;
            self.pending_focus.set(false);
            self.marked = None;
        }
    }

    fn get(&self, f: Field) -> &str {
        match f {
            Field::UsenetValue | Field::UsenetSecret => &self.usenet_value,
            Field::SettingText | Field::SettingSecret => &self.setting_value,
            Field::ServerAddress => &self.server_address,
            Field::ServerUsername => &self.server_username,
            Field::ServerPassword => &self.server_password,
            Field::Email => &self.email,
            Field::Password => &self.password,
            Field::Pin => &self.pin,
            Field::Search => &self.search,
            Field::Addon => &self.addon,
            Field::Name => &self.name,
            Field::ProfileAvatar => &self.profile_avatar,
            Field::MetadataKey => &self.metadata_key,
            Field::ThemeColor => &self.theme_color,
            Field::PartyCode => &self.party_code,
            Field::SettingsSearch => &self.settings_search,
            Field::HomeDisplayName => &self.home_display_name,
            Field::CloudLibrarySearch => &self.cloud_library_search,
            Field::PluginRepository => &self.plugin_repository,
            Field::Form(place) => &self.form[place as usize],
            Field::PartyMessage => &self.party_message,
            Field::PlaybackPartyMessage => &self.playback_party_message,
            Field::SegmentStart => &self.segment_start,
            Field::SegmentEnd => &self.segment_end,
        }
    }
    fn get_mut(&mut self, f: Field) -> &mut String {
        match f {
            Field::UsenetValue | Field::UsenetSecret => &mut self.usenet_value,
            Field::SettingText | Field::SettingSecret => &mut self.setting_value,
            Field::ServerAddress => &mut self.server_address,
            Field::ServerUsername => &mut self.server_username,
            Field::ServerPassword => &mut self.server_password,
            Field::Email => &mut self.email,
            Field::Password => &mut self.password,
            Field::Pin => &mut self.pin,
            Field::Search => &mut self.search,
            Field::Addon => &mut self.addon,
            Field::Name => &mut self.name,
            Field::ProfileAvatar => &mut self.profile_avatar,
            Field::MetadataKey => &mut self.metadata_key,
            Field::ThemeColor => &mut self.theme_color,
            Field::PartyCode => &mut self.party_code,
            Field::SettingsSearch => &mut self.settings_search,
            Field::HomeDisplayName => &mut self.home_display_name,
            Field::CloudLibrarySearch => &mut self.cloud_library_search,
            Field::PluginRepository => &mut self.plugin_repository,
            Field::Form(place) => &mut self.form[place as usize],
            Field::PartyMessage => &mut self.party_message,
            Field::PlaybackPartyMessage => &mut self.playback_party_message,
            Field::SegmentStart => &mut self.segment_start,
            Field::SegmentEnd => &mut self.segment_end,
        }
    }
}
pub struct Desktop {
    media_servers: media_servers::Ui,
    calendar: calendar::Screen,
    usenet_settings: usenet::Ui,
    poster_width_options: bool,
    stream_filter: Option<String>,
    /// The page scroller of the screens that keep no position of their own.
    page_scroll: gpui::ScrollHandle,
    search_scroll: gpui::ScrollHandle,
    library_scroll: gpui::ScrollHandle,
    /// Settings panes, by page.
    panes: scrollbar::Panes,
    stream_results: streams::Results,
    stream_groups: Vec<services::stream_search::Group>,
    stream_search: Option<gpui::Task<()>>,
    stream_fetch: streams::status::FetchState,
    /// What a chosen result is waiting for, when it cannot be played as it is.
    stream_opening: Option<streams::Opening>,
    auto_stream: Option<source_policy::Run>,
    stream_menu: Option<usize>,
    stream_page: streams::PageState,
    /// The player streams may open in instead of this one.
    external: services::external_player::Preference,
    /// Keeps the engine serving what the other player plays.
    external_lease: Option<services::usenet::Lease>,
    details_menu: bool,
    comments: comments::Comments,
    details: services::details::DetailsState,
    series_ui: series::Ui,
    description_expanded: bool,
    home_collections: Vec<nuvio_core::collections::Collection>,
    discovery: catalog::Discovery,
    dropdown: dropdown::Menu,
    home: home::Home,
    resume_launch: resume_launch::State,
    resume_normal_exit: Option<Arc<std::sync::atomic::AtomicBool>>,
    profile_hover: Option<i32>,
    download_queue: library::DownloadQueue,
    native_settings: settings::Screen,
    metadata_preferences: Option<services::people::MetadataPreferences>,
    party: party::Ui,
    playback_navigation: playback_navigation::Navigation,
    preview: poster_preview::Preview,
    hovers: poster_card::Hovers,
    covers: library::folder_card::Covers,
    /// The open title's page, the button the pointer rests on, and the sheet that shuffles it.
    details_ui: details::Ui,
    titles: Vec<details::kept::Kept>,
    tip: tooltip::Tip,
    shuffle: Option<shuffle::Sheet>,
    /// The actions of the card that was lifted off its row.
    zoom: Option<zoom_menu::ZoomMenu>,
    /// What had the keyboard before they opened, once they have closed.
    focus_return: Option<gpui::FocusHandle>,
    /// A press on a card that may become a long one.
    hold: Option<zoom_menu::Hold>,
    page_mover: drag_scroll::Mover,
    input_focus: Option<gpui::FocusHandle>,
    input_handles: Option<focus::Inputs>,
    spatial: spatial::Spatial,
    controller: Option<controller::Transport>,
    artwork: art::Artwork,
    appearance: services::Appearance,
    nav_hovered: bool,
    nav: shell::Nav,
    switcher: profile_switcher::Switcher,
    topbar_hovered: bool,
    topbar: topbar::Bar,
    topbar_profile: Option<nuvio_sync::NuvioProfile>,
    auto_profile: bool,
    manage_profiles: bool,
    host: Option<Host>,
    data: Option<Data>,
    /// Keeps `data` in step with the account.
    sync: Option<services::sync::Sync>,
    page: Page,
    back: Vec<Page>,
    loading: bool,
    generation: u64,
    job: Option<tokio::task::AbortHandle>,
    notice: Option<String>,
    toasts: toast::Toasts,
    fields: Fields,
    signup: bool,
    auth_ui: auth::Ui,
    selected_profile: Option<i32>,
    rails: Vec<Arc<Rail>>,
    library_display: library::saved::Display,
    library_manager: Option<library::manage::Manager>,
    collection_draft: Option<library::editor::Session>,
    profile_form: profile_editor::Form,
    /// What the profiles of the account can look like.
    looks: services::profiles::Looks,
    /// The collection that is about to be deleted, once that is confirmed.
    collection_delete: Option<(nuvio_core::collections::Collection, gpui::FocusHandle)>,
    addons: Vec<ManagedAddon>,
    addon_remove: Option<addons::Removal>,
    pub(crate) library_events: services::library_events::Session,
    library_lists: library_lists::Ui,
    rating: Option<rating_sheet::Sheet>,
    searches: Vec<String>,
    saved: bool,
    season: Option<i32>,
    profile_name: String,
    local_profile_color: Option<u32>,
    active: Option<ActivePlayback>,
    presence: discord::Presence,
    finishing: Vec<ProgressBarrier>,
    resize_write: Option<ProgressBarrier>,
}
struct ActivePlayback {
    pub(super) _torrent: Option<nuvio_engines::p2p::playback::PlaybackLease>,
    pub(super) usenet: Option<services::usenet::Lease>,
    usenet_started: bool,
    /// What another player would go on with.
    elsewhere: Option<services::external_player::ExternalPlaybackRequest>,
    _server: Option<nuvio_engines::servers::relay::Lease>,
    writer: tokio::task::JoinHandle<()>,
    sink: tokio::sync::watch::Sender<Option<services::tracking::Look>>,
    tracking: Option<services::tracking::Watching>,
    last: Instant,
    paused: bool,
}
impl Drop for Desktop {
    fn drop(&mut self) {
        if let Some(task) = self.job.take() {
            task.abort()
        }
        self.leave_account();
    }
}
impl Desktop {
    fn new() -> Self {
        Self {
            media_servers: Default::default(),
            calendar: Default::default(),
            usenet_settings: Default::default(),
            metadata_preferences: None,
            native_settings: Default::default(),
            party: Default::default(),
            playback_navigation: Default::default(),
            home: Default::default(),
            resume_launch: Default::default(),
            resume_normal_exit: None,
            profile_hover: None,
            download_queue: Default::default(),
            discovery: Default::default(),
            dropdown: Default::default(),
            details: Default::default(),
            series_ui: Default::default(),
            description_expanded: false,
            home_collections: vec![],
            poster_width_options: false,
            stream_filter: None,
            page_scroll: gpui::ScrollHandle::new(),
            search_scroll: gpui::ScrollHandle::new(),
            library_scroll: gpui::ScrollHandle::new(),
            panes: Default::default(),
            stream_results: Default::default(),
            stream_groups: Vec::new(),
            stream_search: None,
            stream_fetch: Default::default(),
            stream_opening: None,
            auto_stream: None,
            stream_menu: None,
            stream_page: Default::default(),
            external: Default::default(),
            external_lease: None,
            details_menu: false,
            comments: Default::default(),
            preview: Default::default(),
            hovers: Default::default(),
            covers: Default::default(),
            details_ui: Default::default(),
            titles: Vec::new(),
            tip: Default::default(),
            shuffle: None,
            zoom: None,
            focus_return: None,
            hold: None,
            page_mover: Default::default(),
            input_focus: None,
            input_handles: None,
            spatial: Default::default(),
            controller: None,
            artwork: Default::default(),
            appearance: Default::default(),
            nav_hovered: false,
            nav: Default::default(),
            switcher: Default::default(),
            topbar_hovered: false,
            topbar: Default::default(),
            topbar_profile: None,
            auto_profile: true,
            manage_profiles: false,
            host: None,
            data: None,
            sync: None,
            page: Page::Starting,
            back: vec![],
            loading: true,
            generation: 0,
            job: None,
            notice: None,
            toasts: Default::default(),
            fields: Default::default(),
            signup: false,
            auth_ui: Default::default(),
            selected_profile: None,
            rails: vec![],
            library_display: Default::default(),
            library_manager: None,
            collection_draft: None,
            profile_form: Default::default(),
            looks: Default::default(),
            collection_delete: None,
            addons: vec![],
            addon_remove: None,
            library_events: Default::default(),
            library_lists: Default::default(),
            rating: None,
            searches: vec![],
            saved: false,
            season: None,
            profile_name: String::new(),
            local_profile_color: None,
            active: None,
            presence: Default::default(),
            finishing: vec![],
            resize_write: None,
        }
    }
    /// The tabs of the next profile start empty.
    fn forget_tabs(&mut self) {
        self.home = Default::default();
        self.home_collections.clear();
        self.rails.clear();
        self.library_display = Default::default();
        self.library_manager = None;
        self.library_scroll = gpui::ScrollHandle::new();
        self.searches.clear();
        self.discovery = Default::default();
        self.search_scroll = gpui::ScrollHandle::new();
    }
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(task) = self.job.take() {
            task.abort()
        }
        self.loading = false;
        self.stream_opening = None;
    }
}
impl Player {
    pub(crate) fn start_desktop(&mut self, cx: &mut Context<Self>) {
        self.start_host(Host::open, cx)
    }
    pub(crate) fn start_host(
        &mut self,
        open: impl FnOnce() -> Result<Host> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        nuvio_gpui_tracking::use_runtime(rt().handle().clone());
        services::subtitles::prepare();
        self.desktop = Some(Desktop::new());
        self.job(
            async move {
                let h = open()?;
                let local = if matches!(&h, Host::Local(_)) {
                    let data = h.select(1, "").await?;
                    let identity = data.local_profile_identity()?;
                    Some((data, identity))
                } else {
                    None
                };
                let active = local.is_none() && h.restore().await?;
                let p = if active { Some(h.profiles().await?) } else { None };
                Ok((h, p, local))
            },
            cx,
            |v, (h, p, local), cx| {
                let a = v.app();
                a.host = Some(h);
                if let Some((data, identity)) = local {
                    a.appearance = data.appearance;
                    a.data = Some(data);
                    a.local_profile_color = identity.color_rgb();
                    a.profile_name = identity.name;
                    v.profile_ready(cx);
                    return;
                }
                if let Some(s) = p {
                    v.profile_gate(s, cx)
                } else {
                    a.navigate(Page::Auth, false)
                }
                cx.notify()
            },
        );
    }
    /// Enter in a field of the open form.
    fn submit_form(&mut self, cx: &mut Context<Self>) {
        if self.app().library_manager.is_some() {
            self.submit_list_manager(cx);
        }
    }
    fn app(&mut self) -> &mut Desktop {
        self.desktop.as_mut().expect("desktop route")
    }
    fn job<T: Send + 'static>(
        &mut self,
        fut: impl Future<Output = Result<T>> + Send + 'static,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let a = self.app();
        a.cancel();
        a.loading = true;
        a.notice = None;
        let generation_key = a.generation;
        let handle = rt().spawn(fut);
        a.job = Some(handle.abort_handle());
        cx.spawn(async move |this, cx| {
            let out = handle.await;
            let _ = this.update(cx, |v, cx| {
                let Some(a) = v.desktop.as_mut() else { return };
                if a.generation != generation_key {
                    return;
                }
                a.loading = false;
                a.job = None;
                match out {
                    Ok(Ok(value)) => done(v, value, cx),
                    Ok(Err(e)) => a.notice = Some(e),
                    Err(_) => a.notice = Some("The operation was interrupted. Try again.".into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn cloud(&mut self) -> Option<Arc<Accounts>> {
        if let Some(Host::Cloud(x)) = &self.app().host {
            Some(x.clone())
        } else {
            None
        }
    }
    fn login(&mut self, guest: bool, cx: &mut Context<Self>) {
        let Some(account) = self.cloud() else { return };
        let a = self.app();
        if a.loading {
            return;
        }
        let email = a.fields.email.trim().to_owned();
        let signup = a.signup;
        if !guest && (email.is_empty() || a.fields.password.len() < 6) {
            a.notice = Some("Enter your email and a password of at least six characters.".into());
            cx.notify();
            return;
        }
        let password = std::mem::take(&mut a.fields.password);
        a.auth_ui.cancel_link();
        a.auth_ui.revealed = false;
        a.request_auth_blur();
        self.job(
            async move {
                let confirm = if guest {
                    account
                        .sign_in_anonymously()
                        .await
                        .map_err(|_| "Guest sign-in failed.")?;
                    false
                } else if signup {
                    account
                        .sign_up(&email, &password)
                        .await
                        .map_err(|_| "Could not create account.")?
                        .is_none()
                } else {
                    account
                        .sign_in(&email, &password)
                        .await
                        .map_err(|_| "Sign-in failed.")?;
                    false
                };
                if confirm {
                    Ok(None)
                } else {
                    Ok(Some(
                        account
                            .pull_profiles()
                            .await
                            .map_err(|_| "Could not load profiles.")?,
                    ))
                }
            },
            cx,
            |v, result, cx| {
                let a = v.app();
                if let Some(s) = result {
                    v.profile_gate(s, cx)
                } else {
                    a.signup = false;
                    a.notice = Some(auth_interaction::EMAIL_CONFIRM_NOTICE.into())
                }
                cx.notify()
            },
        )
    }
    fn enter_profile(&mut self, index: i32, name: String, locked: bool, cx: &mut Context<Self>) {
        let a = self.app();
        if locked && (a.selected_profile != Some(index) || a.fields.pin.is_empty()) {
            a.selected_profile = Some(index);
            a.fields.pin.clear();
            a.fields.focus_on(Field::Pin);
            cx.notify();
            return;
        }
        let Some(host) = a.host.clone() else { return };
        let profiles = match &a.page {
            Page::Profiles(state) => state.profiles.clone(),
            _ => Vec::new(),
        };
        let pin = std::mem::take(&mut a.fields.pin);
        a.library_events.reset();
        a.download_queue = Default::default();
        self.reset_party();
        self.job(
            async move { host.select(index, &pin).await },
            cx,
            move |v, data, cx| {
                let a = v.app();
                a.appearance = data.appearance;
                a.forget_tabs();
                a.data = Some(data);
                a.auto_profile = false;
                a.profile_name = name;
                a.topbar_profile = profiles.iter().find(|p| p.profile_index == index).cloned();
                a.switcher.profiles = profiles;
                a.fields = Fields::default();
                a.selected_profile = None;
                a.back.clear();
                a.manage_profiles = false;
                v.profile_ready(cx)
            },
        );
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        let url = a.fields.addon.trim().to_owned();
        self.job(
            async move {
                d.own_addons()?;
                d.addons()
                    .ensure_not_installed(&url)
                    .map_err(|_| "Invalid URL or addon already installed.")?;
                let manifest = d
                    .client
                    .fetch_manifest(&url, true)
                    .await
                    .map_err(|_| "Could not load addon manifest.")?;
                if manifest.is_tracking_addon() {
                    return Ok(Err(manifest));
                }
                d.addons()
                    .install_inspected(manifest, true)
                    .map_err(|_| "Could not install addon.")?;
                Ok(Ok(d.addon_list()?))
            },
            cx,
            |v, result, cx| {
                let a = v.app();
                match result {
                    Err(manifest) => a.navigate(Page::TrackingConsent(Arc::new(manifest), false), true),
                    Ok(rows) => {
                        a.addons = rows;
                        a.fields.addon.clear();
                    }
                }
                cx.notify()
            },
        )
    }
    fn toggle_addon(&mut self, row: ManagedAddon, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        if row.enabled {
            a.library_events.revoke(&row.manifest_url);
        }
        self.job(
            async move {
                d.own_addons()?;
                d.addons()
                    .set_enabled(&row.manifest_url, !row.enabled)
                    .map_err(|_| "Could not change addon.".into())
            },
            cx,
            |v, rows, _| v.app().addons = rows,
        )
    }
    fn open_setting(&mut self, name: &str, cx: &mut Context<Self>) {
        if name == "Media servers" {
            self.open_media_servers(cx);
            return;
        }

        if matches!(name, "Usenet statistics" | "Usenet diagnostics") {
            self.open_usenet_measurements(name, cx);
            return;
        }

        if name == "Usenet sorting" {
            self.open_usenet_sorting(cx);
            return;
        }

        if name == "Usenet" {
            self.open_usenet_settings(cx);
            return;
        }

        if settings::open(self, name, cx) {
            return;
        }
        let a = self.app();
        if a.data.is_none() {
            return;
        }
        if name == "Profiles" {
            let Some(h) = a.host.clone() else { return };
            a.library_events.reset();
            self.job(async move { h.profiles().await }, cx, |v, s, cx| {
                let h = v.app().host.clone();
                v.app().artwork.clear(cx);
                let mut clean = Desktop::new();
                clean.host = h;
                clean.looks = std::mem::take(&mut v.app().looks);
                clean.auto_profile = false;
                clean.navigate(Page::Profiles(s), false);
                v.desktop = Some(clean);
                v.read_looks(cx);
            });
            return;
        }
        a.navigate(Page::Setting(name.to_owned()), true);
        cx.notify()
    }
    /// What follows a text while it is typed.
    fn text_edited(&mut self, field: Field, cx: &mut Context<Self>) {
        match field {
            Field::Search => self.on_query_edit(cx),
            Field::HomeDisplayName => self.catalog_name_edited(cx),
            Field::ThemeColor => self.theme_color_edited(cx),
            Field::SettingText | Field::SettingSecret => self.setting_text_edited(),
            Field::PartyCode => self.party_code_edited(cx),
            _ => {}
        }
    }

    fn desktop_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if matches!(self.app().page, Page::EditProfile(_)) && self.profile_form_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.app().native_settings.home_display_editor.is_some() {
            self.cancel_home_display_name(cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.app().native_settings.discard_plugin_confirmation() {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "escape" && self.close_rating(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.close_list_manager(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.close_collection_delete(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.close_library_lists(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.close_setting_dialog(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.close_tracker_dialog(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.close_stream_modal(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.app().auto_stream.is_some() {
            self.cancel_pending_auto_stream(cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.dismiss_dropdown(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.dismiss_comment(window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.spatial_shortcut(event, window, cx) {
            return;
        }
        if key == "escape" && self.dismiss_download_modal(window, cx) {
            cx.stop_propagation();
            return;
        }
        let a = self.app();
        if key == "escape" && a.preview.dismiss() {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "escape"
            && matches!(a.page, Page::Section(Section::Settings))
            && !a.fields.get(Field::SettingsSearch).is_empty()
        {
            a.fields.get_mut(Field::SettingsSearch).clear();
            if a.fields.focus == Some(Field::SettingsSearch) {
                a.fields.focus_on(Field::SettingsSearch);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "escape"
            && matches!(a.page, Page::Section(Section::Library))
            && a.library_display.close_files()
        {
            cx.stop_propagation();
            cx.notify();
            return;
        }

        // A locked profile stays locked when the keypad is dismissed. No credential text
        // is exposed to the IME, clipboard, autocomplete or the keyboard accessibility view.
        if a.selected_profile.is_some() && matches!(a.page, Page::Profiles(_)) {
            match key {
                "escape" => {
                    a.selected_profile = None;
                    a.fields.pin.clear();
                    a.fields.focus = None;
                    a.notice = None;
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "backspace" | "delete" => {
                    a.fields.pin.pop();
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                _ if key.len() == 1
                    && key.as_bytes()[0].is_ascii_digit()
                    && !event.is_held
                    && !event.keystroke.modifiers.platform
                    && !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.alt =>
                {
                    self.profile_pin_digit(key.as_bytes()[0] as char, cx);
                    cx.stop_propagation();
                    return;
                }
                "enter" if a.fields.pin.len() != 4 => {
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }
        if key == "escape" && a.series_ui.season_menu.is_some() {
            cx.stop_propagation();
            self.dismiss_season_actions(window, cx);
            return;
        }
        if key == "escape" {
            if a.details_ui.trailer_menu {
                a.details_ui.trailer_menu = false;
                cx.stop_propagation();
            } else if a.details_menu {
                a.details_menu = false;
                cx.stop_propagation();
            } else if a.fields.focus.take().is_none() {
                self.back_screen(cx)
            } else {
                self.app().fields.pending_focus.set(false);
                self.app().fields.marked = None;
                self.focus.focus(window, cx);
                cx.stop_propagation();
            }
            cx.notify();
            return;
        }
        if key == "f11" {
            if !event.is_held {
                window.toggle_fullscreen();
            }
            cx.stop_propagation();
            return;
        }
        if a.fields.focus.is_none()
            && key == "tab"
            && !event.keystroke.modifiers.control
            && !event.keystroke.modifiers.platform
            && !event.keystroke.modifiers.alt
        {
            let back = event.keystroke.modifiers.shift;
            let spatial = a.spatial.clone();
            if spatial.tab_in_dialog(back, window, cx) {
            } else if back {
                window.focus_prev(cx)
            } else {
                window.focus_next(cx)
            }
            a.sync_tab_input(window);
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if let Some(f) = a.fields.focus {
            let mods = event.keystroke.modifiers;
            let previous = a.fields.get(f).to_owned();
            let previous_auth_epoch = a.fields.auth_edit_epoch.snapshot();
            if a.fields
                .command(f, key, mods.shift, mods.platform || mods.control, cx)
            {
                a.clear_auth_error_after_edit(previous_auth_epoch);
                if previous != a.fields.get(f) {
                    self.text_edited(f, cx);
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if mods.platform || mods.control || mods.alt {
                return;
            }
            match key {
                "enter" => match f {
                    Field::Search => self.search(cx),
                    Field::CloudLibrarySearch => {} // Filtering is local and already applied.
                    Field::Name | Field::ProfileAvatar => self.save_profile(cx),
                    Field::MetadataKey => self.save_metadata_key(cx),
                    Field::ThemeColor => self.save_theme_color(cx),
                    Field::ServerAddress => self.app().fields.focus_on(Field::ServerUsername),
                    Field::ServerUsername => self.app().fields.focus_on(Field::ServerPassword),
                    Field::ServerPassword => self.connect_media_server(cx),
                    Field::UsenetValue | Field::UsenetSecret => self.apply_usenet_field(cx),
                    Field::SettingText | Field::SettingSecret => self.submit_setting(cx),
                    Field::PartyCode => self.join_party(cx),
                    Field::PartyMessage => self.send_party_message(f),
                    // These are written over the player, which has keys of its own.
                    Field::PlaybackPartyMessage | Field::SegmentStart | Field::SegmentEnd => {}
                    Field::SettingsSearch => {} // The results follow what is typed.
                    Field::HomeDisplayName => self.save_home_display_name(cx),
                    Field::Addon => self.install(cx),
                    Field::PluginRepository => self.review_plugin_catalog_url(cx),
                    Field::Form(_) => self.submit_form(cx),
                    Field::Email => self.app().fields.focus_on(Field::Password),
                    Field::Password => self.login(false, cx),
                    Field::Pin => {
                        let a = self.app();
                        if let (Some(idx), Page::Profiles(s)) = (a.selected_profile, &a.page)
                            && let Some(p) = s.profiles.iter().find(|x| x.profile_index == idx)
                        {
                            let name = p.name.clone();
                            self.enter_profile(idx, name, true, cx)
                        }
                    }
                },
                "tab" => {
                    let app = self.app();
                    let local = matches!(app.host, Some(Host::Local(_)));
                    let next = match (&app.page, f, mods.shift) {
                        (Page::Auth, Field::Email, false) => Some(Field::Password),
                        (Page::Auth, Field::Password, true) => Some(Field::Email),
                        (Page::EditProfile(_), Field::Name, false) if !local => Some(Field::ProfileAvatar),
                        (Page::EditProfile(_), Field::ProfileAvatar, true) => Some(Field::Name),
                        _ => None,
                    };
                    if let Some(next) = next {
                        self.app().fields.focus_on(next);
                        if let Some(handle) = self.app().input_handles.as_ref().and_then(|i| i.handle(next)) {
                            handle.focus(window, cx);
                        }
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    // Programmatic focus and native IME text both start traversal at the actual field.
                    if let Some(handle) = self.app().input_handles.as_ref().and_then(|i| i.handle(f)) {
                        handle.focus(window, cx);
                    }
                    self.app().fields.focus = None;
                    let spatial = self.app().spatial.clone();
                    if spatial.tab_in_dialog(mods.shift, window, cx) {
                    } else if mods.shift {
                        window.focus_prev(cx)
                    } else {
                        window.focus_next(cx)
                    }
                    self.app().sync_tab_input(window);
                    cx.stop_propagation()
                }
                "up" | "down" => {
                    self.spatial_key(event, window, cx);
                    return;
                }
                _ => return, // Printable input and IME compositions are delivered by EntityInputHandler.
            }
            cx.notify();
            return;
        }
        self.spatial_key(event, window, cx);
    }
}
