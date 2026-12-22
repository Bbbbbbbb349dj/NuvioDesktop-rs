//! Native Media Servers settings and library routes. A credential is sent only on explicit
//! Sign in; browsing and playback use the selected profile's previously saved server session.
use super::view::{button, col, heading, input, muted, row};
use super::*;
use crate::services::media_servers::{ConnectionView, Shelf};
use gpui::{Div, px};
use nuvio_engines::servers::{EMBY_ID, JELLYFIN_ID, models::ServerItemRef};

#[derive(Default)]
pub(super) struct Ui {
    connections: Vec<ConnectionView>,
    form: Option<&'static str>,
    opened: Option<String>,
    shelf: Option<Shelf>,
    disconnect: Option<String>,
}

impl Player {
    pub(super) fn open_media_servers(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        let a = self.app();
        a.media_servers = Ui::default();
        a.fields.server_address.clear();
        a.fields.server_username.clear();
        a.fields.server_password.clear();
        a.navigate(Page::Setting("Media servers".into()), true);
        self.job(async move { data.media_servers() }, cx, |v, connections, _| {
            v.app().media_servers.connections = connections
        })
    }

    fn server_form(&mut self, provider: &'static str, cx: &mut Context<Self>) {
        let a = self.app();
        a.media_servers.form = Some(provider);
        a.fields.server_address.clear();
        a.fields.server_username.clear();
        a.fields.server_password.clear();
        a.fields.focus_on(Field::ServerAddress);
        cx.notify();
    }

    pub(super) fn connect_media_server(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let (Some(data), Some(provider)) = (a.data.clone(), a.media_servers.form) else {
            return;
        };
        let (address, user, password) = (
            a.fields.server_address.clone(),
            a.fields.server_username.clone(),
            std::mem::take(&mut a.fields.server_password),
        );
        self.job(
            async move {
                data.connect_media_server(provider, &address, &user, &password)
                    .await
            },
            cx,
            |v, connections, _| {
                let a = v.app();
                a.media_servers = Ui {
                    connections,
                    ..Default::default()
                };
                a.fields.server_address.clear();
                a.fields.server_username.clear();
                a.fields.focus = None;
                a.fields.marked = None;
                a.notice = Some("Server connected to this profile.".into());
            },
        )
    }

    fn disconnect_server(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some((data, id)) = a.data.clone().zip(a.media_servers.disconnect.clone()) else {
            return;
        };
        if a.active
            .as_ref()
            .and_then(|playback| playback._server.as_ref())
            .is_some_and(|lease| lease.connection_id() == id)
        {
            self.stop(cx);
        }
        self.job(
            async move { data.remove_media_server(&id).await },
            cx,
            |v, connections, _| {
                let a = v.app();
                a.media_servers = Ui {
                    connections,
                    ..Default::default()
                };
                a.notice = Some("Server disconnected from this profile.".into());
            },
        )
    }

    fn open_server_shelf(
        &mut self,
        connection: String,
        library: String,
        offset: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { data.server_shelf(&connection, &library, offset).await },
            cx,
            move |v, shelf, _| {
                let state = &mut v.app().media_servers;
                if offset > 0
                    && let Some(previous) = state.shelf.as_mut()
                {
                    if previous.connection == shelf.connection && previous.library == shelf.library {
                        previous.titles.extend(shelf.titles);
                        previous.next = shelf.next;
                    }
                } else {
                    state.shelf = Some(shelf);
                }
            },
        )
    }

    fn toggle_server_library(&mut self, id: String, library: String, selected: bool, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move { data.set_media_server_library(&id, &library, selected).await },
            cx,
            |v, connections, _| v.app().media_servers.connections = connections,
        )
    }

    pub(super) fn open_server_item(&mut self, reference: ServerItemRef, cx: &mut Context<Self>) {
        let Some(data) = self.app().data.clone() else {
            return;
        };
        self.job(
            async move {
                let meta = data
                    .media_server_details(&reference.connection_id, &reference.item_id)
                    .await?;
                let saved = data
                    .db
                    .is_in_library(data.profile, &meta.kind, &meta.id)
                    .map_err(|e| e.to_string())?;
                let detail = data.details_state(&meta)?;
                Ok((meta, saved, detail))
            },
            cx,
            |v, (meta, saved, detail), _| {
                let a = v.app();
                a.season = super::series::initial_season(&meta, detail.target.as_deref());
                a.series_ui = Default::default();
                a.series_ui.reveal_target.set(true);
                a.details = detail;
                a.saved = saved;
                a.description_expanded = false;
                a.navigate(Page::Details(Arc::new(meta)), true);
            },
        )
    }
}

