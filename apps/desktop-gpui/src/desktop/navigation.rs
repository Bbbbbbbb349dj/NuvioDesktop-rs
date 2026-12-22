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
    pub(super) fn section(&mut self, s: Section, cx: &mut Context<Self>) {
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

    pub(super) fn show_rails(&mut self, b: Browse) {
        let a = self.app();
        a.rails = b.rails.into_iter().map(Arc::new).collect();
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
}
