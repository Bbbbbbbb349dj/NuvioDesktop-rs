//! Native edits use current transactional data rather than replacing a stale UI snapshot.
use crate::services::{Data, Result};
use nuvio_core::collections::{
    Collection, CollectionCatalogSource, CollectionFolder, CollectionSource, collections_for_editor,
    collections_from_editor, deduplicated_by_id, merge_collections_json,
};
use nuvio_storage::StorageError;
use serde_json::{Value, json};

#[derive(Clone, Debug)]
pub(crate) struct CatalogChoice {
    pub addon_id: String,
    pub addon_name: String,
    pub kind: String,
    pub catalog_id: String,
    pub title: String,
    pub genres: Vec<String>,
    pub requires_genre: bool,
}
impl CatalogChoice {
    pub(crate) fn label(&self) -> String {
        format!("{} · {}", self.addon_name, self.title)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum CollectionChange {
    NewFolder(String, String),
    RenameCollection(String, String),
    RenameFolder(String, String, String),
    Cover(String, String, Option<String>),
    Emoji(String, String, Option<String>),
    ClearCover(String, String),
    Shape(String, String, String),
    Backdrop(String, Option<String>),
    Pin(String, bool),
    ViewMode(String, String),
    ShowAll(String, bool),
    HideTitle(String, String, bool),
    MoveCollection(String, bool),
    MoveFolder(String, String, bool),
    DeleteCollection(String),
    DeleteFolder(String, String),
    AddSource(String, String, CatalogChoice, Option<String>),
    RemoveSource(String, String, usize, Box<CollectionSource>),
}

#[derive(Clone)]
pub(crate) struct CollectionDraft {
    owner: std::sync::Arc<nuvio_storage::Database>,
    profile: i32,
    baseline: Vec<Value>,
    root_id: String,
    working: Vec<Collection>,
}

impl CollectionDraft {
    pub(crate) fn list(&self) -> &[Collection] {
        &self.working
    }
    pub(crate) fn root_id(&self) -> &str {
        &self.root_id
    }
    pub(crate) fn is_new(&self) -> bool {
        !self
            .baseline
            .iter()
            .any(|row| row.get("id").and_then(Value::as_str) == Some(self.root_id()))
    }
    fn matches_owner(&self, data: &Data) -> bool {
        self.profile == data.profile && std::sync::Arc::ptr_eq(&self.owner, &data.db)
    }
}

fn invalid(message: &str) -> StorageError {
    StorageError::Serde(message.into())
}

impl Data {
    pub(crate) fn collection_choices(&self) -> Result<Vec<CatalogChoice>> {
        let enabled = self.addons().active_addons().map_err(super::super::err)?;
        let mut out = Vec::new();
        for a in enabled {
            let name = a.display_title();
            let Some(m) = a.manifest else { continue };
            for c in m.catalogs {
                if c.extra.iter().any(|e| e.is_required && e.name != "genre") {
                    continue;
                }
                let extra = c.extra("genre");
                let genres = extra.map_or_else(Vec::new, |e| e.options.clone());
                let requires_genre = extra.is_some_and(|e| e.is_required);
                if requires_genre && genres.is_empty() {
                    continue;
                }
                out.push(CatalogChoice {
                    addon_id: m.id.clone(),
                    addon_name: name.clone(),
                    kind: c.kind,
                    catalog_id: c.id.clone(),
                    title: if c.name.trim().is_empty() { c.id } else { c.name },
                    genres,
                    requires_genre,
                });
            }
        }
        Ok(out)
    }

    fn validate_collection_change(&self, change: &CollectionChange) -> Result<()> {
        if let CollectionChange::AddSource(_, _, choice, genre) = change {
            let found = self
                .collection_choices()?
                .into_iter()
                .find(|c| {
                    c.addon_id == choice.addon_id
                        && c.kind == choice.kind
                        && c.catalog_id == choice.catalog_id
                })
                .ok_or("This addon catalog is no longer available.")?;
            match genre {
                Some(genre) if !found.genres.contains(genre) => {
                    return Err("Choose an available genre.".into());
                }
                None if found.requires_genre => return Err("This catalog requires a genre.".into()),
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) fn begin_collection_draft(&self, existing: Option<&str>) -> Result<CollectionDraft> {
        let key = nuvio_storage::profile_setting_key(super::COLLECTIONS_KEY, self.profile);
        let baseline: Vec<Value> = self
            .db
            .get_setting(&key)
            .map_err(super::super::err)?
            .map(|raw| serde_json::from_str(&raw))
            .transpose()
            .map_err(|_| "The saved collection data could not be read.")?
            .unwrap_or_default();
        let original: Vec<Collection> = serde_json::from_value(Value::Array(baseline.clone()))
            .map_err(|_| "The saved collection data could not be read.")?;
        let mut working = collections_for_editor(deduplicated_by_id(original));
        let root_id = if let Some(id) = existing {
            if baseline
                .iter()
                .filter(|row| row.get("id").and_then(Value::as_str) == Some(id))
                .count()
                != 1
                || !working.iter().any(|c| c.id == id)
            {
                return Err("The collection is unavailable or its identity is ambiguous.".into());
            }
            id.into()
        } else {
            let item: Collection =
                serde_json::from_value(json!({"id":uuid::Uuid::new_v4().to_string(),"title":""}))
                    .map_err(|_| "Could not create an empty collection draft.")?;
            let id = item.id.clone();
            working.push(item);
            id
        };
        Ok(CollectionDraft {
            owner: self.db.clone(),
            profile: self.profile,
            baseline,
            root_id,
            working,
        })
    }

    pub(crate) fn change_collection_draft(
        &self,
        draft: &mut CollectionDraft,
        change: CollectionChange,
    ) -> Result<()> {
        if !draft.matches_owner(self) {
            return Err("The selected profile changed.".into());
        }
        let target = match &change {
            CollectionChange::NewFolder(id, _)
            | CollectionChange::RenameCollection(id, _)
            | CollectionChange::RenameFolder(id, ..)
            | CollectionChange::Cover(id, ..)
            | CollectionChange::ClearCover(id, ..)
            | CollectionChange::Emoji(id, ..)
            | CollectionChange::Shape(id, ..)
            | CollectionChange::Backdrop(id, _)
            | CollectionChange::Pin(id, _)
            | CollectionChange::ViewMode(id, _)
            | CollectionChange::ShowAll(id, _)
            | CollectionChange::HideTitle(id, ..)
            | CollectionChange::MoveFolder(id, ..)
            | CollectionChange::DeleteFolder(id, ..)
            | CollectionChange::AddSource(id, ..)
            | CollectionChange::RemoveSource(id, ..) => id,
            _ => return Err("This action is outside the open collection draft.".into()),
        };
        if target != &draft.root_id {
            return Err("This action targets another collection.".into());
        }
        self.validate_collection_change(&change)?;
        // A failed validation leaves even the in-memory draft unmodified.
        let mut next = draft.working.clone();
        apply(&mut next, change).map_err(super::super::err)?;
        draft.working = next;
        Ok(())
    }

    pub(crate) fn save_collection_draft(&self, draft: &CollectionDraft) -> Result<Vec<Collection>> {
        if !draft.matches_owner(self) {
            return Err("The selected profile changed. Open the collection again.".into());
        }
        let mut edited = draft
            .working
            .iter()
            .find(|c| c.id == draft.root_id)
            .cloned()
            .ok_or("The edited collection is unavailable.")?;
        edited.title = clean_title(&edited.title).map_err(super::super::err)?;
        let touched = collections_from_editor(vec![edited]);
        self.db
            .update_collections(self.profile, |stored| {
                if stored != &draft.baseline {
                    return Err(invalid(
                        "Collections changed while this draft was open. Reopen to edit the latest copy.",
                    ));
                }
                let slot = stored
                    .iter()
                    .position(|row| row.get("id").and_then(Value::as_str) == Some(draft.root_id()));
                let original = Value::Array(slot.map(|i| vec![stored[i].clone()]).unwrap_or_default());
                let mut merged = merge_collections_json(&original, &touched);
                restore_original_sources(&original, &mut merged, &touched);
                let edited = merged
                    .as_array_mut()
                    .ok_or_else(|| invalid("Invalid collection draft."))?;
                if edited.len() != 1 {
                    return Err(invalid("Invalid collection draft."));
                }
                let mut edited = edited.pop().unwrap();
                if let Some(raw) = slot.map(|i| &stored[i]) {
                    let old: Collection = serde_json::from_value(raw.clone())
                        .map_err(|_| invalid("Invalid saved collection."))?;
                    let before = serde_json::to_value(&collections_for_editor(vec![old])[0])
                        .map_err(|_| invalid("Invalid saved collection."))?;
                    let after = serde_json::to_value(&touched[0])
                        .map_err(|_| invalid("Invalid collection draft."))?;
                    preserve_unchanged_fields(&before, &after, raw, &mut edited);
                }
                if let Some(i) = slot {
                    stored[i] = edited;
                } else {
                    stored.push(edited);
                }
                serde_json::from_value::<Vec<Collection>>(Value::Array(stored.clone()))
                    .map(deduplicated_by_id)
                    .map_err(|_| invalid("Could not save an invalid collection list."))
            })
            .map_err(|e| match e {
                StorageError::Serde(message) => message,
                _ => "The collection could not be saved for this profile.".into(),
            })
    }

    pub(crate) fn edit_collections(&self, change: CollectionChange) -> Result<Vec<Collection>> {
        self.validate_collection_change(&change)?;
        self.db
            .update_collections(self.profile, |stored| {
                let raw = Value::Array(stored.clone());
                let collections = serde_json::from_value::<Vec<Collection>>(raw.clone()).map_err(|_| {
                    invalid("The current collection data could not be read; nothing was changed.")
                })?;
                let mut list = collections_for_editor(deduplicated_by_id(collections));
                apply(&mut list, change)?;
                let list = collections_from_editor(list);
                let mut merged = merge_collections_json(&raw, &list);
                restore_original_sources(&raw, &mut merged, &list);
                *stored = merged.as_array_mut().map(std::mem::take).unwrap_or_default();
                Ok(list)
            })
            .map_err(|e| match e {
                StorageError::Serde(message) => message,
                _ => "The collection could not be saved for this profile.".into(),
            })
    }
}

/// Keep the original JSON representation for every field the editor did not change.
fn preserve_unchanged_fields(before: &Value, after: &Value, raw: &Value, merged: &mut Value) {
    let (Some(b), Some(a), Some(r), Some(m)) = (
        before.as_object(),
        after.as_object(),
        raw.as_object(),
        merged.as_object_mut(),
    ) else {
        return;
    };
    for key in b
        .keys()
        .chain(a.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        if b.get(key) == a.get(key) {
            if let Some(original) = r.get(key) {
                m.insert(key.clone(), original.clone());
            } else {
                m.remove(key);
            }
        } else if key == "folders"
            && let (Some(before), Some(after), Some(raw), Some(merged)) = (
                b.get(key).and_then(Value::as_array),
                a.get(key).and_then(Value::as_array),
                r.get(key).and_then(Value::as_array),
                m.get_mut(key).and_then(Value::as_array_mut),
            )
        {
            for (dst, next) in merged.iter_mut().zip(after) {
                let id = next.get("id").and_then(Value::as_str);
                let find = |row: &&Value| row.get("id").and_then(Value::as_str) == id;
                if let (Some(before), Some(raw)) = (before.iter().find(find), raw.iter().find(find)) {
                    preserve_unchanged_fields(before, next, raw, dst);
                }
            }
        }
    }
}

fn clean_title(raw: &str) -> std::result::Result<String, StorageError> {
    let s = raw.trim();
    if s.is_empty() || s.chars().count() > 100 || s.chars().any(char::is_control) {
        return Err(invalid("Enter a name between 1 and 100 characters."));
    }
    Ok(s.into())
}
fn clean_art(raw: Option<String>) -> std::result::Result<Option<String>, StorageError> {
    let Some(s) = raw.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let u = url::Url::parse(&s).map_err(|_| invalid("Use an http:// or https:// image address."))?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || nuvio_core::media_source::url_carries_credential(&s)
    {
        return Err(invalid("Use an ordinary image address without credentials."));
    }
    Ok(Some(s))
}
fn collection<'a>(
    list: &'a mut [Collection],
    id: &str,
) -> std::result::Result<&'a mut Collection, StorageError> {
    list.iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(|| invalid("This collection no longer exists."))
}
fn folder<'a>(
    list: &'a mut [Collection],
    c: &str,
    f: &str,
) -> std::result::Result<&'a mut CollectionFolder, StorageError> {
    collection(list, c)?
        .folders
        .iter_mut()
        .find(|x| x.id == f)
        .ok_or_else(|| invalid("This folder no longer exists."))
}
fn shift<T>(list: &mut [T], index: usize, up: bool) {
    let next = if up { index.checked_sub(1) } else { Some(index + 1) };
    if let Some(i) = next.filter(|i| *i < list.len()) {
        list.swap(index, i)
    }
}
fn apply(list: &mut Vec<Collection>, change: CollectionChange) -> std::result::Result<(), StorageError> {
    use CollectionChange::*;
    match change {
        NewFolder(c, title) => {
            let item = serde_json::from_value(
                json!({"id":uuid::Uuid::new_v4().to_string(),"title":clean_title(&title)?}),
            )
            .map_err(|_| invalid("Cannot create this folder."))?;
            collection(list, &c)?.folders.push(item)
        }
        RenameCollection(id, title) => collection(list, &id)?.title = clean_title(&title)?,
        RenameFolder(c, f, title) => folder(list, &c, &f)?.title = clean_title(&title)?,
        Cover(c, f, url) => {
            let url = clean_art(url)?;
            let target = folder(list, &c, &f)?;
            if url.is_some() {
                target.cover_emoji = None;
            }
            target.cover_image_url = url;
        }
        ClearCover(c, f) => {
            let target = folder(list, &c, &f)?;
            target.cover_image_url = None;
            target.cover_emoji = None;
        }
        Backdrop(id, url) => collection(list, &id)?.backdrop_image_url = clean_art(url)?,
        Emoji(c, f, emoji) => {
            let emoji = emoji.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
            if emoji
                .as_ref()
                .is_some_and(|s| s.chars().count() > 12 || s.chars().any(char::is_control))
            {
                return Err(invalid("Enter a short emoji or leave it blank."));
            }
            let target = folder(list, &c, &f)?;
            if emoji.is_some() {
                target.cover_image_url = None;
            }
            target.cover_emoji = emoji;
        }
        Shape(c, f, shape) => folder(list, &c, &f)?.tile_shape = shape,
        HideTitle(c, f, hidden) => folder(list, &c, &f)?.hide_title = hidden,
        ViewMode(id, mode) => {
            if !matches!(mode.as_str(), "TABBED_GRID" | "ROWS") {
                return Err(invalid("Unsupported collection view mode."));
            }
            collection(list, &id)?.view_mode = mode;
        }
        ShowAll(id, enabled) => collection(list, &id)?.show_all_tab = enabled,
        Pin(id, pin) => collection(list, &id)?.pin_to_top = pin,
        MoveCollection(id, up) => {
            let i = list
                .iter()
                .position(|c| c.id == id)
                .ok_or_else(|| invalid("This collection no longer exists."))?;
            shift(list, i, up)
        }
        MoveFolder(c, f, up) => {
            let folders = &mut collection(list, &c)?.folders;
            let i = folders
                .iter()
                .position(|folder| folder.id == f)
                .ok_or_else(|| invalid("This folder no longer exists."))?;
            shift(folders, i, up)
        }
        DeleteCollection(id) => list.retain(|c| c.id != id),
        DeleteFolder(c, f) => collection(list, &c)?.folders.retain(|x| x.id != f),
        AddSource(c, f, choice, genre) => {
            let dst = folder(list, &c, &f)?;
            let source: CollectionSource = serde_json::from_value(json!({
                "provider":"addon","addonId":choice.addon_id,"catalogId":choice.catalog_id,
                "type":choice.kind,"genre":genre
            }))
            .map_err(|_| invalid("Cannot add this catalog."))?;
            if dst
                .sources
                .iter()
                .any(|s| s.addon_catalog_source() == source.addon_catalog_source())
            {
                return Err(invalid("This catalog and genre are already in the folder."));
            }
            dst.sources.push(source);
        }
        RemoveSource(c, f, index, expected) => {
            let dst = folder(list, &c, &f)?;
            if dst.sources.get(index) != Some(expected.as_ref()) {
                return Err(invalid("The folder changed. Open the source list again."));
            }
            if dst.sources.iter().filter(|s| *s == expected.as_ref()).count() > 1 {
                return Err(invalid(
                    "This source is indistinguishable from another saved source; use the original editor to remove it.",
                ));
            }
            dst.sources.remove(index);
        }
    }
    Ok(())
}

