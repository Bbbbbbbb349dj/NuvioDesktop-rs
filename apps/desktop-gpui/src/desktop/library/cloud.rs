use super::super::view::{button, col, input, muted, row};
use super::super::*;
use crate::services::cloud_library::{Availability, CloudFileTicket, Inventory};
use gpui::{Div, div, px, rgb};
use nuvio_engines::cloud_library::{CloudLibraryItemType as Kind, CloudListingOrigins};
use nuvio_net::target_guard::LocalTargetGuard;

const TYPES: [Kind; 4] = [Kind::Torrent, Kind::Usenet, Kind::WebDownload, Kind::File];
const PAGE: usize = 32;

#[derive(Clone, Default)]
pub(super) struct View {
    availability: Option<Availability>,
    inventory: Option<Inventory>,
    provider: Option<usize>,
    kind: Option<Kind>,
    selected: Option<(usize, usize)>,
    limit: usize,
    limit_query: String,
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    fixture_origin: Option<String>,
}

impl View {
    fn owns_ticket(&self, ticket: &Arc<CloudFileTicket>, file: usize) -> bool {
        self.selected
            .and_then(|(p, i)| {
                self.inventory
                    .as_ref()?
                    .providers
                    .get(p)?
                    .items
                    .get(i)?
                    .playback_ticket(file)
            })
            .is_some_and(|current| Arc::ptr_eq(&current, ticket))
    }

    fn limit_for_query(&self, query: &str) -> usize {
        if self.limit_query == query {
            self.limit.max(PAGE)
        } else {
            PAGE
        }
    }

    pub(super) fn dismiss_files(&mut self) -> bool {
        self.selected.take().is_some()
    }
}

impl Player {
    pub(super) fn open_cloud_library(&mut self, cx: &mut Context<Self>) {
        let a = self.app();
        let Some(data) = a.data.clone() else { return };
        if !a.library_display.enter_cloud() {
            return;
        }
        a.fields.clear_cloud_library_search();
        self.job(
            async move { data.cloud_inventory_availability() },
            cx,
            |v, availability, _| v.app().library_display.cloud_view.availability = Some(availability),
        );
    }

    fn play_cloud_file(&mut self, ticket: Arc<CloudFileTicket>, file: usize, cx: &mut Context<Self>) {
        let a = self.app();
        if a.loading
            || !matches!(a.page, Page::Section(Section::Library))
            || !a.library_display.cloud_view.owns_ticket(&ticket, file)
        {
            return;
        }
        let Some(data) = a.data.clone() else { return };
        let expected = ticket.clone();
        self.job(async move { ticket.open(data).await }, cx, move |v, media, cx| {
            let a = v.app();
            if !matches!(a.page, Page::Section(Section::Library))
                || !a.library_display.cloud_view.owns_ticket(&expected, file)
                || a.data
                    .as_ref()
                    .is_none_or(|data| media.check_scope(data).is_err())
            {
                return;
            }
            let cfg = nuvio_core::PlayerInitConfig {
                source_url: media.relay.url().into(),
                // FFmpeg must not follow QuickTime data references or open local files.
                lavf_options: Some(
                    "enable_drefs=0,use_absolute_path=0,protocol_whitelist=%8%http,tcp".into(),
                ),
                ..Default::default()
            };
            v.open_config(cfg, media.title, cx);
            if v.commands.is_some() {
                // No dummy progress writer or title registration for private files.
                v.cloud_file_lease = Some(media.relay);
            }
        });
    }

    fn fetch_cloud_library(&mut self, cx: &mut Context<Self>) {
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        if let Some(origin) = self.app().library_display.cloud_view.fixture_origin.clone() {
            let origins =
                CloudListingOrigins::literal_loopback(&origin).expect("a literal test loopback origin");
            let guard = LocalTargetGuard::with_source(Arc::new(move || vec![origin.clone()]));
            self.fetch_cloud_inventory(origins, guard, cx);
            return;
        }
        self.fetch_cloud_inventory(CloudListingOrigins::default(), LocalTargetGuard::new(), cx)
    }

