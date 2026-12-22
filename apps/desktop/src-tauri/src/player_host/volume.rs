//! `DesktopPlayerVolumeStorage` and `NativePlayerController.rememberedVolumeLevel`: the player
//! volume is remembered for the next player (also across launches) in the global
//! `nuvio_player_runtime` store, key `volume_level`, written 250 ms after the last change.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// `DESKTOP_PLAYER_MAX_VOLUME_LEVEL`.
pub(super) const MAX_VOLUME_LEVEL: f64 = 2.0;
const STORE_FILE: &str = "nuvio_player_runtime.properties";
const VOLUME_LEVEL_KEY: &str = "volume_level";
/// `DesktopPlayerVolumeStorage.PersistDelayMs`.
const PERSIST_DELAY: Duration = Duration::from_millis(250);

/// `coerceDesktopPlayerVolumeLevel`.
pub(super) fn coerce_volume_level(level: f64) -> f64 {
    if level.is_finite() {
        level.clamp(0.0, MAX_VOLUME_LEVEL)
    } else {
        1.0
    }
}

/// The remembered level and its debounced writer.
#[derive(Default)]
pub(super) struct RememberedVolume {
    level: Mutex<Option<f64>>,
    generation: Arc<AtomicU64>,
}

impl RememberedVolume {
    /// `rememberedVolumeLevel = DesktopPlayerVolumeStorage.loadVolumeLevel() ?: 1f`.
    pub(super) fn level(&self, data_dir: Option<&Path>) -> f64 {
        let mut level = self.level.lock().unwrap_or_else(|e| e.into_inner());
        *level.get_or_insert_with(|| {
            data_dir
                .and_then(|dir| load_volume_level(&dir.join(STORE_FILE)))
                .map_or(1.0, coerce_volume_level)
        })
    }

    /// `setFallbackVolume`: remembers the level and saves it after `PERSIST_DELAY`.
    pub(super) fn remember(&self, data_dir: Option<PathBuf>, level: f64) {
        let level = coerce_volume_level(level);
        *self.level.lock().unwrap_or_else(|e| e.into_inner()) = Some(level);
        let Some(dir) = data_dir else { return };
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let latest = Arc::clone(&self.generation);
        std::thread::spawn(move || {
            std::thread::sleep(PERSIST_DELAY);
            if latest.load(Ordering::SeqCst) == generation
                && let Err(error) = save_volume_level(&dir.join(STORE_FILE), level)
            {
                log::warn!("player volume not saved: {error}");
            }
        });
    }
}

fn load_volume_level(path: &Path) -> Option<f64> {
    let content = std::fs::read_to_string(path).ok()?;
    content.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == VOLUME_LEVEL_KEY)
            .then(|| value.trim().parse::<f64>().ok())
            .flatten()
    })
}

fn save_volume_level(path: &Path, level: f64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines = existing
        .lines()
        .filter(|line| !line.starts_with(&format!("{VOLUME_LEVEL_KEY}=")))
        .map(str::to_string)
        .collect::<Vec<_>>();
    lines.push(format!("{VOLUME_LEVEL_KEY}={level}"));
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, format!("{}\n", lines.join("\n")))?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_is_remembered_saved_and_reloaded() {
        let dir = std::env::temp_dir().join(format!("nuvio-rs-volume-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = RememberedVolume::default();
        assert_eq!(first.level(Some(&dir)), 1.0, "no stored level opens at 100 %");
        first.remember(Some(dir.clone()), 0.35);
        assert_eq!(
            first.level(Some(&dir)),
            0.35,
            "the next player in the same run reuses it"
        );
        first.remember(Some(dir.clone()), 3.0);
        assert_eq!(
            first.level(Some(&dir)),
            MAX_VOLUME_LEVEL,
            "levels are coerced to 0..2"
        );
        std::thread::sleep(PERSIST_DELAY * 4);
        let relaunch = RememberedVolume::default();
        assert_eq!(
            relaunch.level(Some(&dir)),
            MAX_VOLUME_LEVEL,
            "only the last change is written"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
