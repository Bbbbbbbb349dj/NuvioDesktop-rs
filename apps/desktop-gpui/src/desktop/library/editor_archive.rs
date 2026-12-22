use super::editor::{Editor, refresh_return_routes};
use super::*;
use crate::services::library::archive::{Archive, CloudAction};
use gpui::PathPromptOptions;

pub(super) fn actions(a: &Desktop, cx: &Context<Player>) -> Div {
    row()
        .flex_wrap()
        .child(button(
            "collection-import",
            "Import JSON…",
            cx,
            Player::select_collection_import,
        ))
        .child(button(
            "collection-export",
            "Export JSON…",
            cx,
            Player::select_collection_export,
        ))
        .when(matches!(a.host, Some(super::super::Host::Cloud(_))), |strip| {
            strip
                .child(button(
                    "collection-pull",
                    "Download cloud collections…",
                    cx,
                    |v, cx| v.confirm_cloud_collection(CloudAction::Pull, cx),
                ))
                .child(button("collection-push", "Upload collections…", cx, |v, cx| {
                    v.confirm_cloud_collection(CloudAction::Push, cx)
                }))
        })
}

pub(super) fn import_confirmation(archive: &Arc<Archive>, cx: &Context<Player>) -> Div {
    let apply = archive.clone();
    let count = archive.collections.len();
    col().max_w(px(580.)).child(heading("Replace local collections?"))
        .child(format!("{count} {} in the selected file. Applying it replaces collections for this profile on this device. It does not upload anything.",if count==1{"collection"}else{"collections"}))
        .child(row().child(button("archive-cancel","Cancel",cx,Player::back_screen))
            .child(button("archive-confirm","Replace local collections",cx,move|v,cx|v.apply_collection_import(apply.clone(),cx))))
}

pub(super) fn cloud_confirmation(action: CloudAction, cx: &Context<Player>) -> Div {
    let (title, details, label) = match action {
        CloudAction::Pull => (
            "Replace local collections?",
            "Download this profile’s cloud collections and replace its local collections. If no server copy exists, nothing is replaced.",
            "Download and replace",
        ),
        CloudAction::Push => (
            "Replace cloud collections?",
            "Upload this profile’s local collections and replace its cloud copy on every device. Nothing is sent when the account has changes this computer has not downloaded.",
            "Upload and replace",
        ),
    };
    col().max_w(px(580.)).child(heading(title)).child(details).child(
        row()
            .child(button(
                "cloud-collection-cancel",
                "Cancel",
                cx,
                Player::back_screen,
            ))
            .child(button("cloud-collection-confirm", label, cx, move |v, cx| {
                v.apply_cloud_collections(action, cx)
            })),
    )
}

