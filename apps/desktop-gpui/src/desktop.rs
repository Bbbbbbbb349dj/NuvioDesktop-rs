//! Full-application entry point and navigation. The same Player entity owns the mpv HUD,
//! including its PiP window, so switching views never starts a second decoder.
mod account;
mod account_view;
mod addons;
mod art;
mod auth;
mod auth_interaction;
mod auth_semantics;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod auth_semantics_checks;
mod calendar;
pub(crate) mod caption_sync;
mod catalog;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod catalog_fixture;
mod comments;
mod continue_watching;
mod controller;
mod detail_trailer;
mod details;
mod discord;
mod edit;
mod external_player;
mod focus;
mod hero_fade;
mod hero_placeholder;
mod home;
mod home_index;
mod home_layout;
mod home_scroll;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod home_scroll_checks;
mod home_scroll_router;
mod intro_lookup;
mod language;
mod library;
mod links;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod localized_stream_details_fixture;
mod media_servers;
mod party;
pub(crate) use party::PlaybackDock;
mod people;
pub(crate) mod playback_navigation;
pub(crate) mod playback_subtitles;
mod poster_preview;
mod poster_style;
mod resume_launch;
mod profile_picker;
mod scrollbar;
mod series;
mod settings;
mod shell;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod smoke;
mod source_policy;
mod spatial;
mod startup;
#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod startup_fixture;
mod streams;
mod text_field;
mod topbar;
mod usenet;
mod view;
use crate::{
    Player,
    services::{self, Browse, Data, Host, Rail},
};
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
    History,
    Addons,
    Settings,
}
impl Section {
    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Search => "Search",
            Self::Library => "Library",
            Self::History => "History",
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
            Self::History => return self.label(),
        };
        crate::locale::tr(cx, key, self.label())
    }
}
#[derive(Clone)]
enum Page {
    People(Arc<people::BrowsePage>),
    MetadataPreferences,
    Calendar(bool),
    Starting,
    Party,
    LibraryExtras(library::Screen),
    Auth,
    Profiles(ProfileState),
    Section(Section),
    Details(Arc<MetaDetails>),
    Streams {
        meta: Arc<MetaDetails>,
        video: String,
        rows: Vec<StreamItem>,
    },
    Catalog(Arc<Rail>),
    Setting(String),
    EditProfile(nuvio_sync::ProfileDraft),
    ConfirmDelete(i32),
    ConfirmLogout,
    TrackingConsent(Arc<nuvio_core::addons::AddonManifest>, bool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    ServerAddress,
    ServerUsername,
    ServerPassword,
    UsenetValue,
    UsenetSecret,
    SettingsSearch,
    HomeDisplayName,
    CloudLibrarySearch,
    PluginRepository,
    ThemeColor,
    PartyCode,
    PartyMessage,
    PlaybackPartyMessage,
    Email,
    Password,
    Pin,
    Search,
    Addon,
    Name,
    ProfileAvatar,
    MetadataKey,
}
#[derive(Default)]
struct Fields {
    auth_edit_epoch: auth_interaction::EditEpoch,
    pending_focus: std::rc::Rc<std::cell::Cell<bool>>,
    server_address: String,
    server_username: String,
    server_password: String,
    usenet_value: String,
    theme_color: String,
    settings_search: String,
    home_display_name: String,
    cloud_library_search: String,
    plugin_repository: String,
    party_code: String,
    party_message: String,
    playback_party_message: String,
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

    fn clear_cloud_library_search(&mut self) {
        self.cloud_library_search.clear();
        self.blur_cloud_library_search();
    }

