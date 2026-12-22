//! The only launch entry is a deliberate user action and a native single-file picker.
use super::*;
use crate::services::external_player::Kind;

impl Player {
    pub(super) fn pick_external_local(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.picker_open || self.commands.is_some() {
            return;
        }
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.picker_open = true;
        let selection = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(format!("Open local video with {}", kind.label()).into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = selection.await;
            let _ = this.update(cx, move |v, cx| {
                v.picker_open = false;
                let matches = v
                    .desktop
                    .as_ref()
                    .and_then(|a| a.data.as_ref())
                    .is_some_and(|current| {
                        current.profile == data.profile && Arc::ptr_eq(&current.db, &data.db)
                    });
                if !matches {
                    return;
                }
                match picked {
                    Ok(Ok(Some(mut paths))) if paths.len() == 1 => {
                        let path = paths.pop().unwrap();
                        v.job(
                            async move {
                                tokio::task::spawn_blocking(move || data.launch_external_local(kind, &path))
                                    .await
                                    .map_err(|_| "External playback was interrupted.".to_owned())?
                            },
                            cx,
                            move |v, _, _| {
                                v.app().notice =
                                    Some(format!("Sent the selected local video to {}.", kind.label()));
                            },
                        )
                    }
                    Ok(Ok(_)) => cx.notify(),
                    _ => {
                        v.app().notice = Some("The local video picker could not be opened.".into());
                        cx.notify()
                    }
                }
            });
        })
        .detach()
    }
}
