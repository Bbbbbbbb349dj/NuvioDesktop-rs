//! Measured original 0.1.44-beta editor chrome with the native scoped transaction model.
use super::*;
use gpui::{ClickEvent, ElementId, FontWeight, Role, SharedString, Stateful, img, svg};

fn action(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Player>,
    handler: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let handler = std::rc::Rc::new(handler);
    let click = handler.clone();
    let control = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .cursor_pointer()
        .focus_visible(|e| e.border_2().border_color(rgb(0xf5f5f5)))
        .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| click(v, cx)))
        .on_key_down(cx.listener(move |v, event: &gpui::KeyDownEvent, _, cx| {
            if !event.is_held
                && !event.keystroke.modifiers.modified()
                && matches!(event.keystroke.key.as_str(), "enter" | "space")
            {
                handler(v, cx);
                cx.stop_propagation();
            }
        }));
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let control = super::test_probe(control, label.as_ref());
    control
}

enum EditorMode {
    Collection { is_new: bool },
    Folder { is_new: bool },
}

fn chrome(mode: EditorMode, content: Div, can_save: bool, a: &Desktop, cx: &Context<Player>) -> Div {
    let (title, caption, title_size) = match mode {
        EditorMode::Collection { is_new: true } => (
            crate::locale::tr(cx, "collections_new", "New Collection"),
            crate::locale::tr(cx, "collections_editor_create_collection", "Create Collection"),
            38.25,
        ),
        EditorMode::Collection { is_new: false } => (
            crate::locale::tr(cx, "collections_editor_edit_collection", "Edit Collection"),
            crate::locale::tr(cx, "collections_editor_save_changes", "Save Changes"),
            38.25,
        ),
        EditorMode::Folder { is_new } => (
            if is_new {
                crate::locale::tr(cx, "collections_editor_new_folder", "New Folder")
            } else {
                crate::locale::tr(cx, "collections_editor_edit_folder", "Edit Folder")
            },
            crate::locale::tr(cx, "collections_editor_save", "Save"),
            38.75,
        ),
    };
    let palette = crate::desktop::shell::colors(a);
    let background = if a.appearance.amoled {
        0
    } else {
        palette.background.to_rgb_u32()
    };
    col()
        .gap_0()
        .size_full()
        .min_h_0()
        .bg(rgb(background))
        .child(
            row()
                .px(px(16.))
                .mt(px(6.))
                .h(px(56.))
                .gap(px(8.))
                .flex_none()
                .child(
                    action("collection-editor-back", "Back", cx, Player::back_screen)
                        .size(px(48.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(svg().path("nav-back").size(px(24.)).text_color(rgb(0xf5f7f8))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .relative()
                        .top(px(-0.5))
                        .text_size(px(title_size))
                        .line_height(px(46.))
                        .font_weight(FontWeight::BOLD)
                        .truncate()
                        .child(title),
                )
                .child(
                    div()
                        .id("collection-editor-fullscreen")
                        .role(Role::Button)
                        .aria_label("Toggle fullscreen")
                        .tab_index(0)
                        .cursor_pointer()
                        .size(px(48.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .focus_visible(|e| e.border_2().border_color(rgb(0xf5f5f5)))
                        .child(img("collection-fullscreen").size(px(24.)))
                        .on_click(|_, w, _| w.toggle_fullscreen()),
                ),
        )
        .child(
            div()
                .id("collection-editor-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(content.px(px(16.)).pt(px(12.)).pb(px(12.))),
        )
        .child(
            div()
                .px(px(16.))
                .py(px(12.))
                .flex_none()
                .bg(rgb(background))
                .child(
                    action("collection-editor-done", caption, cx, move |v, cx| {
                        if can_save {
                            v.save_editor_draft(cx)
                        }
                    })
                    .tab_stop(can_save)
                    .when(!can_save, |node| node.opacity(0.55))
                    .w_full()
                    .h(px(52.))
                    .rounded(px(16.))
                    .bg(rgb(palette.secondary.to_rgb_u32()))
                    .text_color(rgb(palette.on_secondary.to_rgb_u32()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(caption),
                ),
        )
}

fn field(
    text: String,
    placeholder: &'static str,
    edit: TextEdit,
    id: &'static str,
    a: &Desktop,
    cx: &Context<Player>,
) -> Stateful<Div> {
    let value = text.clone();
    let empty = text.is_empty();
    let display = if empty { placeholder.to_owned() } else { text };
    action(id, format!("Edit {placeholder}"), cx, move |v, cx| {
        v.begin_collection_text(edit.clone(), value.clone(), cx)
    })
    .h(px(56.))
    .w_full()
    .px(px(15.))
    .rounded(px(12.))
    .flex()
    .items_center()
    .min_w_0()
    .border_1()
    .border_color(rgb(0x282b2b))
    .bg(rgb(crate::desktop::shell::colors(a).background_card.to_rgb_u32()))
    .text_size(px(16.))
    .when(empty, |v| v.text_color(rgb(0x9ca0a6)))
    .child(div().truncate().child(display))
}

fn surface(a: &Desktop) -> Div {
    col()
        .gap_0()
        .w_full()
        .rounded(px(24.))
        .p(px(18.))
        .bg(rgb(crate::desktop::shell::colors(a)
            .background_elevated
            .to_rgb_u32()))
}

fn section(label: &'static str) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(15.))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(0x9ca0a6))
        .child(label)
}

fn title(label: &'static str) -> Div {
    div()
        .text_size(px(16.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}

fn note(label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(15.))
        .line_height(px(19.))
        .text_color(rgb(0x9ca0a6))
        .child(label.into())
}

fn switch(
    id: &'static str,
    label: &'static str,
    info: &'static str,
    on: bool,
    a: &Desktop,
    cx: &Context<Player>,
    handler: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let palette = crate::desktop::shell::colors(a);
    action(
        id,
        format!("{label}: {}", if on { "On" } else { "Off" }),
        cx,
        handler,
    )
    .role(Role::Switch)
    .aria_toggled(if on {
        gpui::Toggled::True
    } else {
        gpui::Toggled::False
    })
    .flex()
    .flex_row()
    .items_center()
    .justify_between()
    .gap(px(12.))
    .w_full()
    .min_h(px(48.))
    .child(col().gap_0().min_w_0().child(title(label)).child(note(info)))
    .child(
        div()
            .relative()
            .flex_none()
            .w(px(52.))
            .h(px(32.))
            .rounded(px(16.))
            .bg(rgb(if on {
                palette.secondary.to_rgb_u32()
            } else {
                0x49454f
            }))
            .when(!on, |el| el.border_2().border_color(rgb(0x303033)))
            .child(
                div()
                    .absolute()
                    .top(px(if on { 4. } else { 6. }))
                    .left(px(if on { 24. } else { 6. }))
                    .size(px(if on { 24. } else { 16. }))
                    .rounded(px(12.))
                    .bg(rgb(if on {
                        palette.on_secondary.to_rgb_u32()
                    } else {
                        0x9a9da4
                    })),
            ),
    )
}

fn chip(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    check: bool,
    cx: &Context<Player>,
    handler: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    action(
        id,
        format!("{label}{}", if selected { " (selected)" } else { "" }),
        cx,
        handler,
    )
    .h(px(32.))
    .px(px(15.))
    .flex_none()
    .rounded(px(8.))
    .flex()
    .items_center()
    .justify_center()
    .gap(px(8.))
    .border_1()
    .border_color(rgb(if selected { 0x4a4458 } else { 0x49454f }))
    .when(selected, |x| x.bg(rgb(0x4a4458)))
    .text_color(rgb(if selected { 0xe7dff5 } else { 0x9ca0a6 }))
    .text_size(px(14.))
    .font_weight(FontWeight::SEMIBOLD)
    .when(selected && check, |e| e.child("✓"))
    .child(label)
}

fn quiet(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Player>,
    handler: impl Fn(&mut Player, &mut Context<Player>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    action(id, label.clone(), cx, handler)
        .h(px(40.))
        .px(px(12.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .flex_none()
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

pub(super) fn collection(c: &Collection, a: &Desktop, cx: &Context<Player>) -> Div {
    let id = c.id.clone();
    let pin = c.pin_to_top;
    let (parent, add) = (id.clone(), id.clone());
    let mut body=col().gap(px(12.))
        .child(field(c.title.clone(),"Collection name",TextEdit::CollectionName(id.clone()),"rename-collection",a,cx))
        .child(field(c.backdrop_image_url.clone().unwrap_or_default(),"Backdrop image URL (optional)",TextEdit::Backdrop(id.clone()),"collection-backdrop",a,cx))
        .child(surface(a).min_h(px(84.)).child(switch("collection-pin","Pin Above Catalogs",
            "Show this collection above all regular home catalogs. Multiple pinned collections follow collection creation order.",pin,a,cx,
            move|v,cx|v.collection_change(CollectionChange::Pin(parent.clone(),!pin),Place::Collection(parent.clone()),0,cx))))
        .child(surface(a).min_h(px(111.)).gap(px(15.)).child(title(crate::locale::tr(cx,"collections_editor_view_mode","View Mode")))
            .child([("TABBED_GRID",crate::locale::tr(cx,"collections_editor_view_mode_tabs","Tabs")),
                ("ROWS",crate::locale::tr(cx,"collections_editor_view_mode_rows","Rows"))]
                .into_iter().fold(row().gap(px(8.)).flex_wrap(), |line, (mode,label)| {
                    let owner = id.clone();
                    let selected = c.view_mode == mode;
                    line.child(chip(SharedString::from(format!("collection-view-mode-{mode}")), label, selected, true, cx, move |v,cx| {
                        v.collection_change(CollectionChange::ViewMode(owner.clone(), mode.into()),
                            Place::Collection(owner.clone()),0,cx);
                    }).min_w(px(if mode == "TABBED_GRID" {84.} else {72.})).role(Role::Tab).aria_selected(selected))
                })))
        .child(surface(a).min_h(px(84.)).child({
            let owner = id.clone();
            let show = c.show_all_tab;
            switch("collection-show-all",crate::locale::tr(cx,"collections_editor_show_all_tab","Show \"All\" Tab"),
                crate::locale::tr(cx,"collections_editor_show_all_tab_desc","Combine all catalogs into one tab."),show,a,cx,
                move |v,cx| v.collection_change(CollectionChange::ShowAll(owner.clone(),!show),
                    Place::Collection(owner.clone()),0,cx))
        }))
        .child(row().justify_between().min_h(px(48.)).child(section("Folders"))
            .child(quiet("collection-add-folder","+ Add Folder",cx,move |v,cx|
                v.editor_add_folder_draft(add.clone(),cx))));
    for (index, f) in c.folders.iter().enumerate() {
        let (parent, folder) = (id.clone(), f.id.clone());
        let mut controls = row().justify_end().flex_wrap();
        for (up, show) in [(true, index > 0), (false, index + 1 < c.folders.len())] {
            if show {
                let (parent, folder) = (parent.clone(), folder.clone());
                controls = controls.child(
                    quiet(
                        (if up { "folder-up" } else { "folder-down" }, index),
                        if up { "Move up" } else { "Move down" },
                        cx,
                        move |v, cx| {
                            v.collection_change(
                                CollectionChange::MoveFolder(parent.clone(), folder.clone(), up),
                                Place::Collection(parent.clone()),
                                0,
                                cx,
                            )
                        },
                    )
                    .h(px(34.)),
                );
            }
        }
        let (pc, fc) = (parent.clone(), folder.clone());
        controls = controls
            .child(
                quiet(("folder-manage", index), "Edit folder", cx, move |v, cx| {
                    v.editor_open(Place::Folder(pc.clone(), fc.clone()), cx)
                })
                .h(px(34.)),
            )
            .child(
                quiet(
                    ("collection-folder-remove", index),
                    "Delete…",
                    cx,
                    move |v, cx| {
                        v.confirm_collection(
                            "Delete folder?".into(),
                            "This removes the folder and its catalog selections, not its media.",
                            CollectionChange::DeleteFolder(parent.clone(), folder.clone()),
                            Place::Collection(parent.clone()),
                            1,
                            cx,
                        )
                    },
                )
                .h(px(34.)),
            );
        body = body.child(
            surface(a)
                .min_h(px(117.))
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(20.))
                        .child(f.title.clone()),
                )
                .child(note(format!(
                    "{} source(s) · {}",
                    f.resolved_sources().len(),
                    match f.tile_shape.as_str() {
                        "wide" | "landscape" => "Wide",
                        "square" => "Square",
                        _ => "Poster",
                    }
                )))
                .child(controls),
        );
    }
    if c.folders.is_empty() {
        body = body.child(
            surface(a)
                .child(title("No folders"))
                .child(note("Add a folder to organize catalogs in this collection.")),
        );
    }
    chrome(
        EditorMode::Collection {
            is_new: a
                .collection_draft
                .as_ref()
                .is_some_and(|draft| draft.is_new_collection(&c.id)),
        },
        body,
        !c.title.trim().is_empty() && !a.loading,
        a,
        cx,
    )
}

pub(super) fn folder(parent: &str, f: &CollectionFolder, a: &Desktop, cx: &Context<Player>) -> Div {
    let (c, id) = (parent.to_owned(), f.id.clone());
    let (cc, ff) = (c.clone(), id.clone());
    let has_emoji = f.cover_emoji.is_some();
    let has_image = f.cover_image_url.is_some();
    let mut covers = row().gap(px(8.)).flex_wrap();
    covers = covers.child(chip(
        "folder-cover-none",
        "None",
        !has_emoji && !has_image,
        false,
        cx,
        move |v, cx| {
            if has_emoji || has_image {
                v.collection_change(
                    CollectionChange::ClearCover(cc.clone(), ff.clone()),
                    Place::Folder(cc.clone(), ff.clone()),
                    0,
                    cx,
                )
            }
        },
    ));
    for (id_key, label, active, edit, value) in [
        (
            "folder-cover-emoji",
            "Emoji",
            has_emoji,
            TextEdit::Emoji(c.clone(), id.clone()),
            f.cover_emoji.clone().unwrap_or_default(),
        ),
        (
            "folder-cover-image",
            "Image URL",
            has_image,
            TextEdit::Cover(c.clone(), id.clone()),
            f.cover_image_url.clone().unwrap_or_default(),
        ),
    ] {
        covers = covers.child(chip(id_key, label, active, false, cx, move |v, cx| {
            v.begin_collection_text(edit.clone(), value.clone(), cx)
        }));
    }
    let mut shapes = row().gap(px(8.)).flex_wrap();
    for (index, (key, label)) in [("poster", "Poster"), ("square", "Square"), ("landscape", "Wide")]
        .into_iter()
        .enumerate()
    {
        let (pc, fc) = (c.clone(), id.clone());
        let selected = f.tile_shape == key || (key == "landscape" && f.tile_shape == "wide");
        shapes = shapes.child(chip(
            ("folder-shape", index),
            label,
            selected,
            true,
            cx,
            move |v, cx| {
                if !selected {
                    v.collection_change(
                        CollectionChange::Shape(pc.clone(), fc.clone(), key.into()),
                        Place::Folder(pc.clone(), fc.clone()),
                        0,
                        cx,
                    )
                }
            },
        ));
    }
    let (pc, fc) = (c.clone(), id.clone());
    let hidden = f.hide_title;
    let mut sources = surface(a).gap(px(8.));
    let entry = f.resolved_sources();
    if entry.is_empty() {
        sources = sources.child(note("No catalog sources yet."))
    }
    for (index, source) in entry.into_iter().enumerate() {
        let text = describe_source(&source, index);
        let hint = text.clone();
        let (c, id) = (c.clone(), id.clone());
        sources = sources.child(row().justify_between().flex_wrap().child(text).child(quiet(
            ("remove-folder-source", index),
            "Remove…",
            cx,
            move |v, cx| {
                v.confirm_collection(
                    format!("Remove {hint}?"),
                    "This removes the source from this folder, not the addon.",
                    CollectionChange::RemoveSource(c.clone(), id.clone(), index, Box::new(source.clone())),
                    Place::Folder(c.clone(), id.clone()),
                    1,
                    cx,
                )
            },
        )));
    }
    let (ca, fa) = (c.clone(), id.clone());
    let body=col().gap(px(12.))
        .child(surface(a).min_h(px(55.)).child(note("Set the folder identity, presentation, and catalog sources with the same structure as the main collections editor.")))
        .child(col().gap(px(8.)).child(section("Basics")).child(surface(a).child(field(f.title.clone(),"Folder name",
            TextEdit::FolderName(c.clone(),id.clone()),"folder-name",a,cx))))
        .child(col().gap(px(8.)).child(section("Appearance"))
            .child(surface(a).min_h(px(179.)).child(title("Cover")).child(div().mt(px(15.)).child(covers))
                .child(div().mt(px(20.)).h(px(56.)).px(px(15.)).rounded(px(12.)).flex().items_center()
                    .bg(rgb(crate::desktop::shell::colors(a).background_card.to_rgb_u32()))
                    .child(note("Animated GIF covers aren’t available in this desktop frontend."))))
            .child(surface(a).min_h(px(231.)).child(title("Tile Shape")).child(div().mt(px(15.)).child(shapes))
                .child(col().gap_0().mt(px(23.)).child(title("Show GIF When Configured")).child(note("The stored preference is preserved.")))
                .child(div().mt(px(15.)).child(switch("folder-hide-title","Hide Title","Only show the cover image",hidden,a,cx,move|v,cx|
                    v.collection_change(CollectionChange::HideTitle(pc.clone(),fc.clone(),!hidden),Place::Folder(pc.clone(),fc.clone()),0,cx))))))
        .child(row().justify_between().min_h(px(44.)).child(section("Catalog Sources"))
            .child(quiet("folder-add-source","+ Add Catalog",cx,move|v,cx|v.editor_catalogs(ca.clone(),fa.clone(),cx))))
        .child(sources)
        .child(quiet("delete-folder","Delete folder…",cx,move|v,cx|v.confirm_collection(
            "Delete folder?".into(),"This removes the folder and its catalog selections, not its media.",
            CollectionChange::DeleteFolder(c.clone(),id.clone()),Place::Collection(c.clone()),2,cx)));
    chrome(
        EditorMode::Folder {
            is_new: a
                .collection_draft
                .as_ref()
                .is_some_and(|draft| draft.is_new_folder(parent, &f.id)),
        },
        body,
        !f.title.trim().is_empty() && !a.loading,
        a,
        cx,
    )
}
