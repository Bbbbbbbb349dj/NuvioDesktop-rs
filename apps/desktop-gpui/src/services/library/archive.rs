//! Shared release-format collection arrays, with bounded local IO.
use crate::services::{Data, Result};
use nuvio_core::collections::{Collection, decode_collections};
use nuvio_sync::User;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, io::Read, path::Path};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 100_000;
pub(crate) struct Archive {
    pub(crate) collections: Vec<Collection>,
    raw: Vec<Value>,
}
impl Archive {
    fn parse(raw: Vec<Value>) -> Result<Self> {
        let mut nodes = 0;
        for value in &raw {
            check(value, 0, &mut nodes)?;
        }
        let text = serde_json::to_string(&raw).map_err(|_| "Could not encode the collection archive.")?;
        if text.len() > MAX_BYTES {
            return Err("Collection archives are limited to 2 MiB.".into());
        }
        let collections = decode_collections(&text)
            .map_err(|_| "Expected a Nuvio collection array containing collection and folder records.")?;
        let mut ids = HashSet::new();
        for c in &collections {
            if c.id.trim().is_empty() || !ids.insert(&c.id) {
                return Err("The archive contains a blank or duplicate collection ID.".into());
            }
            let mut folders = HashSet::new();
            for f in &c.folders {
                if f.id.trim().is_empty() || !folders.insert(&f.id) {
                    return Err("The archive contains a blank or duplicate folder ID.".into());
                }
            }
        }
        Ok(Self { collections, raw })
    }
    pub(crate) fn read(path: &Path) -> Result<Self> {
        archive_extension(path)?;
        let meta = std::fs::symlink_metadata(path).map_err(|_| "The selected archive cannot be read.")?;
        if !meta.file_type().is_file() || meta.len() > MAX_BYTES as u64 {
            return Err("Select a regular JSON file no larger than 2 MiB, not a link.".into());
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let file = std::fs::File::from(
            rustix::fs::open(
                path,
                rustix::fs::OFlags::RDONLY
                    | rustix::fs::OFlags::NONBLOCK
                    | rustix::fs::OFlags::NOFOLLOW
                    | rustix::fs::OFlags::CLOEXEC,
                rustix::fs::Mode::empty(),
            )
            .map_err(|_| "The archive could not be opened safely.")?,
        );
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let file = std::fs::File::open(path).map_err(|_| "The archive could not be opened.")?;
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err("Select a regular JSON file.".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "The archive could not be read.")?;
        if bytes.len() > MAX_BYTES {
            return Err("Collection archives are limited to 2 MiB.".into());
        }
        Self::parse(
            serde_json::from_slice::<Vec<Value>>(&bytes)
                .map_err(|_| "Expected a Nuvio JSON collection array, not a profile or account backup.")?,
        )
    }
    pub(crate) fn write(&self, path: &Path) -> Result<()> {
        archive_extension(path)?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or("Select an archive location.")?;
        let mut file = tempfile::NamedTempFile::new_in(parent)
            .map_err(|_| "Cannot create an archive in this folder.")?;
        serde_json::to_writer(&mut file, &self.raw).map_err(|_| "Could not write the collection archive.")?;
        file.as_file()
            .sync_all()
            .map_err(|_| "Could not save the collection archive.")?;
        // Never overwrite another file or follow a destination link returned by the picker.
        file.persist_noclobber(path)
            .map_err(|_| "Choose a new JSON filename. An existing file will not be overwritten.")?;
        Ok(())
    }
}
fn archive_extension(path: &Path) -> Result<()> {
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
    {
        Ok(())
    } else {
        Err("Choose a filename ending in .json.".into())
    }
}

fn check(value: &Value, depth: usize, nodes: &mut usize) -> Result<()> {
    *nodes = nodes.saturating_add(1);
    if depth > MAX_DEPTH || *nodes > MAX_NODES {
        return Err("The collection archive is too deeply nested or too large.".into());
    }
    match value {
        Value::Object(object) => {
            for (name, value) in object {
                let key = name
                    .chars()
                    .filter(char::is_ascii_alphanumeric)
                    .collect::<String>()
                    .to_ascii_lowercase();
                if matches!(
                    key.as_str(),
                    "user"
                        | "userid"
                        | "owner"
                        | "ownerid"
                        | "email"
                        | "profile"
                        | "profiles"
                        | "profileid"
                        | "profileindex"
                        | "profilescope"
                        | "profiledata"
                        | "localfileuri"
                        | "localpath"
                        | "downloadpath"
                        | "devicepath"
                        | "session"
                        | "account"
                        | "accounts"
                        | "accountid"
                        | "headers"
                        | "requestheaders"
                        | "responseheaders"
                        | "cookies"
                        | "cookie"
                        | "secret"
                        | "pin"
                        | "authorization"
                        | "credentials"
                        | "credential"
                        | "password"
                        | "apikey"
                        | "clientsecret"
                        | "clearkeys"
                        | "signature"
                        | "sig"
                        | "refreshcredential"
                ) || key.ends_with("profileid")
                    || key.ends_with("profileindex")
                    || key.ends_with("accountid")
                    || key.ends_with("token")
                    || key.ends_with("password")
                    || key.ends_with("secret")
                {
                    return Err(
                        "Collection archives cannot include account, profile, or credential fields.".into(),
                    );
                }
                check(value, depth + 1, nodes)?;
            }
        }
        Value::Array(items) => {
            for value in items {
                check(value, depth + 1, nodes)?
            }
        }
        Value::String(raw) => {
            let s = raw.trim();
            let lower = s.to_ascii_lowercase();
            if lower.starts_with("bearer ")
                || lower.starts_with("basic ")
                || lower.starts_with("file:")
                || lower.starts_with("authorization:")
                || lower.starts_with("proxy-authorization:")
                || lower.starts_with("cookie:")
                || lower.starts_with("set-cookie:")
                || lower.starts_with("x-api-key:")
                || lower.starts_with("eyjh") && s.matches('.').count() == 2
            {
                return Err(
                    "Collection archives cannot include credentials or local file references.".into(),
                );
            }
            if lower.starts_with("https://") || lower.starts_with("http://") {
                let u = url::Url::parse(s).map_err(|_| "An archive URL is invalid.")?;
                let host = u.host_str().unwrap_or_default();
                if !u.username().is_empty()
                    || u.password().is_some()
                    || u.query().is_some()
                    || u.fragment().is_some()
                    || host.trim_end_matches('.').eq_ignore_ascii_case("localhost")
                    || host.ends_with(".local")
                    || host
                        .trim_matches(['[', ']'])
                        .parse::<std::net::IpAddr>()
                        .is_ok_and(nuvio_net::target_guard::is_local_ip)
                {
                    return Err("Archive URLs must be public and must not contain credentials, query strings, or fragments.".into());
                }
            }
        }
        _ => {}
    }
    Ok(())
}

impl Data {
    fn archive_rows(&self) -> Result<Vec<Value>> {
        let key = nuvio_storage::profile_setting_key(super::COLLECTIONS_KEY, self.profile);
        let raw = self
            .db
            .get_setting(&key)
            .map_err(|_| "The active profile cannot be accessed.")?;
        match raw.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => {
                serde_json::from_str(s).map_err(|_| "The saved collections archive is invalid.".into())
            }
            _ => Ok(Vec::new()),
        }
    }
    pub(crate) fn export_archive(&self) -> Result<Archive> {
        Archive::parse(self.archive_rows()?)
    }
    pub(crate) fn replace_archive(&self, archive: &Archive) -> Result<Vec<Collection>> {
        self.db
            .update_collections(self.profile, |stored| {
                *stored = archive.raw.clone();
                Ok(archive.collections.clone())
            })
            .map_err(|_| "Could not save the archive for the selected profile.".into())
    }
    /// The account's copy when this computer last read or sent it (`sync/documents.rs`).
    fn known_copy_key(&self, user: &User) -> String {
        format!("gpui_collections_known_{}_{}", user.id, self.profile)
    }
    /// The fingerprint of that copy, if there was one.
    pub(crate) fn known_collections(&self, user: &User) -> Result<Option<String>> {
        self.db
            .get_setting(&self.known_copy_key(user))
            .map_err(|_| "The active profile cannot be accessed.".into())
    }
    /// When this cannot be saved, changes made while the app is closed are taken for old ones.
    pub(crate) fn remember_collections(&self, user: &User, copy: &[Value]) {
        let _ = self
            .db
            .set_setting(&self.known_copy_key(user), &fingerprint(copy));
    }
}
/// The server stores the array as `jsonb`, which gives the keys back in another order.
pub(crate) fn fingerprint(copy: &[Value]) -> String {
    let mut copy = Value::Array(copy.to_vec());
    copy.sort_all_objects();
    Sha256::digest(copy.to_string().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;
    #[test]
    fn a_copy_is_known_whatever_order_the_server_gives_its_keys_in() {
        let sent = [json!({ "id": "a", "title": "T" })];
        let back: Vec<Value> = serde_json::from_str(r#"[{"title":"T","id":"a"}]"#).unwrap();
        assert_eq!(fingerprint(&sent), fingerprint(&back));
        assert_ne!(
            fingerprint(&sent),
            fingerprint(&[json!({ "id": "a", "title": "U" })])
        );
    }

    #[test]
    fn imports_exports_and_reopens_a_profile_without_reencoding_opaque_fields() {
        let folder = tempfile::tempdir().unwrap();
        let db_path = folder.path().join("isolated.db");
        let archive_path = folder.path().join("original.json");
        let out = folder.path().join("export.json");
        let raw = json!([{"id":"id","title":"Synthetic title","opaqueTop":{"version":9},"folders":[{
            "id":"folder","title":"Folder","futureArtwork":"https://art.example.invalid/movie.png",
            "sources":[{"provider":"future","customId":"opaque-id","invented":true}]
        }]}]);
        std::fs::write(&archive_path, raw.to_string()).unwrap();
        let archive = Archive::read(&archive_path).unwrap();
        {
            let database = Arc::new(nuvio_storage::Database::open(&db_path).unwrap());
            let mine = super::super::test_profile_data(database.clone(), 2).unwrap();
            let other = super::super::test_profile_data(database, 1).unwrap();
            mine.replace_archive(&archive).unwrap();
            assert!(other.collections().unwrap().is_empty());
            mine.export_archive().unwrap().write(&out).unwrap();
            assert!(
                mine.export_archive().unwrap().write(&out).is_err(),
                "export must not overwrite"
            );
        }
        let stored =
            super::super::test_profile_data(Arc::new(nuvio_storage::Database::open(&db_path).unwrap()), 2)
                .unwrap();
        let round_trip = stored.export_archive().unwrap();
        assert_eq!(round_trip.collections[0].title, "Synthetic title");
        assert_eq!(Value::Array(round_trip.raw), raw);
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(out).unwrap()).unwrap(),
            raw
        );
    }

    #[test]
    fn rejects_scope_credentials_malformed_and_oversized_archives() {
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("rejected.json");
        for bad in [
            json!({"profileId":3,"collections":[]}),
            json!([{"id":"id","title":"X","access_token":"fake"}]),
            json!([{"id":"id","title":"X","opaque":{"ProfileIndex":9}}]),
            json!([{"id":"id","title":"X","opaque":{"api_key":"fake"}}]),
            json!([{"id":"id","title":"X","opaque":"https://example.invalid/x?sig=fake"}]),
            json!([{"id":"id","title":"X","opaque":"https://username:password@example.invalid/x"}]),
            json!([{"id":"id","title":"X","opaque":"http://127.0.0.1/avatar.png"}]),
            json!([{"id":"id","title":"X","opaque":"http://[::1]/avatar.png"}]),
            json!([{"id":"id","title":"X","opaque":"file:///var/private.json"}]),
            json!([{"id":"id","title":"One"},{"id":"id","title":"Two"}]),
        ] {
            std::fs::write(&path, bad.to_string()).unwrap();
            assert!(Archive::read(&path).is_err(), "{bad}");
        }
        std::fs::write(&path, vec![b' '; MAX_BYTES + 1]).unwrap();
        assert!(Archive::read(&path).is_err());
    }
}
