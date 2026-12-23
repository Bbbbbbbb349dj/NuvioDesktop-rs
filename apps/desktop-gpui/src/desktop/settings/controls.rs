//! What the Settings pages are built of (`lib/settings/*`, `SettingsComponents.kt`): cards of rows that
//! open something, switch something or slide, and the dialogs that ask for a choice or a text.
use super::*;
use gpui::{
    AnyElement, Bounds, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, canvas, point, rgba, size, svg,
};
use std::{cell::Cell, collections::HashMap, rc::Rc};

pub(super) use dialog::words;
const TEXT: u32 = dialog::TEXT;
const MUTED: u32 = dialog::MUTED;
/// The edge and the dividers of a card, and `--nuvio-overlay-hover`.
const HAIRLINE: u32 = 0xffffff12;
const HOVER: u32 = 0xffffff14;
const TRACK_OFF: u32 = 0xffffff1f;
const RADIUS: f32 = 24.;
const SWITCH: Duration = Duration::from_millis(150);

pub(super) type Act = Rc<dyn Fn(&mut Player, &mut Context<Player>)>;
type Flip = Rc<dyn Fn(bool, &mut Player, &mut Context<Player>)>;
type Slide = Rc<dyn Fn(f32, &mut Player, &mut Context<Player>)>;

/// What the controls of the open page remember between frames.
#[derive(Default)]
pub(in crate::desktop) struct Ui {
    /// The slider that is held or was just moved by a key, and its value.
    held: Option<(SharedString, f32)>,
    tracks: std::cell::RefCell<HashMap<SharedString, Rc<Cell<Option<Bounds<Pixels>>>>>>,
    thumbs: std::cell::RefCell<HashMap<SharedString, Rc<Cell<Option<motion::Glide>>>>>,
    ask: Option<Ask>,
    /// The secret that is being typed is shown.
    pub(in crate::desktop) reveal: bool,
}
struct Ask {
    show: Rc<dyn Fn(&Desktop, &Context<Player>) -> Dialog>,
    /// What Enter does in its text field.
    submit: Option<Act>,
    focus: FocusHandle,
}
impl Ui {
    pub(in crate::desktop) fn modal(&self) -> bool {
        self.ask.is_some()
    }
}

/// A text in the interface's language.
pub(super) fn say(cx: &gpui::App, key: &str) -> &'static str {
    crate::locale::resource(cx, key, "")
}
/// The same with what is missing in it.
pub(super) fn fill(cx: &gpui::App, key: &str, args: &[crate::locale_format::Arg]) -> String {
    crate::locale_format::text(cx, key, say(cx, key), args)
}

