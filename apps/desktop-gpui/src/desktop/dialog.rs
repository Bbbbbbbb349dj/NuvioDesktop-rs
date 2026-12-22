//! `DialogSurface` with its `DialogButtons` (`Dialog.kt`): a modal question over the whole window.
use super::*;
use gpui::{
    AnyElement, Div, ElementId, FocusHandle, FontWeight, Role, SharedString, Stateful, div,
    linear_color_stop, linear_gradient, px, rgb, rgba, svg,
};

pub(super) const SURFACE: u32 = 0x151515;
pub(super) const TEXT: u32 = 0xf5f7f8;
pub(super) const TEXT_SECONDARY: u32 = 0xb8bec5;
pub(super) const MUTED: u32 = 0x969ca3;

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

pub(super) type Press = Box<dyn Fn(&mut Player, &mut Window, &mut Context<Player>)>;
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Accent,
    Danger,
}
/// One of the `DialogButtons`.
pub(super) struct Button {
    label: SharedString,
    look: Look,
    enabled: bool,
    run: Press,
}
impl Button {
    fn new(
        label: impl Into<SharedString>,
        look: Look,
        run: impl Fn(&mut Player, &mut Window, &mut Context<Player>) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            look,
            enabled: true,
            run: Box::new(run),
        }
    }
    /// A disabled one is there, and does nothing.
    pub(super) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub(super) fn plain(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Player, &mut Window, &mut Context<Player>) + 'static,
    ) -> Self {
        Self::new(label, Look::Plain, run)
    }
    pub(super) fn accent(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Player, &mut Window, &mut Context<Player>) + 'static,
    ) -> Self {
        Self::new(label, Look::Accent, run)
    }
    pub(super) fn danger(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Player, &mut Window, &mut Context<Player>) + 'static,
    ) -> Self {
        Self::new(label, Look::Danger, run)
    }
}

/// A `DialogOption`: something that can be chosen, with a check once it is.
pub(super) struct Choice {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) chosen: bool,
    pub(super) enabled: bool,
    pub(super) one_of_many: bool,
}
pub(super) fn choice(
    choice: Choice,
    run: impl Fn(&mut Player, &mut Context<Player>) + 'static,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let colors = shell::colors(a);
    let accent = colors.secondary.to_rgb_u32();
    let ring = rgb(colors.focus_ring.to_rgb_u32());
    let ink = if choice.enabled {
        rgb(TEXT)
    } else {
        rgba(MUTED << 8 | 97)
    };
    div()
        .id(ElementId::Name(choice.id.into()))
        .role(if choice.one_of_many {
            Role::RadioButton
        } else {
            Role::CheckBox
        })
        .aria_label(choice.label.clone())
        .aria_selected(choice.chosen)
        .flex_none()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(12.))
        .border_2()
        .border_color(rgba(0))
        .bg(if choice.chosen {
            rgba(accent << 8 | 38)
        } else {
            rgba(0xf5f7f80f)
        })
        .text_size(px(15.))
        .line_height(px(22.))
        .text_color(ink)
        .when(choice.chosen, |row| row.font_weight(FontWeight::SEMIBOLD))
        .when(choice.enabled, |row| {
            row.tab_index(0)
                .focus_visible(move |style| style.border_color(ring))
                .cursor_pointer()
                .on_click(cx.listener(move |v, _, _, cx| run(v, cx)))
        })
        .child(div().flex_1().min_w_0().child(choice.label))
        .when(choice.chosen, |row| {
            let check = svg().path("material:check").size(px(20.));
            row.child(check.text_color(rgb(accent)))
        })
}

/// A `DialogSurface`: a title, a text, what can be chosen, and the buttons.
pub(super) struct Panel {
    pub(super) id: &'static str,
    pub(super) title: SharedString,
    pub(super) text: AnyElement,
    pub(super) body: Option<AnyElement>,
    pub(super) buttons: Vec<Button>,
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
    let dismiss = cancel.run.clone();
    let ask = Panel {
        id: question.id,
        title: question.title,
        text: question.message.into_any_element(),
        body: None,
        buttons: vec![
            Button::plain(cancel.label, cancel.run),
            Button::accent(confirm.label, confirm.run),
        ],
    };
    panel(ask, focus, dismiss, a, window, cx)
}

/// The `DialogButtons` of `id`, for a row or a column.
pub(super) fn buttons(id: &str, buttons: Vec<Button>, a: &Desktop, cx: &Context<Player>) -> Div {
    let colors = shell::colors(a);
    let ring = rgb(colors.focus_ring.to_rgb_u32());
    let button = |(i, button): (usize, Button)| {
        let (fill, ink) = match button.look {
            Look::Plain => (rgba(0xf5f7f814), rgb(TEXT)),
            Look::Accent => (
                rgb(colors.secondary.to_rgb_u32()),
                rgb(colors.on_secondary.to_rgb_u32()),
            ),
            Look::Danger => (rgb(0x93000a), rgb(0xffdad6)),
        };
        let (run, enabled) = (button.run, button.enabled);
        div()
            .id(ElementId::Name(format!("{id}-button-{i}").into()))
            .role(Role::Button)
            .aria_label(button.label.clone())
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
            .bg(fill)
            .text_color(ink)
            .text_size(px(14.))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .when(!enabled, |button| button.opacity(0.6))
            .when(enabled, |button| {
                button
                    .tab_index(0)
                    .focus_visible(move |style| style.border_color(ring))
                    .cursor_pointer()
                    .on_click(cx.listener(move |v, _, window, cx| run(v, window, cx)))
            })
            .child(div().min_w_0().truncate().child(button.label))
    };
    div().children(buttons.into_iter().enumerate().map(button))
}

pub(super) fn panel(
    panel: Panel,
    focus: &FocusHandle,
    dismiss: impl Fn(&mut Player, &mut Window, &mut Context<Player>) + 'static,
    a: &Desktop,
    window: &Window,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let width = (f32::from(window.viewport_size().width) - 48.).min(460.);
    // Two labels fit side by side in the full width; a narrow window stacks them, the
    // confirming one on top.
    let narrow = width < 340.;
    let mut answers = panel.buttons;
    if narrow {
        answers.reverse();
    }
    let buttons = buttons(panel.id, answers, a, cx);
    let buttons = if narrow {
        buttons.flex().flex_col()
    } else {
        buttons.flex()
    };
    let text = div()
        .id("dialog-message")
        .max_h(px(360.))
        .overflow_y_scroll()
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(rgb(TEXT_SECONDARY))
        .child(panel.text);
    div()
        .id(ElementId::Name(format!("{}-layer", panel.id).into()))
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
                        .id(panel.id)
                        .role(Role::Dialog)
                        .aria_label(panel.title.clone())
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
                                .child(panel.title),
                        )
                        .child(text)
                        .children(panel.body)
                        .child(buttons.pt(px(8.)).gap(px(10.))),
                ),
        )
}
