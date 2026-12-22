//! An opt-in hero preview uses an installed provider's same-origin bounded MP4,
//! never a webpage extractor, player headers, or the user's watch history.
use super::{Data, HttpClient, NetConfig, err};
use nuvio_addons::AddonClient;
use nuvio_core::meta::{MetaPreview, MetaTrailer};
use nuvio_net::target_guard::LocalTargetGuard;
use std::{io::Write, sync::Arc, time::Duration};
use tempfile::NamedTempFile;
use url::Url;

const LIMIT: usize = 24 * 1024 * 1024;
const REQUEST_TIME: Duration = Duration::from_secs(8);

fn video_url(origin: &Url, trailer: &MetaTrailer) -> Option<Url> {
    let source = origin.join(trailer.url.as_deref()?).ok()?;
    if source.origin() != origin.origin()
        || !source.username().is_empty()
        || source.password().is_some()
        || source.query().is_some()
        || source.fragment().is_some()
        || !source.path().to_ascii_lowercase().ends_with(".mp4")
    {
        return None;
    }
    Some(source)
}

fn valid_mp4(bytes: &[u8]) -> bool {
    bytes.len() > 16 && bytes.get(4..8) == Some(b"ftyp")
}

impl Data {
    pub(crate) async fn home_preview(&self, item: &MetaPreview) -> super::Result<Option<NamedTempFile>> {
        self.direct_trailer(item, None).await
    }

    pub(crate) async fn direct_trailer(
        &self,
        item: &MetaPreview,
        selected: Option<&MetaTrailer>,
    ) -> super::Result<Option<NamedTempFile>> {
        if !matches!(item.kind.as_str(), "movie" | "series")
            || nuvio_core::library::is_server_item_id(Some(&item.id))
        {
            return Ok(None);
        }
        let manifests = self.addons().active_manifests().map_err(err)?;
        // Only addresses already granted by the account's enabled add-ons can reach private
        // LAN hosts. A selected preview is still tied to the exact answering origin and port.
        let origins: Vec<_> = manifests.iter().map(|m| m.transport_url.clone()).collect();
        let guard = LocalTargetGuard::with_source(Arc::new(move || origins.clone()));
        let http = HttpClient::guarded_no_redirect(NetConfig::default(), &guard).map_err(err)?;
        let client = AddonClient::new(http.clone());
        for manifest in manifests
            .iter()
            .filter(|m| m.supports_resource("meta", &item.kind, &item.id))
            .take(8)
        {
            let Ok(origin) = Url::parse(&manifest.transport_url) else {
                continue;
            };
            if !matches!(origin.scheme(), "https" | "http") || guard.check_url(&origin).is_err() {
                continue;
            }
            let Ok(Ok(meta)) = tokio::time::timeout(
                REQUEST_TIME,
                client.fetch_meta(manifest, &item.kind, &item.id, None),
            )
            .await
            else {
                continue;
            };
            if meta.id != item.id || meta.kind != item.kind {
                continue;
            }
            let eligible: Vec<_> = meta
                .trailers
                .into_iter()
                .filter(|trailer| video_url(&origin, trailer).is_some())
                .take(32)
                .collect();
            let choice = match selected {
                Some(selected) => eligible
                    .iter()
                    .find(|trailer| trailer.key == selected.key && trailer.url == selected.url),
                None => nuvio_core::hero_trailer::select_hero_trailer(&eligible),
            };
            let Some(source) = choice.and_then(|trailer| video_url(&origin, trailer)) else {
                // Never fall back to another trailer or to a different provider on click.
                return Ok(None);
            };
            if guard.check_url(&source).is_err() {
                return Ok(None);
            }
            let Ok(media) = http
                .request_raw_bytes("GET", source.as_str(), &[], "", LIMIT, Some(REQUEST_TIME))
                .await
            else {
                return Ok(None);
            };
            if media.status != 200
                || media.truncated
                || !valid_mp4(&media.bytes)
                || !media.headers.iter().any(|(name, value)| {
                    name.eq_ignore_ascii_case("content-type")
                        && value
                            .split(';')
                            .next()
                            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("video/mp4"))
                })
            {
                return Ok(None);
            }
            // No remote URL, token, manifest headers, or redirect are handed to libmpv.
            let file = tokio::task::spawn_blocking(move || {
                let mut file = tempfile::Builder::new()
                    .prefix("nuvio-hero-")
                    .suffix(".mp4")
                    .tempfile()?;
                file.write_all(&media.bytes)?;
                Ok::<_, std::io::Error>(file)
            })
            .await
            .map_err(err)?
            .map_err(err)?;
            return Ok(Some(file));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_direct_credential_free_same_origin_mp4_is_eligible() {
        let origin = Url::parse("https://addon.invalid/manifest.json").unwrap();
        let read = |source: &str| {
            video_url(
                &origin,
                &MetaTrailer {
                    url: Some(source.into()),
                    ..Default::default()
                },
            )
        };
        assert!(read("/public/trailer.mp4").is_some());
        for wrong in [
            "https://www.youtube.com/watch?v=abcdefghijk",
            "https://other.invalid/trailer.mp4",
            "https://addon.invalid:884/trailer.mp4",
            "/public/trailer.mp4?token=private",
            "https://user@addon.invalid/public/trailer.mp4",
            "file:///tmp/trailer.mp4",
            "/public/trailer.m3u8",
        ] {
            assert!(read(wrong).is_none());
        }
        assert!(!valid_mp4(b"#EXTM3U\nlocal playlist or HTML is not accepted"));
    }
}