    fn get(&self, f: Field) -> &str {
        match f {
            Field::UsenetValue | Field::UsenetSecret => &self.usenet_value,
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
            Field::PartyMessage => &self.party_message,
            Field::PlaybackPartyMessage => &self.playback_party_message,
        }
    }
    fn get_mut(&mut self, f: Field) -> &mut String {
        match f {
            Field::UsenetValue | Field::UsenetSecret => &mut self.usenet_value,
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
            Field::PartyMessage => &mut self.party_message,
            Field::PlaybackPartyMessage => &mut self.playback_party_message,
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
    details_menu: bool,
    comments: comments::Comments,
    details: services::details::DetailsState,
    series_ui: series::Ui,
    description_expanded: bool,
    home_collections: Vec<nuvio_core::collections::Collection>,
    discovery: catalog::Discovery,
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
    input_focus: Option<gpui::FocusHandle>,
    input_handles: Option<focus::Inputs>,
    spatial: spatial::Spatial,
    controller: Option<controller::Transport>,
    artwork: art::Artwork,
    appearance: services::Appearance,
    nav_hovered: bool,
    topbar_hovered: bool,
    topbar_profile_press: Option<Instant>,
    topbar_profile: Option<nuvio_sync::NuvioProfile>,
    auto_profile: bool,
    manage_profiles: bool,
    host: Option<Host>,
    data: Option<Data>,
    page: Page,
    back: Vec<Page>,
    loading: bool,
    generation: u64,
    job: Option<tokio::task::AbortHandle>,
    notice: Option<String>,
    fields: Fields,
    signup: bool,
    auth_ui: auth::Ui,
    selected_profile: Option<i32>,
    rails: Vec<Arc<Rail>>,
    lib: Vec<LibraryItem>,
    library_display: library::saved::Display,
    collection_draft: Option<library::editor::DraftSession>,
    history: library::history::History,
    addons: Vec<ManagedAddon>,
    addon_remove: Option<addons::Removal>,
    pub(crate) library_events: services::library_events::Session,
    searches: Vec<String>,
    saved: bool,
    season: Option<i32>,
    profile_name: String,
    local_profile_color: Option<u32>,
    settings: Vec<(String, String)>,
    active: Option<ActivePlayback>,
    presence: discord::Presence,
    finishing: Vec<ProgressBarrier>,
    resize_write: Option<ProgressBarrier>,
}
struct ActivePlayback {
    pub(super) _torrent: Option<nuvio_engines::p2p::playback::PlaybackLease>,
    pub(super) usenet: Option<services::usenet::Lease>,
    usenet_started: bool,
    _server: Option<nuvio_engines::servers::relay::Lease>,
    writer: tokio::task::JoinHandle<()>,
    sink: tokio::sync::watch::Sender<Option<nuvio_core::PlayerPlaybackSnapshot>>,
    tracking: Option<services::tracking_playback::Capture>,
    last: Instant,
    paused: bool,
}
impl Drop for Desktop {
    fn drop(&mut self) {
        if let Some(task) = self.job.take() {
            task.abort()
        }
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
            details: Default::default(),
            series_ui: Default::default(),
            description_expanded: false,
            home_collections: vec![],
            poster_width_options: false,
            stream_filter: None,
            page_scroll: gpui::ScrollHandle::new(),
            panes: Default::default(),
            stream_results: Default::default(),
            stream_groups: Vec::new(),
            stream_search: None,
            stream_fetch: Default::default(),
            stream_opening: None,
            auto_stream: None,
            stream_menu: None,
            details_menu: false,
            comments: Default::default(),
            preview: Default::default(),
            input_focus: None,
            input_handles: None,
            spatial: Default::default(),
            controller: None,
            artwork: Default::default(),
            appearance: Default::default(),
            nav_hovered: false,
            topbar_hovered: false,
            topbar_profile_press: None,
            topbar_profile: None,
            auto_profile: true,
            manage_profiles: false,
            host: None,
            data: None,
            page: Page::Starting,
            back: vec![],
            loading: true,
            generation: 0,
            job: None,
            notice: None,
            fields: Default::default(),
            signup: false,
            auth_ui: Default::default(),
            selected_profile: None,
            rails: vec![],
            lib: vec![],
            library_display: Default::default(),
            collection_draft: None,
            history: Default::default(),
            addons: vec![],
            addon_remove: None,
            library_events: Default::default(),
            searches: vec![],
            saved: false,
            season: None,
            profile_name: String::new(),
            local_profile_color: None,
            settings: vec![],
            active: None,
            presence: Default::default(),
            finishing: vec![],
            resize_write: None,
        }
    }
    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(task) = self.job.take() {
            task.abort()
        }
        self.loading = false;
        self.stream_opening = None;
    }
    fn navigate(&mut self, page: Page, push: bool) {
        if !matches!(&page, Page::LibraryExtras(library::Screen::Editor(_))) {
            self.collection_draft = None;
        }

        if !matches!(page, Page::Party) {
            self.party.clear_member_removal();
        }
        self.party.clear_invite_lookup();
        if matches!(self.page, Page::Party) && !matches!(page, Page::Party) {
            self.fields.party_code.clear();
        }
        if !matches!(&page,Page::Setting(name) if name=="Supporters & contributors") {
            self.native_settings.membership = Default::default();
        }
        self.native_settings.discard_plugin_confirmation();
        if !matches!(&page, Page::Setting(s) if s == settings::plugin_catalog_preview_route()) {
            self.native_settings.plugin_preview.clear();
            self.fields.plugin_repository.clear();
        }
        self.native_settings.home_display_editor = None;
        self.fields.home_display_name.clear();
        self.presence.end();
        if !matches!(page, Page::Section(Section::Library)) {
            self.library_display.clear_cloud();
            self.fields.clear_cloud_library_search();
        }
        self.auto_stream = None;
        self.poster_width_options = false;
        self.preview.clear();
        self.discovery.clear_menu();
        self.comments = Default::default();
        if !matches!(page, Page::Section(Section::Home)) {
            self.resume_launch.leave_home();
            if matches!(self.page, Page::Section(Section::Home)) {
                self.home.leave_hero_slot();
            }
            self.home.cancel_trailers();
        }
        if matches!(self.page, Page::Auth) && !matches!(page, Page::Auth) {
            self.auth_ui.cancel_link();
            self.auth_ui.revealed = false;
            self.auth_ui.blur_pending = false;
            self.fields.password.clear();
        }
        if self.home.continue_resume.as_ref().is_some_and(|resume| {
            !matches!(&page, Page::Streams{meta,video,..} if meta.id == resume.parent && *video == resume.video)
        }) {
            self.home.continue_resume = None;
        }
        self.cancel();
        if !matches!(page, Page::MetadataPreferences) {
            self.fields.metadata_key.clear();
        }
        if !matches!(&page,Page::Setting(name) if name=="Media servers") {
            self.fields.server_address.clear();
            self.fields.server_username.clear();
            self.fields.server_password.clear();
        }

        if !matches!(&page,Page::Setting(name) if name=="Usenet") {
            self.usenet_settings = usenet::Ui::default();
            self.fields.usenet_value.clear();
        }

        if let Page::LibraryExtras(library::Screen::SavedSection(section)) = &mut self.page {
            section.reset_actions();
        }
        if push {
            if self.back.len() >= 16 {
                self.back.remove(0);
            }
            self.back.push(self.page.clone())
        }
        self.fields.focus = None;
        self.fields.marked = None;
        self.topbar_profile_press = None;
        if shell::main_tab(&page).is_none() {
            self.topbar_hovered = false;
        }
        self.details_menu = false;
        self.series_ui.menu = None;
        self.series_ui.season_menu = None;
        self.notice = None;
        self.panes.clear();
        self.stream_results.invalidate();
        self.stream_groups.clear();
        self.stream_search = None;
        self.stream_fetch = Default::default();
        self.page = page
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
        let profile = match &a.page {
            Page::Profiles(state) => state.profiles.iter().find(|p| p.profile_index == index).cloned(),
            _ => None,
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
                a.data = Some(data);
                a.auto_profile = false;
                a.profile_name = name;
                a.topbar_profile = profile;
                a.fields = Fields::default();
                a.selected_profile = None;
                a.back.clear();
                if a.manage_profiles {
                    a.manage_profiles = false;
                    v.profile_editor(false, cx)
                } else {
                    v.profile_ready(cx)
                }
            },
        );
    }
    fn section(&mut self, s: Section, cx: &mut Context<Self>) {
        self.end_home_preview(cx);
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        a.navigate(Page::Section(s), false);
        a.back.clear();
        a.rails.clear();
        if s == Section::Home {
            a.home = Default::default();
            a.home_collections.clear();
        }
        a.lib.clear();
        a.history = Default::default();
        a.addons.clear();
        a.addon_remove = None;
        a.searches.clear();
        let writes = a.finishing.clone();
        match s {
            Section::Home => self.start_home(d, writes, cx),
            Section::Search => self.start_search(cx),
            Section::Library => {
                self.app().library_display = Default::default();
                self.job(
                    async move {
                        let library = d.library()?;
                        let mut display = library::saved::Display::load(&d)?;
                        display.set_watched_titles(d.library_watch_flags(&library)?);
                        Ok((library, display))
                    },
                    cx,
                    |v, (items, display), _| {
                        let a = v.app();
                        a.lib = items;
                        a.library_display = display;
                    },
                )
            }
            Section::History => self.load_local_history(d, cx),
            Section::Addons => self.job(async move { d.addon_list() }, cx, |v, rows, _| {
                v.app().addons = rows
            }),
            Section::Settings => cx.notify(),
        }
    }
    fn show_rails(&mut self, b: Browse) {
        let a = self.app();
        a.rails = b.rails.into_iter().map(Arc::new).collect();
        if b.failed != 0 {
            a.notice = Some(format!("{} catalog requests failed.", b.failed))
        }
    }
    fn open_details(&mut self, kind: String, id: String, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        let saved_owner = if let Page::LibraryExtras(library::Screen::SavedSection(s)) = &a.page {
            let Some(owner) = s.card_owner(a, &kind, &id) else {
                a.notice = Some("This title is no longer in this Saved section.".into());
                cx.notify();
                return;
            };
            if let Page::LibraryExtras(library::Screen::SavedSection(s)) = &mut a.page {
                s.note_activation(&kind, &id);
            }
            Some(owner)
        } else {
            None
        };
        let folder_owner = match &a.page {
            Page::LibraryExtras(library::Screen::Folder(folder)) if id.starts_with("tmdb:") => {
                folder.tmdb_card_owner(&kind, &id)
            }
            _ => None,
        };
        self.job(
            async move {
                if let Some(owner) = &folder_owner {
                    owner.check_card(&d)?;
                }
                if let Some(owner) = &saved_owner {
                    owner.check_card(&d, &kind, &id)?;
                }
                let m = d.meta(&kind, &id).await?;
                if let Some(owner) = &saved_owner {
                    owner.check_card(&d, &kind, &id)?;
                }
                if let Some(owner) = &folder_owner {
                    owner.check_card(&d)?;
                }
                let sv =
                    d.db.is_in_library(d.profile, &m.kind, &m.id)
                        .map_err(|e| e.to_string())?;
                let detail = d.details_state(&m)?;
                Ok((m, sv, detail))
            },
            cx,
            |v, (m, sv, detail), _| {
                let a = v.app();
                a.season = series::initial_season(&m, detail.target.as_deref());
                a.series_ui = Default::default();
                a.series_ui.reveal_target.set(true);
                a.saved = sv;
                a.details = detail;
                a.description_expanded = false;
                a.details_menu = false;
                a.navigate(Page::Details(Arc::new(m)), true);
            },
        )
    }
    fn streams(&mut self, m: Arc<MetaDetails>, video: String, cx: &mut Context<Self>) {
        if m.kind != "movie"
            && m.videos.iter().any(|ep| {
                (ep.id == video || nuvio_trackers::series::episode_playback_id(&m, ep) == video)
                    && !series::available(ep)
            })
        {
            self.app().notice = Some("This episode is not available yet.".into());
            cx.notify();
            return;
        }
        let Some(d) = self.app().data.clone() else { return };
        let refresh = matches!(&self.app().page,Page::Streams{meta,video:playing,..} if meta.id==m.id && meta.kind==m.kind && playing==&video);
        self.clear_auto_stream();
        let a = self.app();
        a.cancel();
        // Keep the same screen when retrying. It opens before any provider answers, and Back
        // leaves it at once.
        a.navigate(
            Page::Streams {
                meta: m.clone(),
                video: video.clone(),
                rows: Vec::new(),
            },
            !refresh,
        );
        a.stream_menu = None;
        if !refresh {
            a.stream_filter = None;
        }
        a.stream_fetch = streams::status::FetchState::Loading;
        let auto = if refresh { None } else { self.begin_auto_choice(&m, &video) };
        self.follow_streams(d, m, video, refresh, auto, cx);
        cx.notify();
    }

