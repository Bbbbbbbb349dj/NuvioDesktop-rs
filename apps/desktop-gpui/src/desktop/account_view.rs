use super::view::{button, col, heading, row};
use super::*;
use gpui::{Div, px, rgb};
use nuvio_core::addons::AddonManifest;
const EDIT_TEXT: u32 = 0xf5f7f8;
const EDIT_MUTED: u32 = 0x969ca3;

fn edit_text(
    value: impl Into<gpui::SharedString>,
    size: f32,
    height: f32,
    weight: gpui::FontWeight,
    color: u32,
) -> Div {
    gpui::div()
        .text_size(px(size * 1.08))
        .line_height(px(height * 1.08))
        .font_weight(weight)
        .text_color(rgb(color))
        .child(value.into())
}
fn edit_card() -> Div {
    col()
        .gap_0()
        .w_full()
        .flex_none()
        .p(px(18.))
        .rounded(px(24.))
        .bg(rgb(0x1a1a1a))
}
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
pub(super) fn confirm_signout(a: &Desktop, cx: &Context<Player>) -> Div {
    use gpui::{FontWeight, rgba};
    let status = a
        .native_settings
        .account_user()
        .map(|user| {
            if user.is_anonymous {
                "Anonymous"
            } else {
                "Signed in"
            }
        })
        .unwrap_or("Signed in");
    let under = gpui::div()
        .absolute()
        .inset_0()
        .flex()
        .bg(rgb(0x0d0d0d))
        .child(
            col()
                .w(px(280.))
                .h_full()
                .bg(rgb(0x1a1a1a))
                .pt(px(110.))
                .gap_0()
                .child(
                    gpui::div()
                        .px(px(24.))
                        .h(px(71.))
                        .border_b_1()
                        .border_color(rgb(0x414446))
                        .child(edit_text("Settings", 38., 43., FontWeight::BOLD, EDIT_TEXT)),
                )
                .children(
                    ["You", "Look", "Media", "Services", "System"]
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| {
                            gpui::div()
                                .mx_3()
                                .my_1()
                                .px(px(28.))
                                .flex()
                                .items_center()
                                .h(px(52.))
                                .rounded(px(12.))
                                .when(i == 0, |x| x.bg(rgb(0x292929)))
                                .child(edit_text(
                                    name,
                                    15.,
                                    20.,
                                    FontWeight::MEDIUM,
                                    if i == 0 { EDIT_TEXT } else { EDIT_MUTED },
                                ))
                        }),
                ),
        )
        .child(
            col()
                .flex_1()
                .min_w_0()
                .pt(px(110.))
                .px(px(40.))
                .gap(px(12.))
                .child(edit_text("‹   Account", 25., 32., FontWeight::BOLD, EDIT_TEXT))
                .child(
                    edit_card()
                        .gap(px(12.))
                        .child(edit_text("Account", 18., 23., FontWeight::SEMIBOLD, EDIT_TEXT))
                        .child(
                            row()
                                .justify_between()
                                .child(edit_text("Status", 15., 20., FontWeight::NORMAL, EDIT_MUTED))
                                .child(edit_text(status, 15., 20., FontWeight::SEMIBOLD, EDIT_TEXT)),
                        ),
                )
                .child(gpui::div().w_full().h(px(52.)).rounded(px(16.)).bg(rgb(0xf5f5f5))),
        );
    gpui::div().relative().size_full().child(under).child(
        gpui::div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x000000a6))
            .child(
                col()
                    .w(px(440.))
                    .max_w_full()
                    .p_5()
                    .gap_0()
                    .rounded(px(28.))
                    .bg(rgb(0x1a1a1a))
                    .border_1()
                    .border_color(rgb(0x3c3c3c))
                    .child(edit_text(
                        crate::locale::tr(cx, "settings_account_sign_out_confirm_title", "Sign Out?"),
                        18.,
                        23.,
                        FontWeight::SEMIBOLD,
                        EDIT_TEXT,
                    ))
                    .child(gpui::div().h(px(8.)))
                    .child(edit_text(
                        crate::locale::tr(
                            cx,
                            "settings_account_sign_out_confirm_message",
                            "You will be returned to the login screen.",
                        ),
                        14.,
                        19.,
                        FontWeight::NORMAL,
                        0xb7bdc4,
                    ))
                    .child(gpui::div().h(px(18.)))
                    .child(
                        row()
                            .gap(px(10.))
                            .child(
                                button("keep-session", "Cancel", cx, |v, cx| v.back_screen(cx))
                                    .flex_1()
                                    .h(px(48.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(rgb(0x292929))
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(
                                button(
                                    "confirm-signout",
                                    crate::locale::tr(cx, "settings_account_sign_out", "Sign Out"),
                                    cx,
                                    |v, cx| v.signout(cx),
                                )
                                .flex_1()
                                .h(px(48.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgb(0xf5f5f5))
                                .text_color(rgb(0x111111)),
                            ),
                    ),
            ),
    )
}
