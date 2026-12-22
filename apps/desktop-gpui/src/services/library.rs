//! Profile-isolated collections and managed offline media for the native frontend.
use super::{Data, Result, err};
use nuvio_core::{
    collections::{Collection, CollectionFolder, CollectionSource, decode_collections, deduplicated_by_id},
    downloads::{DownloadStatus, StoredDownloadsPayload},
    meta::MetaPreview,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) const COLLECTIONS_KEY: &str = "collections_json";
const DOWNLOADS_KEY: &str = "downloads";

#[derive(Clone)]
pub(crate) struct FolderPage {
    pub(crate) items: Vec<MetaPreview>,
    pub(crate) next: Vec<(CollectionSource, u32)>,
    pub(crate) failed: Vec<(CollectionSource, u32)>,
    pub(crate) unavailable: usize,
    pub(crate) tmdb_setup_required: bool,
    pub(crate) tmdb_items: HashSet<(String, String)>,
}

#[derive(Clone)]
pub(crate) struct DownloadRow {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) episode: Option<String>,
    pub(crate) season_number: Option<i32>,
    pub(crate) episode_number: Option<i32>,
    pub(crate) parent_kind: String,
    pub(crate) parent_id: String,
    pub(crate) status: DownloadStatus,
    pub(crate) downloaded: i64,
    pub(crate) total: Option<i64>,
    pub(crate) provider: String,
    pub(crate) thumbnail: Option<String>,
    pub(crate) poster: Option<String>,
}

impl Data {
    pub(crate) fn collections(&self) -> Result<Vec<Collection>> {
        let key = nuvio_storage::profile_setting_key(COLLECTIONS_KEY, self.profile);
        let Some(raw) = self.db.get_setting(&key).map_err(err)? else {
            return Ok(Vec::new());
        };
        decode_collections(&raw)
            .map(deduplicated_by_id)
            .map_err(|_| "The saved collections could not be read.".into())
    }

    pub(crate) async fn collection_page(&self, sources: Vec<(CollectionSource, u32)>) -> Result<FolderPage> {
        self.collection_page_inner(sources, false).await
    }

    pub(crate) fn check_folder_snapshot(
        &self,
        collection: &str,
        folder: &str,
        expected: &[CollectionSource],
    ) -> Result<()> {
        let saved = self
            .collections()?
            .into_iter()
            .find(|c| c.id == collection)
            .and_then(|c| c.folders.into_iter().find(|f| f.id == folder));
        if saved.is_none_or(|f| f.resolved_sources() != expected) {
            return Err("This collection folder changed. Go back and reopen it.".into());
        }
        Ok(())
    }

    pub(crate) fn check_tmdb_folder_item(
        &self,
        collection: &str,
        folder: &str,
        expected: &[CollectionSource],
    ) -> Result<()> {
        self.check_folder_snapshot(collection, folder, expected)?;
        self.check_collection_metadata_permission()
    }

    pub(crate) async fn collection_folder_page(
        &self,
        collection: &str,
        folder: &str,
        expected: &[CollectionSource],
        sources: Vec<(CollectionSource, u32)>,
    ) -> Result<FolderPage> {
        self.check_folder_snapshot(collection, folder, expected)?;
        if sources.iter().any(|(source, _)| !expected.contains(source)) {
            return Err("This source does not belong to the selected folder.".into());
        }
        let mut page = self.collection_page_inner(sources, true).await?;
        self.check_folder_snapshot(collection, folder, expected)?;
        // Folder browsing follows the original profile-level Home release-date filter, but
        // raw source offsets and continuation never depend on the locally visible item count.
        super::home::release_filter(&mut page.items, &self.native_home_settings()?);
        Ok(page)
    }

    async fn collection_page_inner(
        &self,
        sources: Vec<(CollectionSource, u32)>,
        explicit_folder: bool,
    ) -> Result<FolderPage> {
        use futures::{StreamExt, stream};
        let catalogs = self.catalogs()?;
        let allow_tmdb = explicit_folder && self.check_collection_metadata_permission().is_ok();
        let mut page = FolderPage {
            items: Vec::new(),
            next: Vec::new(),
            failed: Vec::new(),
            unavailable: 0,
            tmdb_setup_required: false,
            tmdb_items: HashSet::new(),
        };
        let mut seen = HashSet::new();
        let outcomes = stream::iter(sources.into_iter().map(|(source, skip)| {
            let cat = source.addon_catalog_source().and_then(|s| {
                let found = catalogs.iter().find(|c| {
                    c.manifest.id == s.addon_id
                        && c.entry.id == s.catalog_id
                        && c.entry.kind == s.kind
                        && !c
                            .entry
                            .extra
                            .iter()
                            .any(|e| e.is_required && !(e.name == "genre" && s.genre.is_some()))
                })?;
                Some((found.clone(), s.genre))
            });
            async move {
                let result =
                    if allow_tmdb && source.is_tmdb() {
                        let page = skip.max(1);
                        Some(self.tmdb_collection_page(&source, page).await.map(|response| {
                            let next = response
                                .next_skip
                                .and_then(|n| u32::try_from(n).ok())
                                .filter(|&n| n > page && n <= 10);
                            (response.items, next)
                        }))
                    } else {
                        match cat {
                            Some((cat, genre)) => Some(self.page(cat, "", genre, skip).await.map(|rail| {
                                (rail.items, (rail.more && rail.skip > skip).then_some(rail.skip))
                            })),
                            None => None,
                        }
                    };
                (source, skip, result)
            }
        }))
        .buffered(4);
        futures::pin_mut!(outcomes);
        while let Some((source, skip, result)) = outcomes.next().await {
            match result {
                Some(Ok((items, next))) => {
                    if explicit_folder && source.is_tmdb() {
                        page.tmdb_items
                            .extend(items.iter().map(|m| (m.kind.clone(), m.id.clone())));
                    }
                    page.items
                        .extend(items.into_iter().filter(|item| seen.insert(item.stable_key())));
                    if let Some(next) = next {
                        page.next.push((source, next));
                    }
                }
                Some(Err(_)) => page.failed.push((source, skip)),
                None if explicit_folder && source.is_tmdb() => page.tmdb_setup_required = true,
                None => page.unavailable += 1,
            }
        }
        Ok(page)
    }

