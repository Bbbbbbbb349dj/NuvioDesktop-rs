//! Confirmed completed-file cleanup. Never use a stored URI as an unlink target.
use crate::services::{Data, Result};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use nuvio_core::downloads::{DownloadItem, DownloadStatus};
use std::path::Path;

pub(crate) const SUPPORTED: bool = cfg!(any(target_os = "linux", target_os = "macos"));

#[cfg(any(target_os = "linux", target_os = "macos"))]
use rustix::fd::OwnedFd;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use rustix::fs::{
    AtFlags, FileType, Mode, OFlags, RenameFlags, fstat, open, openat, renameat_with, statat, unlinkat,
};

impl Data {
    pub(crate) fn delete_completed_download(&self, id: &str, root: &Path) -> Result<Vec<super::DownloadRow>> {
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = (id, root);
            Err("Safe local download deletion is not available on this platform.".into())
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            let mut quarantine = None;
            let mut failure = None;
            self.db
                .update_downloads(self.profile, |payload| {
                    let Some(i) = payload
                        .items
                        .iter()
                        .position(|row| row.id == id && row.status == DownloadStatus::Completed)
                    else {
                        return Err(nuvio_storage::StorageError::SessionClosed);
                    };
                    let record = &payload.items[i];
                    let duplicate = payload
                        .items
                        .iter()
                        .filter(|row| row.file_name == record.file_name)
                        .count()
                        != 1;
                    if duplicate {
                        failure = Some("More than one download record refers to this file.".into());
                        return Err(nuvio_storage::StorageError::SessionClosed);
                    }
                    match Quarantine::move_file(root, record) {
                        Ok(file) => quarantine = Some(file),
                        Err(message) => {
                            failure = Some(message);
                            return Err(nuvio_storage::StorageError::SessionClosed);
                        }
                    }
                    payload.items.remove(i);
                    Ok(())
                })
                .map_err(|_| {
                    failure.unwrap_or_else(|| {
                        "This completed download is no longer available for the selected profile.".into()
                    })
                })?;
            if let Some(q) = quarantine {
                q.commit()?;
            }
            self.download_rows()
        }
    }

    /// Delete only an interrupted native transfer and its own holdover. Never infer ownership
    /// from a URL, a legacy filename, or from mere presence of a .part beside a finished file.
    pub(crate) fn delete_interrupted_download(
        &self,
        id: &str,
        observed_status: nuvio_core::downloads::DownloadStatus,
        root: &Path,
    ) -> Result<Vec<super::DownloadRow>> {
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = (id, observed_status, root);
            Err("Safe local download deletion is not available on this platform.".into())
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            if !matches!(observed_status, DownloadStatus::Paused | DownloadStatus::Failed) {
                return Err("Pause the download before removing its incomplete copy.".into());
            }
            let mut quarantine = None;
            let mut failure = None;
            self.db
                .update_downloads(self.profile, |payload| {
                    let mut matching = payload.items.iter().enumerate().filter(|(_, row)| row.id == id);
                    let Some((index, record)) = matching.next().filter(|(_, r)| r.status == observed_status)
                    else {
                        return Err(nuvio_storage::StorageError::SessionClosed);
                    };
                    if matching.next().is_some()
                        || payload
                            .items
                            .iter()
                            .filter(|r| r.file_name == record.file_name)
                            .count()
                            != 1
                    {
                        failure = Some("More than one download record refers to this file.".into());
                        return Err(nuvio_storage::StorageError::SessionClosed);
                    }
                    match stage_partial(root, record) {
                        Ok(staged) => quarantine = staged,
                        Err(message) => {
                            failure = Some(message);
                            return Err(nuvio_storage::StorageError::SessionClosed);
                        }
                    }
                    payload.items.remove(index);
                    Ok(())
                })
                .map_err(|_| {
                    failure.unwrap_or_else(|| {
                "This interrupted download changed or is no longer available for the selected profile.".into()
            })
                })?;
            if let Some(q) = quarantine {
                q.commit()?;
            }
            self.download_rows()
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn root_descriptor(path: &Path) -> Result<OwnedFd> {
    use std::path::Component;
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW;
    let mut parts = path.components();
    if parts.next() != Some(Component::RootDir) {
        return Err("The download folder must be an absolute directory.".into());
    }
    let mut d =
        open("/", flags, Mode::empty()).map_err(|_| "Could not open the managed downloads folder.")?;
    for part in parts {
        let Component::Normal(name) = part else {
            return Err("Invalid managed downloads folder.".into());
        };
        d = openat(&d, name, flags, Mode::empty())
            .map_err(|_| "The managed downloads folder is missing or uses a symbolic link.")?;
    }
    let st = fstat(&d).map_err(|_| "Could not inspect the managed downloads folder.")?;
    if st.st_uid != rustix::process::geteuid().as_raw() || st.st_mode & 0o022 != 0 {
        return Err("The downloads folder is writable by other users.".into());
    }
    Ok(d)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn native_nonce(id: &str) -> Option<&str> {
    let (stamp, nonce) = id.rsplit_once('_')?;
    (!stamp.is_empty()
        && stamp.bytes().all(|c| c.is_ascii_digit())
        && nonce.len() == 32
        && nonce.bytes().all(|c| c.is_ascii_hexdigit()))
    .then_some(nonce)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn owned_path(root: &Path, record: &DownloadItem) -> Result<()> {
    let name = record.file_name.as_str();
    if !nuvio_net::media_download::is_safe_file_name(name) || name.to_ascii_lowercase().ends_with(".part") {
        return Err("The saved download name is not safe.".into());
    }
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if record.id.is_empty()
        || !stem
            .strip_suffix(native_nonce(&record.id).unwrap_or(&record.id))
            .is_some_and(|s| s.ends_with('_'))
    {
        return Err("This filename cannot be tied to the selected download record.".into());
    }
    let saved = record
        .local_file_uri
        .as_deref()
        .and_then(|raw| url::Url::parse(raw).ok())
        .and_then(|url| url.to_file_path().ok());
    if saved.as_deref() != Some(root.join(name).as_path()) {
        return Err("The recorded file is not in this managed downloads folder.".into());
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn stage_partial(root: &Path, record: &DownloadItem) -> Result<Option<Quarantine>> {
    let name = &record.file_name;
    let nonce =
        native_nonce(&record.id).ok_or("This interrupted download was not created by this client.")?;
    if !nuvio_net::media_download::is_safe_file_name(name)
        || name.to_ascii_lowercase().ends_with(".part")
        || !Path::new(name)
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_suffix(nonce))
            .is_some_and(|s| s.ends_with('_'))
        || record.local_file_uri.is_some()
        || !record.source_url.is_empty()
        || !record.source_headers.is_empty()
        || record.torrent_source.is_some()
    {
        return Err("This partial file cannot be tied to the selected native transfer.".into());
    }
    let dir = root_descriptor(root)?;
    match statat(&dir, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
        Err(rustix::io::Errno::NOENT) => {}
        _ => return Err("A final file already exists; neither file was removed.".into()),
    }
    let partial = format!("{name}.part");
    let identity = match statat(&dir, &partial, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) => st,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(_) => return Err("Could not inspect the managed partial safely.".into()),
    };
    let owner = fstat(&dir)
        .map_err(|_| "Could not inspect the downloads folder.")?
        .st_uid;
    if FileType::from_raw_mode(identity.st_mode) != FileType::RegularFile
        || identity.st_uid != owner
        || identity.st_nlink != 1
        || record
            .total_bytes
            .is_some_and(|total| total > 0 && identity.st_size > total)
    {
        return Err("The partial is linked, externally owned, or does not match the recorded size.".into());
    }
    Quarantine::move_named(dir, partial, identity).map(Some)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct Quarantine {
    dir: OwnedFd,
    original: String,
    temporary: String,
    restore: bool,
    identity: rustix::fs::Stat,
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Quarantine {
    fn move_file(root: &Path, item: &DownloadItem) -> Result<Self> {
        owned_path(root, item)?;
        let dir = root_descriptor(root)?;
        let owner = fstat(&dir)
            .map_err(|_| "Could not inspect the downloads folder.")?
            .st_uid;
        let identity = statat(&dir, &item.file_name, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|_| "The managed download is missing.")?;
        if FileType::from_raw_mode(identity.st_mode) != FileType::RegularFile
            || identity.st_uid != owner
            || identity.st_nlink != 1
            || identity.st_size <= 0
            || item
                .total_bytes
                .is_some_and(|expected| expected > 0 && expected != identity.st_size)
        {
            return Err("The file is linked, externally owned, or no longer matches the download.".into());
        }
        Self::move_named(dir, item.file_name.clone(), identity)
    }

    fn move_named(dir: OwnedFd, original: String, identity: rustix::fs::Stat) -> Result<Self> {
        let temporary = format!(".nuvio-pending-delete-{}", uuid::Uuid::new_v4().simple());
        renameat_with(&dir, &original, &dir, &temporary, RenameFlags::NOREPLACE)
            .map_err(|_| "Could not safely prepare the managed download file for removal.")?;
        let q = Self {
            dir,
            original,
            temporary,
            restore: true,
            identity,
        };
        let moved = statat(&q.dir, &q.temporary, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|_| "The staged file could not be verified and was not deleted.")?;
        if !q.matches(&moved) {
            return Err("The file changed during removal and was not deleted.".into());
        }
        Ok(q)
    }
    fn matches(&self, moved: &rustix::fs::Stat) -> bool {
        moved.st_dev == self.identity.st_dev
            && moved.st_ino == self.identity.st_ino
            && moved.st_mode == self.identity.st_mode
            && moved.st_uid == self.identity.st_uid
            && moved.st_size == self.identity.st_size
            && moved.st_nlink == 1
    }
    fn commit(mut self) -> Result<()> {
        self.restore = false;
        if !statat(&self.dir, &self.temporary, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|st| self.matches(&st)) {
            return Err(
                "The download record was removed, but the staged file changed and was preserved.".into(),
            );
        }
        unlinkat(&self.dir, &self.temporary, AtFlags::empty()).map_err(|_| {
            format!(
                "The download was removed from the list, but cleanup could not remove {}.",
                self.temporary
            )
        })
    }
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Drop for Quarantine {
    fn drop(&mut self) {
        if self.restore {
            let _ = renameat_with(
                &self.dir,
                &self.temporary,
                &self.dir,
                &self.original,
                RenameFlags::NOREPLACE,
            );
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, sync::Arc};
    fn record(root: &Path) -> DownloadItem {
        let file_name = "Video_fixture_1.mp4";
        DownloadItem {
            id: "fixture_1".into(),
            status: DownloadStatus::Completed,
            file_name: file_name.into(),
            local_file_uri: Some(
                url::Url::from_file_path(root.join(file_name))
                    .unwrap()
                    .to_string(),
            ),
            total_bytes: Some(4),
            ..Default::default()
        }
    }
    #[test]
    fn deletes_only_a_completed_profile_owned_managed_file() {
        let fixture = tempfile::tempdir().unwrap();
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let profile = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 1).unwrap();
        let row = record(fixture.path());
        let path = fixture.path().join(&row.file_name);
        fs::write(&path, b"clip").unwrap();
        db.update_downloads(1, |p| {
            p.items.push(row.clone());
            Ok(())
        })
        .unwrap();
        assert!(other.delete_completed_download(&row.id, fixture.path()).is_err());
        assert!(path.exists());
        db.update_downloads(1, |p| {
            let mut other = row.clone();
            other.id = "another-record".into();
            p.items.push(other);
            Ok(())
        })
        .unwrap();
        assert!(
            profile
                .delete_completed_download(&row.id, fixture.path())
                .is_err()
        );
        assert!(path.is_file());
        db.update_downloads(1, |p| {
            p.items.pop();
            Ok(())
        })
        .unwrap();

        assert!(
            profile
                .delete_completed_download(&row.id, fixture.path())
                .unwrap()
                .is_empty()
        );
        assert!(!path.exists());
        assert_eq!(fs::read_dir(fixture.path()).unwrap().count(), 0);
    }
    #[test]
    fn removes_only_paused_native_owned_partial_without_following_links() {
        let root = tempfile::tempdir().unwrap();
        let db = Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let this = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 2).unwrap();
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let row = DownloadItem {
            id: format!("1730000000_{nonce}"),
            file_name: format!("movie_{nonce}.mp4"),
            status: DownloadStatus::Paused,
            total_bytes: Some(8),
            ..Default::default()
        };
        let partial = root.path().join(format!("{}.part", row.file_name));
        let final_file = root.path().join(&row.file_name);
        let neighbor = root.path().join("neighbor.mp4.part");
        fs::write(&neighbor, b"preserve").unwrap();
        db.update_downloads(1, |payload| {
            payload.items.push(row.clone());
            Ok(())
        })
        .unwrap();
        symlink(&neighbor, &partial).unwrap();
        assert!(
            this.delete_interrupted_download(&row.id, DownloadStatus::Paused, root.path())
                .is_err()
        );
        assert!(fs::symlink_metadata(&partial).unwrap().is_symlink());
        fs::remove_file(&partial).unwrap();
        fs::hard_link(&neighbor, &partial).unwrap();
        assert!(
            this.delete_interrupted_download(&row.id, DownloadStatus::Paused, root.path())
                .is_err()
        );
        fs::remove_file(&partial).unwrap();
        fs::write(&partial, b"part").unwrap();
        assert!(
            other
                .delete_interrupted_download(&row.id, DownloadStatus::Paused, root.path())
                .is_err()
        );
        assert!(
            this.delete_interrupted_download(&row.id, DownloadStatus::Failed, root.path())
                .is_err()
        );
        assert!(
            this.delete_interrupted_download(&row.id, DownloadStatus::Downloading, root.path())
                .is_err()
        );
        fs::write(&final_file, b"manual").unwrap();
        assert!(
            this.delete_interrupted_download(&row.id, DownloadStatus::Paused, root.path())
                .is_err()
        );
        assert_eq!(fs::read(&final_file).unwrap(), b"manual");
        assert_eq!(fs::read(&partial).unwrap(), b"part");
        assert_eq!(this.download_rows().unwrap().len(), 1);
        fs::remove_file(&final_file).unwrap();
        assert!(
            this.delete_interrupted_download(&row.id, DownloadStatus::Paused, root.path())
                .unwrap()
                .is_empty()
        );
        assert_eq!(fs::read(&neighbor).unwrap(), b"preserve");
        assert!(!partial.exists());
    }
    #[test]
    fn rejects_external_uri_symlinks_hardlinks_and_ambiguous_names() {
        let fixture = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        let mut row = record(fixture.path());
        let target = external.path().join("outside.mp4");
        let path = fixture.path().join(&row.file_name);
        fs::write(&target, b"clip").unwrap();
        symlink(&target, &path).unwrap();
        assert!(Quarantine::move_file(fixture.path(), &row).is_err());
        assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
        fs::remove_file(&path).unwrap();
        fs::hard_link(&target, &path).unwrap();
        assert!(Quarantine::move_file(fixture.path(), &row).is_err());
        fs::remove_file(&path).unwrap();
        fs::write(&path, b"clip").unwrap();
        row.local_file_uri = Some(url::Url::from_file_path(&target).unwrap().to_string());
        assert!(Quarantine::move_file(fixture.path(), &row).is_err());
        let linkroot = external.path().join("linked-root");
        symlink(fixture.path(), &linkroot).unwrap();
        assert!(Quarantine::move_file(&linkroot, &record(&linkroot)).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"clip");
        assert_eq!(fs::read(&path).unwrap(), b"clip");
        // Aborted SQLite commit/profile changes restore the original entry.
        drop(Quarantine::move_file(fixture.path(), &record(fixture.path())).unwrap());
        assert!(path.exists());
    }
}
