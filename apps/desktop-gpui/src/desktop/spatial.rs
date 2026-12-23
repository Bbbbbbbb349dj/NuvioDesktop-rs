//! Geometry-driven native focus. Registered targets share GPUI's actual Tab focus handles;
//! arrows and the gamepad adapter never synthesize printable text or intercept player keys.
use super::*;
use gpui::{App, Bounds, Div, FocusHandle, Pixels, Stateful, canvas, rgb};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    Up,
    Down,
    Left,
    Right,
}
impl Direction {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Left => "left",
            Self::Right => "right",
        }
    }
    fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "up" => Self::Up,
            "down" => Self::Down,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => return None,
        })
    }
}
/// Injectable normalized transport, not a physical device or a virtual OS gamepad.
#[derive(Clone, Copy)]
#[allow(
    dead_code,
    reason = "adapter intentionally has no physical GPUI transport yet"
)]
pub(super) enum ControllerInput {
    Navigate(Direction),
    Accept,
    Back,
}

#[derive(Clone)]
struct Node {
    focus: FocusHandle,
    seen: u64,
    measured: Option<(u64, Bounds<Pixels>)>,
}

#[derive(Default)]
struct State {
    epoch: u64,
    scope: Option<String>,
    nodes: BTreeMap<String, Node>,
    prior_focus: BTreeMap<String, String>,
    restore: Option<String>,
}

#[derive(Default, Clone)]
pub(super) struct Spatial(Rc<RefCell<State>>);
impl Spatial {
    /// `nuvioFocusBorder`: a rounded frame just inside its parent while the target has the
    /// keyboard's focus.
    pub(super) fn ring(&self, id: String, radius: f32, color: u32) -> gpui::Canvas<()> {
        let spatial = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let state = spatial.0.borrow();
                let focused = window.last_input_was_keyboard()
                    && state
                        .nodes
                        .get(&id)
                        .is_some_and(|node| node.focus.is_focused(window));
                if focused {
                    window.paint_quad(gpui::quad(
                        bounds,
                        gpui::px(radius),
                        gpui::rgba(0),
                        gpui::px(3.),
                        rgb(color),
                        Default::default(),
                    ));
                }
            },
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn begin(&self, scope: Option<String>, window: &Window) {
        let mut state = self.0.borrow_mut();
        let focused = state
            .nodes
            .iter()
            .find(|(_, node)| node.focus.is_focused(window))
            .map(|(id, _)| id.clone());
        if let (Some(old), Some(id)) = (state.scope.clone(), focused) {
            state.prior_focus.insert(old, id);
            if state.prior_focus.len() > 24
                && let Some(key) = state.prior_focus.keys().next().cloned()
            {
                state.prior_focus.remove(&key);
            }
        }
        if state.scope != scope {
            state.restore = scope
                .as_ref()
                .and_then(|next| state.prior_focus.get(next))
                .cloned();
            state.scope = scope;
            state.nodes.clear();
        }
        state.epoch = state.epoch.wrapping_add(1);
        let epoch = state.epoch;
        state.nodes.retain(|_, node| epoch.wrapping_sub(node.seen) <= 2);
    }

    fn direction(&self, direction: Direction, root: &FocusHandle, w: &mut Window, cx: &mut App) -> bool {
        let state = self.0.borrow();
        if state.scope.is_none() {
            return false;
        }
        let current = state.nodes.iter().find(|(_, n)| n.focus.is_focused(w));
        let active = |node: &Node| {
            node.measured
                .filter(|(epoch, _)| *epoch == state.epoch)
                .map(|(_, b)| b)
        };
        let target = if let Some((id, node)) = current {
            let Some(from) = active(node) else { return false };
            state
                .nodes
                .iter()
                .filter(|(other, _)| *other != id)
                .filter_map(|(id, node)| {
                    Some((id, distance(from, active(node)?, direction)?, node.focus.clone()))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(b.0)))
                .map(|(_, _, focus)| focus)
        } else {
            // A native Tab target outside this registry keeps its keyboard behavior.
            if w.focused(cx).is_some_and(|handle| handle != *root) {
                return false;
            }
            state
                .nodes
                .values()
                .filter_map(|node| Some((active(node)?, node.focus.clone())))
                .min_by(|(a, _), (b, _)| {
                    f32::from(a.origin.y)
                        .total_cmp(&f32::from(b.origin.y))
                        .then_with(|| f32::from(a.origin.x).total_cmp(&f32::from(b.origin.x)))
                })
                .map(|(_, focus)| focus)
        };
        let handled = target.is_some() || current.is_some();
        drop(state);
        if let Some(target) = target {
            target.focus(w, cx)
        }
        handled
    }

