//! The native Discover popup is attached to its chip, not inserted into the result grid.
use super::*;
use gpui::{
    FocusHandle, FontWeight, KeyDownEvent, Role, ScrollHandle, Stateful, Window, anchored, canvas, deferred,
    px, rgb, svg,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

#[derive(Clone)]
enum Action {
    Catalog(Catalog),
    Genre(Catalog, Option<String>),
}
#[derive(Clone)]
struct OptionRow {
    label: String,
    selected: bool,
    action: Action,
}

fn options(d: &Discovery, filter: Filter) -> Vec<OptionRow> {
    match filter {
        Filter::Kind => {
            let types: BTreeSet<_> = d
                .sources
                .iter()
                .map(|catalog| catalog.entry.kind.as_str())
                .collect();
            types
                .into_iter()
                .filter_map(|kind| {
                    let source = d.sources.iter().find(|c| c.entry.kind == kind)?.clone();
                    Some(OptionRow {
                        label: kind_label(kind).into(),
                        selected: d.kind.as_deref() == Some(kind),
                        action: Action::Catalog(source),
                    })
                })
                .collect()
        }
        Filter::Catalog => d
            .sources
            .iter()
            .filter(|c| Some(&c.entry.kind) == d.kind.as_ref())
            .cloned()
            .map(|catalog| OptionRow {
                selected: d.selected.as_deref() == Some(key(&catalog).as_str()),
                label: catalog.entry.name.clone(),
                action: Action::Catalog(catalog),
            })
            .collect(),
        Filter::Genre => {
            let Some(source) = d
                .sources
                .iter()
                .find(|c| d.selected.as_deref() == Some(key(c).as_str()))
            else {
                return Vec::new();
            };
            let Some(extra) = source.entry.extra("genre") else {
                return Vec::new();
            };
            let all = (!extra.is_required).then_some(None);
            all.into_iter()
                .chain(extra.options.iter().cloned().map(Some))
                .map(|genre| OptionRow {
                    selected: genre == d.genre,
                    label: genre.clone().unwrap_or_else(|| "All Genres".into()),
                    action: Action::Genre(source.clone(), genre),
                })
                .collect()
        }
    }
}

pub(super) struct Popup {
    filter: Filter,
    entries: Vec<OptionRow>,
    cursor: usize,
    keyboard: bool,
    focus: FocusHandle,
    previous: Rc<RefCell<Option<FocusHandle>>>,
    grab_focus: Rc<Cell<bool>>,
    live: Rc<Cell<bool>>,
    scroll: ScrollHandle,
}

impl Drop for Popup {
    fn drop(&mut self) {
        self.live.set(false);
    }
}

pub(super) fn open(v: &mut Player, filter: Filter, cx: &mut Context<Player>) {
    let entries = options(&v.app().discovery, filter);
    if entries.is_empty() {
        return;
    }
    v.app().preview.clear();
    let cursor = entries.iter().position(|row| row.selected).unwrap_or(0);
    let focus = cx.focus_handle().tab_stop(true);
    let previous = Rc::new(RefCell::new(None));
    let scroll = ScrollHandle::new();
    if cursor > 4 {
        scroll.scroll_to_item(cursor);
    }
    v.app().discovery.popup = Some(Popup {
        filter,
        entries,
        cursor,
        keyboard: false,
        focus,
        previous,
        grab_focus: Rc::new(Cell::new(true)),
        live: Rc::new(Cell::new(true)),
        scroll,
    });
    cx.notify()
}

pub(super) fn dismiss(v: &mut Player, window: &mut Window, cx: &mut Context<Player>) -> bool {
    let Some(open) = v.app().discovery.popup.take() else {
        return false;
    };
    let previous = open
        .previous
        .borrow_mut()
        .take()
        .unwrap_or_else(|| v.focus.clone());
    previous.focus(window, cx);
    cx.notify();
    true
}

fn select(v: &mut Player, row: OptionRow, w: &mut Window, cx: &mut Context<Player>) {
    if !dismiss(v, w, cx) || row.selected {
        return;
    }
    let (source, selected_genre) = match row.action {
        Action::Catalog(source) => (source, None),
        Action::Genre(source, genre) => (source, Some(genre)),
    };
    let id = key(&source);
    let Some(catalog) = v
        .app()
        .discovery
        .sources
        .iter()
        .find(|c| key(c) == id && usable(c))
        .cloned()
    else {
        return;
    };
    let genre = selected_genre.unwrap_or_else(|| first_genre(&catalog));
    let extra = catalog.entry.extra("genre");
    if (genre.is_none() && extra.is_some_and(|extra| extra.is_required))
        || genre
            .as_ref()
            .is_some_and(|chosen| !extra.is_some_and(|extra| extra.options.contains(chosen)))
    {
        return;
    }
    v.discover_page(catalog, genre, false, cx);
}

fn key_down(v: &mut Player, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Player>) {
    let key = event.keystroke.key.as_str();
    let mods = event.keystroke.modifiers;
    if mods.alt || mods.control || mods.platform {
        return;
    }
    if key == "escape" {
        if dismiss(v, window, cx) {
            cx.stop_propagation()
        }
        return;
    }
    let Some(open) = v.app().discovery.popup.as_mut() else {
        return;
    };
    let last = open.entries.len() - 1;
    match key {
        "up" => open.cursor = open.cursor.saturating_sub(1),
        "down" => open.cursor = (open.cursor + 1).min(last),
        "home" => open.cursor = 0,
        "end" => open.cursor = last,
        "tab" if mods.shift => open.cursor = if open.cursor == 0 { last } else { open.cursor - 1 },
        "tab" => open.cursor = (open.cursor + 1) % open.entries.len(),
        "enter" | "space" if !event.is_held => {
            let row = open.entries[open.cursor].clone();
            cx.stop_propagation();
            select(v, row, window, cx);
            return;
        }
        "enter" | "space" => {
            cx.stop_propagation();
            return;
        }
        _ => return,
    }
    open.keyboard = true;
    open.scroll.scroll_to_item(open.cursor);
    cx.stop_propagation();
    cx.notify()
}

fn panel(open: &Popup, cx: &Context<Player>) -> Stateful<Div> {
    let focus = open.focus.clone();
    let previous = open.previous.clone();
    let grab = open.grab_focus.clone();
    let live = open.live.clone();
    let width = open
        .entries
        .iter()
        .map(|row| row.label.chars().count())
        .max()
        .unwrap_or(1) as f32
        * 8.
        + 48.;
    let mut surface = col()
        .id("discover-popup")
        .role(Role::Menu)
        .track_focus(&open.focus)
        .w(px(width.clamp(180., 360.)))
        .max_h(px(320.))
        .py(px(8.))
        .gap_0()
        .rounded(px(12.))
        .bg(rgb(0x222222))
        .occlude()
        .overflow_y_scroll()
        .restrict_scroll_to_axis()
        .track_scroll(&open.scroll)
        .on_mouse_down_out(cx.listener(|v, _, window, cx| {
            if dismiss(v, window, cx) {
                cx.stop_propagation()
            }
        }))
        .on_key_down(cx.listener(key_down))
        .child(
            canvas(
                |_, _, _| (),
                move |_bounds, _, window, cx| {
                    if grab.replace(false) {
                        let handle = focus.clone();
                        *previous.borrow_mut() = window.focused(cx);
                        let live = live.clone();
                        window.defer(cx, move |window, cx| {
                            if live.get() {
                                handle.focus(window, cx)
                            }
                        });
                    }
                },
            )
            .absolute()
            .inset_0(),
        );
    for (i, item) in open.entries.iter().enumerate() {
        let choice = item.clone();
        let highlighted = open.keyboard && open.cursor == i;
        surface = surface.child(
            row()
                .id(("discover-option", i))
                .role(Role::MenuItem)
                .aria_label(item.label.clone())
                .aria_selected(item.selected)
                .w_full()
                .h(px(48.))
                .flex_none()
                .px(px(12.))
                .gap_2()
                .justify_between()
                .cursor_pointer()
                .when(highlighted, |el| el.bg(rgb(0x414141)))
                .hover(|el| el.bg(rgb(0x373737)))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(15.1))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xf5f7f8))
                        .child(item.label.clone()),
                )
                .when(item.selected, |el| {
                    el.child(
                        svg()
                            .path("icon-check")
                            .size(px(20.))
                            .mr(px(4.))
                            .flex_none()
                            .text_color(rgb(0xf5f7f8)),
                    )
                })
                .on_click(cx.listener(move |v, _, window, cx| select(v, choice.clone(), window, cx))),
        );
    }
    surface
}