    fn fetch_cloud_inventory(
        &mut self,
        origins: CloudListingOrigins,
        guard: Arc<LocalTargetGuard>,
        cx: &mut Context<Self>,
    ) {
        let a = self.app();
        if a.loading || a.library_display.cloud_view.availability != Some(Availability::Connected) {
            return;
        }
        let Some(data) = a.data.clone() else { return };
        let view = &mut a.library_display.cloud_view;
        view.inventory = None;
        view.selected = None;
        view.provider = None;
        view.kind = None;
        view.limit = PAGE;
        view.limit_query.clear();
        self.job(
            async move { data.cloud_inventory(origins, guard).await },
            cx,
            |v, inventory, _| {
                v.app().library_display.cloud_view.inventory = Some(inventory);
            },
        );
    }
}

fn caption(kind: Kind) -> &'static str {
    match kind {
        Kind::Torrent => "Torrents",
        Kind::Usenet => "Usenet",
        Kind::WebDownload => "Web downloads",
        Kind::File => "Files",
    }
}

fn query_key(raw: &str) -> String {
    raw.trim()
        .chars()
        .take(256)
        .flat_map(char::to_lowercase)
        .collect()
}

fn matches_item(item: &crate::services::cloud_library::Item, folded: &str) -> bool {
    folded.is_empty()
        || item.name.to_lowercase().contains(folded)
        || item.files.iter().any(|name| name.to_lowercase().contains(folded))
}

fn status_line(item: &crate::services::cloud_library::Item) -> Option<String> {
    let label = item.status.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let progress = item.progress_percent;
    match (label, progress) {
        (Some(state), Some(p)) if !state.ends_with('%') => Some(format!("{state} · {p}%")),
        (Some(state), _) => Some(state.into()),
        (None, Some(p)) => Some(format!("{p}%")),
        (None, None) => None,
    }
}

