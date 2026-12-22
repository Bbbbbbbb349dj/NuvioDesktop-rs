//! Changing the page: the tabs, the back stack and what each move leaves behind.
use super::*;

impl Desktop {
    pub(super) fn navigate(&mut self, page: Page, push: bool) {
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
        self.zoom = None;
        self.hold = None;
        self.hovers = Default::default();
        self.page_mover = Default::default();
        self.discovery.clear_menu();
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
        // A title that was still loading is not a page to come back to.
        if push && !matches!(self.page, Page::Opening(_)) {
            if self.back.len() >= 16 {
                self.back.remove(0);
            }
            self.back.push(self.page.clone());
            self.keep_title();
        }
        self.forget_titles();
        self.comments = Default::default();
        self.fields.focus = None;
        self.fields.marked = None;
        self.switcher.close();
        if shell::main_tab(&page).is_none() {
            self.topbar_hovered = false;
        }
        self.details_menu = false;
        self.details_ui = Default::default();
        self.tip = Default::default();
        self.shuffle = None;
        self.series_ui.season_menu = None;
        self.notice = None;
        self.panes.clear();
        self.page_scroll = gpui::ScrollHandle::new();
        self.stream_results.invalidate();
        self.stream_groups.clear();
        self.stream_search = None;
        self.stream_fetch = Default::default();
        self.page = page
    }
}

type LibraryRows = (Vec<LibraryItem>, library::saved::Display);

pub(super) fn read_library(d: &Data) -> Result<LibraryRows> {
    let library = d.library()?;
    let mut display = library::saved::Display::load(d)?;
    display.set_watched_titles(d.library_watch_flags(&library)?);
    Ok((library, display))
}

impl Player {
    pub(super) fn section(&mut self, s: Section, cx: &mut Context<Self>) {
        self.end_home_preview(cx);
        let a = self.app();
        let Some(d) = a.data.clone() else { return };
        a.navigate(Page::Section(s), false);
        a.back.clear();
        a.history = Default::default();
        a.addons.clear();
        a.addon_remove = None;
        // A tab keeps what it showed; only what changed since then is read again.
        match s {
            Section::Home => {
                self.refresh_home(false, cx);
                self.schedule_home_rotation(cx);
            }
            Section::Search => self.resume_search(cx),
            Section::Library => self.refresh_library(cx),
            Section::History => self.load_local_history(d, cx),
            Section::Addons => self.job(async move { d.addon_list() }, cx, |v, rows, _| {
                v.app().addons = rows
            }),
            Section::Settings => cx.notify(),
        }
    }

    fn refresh_library(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.app().data.clone() else { return };
        self.job(async move { read_library(&d) }, cx, |v, rows, _| {
            v.show_library(rows)
        })
    }
    pub(super) fn show_library(&mut self, (items, mut display): LibraryRows) {
        let a = self.app();
        a.lib = items;
        display.keep_filters(&a.library_display);
        a.library_display = display;
    }

    /// `handleRootTabClick`: the selected tab goes back to its top, and from a page of Settings
    /// one step back.
    pub(super) fn tab_click(&mut self, tab: Section, cx: &mut Context<Self>) {
        let a = self.app();
        if shell::main_tab(&a.page) != Some(tab) {
            return self.section(tab, cx);
        }
        match (&a.page, tab) {
            (Page::Section(Section::Home), Section::Home) => {
                let top = a.home.scroll.clone();
                self.scroll_to_top(top, cx);
            }
            (Page::Section(Section::Search), Section::Search) => {
                a.fields.focus_on(Field::Search);
                let top = a.search_scroll.clone();
                self.scroll_to_top(top, cx);
                cx.notify();
            }
            (Page::Section(Section::Library), Section::Library) => {
                let top = a.library_scroll.clone();
                self.scroll_to_top(top, cx);
            }
            (Page::Section(Section::Settings), Section::Settings) => {
                if a.fields.settings_search.is_empty() {
                    for top in a.panes.all() {
                        self.scroll_to_top(top, cx);
                    }
                } else {
                    a.fields.settings_search.clear();
                    a.fields.focus = None;
                    cx.notify();
                }
            }
            (_, Section::Settings) => self.back_screen(cx),
            _ => self.section(tab, cx),
        }
    }

    pub(super) fn show_rails(&mut self, b: Browse) {
        let a = self.app();
        a.discovery.rails = b.rails.into_iter().map(Arc::new).collect();
        if b.failed != 0 {
            a.notice = Some(format!("{} catalog requests failed.", b.failed))
        }
    }

    pub(super) fn back_screen(&mut self, cx: &mut Context<Self>) {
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
            let restored = match &p {
                Page::Details(m) => {
                    let kept = a.kept_title(m);
                    if kept.is_none() {
                        a.season = series::initial_season(m, None);
                        a.series_ui = Default::default();
                        a.description_expanded = false;
                        a.details = Default::default();
                        a.saved = false;
                    }
                    a.data.clone().map(|data| (data, m.clone(), kept))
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
                self.refresh_home(false, cx);
                self.schedule_home_rotation(cx);
            } else if let Some(data) = history {
                self.refresh_local_history(data, cx)
            } else if matches!(
                self.app().page,
                Page::LibraryExtras(library::Screen::SavedSection(_))
            ) {
                self.refresh_saved_section(cx)
            } else if matches!(self.app().page, Page::Section(Section::Library)) {
                self.refresh_library(cx)
            } else if let Some((data, title, kept)) = restored {
                self.restore_title(kept, cx);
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
        } else if matches!(a.page,Page::Section(s) if s!=Section::Home) {
            self.section(Section::Home, cx)
        } else {
            a.fields.focus = None
        }
        cx.notify()
    }
}