    /// Back to a list whose search may still be running, or is still held.
    fn rejoin_streams(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let (Some(d), Page::Streams { meta, video, rows }) = (a.data.clone(), &a.page) else {
            return;
        };
        // A restarted download chose its own results; its list stays as it was opened.
        if a.download_queue.restarts(meta) {
            return;
        }
        let (m, video) = (meta.clone(), video.clone());
        if rows.is_empty() {
            a.stream_fetch = streams::status::FetchState::Loading;
        }
        self.follow_streams(d, m, video, false, None, cx);
    }

    /// Joins the search for the title on screen and shows each result as it arrives. Playback
    /// starting from the list does not stop it; leaving the list only stops listening.
    fn follow_streams(
        &mut self,
        d: Data,
        m: Arc<MetaDetails>,
        video: String,
        force: bool,
        mut auto: Option<(u64, services::stream_policy::AutoPlay)>,
        cx: &mut Context<Self>,
    ) {
        use services::stream_policy::Choice;
        let window = self.main_window;
        let target = (Arc::downgrade(&m), video.clone(), Arc::downgrade(&d.db));
        let search = {
            rt().spawn(async move {
                let appearance = d.stream_appearance().ok();
                (appearance, d.search_streams(&m, &video, force).await)
            })
        };
        let listener = cx.spawn(async move |this, cx| {
            let on_screen = |v: &Self| {
                v.desktop.as_ref().is_some_and(|a| {
                    matches!(&a.page, Page::Streams { meta, video, .. }
                        if target.0.ptr_eq(&Arc::downgrade(meta)) && *video == target.1)
                        && a.data
                            .as_ref()
                            .is_some_and(|d| target.2.ptr_eq(&Arc::downgrade(&d.db)))
                })
            };
            let (appearance, search) = search
                .await
                .unwrap_or_else(|_| (None, Err("The stream search was interrupted. Try again.".into())));
            let mut search = match search {
                Ok(search) => search,
                Err(error) => {
                    let _ = this.update(cx, |v, cx| {
                        if on_screen(v) {
                            let a = v.app();
                            a.auto_stream = None;
                            a.stream_fetch = streams::status::FetchState::Failed;
                            a.stream_filter = None;
                            a.notice = Some(error);
                            cx.notify();
                        }
                    });
                    return;
                }
            };
            let mut timer = auto
                .as_ref()
                .and_then(|(_, policy)| policy.timer())
                .map(|wait| cx.background_executor().timer(wait));
            let complete = loop {
                let state = search.borrow_and_update().clone();
                let shown = window.update(cx, |_, window, cx| {
                    this.update(cx, |v, cx| {
                        if !on_screen(v) {
                            return false;
                        }
                        let a = v.app();
                        a.native_settings.stream_appearance = appearance;
                        a.show_streams(&state, window);
                        cx.notify();
                        true
                    })
                });
                if !matches!(shown, Ok(Ok(true))) {
                    return;
                }
                let mut choice = auto
                    .as_ref()
                    .map_or(Choice::Wait, |(_, policy)| policy.on_results(&state));
                if choice == Choice::Wait {
                    if state.settled() {
                        break true;
                    }
                    let changed = std::pin::pin!(search.changed());
                    let wake = match timer.as_mut() {
                        Some(due) => futures::future::select(changed, due).await,
                        None => match changed.await {
                            Ok(()) => continue,
                            Err(_) => break state.complete,
                        },
                    };
                    match wake {
                        futures::future::Either::Left((Ok(()), _)) => continue,
                        futures::future::Either::Left((Err(_), _)) => break state.complete,
                        futures::future::Either::Right(_) => timer = None,
                    }
                    if let Some((_, policy)) = auto.as_mut() {
                        choice = policy.on_timer(&state);
                    }
                }
                let rows = match choice {
                    Choice::Wait => continue,
                    Choice::List => Vec::new(),
                    Choice::Play(rows) => rows,
                };
                timer = None;
                if let Some((ticket, _)) = auto.take() {
                    let _ = this.update(cx, |v, cx| {
                        if on_screen(v) {
                            v.finish_auto_choice(ticket, rows, cx);
                        }
                    });
                }
            };
            if !complete {
                // `withoutPendingGroups`: a dropped search leaves its other sources without a result.
                let _ = this.update(cx, |v, cx| {
                    if on_screen(v) {
                        if let Some((ticket, _)) = auto {
                            v.finish_auto_choice(ticket, Vec::new(), cx);
                        }
                        let a = v.app();
                        for group in &mut a.stream_groups {
                            group.loading = false;
                        }
                        a.stream_results.replace(a.stream_results.top_row());
                        if a.stream_fetch == streams::status::FetchState::Loading {
                            a.stream_fetch = streams::status::FetchState::Failed;
                        }
                        cx.notify();
                    }
                });
            }
        });
        self.app().stream_search = Some(listener);
    }