pub(super) enum Icon {
    Glyph(&'static str),
    Logo(&'static str),
}

enum Kind {
    Open { value: Option<SharedString>, run: Act },
    Switch { on: bool, run: Flip },
    Slider(Slider),
}
/// One row of a card.
pub(super) struct Row {
    id: SharedString,
    title: SharedString,
    about: Option<SharedString>,
    icon: Option<Icon>,
    enabled: bool,
    kind: Kind,
}

pub(super) struct Slider {
    pub(super) value: f32,
    pub(super) range: std::ops::RangeInclusive<f32>,
    pub(super) step: f32,
    pub(super) shown: Rc<dyn Fn(f32, &gpui::App) -> String>,
    /// Runs at every step on the way, and not only once the slider is let go.
    pub(super) live: bool,
    pub(super) run: Slide,
}
impl Slider {
    pub(super) fn new(
        value: f32,
        range: std::ops::RangeInclusive<f32>,
        step: f32,
        shown: impl Fn(f32, &gpui::App) -> String + 'static,
        run: impl Fn(f32, &mut Player, &mut Context<Player>) + 'static,
    ) -> Self {
        Self {
            value,
            range,
            step,
            shown: Rc::new(shown),
            live: false,
            run: Rc::new(run),
        }
    }
    fn part(&self, value: f32) -> f32 {
        let (from, to) = (*self.range.start(), *self.range.end());
        ((value - from) / (to - from).max(f32::EPSILON)).clamp(0., 1.)
    }
    fn at(&self, part: f32) -> f32 {
        snapped(&self.range, self.step, part)
    }
}
fn snapped(range: &std::ops::RangeInclusive<f32>, step: f32, part: f32) -> f32 {
    let (from, to) = (*range.start(), *range.end());
    let raw = from + (to - from) * part.clamp(0., 1.);
    (from + ((raw - from) / step).round() * step).clamp(from, to)
}

impl Row {
    fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        kind: Kind,
    ) -> Self {
        let about = about.into();
        Self {
            id: id.into(),
            title: title.into(),
            about: (!about.is_empty()).then_some(about),
            icon: None,
            enabled: true,
            kind,
        }
    }
    /// `SettingsRow`.
    pub(super) fn open(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        run: impl Fn(&mut Player, &mut Context<Player>) + 'static,
    ) -> Self {
        let run = Rc::new(run);
        Self::new(id, title, about, Kind::Open { value: None, run })
    }
    /// `SettingsSwitchRow`.
    pub(super) fn switch(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        on: bool,
        run: impl Fn(bool, &mut Player, &mut Context<Player>) + 'static,
    ) -> Self {
        let run = Rc::new(run);
        Self::new(id, title, about, Kind::Switch { on, run })
    }
    /// `SettingsSliderRow`.
    pub(super) fn slider(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        slider: Slider,
    ) -> Self {
        Self::new(id, title, about, Kind::Slider(slider))
    }
    pub(super) fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(Icon::Glyph(icon));
        self
    }
    pub(super) fn logo(mut self, path: &'static str) -> Self {
        self.icon = Some(Icon::Logo(path));
        self
    }
    pub(super) fn value(mut self, text: impl Into<SharedString>) -> Self {
        if let Kind::Open { value, .. } = &mut self.kind {
            *value = Some(text.into());
        }
        self
    }
    pub(super) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Disabled by this too.
    pub(super) fn both(mut self, enabled: bool) -> Self {
        self.enabled &= enabled;
        self
    }
}

/// `NuvioSectionLabel`.
pub(super) fn label(text: impl Into<SharedString>) -> Div {
    words(12., 14.)
        .px(px(RADIUS))
        .text_color(rgb(MUTED))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

/// A card of rows under its label.
pub(super) fn section(
    title: impl Into<SharedString>,
    rows: Vec<Row>,
    a: &Desktop,
    cx: &Context<Player>,
) -> Div {
    let title = title.into();
    let section = div().w_full().flex().flex_col().gap(px(12.));
    section
        .when(!title.is_empty(), |s| s.child(label(title)))
        .child(card(rows, a, cx))
}

/// `SettingsGroup`.
pub(super) fn card(rows: Vec<Row>, a: &Desktop, cx: &Context<Player>) -> Div {
    let last = rows.len().saturating_sub(1);
    let mut card = div()
        .w_full()
        .rounded(px(RADIUS))
        .border_1()
        .border_color(rgba(HAIRLINE))
        .bg(rgb(shell::colors(a).background_elevated.to_rgb_u32()));
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            card = card.child(div().h(px(1.)).ml(px(78.)).bg(rgba(HAIRLINE)));
        }
        card = card.child(line(row, i == 0, i == last, a, cx));
    }
    card
}