impl Player {
    fn select_collection_import(&mut self, cx: &mut Context<Self>) {
        if self.picker_open || self.app().loading || self.app().data.is_none() {
            return;
        }
        self.picker_open = true;
        let generation = self.app().generation;
        let chooser = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import collection JSON".into()),
        });
        cx.spawn(async move |this, cx| {
            let response = chooser.await;
            let _ = this.update(cx, |v, cx| {
                v.picker_open = false;
                if v.app().generation != generation
                    || !matches!(v.app().page, Page::LibraryExtras(Screen::Editor(Editor::List(_))))
                {
                    return;
                }
                match response {
                    Ok(Ok(Some(paths))) => {
                        let Some(path) = paths.into_iter().next() else {
                            return;
                        };
                        v.job(async move { Archive::read(&path) }, cx, |v, a, cx| {
                            v.show_editor(Editor::Import(Arc::new(a)), true, cx)
                        });
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        v.app().notice = Some("The system archive picker is unavailable.".into());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn select_collection_export(&mut self, cx: &mut Context<Self>) {
        if self.picker_open || self.app().loading {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let Some(folder) = dirs::document_dir().or_else(dirs::home_dir) else {
            self.app().notice = Some("Could not locate a folder for the archive.".into());
            cx.notify();
            return;
        };
        let generation = self.app().generation;
        self.picker_open = true;
        let chooser = cx.prompt_for_new_path(&folder, Some("nuvio-collections.json"));
        cx.spawn(async move |entity, cx| {
            let response = chooser.await;
            let _ = entity.update(cx, |v, cx| {
                v.picker_open = false;
                if v.app().generation != generation
                    || !matches!(v.app().page, Page::LibraryExtras(Screen::Editor(Editor::List(_))))
                {
                    return;
                }
                match response {
                    Ok(Ok(Some(path))) => {
                        v.job(
                            async move { data.export_archive()?.write(&path) },
                            cx,
                            |v, _, _| v.app().notice = Some("Collection JSON saved.".into()),
                        );
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        v.app().notice = Some("The system archive picker is unavailable.".into());
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn confirm_cloud_collection(&mut self, action: CloudAction, cx: &mut Context<Self>) {
        self.show_editor(Editor::Cloud(action), true, cx)
    }
    fn apply_cloud_collections(&mut self, action: CloudAction, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading
            || !matches!(&a.page,Page::LibraryExtras(Screen::Editor(Editor::Cloud(chosen))) if *chosen==action)
        {
            return;
        }
        let (Some(d), Some(super::super::Host::Cloud(accounts))) = (a.data.clone(), a.host.clone()) else {
            return;
        };
        self.job(
            async move { d.sync_collections(&accounts, action).await },
            cx,
            move |v, list, cx| {
                v.finish_collection_transfer(
                    list,
                    if action == CloudAction::Pull {
                        "Checked and applied the cloud collections."
                    } else {
                        "Collections uploaded."
                    },
                    cx,
                )
            },
        );
    }
    fn apply_collection_import(&mut self, archive: Arc<Archive>, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading
            || !matches!(&a.page,Page::LibraryExtras(Screen::Editor(Editor::Import(current))) if Arc::ptr_eq(current,&archive))
        {
            return;
        }
        let Some(d) = a.data.clone() else { return };
        self.job(async move { d.replace_archive(&archive) }, cx, |v, list, cx| {
            v.finish_collection_transfer(list, "Collections imported on this device.", cx)
        });
    }
    fn finish_collection_transfer(
        &mut self,
        list: Vec<Collection>,
        message: &'static str,
        cx: &mut Context<Self>,
    ) {
        let list = Arc::new(list);
        let a = self.app();
        a.home_collections = list.as_ref().clone();
        a.back.pop();
        refresh_return_routes(&mut a.back, &list);
        self.show_editor(Editor::List(list), false, cx);
        self.app().notice = Some(message.into());
        cx.notify();
    }
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, WindowHandle};
    use std::time::{Duration, Instant};
    fn act<R>(
        cx: &mut TestAppContext,
        win: WindowHandle<Player>,
        call: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        cx.update(|cx| win.update(cx, |v, _, cx| call(v, cx)).unwrap())
    }
    fn wait(cx: &mut TestAppContext, win: WindowHandle<Player>, state: impl Fn(&mut Player) -> bool) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if act(cx, win, |v, _| state(v)) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "No archive route state change"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[gpui::test]
    fn native_archive_picker_round_trip(cx: &mut TestAppContext) {
        // Archive I/O wakes the GPUI foreground task from the Tokio worker.
        cx.background_executor.allow_parking();
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("input.json");
        let target = root.path().join("output.json");
        let text = r#"[{"id":"fixture","title":"Picker fixture","opaque":{"futureId":"saved"}}]"#;
        std::fs::write(&source, text).unwrap();
        let d = crate::services::library::test_profile_data(
            Arc::new(nuvio_storage::Database::open_in_memory().unwrap()),
            1,
        )
        .unwrap();
        let fixture = d.clone();
        let win = cx.add_window(|w, cx| {
            let mut p = Player::new(w, cx);
            let mut app = Desktop::new();
            app.loading = false;
            app.host = Some(super::super::super::Host::Local(fixture.db.clone()));
            app.data = Some(fixture);
            app.page = Page::LibraryExtras(Screen::Editor(Editor::List(Arc::default())));
            p.desktop = Some(app);
            p
        });
        act(cx, win, Player::select_collection_import);
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|o| {
            assert!(o.files && !o.multiple && !o.directories);
            Some(vec![source.clone()])
        });
        wait(cx, win, |v| {
            matches!(
                v.app().page,
                Page::LibraryExtras(Screen::Editor(Editor::Import(_)))
            )
        });
        assert!(
            d.collections().unwrap().is_empty(),
            "picker and preview are read-only"
        );
        act(cx, win, |v, cx| {
            let Page::LibraryExtras(Screen::Editor(Editor::Import(a))) = &v.app().page else {
                panic!("missing preview")
            };
            let a = a.clone();
            v.apply_collection_import(a, cx)
        });
        wait(
            cx,
            win,
            |v| matches!(&v.app().page,Page::LibraryExtras(Screen::Editor(Editor::List(list))) if list.len()==1),
        );
        assert_eq!(d.collections().unwrap()[0].title, "Picker fixture");
        act(cx, win, Player::select_collection_export);
        assert!(cx.did_prompt_for_new_path());
        cx.simulate_new_path_selection(|_| Some(target.clone()));
        wait(cx, win, |v| {
            v.app().notice.as_deref() == Some("Collection JSON saved.")
        });
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(target).unwrap()).unwrap(),
            serde_json::from_str::<serde_json::Value>(text).unwrap()
        );
    }
}
