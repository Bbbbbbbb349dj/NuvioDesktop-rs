//! Native lobby, overview and chat. An explicitly opened invite can look up
//! a room, but only an explicit Join sends a membership mutation.
use super::view::{button, col, heading, input, muted, row};
use super::*;
#[path = "party_playback_dock.rs"]
mod playback_dock;
use crate::player::{Command, SPEEDS};
use crate::services::party::{
    Action, Control, Correction, LocalPlayback, MediaScope, Session, View, media, public_id,
};
use gpui::{ClipboardItem, Div, px};
use nuvio_party::{PartyChatStatus, PartyMedia, format_party_code, is_valid_party_code, party_invite_link};
pub(crate) use playback_dock::PlaybackDock;

#[derive(Default)]
pub(super) struct Ui {
    session: Option<Session>,
    listener: Option<gpui::Task<()>>,
    corrections: Option<gpui::Task<()>>,
    media: Option<MediaScope>,
    catalog_media: Option<PartyMedia>,
    confirm_change: Option<(String, String, String, MediaScope)>,
    follow_change: Option<(String, String, String)>,
    party_sources: Option<(String, String, String)>,
    local_rate: Option<f32>,
    generation: u64,
    view: View,
    target: Option<PartyMedia>,
    invite_lookup: Option<String>,
    chat: bool,
    ending: bool,
    remove_member: Option<MemberRemoval>,
}

pub(super) fn chat_label(unread: usize) -> String {
    match unread {
        0 => "Chat".into(),
        1..=99 => format!("Chat ({unread})"),
        _ => "Chat (99+)".into(),
    }
}

impl Ui {
    /// A room or an in-progress party transition must take priority over a local launch prompt.
    pub(super) fn blocks_resume_launch(&self) -> bool {
        self.view.room.is_some()
            || self.view.busy
            || self.ending
            || self.party_sources.is_some()
            || self.follow_change.is_some()
            || self.confirm_change.is_some()
    }

    pub(super) fn clear_invite_lookup(&mut self) {
        self.invite_lookup = None;
    }
}

impl Ui {
    pub(super) fn clear_member_removal(&mut self) {
        self.remove_member = None;
    }
}

#[derive(Clone)]
struct MemberRemoval {
    room: String,
    host: String,
    target: String,
}
impl MemberRemoval {
    fn allows(&self, active: &nuvio_party::ActiveParty) -> bool {
        active.connected
            && active.is_host()
            && active.id == self.room
            && active.member_id == self.host
            && self.target != self.host
            && active.member(Some(&self.target)).is_some()
    }
}

impl Player {
    fn confirm_party_removal(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(removal) = a.party.remove_member.take() else {
            return;
        };
        if matches!(a.page, Page::Party)
            && !a.party.chat
            && !a.party.view.busy
            && a.party.view.room.as_ref().is_some_and(|r| removal.allows(r))
        {
            self.party_action(
                Action::RemoveMember {
                    room: removal.room,
                    host: removal.host,
                    target: removal.target,
                },
                cx,
            );
        }
        cx.notify();
    }

    pub(super) fn open_party(&mut self, target: Option<PartyMedia>, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let accounts = self.cloud();
        let desktop = self.app();
        desktop.navigate(Page::Party, true);
        desktop.party.target = target;
        desktop.party.chat = false;
        desktop.party.ending = false;
        desktop.party.remove_member = None;
        if desktop.party.session.is_some() && !desktop.party.view.unavailable {
            cx.notify();
            return;
        }
        let target = desktop.party.target.take();
        self.reset_party();
        self.app().party.target = target;
        let Some(accounts) = accounts else {
            self.app().notice = Some("Sign in with an account to use Watch Party.".into());
            cx.notify();
            return;
        };
        self.job(
            async move { Session::open(accounts, data).await },
            cx,
            Player::attach_party,
        )
    }

    /// The official link opens a review screen, not an automatic join.
    pub(super) fn open_party_invite(&mut self, code: String, cx: &mut Context<Self>) {
        if !is_valid_party_code(&code) {
            return;
        }
        self.open_party(None, cx);
        let a = self.app();
        // Keep the existing room in view. Never replace or leave an active
        // membership just because another invite arrived.
        if a.party.view.room.is_some() {
            cx.notify();
            return;
        }
        a.fields.party_code = code.clone();
        a.fields.focus_on(Field::PartyCode);
        a.party.invite_lookup = Some(code);
        self.maybe_preview_party_invite(cx);
        cx.notify();
    }

    fn maybe_preview_party_invite(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(code) = a.party.invite_lookup.as_ref() else {
            return;
        };
        if !matches!(a.page, Page::Party)
            || a.fields.party_code.as_str() != code
            || a.party.view.unavailable
            || a.party.view.room.is_some()
            || a.party.view.preview_for(code).is_some()
        {
            a.party.invite_lookup = None;
            return;
        }
        if a.party.session.is_none() || a.party.view.busy {
            return;
        }
        if let Some(code) = a.party.invite_lookup.take() {
            // Best effort, once. Errors fall back to the explicit Find action.
            self.party_action(Action::Preview(code), cx);
        }
    }

