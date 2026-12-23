//! Streams that open in another player: by themselves when the profile prefers one, or from the menu
//! of a stream.
use super::*;
use crate::services::external_player::{Opened, Preference, Which};

impl Player {
    /// Reads which players there are, for the menu of a stream.
    pub(super) fn read_external_players(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let profile = data.profile;
        let reading = rt().spawn_blocking(move || data.external_preference());
        cx.spawn(async move |this, cx| {
            let Ok(Ok(found)) = reading.await else { return };
            let _ = this.update(cx, |v, cx| {
                let Some(a) = v.desktop.as_mut() else { return };
                if a.data.as_ref().is_some_and(|data| data.profile == profile) && a.external != found {
                    a.external = found;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// `onStreamActionOpen`: the player the profile does not prefer.
    pub(super) fn open_in_other_player(&mut self, binding: &streams::BoundRow, cx: &mut Context<Self>) {
        let a = self.app();
        a.stream_page.asked = Some(if a.external.on {
            Which::Here
        } else {
            Which::Outside
        });
        self.play_visible_stream(binding, cx);
        self.app().stream_page.asked = None;
    }

    /// The other player was asked to open the stream.
    pub(super) fn opened_outside(
        &mut self,
        opened: Opened,
        lease: Option<services::usenet::Lease>,
        cx: &mut Context<Self>,
    ) {
        self.clear_auto_stream();
        let a = self.app();
        a.stream_page.step = None;
        match opened {
            Opened::Opened => {
                // The engine serves the stream for as long as this is kept.
                a.external_lease = lease;
                a.home.continue_resume = None;
                if matches!(a.page, Page::Streams { .. }) && !a.back.is_empty() {
                    self.back_screen(cx);
                }
            }
            Opened::NotConfigured => {}
            Opened::NoPlayerAvailable | Opened::Failed => {
                let failed = crate::locale::resource(cx, "external_player_failed", "");
                a.notice = Some(failed.into());
            }
        }
        cx.notify();
    }
}

/// `streams_open_external_player` or its opposite, when the player can open the stream.
pub(super) fn menu_text(row: &StreamItem, preference: &Preference) -> Option<&'static str> {
    // Only an address of a web page, nothing to play.
    let web_page = !row.is_usenet()
        && row.url.as_deref().is_none_or(|url| url.trim().is_empty())
        && row.info_hash.as_deref().is_none_or(|hash| hash.trim().is_empty())
        && row.client_resolve.is_none()
        && row.external_open_url().is_some();
    (preference.can_open(row) && !web_page).then_some(if preference.on {
        "streams_open_internal_player"
    } else {
        "streams_open_external_player"
    })
}
