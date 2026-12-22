//! `DialogSurface` with its `DialogButtons` (`Dialog.kt`): a modal question over the whole window.
use super::*;
use gpui::{
    Div, ElementId, FocusHandle, FontWeight, Role, SharedString, Stateful, div, linear_color_stop,
    linear_gradient, px, rgb, rgba,
};

pub(super) const SURFACE: u32 = 0x151515;
pub(super) const TEXT: u32 = 0xf5f7f8;
pub(super) const TEXT_SECONDARY: u32 = 0xb8bec5;

/// The title and its text: titleLarge, and bodyMedium that scrolls past 360 dp.
pub(super) struct Question {
    pub(super) id: &'static str,
    pub(super) title: SharedString,
    pub(super) message: SharedString,
}

/// A label and what it does. The confirming one is filled with the accent colour.
pub(super) struct Answer<F> {
    pub(super) label: SharedString,
    pub(super) run: F,
}

pub(super) fn dialog<Cancel, Confirm>(
    question: Question,
    focus: &FocusHandle,
    cancel: Answer<Cancel>,
    confirm: Answer<Confirm>,
    a: &Desktop,
    window: &Window,
    cx: &Context<Player>,
) -> Stateful<Div>
where
    Cancel: Fn(&mut Player, &mut Window, &mut Context<Player>) + Clone + 'static,
    Confirm: Fn(&mut Player, &mut Window, &mut Context<Player>) + 'static,
{
    let colors = shell::colors(a);
    let ring = rgb(colors.focus_ring.to_rgb_u32());
    let width = (f32::from(window.viewport_size().width) - 48.).min(460.);
    let button = |id: &'static str, label: SharedString, fill, ink| {
        div()
            .id(ElementId::Name(format!("{}-{id}", question.id).into()))
            .role(Role::Button)
            .aria_label(label.clone())
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .min_h(px(48.))
            .px(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(16.))
            .border_2()
            .border_color(rgba(0))
            .focus_visible(move |style| style.border_color(ring))
            .cursor_pointer()
            .bg(fill)
            .text_color(ink)
            .text_size(px(14.))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().min_w_0().truncate().child(label))
    };
    let dismiss = cancel.run.clone();
    let no = button("cancel", cancel.label, rgba(0xf5f7f814), rgb(TEXT))
        .on_click(cx.listener(move |v, _, window, cx| (cancel.run)(v, window, cx)));
    let yes = button(
        "confirm",
        confirm.label,
        rgb(colors.secondary.to_rgb_u32()),
        rgb(colors.on_secondary.to_rgb_u32()),
    )
    .on_click(cx.listener(move |v, _, window, cx| (confirm.run)(v, window, cx)));
    // Two labels fit side by side in the full width; a narrow window stacks them, the
    // confirming one on top.
    let buttons = if width < 340. {
        div().flex().flex_col().children([yes, no])
    } else {
        div().flex().children([no, yes])
    };
    div()
        .id(ElementId::Name(format!("{}-layer", question.id).into()))
        .absolute()
        .inset_0()
        .occlude()
        .track_focus(focus)
        .tab_group()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .id("dialog-scrim")
                .absolute()
                .inset_0()
                .bg(rgba(0x00000052))
                .on_click(cx.listener(move |v, _, window, cx| dismiss(v, window, cx))),
        )
        .child(
            // The thin edge is lighter at the top.
            div()
                .relative()
                .occlude()
                .w(px(width))
                .p(px(1.))
                .rounded(px(28.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgb(0x3a3a3a), 0.),
                    linear_color_stop(rgb(0x1e1e1e), 1.),
                ))
                .child(
                    div()
                        .id(question.id)
                        .role(Role::Dialog)
                        .aria_label(question.title.clone())
                        .w_full()
                        .p(px(19.))
                        .rounded(px(27.))
                        .bg(rgb(SURFACE))
                        .text_color(rgb(TEXT))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div()
                                .text_size(px(18.))
                                .line_height(px(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(question.title),
                        )
                        .child(
                            div()
                                .id("dialog-message")
                                .max_h(px(360.))
                                .overflow_y_scroll()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(rgb(TEXT_SECONDARY))
                                .child(question.message),
                        )
                        .child(buttons.pt(px(8.)).gap(px(10.))),
                ),
        )
}