    fn refresh_visible_streams(&mut self, stamp: &streams::Route, cx: &mut Context<Self>) {
        let a = self.app();
        // Reload may restart a search still in progress, but must not interrupt a different
        // action (opening, download, etc.).
        if !streams::route_matches(a, stamp)
            || a.loading
        {
            return;
        }
        let Page::Streams { meta, video, .. } = &a.page else {
            return;
        };
        let (meta, video) = (meta.clone(), video.clone());
        self.streams(meta, video, cx);
    }

    fn play_visible_stream(&mut self, binding: &streams::BoundRow, cx: &mut Context<Self>) {
        let Some((meta, video, row)) = binding.current(self.app(), false) else {
            return;
        };
        let (meta, video, row) = (meta.clone(), video.to_owned(), row.clone());
        self.play_row(meta, video, row, cx);
    }

    fn set_title_watched(&mut self, m: Arc<MetaDetails>, episode: Option<String>, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move {
                let ep = if let Some(id) = episode.as_deref() {
                    Some(
                        m.videos
                            .iter()
                            .find(|e| e.id == id)
                            .ok_or("Episode unavailable.")?,
                    )
                } else {
                    None
                };
                d.toggle_title_watched(&m, ep)
            },
            cx,
            |v, state, _| v.app().details = state,
        )
    }
    fn toggle_saved(&mut self, m: Arc<MetaDetails>, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move {
                let saved = d.toggle_save(&m)?;
                Ok((d, m, saved))
            },
            cx,
            |v, (d, m, saved), _| {
                let a = v.app();
                a.saved = saved;
                if let Some(event) = a
                    .library_events
                    .prepare_for_explicit_save(&d, &m.kind, &m.id, saved)
                {
                    drop(rt().spawn(event.deliver()));
                }
            },
        )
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
        let Some(d) = a.data.clone() else { return };
        if name == "Profiles" {
            let Some(h) = a.host.clone() else { return };
            a.library_events.reset();
            self.job(async move { h.profiles().await }, cx, |v, s, cx| {
                let h = v.app().host.clone();
                v.app().artwork.clear(cx);
                let mut clean = Desktop::new();
                clean.host = h;
                clean.auto_profile = false;
                clean.navigate(Page::Profiles(s), false);
                v.desktop = Some(clean);
            });
            return;
        }
        a.navigate(Page::Setting(name.to_owned()), true);
        if name == "Search history" {
            self.job(async move { d.recent_enabled() }, cx, |v, enabled, _| {
                v.app().settings = vec![("recent_searches_enabled".into(), enabled.to_string())]
            })
        } else {
            cx.notify()
        }
    }
    fn toggle_recent(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(async move { d.set_recent(enabled) }, cx, |v, enabled, _| {
            v.app().settings = vec![("recent_searches_enabled".into(), enabled.to_string())]
        })
    }
    fn clear_recent(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(
            async move { d.db.clear_search_history(d.profile).map_err(|e| e.to_string()) },
            cx,
            |v, _, _| {
                v.app().searches.clear();
                v.app().notice = Some("Search history cleared.".into())
            },
        )
    }
    fn back_screen(&mut self, cx: &mut Context<Self>) {
        if self.dismiss_saved_section_actions(cx) {
            return;
        }
        self.collection_draft_before_back();
        if matches!(self.app().page, Page::Section(Section::Addons)) {
            settings::addons_back(self, cx);
            return;
        }
        let a = self.app();
        if let Some(p) = a.back.pop() {
            let home = matches!(p, Page::Section(Section::Home));
            if home && (!a.home.complete || a.rails.is_empty()) {
                self.section(Section::Home, cx)
            } else {
                let restored = match &p {
                    Page::Details(m) => {
                        let same_stream_owner = matches!(&a.page, Page::Streams { meta, .. }
                            if meta.kind == m.kind && meta.id == m.id);
                        if !same_stream_owner {
                            a.season = series::initial_season(m, None);
                            a.series_ui = Default::default();
                            a.description_expanded = false;
                        }
                        a.details = Default::default();
                        a.saved = false;
                        a.data.clone().map(|data| (data, m.clone()))
                    }
                    _ => None,
                };
                let history = if matches!(p, Page::Section(Section::History)) {
                    a.data.clone()
                } else {
                    None
                };
                let restore_usenet = matches!(&p, Page::Setting(s) if s == "Usenet")
                    .then(|| a.data.clone())
                    .flatten();
                a.navigate(p, false);
                self.rejoin_streams(cx);
                if let Some(data) = restore_usenet {
                    if data.db.provider_credentials_available() {
                        self.job(async move { data.usenet_profile_config() }, cx, |v, config, _| {
                            v.app().usenet_settings.restore_sources(config);
                        });
                    }
                } else if home {
                    self.resume_home(cx)
                } else if let Some(data) = history {
                    self.refresh_local_history(data, cx)
                } else if matches!(self.app().page, Page::LibraryExtras(library::Screen::SavedSection(_))) {
                    self.refresh_saved_section(cx)
                } else if let Some((data, title)) = restored {
                    self.job(
                        async move {
                            let saved = data
                                .db
                                .is_in_library(data.profile, &title.kind, &title.id)
                                .map_err(|e| e.to_string())?;
                            Ok((saved, data.details_state(&title)?))
                        },
                        cx,
                        |v, (saved, state), _| {
                            let a = v.app();
                            a.saved = saved;
                            a.details = state;
                        },
                    );
                }
            }
        } else if matches!(a.page,Page::Section(s) if s!=Section::Home) {
            self.section(Section::Home, cx)
        } else {
            a.fields.focus = None
        }
        cx.notify()
    }
    fn play_row(&mut self, m: Arc<MetaDetails>, vid: String, row: StreamItem, cx: &mut Context<Self>) {
        self.reset_binge_run();
        self.play_row_at(m, vid, row, None, cx)
    }
    fn play_row_at(
        &mut self,
        m: Arc<MetaDetails>,
        vid: String,
        row: StreamItem,
        position: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        self.play_row_at_with_intent(m, vid, row, position, true, cx)
    }

    fn play_row_at_with_intent(
        &mut self,
        m: Arc<MetaDetails>,
        vid: String,
        row: StreamItem,
        position: Option<i64>,
        play_when_ready: bool,
        cx: &mut Context<Self>,
    ) {
        self.clear_auto_stream();
        self.play_row_internal(m, vid, row, (position, play_when_ready), false, cx)
    }

    fn play_row_internal(
        &mut self,
        m: Arc<MetaDetails>,
        vid: String,
        row: StreamItem,
        start: (Option<i64>, bool),
        automatic: bool,
        cx: &mut Context<Self>,
    ) {
        let (position, play_when_ready) = start;
        let Some(d) = self.app().data.clone() else { return };
        if row.behavior_hints.clear_keys.is_some() {
            self.app().notice = Some("Protected playback is not available in this frontend yet.".into());
            cx.notify();
            return;
        }
        if !d.can_play(&row) {
            self.app().notice = Some(
                if row.needs_local_debrid_resolve() && !d.engines.torrent_enabled() {
                    "Torrent playback is disabled for this profile or the engine is not installed."
                } else {
                    "This source requires an engine not available in this frontend yet."
                }
                .into(),
            );
            cx.notify();
            return;
        }
        // A torrent engine lease owns its account's disk cache. Release it before another
        // torrent takes over, but leave ordinary direct playback running until a handoff.
        if services::network_source(&row).is_none()
            && self.app().active.as_ref().is_some_and(|p| p._torrent.is_some())
        {
            self.stop(cx);
        }
        let saved_resume = self.app().home.continue_resume.clone().filter(|resume| {
            position.is_none() && resume.profile == d.profile && resume.parent == m.id && resume.video == vid
                && matches!(&self.app().page, Page::Streams { meta, video, .. } if meta.id == resume.parent && *video == resume.video)
        });
        let ep = m.videos.iter().find(|x| x.id == vid);
        let s = WatchProgressPlaybackSession {
            profile_id: d.profile,
            content_type: m.kind.clone(),
            parent_meta_type: m.kind.clone(),
            parent_meta_id: m.id.clone(),
            title: m.name.clone(),
            video_id: vid.clone(),
            poster: m.poster.clone(),
            logo: m.logo.clone(),
            background: m.background.clone(),
            imdb_id: m.imdb_id.clone(),
            season_number: ep.and_then(|e| e.season),
            episode_number: ep.and_then(|e| e.episode),
            episode_title: ep.map(|e| e.title.clone()),
            provider_name: Some(row.addon_name.clone()),
            provider_addon_id: Some(row.addon_id.clone()),
            ..Default::default()
        };
        let title = m.name.clone();
        let opening = streams::Opening::of(&row);
        let preparing_from_streams = matches!(&self.app().page, Page::Streams {meta, video, ..}
            if meta.id == m.id && meta.kind == m.kind && *video == vid);
        let writes = self.app().finishing.clone();
        self.job(
            async move {
                let setup = async move {
                    futures::future::join_all(writes).await;
                    let mut resume = d.resume(&s)?;
                    if saved_resume.as_ref().is_some_and(|saved| saved.restart) {
                        resume.position_ms = Some(0);
                        resume.progress_fraction = None;
                    } else if resume.position_ms.is_none()
                        && resume.progress_fraction.is_none()
                        && let Some(saved) = saved_resume
                    {
                        if saved.position > 0 {
                            resume.position_ms = Some(saved.position);
                            resume.progress_fraction = None;
                        } else if let Some(fraction) =
                            saved.fraction.filter(|f| f.is_finite() && *f > 0. && *f <= 1.)
                        {
                            resume.position_ms = None;
                            resume.progress_fraction = Some(fraction);
                        }
                    }
                    let prefs = d.native_playback_settings()?;
                    let prepared = d
                        .prepare_playback(
                            &row,
                            &s.parent_meta_id,
                            &s.video_id,
                            s.season_number,
                            s.episode_number,
                        )
                        .await?;
                    let tracking = d.activity_capture(&s);
                    let presence_allowed = discord::allowed(&d).unwrap_or(false);
                    Ok::<_, String>((d, s, resume, prefs, prepared, tracking, presence_allowed))
                }
                .await;
                Ok(setup)
            },
            cx,
            move |v, setup, cx| {
                let (d, s, resume, prefs, prepared, tracking, presence_allowed) = match setup {
                    Ok(value) => value,
                    Err(error) if automatic => {
                        v.attempt_auto_stream(Some(error), cx);
                        return;
                    }
                    Err(error) => {
                        v.app().notice = Some(error);
                        return;
                    }
                };
                let auto_stream = if automatic {
                    let Some(run) = v.app().auto_stream.take() else {
                        return;
                    };
                    Some(run)
                } else {
                    None
                };
                let navigation = playback_navigation::Preferences::from(&prefs);
                let resize_mode = prefs.resize_mode;
                let interface = prefs.interface;
                v.open_config_with_tracks(
                    nuvio_core::PlayerInitConfig {
                        source_url: prepared.url,
                        play_when_ready,
                        header_lines: prepared.headers,
                        initial_position_ms: position.unwrap_or(resume.position_ms.unwrap_or_default()),
                        initial_progress_fraction: if position.is_some() {
                            None
                        } else {
                            resume.progress_fraction
                        },
                        decoder_priority: prefs.decoder_priority,
                        ..Default::default()
                    },
                    title,
                    crate::player::TrackPreferences::from_profile(prefs)
                        .with_title_choices(d.db.clone(), d.profile, &m.id)
                        .with_video_delay(d.db.clone(), d.profile, &s.video_id),
                    resize_mode,
                    cx,
                );
                v.app().auto_stream = auto_stream;
                if automatic && v.commands.is_none() {
                    v.attempt_auto_stream(None, cx);
                    return;
                }
                v.interface = interface;
                v.app().playback_navigation.preferences = navigation;
                if v.commands.is_some() {
                    if !automatic {
                        v.app().home.continue_resume = None;
                    }
                    v.set_party_media(&m, &vid);
                    v.app().presence.begin(presence_allowed, &s);
                    let (tx, mut rx) = tokio::sync::watch::channel(None);
                    let cw_meta = m.clone();
                    let marker = services::resume_launch::Marker::from_session(&s);
                    let normal_exit = Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let writer_exit = normal_exit.clone();
                    // open_config_internal stopped the previous player. The newly added
                    // writer barrier must also settle before this session can mark its identity.
                    let previous_writers = v.app().finishing.clone();
                    let writer = rt().spawn(async move {
                        futures::future::join_all(previous_writers).await;
                        let mut marked = !writer_exit.load(std::sync::atomic::Ordering::Acquire)
                            && marker.as_ref().is_some_and(|m| d.mark_interrupted_playback(m).unwrap_or(false));
                        let mut cached_next = false;
                        while rx.changed().await.is_ok() {
                            let sample = rx.borrow_and_update().clone();
                            if let Some(p) = sample {
                                if d.record(&s, &p).is_err() {
                                    eprintln!("Nuvio could not save playback progress.");
                                } else {
                                    // Before this first ordinary progress write there may be no owned
                                    // identity to mark. Never retain a raw launch/engine source value.
                                    if !marked && !writer_exit.load(std::sync::atomic::Ordering::Acquire) {
                                        marked = marker
                                            .as_ref()
                                            .is_some_and(|m| d.mark_interrupted_playback(m).unwrap_or(false));
                                    }
                                    if !cached_next
                                        && (p.ended
                                            || p.duration_ms > 0
                                                && p.position_ms >= p.duration_ms.saturating_mul(9) / 10)
                                    {
                                        cached_next = d
                                            .remember_completed_series(&cw_meta, &s.video_id)
                                            .unwrap_or(false);
                                    }
                                }
                            }
                        }
                        if marked && writer_exit.load(std::sync::atomic::Ordering::Acquire)
                            && let Some(marker) = marker.as_ref()
                        {
                            let _ = d.clear_interrupted_playback(marker);
                        }
                    });
                    v.app().resume_normal_exit = Some(normal_exit);
                    v.app().active = Some(ActivePlayback {
                        _torrent: prepared.torrent,
                        usenet: prepared.usenet,
                        usenet_started: false,
                        _server: prepared.server,
                        writer,
                        sink: tx,
                        tracking,
                        last: Instant::now(),
                        paused: false,
                    });
                }
            },
        );
        self.app().stream_opening = opening.filter(|_| preparing_from_streams);
    }
    // Closing the app with its player still open intentionally retains the marker.
    // Normal Back/stop/handoff, unlike app quit, marks the writer to compare-and-clear.
    pub(crate) fn normal_player_departure(&mut self) {
        if let Some(flag) = self.desktop.as_mut().and_then(|a| a.resume_normal_exit.take()) {
            flag.store(true, std::sync::atomic::Ordering::Release);
        }
    }

    pub(crate) fn record_snapshot(&mut self, closing: bool) {
        let p = &self.output.playback;
        if let Some(a) = self.desktop.as_mut() {
            a.presence.observe(p, self.output.frame.is_some(), closing);
        }
        if self.output.frame.is_some()
            && let Some(active) = self.desktop.as_mut().and_then(|a| a.active.as_mut())
            && !active.usenet_started
            && let Some(lease) = &active.usenet
        {
            lease.first_frame();
            active.usenet_started = true;
        }

        if let Some(activity) = self
            .desktop
            .as_mut()
            .and_then(|a| a.active.as_mut())
            .and_then(|active| active.tracking.as_mut())
        {
            activity.observe(p, self.output.frame.is_some(), closing);
        }

        let unverified_auto =
            self.output.frame.is_none() && self.desktop.as_ref().is_some_and(|app| app.auto_stream.is_some());
        if !unverified_auto
            && let Some(active) = self.desktop.as_mut().and_then(|a| a.active.as_mut())
            && (closing
                || active.last.elapsed() >= Duration::from_secs(60)
                || active.paused != p.paused
                || p.ended)
        {
            active.sink.send_replace(Some((**p).clone()));
            active.last = Instant::now();
            active.paused = p.paused
        }
        if closing && let Some(a) = self.desktop.as_mut() {
            a.resume_normal_exit = None;
            a.finishing.retain(|job| job.clone().now_or_never().is_none());
            if let Some(active) = a.active.take() {
                drop(active.sink);
                if let Some(tracking) = active.tracking {
                    a.finishing.push(tracking.finish().map(|_| ()).boxed().shared());
                }
                a.finishing.push(active.writer.map(|_| ()).boxed().shared());
            }
        }
    }
    pub(crate) fn finish_discord_presence(&mut self) -> Option<tokio::task::JoinHandle<()>> {
        let presence = self.desktop.as_mut()?.presence.release()?;
        Some(rt().spawn_blocking(move || presence.shutdown()))
    }

    pub(crate) fn finish_writes(&mut self) -> Vec<ProgressBarrier> {
        self.desktop
            .as_mut()
            .map(|d| std::mem::take(&mut d.finishing))
            .unwrap_or_default()
    }
    fn desktop_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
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
        if key == "escape" && self.app().auto_stream.is_some() {
            self.cancel_pending_auto_stream(cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" {
            let a = self.app();
            if matches!(a.page, Page::Section(Section::History)) && a.history.dismiss(a.loading) {
                self.focus.focus(window, cx);
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        if key == "escape" && self.dismiss_discover_menu(window, cx) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.dismiss_comment(window, cx) {
            cx.stop_propagation();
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
            && matches!(a.page, Page::Section(Section::Library))
            && a.library_display.close_menu()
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
            if a.series_ui.menu.is_some() {
                cx.stop_propagation();
                self.dismiss_episode_menu(window, cx);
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
            if event.keystroke.modifiers.shift {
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
            let previous = (f == Field::Search).then(|| a.fields.search.clone());
            let previous_catalog = (f == Field::HomeDisplayName).then(|| a.fields.home_display_name.clone());
            let previous_auth_epoch = a.fields.auth_edit_epoch.snapshot();
            if a.fields
                .command(f, key, mods.shift, mods.platform || mods.control, cx)
            {
                a.clear_auth_error_after_edit(previous_auth_epoch);
                if previous.is_some_and(|q| q != a.fields.search) {
                    self.on_query_edit(cx);
                } else if previous_catalog.is_some_and(|old| old != a.fields.home_display_name) {
                    self.catalog_name_edited(cx);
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
                    Field::Name if self.editing_collection_text() => self.save_collection_text(cx),
                    Field::Name | Field::ProfileAvatar => self.save_profile(cx),
                    Field::MetadataKey => self.save_metadata_key(cx),
                    Field::ThemeColor => settings::submit_theme_color(self, cx),
                    Field::ServerAddress => self.app().fields.focus_on(Field::ServerUsername),
                    Field::ServerUsername => self.app().fields.focus_on(Field::ServerPassword),
                    Field::ServerPassword => self.connect_media_server(cx),
                    Field::UsenetValue | Field::UsenetSecret => self.apply_usenet_field(cx),
                    Field::PartyCode | Field::PartyMessage => self.party_submit(cx),
                    Field::PlaybackPartyMessage => {} // Submission is playback-dock scoped.
                    Field::SettingsSearch => settings::submit_search(self, cx),
                    Field::HomeDisplayName => self.save_home_display_name(cx),
                    Field::Addon => self.install(cx),
                    Field::PluginRepository => self.review_plugin_catalog_url(cx),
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
                    if mods.shift {
                        window.focus_prev(cx)
                    } else {
                        window.focus_next(cx)
                    }
                    self.app().sync_tab_input(window);
                    cx.stop_propagation()
                }
                _ => return, // Printable input and IME compositions are delivered by EntityInputHandler.
            }
            cx.notify();
            return;
        }
        self.spatial_key(event, window, cx);
    }
}