fn line(row: Row, first: bool, last: bool, a: &Desktop, cx: &Context<Player>) -> AnyElement {
    let rtl = crate::locale::is_rtl(cx);
    let accent = shell::colors(a).secondary.to_rgb_u32();
    let ring = rgb(shell::colors(a).focus_ring.to_rgb_u32());
    // A switch fades by itself.
    let switches = matches!(row.kind, Kind::Switch { .. });
    let title = words(15., 22.)
        .text_color(rgb(TEXT))
        .font_weight(FontWeight::MEDIUM)
        .child(row.title.clone());
    let about = row
        .about
        .clone()
        .map(|about| words(14., 20.).text_color(rgb(MUTED)).child(about));
    let frame = div()
        .id(ElementId::Name(row.id.clone()))
        .aria_label(row.title.clone())
        .aria_description(row.about.clone().unwrap_or_default())
        .w_full()
        .border_2()
        .border_color(rgba(0))
        // The card does not cut its rows, so the outer ones follow its corners.
        .when(first, |s| s.rounded_t(px(RADIUS - 1.)))
        .when(last, |s| s.rounded_b(px(RADIUS - 1.)))
        .focus_visible(move |s| s.rounded(px(RADIUS - 1.)).border_color(ring));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let frame = {
        let title = row.title.clone();
        let probe = canvas(
            |_, _, _| (),
            move |bounds, _, _, _| fixture::capture(&title, bounds),
        );
        frame.relative().child(probe.absolute().inset_0())
    };
    if let Kind::Slider(slider) = row.kind {
        return slider_row(frame, row.id, title, about, slider, row.enabled, a, cx);
    }
    let icon = row.icon.map(|icon| {
        let glyph = match icon {
            Icon::Glyph(path) => svg()
                .path(path)
                .size(px(24.))
                .text_color(rgb(accent))
                .into_any_element(),
            Icon::Logo(path) => gpui::img(path).size(px(28.)).into_any_element(),
        };
        div()
            .flex_none()
            .size(px(42.))
            .rounded(px(12.))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(accent << 8 | 31))
            .child(glyph)
    });
    let texts = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(if switches { 4. } else { 2. }))
        .when(!row.enabled && switches, |s| s.opacity(0.52))
        .child(title)
        .children(about);
    let frame = frame
        .flex()
        .items_center()
        .gap(px(16.))
        .when(rtl, |s| s.flex_row_reverse().text_align(gpui::TextAlign::Right))
        .px(px(18.))
        .py(px(14.))
        .when(!row.enabled && !switches, |s| s.opacity(0.52))
        .children(icon)
        .child(texts);
    let (frame, act): (_, Act) = match row.kind {
        Kind::Open { value, run } => {
            let value = value.map(|value| {
                words(14., 20.)
                    .flex_none()
                    .text_color(rgb(TEXT))
                    .font_weight(FontWeight::MEDIUM)
                    .child(value)
            });
            (frame.role(Role::Button).children(value), run)
        }
        Kind::Switch { on, run } => {
            let knob = switch(&row.id, on, row.enabled, a, cx);
            let frame = frame
                .role(Role::Switch)
                .aria_toggled(if on {
                    gpui::Toggled::True
                } else {
                    gpui::Toggled::False
                })
                .child(knob);
            (frame, Rc::new(move |v, cx| run(!on, v, cx)))
        }
        Kind::Slider(_) => unreachable!("drawn above"),
    };
    if !row.enabled {
        return frame.into_any_element();
    }
    let clicked = act.clone();
    frame
        .tab_index(0)
        .cursor_pointer()
        .hover(|s| s.bg(rgba(HOVER)))
        .on_click(cx.listener(move |v, _, _, cx| clicked(v, cx)))
        .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
            if activate_key(event) {
                cx.stop_propagation();
                act(v, cx);
            }
        }))
        .into_any_element()
}

/// `SettingsSwitchVisual`: Material's switch. It is never shorter than 48 px, so its row is not either.
fn switch(id: &SharedString, on: bool, enabled: bool, a: &Desktop, cx: &Context<Player>) -> Div {
    let colors = shell::colors(a);
    let mut thumbs = a.native_settings.controls.thumbs.borrow_mut();
    let slot = thumbs.entry(id.clone()).or_default().clone();
    let (at, moving) = motion::glide(&slot, if on { 1. } else { 0. }, SWITCH, motion::ease_out, cx);
    let size = 16. + 8. * at;
    let (track, thumb) = if at > 0.5 {
        (
            rgb(colors.secondary.to_rgb_u32()),
            rgb(colors.on_secondary.to_rgb_u32()),
        )
    } else {
        (rgba(TRACK_OFF), rgb(MUTED))
    };
    div().flex_none().h(px(48.)).flex().items_center().child(
        div()
            .relative()
            .w(px(52.))
            .h(px(32.))
            .rounded_full()
            .bg(track)
            .when(!enabled, |s| s.opacity(0.38))
            .child(
                div()
                    .absolute()
                    .left(px(8. + 16. * at))
                    .top(px((32. - size) / 2.))
                    .size(px(size))
                    .rounded_full()
                    .bg(thumb),
            )
            .children(motion::next_frame(moving)),
    )
}

