//! Native account/profile management. Only the currently unlocked profile may be edited;
//! switching to another profile still goes through Accounts::verify_pin / switch_profile.
use super::*;
use nuvio_sync::ProfileDraft;
impl Player {
    pub(super) fn profile_editor(&mut self, new: bool, cx: &mut Context<Self>) {
        if matches!(self.app().host, Some(Host::Local(_))) {
            if new || self.app().loading {
                return;
            }
            let Some(data) = self.app().data.clone() else {
                return;
            };
            self.job(
                async move { data.local_profile_identity() },
                cx,
                |v, identity, cx| {
                    let draft = ProfileDraft {
                        profile_index: Some(1),
                        avatar_color_hex: identity.editor_color(),
                        name: identity.name,
                        avatar_id: None,
                        avatar_url: None,
                        profile_background_id: None,
                        profile_background_url: None,
                        uses_primary_addons: false,
                    };
                    let a = v.app();
                    a.fields.name = draft.name.clone();
                    a.fields.profile_avatar.clear();
                    a.navigate(Page::EditProfile(draft), true);
                    cx.notify();
                },
            );
            return;
        }
        let Some(account) = self.cloud() else { return };
        let index = self.app().data.as_ref().map(|d| d.profile);
        self.job(
            async move {
                let state = account
                    .profile_state()
                    .await
                    .map_err(|_| "Could not load profiles.")?;
                if new {
                    if state.profiles.len() >= 6 {
                        return Err("The account already has six profiles.".into());
                    }
                    Ok(ProfileDraft {
                        profile_index: None,
                        name: String::new(),
                        avatar_color_hex: "#1E88E5".into(),
                        avatar_id: None,
                        avatar_url: None,
                        profile_background_id: None,
                        profile_background_url: None,
                        uses_primary_addons: false,
                    })
                } else {
                    let idx = index.ok_or("Select and unlock your profile before editing.")?;
                    let p = state
                        .profiles
                        .into_iter()
                        .find(|p| p.profile_index == idx)
                        .ok_or("Profile not found.")?;
                    Ok(ProfileDraft {
                        profile_index: Some(idx),
                        name: p.name,
                        avatar_color_hex: p.avatar_color_hex,
                        avatar_id: p.avatar_id,
                        avatar_url: p.avatar_url,
                        profile_background_id: p.profile_background_id,
                        profile_background_url: p.profile_background_url,
                        uses_primary_addons: p.uses_primary_addons,
                    })
                }
            },
            cx,
            |v, draft, cx| {
                let a = v.app();
                a.fields.name = draft.name.clone();
                a.fields.profile_avatar = draft.avatar_url.clone().unwrap_or_default();
                a.navigate(Page::EditProfile(draft), true);
                cx.notify()
            },
        )
    }
    pub(super) fn save_profile(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Page::EditProfile(mut draft) = a.page.clone() else {
            return;
        };
        let name = a.fields.name.trim();
        if name.is_empty() {
            a.notice = Some("Enter a profile name.".into());
            cx.notify();
            return;
        }
        draft.name = name.into();
        if matches!(a.host, Some(Host::Local(_))) {
            if a.loading || draft.profile_index != Some(1) {
                return;
            }
            let Some(data) = a.data.clone() else { return };
            self.job(
                async move { data.save_local_profile_identity(&draft.name, &draft.avatar_color_hex) },
                cx,
                |v, identity, cx| {
                    let a = v.app();
                    a.local_profile_color = identity.color_rgb();
                    a.profile_name = identity.name;
                    v.back_screen(cx);
                },
            );
            return;
        }
        let avatar = a.fields.profile_avatar.trim();
        if avatar.is_empty() {
            draft.avatar_url = None;
        } else if let Some(url) = nuvio_sync::normalized_avatar_url(Some(avatar)) {
            draft.avatar_url = Some(url);
            draft.avatar_id = None;
        } else {
            a.notice = Some("Enter a valid HTTP or HTTPS avatar URL, or leave it empty.".into());
            cx.notify();
            return;
        }
        let Some(account) = self.cloud() else { return };
        self.job(
            async move {
                account
                    .save_profile(draft)
                    .await
                    .map_err(|_| "Could not save your profile.".into())
            },
            cx,
            |v, s, cx| v.profile_gate(s, cx),
        );
    }
    pub(super) fn profile_pin_digit(&mut self, digit: char, cx: &mut Context<Self>) {
        let a = self.app();
        let (Some(index), Page::Profiles(state)) = (a.selected_profile, &a.page) else {
            return;
        };
        if a.loading || !digit.is_ascii_digit() || a.fields.pin.len() >= 4 {
            return;
        }
        let Some(profile) = state
            .profiles
            .iter()
            .find(|p| p.profile_index == index && p.pin_enabled)
        else {
            return;
        };
        let name = profile.name.clone();
        a.fields.pin.push(digit);
        a.notice = None;
        if a.fields.pin.len() == 4 {
            self.enter_profile(index, name, true, cx)
        } else {
            cx.notify();
        }
    }

