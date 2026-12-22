use super::{edit, fonts, native};
use nuvio_core::subtitle_style::SubtitleStyleState;

#[test]
fn colors_keep_alpha_and_shadow_protects_glyphs() {
    let mut style = SubtitleStyleState::default();
    edit(&mut style, "subtitleTextOpacity", 50, false);
    edit(&mut style, "subtitleTextColor", 1, false);
    edit(&mut style, "subtitleShadowToggle", 0, false);
    let (native_style, appearance) = native(&style);
    assert_eq!(native_style.text_color, "#80FFD700");
    assert_eq!(appearance.shadow_color, "#5A000000");
    assert_eq!(appearance.shadow_blur, 2.0);
    edit(&mut style, "subtitleOutlineToggle", 0, false);
    let (native_style, appearance) = native(&style);
    assert_eq!(native_style.outline_size, 1.0);
    assert_eq!(native_style.outline_color, "#00000000");
    assert_eq!(appearance.shadow_color, "#BF000000");
    edit(&mut style, "subtitleBackgroundOpacity", 20, false);
    assert_eq!(native(&style).1.shadow_blur, 0.0);
}

#[test]
fn separate_styles_edit_and_reset_independently() {
    let mut styles = [SubtitleStyleState::default(), SubtitleStyleState::default()];
    assert!(!edit(&mut styles[0], "subtitleCustomStyleToggle", 0, false));
    edit(&mut styles[1], "subtitleCustomStyleToggle", 0, true);
    edit(&mut styles[1], "subtitleFontSizeDelta", 50, true);
    edit(&mut styles[0], "subtitleBottomOffsetDelta", 61, false);
    assert_eq!(native(&styles[1]).0.font_size, 120.0);
    assert!(!native(&styles[1]).0.use_libass);
    // The ASS style is stored as `subtitle_ass_style` and comes back unchanged.
    let restored = SubtitleStyleState::decode_ass(Some(&styles[1].encode_ass()));
    assert_eq!(restored, styles[1]);
    edit(&mut styles[1], "subtitleStyleReset", 0, true);
    assert_eq!(styles[1], SubtitleStyleState::default());
    assert_eq!(native(&styles[0]).0.sub_pos, 60);
}

/// `toMpvSubtitleShadow`: the outline width is `outlineWidth` (PLH-05), and an offset loaded
/// outside 0..200 still gives a `sub-pos` within 0..150 (`toMpvSubtitlePosition`).
#[test]
fn outline_width_and_position_follow_the_shared_style() {
    let style = SubtitleStyleState {
        outline_width: 4,
        bottom_offset: 400,
        ..SubtitleStyleState::default()
    };
    let (native_style, _) = native(&style);
    assert_eq!(native_style.outline_size, 4.0);
    assert_eq!(native_style.sub_pos, 0);
    let hidden = SubtitleStyleState {
        outline_enabled: false,
        ..style
    };
    assert_eq!(native(&hidden).0.outline_size, 0.0);
    let controls = SubtitleStyleState::default().controls_json();
    assert_eq!(controls.as_object().unwrap().len(), 11);
    assert_eq!(controls["fontId"], "default");
    assert!(controls.get("outlineWidth").is_none());
}

#[test]
fn malformed_fonts_and_unsafe_manifest_ids_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("fonts.json");
    std::fs::write(&path, br#"[{"id":"../outside","name":"Invalid"}]"#).unwrap();
    assert!(fonts::installed(root.path()).unwrap().is_empty());
    assert!(fonts::import(root.path(), &path).is_err());
    assert!(fonts::family(b"OTTOinvalid").is_err());
}

#[cfg(windows)]
#[test]
fn import_deduplicates_and_removes_a_system_font_copy() {
    let source = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts/arial.ttf");
    if !source.is_file() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let id = fonts::import(root.path(), &source).unwrap();
    assert_eq!(fonts::font_id(&std::fs::read(&source).unwrap()), id);
    assert_eq!(fonts::import(root.path(), &source).unwrap(), id);
    assert_eq!(fonts::installed(root.path()).unwrap().len(), 1);
    fonts::remove(root.path(), &id).unwrap();
    assert!(!root.path().join(id).exists());
    assert!(fonts::installed(root.path()).unwrap().is_empty());
}

/// `SubtitleFontImportTest.idMatchesTheTvApp`.
#[test]
fn font_id_matches_the_tv_app() {
    assert_eq!(
        fonts::font_id(b"abc"),
        "custom-ba7816bf-8f01-8fea-8141-40de5dae2223"
    );
}

/// `SubtitleFontImportTest.legacyRandomIdMovesToContentId`.
#[test]
fn a_legacy_random_id_moves_to_the_content_id() {
    let root = tempfile::tempdir().unwrap();
    let legacy = "custom-0b7c2f1e-5a3d-4c6b-9e8f-1a2b3c4d5e6f";
    std::fs::write(root.path().join(legacy), b"font bytes").unwrap();
    std::fs::write(
        root.path().join("fonts.json"),
        format!(r#"[{{"id":"{legacy}","name":"Old"}}]"#),
    )
    .unwrap();
    let id = fonts::font_id(b"font bytes");
    assert_eq!(
        fonts::installed(root.path()).unwrap(),
        [fonts::Font {
            id: id.clone(),
            name: "Old".into(),
            legacy_ids: vec![legacy.into()],
        }]
    );
    assert!(!root.path().join(legacy).exists());
    assert_eq!(std::fs::read(root.path().join(&id)).unwrap(), b"font bytes");
    assert_eq!(fonts::current_id(root.path(), legacy), id);
    assert_eq!(fonts::current_id(root.path(), "serif"), "serif");
    // The manifest keeps the old id for the next device start.
    assert!(
        std::fs::read_to_string(root.path().join("fonts.json"))
            .unwrap()
            .contains(r#""legacyIds":["custom-0b7c2f1e-5a3d-4c6b-9e8f-1a2b3c4d5e6f"]"#)
    );
    fonts::remove(root.path(), &id).unwrap();
    assert!(fonts::installed(root.path()).unwrap().is_empty());
}

/// `PlayerTrackPreferenceStorage.desktop.kt:72-82`: `subtitle_delay_ms|<videoId>`, clamped to
/// +/-60 s; blank video ids are not stored.
#[test]
fn subtitle_delay_is_stored_per_video_and_clamped() {
    use super::{saved_subtitle_delay, subtitle_delay_key};
    assert_eq!(
        subtitle_delay_key(" tt123:1:2 ").as_deref(),
        Some("subtitle_delay_ms|tt123:1:2")
    );
    assert_eq!(subtitle_delay_key("  "), None);
    assert_eq!(saved_subtitle_delay("-1500"), Some(-1_500));
    assert_eq!(saved_subtitle_delay("90000"), Some(60_000));
    assert_eq!(saved_subtitle_delay("x"), None);
}