pub(super) fn view(view: &View, a: &Desktop, cx: &Context<Player>) -> Div {
    let loading = a.loading;
    let query = query_key(&a.fields.cloud_library_search);
    let limit = view.limit_for_query(&query);
    let mut surface = col().mt(px(18.)).gap(px(12.));
    let state = match view.availability {
        None if loading => Some("Checking your profile's Cloud Library settings…"),
        None => Some("Cloud Library settings could not be read."),
        Some(Availability::Disabled) => Some("Cloud Library is disabled for this profile."),
        Some(Availability::Locked) => {
            Some("Unlock the operating system credential store to access connected providers.")
        }
        Some(Availability::Disconnected) => Some(
            "No TorBox or Premiumize account is connected to this profile. Connect it in the existing desktop client, then return to this tab.",
        ),
        Some(Availability::Connected) => None,
    };
    if let Some(message) = state {
        return surface.child(muted(message));
    }
    if loading {
        return surface.child(muted("Loading private cloud files…"));
    }
    let Some(inventory) = view.inventory.as_ref() else {
        let load = button(
            "cloud-refresh",
            "Load cloud files",
            cx,
            Player::fetch_cloud_library,
        );
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let load = load.relative().child(fixture::mark("load"));
        return surface
            .child(muted(
                "Load files already stored in your connected providers. Files play only when you choose Play.",
            ))
            .child(load);
    };
    if let Some((provider, item)) = view.selected
        && let Some(entry) = inventory.providers.get(provider).and_then(|p| p.items.get(item))
    {
        return surface
            .child(button("cloud-back", "Back to cloud files", cx, |v, cx| {
                let a = v.app();
                a.cancel();
                a.library_display.cloud_view.selected = None;
                cx.notify();
            }))
            .child(div().text_xl().child(entry.name.clone()))
            .child(muted(format!("{} files", entry.file_count)))
            .children(entry.files.iter().enumerate().map(|(i, name)| {
                let line = row().child(muted(name.clone()));
                if let Some(ticket) = entry.playback_ticket(i) {
                    let key_ticket = ticket.clone();
                    let play = button(("cloud-play-file", i), "Play", cx, move |v, cx| {
                        v.play_cloud_file(ticket.clone(), i, cx)
                    })
                    .aria_label(format!("Play {name}"))
                    .on_key_down(cx.listener(
                        move |v, event: &gpui::KeyDownEvent, _, cx| {
                            if event.is_held
                                || event.keystroke.modifiers.modified()
                                || !matches!(event.keystroke.key.as_str(), "enter" | "space")
                            {
                                return;
                            }
                            cx.stop_propagation();
                            v.play_cloud_file(key_ticket.clone(), i, cx);
                        },
                    ));
                    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
                    let play = play.relative().child(fixture::mark("play"));
                    line.child(play)
                } else {
                    line
                }
            }))
            .when(entry.files.len() < entry.file_count, |surface| {
                surface.child(muted("Showing the first 100 file names."))
            });
    }
    let mut choices = row().gap(px(8.)).flex_wrap().child(button(
        "cloud-refresh",
        "Refresh cloud files",
        cx,
        Player::fetch_cloud_library,
    ));
    for (index, name) in std::iter::once((None, "All providers")).chain(
        inventory
            .providers
            .iter()
            .enumerate()
            .map(|(i, provider)| (Some(i), provider.name)),
    ) {
        choices = choices.child(button(
            ("cloud-provider", index.map_or(0, |i| i + 1)),
            format!("{}{name}", if view.provider == index { "✓ " } else { "" }),
            cx,
            move |v, cx| {
                let state = &mut v.app().library_display.cloud_view;
                state.provider = index;
                state.kind = None;
                state.limit = PAGE;
                cx.notify();
            },
        ));
    }
    surface = surface.child(choices);
    let providers = || {
        inventory
            .providers
            .iter()
            .enumerate()
            .filter(|(i, _)| view.provider.is_none_or(|selected| selected == *i))
    };
    let mut kinds = row().gap(px(8.)).flex_wrap();
    for (i, kind) in std::iter::once(None)
        .chain(
            TYPES
                .into_iter()
                .filter(|kind| {
                    providers().any(|(_, provider)| provider.items.iter().any(|item| item.kind == *kind))
                })
                .map(Some),
        )
        .enumerate()
    {
        let name = kind.map_or("All file types", caption);
        kinds = kinds.child(button(
            ("cloud-kind", i),
            format!("{}{name}", if view.kind == kind { "✓ " } else { "" }),
            cx,
            move |v, cx| {
                let state = &mut v.app().library_display.cloud_view;
                state.kind = kind;
                state.limit = PAGE;
                cx.notify();
            },
        ));
    }
    surface = surface.child(kinds);
    let search = input(
        Field::CloudLibrarySearch,
        "cloud-library-search",
        "Search cloud files",
        a,
        cx,
    );
    #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
    let search = search.relative().child(fixture::mark("search"));
    surface = surface.child(search);
    if !query.is_empty() {
        let clear = button("cloud-search-clear", "Clear search", cx, |v, cx| {
            let a = v.app();
            a.fields.cloud_library_search.clear();
            a.fields.focus_on(Field::CloudLibrarySearch);
            a.library_display.cloud_view.limit = PAGE;
            a.library_display.cloud_view.limit_query.clear();
            cx.notify();
        });
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let clear = clear.relative().child(fixture::mark("clear"));
        surface = surface.child(clear);
    }
    for (_, provider) in providers() {
        if provider.unavailable {
            surface = surface.child(muted(format!(
                "{} could not be loaded. Check this profile's connection and retry.",
                provider.name
            )));
        }
        if provider.capped {
            surface = surface.child(muted(format!(
                "Showing the first 1,000 {} entries.",
                provider.name
            )));
        }
    }
    let entries = || {
        providers().flat_map(|(provider, origin)| {
            origin
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| view.kind.is_none_or(|k| k == item.kind) && matches_item(item, &query))
                .map(move |(i, item)| (provider, i, origin, item))
        })
    };
    let count = entries().count();
    if count == 0 && providers().any(|(_, provider)| !provider.unavailable) {
        surface = surface.child(muted(if query.is_empty() {
            "No cloud files in this selection."
        } else {
            "No loaded cloud files match your search."
        }));
    }
    for (provider, i, origin, item) in entries().take(limit) {
        let size = item
            .size
            .and_then(|n| i64::try_from(n).ok())
            .and_then(nuvio_core::badges::format_file_size);
        let mut detail = format!(
            "{} · {} · {} files",
            origin.name,
            caption(item.kind),
            item.file_count
        );
        if let Some(size) = size {
            detail.push_str(&format!(" · {size}"));
        }
        if let Some(status) = status_line(item) {
            detail.push_str(&format!(" · {status}"));
        }
        let open = button(
            ("cloud-file-details", provider * 1_000 + i),
            "View files",
            cx,
            move |v, cx| {
                let a = v.app();
                a.fields.blur_cloud_library_search();
                a.library_display.cloud_view.selected = Some((provider, i));
                cx.notify();
            },
        );
        #[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
        let open = if item.progress_percent == Some(41) {
            open.relative().child(fixture::mark("second-page-result"))
        } else if matches_item(item, "playback proof") {
            open.relative().child(fixture::mark("playback-proof-result"))
        } else {
            open
        };
        surface = surface.child(
            row()
                .justify_between()
                .gap(px(12.))
                .rounded(px(10.))
                .bg(rgb(0x202126))
                .p_3()
                .child(
                    col()
                        .min_w_0()
                        .flex_1()
                        .gap(px(4.))
                        .child(div().line_clamp(2).child(item.name.clone()))
                        .child(muted(detail).line_clamp(1)),
                )
                .child(open),
        );
    }
    surface.when(count > limit, |surface| {
        surface.child(button("cloud-more", "Show more", cx, move |v, cx| {
            let a = v.app();
            let current = query_key(&a.fields.cloud_library_search);
            if current == query {
                let state = &mut a.library_display.cloud_view;
                state.limit = state.limit_for_query(&current).saturating_add(PAGE);
                state.limit_query = current;
                cx.notify();
            }
        }))
    })
}