/// `NuvioSlider` under its title and value.
#[allow(clippy::too_many_arguments)]
fn slider_row(
    frame: Stateful<Div>,
    id: SharedString,
    title: Div,
    about: Option<Div>,
    slider: Slider,
    enabled: bool,
    a: &Desktop,
    cx: &Context<Player>,
) -> AnyElement {
    const THUMB: f32 = 20.;
    let ui = &a.native_settings.controls;
    let accent = rgb(shell::colors(a).secondary.to_rgb_u32());
    let held = ui.held.as_ref().filter(|(held, _)| *held == id);
    let value = held.map_or(slider.value, |(_, value)| *value);
    let part = slider.part(value);
    let shown = (slider.shown)(value, cx);
    let track = ui.tracks.borrow_mut().entry(id.clone()).or_default().clone();
    let measured = track.clone();
    let dragging = held.is_some();
    let (moved, dropped) = (cx.weak_entity(), cx.weak_entity());
    let (move_id, drop_id) = (id.clone(), id.clone());
    let (range, step, run) = (slider.range.clone(), slider.step, slider.run.clone());
    let along = slider.live.then(|| slider.run.clone());
    let place = move |bounds: Bounds<Pixels>, x: Pixels| {
        let width = f32::from(bounds.size.width) - THUMB;
        (f32::from(x - bounds.left()) - THUMB / 2.) / width.max(1.)
    };
    let live = range.clone();
    let bar = canvas(
        move |bounds, _, _| measured.set(Some(bounds)),
        move |bounds, (), window, _| {
            if dragging {
                // The pointer may leave the slider while it holds it.
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() && event.pressed_button == Some(MouseButton::Left) {
                        let next = snapped(&live, step, place(bounds, event.position.x));
                        let _ = moved.update(cx, |v, cx| {
                            let held = &mut v.app().native_settings.controls.held;
                            if held
                                .replace((move_id.clone(), next))
                                .is_none_or(|(_, last)| last != next)
                            {
                                if let Some(run) = &along {
                                    run(next, v, cx);
                                }
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        let _ = dropped.update(cx, |v, cx| {
                            let held = v.app().native_settings.controls.held.take();
                            if let Some((id, value)) = held
                                && id == drop_id
                            {
                                run(value, v, cx);
                            }
                            cx.notify();
                        });
                    }
                });
            }
            let middle = bounds.center().y;
            let width = f32::from(bounds.size.width) - THUMB;
            let piece = |to: f32| {
                let origin = point(bounds.left() + px(THUMB / 2.), middle - px(2.));
                Bounds::new(origin, size(px(to), px(4.)))
            };
            let base = if enabled { 0xf5f7f82e } else { 0xf5f7f814 };
            window.paint_quad(gpui::fill(piece(width), rgba(base)).corner_radii(px(2.)));
            let (active, thumb) = if enabled {
                (accent, accent)
            } else {
                (rgba(MUTED << 8 | 97), rgb(MUTED))
            };
            window.paint_quad(gpui::fill(piece(width * part), active).corner_radii(px(2.)));
            let origin = point(bounds.left() + px(width * part), middle - px(THUMB / 2.));
            let thumb = gpui::fill(Bounds::new(origin, size(px(THUMB), px(THUMB))), thumb);
            window.paint_quad(thumb.corner_radii(px(THUMB / 2.)));
        },
    );
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(title)
                .children(about),
        )
        .child(
            words(14., 20.)
                .flex_none()
                .text_color(accent)
                .font_weight(FontWeight::SEMIBOLD)
                .child(shown.clone()),
        );
    let frame = frame
        .role(Role::Slider)
        .aria_description(shown)
        .px(px(16.))
        .py(px(8.))
        .flex()
        .flex_col()
        .child(head)
        .when(!enabled, |s| s.opacity(0.55));
    let bar = div()
        .relative()
        .w_full()
        .h(px(48.))
        .child(bar.absolute().inset_0().size_full());
    if !enabled {
        return frame.child(bar).into_any_element();
    }
    let run = slider.run.clone();
    let press =
        move |v: &mut Player, event: &gpui::MouseDownEvent, _: &mut Window, cx: &mut Context<Player>| {
            if let Some(bounds) = track.get() {
                let value = snapped(&range, step, place(bounds, event.position.x));
                v.app().native_settings.controls.held = Some((id.clone(), value));
                cx.stop_propagation();
                cx.notify();
            }
        };
    frame
        .tab_index(0)
        .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
            let by = match event.keystroke.key.as_str() {
                "right" => step,
                "left" => -step,
                _ => return,
            };
            let next = slider.at(slider.part(value + by));
            if next != value {
                v.app().native_settings.controls.held = None;
                run(next, v, cx);
            }
            cx.stop_propagation();
        }))
        .child(
            bar.cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(press)),
        )
        .into_any_element()
}