pub(super) fn render(a: &Desktop, cx: &Context<Player>) -> Div {
    let mut p = col().max_w(px(680.));
    let state = &a.media_servers;
    if let Some(provider) = state.form {
        let title = if provider == JELLYFIN_ID {
            "Jellyfin sign in"
        } else {
            "Emby sign in"
        };
        return p
            .child(heading(title))
            .child(muted(
                "Use the exact final server address. HTTPS protects your sign-in on public networks.",
            ))
            .child(input(Field::ServerAddress, "server-address", "Server URL", a, cx))
            .child(input(Field::ServerUsername, "server-user", "Username", a, cx))
            .child(input(Field::ServerPassword, "server-password", "Password", a, cx))
            .child(
                row()
                    .child(button(
                        "server-submit",
                        "Sign in",
                        cx,
                        Player::connect_media_server,
                    ))
                    .child(button("server-cancel", "Cancel", cx, |v, cx| {
                        let a = v.app();
                        a.media_servers.form = None;
                        a.fields.server_password.clear();
                        a.fields.focus = None;
                        a.fields.marked = None;
                        cx.notify()
                    })),
            );
    }
    if state.disconnect.is_some() {
        return p.child(muted("Disconnect this server from the current profile? This removes its local sign-in and library access."))
            .child(row().child(button("server-confirm-remove","Disconnect",cx,Player::disconnect_server))
                .child(button("server-cancel-remove","Cancel",cx,|v,cx|{v.app().media_servers.disconnect=None;cx.notify();})));
    }
    if let Some(shelf) = &state.shelf {
        p = p.child(button(
            "server-libraries-back",
            "Back to libraries",
            cx,
            |v, cx| {
                v.app().media_servers.shelf = None;
                cx.notify()
            },
        ));
        if shelf.titles.is_empty() {
            p = p.child(muted("No titles in this server library."));
        }
        for (i, title) in shelf.titles.iter().enumerate() {
            if let Some(reference) = ServerItemRef::parse(Some(&title.id)) {
                let control = button(("server-title", i), title.name.clone(), cx, move |v, cx| {
                    v.open_server_item(reference.clone(), cx)
                });
                #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                let control = control
                    .relative()
                    .child(tests::saved_provider_fixture::mark(("title", i)));
                p = p.child(control);
            }
        }
        if let Some(offset) = shelf.next {
            let (id, library) = (shelf.connection.clone(), shelf.library.clone());
            p = p.child(button("more-server-titles", "Load more", cx, move |v, cx| {
                v.open_server_shelf(id.clone(), library.clone(), offset, cx)
            }));
        }
        return p;
    }
    if let Some(server) = state
        .opened
        .as_ref()
        .and_then(|id| state.connections.iter().find(|r| &r.id == id))
    {
        p = p
            .child(button("servers-back", "Back to servers", cx, |v, cx| {
                v.app().media_servers.opened = None;
                cx.notify()
            }))
            .child(heading(server.name.clone()))
            .child(muted(format!("{} · {}", server.provider, server.address)));
        if !server.enabled {
            p = p.child(muted("This server is disabled in this profile."));
        } else if !server.signed_in {
            p = p.child(muted("Sign in to restore access to this server."));
        } else {
            for (i, library) in server.libraries.iter().enumerate() {
                let id = server.id.clone();
                let lib = library.id.clone();
                let selected = library.selected;
                let mut actions = row().child(muted(library.name.clone()));
                if selected {
                    let (id, lib) = (id.clone(), lib.clone());
                    let browse = button(("browse-server-library", i), "Browse", cx, move |v, cx| {
                        v.open_server_shelf(id.clone(), lib.clone(), 0, cx)
                    });
                    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                    let browse = browse
                        .relative()
                        .child(tests::saved_provider_fixture::mark(("browse", i)));
                    actions = actions.child(browse);
                }
                actions = actions.child(button(
                    ("server-library-toggle", i),
                    if selected {
                        "Hide library"
                    } else {
                        "Select library"
                    },
                    cx,
                    move |v, cx| v.toggle_server_library(id.clone(), lib.clone(), !selected, cx),
                ));
                p = p.child(actions);
            }
        }
        let id = server.id.clone();
        return p.child(button("server-disconnect", "Disconnect…", cx, move |v, cx| {
            v.app().media_servers.disconnect = Some(id.clone());
            cx.notify()
        }));
    }
    for (i, server) in state.connections.iter().enumerate() {
        let id = server.id.clone();
        let detail = button(
            ("saved-media-server", i),
            format!("{} · {}", server.name, server.provider),
            cx,
            move |v, cx| {
                v.app().media_servers.opened = Some(id.clone());
                cx.notify()
            },
        );
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let detail = detail
            .relative()
            .child(tests::saved_provider_fixture::mark(("saved", i)));
        p = p.child(detail);
    }
    if a.data
        .as_ref()
        .is_none_or(|d| !d.db.provider_credentials_available())
    {
        return p.child(muted(
            "Unlock the operating system credential store to connect or browse authenticated media servers.",
        ));
    }
    p.child(row()
        .child(button("add-jellyfin","Connect Jellyfin",cx,|v,cx|v.server_form(JELLYFIN_ID,cx)))
        .child(button("add-emby","Connect Emby",cx,|v,cx|v.server_form(EMBY_ID,cx))))
        .child(muted("Saved Plex servers from the existing desktop client can be browsed here. New Plex account sign-in is not available in this frontend."))
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
pub(in crate::desktop) mod tests {
    pub(in crate::desktop) mod saved_provider_fixture {
        include!("media_server_saved_provider_fixture.rs");
    }

    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, px, size};

    fn act<R>(
        app: &mut HeadlessAppContext,
        window: WindowHandle<Player>,
        action: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(window.into(), |root, _, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, action)
        })
        .unwrap()
    }
    fn wait(
        app: &mut HeadlessAppContext,
        window: WindowHandle<Player>,
        label: &str,
        check: impl Fn(&mut Player) -> bool,
    ) {
        let start = Instant::now();
        loop {
            app.run_until_parked();
            if act(app, window, |v, _| check(v)) {
                return;
            }
            if start.elapsed() > Duration::from_secs(12) {
                let notice = act(app, window, |v, _| v.app().notice.clone());
                panic!("Native media server fixture did not reach {label}: {notice:?}");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with generated media and real native rendering/decoding"]
    fn real_desktop_media_server_settings_to_player() {
        exercise_media_server_route(false);
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with generated media and real native rendering"]
    fn real_desktop_media_server_download_click() {
        exercise_media_server_route(true);
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native offscreen rendering and isolated profiles"]
    fn real_desktop_private_server_search_to_details() {
        use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
        use std::sync::atomic::Ordering;
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = base.join("native-private-search-profile");
        let fixture = services::media_servers::tests::Fixture::serve(Vec::new());
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), move |w, cx| {
                cx.new(|cx| {
                    let mut v = Player::new(w, cx);
                    v.start_host(move || Host::configured(&root, "", ""), cx);
                    v
                })
            })
            .unwrap();
        wait(&mut app, win, "selected profile", |v| {
            v.app().data.is_some() && !v.app().loading
        });
        act(&mut app, win, |v, cx| v.open_setting("Media servers", cx));
        wait(&mut app, win, "media-server settings", |v| !v.app().loading);
        act(&mut app, win, |v, cx| {
            v.server_form(JELLYFIN_ID, cx);
            let a = v.app();
            a.fields.server_address = fixture.base.clone();
            a.fields.server_username = "fixture-user".into();
            a.fields.server_password = "local-password".into();
            v.connect_media_server(cx);
        });
        wait(&mut app, win, "signed-in test server", |v| {
            v.app().media_servers.connections.iter().any(|c| c.signed_in)
        });
        act(&mut app, win, |v, cx| v.section(Section::Search, cx));
        wait(&mut app, win, "main Search", |v| !v.app().loading);
        act(&mut app, win, |v, cx| {
            v.app().fields.search = "delayed title".into();
            v.on_query_edit(cx);
        });
        app.run_until_parked();
        app.advance_clock(Duration::from_millis(350));
        wait(&mut app, win, "first query actually sent", |_| {
            fixture.search_hits.load(Ordering::Relaxed) == 1
        });
        act(&mut app, win, |v, cx| {
            v.app().fields.search = "missing title".into();
            v.on_query_edit(cx);
        });
        app.run_until_parked();
        app.advance_clock(Duration::from_millis(350));
        wait(&mut app, win, "superseding query reached server", |v| {
            fixture.search_hits.load(Ordering::Relaxed) == 2 && !v.app().loading
        });
        assert!(!act(&mut app, win, |v, _| v
            .app()
            .searches
            .iter()
            .any(|q| q == "delayed title")));

        act(&mut app, win, |v, cx| {
            v.app().fields.search = "private movie".into();
            v.on_query_edit(cx);
        });
        app.run_until_parked();
        app.advance_clock(Duration::from_millis(350));
        wait(&mut app, win, "accepted private search result", |v| {
            fixture.search_hits.load(Ordering::Relaxed) == 3
                && !v.app().loading
                && v.app().searches.iter().any(|q| q == "private movie")
        });
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(gpui::point(px(1000.), px(551.)), cx);
        })
        .unwrap();
        wait(&mut app, win, "unobstructed search result", |v| {
            !v.app().nav_hovered
        });
        super::super::catalog::SEARCH_RESULT.set(None);
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        let bounds = super::super::catalog::SEARCH_RESULT
            .get()
            .expect("private native card rendered");
        let position = gpui::point(
            bounds.left() + bounds.size.width * 0.5,
            bounds.top() + bounds.size.height * 0.5,
        );
        app.update_window(win.into(), |_, w, cx| {
            w.simulate_mouse_move(position, cx);
            w.draw(cx).clear(cx);
            w.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: Default::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            );
            w.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: Default::default(),
                    click_count: 1,
                }),
                cx,
            );
        })
        .unwrap();
        wait(&mut app, win, "private Details after pointer click", |v| {
            matches!(&v.app().page, Page::Details(m) if m.name == "Native server fixture"
                && ServerItemRef::parse(Some(&m.id)).is_some_and(|r| r.item_id == "fixture-movie"))
        });
    }

    fn exercise_media_server_route(download: bool) {
        nuvio_player::mpv_ffi::init_linux_locale();
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = base.join(if download {
            "native-server-download-profile"
        } else {
            "native-server-profile"
        });
        if download {
            assert!(services::app_data_root().unwrap().starts_with(&base));
        }
        let fixture =
            services::media_servers::tests::Fixture::serve(std::fs::read(base.join("clip.mp4")).unwrap());
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(576.)), move |w, cx| {
                cx.new(|cx| {
                    let mut view = Player::new(w, cx);
                    view.start_host(move || Host::configured(&root, "", ""), cx);
                    view
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, "profile", |v| {
            v.app().data.is_some() && !v.app().loading
        });
        act(&mut app, win, |v, cx| v.open_setting("Media servers", cx));
        wait(&mut app, win, "server settings", |v| {
            matches!(&v.app().page,Page::Setting(s) if s=="Media servers") && !v.app().loading
        });
        act(&mut app, win, |v, cx| {
            v.server_form(JELLYFIN_ID, cx);
            let a = v.app();
            a.fields.server_address = fixture.base.clone();
            a.fields.server_username = "fixture-user".into();
            a.fields.server_password = "local-password".into();
            v.connect_media_server(cx)
        });
        wait(&mut app, win, "connected server", |v| {
            v.app().media_servers.connections.iter().any(|c| c.signed_in)
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        let screenshot = app.capture_screenshot(win.into()).unwrap();
        assert_eq!(screenshot.dimensions(), (1024, 576));
        if !download {
            screenshot.save(base.join("media-servers.png")).unwrap();
        }
        act(&mut app, win, |v, cx| {
            let server = v.app().media_servers.connections[0].clone();
            v.app().media_servers.opened = Some(server.id.clone());
            v.open_server_shelf(server.id, server.libraries[0].id.clone(), 0, cx);
        });
        wait(&mut app, win, "server library", |v| {
            v.app()
                .media_servers
                .shelf
                .as_ref()
                .is_some_and(|s| !s.titles.is_empty())
        });
        act(&mut app, win, |v, cx| {
            let title = v.app().media_servers.shelf.as_ref().unwrap().titles[0].id.clone();
            let item = ServerItemRef::parse(Some(&title)).unwrap();
            v.open_server_item(item, cx);
        });
        wait(
            &mut app,
            win,
            "server details",
            |v| matches!(&v.app().page,Page::Details(meta) if meta.name=="Native server fixture"),
        );
        act(&mut app, win, |v, cx| {
            let Page::Details(meta) = v.app().page.clone() else {
                panic!()
            };
            v.streams(meta.clone(), meta.id.clone(), cx);
        });
        wait(
            &mut app,
            win,
            "server streams",
            |v| matches!(&v.app().page,Page::Streams{rows,..} if !rows.is_empty()),
        );
        if download {
            use crate::desktop::streams::SERVER_DOWNLOAD_BUTTON;
            use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
            act(&mut app, win, |v, cx| {
                v.app().stream_menu = Some(0);
                cx.notify();
            });
            SERVER_DOWNLOAD_BUTTON.set(None);
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            let bounds = SERVER_DOWNLOAD_BUTTON
                .get()
                .expect("Rendered original-file action");
            let position = gpui::point(
                bounds.left() + bounds.size.width * 0.5,
                bounds.top() + bounds.size.height * 0.5,
            );
            app.capture_screenshot(win.into())
                .unwrap()
                .save(base.join("server-download-action.png"))
                .unwrap();
            app.update_window(win.into(), |_, w, cx| {
                w.simulate_mouse_move(position, cx);
                w.draw(cx).clear(cx);
                w.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position,
                        click_count: 1,
                        modifiers: Default::default(),
                        first_mouse: false,
                    }),
                    cx,
                );
                w.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position,
                        click_count: 1,
                        modifiers: Default::default(),
                    }),
                    cx,
                );
            })
            .unwrap();
            wait(&mut app, win, "saved original file", |v| {
                v.app()
                    .data
                    .as_ref()
                    .and_then(|d| d.download_rows().ok())
                    .is_some_and(|rows| {
                        rows.iter()
                            .any(|d| d.status == nuvio_core::downloads::DownloadStatus::Completed)
                    })
            });
            assert!(act(&mut app, win, |v, _| v.commands.is_none()));
            act(&mut app, win, |v, cx| v.open_downloads(cx));
            wait(&mut app, win, "Downloads lists the original file", |v| {
                matches!(&v.app().page, Page::LibraryExtras(crate::desktop::library::Screen::Downloads(rows, _))
                    if rows.iter().any(|r| r.title == "Native server fixture"))
            });
            app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            app.capture_screenshot(win.into())
                .unwrap()
                .save(base.join("server-download-completed.png"))
                .unwrap();
            return;
        }
        act(&mut app, win, |v, cx| {
            let Page::Streams { meta, video, rows } = v.app().page.clone() else {
                panic!()
            };
            v.play_row(meta, video, rows[0].clone(), cx);
        });
        wait(&mut app, win, "decoded server frames", |v| {
            v.output.frame.is_some() && v.output.playback.position_ms > 0
        });
        act(&mut app, win, |v, cx| {
            v.stop(cx);
            v.open_setting("Media servers", cx);
        });
        wait(&mut app, win, "connected server after playback", |v| {
            v.app().media_servers.connections.iter().any(|c| c.signed_in)
        });
        act(&mut app, win, |v, cx| {
            let a = v.app();
            a.media_servers.disconnect = Some(a.media_servers.connections[0].id.clone());
            v.disconnect_server(cx);
        });
        wait(&mut app, win, "confirmed disconnect", |v| {
            !v.app().loading && v.app().media_servers.connections.is_empty()
        });
    }
}