    pub(super) fn delete_profile(&mut self, index: i32, cx: &mut Context<Self>) {
        if index <= 1 || self.app().data.as_ref().map(|d| d.profile) != Some(index) {
            return;
        }
        let Some(account) = self.cloud() else { return };
        self.job(
            async move {
                account
                    .delete_profile(index)
                    .await
                    .map_err(|_| "Could not delete the profile.".into())
            },
            cx,
            |v, s, cx| v.profile_gate(s, cx),
        )
    }
    pub(super) fn profile_gate(&mut self, s: ProfileState, cx: &mut Context<Self>) {
        let auto = self.app().auto_profile;
        let host = self.app().host.clone();
        self.app().download_queue = Default::default();
        self.app().home = Default::default();
        self.app().discovery = Default::default();
        self.reset_party();
        self.app().home_collections.clear();
        self.app().details = Default::default();
        self.app().artwork.clear(cx);
        let target = if !auto {
            None
        } else if s.remember_last_profile_enabled && s.has_ever_selected_profile {
            s.profiles
                .iter()
                .find(|p| p.profile_index == s.active_profile_index)
        } else if s.profiles.len() == 1 && !s.profiles[0].pin_enabled {
            s.profiles.first()
        } else {
            None
        };
        let target = target.map(|p| (p.profile_index, p.name.clone(), p.pin_enabled));
        let mut clean = Desktop::new();
        clean.host = host;
        clean.auto_profile = auto;
        clean.navigate(Page::Profiles(s), false);
        self.desktop = Some(clean);
        if let Some((idx, name, locked)) = target {
            self.enter_profile(idx, name, locked, cx)
        }
        cx.notify()
    }
    pub(super) fn signout(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.cloud() else { return };
        self.stop(cx);
        let host = self.app().host.clone();
        self.app().download_queue = Default::default();
        self.app().home = Default::default();
        self.app().discovery = Default::default();
        self.reset_party();
        self.app().home_collections.clear();
        self.app().details = Default::default();
        self.app().artwork.clear(cx);
        let last = self.app().last_send();
        // Immediately stop showing private metadata. The account service revokes scoped database
        // handles on sign-out, even if sending the remote logout subsequently fails.
        self.desktop = Some(Desktop::new());
        self.app().host = host;
        self.job(
            async move {
                if let Some(last) = last {
                    last.await;
                }
                let sent = account.sign_out().await.is_ok();
                if account.current_user().await.is_some() {
                    return Err("Could not sign out. Retry startup.".into());
                }
                Ok(sent)
            },
            cx,
            |v, sent, cx| {
                let a = v.app();
                a.navigate(Page::Auth, false);
                if !sent {
                    a.notice =
                        Some("Signed out on this device. The remote service did not confirm logout.".into())
                }
                cx.notify()
            },
        )
    }
    pub(super) fn consent_install(
        &mut self,
        manifest: Arc<nuvio_core::addons::AddonManifest>,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        if !matches!(&a.page,Page::TrackingConsent(m,true) if Arc::ptr_eq(m,&manifest)) {
            return;
        }
        let Some(d) = a.data.clone() else { return };
        self.job(
            async move {
                d.own_addons()?;
                d.addons()
                    .install_inspected((*manifest).clone(), true)
                    .map_err(|_| "Could not install this addon.")?;
                Ok((d.addon_list()?, d, manifest))
            },
            cx,
            |v, (addons, d, manifest), cx| {
                let a = v.app();
                a.library_events.grant(&d, &manifest);
                a.back.pop();
                a.navigate(Page::Section(Section::Addons), false);
                a.addons = addons;
                a.fields.addon.clear();
                cx.notify()
            },
        )
    }
}