/// One of the answers of a dialog (`DialogOption`).
pub(super) struct Pick {
    pub(super) label: String,
    pub(super) about: String,
    pub(super) leading: Option<AnyElement>,
    /// Next to it, outside of what is chosen.
    pub(super) trailing: Option<AnyElement>,
    pub(super) chosen: bool,
    pub(super) run: Act,
}
impl Pick {
    pub(super) fn new(
        label: impl Into<String>,
        chosen: bool,
        run: impl Fn(&mut Player, &mut Context<Player>) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            about: String::new(),
            leading: None,
            trailing: None,
            chosen,
            run: Rc::new(run),
        }
    }
    pub(super) fn about(mut self, about: impl Into<String>) -> Self {
        self.about = about.into();
        self
    }
}

/// A dialog of a Settings page. It is made again for every frame, so it follows what it changes.
#[derive(Default)]
pub(super) struct Dialog {
    pub(super) title: String,
    pub(super) message: String,
    pub(super) error: String,
    pub(super) picks: Vec<Pick>,
    /// Several of them can be chosen.
    pub(super) many: bool,
    /// It stays open once something is chosen.
    pub(super) stays: bool,
    pub(super) extra: Option<AnyElement>,
    /// Small lines under what can be chosen.
    pub(super) foot: Vec<Div>,
    /// Without buttons there is one that closes the dialog.
    pub(super) buttons: Vec<dialog::Button>,
    /// There is no button at all.
    pub(super) bare: bool,
}

/// A list of which one is chosen (`LanguageSelectionDialog`).
pub(super) fn one_of(title: &str, picks: Vec<Pick>) -> Dialog {
    Dialog {
        title: title.into(),
        picks,
        ..Default::default()
    }
}