fn by_id<'a>(items: &'a Value, id: &str) -> Option<&'a Value> {
    items
        .as_array()?
        .iter()
        .rev()
        .find(|v| v.get("id").and_then(Value::as_str) == Some(id))
}

/// The shared encoder preserves known source keys. Preserve an exact raw source value when its
/// typed value did not change, even if a future provider has no known identity key or two genres
/// share the same catalog key. Consume matches once so distinct opaque source IDs are not collapsed.
fn keep_sources<T: PartialEq>(
    old: &Value,
    target: &mut Value,
    current: &[T],
    parse: impl Fn(Value) -> Option<T>,
) {
    let (Some(a), Some(b)) = (old.as_array(), target.as_array_mut()) else {
        return;
    };
    let mut unmatched = a
        .iter()
        .filter_map(|raw| {
            let value = parse(raw.clone())?;
            Some((raw, value))
        })
        .collect::<Vec<_>>();
    for (out, value) in b.iter_mut().zip(current) {
        if let Some(i) = unmatched.iter().position(|(_, old)| old == value) {
            *out = unmatched.remove(i).0.clone();
        }
    }
}
fn restore_original_sources(old: &Value, new: &mut Value, collections: &[Collection]) {
    let Some(rows) = new.as_array_mut() else { return };
    for (row, c) in rows.iter_mut().zip(collections) {
        let Some(old) = by_id(old, &c.id).and_then(|r| r.get("folders")) else {
            continue;
        };
        let Some(folders) = row.get_mut("folders").and_then(Value::as_array_mut) else {
            continue;
        };
        for (f, item) in folders.iter_mut().zip(&c.folders) {
            let Some(prev) = by_id(old, &item.id) else {
                continue;
            };
            if let (Some(src), Some(out)) = (prev.get("sources"), f.get_mut("sources")) {
                keep_sources::<CollectionSource>(src, out, &item.resolved_sources(), |raw| {
                    serde_json::from_value(raw).ok()
                });
            }
            if let (Some(src), Some(out)) = (prev.get("catalogSources"), f.get_mut("catalogSources")) {
                keep_sources::<CollectionCatalogSource>(src, out, &item.resolved_catalog_sources(), |raw| {
                    serde_json::from_value(raw).ok()
                });
            }
        }
    }
}