#[cfg(all(test, feature = "offscreen-fixtures", target_os = "linux"))]
mod fixture {
    use super::*;
    use gpui::{HeadlessAppContext, WindowHandle, size};
    use nuvio_engines::debrid::{PREMIUMIZE_ID, TORBOX_ID, settings::keys};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const TORBOX_TOKEN: &str = "generated-torbox-inventory-token";
    const PREMIUMIZE_TOKEN: &str = "generated-premiumize-inventory-token";

    struct ProviderFixture {
        origin: String,
        count: Arc<AtomicUsize>,
        done: Arc<AtomicBool>,
        worker: Option<std::thread::JoinHandle<()>>,
    }
    impl Drop for ProviderFixture {
        fn drop(&mut self) {
            self.done.store(true, Ordering::Release);
            if let Some(worker) = self.worker.take() {
                worker.join().unwrap();
            }
        }
    }

    fn server() -> ProviderFixture {
        server_with_entries(false)
    }

    fn server_with_entries(second_page_match: bool) -> ProviderFixture {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let origin = format!("http://{}", socket.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(AtomicBool::new(false));
        let (seen, quit) = (count.clone(), done.clone());
        let worker = std::thread::spawn(move || {
            while !quit.load(Ordering::Acquire) {
                let Ok((mut stream, _)) = socket.accept() else {
                    std::thread::sleep(Duration::from_millis(6));
                    continue;
                };
                stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or_default() == 0 {
                    continue;
                }
                let path = line.split_whitespace().nth(1).unwrap_or_default().to_owned();
                let mut token = String::new();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or_default() == 0 || line.trim().is_empty() {
                        break;
                    }
                    if let Some((key, value)) = line.split_once(':')
                        && key.eq_ignore_ascii_case("authorization")
                    {
                        token = value.trim().to_owned();
                    }
                }
                seen.fetch_add(1, Ordering::Relaxed);
                let (status, body) = if token == format!("Bearer {TORBOX_TOKEN}")
                    && path.starts_with("/v1/api/")
                    && path.contains("/mylist?")
                {
                    let records = if second_page_match && path.starts_with("/v1/api/torrents/") {
                        let mut rows: Vec<_> = (0..35)
                            .map(|id| {
                                serde_json::json!({
                                    "id":id+1, "name":format!("A entry {id:02}"), "status":"ready",
                                    "files":[{"id":2,"name":"Generated movie.mp4"}]
                                })
                            })
                            .collect();
                        rows.push(serde_json::json!({"id":90,"name":"Z collection",
                            "status":"downloading","progress":0.41,
                            "files":[{"id":2,"name":"Rare scene.mp4"},{"id":3,"name":"Text notes"}]}));
                        serde_json::Value::Array(rows)
                    } else if path.starts_with("/v1/api/torrents/") {
                        serde_json::json!([{"id":11,"name":format!("Fixture torrent {TORBOX_TOKEN}"),"status":"ready",
                            "files":[{"id":2,"name":"Generated movie.mp4","size":80000}]}])
                    } else {
                        serde_json::json!([])
                    };
                    (
                        "200 OK",
                        serde_json::json!({"success":true,"data":records}).to_string(),
                    )
                } else if token == format!("Bearer {PREMIUMIZE_TOKEN}") && path == "/api/item/listall" {
                    (
                        "200 OK",
                        serde_json::json!({"status":"success","files":[{
                            "id":"12","name":"Premiumize file.mp4","size":6000,
                            "link":"https://fixture.invalid/private?token=never-display"
                        }]})
                        .to_string(),
                    )
                } else {
                    ("401 Unauthorized", "{}".into())
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        ProviderFixture {
            origin,
            count,
            done,
            worker: Some(worker),
        }
    }

    include!("cloud_search_fixture.rs");
    include!("cloud_playback_fixture.rs");

    fn action<R>(
        app: &mut HeadlessAppContext,
        win: WindowHandle<Player>,
        f: impl FnOnce(&mut Player, &mut Context<Player>) -> R,
    ) -> R {
        app.update_window(win.into(), |root, _, cx| {
            root.downcast::<Player>().ok().unwrap().update(cx, f)
        })
        .unwrap()
    }

    #[track_caller]
    fn wait(app: &mut HeadlessAppContext, win: WindowHandle<Player>, f: impl Fn(&mut Player) -> bool) {
        let started = Instant::now();
        loop {
            app.run_until_parked();
            if action(app, win, |v, _| f(v)) {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "Cloud Library didn't settle: {:?}",
                action(app, win, |v, _| v.app().notice.clone())
            );
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    #[test]
    #[ignore = "run tools/verify-desktop.sh with native fonts and offline fixtures"]
    fn real_desktop_cloud_library_authenticated_inventory() {
        let base =
            std::path::PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use verify-desktop.sh"));
        let root = base.join("native-cloud-inventory");
        let fixture = server();
        let data = rt()
            .block_on(Host::configured(&root, "", "").unwrap().select(1, ""))
            .unwrap();
        let peer = crate::services::library::test_profile_data(data.db.clone(), 2).unwrap();
        let key = |id| nuvio_storage::profile_setting_key(&keys::provider_api_key(id), data.profile);
        data.db.set_setting(&key(TORBOX_ID), TORBOX_TOKEN).unwrap();
        data.db
            .set_setting(&key(PREMIUMIZE_ID), PREMIUMIZE_TOKEN)
            .unwrap();
        assert_eq!(
            peer.cloud_inventory_availability().unwrap(),
            Availability::Disconnected
        );
        let origins = CloudListingOrigins::literal_loopback(&fixture.origin).unwrap();
        assert!(CloudListingOrigins::literal_loopback("https://fixture.invalid").is_none());
        let allowed = fixture.origin.clone();
        let guard = LocalTargetGuard::with_source(Arc::new(move || vec![allowed.clone()]));
        let mut app = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            Arc::new(crate::assets::Assets),
            gpui_platform::current_headless_renderer,
        );
        app.update(|cx| crate::assets::load_fonts(cx));
        let win = app
            .open_window(size(px(1024.), px(640.)), move |w, cx| {
                cx.new(|cx| {
                    let mut view = Player::new(w, cx);
                    view.start_host(move || Host::configured(&root, "", ""), cx);
                    view
                })
            })
            .unwrap();
        app.simulate_window_scale_factor_change(win.into(), 1.0);
        wait(&mut app, win, |v| v.app().data.is_some() && !v.app().loading);
        action(&mut app, win, |v, cx| {
            v.section(Section::Library, cx);
            v.open_cloud_library(cx);
        });
        wait(&mut app, win, |v| {
            !v.app().loading
                && v.app().library_display.cloud_view.availability == Some(Availability::Connected)
        });
        assert_eq!(fixture.count.load(Ordering::Acquire), 0);
        action(&mut app, win, |v, cx| {
            v.fetch_cloud_inventory(origins.clone(), guard.clone(), cx)
        });
        wait(&mut app, win, |v| {
            v.app().library_display.cloud_view.inventory.is_some()
        });
        assert_eq!(fixture.count.load(Ordering::Acquire), 4);
        action(&mut app, win, |v, _| {
            let view = &mut v.app().library_display.cloud_view;
            let inventory = view.inventory.as_ref().unwrap();
            assert!(
                inventory
                    .providers
                    .iter()
                    .all(|p| !p.unavailable && p.items.len() == 1)
            );
            let (index, torbox) = inventory
                .providers
                .iter()
                .enumerate()
                .find(|(_, p)| p.name == "TorBox")
                .unwrap();
            assert_eq!(torbox.items[0].name, "Fixture torrent [hidden]");
            assert_eq!(torbox.items[0].files, ["Generated movie.mp4"]);
            view.provider = Some(index);
            view.kind = Some(Kind::Torrent);
        });
        app.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))
            .unwrap();
        app.capture_screenshot(win.into())
            .unwrap()
            .save(base.join("cloud-library-inventory.png"))
            .unwrap();
        action(&mut app, win, |v, cx| v.section(Section::Home, cx));
        assert!(action(&mut app, win, |v, _| v
            .app()
            .library_display
            .cloud_view
            .inventory
            .is_none()));

        data.db
            .set_setting(&key(PREMIUMIZE_ID), "wrong-fixture-token")
            .unwrap();
        let refreshed = rt()
            .block_on(data.cloud_inventory(origins.clone(), guard.clone()))
            .unwrap();
        assert!(
            refreshed
                .providers
                .iter()
                .any(|p| p.name == "Premiumize" && p.unavailable && p.items.is_empty())
        );
        data.db
            .set_setting(
                &nuvio_storage::profile_setting_key(keys::CLOUD_LIBRARY_ENABLED, data.profile),
                "false",
            )
            .unwrap();
        let requests = fixture.count.load(Ordering::Acquire);
        assert!(rt().block_on(data.cloud_inventory(origins, guard)).is_err());
        assert_eq!(fixture.count.load(Ordering::Acquire), requests);
    }
}
