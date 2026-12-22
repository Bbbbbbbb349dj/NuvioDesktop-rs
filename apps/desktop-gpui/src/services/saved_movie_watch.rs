//! New local-only Saved movie poster action. Add `mod saved_movie_watch;` in services.rs.
use super::{Data, Result, err, now};
use nuvio_core::library::{LibraryItem, is_server_item_id};
use nuvio_trackers::{WatchedItem, WatchedState};

/// Restrict this scope to ordinary local Saved title rows. A media-server or
/// explicitly associated tracking provider needs its own genuine source action.
pub(crate) fn is_local_saved_target(item: &LibraryItem) -> bool {
    !is_server_item_id(Some(&item.id))
        && item.tracking_provider_id.is_none()
        && item.tracking_provider_item_id.is_none()
        && item.tracking_source_url.is_none()
}

// serde_json::Value normally accepts duplicate object keys (last value wins).
// This bounded decoder instead detects them throughout the JSON tree. Keep the
// default serde_json nesting limit; callers enforce the real history size cap.
struct UniqueJson(serde_json::Value);
impl<'de> serde::Deserialize<'de> for UniqueJson {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::{Error, MapAccess, SeqAccess, Visitor};
        use serde_json::Value;
        struct UniqueVisitor;
        impl<'de> Visitor<'de> for UniqueVisitor {
            type Value = UniqueJson;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON with unique object keys")
            }
            fn visit_bool<E: Error>(self, v: bool) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(Value::Bool(v)))
            }
            fn visit_i64<E: Error>(self, v: i64) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(Value::from(v)))
            }
            fn visit_u64<E: Error>(self, v: u64) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(Value::from(v)))
            }
            // The actual watched schema uses integers, booleans and strings,
            // not floats. Refuse floating/exponent forms instead of allowing an
            // f64 rounding collision to appear like a lossless conversion.
            fn visit_f64<E: Error>(self, _: f64) -> std::result::Result<UniqueJson, E> {
                Err(E::custom("unsupported non-integer JSON number"))
            }
            fn visit_str<E: Error>(self, v: &str) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(Value::String(v.to_owned())))
            }
            fn visit_string<E: Error>(self, v: String) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(Value::String(v)))
            }
            fn visit_unit<E: Error>(self) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(Value::Null))
            }
            fn visit_none<E: Error>(self) -> std::result::Result<UniqueJson, E> {
                Ok(UniqueJson(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<UniqueJson, A::Error> {
                let mut values = Vec::new();
                while let Some(v) = a.next_element::<UniqueJson>()? {
                    values.push(v.0);
                }
                Ok(UniqueJson(Value::Array(values)))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<UniqueJson, A::Error> {
                let mut entries = serde_json::Map::new();
                while let Some((key, value)) = a.next_entry::<String, UniqueJson>()? {
                    if entries.insert(key, value.0).is_some() {
                        return Err(A::Error::custom("duplicate JSON key"));
                    }
                }
                Ok(UniqueJson(Value::Object(entries)))
            }
        }
        d.deserialize_any(UniqueVisitor)
    }
}

/// Accept canonical encoding directly, otherwise prove the input remains
/// structurally identical after decode/encode, rejecting duplicates at every
/// depth. Whitespace and object order alone are supported; unknown fields,
/// lost entries, malformed/oversize input or lossy schema normalization aren't.
pub(crate) fn checked_local_watched(raw: Option<&str>) -> Option<WatchedState> {
    match raw {
        None => Some(WatchedState::default()),
        Some(raw)
            if raw.len() <= 16 * 1024 * 1024 && raw.encode_utf16().count() <= 4 * 1024 * 1024 =>
        {
            let state = WatchedState::decode(Some(raw));
            let canonical = state.encode();
            if raw.trim().is_empty() || canonical.is_empty() {
                return None;
            }
            if raw.trim() == canonical {
                return Some(state);
            }
            let original: UniqueJson = serde_json::from_str(raw).ok()?;
            let roundtrip: UniqueJson = serde_json::from_str(&canonical).ok()?;
            (original.0 == roundtrip.0).then_some(state)
        }
        _ => None,
    }
}
impl Data {
    /// Local movie poster watch state only. The caller selected the action from
    /// a fresh menu: `shown` is what the label represented, `desired` is what
    /// was actually selected. Never invert a label that became stale. Preserve
    /// playback progress, history for other kinds/profiles, and saved membership.
    pub(crate) fn set_saved_movie_watched(
        &self,
        expected: &LibraryItem,
        sources: &[Option<String>; 2],
        shown: bool,
        desired: bool,
    ) -> Result<()> {
        if !is_local_saved_target(expected) || expected.kind != "movie" || shown == desired {
            return Err("This local movie action is no longer available.".into());
        }
        let item = WatchedItem {
            poster: expected.poster.clone(),
            release_info: expected.release_info.clone(),
            ..WatchedItem::new(&expected.id, &expected.kind, &expected.name, None, None)
        };
        let stamp = now();
        let changed = self
            .db
            .update_saved_watched_if_current(self.profile, expected, sources, |w| {
                let Some(mut state) = checked_local_watched(w) else {
                    return (None, false);
                };
                let actual = state.is_poster_watched(&expected.kind, &expected.id);
                if actual != shown {
                    return (None, false);
                }
                if desired {
                    state.mark(&[item], stamp);
                } else {
                    state.unmark(&[item]);
                }
                let encoded = state.encode();
                // A new mark must not push the persisted document beyond the
                // actual restore limit or produce a normalized/lossy record.
                if checked_local_watched(Some(&encoded)).is_none() {
                    return (None, false);
                }
                (Some(encoded), true)
            })
            .map_err(err)?;
        if changed != Some(true) {
            return Err("This Saved title or watched state changed. Reopen its options.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod json_tests {
    use super::*;
    #[test]
    fn unique_json_refuses_nested_duplicates_and_accepts_reordered_objects() {
        let parse = |raw| serde_json::from_str::<UniqueJson>(raw).ok().map(|j| j.0);
        assert_eq!(
            parse(r#"{"a":{"b":1,"c":[true,null]},"d":"ok"}"#),
            parse(r#"{ "d": "ok", "a": {"c": [true,null],"b": 1} }"#)
        );
        assert!(parse(r#"{"a":{"b":1,"b":1}}"#).is_none());
        assert!(parse(r#"{"a":[{"b":1,"b":2}]}"#).is_none());
        assert!(parse(r#"{"a":1,"\u0061":2}"#).is_none());
        assert!(parse(r#"{"a":[{"b":1}]} garbage"#).is_none());
        assert!(parse(r#"{"a":1.0}"#).is_none());
        assert!(parse(r#"{"a":1e3}"#).is_none());
    }
}