    fn stored_downloads(&self) -> Result<StoredDownloadsPayload> {
        let key = nuvio_storage::profile_setting_key(DOWNLOADS_KEY, self.profile);
        match self.db.get_setting(&key).map_err(err)? {
            Some(raw) if !raw.trim().is_empty() => {
                serde_json::from_str(&raw).map_err(|_| "The saved downloads could not be read.".into())
            }
            _ => Ok(StoredDownloadsPayload::default()),
        }
    }

    pub(crate) fn download_rows(&self) -> Result<Vec<DownloadRow>> {
        let mut items = self.stored_downloads()?.items;
        items.sort_by_key(|i| std::cmp::Reverse(i.created_at_epoch_ms));
        Ok(items.iter().map(DownloadRow::from_item).collect())
    }

    pub(crate) async fn interrupted_fresh_choices(
        &self,
        id: &str,
    ) -> Result<(
        Arc<nuvio_core::meta::MetaDetails>,
        String,
        Vec<nuvio_core::streams::StreamItem>,
        RestartTicket,
    )> {
        let saved = self
            .stored_downloads()?
            .items
            .into_iter()
            .find(|row| {
                row.id == id
                    && matches!(row.status, DownloadStatus::Paused | DownloadStatus::Failed)
                    && row.stream_title == "Direct download"
                    && row.local_file_uri.is_none()
                    && row.source_url.is_empty()
                    && row.source_headers.is_empty()
                    && row.source_response_headers.is_empty()
                    && row.source_subtitles.is_empty()
                    && row.subtitle_requests.is_empty()
                    && row.torrent_source.is_none()
                    && !nuvio_core::library::is_server_item_id(Some(&row.parent_meta_id))
            })
            .ok_or("This interrupted direct download is no longer available for the selected profile.")?;
        let meta = Arc::new(self.meta(&saved.parent_meta_type, &saved.parent_meta_id).await?);
        let video =
            match_fresh_target(&saved, &meta).ok_or("The exact saved title or episode is not available.")?;
        let (choices, _) = self.streams(&meta, &video).await?;
        // Never start an automatic playback or an automatic download from this route.
        let rows: Vec<_> = choices
            .into_iter()
            .filter(|row| transfer_url(row).is_some())
            .collect();
        if rows.is_empty() {
            return Err("No fresh direct download is available for this title.".into());
        }
        if !self.stored_downloads()?.items.iter().any(|row| row == &saved) {
            return Err("This interrupted download changed. Open its actions again.".into());
        }
        Ok((
            meta,
            video,
            rows,
            RestartTicket {
                profile: self.profile,
                scope: Arc::downgrade(&self.db),
                saved,
            },
        ))
    }

    pub(crate) fn downloaded_playback(
        &self,
        id: &str,
        root: &Path,
    ) -> Result<(PathBuf, nuvio_trackers::WatchProgressPlaybackSession)> {
        let item = self
            .stored_downloads()?
            .items
            .into_iter()
            .find(|i| i.id == id && i.status == DownloadStatus::Completed)
            .ok_or("This download is not complete or is no longer available.")?;
        // Never follow a stored URI: only the recorded final file inside the managed download
        // directory is eligible. Stale paths survive moving the application data directory.
        let path =
            managed_file(root, &item.file_name).ok_or("The downloaded media is missing from this device.")?;
        Ok((
            path,
            nuvio_trackers::WatchProgressPlaybackSession {
                profile_id: self.profile,
                content_type: item.content_type,
                parent_meta_type: item.parent_meta_type,
                parent_meta_id: item.parent_meta_id,
                video_id: item.video_id,
                title: item.title,
                poster: item.poster,
                logo: item.logo,
                background: item.background,
                episode_title: item.episode_title,
                season_number: item.season_number,
                episode_number: item.episode_number,
                provider_name: Some(item.provider_name),
                provider_addon_id: item.provider_addon_id,
                ..Default::default()
            },
        ))
    }
}

pub(crate) fn folder_sources(folder: &CollectionFolder) -> Vec<(CollectionSource, u32)> {
    folder.resolved_sources().into_iter().map(|s| (s, 0)).collect()
}