    fn attach_party(&mut self, mut session: Session, cx: &mut Context<Self>) {
        self.reset_playback_dock();
        let mut updates = session.subscribe();
        self.app().party.view = updates.borrow_and_update().clone();
        let listener = cx.spawn(async move |entity, cx| {
            while updates.changed().await.is_ok() {
                let view = updates.borrow_and_update().clone();
                if entity.update(cx, |v, cx| v.party_view_changed(view, cx)).is_err() {
                    break;
                }
            }
        });
        self.app().party.listener = Some(listener);
        if let Some(mut updates) = session.corrections() {
            let listener = cx.spawn(async move |entity, cx| {
                while let Some(correction) = updates.recv().await {
                    if entity
                        .update(cx, |v, cx| v.apply_party_correction(correction, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            });
            self.app().party.corrections = Some(listener);
        }
        self.app().party.session = Some(session);
        if self.party_dock_chat_open()
            || self
                .desktop
                .as_ref()
                .is_some_and(|a| self.commands.is_none() && matches!(a.page, Page::Party) && a.party.chat)
        {
            self.acknowledge_party_chat();
        }
        self.maybe_preview_party_invite(cx);
        self.party_snapshot();
    }

    fn party_view_changed(&mut self, view: View, cx: &mut Context<Self>) {
        let Some(desktop) = self.desktop.as_mut() else {
            return;
        };
        let party = &mut desktop.party;
        let old = party.view.room.as_ref();
        let new = view.room.as_ref();
        let matched = |room: &nuvio_party::ActiveParty| {
            party
                .media
                .as_ref()
                .is_some_and(|media| room.media.key() == media.key)
        };
        let same_timeline = old.zip(new).is_some_and(|(old, new)| {
            old.id == new.id && old.member_id == new.member_id && old.media.key() == new.media.key()
        });
        let lost = old.is_some_and(matched)
            && (!same_timeline
                || old.is_some_and(|room| room.connected) && new.is_none_or(|room| !room.connected));
        let entered = new.is_some_and(|room| room.connected && matched(room))
            && (!same_timeline || old.is_none_or(|room| !room.connected));
        let old_match = old.is_some_and(matched);
        let pin = new
            .filter(|r| r.connected)
            .map(|r| (r.id.clone(), r.member_id.clone(), r.media.key()));
        let offered = old_match
            && old.zip(new).is_some_and(|(previous, current)| {
                previous.id == current.id
                    && previous.member_id == current.member_id
                    && current.connected
                    && !current.is_host()
                    && previous.media.key() != current.media.key()
                    && public_id(&current.media.meta_id)
                    && current.media.video_id.as_ref().is_none_or(|id| public_id(id))
            });
        if party.follow_change != pin {
            party.follow_change = None;
        }
        if offered {
            party.follow_change = pin.clone();
        }
        let stale_sources = party.party_sources.as_ref().is_some_and(|requested| {
            pin.as_ref() != Some(requested)
                && match &desktop.page {
                    Page::Party => desktop.loading,
                    Page::Streams { meta, video, .. } => {
                        media(meta, Some(video)).is_some_and(|m| m.key() == requested.2)
                    }
                    _ => false,
                }
        });
        if party.party_sources != pin {
            party.party_sources = None;
        }
        let pause = offered
            || same_timeline
                && old.is_some_and(|room| room.connected && !room.can_control())
                && new.is_some_and(|room| !room.connected)
                && lost;
        if lost || entered {
            party.generation = party.generation.wrapping_add(1);
            if let Some(media) = party.media.as_mut() {
                media.generation = party.generation
            }
            self.scrub_ms = None;
        }
        let rate = (!same_timeline && old.is_some())
            .then(|| party.local_rate.take())
            .flatten();
        if old.is_some() && new.is_none() {
            desktop.fields.party_message.clear();
            party.chat = false;
            party.ending = false;
        }
        if party
            .remove_member
            .as_ref()
            .is_some_and(|p| new.is_none_or(|r| !p.allows(r)))
        {
            party.remove_member = None;
        }
        if self.playback_dock.observe(&view) {
            playback_dock::clear_draft(&mut desktop.fields);
        }
        party.view = view;
        if stale_sources {
            desktop.navigate(Page::Party, false);
            desktop.notice = Some("The room changed media. Find its current sources again.".into());
        }
        if let Some(connection) = &self.commands {
            if let Some(rate) = rate
                && let Err(reason) = connection.try_send(Command::Speed(rate.into()))
            {
                self.control_notice = Some((reason, Instant::now()));
            }
            if pause && let Err(reason) = connection.try_send(Command::SetPaused(true)) {
                self.control_notice = Some((reason, Instant::now()));
            }
        }
        self.maybe_preview_party_invite(cx);
        self.party_snapshot();
        cx.notify();
    }

    pub(super) fn set_party_media(&mut self, metadata: &MetaDetails, video: &str) {
        let desktop = self.app();
        let party = &mut desktop.party;
        party.generation = party.generation.wrapping_add(1);
        party.local_rate = None;
        party.catalog_media = media(metadata, Some(video));
        party.confirm_change = None;
        party.media = party.catalog_media.as_ref().map(|m| MediaScope {
            key: m.key(),
            generation: party.generation,
        });
        self.party_snapshot();
    }

    pub(crate) fn clear_party_media(&mut self) {
        self.reset_playback_dock();
        if let Some(a) = self.desktop.as_mut() {
            a.party.media = None;
            a.party.catalog_media = None;
            a.party.confirm_change = None;
            a.party.follow_change = None;
            a.party.local_rate = None;
            if let Some(session) = &a.party.session {
                session.sample(None);
            }
        }
    }

    pub(crate) fn party_snapshot(&self) {
        let Some(party) = self.desktop.as_ref().map(|d| &d.party) else {
            return;
        };
        if let Some((session, scope)) = party.session.as_ref().zip(party.media.as_ref()) {
            let p = &self.output.playback;
            session.sample(Some(LocalPlayback {
                scope: scope.clone(),
                error: self.output.error.is_some(),
                scrubbing: self.scrub_ms.is_some(),
                snapshot: nuvio_party::PlayerSyncSnapshot {
                    position_ms: p.position_ms,
                    duration_ms: p.duration_ms,
                    paused: p.paused,
                    loading: p.loading,
                    ended: p.ended,
                    speed: p.speed,
                },
            }));
        }
    }

    pub(crate) fn party_room_active(&self) -> bool {
        self.desktop.as_ref().is_some_and(|a| a.party.view.room.is_some())
    }

    pub(crate) fn party_timeline_locked(&self) -> bool {
        self.desktop.as_ref().is_some_and(|a| {
            a.party
                .view
                .room
                .as_ref()
                .zip(a.party.media.as_ref())
                .is_some_and(|(room, media)| {
                    room.media.key() == media.key && (!room.can_control() || !room.connected)
                })
        })
    }

    pub(crate) fn party_dispatch(&mut self, command: Command) -> bool {
        let Some(party) = self.desktop.as_ref().map(|d| &d.party) else {
            return false;
        };
        let Some(((room, media), session)) = party
            .view
            .room
            .as_ref()
            .zip(party.media.as_ref())
            .zip(party.session.as_ref())
        else {
            return false;
        };
        if room.media.key() != media.key {
            return false;
        }
        let control = match command {
            Command::Toggle => Control::Toggle,
            Command::SetPaused(paused) => Control::Pause(paused),
            Command::SeekBy(ms) => Control::SeekBy(ms),
            Command::SeekTo(ms) => Control::SeekTo(ms),
            Command::Speed(rate) => Control::Speed(rate as f32),
            Command::StepSpeed(next) => {
                let current = self.output.playback.speed;
                let index = SPEEDS
                    .iter()
                    .position(|v| (*v - current as f64).abs() < 0.0001)
                    .unwrap_or(3);
                let target = if next {
                    (index + 1) % SPEEDS.len()
                } else {
                    (index + SPEEDS.len() - 1) % SPEEDS.len()
                };
                Control::Speed(SPEEDS[target] as f32)
            }
            _ => return false,
        };
        if self.party_timeline_locked() {
            let reason = if room.connected {
                "Only the host can control playback."
            } else {
                "Reconnecting to Watch Party…"
            };
            self.control_notice = Some((reason, Instant::now()));
        } else if session
            .send(Action::timeline(room, media.clone(), control))
            .is_err()
        {
            self.control_notice = Some(("Watch Party is processing another control.", Instant::now()));
        }
        true
    }

    fn apply_party_correction(&mut self, correction: Correction, cx: &mut Context<Self>) {
        let Some(party) = self.desktop.as_ref().map(|d| &d.party) else {
            return;
        };
        if party.media.as_ref() != Some(&correction.scope)
            || party.view.room.as_ref().is_none_or(|room| {
                room.id != correction.room_id
                    || !room.connected
                    || correction
                        .control_member
                        .as_ref()
                        .is_some_and(|member| member != &room.member_id || !room.can_control())
            })
        {
            return;
        }
        if correction
            .effects
            .iter()
            .any(|effect| matches!(effect, nuvio_party::PlayerSyncAction::SetSpeed(_)))
        {
            let current = self.output.playback.speed;
            self.app().party.local_rate.get_or_insert(current);
        }
        let Some(connection) = self.commands.as_ref() else {
            return;
        };
        for effect in correction.effects {
            let command = match effect {
                nuvio_party::PlayerSyncAction::SetPaused(paused) => Command::SetPaused(paused),
                nuvio_party::PlayerSyncAction::SeekTo(ms) => Command::SeekTo(ms),
                nuvio_party::PlayerSyncAction::SetSpeed(rate) => Command::Speed(rate.into()),
                _ => continue,
            };
            if let Err(reason) = connection.try_send(command) {
                self.control_notice = Some((reason, Instant::now()));
                // Change only local playback generation so a stale correction cannot be applied;
                // the worker reinitializes from current party state on the next sample.
                let party = &mut self.app().party;
                party.generation = party.generation.wrapping_add(1);
                if let Some(scope) = party.media.as_mut() {
                    scope.generation = party.generation;
                }
                self.party_snapshot();
                break;
            }
        }
        cx.notify();
    }

    pub(crate) fn reset_party(&mut self) {
        self.reset_playback_dock();
        if let Some(desktop) = self.desktop.as_mut() {
            let rate = desktop.party.local_rate.take();
            desktop.party = Ui::default();
            if let (Some(rate), Some(command)) = (rate, &self.commands) {
                let _ = command.try_send(Command::Speed(rate.into()));
            }
            desktop.fields.party_code.clear();
            desktop.fields.party_message.clear();
        }
    }

    pub(super) fn party_submit(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        match a.fields.focus {
            Some(Field::PartyMessage) if !a.fields.party_message.trim().is_empty() => {
                let text = a.fields.party_message.trim().to_owned();
                if self.party_action(Action::Send(text), cx) {
                    self.app().fields.party_message.clear();
                }
            }
            Some(Field::PartyCode) if is_valid_party_code(&a.fields.party_code) => {
                let code = a.fields.party_code.clone();
                let action = if a
                    .party
                    .view
                    .preview_for(&code)
                    .is_some_and(|p| p.error.is_none() && !p.is_full())
                {
                    Action::Join(code)
                } else {
                    Action::Preview(code)
                };
                self.party_action(action, cx);
            }
            _ => {}
        }
    }

    pub(super) fn acknowledge_party_chat(&mut self) {
        let Some(p) = self.desktop.as_ref().map(|a| &a.party) else {
            return;
        };
        let (Some(room), Some(session)) = (p.view.room.as_ref(), p.session.as_ref()) else {
            return;
        };
        if !p.view.unavailable && p.view.unread != 0 {
            let _ = session.send(Action::MarkChatRead {
                room: room.id.clone(),
                member: room.member_id.clone(),
            });
        }
    }

    fn party_action(&mut self, action: Action, cx: &mut Context<Self>) -> bool {
        let a = self.app();
        if a.party.view.busy || a.party.view.unavailable {
            return false;
        }
        let Some(session) = a.party.session.as_ref() else {
            return false;
        };
        match session.send(action) {
            Ok(()) => {
                a.party.view.busy = true;
                a.notice = None;
                cx.notify();
                true
            }
            Err(error) => {
                a.notice = Some(error);
                cx.notify();
                false
            }
        }
    }

    fn resolve_party_title(&mut self, party_id: String, target: PartyMedia, cx: &mut Context<Self>) {
        if !public_id(&target.meta_id) || target.video_id.as_ref().is_some_and(|id| !public_id(id)) {
            self.app().notice = Some("This room does not contain a public catalog title ID.".into());
            cx.notify();
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let key = target.key();
        let Some(pin) = self
            .app()
            .party
            .view
            .room
            .as_ref()
            .filter(|r| r.connected && r.id == party_id && r.media.key() == key)
            .map(|r| (r.id.clone(), r.member_id.clone(), r.media.key()))
        else {
            return;
        };
        self.app().party.party_sources = Some(pin.clone());
        let same_key = key.clone();
        self.job(
            async move {
                let metadata = Arc::new(data.meta(&target.meta_type, &target.meta_id).await?);
                let video = if target.meta_type == "series" {
                    metadata
                        .videos
                        .iter()
                        .find(|local| {
                            local.available
                                && local.season == target.season
                                && local.episode == target.episode
                                && target.video_id.as_ref().is_none_or(|id| id == &local.id)
                        })
                        .or_else(|| {
                            metadata.videos.iter().find(|local| {
                                local.available
                                    && local.season == target.season
                                    && local.episode == target.episode
                                    && target.season.is_some()
                                    && target.episode.is_some()
                            })
                        })
                        .map(|local| local.id.clone())
                        .ok_or("That party episode is not available from your current metadata providers.")?
                } else {
                    metadata
                        .default_video_id
                        .clone()
                        .unwrap_or_else(|| metadata.id.clone())
                };
                let local = media(&metadata, Some(&video))
                    .ok_or("That title cannot be resolved from your current metadata providers.")?;
                if local.key() != same_key {
                    return Err("Your metadata provider returned a different title or episode.".into());
                }
                let (rows, failures) = data.streams(&metadata, &video).await?;
                let appearance = data.stream_appearance().ok();
                Ok((metadata, video, rows, failures, appearance))
            },
            cx,
            move |v, (meta, video, rows, failures, appearance), _| {
                let a = v.app();
                if a.party.view.room.as_ref().is_none_or(|room| {
                    !room.connected
                        || room.id != party_id
                        || room.member_id != pin.1
                        || room.media.key() != key
                }) || a.party.party_sources.as_ref() != Some(&pin)
                {
                    a.notice = Some("The party changed titles. Open its current title instead.".into());
                    return;
                }
                a.native_settings.stream_appearance = appearance;
                a.stream_filter = None;
                a.stream_menu = None;
                a.navigate(Page::Streams { meta, video, rows }, true);
                if failures > 0 {
                    a.notice = Some(format!("{failures} stream providers could not be reached."));
                }
            },
        );
    }

    fn party_replacement(&self) -> Option<(String, String, String, MediaScope, PartyMedia)> {
        let party = &self.desktop.as_ref()?.party;
        let room = party.view.room.as_ref()?;
        let (local, target) = party.media.as_ref().zip(party.catalog_media.as_ref())?;
        (self.commands.is_some()
            && self.output.error.is_none()
            && !self.output.playback.loading
            && !self.output.playback.ended
            && self.output.playback.duration_ms > 0
            && room.connected
            && room.is_host()
            && room.can_control()
            && !party.view.busy
            && local.key != room.media.key()
            && crate::services::party::catalog_replacement(target))
        .then(|| {
            (
                room.id.clone(),
                room.member_id.clone(),
                room.media.key(),
                local.clone(),
                target.clone(),
            )
        })
    }

    pub(crate) fn party_media_prompt(&self, cx: &Context<Self>) -> Option<Div> {
        let party = &self.desktop.as_ref()?.party;
        let panel = || {
            col()
                .absolute()
                .top(px(85.))
                .right(px(24.))
                .max_w(px(360.))
                .gap_2()
                .p_3()
                .rounded_md()
                .bg(gpui::rgba(0x16161ef5))
        };
        if party.follow_change.is_some() {
            return Some(
                panel()
                    .child(heading("The room changed what’s playing"))
                    .child(button("party-follow", "Watch with party", cx, |v, cx| {
                        let a = v.app();
                        let found = a
                            .party
                            .view
                            .room
                            .as_ref()
                            .filter(|r| {
                                r.connected
                                    && a.data.is_some()
                                    && a.party.follow_change.as_ref().is_some_and(|(id, member, key)| {
                                        id == &r.id && member == &r.member_id && key == &r.media.key()
                                    })
                            })
                            .map(|r| (r.id.clone(), r.media.clone()));
                        if let Some((id, target)) = found {
                            v.stop(cx);
                            v.restore_player_fullscreen(cx);
                            v.app().navigate(Page::Party, false);
                            v.resolve_party_title(id, target, cx);
                        }
                    }))
                    .child(button("party-stay", "Stay here", cx, |v, cx| {
                        v.app().party.follow_change = None;
                        cx.notify();
                    })),
            );
        }
        let (room, member, previous, local, target) = self.party_replacement()?;
        let pin = (room, member, previous, local);
        let body = panel().child(visible(&target.title, 150));
        if party.confirm_change.as_ref() != Some(&pin) {
            return Some(body.child(button(
                "party-propose-switch",
                "Switch room to this title",
                cx,
                move |v, cx| {
                    v.app().party.confirm_change = Some(pin.clone());
                    cx.notify();
                },
            )));
        }
        Some(
            body.child(heading("Switch what the room is watching?"))
                .child(muted("Members will choose their own playback source."))
                .child(button("party-confirm-switch", "Switch", cx, |v, cx| {
                    let prior = v.app().party.confirm_change.take();
                    if let Some((room, member, previous, local, target)) = v.party_replacement()
                        && prior == Some((room.clone(), member.clone(), previous.clone(), local.clone()))
                    {
                        v.party_snapshot();
                        v.party_action(
                            Action::ReplaceMedia {
                                room,
                                member,
                                previous,
                                local,
                                target: Box::new(target),
                            },
                            cx,
                        );
                    }
                    cx.notify();
                }))
                .child(button("party-cancel-switch", "Cancel", cx, |v, cx| {
                    v.app().party.confirm_change = None;
                    cx.notify();
                })),
        )
    }

    fn copy_party_link(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let (Some(session), Some(room)) = (&a.party.session, &a.party.view.room) else {
            return;
        };
        let code = nuvio_party::normalize_party_code(&room.code);
        if is_valid_party_code(&code) {
            cx.write_to_clipboard(ClipboardItem::new_string(party_invite_link(
                &code,
                session.custom_server,
            )));
            a.notice = Some("Invite link copied.".into());
            cx.notify();
        }
    }
}

pub(super) fn stream_action(
    m: &Arc<MetaDetails>,
    video: &str,
    binding: Option<super::streams::BoundRow>,
    cx: &Context<Player>,
) -> impl IntoElement {
    col().when_some(media(m, Some(video)), |c, _| {
        c.child(button("party-with-title", "Watch Party", cx, move |v, cx| {
            let Some(binding) = &binding else { return };
            let Some((meta, video, _)) = binding.current(v.app(), true) else {
                return;
            };
            if let Some(target) = media(meta, Some(video)) {
                v.open_party(Some(target), cx)
            }
        }))
    })
}

fn visible(text: &str, max: usize) -> String {
    text.chars()
        .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'))
        .take(max)
        .collect()
}

pub(super) fn render(a: &Desktop, cx: &Context<Player>) -> Div {
    let p = &a.party;
    let mut body = col().w_full().max_w(px(580.)).p_6().child(heading("Watch Party"));
    if let Some(error) = p.view.error {
        body = body.child(muted(error));
    }
    if a.loading || p.view.busy {
        body = body.child(muted("Connecting…"));
    }
    if p.session.is_none() || p.view.unavailable {
        return body;
    }
    if let Some(room) = &p.view.room {
        body = body
            .child(heading(visible(&room.media.title, 150)))
            .when_some(room.media.episode_title.as_ref(), |p, e| {
                p.child(muted(visible(e, 150)))
            })
            .child(muted(if room.connected {
                "Connected"
            } else {
                "Reconnecting…"
            }))
            .child(
                row()
                    .child(button("party-overview-tab", "Overview", cx, |v, cx| {
                        v.app().party.chat = false;
                        cx.notify()
                    }))
                    .child(button(
                        "party-chat-tab",
                        chat_label(p.view.unread),
                        cx,
                        |v, cx| {
                            v.app().party.chat = true;
                            v.app().party.remove_member = None;
                            v.acknowledge_party_chat();
                            cx.notify()
                        },
                    )),
            );
        if p.chat {
            for (i, message) in p.view.messages.iter().rev().take(60).rev().enumerate() {
                let sender = if message.mine {
                    "You".into()
                } else {
                    visible(&message.name, 40)
                };
                let mut line = col()
                    .gap_1()
                    .child(muted(sender))
                    .child(visible(&message.body, 500));
                match message.status {
                    PartyChatStatus::Failed => {
                        let key = message.key.clone();
                        line = line.child(button(("party-chat-retry", i), "Retry", cx, move |v, cx| {
                            v.party_action(Action::Retry(key.clone()), cx);
                        }));
                    }
                    PartyChatStatus::Sending => line = line.child(muted("Sending…")),
                    PartyChatStatus::Sent => {}
                }
                body = body.child(line);
            }
            return body
                .child(input(Field::PartyMessage, "party-message", "Message", a, cx))
                .when(
                    !a.fields.party_message.trim().is_empty() && !p.view.busy,
                    |body| {
                        body.child(button("party-send", "Send", cx, |v, cx| {
                            let text = v.app().fields.party_message.trim().to_owned();
                            if v.party_action(Action::Send(text), cx) {
                                v.app().fields.party_message.clear();
                            }
                        }))
                    },
                );
        }
        let code = format_party_code(&room.code);
        body = body.child(row().child(code).child(button(
            "party-copy",
            "Copy invite link",
            cx,
            Player::copy_party_link,
        )));
        if matches!(room.media.meta_type.as_str(), "movie" | "series") && !room.media.meta_id.is_empty() {
            let target = room.media.clone();
            let party_id = room.id.clone();
            body = body.child(button("party-title", "Find sources", cx, move |v, cx| {
                v.resolve_party_title(party_id.clone(), target.clone(), cx)
            }));
        }
        body = body.child(muted(format!(
            "Members · {}/{}",
            room.members.len(),
            room.max_members.max(0)
        )));
        for (index, member) in room.members.iter().take(40).enumerate() {
            let suffix = if Some(member.id.as_str()) == room.host_member_id.as_deref() {
                " · Host"
            } else {
                ""
            };
            let display = visible(&member.display_name, 40);
            let name = format!("{display}{suffix}");
            let removal = MemberRemoval {
                room: room.id.clone(),
                host: room.member_id.clone(),
                target: member.id.clone(),
            };
            if !room.connected || !room.is_host() || !removal.allows(room) || p.view.busy || p.ending {
                body = body.child(name);
            } else if p.remove_member.as_ref().is_some_and(|active| {
                active.room == removal.room && active.host == removal.host && active.target == removal.target
            }) {
                let cancel = button("party-remove-cancel", "Cancel", cx, |v, cx| {
                    v.app().party.remove_member = None;
                    cx.notify();
                });
                let confirm = button(
                    "party-remove-confirm",
                    "Remove member",
                    cx,
                    Player::confirm_party_removal,
                );
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let cancel = cancel.relative().child(tests::removal_fixture::mark("cancel"));
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let confirm = confirm.relative().child(tests::removal_fixture::mark("confirm"));
                body = body.child(
                    col()
                        .child(format!("Remove {display} from the party?"))
                        .child(row().child(cancel).child(confirm)),
                );
            } else if p.remove_member.is_none() {
                let label = format!("Remove {display}…");
                let remove = button(("party-member-remove", index), label, cx, move |v, cx| {
                    let a = v.app();
                    if matches!(a.page, Page::Party)
                        && !a.party.chat
                        && !a.party.ending
                        && !a.party.view.busy
                        && a.party.view.room.as_ref().is_some_and(|r| removal.allows(r))
                    {
                        a.party.remove_member = Some(removal.clone());
                        cx.notify();
                    }
                });
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let remove = remove.relative().child(tests::removal_fixture::mark("remove"));
                body = body.child(row().child(name).child(remove));
            } else {
                body = body.child(name);
            }
        }
        if room.is_host() && p.ending {
            return body.child(muted("End the party for everyone?")).child(
                row()
                    .child(button("party-keep", "Cancel", cx, |v, cx| {
                        v.app().party.ending = false;
                        cx.notify()
                    }))
                    .child(button("party-end-confirm", "End party", cx, |v, cx| {
                        v.party_action(Action::End, cx);
                    })),
            );
        }
        if room.is_host() {
            let enabled = room.host_only;
            body = body
                .child(button(
                    "party-host-only",
                    if enabled {
                        "Host controls only: On"
                    } else {
                        "Host controls only: Off"
                    },
                    cx,
                    move |v, cx| {
                        v.party_action(Action::HostOnly(!enabled), cx);
                    },
                ))
                .child(button("party-end", "End party…", cx, |v, cx| {
                    v.app().party.ending = true;
                    v.app().party.remove_member = None;
                    cx.notify()
                }));
        }
        return body.child(button("party-leave", "Leave party", cx, |v, cx| {
            v.party_action(Action::Leave, cx);
        }));
    }
    if let Some(media) = &p.target {
        let selected = media.clone();
        body = body
            .child(muted(format!("Start a party for {}", visible(&media.title, 150))))
            .child(button("party-create", "Create party", cx, move |v, cx| {
                v.party_action(Action::Create(Box::new(selected.clone())), cx);
            }));
    }
    let code = &a.fields.party_code;
    body = body.child(input(
        Field::PartyCode,
        "party-code",
        "Enter six-character code",
        a,
        cx,
    ));
    if let Some(preview) = p.view.preview_for(code) {
        if let Some(media) = &preview.media {
            body = body.child(visible(&media.title, 150));
        }
        if let Some(host) = &preview.host {
            body = body.child(muted(format!("Hosted by {}", visible(&host.display_name, 40))));
        }
        body = body.child(muted(format!(
            "Members · {}/{}",
            preview.members.max(0),
            preview.max_members.max(0)
        )));
        if preview.error.is_none() && !preview.is_full() && !p.view.busy {
            let code = code.to_owned();
            return body.child(button("party-join", "Join party", cx, move |v, cx| {
                v.party_action(Action::Join(code.clone()), cx);
            }));
        }
    }
    if is_valid_party_code(code) && !p.view.busy {
        let code = code.to_owned();
        body = body.child(button("party-preview", "Find party", cx, move |v, cx| {
            v.party_action(Action::Preview(code.clone()), cx);
        }));
    }
    body
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod tests {
    pub(in crate::desktop::party) mod removal_fixture {
        include!("party_remove_member_fixture.rs");
    }

    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, px, size};

    pub(super) fn route<R>(
        app: &mut HeadlessAppContext,
        window: WindowHandle<Player>,
        f: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(window.into(), |root, _, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, f)
        })
        .unwrap()
    }

    #[track_caller]
    pub(super) fn wait(
        app: &mut HeadlessAppContext,
        window: WindowHandle<Player>,
        predicate: impl Fn(&Player) -> bool,
    ) {
        let started = Instant::now();
        loop {
            app.run_until_parked();
            if route(app, window, |v, _| predicate(v)) {
                return;
            }
            if started.elapsed() >= Duration::from_secs(8) {
                let state = route(app, window, |v, _| {
                    let room = v.desktop.as_ref().and_then(|d| d.party.view.room.as_ref());
                    let p = &v.output.playback;
                    (
                        room.map(|r| (r.connected, r.is_host())),
                        p.paused,
                        p.position_ms,
                        p.duration_ms,
                        p.speed,
                        v.output.frame.is_some(),
                        v.output.error.is_some(),
                    )
                });
                panic!("Party fixture timed out: {state:?}");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn keys(app: &mut HeadlessAppContext, window: WindowHandle<Player>, strokes: &[&'static str]) {
        app.update_window(window.into(), |_, w, cx| {
            w.draw(cx).clear(cx);
            for stroke in strokes {
                w.dispatch_keystroke(gpui::Keystroke::parse(stroke).unwrap(), cx);
            }
        })
        .unwrap();
    }

    mod invite_fixture {
        include!("party_invite_fixture.rs");
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts and disposable database"]
    fn real_desktop_watch_party_lobby() {
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let (session, repo, token, mut requests) = {
            let _rt = rt().enter();
            crate::services::party::tests::fixture()
        };
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), |w, cx| cx.new(|cx| Player::new(w, cx)))
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        route(&mut app, win, |v, cx| {
            let mut a = Desktop::new();
            a.navigate(Page::Party, false);
            a.fields.focus_on(Field::PartyCode);
            v.desktop = Some(a);
            v.attach_party(session, cx);
        });
        wait(&mut app, win, |v| !v.desktop.as_ref().unwrap().party.view.busy);
        keys(&mut app, win, &["a", "b", "c", "2", "3", "4", "enter"]);
        wait(&mut app, win, |v| {
            v.desktop
                .as_ref()
                .unwrap()
                .party
                .view
                .preview_for("ABC234")
                .is_some()
        });
        keys(&mut app, win, &["enter"]);
        wait(&mut app, win, |v| {
            v.desktop
                .as_ref()
                .unwrap()
                .party
                .view
                .room
                .as_ref()
                .is_some_and(|p| p.connected)
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        let image = app.capture_screenshot(win.into()).unwrap();
        assert_eq!(image.dimensions(), (1024, 576));
        assert!(image.pixels().any(|p| p.0[0] > 180));
        image.save(base.join("party-overview.png")).unwrap();
        route(&mut app, win, |v, cx| {
            v.app().party.chat = true;
            v.app().fields.focus_on(Field::PartyMessage);
            cx.notify();
        });
        keys(&mut app, win, &["h", "i", "enter"]);
        wait(&mut app, win, |v| {
            v.desktop
                .as_ref()
                .unwrap()
                .party
                .view
                .messages
                .iter()
                .any(|m| m.body == "hi" && m.is_sent())
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("party-chat.png"))
            .unwrap();
        route(&mut app, win, |v, _| v.reset_party());
        assert!(token.lock().unwrap().is_none());
        rt().block_on(async {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
            while repo.snapshot().await.state.party.is_some() {
                assert!(tokio::time::Instant::now() < deadline);
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        });
        assert!(
            std::iter::from_fn(|| requests.try_recv().ok())
                .any(|(op, body)| op == "join" && body["p_profile_index"] == 2)
        );
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with Vulkan/real fonts and disposable database"]
    fn real_desktop_watch_party_two_client_playback() {
        let scratch =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        // Only generated media, loaded independently by both native players. Its source is not
        // part of the room state or the local broker's message payload.
        let clip = scratch.join("clip.mp4");
        let (host_session, follower_session, bus, mut calls) = {
            let _guard = rt().enter();
            crate::services::party::tests::two_player_fixture()
        };
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let host = app
            .open_window(size(px(1024.), px(576.)), |w, cx| cx.new(|cx| Player::new(w, cx)))
            .unwrap();
        let follower = app
            .open_window(size(px(1024.), px(576.)), |w, cx| cx.new(|cx| Player::new(w, cx)))
            .unwrap();
        let title = MetaDetails {
            kind: "movie".into(),
            id: "tt1".into(),
            name: "Fixture Movie".into(),
            videos: vec![nuvio_core::meta::MetaVideo {
                id: "tt1".into(),
                title: "Movie source entry".into(),
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        for (window, session) in [(host, host_session), (follower, follower_session)] {
            app.simulate_window_scale_factor_change(window.into(), 1.);
            app.update_window(window.into(), |root, w, cx| {
                root.downcast::<Player>().ok().unwrap().update(cx, |p, cx| {
                    let mut desktop = Desktop::new();
                    desktop.input_handles = Some(crate::desktop::focus::Inputs::new(w, cx));
                    desktop.navigate(Page::Party, false);
                    p.desktop = Some(desktop);
                    p.attach_party(session, cx);
                });
            })
            .unwrap();
            wait(&mut app, window, |p| !p.desktop.as_ref().unwrap().party.view.busy);
        }
        let owner = |p: &Player| {
            p.desktop
                .as_ref()
                .unwrap()
                .party
                .view
                .room
                .as_ref()
                .is_some_and(|room| room.connected && room.is_host())
        };
        let visitor = |p: &Player| {
            p.desktop
                .as_ref()
                .unwrap()
                .party
                .view
                .room
                .as_ref()
                .is_some_and(|room| room.connected && !room.can_control())
        };
        route(&mut app, host, |p, cx| {
            assert!(p.party_action(Action::Create(Box::new(media(&title, None).unwrap())), cx))
        });
        wait(&mut app, host, owner);
        route(&mut app, follower, |p, cx| {
            assert!(p.party_action(Action::Preview("ABC234".into()), cx))
        });
        wait(&mut app, follower, |p| {
            let party = &p.desktop.as_ref().unwrap().party;
            !party.view.busy && party.view.preview_for("ABC234").is_some()
        });
        route(&mut app, follower, |p, cx| {
            assert!(p.party_action(Action::Join("ABC234".into()), cx))
        });
        wait(&mut app, follower, visitor);
        for window in [host, follower] {
            route(&mut app, window, |p, cx| {
                p.open_config(
                    nuvio_core::PlayerInitConfig {
                        source_url: clip.to_string_lossy().into_owned(),
                        ..Default::default()
                    },
                    title.name.clone(),
                    cx,
                );
                p.set_party_media(&title, "tt1");
            });
            wait(&mut app, window, |p| {
                p.output.frame.is_some() && p.output.playback.duration_ms >= 100_000
            });
        }
        wait(&mut app, follower, |p| {
            p.output.playback.position_ms > 300 && !p.output.playback.paused
        });
        route(&mut app, host, |p, cx| {
            p.send(Command::SetPaused(true));
            p.interact(cx);
        });
        wait(&mut app, host, |p| p.output.playback.paused);
        wait(&mut app, follower, |p| p.output.playback.paused);
        route(&mut app, host, |p, cx| {
            p.send(Command::SeekTo(18_000));
            p.interact(cx);
        });
        for window in [host, follower] {
            wait(&mut app, window, |p| {
                p.output.playback.paused && (p.output.playback.position_ms - 18_000).abs() < 600
            });
        }
        let before_dock: Vec<_> = std::iter::from_fn(|| calls.try_recv().ok()).collect();
        route(&mut app, host, |p, cx| {
            assert!(p.party_action(Action::Send("Synthetic unread while watching".into()), cx));
        });
        wait(&mut app, follower, |p| {
            p.desktop.as_ref().unwrap().party.view.unread == 1
        });
        let chat_requests: Vec<_> = std::iter::from_fn(|| calls.try_recv().ok()).collect();
        assert_eq!(
            chat_requests
                .iter()
                .filter(|(op, _)| op == "send_message")
                .count(),
            1
        );
        playback_dock::test_support::exercise(&mut app, follower, &scratch);
        let after_dock: Vec<_> = std::iter::from_fn(|| calls.try_recv().ok()).collect();
        assert!(!after_dock.iter().any(|(op, _)| matches!(
            op.as_str(),
            "join" | "create" | "leave" | "end" | "preview" | "enabled" | "send_message" | "list_messages"
        )));
        playback_dock::test_support::exercise_compose(&mut app, follower, &scratch);
        wait(&mut app, host, |p| {
            p.desktop
                .as_ref()
                .unwrap()
                .party
                .view
                .messages
                .iter()
                .any(|message| !message.mine && message.body == playback_dock::test_support::CHAT_PROOF)
        });
        playback_dock::test_support::prove_peer_render(&mut app, host, &scratch);
        let sent: Vec<_> = std::iter::from_fn(|| calls.try_recv().ok())
            .filter(|(op, _)| op == "send_message")
            .collect();
        assert_eq!(
            sent.len(),
            1,
            "only the explicit composer submit crosses the RPC boundary"
        );
        assert_eq!(sent[0].1["p_body"], playback_dock::test_support::CHAT_PROOF);
        assert_eq!(sent[0].1["p_device_id"], "fixture-follower-device");
        let before = bus
            .playback_states()
            .iter()
            .rfind(|(_, s)| s["member_id"] == "fixture-host")
            .unwrap()
            .1["seq"]
            .clone();
        route(&mut app, follower, |p, cx| {
            assert!(p.party_timeline_locked());
            for command in [
                Command::Toggle,
                Command::SetPaused(false),
                Command::SeekTo(70_000),
                Command::Speed(4.),
            ] {
                p.send(command);
            }
            assert_eq!(p.control_notice.unwrap().0, "Only the host can control playback.");
            p.interact(cx);
        });
        let until = Instant::now() + Duration::from_millis(650);
        while Instant::now() < until {
            app.run_until_parked();
            std::thread::sleep(Duration::from_millis(20));
        }
        let records = bus.playback_states();
        assert!(
            records
                .iter()
                .all(|(_, state)| state["member_id"] != "fixture-follower"),
            "follower never authors room playback"
        );
        assert_eq!(
            records
                .iter()
                .rfind(|(_, s)| s["member_id"] == "fixture-host")
                .unwrap()
                .1["seq"],
            before
        );
        for window in [host, follower] {
            assert!(route(&mut app, window, |p, _| p.output.playback.paused
                && (p.output.playback.position_ms - 18_000).abs() < 600));
        }

        route(&mut app, host, |p, cx| {
            p.send(Command::SetPaused(false));
            p.interact(cx);
        });
        wait(&mut app, follower, |p| {
            !p.output.playback.paused && p.output.playback.position_ms > 18_200
        });
        bus.connection("fixture-follower", false);
        wait(&mut app, follower, |p| {
            p.output.playback.paused
                && p.desktop
                    .as_ref()
                    .unwrap()
                    .party
                    .view
                    .room
                    .as_ref()
                    .is_some_and(|room| !room.connected)
        });
        route(&mut app, host, |p, cx| {
            p.send(Command::SeekTo(38_000));
            p.interact(cx);
        });
        wait(&mut app, host, |p| {
            (p.output.playback.position_ms - 38_000).abs() < 1_000
        });
        bus.connection("fixture-follower", true);
        wait(&mut app, follower, |p| {
            visitor(p) && !p.output.playback.paused && p.output.playback.position_ms >= 37_000
        });
        route(&mut app, host, |p, cx| {
            p.send(Command::Speed(1.5));
            p.interact(cx);
        });
        wait(&mut app, follower, |p| {
            (p.output.playback.speed - 1.5).abs() < 0.02
        });
        app.update_window(follower.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(follower.into())
            .unwrap()
            .save(scratch.join("party-following.png"))
            .unwrap();

        // A connected follower cannot author the new title. The host already has
        // independently selected and decoded that title before publishing.
        let replacement = MetaDetails {
            kind: "series".into(),
            id: "tt2".into(),
            name: "Synthetic show".into(),
            videos: vec![nuvio_core::meta::MetaVideo {
                id: "tt2:1:2".into(),
                title: "Synthetic episode".into(),
                available: true,
                season: Some(1),
                episode: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        };
        let target = media(&replacement, Some("tt2:1:2")).unwrap();
        route(&mut app, follower, |p, cx| {
            let a = p.app();
            let room = a.party.view.room.as_ref().unwrap();
            let request = Action::ReplaceMedia {
                room: room.id.clone(),
                member: room.member_id.clone(),
                previous: room.media.key(),
                local: a.party.media.clone().unwrap(),
                target: Box::new(target.clone()),
            };
            assert!(p.party_action(request, cx));
        });
        wait(&mut app, follower, |p| {
            p.desktop.as_ref().unwrap().party.view.error.is_some()
        });
        route(&mut app, host, |p, cx| {
            p.open_config(
                nuvio_core::PlayerInitConfig {
                    source_url: clip.to_string_lossy().into(),
                    initial_position_ms: 7_000,
                    play_when_ready: false,
                    ..Default::default()
                },
                replacement.name.clone(),
                cx,
            );
            p.set_party_media(&replacement, "tt2:1:2");
        });
        wait(&mut app, host, |p| {
            p.party_replacement().is_some()
                && p.output.playback.paused
                && p.output.frame.is_some()
                && p.output.playback.position_ms >= 6_800
        });
        route(&mut app, host, |p, cx| {
            let (room, member, previous, local, target) = p.party_replacement().unwrap();
            p.party_snapshot();
            assert!(p.party_action(
                Action::ReplaceMedia {
                    room,
                    member,
                    previous,
                    local,
                    target: Box::new(target)
                },
                cx
            ));
        });
        wait(&mut app, follower, |p| {
            p.desktop.as_ref().unwrap().party.follow_change.is_some() && p.output.playback.paused
        });
        // No decoder is opened by a room event. Use the generated media to exercise
        // subsequent explicitly selected replacement and actual libmpv synchronization.
        assert!(route(&mut app, follower, |p, _| p.output.playback.position_ms > 25_000));
        route(&mut app, follower, |p, cx| {
            p.open_config(
                nuvio_core::PlayerInitConfig {
                    source_url: clip.to_string_lossy().into(),
                    ..Default::default()
                },
                replacement.name.clone(),
                cx,
            );
            p.set_party_media(&replacement, "tt2:1:2");
        });
        wait(&mut app, follower, |p| {
            p.output.frame.is_some()
                && p.output.playback.paused
                && (p.output.playback.position_ms - 7_000).abs() < 800
        });
        // A movie with an embedded playable video can replace the episode
        // too. Its public room identity must stay movie-shaped, not episode-shaped.
        route(&mut app, host, |p, cx| {
            p.open_config(
                nuvio_core::PlayerInitConfig {
                    source_url: clip.to_string_lossy().into(),
                    initial_position_ms: 11_000,
                    play_when_ready: false,
                    ..Default::default()
                },
                title.name.clone(),
                cx,
            );
            p.set_party_media(&title, "tt1");
        });
        wait(&mut app, host, |p| {
            p.party_replacement().is_some()
                && p.output.playback.paused
                && p.output.frame.is_some()
                && p.output.playback.position_ms >= 10_800
        });
        route(&mut app, host, |p, cx| {
            let (room, member, previous, local, target) = p.party_replacement().unwrap();
            assert_eq!(target.kind, "movie");
            assert!(target.video_id.is_none());
            p.party_snapshot();
            assert!(p.party_action(
                Action::ReplaceMedia {
                    room,
                    member,
                    previous,
                    local,
                    target: Box::new(target),
                },
                cx
            ));
        });
        wait(&mut app, follower, |p| {
            p.desktop
                .as_ref()
                .unwrap()
                .party
                .view
                .room
                .as_ref()
                .is_some_and(|room| room.media.kind == "movie" && room.media.meta_id == title.id)
        });
        playback_dock::test_support::type_unsent_draft(&mut app, follower);
        route(&mut app, follower, |p, cx| {
            assert!(p.party_action(Action::Leave, cx))
        });
        wait(&mut app, follower, |p| {
            !p.party_room_active()
                && (p.output.playback.speed - 1.).abs() < 0.02
                && p.desktop
                    .as_ref()
                    .unwrap()
                    .fields
                    .playback_party_message
                    .is_empty()
                && !p.party_dock_open()
        });
        assert!(route(&mut app, host, |p, _| owner(p)));
        rt().block_on(async {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
            while bus.joined("fixture-follower") {
                assert!(tokio::time::Instant::now() < deadline);
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        });
        let mut seen: Vec<_> = before_dock;
        seen.extend(after_dock);
        seen.extend(std::iter::from_fn(|| calls.try_recv().ok()));
        let transitions = seen
            .iter()
            .filter(|(op, body)| op == "update" && body["p_media"].is_object())
            .collect::<Vec<_>>();
        assert_eq!(transitions.len(), 2);
        for (_, payload) in &transitions {
            assert_eq!(payload["p_device_id"], "fixture-host-device");
            assert!(payload["p_media"].get("source").is_none());
        }
        assert_eq!(transitions[0].1["p_media"]["video_id"], "tt2:1:2");
        let movie = &transitions[1].1["p_media"];
        assert_eq!(movie["type"], "movie");
        assert_eq!(movie["meta_id"], "tt1");
        for field in ["video_id", "season", "episode"] {
            assert!(movie.get(field).is_none());
        }
        assert!(
            seen.iter()
                .any(|(op, body)| op == "leave" && body["p_device_id"] == "fixture-follower-device")
        );
        assert!(
            seen.iter()
                .all(|(_, body)| !body.to_string().contains("clip.mp4")),
            "the actual source must never reach Watch Party"
        );
        playback_dock::test_support::type_unsent_draft(&mut app, host);
        route(&mut app, host, |p, cx| {
            // Account/profile replacement calls this exact local teardown.
            p.reset_party();
            assert!(p.app().fields.playback_party_message.is_empty());
            p.stop(cx);
        });
        route(&mut app, follower, |p, cx| {
            p.stop(cx);
            p.reset_party();
        });
    }
}
