//! Only typed presentation fields are writable here. Keep unrecognized shared fallback settings
//! intact and use the database's scoped transaction so independent preference edits commute.
use super::*;
use nuvio_core::poster::PosterCardStyle;
#[derive(Clone, Copy)]
pub(crate) enum Edit {
    Hover(bool),
    Delay(i32),
    Width(i32),
    Landscape(bool),
    LandscapeLogo(bool),
    LibraryBadge(bool),
    Labels(bool),
    Radius(i32),
    HeroLink(bool),
    HomeBackground(nuvio_core::meta_screen::MetaScreenBackgroundMode),
}
impl Data {
    pub(crate) fn edit_poster(&self, edit: Edit) -> Result<PosterCardStyle> {
        let (key, value) = match edit {
            Edit::Hover(enabled) => ("hoverPreviewEnabled", serde_json::Value::from(enabled)),
            Edit::Delay(ms) if (500..=5000).contains(&ms) && ms % 500 == 0 => {
                ("hoverPreviewOpenDelayMillis", ms.into())
            }
            Edit::Width(dp) if [104, 112, 120, 126, 134, 140].contains(&dp) => ("widthDp", dp.into()),
            Edit::Landscape(enabled) => ("catalogLandscapeModeEnabled", enabled.into()),
            Edit::LandscapeLogo(enabled) => ("alwaysShowLandscapeClearlogo", enabled.into()),
            Edit::LibraryBadge(enabled) => ("showLibraryBadge", enabled.into()),
            Edit::Labels(visible) => ("hideLabelsEnabled", (!visible).into()),
            Edit::Radius(r) if (0..=32).contains(&r) => ("cornerRadiusDp", r.into()),
            Edit::HeroLink(enabled) => ("homeHeroTrailerEnabled", enabled.into()),
            Edit::HomeBackground(mode) => (
                "homeBackgroundMode",
                match mode {
                    nuvio_core::meta_screen::MetaScreenBackgroundMode::Normal => "Normal",
                    nuvio_core::meta_screen::MetaScreenBackgroundMode::Cinematic => "Cinematic",
                    nuvio_core::meta_screen::MetaScreenBackgroundMode::DominantColor => "DominantColor",
                }
                .into(),
            ),
            _ => return Err("Unsupported poster style value.".into()),
        };
        self.db
            .update_poster_style(self.profile, move |map| {
                if let Edit::Width(dp) = edit {
                    map.insert("heightDp".into(), (dp * 3 / 2).into());
                }
                map.insert(key.into(), value);
                let stored =
                    serde_json::to_value(map).map_err(|e| nuvio_storage::StorageError::Io(e.to_string()))?;
                serde_json::from_value::<PosterCardStyle>(stored)
                    .map(PosterCardStyle::normalized)
                    .map_err(|_| nuvio_storage::StorageError::Io("Invalid poster preferences".into()))
            })
            .map_err(err)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changes_preserve_unrecognized_and_concurrent_profile_fields() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let main = Data::new(db.clone(), 1, 1).unwrap();
        let other = Data::new(db.clone(), 2, 1).unwrap();
        let key = nuvio_storage::profile_setting_key("poster_card_style", 1);
        db.set_setting(&key, r#"{"unknownFutureFlag":42}"#).unwrap();
        std::thread::scope(|s| {
            s.spawn(|| main.edit_poster(Edit::Hover(false)).unwrap());
            s.spawn(|| main.edit_poster(Edit::Delay(1000)).unwrap());
        });
        assert!(main.edit_poster(Edit::Delay(17)).is_err());
        assert!(main.edit_poster(Edit::Width(4096)).is_err());
        assert_eq!(main.edit_poster(Edit::Width(140)).unwrap().height_dp, 210);
        assert!(
            main.edit_poster(Edit::Landscape(true))
                .unwrap()
                .catalog_landscape_mode_enabled
        );
        assert_eq!(other.poster.width_dp, 126);
        let mode = main
            .edit_poster(Edit::HomeBackground(
                nuvio_core::meta_screen::MetaScreenBackgroundMode::DominantColor,
            ))
            .unwrap();
        assert_eq!(mode.home_background_mode, "DominantColor");
        assert_eq!(
            Data::new(db.clone(), 1, 1).unwrap().poster.home_background_mode,
            "DominantColor"
        );
        assert_eq!(
            Data::new(db.clone(), 2, 1).unwrap().poster.home_background_mode,
            "Normal"
        );
        assert!(
            main.edit_poster(Edit::LandscapeLogo(true))
                .unwrap()
                .always_show_landscape_clearlogo
        );
        assert!(
            !main
                .edit_poster(Edit::LibraryBadge(false))
                .unwrap()
                .show_library_badge
        );
        let reopened = Data::new(db.clone(), 1, 1).unwrap();
        assert_eq!(reopened.poster.home_background_mode, "DominantColor");
        assert!(reopened.poster.always_show_landscape_clearlogo);
        assert!(!reopened.poster.show_library_badge);
        assert!(!other.poster.always_show_landscape_clearlogo);
        assert!(other.poster.show_library_badge);
        let updated = main.edit_poster(Edit::HeroLink(true)).unwrap();
        assert!(!updated.hover_preview_enabled);
        assert_eq!(updated.hover_preview_open_delay_millis, 1000);
        assert!(updated.home_hero_trailer_enabled);
        assert!(other.poster.hover_preview_enabled);
        assert_eq!(other.poster.hover_preview_open_delay_millis, 2000);
        let val: serde_json::Value = serde_json::from_str(&db.get_setting(&key).unwrap().unwrap()).unwrap();
        assert_eq!(val["unknownFutureFlag"], 42);
    }
}