pub(crate) fn download_config(
    path: &Path,
    root: &Path,
    resume: nuvio_trackers::StreamResumeState,
) -> Result<nuvio_core::PlayerInitConfig> {
    let source_url = url::Url::from_file_path(path)
        .map_err(|_| "The downloaded file path is invalid.")?
        .to_string();
    let trusted_unc_roots = root
        .to_str()
        .and_then(nuvio_core::media_source::unc_root)
        .into_iter()
        .collect::<Vec<_>>();
    if !nuvio_core::media_source::is_allowed_player_source_in(&source_url, &trusted_unc_roots) {
        return Err("The downloaded file is not in a trusted local folder.".into());
    }
    Ok(nuvio_core::PlayerInitConfig {
        source_url,
        trusted_unc_roots,
        initial_position_ms: resume.position_ms.unwrap_or_default(),
        initial_progress_fraction: resume.progress_fraction,
        lavf_options: Some("protocol_whitelist=file".into()),
        ..Default::default()
    })
}

fn managed_file(root: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty()
        || name.trim() != name
        || name.ends_with('.')
        || name.contains(['/', '\\', ':', '\0'])
        || Path::new(name).file_name()?.to_str()? != name
        || name.to_ascii_lowercase().ends_with(".part")
    {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let path = root.join(name);
    let meta = path.symlink_metadata().ok()?;
    if !meta.file_type().is_file() || meta.len() == 0 {
        return None;
    }
    let path = path.canonicalize().ok()?;
    (path.parent()? == root).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nuvio_core::downloads::DownloadItem;

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "run tools/verify-desktop.sh with generated media and libmpv"]
    fn real_desktop_download_file_decodes() {
        fixture_download_decodes(false);
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "run tools/verify-desktop.sh with generated media and libmpv"]
    fn real_desktop_download_file_decodes_series() {
        fixture_download_decodes(true);
    }

    #[cfg(target_os = "linux")]
    fn fixture_download_decodes(series: bool) {
        let root =
            PathBuf::from(std::env::var_os("NUVIO_APP_SMOKE_DIR").expect("Use tools/verify-desktop.sh"));
        nuvio_player::mpv_ffi::init_linux_locale();
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            time::Duration,
        };
        let original = std::fs::read(root.join("clip.mp4")).unwrap();
        let body = original.clone();
        let download_dir = root.join(format!("actual-download-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&download_dir).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _dir = Cleanup(download_dir.clone());
        let provider = TcpListener::bind("127.0.0.1:0").unwrap();
        provider.set_nonblocking(true).unwrap();
        let base = format!("http://{}", provider.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (route,content_type,bytes) in [
                ("/manifest.json","application/json", br#"{"id":"fixture.download","name":"Downloads","version":"1.0.0","resources":["stream"],"types":["movie"]}"#.as_slice()),
                ("/clip.mp4?sig=temporary-download-token","video/mp4",body.as_slice()),
            ] {
                let deadline=std::time::Instant::now()+Duration::from_secs(8);
                let mut conn=loop {
                    match provider.accept() {
                        Ok((c,_))=>break c,
                        Err(e) if e.kind()==std::io::ErrorKind::WouldBlock && std::time::Instant::now()<deadline
                            => std::thread::sleep(Duration::from_millis(5)),
                        Err(e)=>panic!("missing transfer request: {e}")
                    }
                };
                conn.set_nonblocking(false).unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut line=String::new();
                BufReader::new(&conn).read_line(&mut line).unwrap();
                assert_eq!(line.split_whitespace().next(), Some("GET"));
                assert_eq!(line.split_whitespace().nth(1),Some(route));
                write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",bytes.len()).unwrap();
                conn.write_all(bytes).unwrap();
            }
        });
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let d = Data::new(db.clone(), 1, 1).unwrap();
        let source = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                d.addons()
                    .install(&d.client, &format!("{base}/manifest.json"), true)
                    .await
                    .unwrap();
                let parent = if series {
                    "series:download"
                } else {
                    "movie:download"
                };
                let video = if series { "series:download:2:7" } else { parent };
                let m = nuvio_core::meta::MetaDetails {
                    id: parent.into(),
                    kind: if series { "series".into() } else { "movie".into() },
                    name: "Managed clip".into(),
                    videos: if series {
                        vec![nuvio_core::meta::MetaVideo {
                            id: video.into(),
                            title: "Episode seven".into(),
                            season: Some(2),
                            episode: Some(7),
                            ..Default::default()
                        }]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                };
                let r = nuvio_core::streams::StreamItem {
                    url: Some(format!("{base}/clip.mp4?sig=temporary-download-token")),
                    ..Default::default()
                };
                let source = d.prepare_transfer(&m, video, &r).unwrap();
                let (updates, mut rx) = tokio::sync::watch::channel(None);
                d.clone()
                    .transfer(source.clone(), download_dir.clone(), updates, Default::default())
                    .await
                    .unwrap();
                assert!(
                    rx.borrow_and_update()
                        .as_ref()
                        .is_some_and(|row| row.status == DownloadStatus::Completed)
                );
                if series {
                    let rows = d.download_rows().unwrap();
                    let item = rows.iter().find(|row| row.id == source.id()).unwrap();
                    assert_eq!(
                        (
                            &*item.parent_id,
                            item.season_number,
                            item.episode_number,
                            item.episode.as_deref()
                        ),
                        ("series:download", Some(2), Some(7), Some("Episode seven"))
                    );
                    let other = Data::new(db.clone(), 2, 1).unwrap();
                    assert!(other.download_rows().unwrap().is_empty());
                }
                source
            });
        server.join().unwrap();
        assert!(
            !db.get_setting(DOWNLOADS_KEY)
                .unwrap()
                .unwrap()
                .contains("temporary-download-token")
        );
        let (path, s) = d.downloaded_playback(source.id(), &download_dir).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), original);
        let cfg = download_config(&path, &download_dir, d.resume(&s).unwrap()).unwrap();
        let (_connection, updates) = crate::player::open_config(cfg).unwrap();
        let started = std::time::Instant::now();
        loop {
            let frame = updates.borrow();
            assert!(
                frame.error.is_none(),
                "Managed file playback failed: {:?}",
                frame.error
            );
            if frame.frame.is_some() && frame.playback.position_ms > 1000 {
                break;
            }
            assert!(
                started.elapsed() < std::time::Duration::from_secs(8),
                "No decoded frame for managed file"
            );
            drop(frame);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn legacy_addon_sources_send_genre_and_paginate() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
            time::Duration,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let responses = [
            (
                "/manifest.json",
                r#"{"id":"fixture.collection","name":"Fixture","version":"1.0.0","resources":["catalog"],"types":["movie"],"catalogs":[{"type":"movie","id":"titles","extra":[{"name":"genre","isRequired":true,"options":["Science Fiction"]},{"name":"skip"}]}]}"#,
            ),
            (
                "/catalog/movie/titles/genre=Science%20Fiction.json",
                r#"{"metas":[{"id":"one","type":"movie","name":"First"}]}"#,
            ),
            (
                "/catalog/movie/titles/genre=Science%20Fiction&skip=1.json",
                r#"{"metas":[{"id":"two","type":"movie","name":"Second"}]}"#,
            ),
            (
                "/catalog/movie/titles/genre=Science%20Fiction&skip=2.json",
                r#"{"metas":[]}"#,
            ),
        ];
        let server = std::thread::spawn(move || {
            for (expected, body) in responses {
                let deadline = std::time::Instant::now() + Duration::from_secs(8);
                let mut conn = loop {
                    match listener.accept() {
                        Ok((c, _)) => break c,
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                && std::time::Instant::now() < deadline =>
                        {
                            std::thread::sleep(Duration::from_millis(5))
                        }
                        Err(e) => panic!("missing collection request {expected}: {e}"),
                    }
                };
                // Windows hands the listener's non-blocking mode to accepted connections.
                conn.set_nonblocking(false).unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut line = String::new();
                BufReader::new(&conn).read_line(&mut line).unwrap();
                assert_eq!(line.split_whitespace().nth(1), Some(expected));
                write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let d = Data::new(db.clone(), 1, 1).unwrap();
        db.set_setting(&nuvio_storage::profile_setting_key(COLLECTIONS_KEY,1),r#"[{"id":"c","title":"Collection","folders":[{"id":"f","title":"Folder","catalogSources":[{"addonId":"fixture.collection","type":"movie","catalogId":"titles","genre":"Science Fiction"}]}]}]"#).unwrap();
        let src = folder_sources(&d.collections().unwrap()[0].folders[0]);
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                d.addons()
                    .install(&d.client, &format!("{base}/manifest.json"), true)
                    .await
                    .unwrap();
                let first = d.collection_page(src).await.unwrap();
                assert!(first.failed.is_empty());
                assert_eq!(first.items[0].id, "one");
                let second = d.collection_page(first.next).await.unwrap();
                assert_eq!(second.items[0].id, "two");
                let end = d.collection_page(second.next).await.unwrap();
                assert!(end.items.is_empty() && end.next.is_empty() && end.failed.is_empty());
            });
        server.join().unwrap();
    }

    #[test]
    fn native_transfer_metadata_never_stores_credentials_and_revoked_writes_fail() {
        use nuvio_core::{
            meta::MetaDetails,
            streams::{StreamBehaviorHints, StreamItem, StreamProxyHeaders},
        };
        let database = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let profile = Data::new(Arc::new(database.session_handle()), 2, 1).unwrap();
        let m = MetaDetails {
            id: "movie:fixture".into(),
            kind: "movie".into(),
            name: "Movie".into(),
            ..Default::default()
        };
        let secret = "do-not-store-test-token";
        let stream = StreamItem {
            url: Some(format!("https://example.invalid/video.mp4?sig={secret}")),
            behavior_hints: StreamBehaviorHints {
                filename: Some(format!("{secret}.mp4")),
                proxy_headers: Some(StreamProxyHeaders {
                    request: Some(
                        [
                            ("Authorization".into(), format!("Bearer {secret}")),
                            ("Host".into(), "127.0.0.1".into()),
                        ]
                        .into_iter()
                        .collect(),
                    ),
                    response: None,
                }),
                ..Default::default()
            },
            ..Default::default()
        };
        let job = profile.prepare_transfer(&m, &m.id, &stream).unwrap();
        let persisted = database
            .get_setting(&nuvio_storage::profile_setting_key(DOWNLOADS_KEY, 2))
            .unwrap()
            .unwrap();
        assert!(!persisted.contains(secret));
        assert!(job.0.source_url.contains(secret));
        assert!(!job.0.source_headers.contains_key("Host"));
        assert!(job.0.source_headers.contains_key("Authorization"));
        assert!(
            database
                .get_setting(&nuvio_storage::profile_setting_key(DOWNLOADS_KEY, 1))
                .unwrap()
                .is_none()
        );
        database.replace_session("different-session", true).unwrap();
        assert!(
            profile
                .patch_download(job.id(), |i| i.status = DownloadStatus::Completed)
                .is_err()
        );
    }

    #[test]
    fn stored_data_is_profile_scoped_and_untrusted_paths_are_ignored() {
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let one = Data::new(db.clone(), 1, 1).unwrap();
        let two = Data::new(db.clone(), 2, 1).unwrap();
        let root = std::env::temp_dir().join(format!("nuvio-download-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _dir = Cleanup(root.clone());
        std::fs::write(root.join("movie.mp4"), b"fixture movie").unwrap();
        db.set_setting(
            &nuvio_storage::profile_setting_key(COLLECTIONS_KEY, 1),
            r#"[{"id":"sample","title":"Test","folders":[]}]"#,
        )
        .unwrap();
        let items = StoredDownloadsPayload {
            items: vec![DownloadItem {
                id: "owned".into(),
                status: DownloadStatus::Completed,
                title: "Sample".into(),
                file_name: "movie.mp4".into(),
                local_file_uri: Some("file:///private/other.mp4".into()),
                ..Default::default()
            }],
        };
        db.set_setting(
            &nuvio_storage::profile_setting_key(DOWNLOADS_KEY, 1),
            &serde_json::to_string(&items).unwrap(),
        )
        .unwrap();
        assert_eq!(one.collections().unwrap()[0].title, "Test");
        assert!(two.collections().unwrap().is_empty());
        assert_eq!(one.download_rows().unwrap().len(), 1);
        assert!(two.download_rows().unwrap().is_empty());
        assert!(two.downloaded_playback("owned", &root).is_err());
        let (playback, s) = one.downloaded_playback("owned", &root).unwrap();
        assert_eq!(playback, root.join("movie.mp4").canonicalize().unwrap());
        assert_eq!(s.profile_id, 1);
        let scoped = Data::new(Arc::new(db.session_handle()), 1, 1).unwrap();
        db.replace_session("another-account", true).unwrap();
        assert!(scoped.collections().is_err());
        assert!(scoped.downloaded_playback("owned", &root).is_err());
        for bad in [
            "../movie.mp4",
            "/movie.mp4",
            "other\\movie.mp4",
            "movie.mp4:other",
            "movie.mp4.",
            "movie.mp4.part",
        ] {
            assert!(managed_file(&root, bad).is_none());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("movie.mp4"), root.join("link.mp4")).unwrap();
            assert!(managed_file(&root, "link.mp4").is_none());
        }
    }
}

/// Runtime-only request. The signed URL and any headers are not written to SQLite,
/// not returned to the view, and not printable through Debug.
#[derive(Clone)]
pub(crate) struct TransferSource(
    nuvio_core::downloads::DownloadItem,
    Option<super::media_servers::OriginalDownload>,
);
impl TransferSource {
    pub(crate) fn id(&self) -> &str {
        &self.0.id
    }
}

#[derive(Clone)]
pub(crate) struct RestartTicket {
    profile: i32,
    // Profile numbers repeat across accounts. A stale picker never gains authority
    // over a new selected database, even if it happens to contain an identical row.
    scope: std::sync::Weak<nuvio_storage::Database>,
    saved: nuvio_core::downloads::DownloadItem,
}

impl Data {
    pub(crate) fn prepare_transfer(
        &self,
        m: &nuvio_core::meta::MetaDetails,
        video: &str,
        row: &nuvio_core::streams::StreamItem,
    ) -> Result<TransferSource> {
        let source_url =
            transfer_url(row).ok_or("Only direct, unprotected HTTP(S) downloads are supported here.")?;
        let u = url::Url::parse(&source_url).map_err(|_| "Invalid download address.")?;
        self.transfer_guard()
            .check_url(&u)
            .map_err(|_| "The download target is not trusted.")?;
        self.store_transfer(m, video, row, source_url, None, None)
    }

    pub(crate) async fn prepare_download(
        &self,
        m: &nuvio_core::meta::MetaDetails,
        video: &str,
        row: &nuvio_core::streams::StreamItem,
    ) -> Result<TransferSource> {
        if super::media_servers::Access::recognizes(row) {
            let source = self.prepare_server_download(row, &m.id, video).await?;
            self.store_transfer(m, video, row, source.lease.url().into(), Some(source), None)
        } else {
            self.prepare_transfer(m, video, row)
        }
    }

    pub(crate) fn prepare_replacement_download(
        &self,
        ticket: &RestartTicket,
        meta: &nuvio_core::meta::MetaDetails,
        video: &str,
        row: &nuvio_core::streams::StreamItem,
    ) -> Result<TransferSource> {
        if self.profile != ticket.profile
            || !ticket.scope.ptr_eq(&Arc::downgrade(&self.db))
            || match_fresh_target(&ticket.saved, meta).as_deref() != Some(video)
        {
            return Err("The selected download no longer matches this title and profile.".into());
        }
        let source_url = transfer_url(row).ok_or("Choose a fresh direct HTTP(S) download.")?;
        let url = url::Url::parse(&source_url).map_err(|_| "Invalid download address.")?;
        self.transfer_guard()
            .check_url(&url)
            .map_err(|_| "The download target is not trusted.")?;
        self.store_transfer(meta, video, row, source_url, None, Some(ticket))
    }

    fn store_transfer(
        &self,
        m: &nuvio_core::meta::MetaDetails,
        video: &str,
        row: &nuvio_core::streams::StreamItem,
        source_url: String,
        original: Option<super::media_servers::OriginalDownload>,
        replaces: Option<&RestartTicket>,
    ) -> Result<TransferSource> {
        use nuvio_core::downloads::{DownloadItem, build_file_name, sanitize_request_headers};
        let episode = m.videos.iter().find(|e| e.id == video);
        let now = super::now();
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let id = format!("{now}_{nonce}");
        let mut stored = DownloadItem {
            id: id.clone(),
            content_type: m.kind.clone(),
            parent_meta_id: m.id.clone(),
            parent_meta_type: m.kind.clone(),
            video_id: video.into(),
            title: m.name.clone(),
            poster: m.poster.clone(),
            logo: m.logo.clone(),
            background: m.background.clone(),
            season_number: episode.and_then(|e| e.season),
            episode_number: episode.and_then(|e| e.episode),
            episode_title: episode.map(|e| e.title.clone()),
            // Keep public episode artwork but do not save signed URLs from provider metadata.
            episode_thumbnail: episode.and_then(|e| e.thumbnail.as_ref()).and_then(|art| {
                let u = url::Url::parse(art).ok()?;
                (matches!(u.scheme(), "http" | "https")
                    && u.host_str().is_some()
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.query().is_none()
                    && u.fragment().is_none())
                .then(|| art.clone())
            }),
            provider_name: row.addon_name.clone(),
            provider_addon_id: Some(row.addon_id.clone()),
            stream_title: if original.is_some() {
                "Original server file"
            } else {
                "Direct download"
            }
            .into(),
            status: DownloadStatus::Paused,
            created_at_epoch_ms: now,
            updated_at_epoch_ms: now,
            ..Default::default()
        };
        // A provider can include an address or token in label/filename. Never persist its request
        // headers, arbitrary filename hint, or the URL, even transiently during insertion.
        let extension_hint = original
            .as_ref()
            .and_then(|route| route.extension.as_ref())
            .map(|ext| format!("media.{ext}"));
        stored.file_name = build_file_name(
            &m.name,
            stored.season_number,
            stored.episode_number,
            stored.episode_title.as_deref(),
            "",
            &source_url,
            extension_hint.as_deref(),
            &nonce,
        );
        self.db
            .update_downloads(self.profile, |payload| {
                if replaces.is_some_and(|ticket| {
                    payload
                        .items
                        .iter()
                        .filter(|row| row.id == ticket.saved.id)
                        .count()
                        != 1
                        || !payload.items.iter().any(|row| row == &ticket.saved)
                }) {
                    return Err(nuvio_storage::StorageError::SessionClosed);
                }
                payload.items.insert(0, stored.clone());
                Ok(())
            })
            .map_err(|_| "The download could not be saved for this profile.")?;
        stored.source_url = source_url;
        if original.is_none() {
            stored.source_headers = sanitize_request_headers(
                row.behavior_hints
                    .proxy_headers
                    .as_ref()
                    .and_then(|h| h.request.as_ref()),
            );
            stored.source_headers.retain(|name, value| {
                let name = name.to_ascii_lowercase();
                !matches!(
                    name.as_str(),
                    "host"
                        | "connection"
                        | "transfer-encoding"
                        | "content-length"
                        | "proxy-authorization"
                        | "proxy-connection"
                        | "te"
                        | "trailer"
                        | "upgrade"
                ) && !value.chars().any(|c| c == '\r' || c == '\n' || c == '\0')
            });
        }
        Ok(TransferSource(stored, original))
    }

    fn transfer_guard(&self) -> Arc<nuvio_net::target_guard::LocalTargetGuard> {
        let addon_repository = self.addons();
        nuvio_net::target_guard::LocalTargetGuard::with_source(Arc::new(move || {
            addon_repository
                .active_manifests()
                .unwrap_or_default()
                .into_iter()
                .map(|m| m.transport_url)
                .collect()
        }))
    }

    fn patch_download(
        &self,
        id: &str,
        update: impl FnOnce(&mut nuvio_core::downloads::DownloadItem),
    ) -> Result<DownloadRow> {
        self.db
            .update_downloads(self.profile, |payload| {
                let item = payload
                    .items
                    .iter_mut()
                    .find(|item| item.id == id)
                    .ok_or(nuvio_storage::StorageError::SessionClosed)?;
                update(item);
                item.updated_at_epoch_ms = super::now();
                Ok(DownloadRow::from_item(item))
            })
            .map_err(|_| "This download is no longer available for the active profile.".into())
    }

    pub(crate) async fn transfer(
        self,
        source: TransferSource,
        root: PathBuf,
        updates: tokio::sync::watch::Sender<Option<DownloadRow>>,
        pause: nuvio_net::media_download::TransferPause,
    ) -> Result<()> {
        use nuvio_net::media_download::{
            ProgressCallback, TransferError, TransferOptions, guarded_client, transfer_item_controlled,
        };
        let original = source.1.as_ref();
        let mut server_revoked = original.map(|route| route.revoked.clone());
        if server_revoked
            .as_ref()
            .is_some_and(|rx| rx.has_changed().unwrap_or(true))
        {
            return Err("The media server changed. Choose a new stream.".into());
        }
        let guard = if let Some(route) = original {
            // The only request to loopback is the exact runtime-owned capability, never
            // an addon-supplied loopback URL. Protected transfers prohibit origin changes.
            let capability = route.lease.url().to_owned();
            if capability != source.0.source_url {
                return Err("The server download is no longer available.".into());
            }
            nuvio_net::target_guard::LocalTargetGuard::with_source(Arc::new(move || vec![capability.clone()]))
        } else {
            self.transfer_guard()
        };
        let u = url::Url::parse(&source.0.source_url).map_err(|_| "Invalid download address.")?;
        guard
            .check_url(&u)
            .map_err(|_| "The download target is not trusted.")?;
        let client = guarded_client(&guard, original.is_some() || !source.0.source_headers.is_empty())
            .map_err(|_| "Could not initialize the download.")?;
        let start = self.patch_download(source.id(), |i| {
            if i.status != DownloadStatus::Completed {
                i.status = DownloadStatus::Downloading;
                i.error_message = None;
            }
        })?;
        let completed = start.status == DownloadStatus::Completed;
        updates.send_replace(Some(start));
        if completed {
            return Ok(());
        }

        let revoke = Arc::new(tokio::sync::Notify::new());
        let lost = Arc::clone(&revoke);
        let profile = self.clone();
        let id = source.id().to_owned();
        let progress_updates = updates.clone();
        let progress: ProgressCallback = Arc::new(move |bytes, total| {
            match profile.patch_download(&id, |i| {
                i.downloaded_bytes = bytes.max(0);
                i.total_bytes = total;
            }) {
                Ok(row) => {
                    progress_updates.send_replace(Some(row));
                }
                Err(_) => lost.notify_one(),
            }
        });
        let result = tokio::select! {
            biased;
            _ = async {
                match &mut server_revoked {
                    Some(rx) => { let _ = rx.changed().await; }
                    None => std::future::pending::<()>().await,
                }
            } => Err(TransferError::Paused),
            result=transfer_item_controlled(&client,&root,&source.0,Some(&progress),TransferOptions{max_bytes:Some(80*1024*1024*1024),..Default::default()},Some(&pause))=>result,
            _=revoke.notified()=>return Err("The download stopped because your profile changed.".into()),
        };
        let item = self.patch_download(source.id(), |i| match result {
            Ok(done) => {
                i.status = DownloadStatus::Completed;
                i.local_file_uri = Some(done.local_file_uri);
                i.total_bytes = done.total_bytes.and_then(|size| size.try_into().ok());
                i.downloaded_bytes = i.total_bytes.unwrap_or(i.downloaded_bytes);
            }
            Err(TransferError::Paused) => {
                i.status = DownloadStatus::Paused;
                i.downloaded_bytes = nuvio_net::media_download::partial_length(
                    &root.join(format!("{}.part", source.0.file_name)),
                )
                .try_into()
                .unwrap_or(i64::MAX);
            }
            Err(_) => {
                i.status = DownloadStatus::Failed;
                i.error_message = Some(
                    "The download could not finish. Check your connection and free disk space, then retry."
                        .into(),
                );
            }
        })?;
        if item.status == DownloadStatus::Completed
            && let Some(route) = original
        {
            route.lease.revoke();
        }
        updates.send_replace(Some(item));
        Ok(())
    }
}

impl DownloadRow {
    fn from_item(i: &nuvio_core::downloads::DownloadItem) -> Self {
        Self {
            id: i.id.clone(),
            title: i.title.clone(),
            episode: i.episode_title.clone(),
            season_number: i.season_number,
            episode_number: i.episode_number,
            parent_kind: i.parent_meta_type.clone(),
            parent_id: i.parent_meta_id.clone(),
            status: i.status,
            downloaded: i.downloaded_bytes,
            total: i.total_bytes,
            provider: i.provider_name.clone(),
            thumbnail: i.episode_thumbnail.clone(),
            poster: i.poster_artwork(),
        }
    }
}

fn match_fresh_target(
    saved: &nuvio_core::downloads::DownloadItem,
    details: &nuvio_core::meta::MetaDetails,
) -> Option<String> {
    if details.id != saved.parent_meta_id || details.kind != saved.parent_meta_type {
        return None;
    }
    if details.kind == "movie" {
        return (saved.season_number.is_none()
            && saved.episode_number.is_none()
            && (saved.video_id == details.id
                || details.default_video_id.as_deref() == Some(&saved.video_id)))
        .then(|| saved.video_id.clone());
    }
    let coords = saved.season_number.zip(saved.episode_number)?;
    let mut matching = details.videos.iter().filter(|ep| {
        !ep.id.is_empty()
            && ep.season.zip(ep.episode) == Some(coords)
            && nuvio_trackers::series::is_released_by(ep.released.as_deref(), ep.available, super::now())
    });
    let first = matching.next()?;
    // The provider request is addressed by this ID, not season/episode numbers.
    // If the refreshed catalog uses it twice, it cannot identify the selected episode.
    (matching.next().is_none() && details.videos.iter().filter(|ep| ep.id == first.id).count() == 1)
        .then(|| first.id.clone())
}

#[cfg(test)]
#[test]
fn fresh_download_target_preserves_saved_episode_coordinates() {
    use nuvio_core::{
        downloads::DownloadItem,
        meta::{MetaDetails, MetaVideo},
    };
    let saved = DownloadItem {
        parent_meta_id: "series-id".into(),
        parent_meta_type: "series".into(),
        video_id: "provider-reused".into(),
        season_number: Some(2),
        episode_number: Some(1),
        ..Default::default()
    };
    let mut meta = MetaDetails {
        id: saved.parent_meta_id.clone(),
        kind: saved.parent_meta_type.clone(),
        videos: vec![
            MetaVideo {
                id: "provider-reused".into(),
                season: Some(1),
                episode: Some(1),
                available: true,
                ..Default::default()
            },
            MetaVideo {
                id: "replacement".into(),
                season: Some(2),
                episode: Some(1),
                available: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(match_fresh_target(&saved, &meta).as_deref(), Some("replacement"));
    meta.videos[0].id = "replacement".into();
    assert!(match_fresh_target(&saved, &meta).is_none());
    meta.videos[0].id = "provider-reused".into();
    let other = MetaVideo {
        id: "ambiguous".into(),
        ..meta.videos[1].clone()
    };
    meta.videos.push(other);
    assert!(match_fresh_target(&saved, &meta).is_none());
    meta.videos.pop();
    meta.id = "different-title".into();
    assert!(match_fresh_target(&saved, &meta).is_none());
}
#[cfg(test)]
#[test]
fn fresh_download_rejects_replaced_record_and_other_profile_before_enqueue() {
    use nuvio_core::{downloads::DownloadItem, meta::MetaDetails, streams::StreamItem};
    let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
    let owner = Data::new(db.clone(), 1, 1).unwrap();
    let other = Data::new(db.clone(), 2, 1).unwrap();
    let m = MetaDetails {
        id: "tt1234567".into(),
        kind: "movie".into(),
        name: "Fixture".into(),
        ..Default::default()
    };
    let saved = DownloadItem {
        parent_meta_id: m.id.clone(),
        parent_meta_type: m.kind.clone(),
        video_id: m.id.clone(),
        id: "generated-old".into(),
        status: DownloadStatus::Paused,
        stream_title: "Direct download".into(),
        ..Default::default()
    };
    db.update_downloads(1, |payload| {
        payload.items.push(saved.clone());
        Ok(())
    })
    .unwrap();
    let manifest = nuvio_addons::parse_manifest(
        "http://127.0.0.1:8123/manifest.json",
        r#"{"id":"fixture.stale","name":"Test","version":"1.0.0","types":["movie"],"resources":["stream"]}"#,
    )
    .unwrap();
    let unrelated_db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
    let unrelated = Data::new(unrelated_db.clone(), 1, 1).unwrap();
    unrelated_db
        .update_downloads(1, |payload| {
            payload.items.push(saved.clone());
            Ok(())
        })
        .unwrap();
    unrelated
        .addons()
        .install_inspected(manifest.clone(), true)
        .unwrap();
    owner.addons().install_inspected(manifest, true).unwrap();
    let choice = StreamItem {
        url: Some("http://127.0.0.1:8123/new.mp4".into()),
        ..Default::default()
    };
    let ticket = RestartTicket {
        profile: 1,
        scope: Arc::downgrade(&owner.db),
        saved,
    };
    assert!(
        unrelated
            .prepare_replacement_download(&ticket, &m, &m.id, &choice)
            .is_err()
    );
    assert_eq!(unrelated.download_rows().unwrap().len(), 1);
    assert!(
        other
            .prepare_replacement_download(&ticket, &m, &m.id, &choice)
            .is_err()
    );
    let accepted = owner
        .prepare_replacement_download(&ticket, &m, &m.id, &choice)
        .unwrap();
    assert_ne!(accepted.id(), ticket.saved.id);
    assert_eq!(owner.download_rows().unwrap().len(), 2);
    db.update_downloads(1, |payload| {
        payload
            .items
            .iter_mut()
            .find(|row| row.id == ticket.saved.id)
            .unwrap()
            .downloaded_bytes += 1;
        Ok(())
    })
    .unwrap();
    assert!(
        owner
            .prepare_replacement_download(&ticket, &m, &m.id, &choice)
            .is_err()
    );
    assert_eq!(owner.download_rows().unwrap().len(), 2);
    assert!(other.download_rows().unwrap().is_empty());
}

pub(crate) fn transfer_url(row: &nuvio_core::streams::StreamItem) -> Option<String> {
    let s = nuvio_core::downloads::validate_download_stream(
        row.direct_playback_url(),
        row.behavior_hints.clear_keys.as_deref(),
    )
    .ok()?;
    let u = url::Url::parse(&s).ok()?;
    (matches!(u.scheme(), "http" | "https")
        && u.host_str().is_some()
        && u.username().is_empty()
        && u.password().is_none())
    .then_some(s)
}

pub(crate) mod editor;

pub(crate) mod delete;

#[cfg(test)]
pub(crate) fn test_profile_data(db: Arc<nuvio_storage::Database>, profile: i32) -> Result<Data> {
    Data::new(db, profile, profile)
}

pub(crate) mod archive;

pub(crate) mod history;
