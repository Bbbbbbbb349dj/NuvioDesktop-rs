use super::view::{button, col, heading, row};
use super::*;
use gpui::{Div, px, rgb};
use nuvio_core::addons::AddonManifest;
use nuvio_sync::ProfileDraft;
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
fn edit_input(
    f: Field,
    id: &'static str,
    placeholder: &'static str,
    a: &Desktop,
    cx: &Context<Player>,
) -> Div {
    gpui::div()
        .h(px(56.))
        .w_full()
        .px(px(16.))
        .rounded(px(12.))
        .bg(rgb(0x222222))
        .border_1()
        .border_color(rgb(if a.fields.focus == Some(f) {
            0x70747e
        } else {
            0x292a2a
        }))
        .child(super::text_field::auth_input(f, id, placeholder, a, 1., cx))
}
pub(super) fn profile(draft: &ProfileDraft, a: &Desktop, cx: &Context<Player>) -> Div {
    use gpui::{FontWeight, Role, rgba, svg};
    let color = u32::from_str_radix(draft.avatar_color_hex.trim_start_matches('#'), 16).unwrap_or(0x1e88e5)
        & 0xffffff;
    let local = matches!(a.host, Some(Host::Local(_)));
    let new = draft.profile_index.is_none();
    let name = a.fields.name.trim();
    let title = if new {
        crate::locale::tr(cx, "profile_edit_add_title", "Add Profile")
    } else {
        crate::locale::tr(cx, "profile_edit_edit_title", "Edit Profile")
    };
    let shown = if name.is_empty() { "New profile" } else { name };
    let info = match draft.profile_index {
        Some(i) => format!("Profile {i}"),
        None => "New profile".into(),
    };
    let use_primary = draft.uses_primary_addons;
    let switchable = !local && draft.profile_index != Some(1);
    let brand = gpui::div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(88.))
        .flex_none()
        .rounded_full()
        .border_2()
        .bg(rgba(color << 8 | 38))
        .border_color(rgba(color << 8 | 102))
        .when(name.is_empty(), |d| {
            d.child(svg().path("nav-profile").size(px(37.)).text_color(rgb(color)))
        })
        .when(!name.is_empty(), |d| {
            d.child(edit_text(
                name.chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .collect::<String>(),
                38.,
                43.,
                FontWeight::BOLD,
                color,
            ))
        });
    let identity = edit_card()
        .pb(px(14.))
        .child(
            row().gap(px(16.)).child(brand).child(
                col()
                    .gap_1()
                    .child(edit_text(
                        shown.to_owned(),
                        18.,
                        23.,
                        FontWeight::SEMIBOLD,
                        EDIT_TEXT,
                    ))
                    .child(edit_text(
                        if local {
                            "This device only".to_owned()
                        } else {
                            format!(
                                "{info}  |  Primary addons {}",
                                if use_primary { "on" } else { "off" }
                            )
                        },
                        14.,
                        17.,
                        FontWeight::NORMAL,
                        EDIT_MUTED,
                    ))
                    .child(edit_text(
                        if local {
                            "Choose your profile color."
                        } else {
                            "Choose an avatar color or add your own avatar URL."
                        },
                        14.,
                        17.,
                        FontWeight::NORMAL,
                        EDIT_MUTED,
                    )),
            ),
        )
        .child(gpui::div().h(px(16.)).flex_none())
        .child(
            edit_input(Field::Name, "profile-name", "Profile name", a, cx).when(local, |d| {
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let d = d.relative().child(local_editor_marker("Local profile name"));
                d
            }),
        )
        .when(!local, |d| {
            d.child(gpui::div().h(px(14.)).flex_none()).child(
                row()
                    .id("inherit-addons")
                    .role(Role::Button)
                    .tab_stop(switchable)
                    .aria_label(if use_primary {
                        "Use Primary Addons: On"
                    } else {
                        "Use Primary Addons: Off"
                    })
                    .h(px(54.))
                    .justify_between()
                    .when(switchable, |r| r.cursor_pointer())
                    .child(
                        col()
                            .gap_1()
                            .child(edit_text(
                                "Use Primary Addons",
                                15.,
                                20.,
                                FontWeight::MEDIUM,
                                EDIT_TEXT,
                            ))
                            .child(edit_text(
                                "Share the main profile's addon setup instead of managing a separate list.",
                                14.,
                                17.,
                                FontWeight::NORMAL,
                                EDIT_MUTED,
                            )),
                    )
                    .child(
                        gpui::div()
                            .h(px(32.))
                            .w(px(52.))
                            .relative()
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(0x34383b))
                            .bg(rgb(if use_primary { 0xf5f5f5 } else { 0x494850 }))
                            .child(
                                gpui::div()
                                    .size(px(16.))
                                    .rounded_full()
                                    .absolute()
                                    .top(px(7.))
                                    .left(px(if use_primary { 27. } else { 7. }))
                                    .bg(rgb(if use_primary { 0x222222 } else { EDIT_MUTED })),
                            ),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if switchable && let Page::EditProfile(d) = &mut v.app().page {
                            d.uses_primary_addons = !d.uses_primary_addons;
                            cx.notify()
                        }
                    })),
            )
        });
    let url = edit_card()
        .pt(px(22.))
        .child(edit_text(
            "Custom avatar URL",
            18.,
            23.,
            FontWeight::SEMIBOLD,
            EDIT_TEXT,
        ))
        .child(gpui::div().h(px(6.)))
        .child(edit_text(
            "Paste an image link, or leave this empty to use a profile color.",
            14.,
            17.,
            FontWeight::NORMAL,
            EDIT_MUTED,
        ))
        .child(gpui::div().h(px(8.)))
        .child(edit_input(
            Field::ProfileAvatar,
            "avatar-url",
            "https://example.com/avatar.png",
            a,
            cx,
        ));
    let mut palette = row().gap_2().flex_wrap();
    for (i, color) in [
        "#1E88E5", "#E53935", "#43A047", "#FB8C00", "#8E24AA", "#00ACC1", "#F4511E", "#3949AB", "#C0CA33",
        "#D81B60", "#00897B", "#5E35B1", "#7CB342", "#039BE5", "#FFB300", "#6D4C41",
    ]
    .into_iter()
    .enumerate()
    {
        let paint = u32::from_str_radix(&color[1..], 16).unwrap();
        palette = palette.child(
            button(
                ("profile-color", i),
                if draft.avatar_color_hex.eq_ignore_ascii_case(color) {
                    "✓"
                } else {
                    " "
                },
                cx,
                move |v, cx| {
                    let app = v.app();
                    if let Page::EditProfile(d) = &mut app.page {
                        d.avatar_color_hex = color.into();
                        d.avatar_id = None;
                        d.avatar_url = None;
                        app.fields.profile_avatar.clear()
                    }
                    cx.notify()
                },
            )
            .aria_label(format!("Profile color {color}"))
            .when(local, |d| {
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let d = d.relative().child(local_editor_marker(color));
                d
            })
            .w(px(42.))
            .bg(rgb(paint)),
        );
    }
    let mut controls = col()
        .gap(px(12.))
        .p_4()
        .pt_0()
        .child(identity)
        .when(!local, |d| d.child(url))
        .child(
            edit_card()
                .gap(px(12.))
                .child(edit_text(
                    "Choose an avatar",
                    18.,
                    23.,
                    FontWeight::SEMIBOLD,
                    EDIT_TEXT,
                ))
                .child(palette),
        );
    if let Some(index) = draft.profile_index
        && index > 1
    {
        controls = controls.child(button("delete-profile", "Delete profile…", cx, move |v, cx| {
            v.app().navigate(Page::ConfirmDelete(index), true);
            cx.notify()
        }));
    }
    controls = controls.child(
        row()
            .child(
                button("cancel-profile", "Cancel", cx, |v, cx| v.back_screen(cx)).when(local, |d| {
                    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                    let d = d.relative().child(local_editor_marker("Cancel local profile"));
                    d
                }),
            )
            .child(
                button("save-profile", "Save", cx, |v, cx| v.save_profile(cx))
                    .bg(rgb(EDIT_TEXT))
                    .text_color(rgb(0x111111)),
            ),
    );
    col()
        .w_full()
        .gap_0()
        .child(
            row()
                .relative()
                .h(px(74.))
                .w_full()
                .px(px(16.))
                .gap(px(8.))
                .child(
                    gpui::div()
                        .id("profile-editor-back")
                        .role(Role::Button)
                        .aria_label("Back")
                        .tab_index(0)
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(48.))
                        .rounded_full()
                        .hover(|s| s.bg(rgba(0xffffff16)))
                        .child(svg().path("nav-back").size(px(22.)).text_color(rgb(EDIT_TEXT)))
                        .on_click(cx.listener(|v, _, _, cx| v.back_screen(cx))),
                )
                .child(
                    edit_text(title, 35.6, 43., FontWeight::BOLD, EDIT_TEXT)
                        .relative()
                        .top(px(-3.)),
                )
                .child(
                    gpui::div()
                        .id("profile-editor-fullscreen")
                        .absolute()
                        .right(px(16.))
                        .top(px(10.))
                        .role(Role::Button)
                        .tab_index(0)
                        .aria_label("Toggle fullscreen")
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(48.))
                        .rounded_full()
                        .hover(|s| s.bg(rgba(0xffffff16)))
                        .child(
                            svg()
                                .path("icon-fullscreen")
                                .size(px(24.))
                                .text_color(rgb(EDIT_TEXT)),
                        )
                        .on_click(|_, w, _| w.toggle_fullscreen()),
                ),
        )
        .child(controls)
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
pub(super) fn confirm_delete(index: i32, cx: &Context<Player>) -> Div {
    col()
        .max_w(px(520.))
        .p_6()
        .child(heading("Delete profile?"))
        .child("This removes this profile and its data. This can’t be undone.")
        .child(
            row()
                .child(button("keep-profile", "Cancel", cx, |v, cx| v.back_screen(cx)))
                .child(button("confirm-delete", "Delete profile", cx, move |v, cx| {
                    v.delete_profile(index, cx)
                })),
        )
}
fn pin_cell(
    label: &'static str,
    text: &'static str,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> gpui::Stateful<Div> {
    use gpui::Role;
    gpui::div()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .flex_none()
        .size(px(64.))
        .rounded_full()
        .bg(rgb(0x222222))
        .flex()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(rgb(0x333333)))
        .focus(|s| s.border_1().border_color(rgb(EDIT_TEXT)))
        .child(edit_text(text, 26., 30., gpui::FontWeight::MEDIUM, EDIT_TEXT))
        .on_click(cx.listener(move |v, _, _, cx| action(v, cx)))
}
pub(super) fn pin(name: &str, a: &Desktop, cx: &Context<Player>) -> Div {
    use gpui::{FontWeight, rgba};
    let keypad = [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"]];
    let mut keys = col().gap(px(12.)).items_center();
    for line in keypad {
        let mut key_row = row().gap(px(12.));
        for digit in line {
            key_row = key_row.child(pin_cell(digit, digit, cx, move |v, cx| {
                v.profile_pin_digit(digit.as_bytes()[0] as char, cx)
            }));
        }
        keys = keys.child(key_row);
    }
    keys = keys.child(
        row()
            .gap(px(12.))
            .child(gpui::div().size(px(64.)))
            .child(pin_cell("0", "0", cx, |v, cx| v.profile_pin_digit('0', cx)))
            .child(pin_cell("Delete last digit", "⌫", cx, |v, cx| {
                let a = v.app();
                if !a.loading {
                    a.fields.pin.pop();
                    cx.notify()
                }
            })),
    );
    let filled = if a.loading { 4 } else { a.fields.pin.len() };
    let panel = col()
        .gap_0()
        .items_center()
        .w(px(440.))
        .max_w_full()
        .p_5()
        .rounded(px(28.))
        .border_1()
        .border_color(rgb(0x3c3c3c))
        .bg(rgb(0x1a1a1a))
        .child(
            edit_text(
                crate::locale::tr(cx, "pin_enter", "Enter PIN"),
                24.7,
                30.,
                FontWeight::BOLD,
                EDIT_TEXT,
            )
            .relative()
            .left(px(1.))
            .top(px(1.)),
        )
        .child(edit_text(
            name.to_owned(),
            15.,
            19.,
            FontWeight::NORMAL,
            EDIT_MUTED,
        ))
        .child(gpui::div().h(px(32.)).flex_none())
        .child(row().gap(px(16.)).children((0..4).map(|i| {
            gpui::div()
                .size(px(16.))
                .rounded_full()
                .border_2()
                .border_color(rgb(if i < filled { EDIT_TEXT } else { 0x252a2a }))
                .when(i < filled, |d| d.bg(rgb(EDIT_TEXT)))
        })))
        .child(gpui::div().h(px(28.)).flex_none())
        .child(keys)
        .when_some(a.notice.clone(), |d, notice| {
            d.child(edit_text(notice, 13., 18., FontWeight::NORMAL, 0xe36a8a))
        });
    gpui::div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .bg(rgba(0x000000b3))
        .child(panel)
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

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
fn local_editor_marker(label: &'static str) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, _, _| super::settings::fixture::capture(&gpui::SharedString::from(label), bounds),
    )
    .absolute()
    .inset_0()
}