    pub(super) fn selected(&self, window: &Window) -> Option<String> {
        self.0
            .borrow()
            .nodes
            .iter()
            .find(|(_, n)| n.focus.is_focused(window))
            .map(|(id, _)| id.clone())
    }
    /// The selection after the focus change still waiting for its element to be drawn, if any.
    pub(super) fn destination(&self, window: &Window) -> Option<String> {
        let waiting = self.0.borrow().restore.clone();
        waiting.or_else(|| self.selected(window))
    }
    pub(super) fn remember_details_focus(&self, scope: String, id: String) {
        let mut state = self.0.borrow_mut();
        if state.scope.as_deref() == Some(scope.as_str()) {
            state.prior_focus.insert(scope, id);
        }
    }

    pub(super) fn focus_named(&self, id: &str, window: &mut Window, cx: &mut App) -> bool {
        let handle = self.0.borrow().nodes.get(id).map(|node| node.focus.clone());
        if let Some(handle) = handle {
            handle.focus(window, cx);
            true
        } else {
            false
        }
    }

    pub(super) fn reveal_focus(&self, id: String) {
        self.0.borrow_mut().restore = Some(id);
    }
}

fn distance(from: Bounds<Pixels>, to: Bounds<Pixels>, dir: Direction) -> Option<f32> {
    let f = from.center();
    let t = to.center();
    let dx = f32::from(t.x - f.x);
    let dy = f32::from(t.y - f.y);
    let (main, cross, extent) = match dir {
        Direction::Up => (-dy, dx, (from.size.width + to.size.width) / 2.),
        Direction::Down => (dy, dx, (from.size.width + to.size.width) / 2.),
        Direction::Left => (-dx, dy, (from.size.height + to.size.height) / 2.),
        Direction::Right => (dx, dy, (from.size.height + to.size.height) / 2.),
    };
    (main > 1.).then(|| {
        let cross = cross.abs();
        // Prefer shared rows/columns over a diagonal near neighbor. Otherwise favor
        // physical distance along the pressed direction and then off-axis displacement.
        let overlap_penalty = if cross >= f32::from(extent) { 2500. } else { 0. };
        overlap_penalty + main + cross * 1.65
    })
}
pub(super) fn scope(a: &Desktop) -> Option<String> {
    scope_with_season_sheet(a, false)
}

// The modal owns input while open, but retaining the painted focus registry
// lets closing it restore the exact invoking chip rather than the root.
pub(super) fn draw_scope(a: &Desktop) -> Option<String> {
    scope_with_season_sheet(a, true)
}

fn scope_with_season_sheet(a: &Desktop, keep_season_sheet: bool) -> Option<String> {
    if a.discovery.menu_open()
        || a.selected_profile.is_some()
        || a.fields.focus.is_some()
        || a.fields.marked.is_some()
        || a.preview.is_shown()
        || !keep_season_sheet && a.zoom.is_some()
        || matches!(a.page, Page::Details(_))
            && (!keep_season_sheet && a.series_ui.season_menu.is_some()
                || a.shuffle.is_some()
                || a.comments.modal_open())
        || a.stream_modal()
        || a.native_settings.trackers.modal()
        || a.native_settings.controls.modal()
        || a.library_lists.modal()
        || a.rating.is_some()
    {
        return None;
    }
    Some(match &a.page {
        Page::Section(tab) => format!("tab:{}", tab.label()),
        Page::Details(m) => format!("details:{}:{}", m.kind, m.id),
        Page::Streams { meta, video, .. } => format!("streams:{}:{}:{video}", meta.kind, meta.id),
        Page::Catalog(r) => format!("catalog:{}", services::settings::catalog_key(&r.catalog)),
        _ => return None,
    })
}

pub(super) fn target(
    view: Stateful<Div>,
    id: String,
    a: &Desktop,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let ring = super::shell::colors(a).focus_ring.to_rgb_u32();
    bare_target(view, id, a, cx, action).focus_visible(|s| s.border_2().border_color(rgb(ring)))
}