pub(super) fn chip(a: &Desktop, filter: Filter, i: usize, label: &str, cx: &Context<Player>) -> Div {
    let d = &a.discovery;
    let enabled = match filter {
        Filter::Genre => d
            .sources
            .iter()
            .find(|c| d.selected.as_deref() == Some(key(c).as_str()))
            .and_then(|c| c.entry.extra("genre"))
            .is_some_and(|extra| !extra.options.is_empty()),
        _ => !options(d, filter).is_empty(),
    };
    let open = d.popup.as_ref().filter(|open| open.filter == filter);
    let mut content = row()
        .id(("discover-filter", i))
        .h(px(34.))
        .px(px(12.))
        .gap(px(6.))
        .flex_none()
        .rounded(px(12.))
        .bg(rgb(0x1a1a1a))
        .text_color(rgb(if enabled { 0xf5f7f8 } else { 0x484c50 }))
        .child(
            div()
                .text_size(px(15.12))
                .font_weight(FontWeight::SEMIBOLD)
                .max_w(px(180.))
                .truncate()
                .child(label.to_owned()),
        )
        .child(
            svg()
                .path("dropdown-chevron")
                .size(px(18.))
                .flex_none()
                .text_color(rgb(if enabled { 0x969da4 } else { 0x303235 })),
        );
    if enabled {
        content = content
            .role(Role::Button)
            .aria_label(label.to_owned())
            .aria_expanded(open.is_some())
            .tab_index(0)
            .cursor_pointer()
            .hover(|chip| chip.bg(rgb(0x272727)))
            .on_click(cx.listener(move |v, _, window, cx| {
                if v.app()
                    .discovery
                    .popup
                    .as_ref()
                    .is_some_and(|menu| menu.filter == filter)
                {
                    dismiss(v, window, cx);
                } else {
                    self::open(v, filter, cx);
                }
            }))
            .on_key_down(cx.listener(move |v, event: &KeyDownEvent, _, cx| {
                let plain = !event.keystroke.modifiers.modified();
                if plain
                    && !event.is_held
                    && (event.keystroke.key == "space"
                        || event.keystroke.key == "enter" && super::super::spatial::scope(v.app()).is_none())
                {
                    cx.stop_propagation();
                    self::open(v, filter, cx)
                }
            }));
        content =
            super::super::spatial::target(content, format!("discover:filter:{i}"), a, cx, move |v, cx| {
                self::open(v, filter, cx)
            });
    }
    let mut wrapper = div().relative().flex_none().child(content);
    if let Some(open) = open {
        wrapper = wrapper.child(deferred(
            div().absolute().top(px(34.)).left_0().child(
                anchored()
                    .snap_to_window_with_margin(px(8.))
                    .child(panel(open, cx)),
            ),
        ));
    }
    wrapper
}
