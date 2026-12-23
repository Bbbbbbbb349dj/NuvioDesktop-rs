use super::view::{button, col, heading, row};
use super::*;
use gpui::{Div, px};
use nuvio_core::addons::AddonManifest;

pub(super) fn consent(m: &Arc<AddonManifest>, accepted: bool, cx: &Context<Player>) -> Div {
    let manifest = m.clone();
    let mut actions = row().child(button("decline-tracking", "Cancel", cx, |v, cx| {
        v.back_screen(cx)
    }));
    if accepted {
        actions = actions.child(button("accept-tracking", "Install", cx, move |v, cx| {
            v.consent_install(manifest.clone(), cx)
        }))
    }
    col()
        .max_w(px(560.))
        .p_6()
        .child(heading("Tracking addon"))
        .child(format!(
            "{} is a tracking addon. It can receive what you play and changes to your library.",
            m.name
        ))
        .child(button(
            "tracking-permission",
            if accepted {
                "☑ I agree to share my watch activity and library with this addon"
            } else {
                "☐ I agree to share my watch activity and library with this addon"
            },
            cx,
            |v, cx| {
                if let Page::TrackingConsent(_, checked) = &mut v.app().page {
                    *checked = !*checked;
                }
                cx.notify()
            },
        ))
        .child(actions)
}