/// A target that shows its focus itself, with `Spatial::ring` around a part of it.
pub(super) fn bare_target(
    view: Stateful<Div>,
    id: String,
    a: &Desktop,
    cx: &Context<Player>,
    action: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let spatial = a.spatial.clone();
    let (focus, epoch) = {
        let mut state = spatial.0.borrow_mut();
        // Excluded routes retain their ordinary Tab/IME focus and pointer action.
        if state.scope.is_none() {
            return view;
        }
        let epoch = state.epoch;
        let node = state.nodes.entry(id.clone()).or_insert_with(|| Node {
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            seen: epoch,
            measured: None,
        });
        node.seen = epoch;
        (node.focus.clone(), epoch)
    };
    let focus_paint = focus.clone();
    let entity = cx.weak_entity();
    view.relative()
        .track_focus(&focus)
        .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
            let mods = event.keystroke.modifiers;
            if !event.is_held
                && !mods.platform
                && !mods.control
                && !mods.alt
                && !mods.shift
                && event.keystroke.key == "enter"
                && v.desktop.as_ref().is_some_and(|a| scope(a).is_some())
            {
                cx.stop_propagation();
                action(v, cx);
            }
        }))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    if !window.content_mask().bounds.intersects(&bounds)
                        || bounds.size.width <= gpui::px(4.)
                        || bounds.size.height <= gpui::px(4.)
                    {
                        return;
                    }
                    let mut s = spatial.0.borrow_mut();
                    if s.epoch != epoch {
                        return;
                    }
                    if let Some(node) = s.nodes.get_mut(&id) {
                        node.measured = Some((epoch, bounds))
                    }
                    if s.restore.as_deref() == Some(&id) {
                        s.restore = None;
                        let registry = spatial.clone();
                        let expected_scope = s.scope.clone();
                        let before = window.focused(cx);
                        window.defer(cx, move |w, cx| {
                            let allowed = {
                                let s = registry.0.borrow();
                                s.scope == expected_scope
                                    && s.nodes.get(&id).is_some_and(|n| n.focus == focus_paint)
                            };
                            let current = w.focused(cx);
                            let live_route = entity
                                .read_with(cx, |v, _| {
                                    v.commands.is_none()
                                        && (current == before
                                            || current.is_none()
                                            || current.as_ref() == Some(&v.focus))
                                        && v.desktop.as_ref().is_some_and(|a| {
                                            scope(a) == expected_scope
                                                && a.input_handles
                                                    .as_ref()
                                                    .and_then(|h| h.selected(w))
                                                    .is_none()
                                        })
                                })
                                .unwrap_or(false);
                            if allowed && live_route && w.is_window_active() {
                                focus_paint.focus(w, cx);
                            }
                        });
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
}

impl Player {
    pub(super) fn spatial_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.commands.is_some() {
            return false;
        }
        let mods = event.keystroke.modifiers;
        if mods.alt || mods.shift || mods.platform || mods.control {
            return false;
        }
        let Some(a) = self.desktop.as_ref().filter(|a| scope(a).is_some()) else {
            return false;
        };
        if a.input_handles
            .as_ref()
            .and_then(|handles| handles.selected(window))
            .is_some()
        {
            return false;
        }
        let registry = a.spatial.clone();
        let handled = super::streams::navigate_virtual(a, &event.keystroke.key, window)
            || Direction::parse(&event.keystroke.key)
                .is_some_and(|direction| registry.direction(direction, &self.focus, window, cx));
        if handled {
            cx.notify();
            cx.stop_propagation();
        }
        handled
    }

    #[allow(dead_code, reason = "physical driver attachment requires native validation")]
    pub(super) fn controller_input(
        &mut self,
        input: ControllerInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.controller_input_gated(input, None, window, cx)
    }

    pub(super) fn controller_input_gated(
        &mut self,
        input: ControllerInput,
        ticket: Option<super::controller::Ticket>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !window.is_window_active() || self.commands.is_some() {
            return false;
        }
        let Some(a) = self.desktop.as_ref().filter(|a| scope(a).is_some()) else {
            return false;
        };
        if a.input_handles
            .as_ref()
            .and_then(|h| h.selected(window))
            .is_some()
        {
            return false;
        }
        if matches!(input, ControllerInput::Accept)
            && !a
                .spatial
                .0
                .borrow()
                .nodes
                .values()
                .any(|n| n.focus.is_focused(window))
        {
            return false;
        }
        let key = match input {
            ControllerInput::Navigate(dir) => dir.key(),
            ControllerInput::Accept => "enter",
            ControllerInput::Back => "escape",
        };
        let entity = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let allowed = entity
                .read_with(cx, |v, _| {
                    v.commands.is_none()
                        && ticket.as_ref().is_none_or(|ticket| ticket.current(v, window))
                        && v.desktop.as_ref().is_some_and(|a| {
                            scope(a).is_some()
                                && a.input_handles
                                    .as_ref()
                                    .and_then(|h| h.selected(window))
                                    .is_none()
                                && (!matches!(input, ControllerInput::Accept)
                                    || a.spatial
                                        .0
                                        .borrow()
                                        .nodes
                                        .values()
                                        .any(|n| n.focus.is_focused(window)))
                        })
                })
                .unwrap_or(false);
            if allowed && window.is_window_active() {
                window.dispatch_keystroke(gpui::Keystroke::parse(key).expect("fixed navigation key"), cx);
            }
        });
        true
    }
}