impl Player {
    pub(super) fn ask_setting(
        &mut self,
        show: impl Fn(&Desktop, &Context<Player>) -> Dialog + 'static,
        cx: &mut Context<Self>,
    ) {
        self.open_setting_dialog(Rc::new(show), None, cx);
    }
    fn open_setting_dialog(
        &mut self,
        show: Rc<dyn Fn(&Desktop, &Context<Player>) -> Dialog>,
        submit: Option<Act>,
        cx: &mut Context<Self>,
    ) {
        let (focus, window) = (cx.focus_handle(), self.main_window);
        let typing = submit.is_some();
        self.app().native_settings.controls.ask = Some(Ask {
            show,
            submit,
            focus: focus.clone(),
        });
        // The text field takes the focus by itself.
        if !typing {
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| focus.focus(window, cx));
            });
        }
        cx.notify();
    }

    /// Asks for a text. `save` gets it, without the spaces around it, and closes the dialog.
    pub(super) fn ask_text(
        &mut self,
        question: TextQuestion,
        save: impl Fn(String, &mut Player, &mut Context<Player>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let TextQuestion {
            title,
            text,
            secret,
            clears,
            above,
        } = question;
        let field = if secret {
            Field::SettingSecret
        } else {
            Field::SettingText
        };
        let a = self.app();
        a.native_settings.controls.reveal = false;
        a.native_settings.text_error = String::new();
        *a.fields.get_mut(field) = text;
        let submit: Act = Rc::new(move |v: &mut Player, cx: &mut Context<Player>| {
            let a = v.app();
            if !a.native_settings.asking {
                let text = a.fields.get(field).trim().to_owned();
                save(text, v, cx);
            }
        });
        let press = submit.clone();
        let show = move |a: &Desktop, cx: &Context<Player>| {
            let (press, idle) = (press.clone(), !a.native_settings.asking);
            let mut buttons = vec![
                dialog::Button::plain(say(cx, "action_cancel"), |v, window, cx| {
                    v.close_setting_dialog(window, cx);
                })
                .enabled(idle),
            ];
            if clears {
                buttons.push(dialog::Button::plain(say(cx, "action_clear"), move |v, _, cx| {
                    let a = v.app();
                    a.native_settings.text_error.clear();
                    a.fields.get_mut(field).clear();
                    a.fields.focus_on(field);
                    cx.notify();
                }));
            }
            let save = dialog::Button::accent(say(cx, "action_save"), move |v, _, cx| press(v, cx));
            buttons.push(save.enabled(idle));
            let extra = div().w_full().flex().flex_col().gap(px(12.));
            Dialog {
                title: title.into(),
                error: a.native_settings.text_error.clone(),
                extra: Some(
                    extra
                        .child(above(a, cx))
                        .child(text_input(field, title, a, cx))
                        .into_any_element(),
                ),
                buttons,
                ..Default::default()
            }
        };
        self.open_setting_dialog(Rc::new(show), Some(submit), cx);
        self.app().fields.focus_on(field);
    }
    /// Enter in the text field of a dialog.
    pub(in crate::desktop) fn submit_setting(&mut self, cx: &mut Context<Self>) {
        let ask = self.app().native_settings.controls.ask.as_ref();
        if let Some(submit) = ask.and_then(|ask| ask.submit.clone()) {
            submit(self, cx);
        }
    }

    pub(in crate::desktop) fn close_setting_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ui = &self.app().native_settings;
        // What is being checked is saved, or said to be wrong, first.
        if ui.asking && ui.controls.modal() {
            return true;
        }
        if !self.drop_setting_dialog(cx) {
            return false;
        }
        self.focus.focus(window, cx);
        true
    }
    /// The same from where there is no window at hand.
    pub(super) fn drop_setting_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        let a = self.app();
        if a.native_settings.controls.ask.take().is_none() {
            return false;
        }
        a.fields.get_mut(Field::SettingText).clear();
        if matches!(a.fields.focus, Some(Field::SettingText | Field::SettingSecret)) {
            a.fields.focus = None;
            a.fields.marked = None;
        }
        cx.notify();
        true
    }
}

/// What [`Player::ask_text`] asks.
pub(super) struct TextQuestion {
    pub(super) title: &'static str,
    pub(super) text: String,
    pub(super) secret: bool,
    pub(super) clears: bool,
    /// Shown above the field.
    pub(super) above: Rc<dyn Fn(&Desktop, &Context<Player>) -> AnyElement>,
}
/// A line of a dialog, smaller than its message.
pub(super) fn note(text: impl Into<SharedString>) -> Div {
    words(12., 16.).text_color(rgb(MUTED)).child(text.into())
}

/// `SettingsOutlinedTextField`: its label moves onto the outline once there is a text or the focus.
pub(super) fn text_input(field: Field, title: &str, a: &Desktop, cx: &Context<Player>) -> Div {
    let accent = shell::colors(a).secondary.to_rgb_u32() << 8 | 191;
    let active = a.fields.focus == Some(field);
    let floats = active || !a.fields.get(field).is_empty();
    let secret = field == Field::SettingSecret;
    let label = if floats { words(12., 16.) } else { words(15., 22.) }
        .absolute()
        .when(floats, |s| {
            s.top(px(-8.)).left(px(12.)).px(px(4.)).bg(dialog::surface(a))
        })
        .when(!floats, |s| s.top(px(17.)).left(px(16.)))
        .text_color(if active { rgba(accent) } else { rgb(MUTED) })
        .child(title.to_owned());
    let input = super::super::text_field::input(field, "setting-text", "", a, cx)
        .max_w_full()
        .h(px(56.))
        .py(px(0.))
        .px(px(15.))
        .when(secret, |s| s.pr(px(51.)))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_color(if active { rgba(accent) } else { rgba(0x49454f6b) })
        .when(active, |s| s.border_2())
        .bg(dialog::surface(a))
        .text_size(px(15. * dialog::SCALE))
        .line_height(px(22. * dialog::SCALE))
        .aria_label(title.to_owned());
    let reveal = a.native_settings.controls.reveal;
    let eye = secret.then(|| {
        let (key, icon) = if reveal {
            ("settings_hide_secret", "material:visibilityOff")
        } else {
            ("settings_show_secret", "material:visibility")
        };
        icon_button(
            "setting-reveal".into(),
            say(cx, key),
            icon,
            rgb(MUTED),
            cx,
            |v, cx| {
                let reveal = &mut v.app().native_settings.controls.reveal;
                *reveal = !*reveal;
                cx.notify();
            },
        )
        .absolute()
        .top(px(4.))
        .right(px(4.))
    });
    div().relative().w_full().child(input).child(label).children(eye)
}