#[cfg(test)]
#[test]
fn collection_draft_compare_save_is_scoped_and_preserves_opaque_and_untouched_data() {
    let db = std::sync::Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
    let owner = Data::new(db.clone(), 1, 1).unwrap();
    let sibling_profile = Data::new(db.clone(), 2, 1).unwrap();
    let wrong_db = Data::new(
        std::sync::Arc::new(nuvio_storage::Database::open_in_memory().unwrap()),
        1,
        1,
    )
    .unwrap();
    let key = nuvio_storage::profile_setting_key(super::COLLECTIONS_KEY, 1);
    let initial = json!([
        {"id":"c","title":"Old","future":{"keep":true},"folders":[
            {"id":"f","title":"Before","x-future":"opaque"}]},
        {"id":"other","title":"untouched","opaque":[3,4],"folders":[]}
    ]);
    db.set_setting(&key, &initial.to_string()).unwrap();
    let mut draft = owner.begin_collection_draft(Some("c")).unwrap();
    owner
        .change_collection_draft(
            &mut draft,
            CollectionChange::RenameCollection("c".into(), "Edited".into()),
        )
        .unwrap();
    owner
        .change_collection_draft(
            &mut draft,
            CollectionChange::RenameFolder("c".into(), "f".into(), "After".into()),
        )
        .unwrap();
    owner
        .change_collection_draft(&mut draft, CollectionChange::ViewMode("c".into(), "ROWS".into()))
        .unwrap();
    owner
        .change_collection_draft(&mut draft, CollectionChange::ShowAll("c".into(), false))
        .unwrap();
    assert!(
        owner
            .change_collection_draft(&mut draft, CollectionChange::ViewMode("c".into(), "fake".into()))
            .is_err()
    );
    assert!(
        owner
            .change_collection_draft(
                &mut draft,
                CollectionChange::RenameCollection("other".into(), "wrong".into())
            )
            .is_err()
    );
    assert!(sibling_profile.save_collection_draft(&draft).is_err());
    assert!(wrong_db.save_collection_draft(&draft).is_err());
    assert_eq!(
        db.get_setting(&key).unwrap().as_deref(),
        Some(initial.to_string().as_str())
    );
    assert!(sibling_profile.collections().unwrap().is_empty());
    let saved = owner.save_collection_draft(&draft).unwrap();
    assert_eq!(saved[0].title, "Edited");
    assert_eq!(saved[0].folders[0].title, "After");
    assert_eq!(saved[0].view_mode, "ROWS");
    assert!(!saved[0].show_all_tab);
    let raw: Value = serde_json::from_str(&db.get_setting(&key).unwrap().unwrap()).unwrap();
    assert_eq!(raw[1], initial[1]);
    assert_eq!(raw[0]["future"], initial[0]["future"]);
    assert_eq!(raw[0]["folders"][0]["x-future"], "opaque");
    assert!(
        raw[0].get("pinToTop").is_none(),
        "untouched absent field stays absent"
    );
    // A concurrent storage mutation must not be overwritten even from the same active profile.
    owner
        .edit_collections(CollectionChange::RenameCollection(
            "c".into(),
            "Concurrent".into(),
        ))
        .unwrap();
    assert!(owner.save_collection_draft(&draft).is_err());
    assert_eq!(owner.collections().unwrap()[0].title, "Concurrent");
    let account = Data::new(std::sync::Arc::new(db.session_handle()), 1, 1).unwrap();
    let mut stale_account = account.begin_collection_draft(Some("c")).unwrap();
    account
        .change_collection_draft(
            &mut stale_account,
            CollectionChange::RenameCollection("c".into(), "Old scope".into()),
        )
        .unwrap();
    db.replace_session("another-fixture-owner", true).unwrap();
    assert!(account.save_collection_draft(&stale_account).is_err());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reorder_and_edit_keep_opaque_provider_fields_and_profile_scope() {
        let db = std::sync::Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let d = Data::new(db.clone(), 2, 1).unwrap();
        let k = nuvio_storage::profile_setting_key("collections_json", 2);
        let raw = json!([
            {"id":"a","title":"A","folders":[{"id":"f","title":"Folder","futureFolderField":true,"sources":[
                {"provider":"future","customId":"private-id-1","unknown":{"preserve":true}},
                {"provider":"future","customId":"private-id-2"}
            ]}],"futureCollectionField":{"key":9}},
            {"id":"b","title":"B","folders":[]}
        ]);
        db.set_setting(&k, &raw.to_string()).unwrap();
        d.edit_collections(CollectionChange::MoveCollection("b".into(), true))
            .unwrap();
        d.edit_collections(CollectionChange::RenameFolder(
            "a".into(),
            "f".into(),
            "New title".into(),
        ))
        .unwrap();
        let mut draft = d.begin_collection_draft(None).unwrap();
        let id = draft.root_id().to_owned();
        d.change_collection_draft(
            &mut draft,
            CollectionChange::RenameCollection(id, "Another".into()),
        )
        .unwrap();
        d.save_collection_draft(&draft).unwrap();
        let saved: Value = serde_json::from_str(&db.get_setting(&k).unwrap().unwrap()).unwrap();
        assert_eq!(saved[0]["id"], "b");
        assert_eq!(saved[1]["futureCollectionField"], raw[0]["futureCollectionField"]);
        assert_eq!(saved[1]["folders"][0]["futureFolderField"], true);
        assert_eq!(saved[1]["folders"][0]["sources"], raw[0]["folders"][0]["sources"]);
        assert_eq!(saved[1]["folders"][0]["title"], "New title");
        assert_eq!(saved[2]["title"], "Another");
        assert!(db.get_setting("collections_json").unwrap().is_none());
    }
    #[test]
    fn editor_cover_controls_are_exclusive_and_keep_validation_and_unknown_fields() {
        let db = std::sync::Arc::new(nuvio_storage::Database::open_in_memory().unwrap());
        let d = Data::new(db.clone(), 2, 1).unwrap();
        let k = nuvio_storage::profile_setting_key("collections_json", 2);
        let seed = json!([{"id":"c","title":"Collection","folders":[
            {"id":"f","title":"Folder","futureFolderField":{"sentinel":true}}
        ]}]);
        db.set_setting(&k, &seed.to_string()).unwrap();
        let (c, f) = ("c".to_owned(), "f".to_owned());
        d.edit_collections(CollectionChange::Emoji(
            c.clone(),
            f.clone(),
            Some("📁".to_owned()),
        ))
        .unwrap();
        assert!(
            d.edit_collections(CollectionChange::Cover(
                c.clone(),
                f.clone(),
                Some("file:///wrong".to_owned())
            ))
            .is_err()
        );
        assert_eq!(
            d.collections().unwrap()[0].folders[0].cover_emoji.as_deref(),
            Some("📁")
        );
        d.edit_collections(CollectionChange::Cover(
            c.clone(),
            f.clone(),
            Some("https://example.invalid/cover.png".to_owned()),
        ))
        .unwrap();
        let saved = d.collections().unwrap();
        assert_eq!(
            saved[0].folders[0].cover_image_url.as_deref(),
            Some("https://example.invalid/cover.png")
        );
        assert!(saved[0].folders[0].cover_emoji.is_none());
        d.edit_collections(CollectionChange::ClearCover(c, f)).unwrap();
        let raw: Value = serde_json::from_str(&db.get_setting(&k).unwrap().unwrap()).unwrap();
        assert_eq!(
            raw[0]["folders"][0]["futureFolderField"],
            seed[0]["folders"][0]["futureFolderField"]
        );
        assert!(d.collections().unwrap()[0].folders[0].cover_image_url.is_none());
        assert!(
            db.get_setting(&nuvio_storage::profile_setting_key("collections_json", 1))
                .unwrap()
                .is_none()
        );
    }
}