/// An `IconButton`: 24 px in 48.
pub(super) fn icon_button(
    id: SharedString,
    label: impl Into<SharedString>,
    icon: &'static str,
    ink: gpui::Rgba,
    cx: &Context<Player>,
    run: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    div()
        .id(ElementId::Name(id))
        .role(Role::Button)
        .aria_label(label.into())
        .flex_none()
        .size(px(48.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .tab_index(0)
        .cursor_pointer()
        .hover(|s| s.bg(rgba(HOVER)))
        .focus_visible(|s| s.border_2().border_color(rgb(TEXT)))
        .on_click(cx.listener(move |v, _, _, cx| run(v, cx)))
        .child(svg().path(icon).size(px(24.)).text_color(ink))
}

pub(in crate::desktop) fn overlay(
    a: &Desktop,
    window: &Window,
    cx: &Context<Player>,
) -> Option<Stateful<Div>> {
    let ask = a.native_settings.controls.ask.as_ref()?;
    let Dialog {
        title,
        message,
        error,
        picks,
        many,
        stays,
        extra,
        foot,
        mut buttons,
        bare,
    } = (ask.show)(a, cx);
    let close = |v: &mut Player, window: &mut Window, cx: &mut Context<Player>| {
        v.close_setting_dialog(window, cx);
    };
    if buttons.is_empty() && !bare {
        buttons.push(dialog::Button::plain(say(cx, "action_done"), close));
    }
    let pick = |(i, pick): (usize, Pick)| {
        let choice = dialog::Choice {
            id: format!("setting-pick-{i}"),
            label: pick.label,
            about: pick.about,
            leading: pick.leading,
            chosen: pick.chosen,
            enabled: true,
            one_of_many: !many,
        };
        let run = pick.run;
        let run = move |v: &mut Player, cx: &mut Context<Player>| {
            if !many && !stays {
                v.drop_setting_dialog(cx);
            }
            run(v, cx);
        };
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let label = SharedString::from(choice.label.clone());
        let choice = dialog::choice(choice, run, a, cx);
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let choice = {
            let probe = canvas(
                |_, _, _| (),
                move |bounds, _, _, _| fixture::capture(&label, bounds),
            );
            choice.relative().child(probe.absolute().inset_0())
        };
        match pick.trailing {
            None => choice.into_any_element(),
            Some(trailing) => div()
                .w_full()
                .flex_none()
                .flex()
                .items_center()
                .child(choice.flex_1().min_w_0())
                .child(trailing)
                .into_any_element(),
        }
    };
    let picks: Vec<_> = picks.into_iter().enumerate().map(pick).collect();
    let list = div()
        .id("setting-picks")
        .max_h(px(420.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(8.));
    let error = (!error.is_empty()).then(|| note(error).text_color(rgb(dialog::DANGER)));
    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .children(extra)
        .when(!picks.is_empty(), |s| s.child(list.children(picks)))
        .children(foot)
        .children(error);
    let panel = dialog::Panel {
        id: "setting-dialog",
        title: title.into(),
        text: (!message.is_empty()).then(|| message.into_any_element()),
        body: Some(body.into_any_element()),
        buttons,
    };
    Some(dialog::panel(panel, &ask.focus, close, a, window, cx))
}

#[cfg(test)]
mod tests {
    use super::snapped;
    #[test]
    fn a_slider_stops_at_its_steps_and_ends() {
        assert_eq!(snapped(&(97.0..=100.), 0.5, 0.49), 98.5);
        assert_eq!(snapped(&(0.0..=3.5), 0.5, 1.4), 3.5);
        assert_eq!(snapped(&(5.0..=45.), 5., -1.), 5.);
        assert_eq!(snapped(&(1.0..=10.), 1., 0.5), 6.);
    }
}
