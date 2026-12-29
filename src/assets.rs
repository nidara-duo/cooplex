//! Discovery and inventory of WinPlex game files and external media assets.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Sound effect filenames supported as custom overrides in `Wav/`.
pub const EXPECTED_WAV_SOUNDS: &[&str] = &[
    "scenemov.wav",
    "Explos.wav",
    "kan.wav",
    "brink.wav",
    "dik.wav",
    "bag.wav",
    "fiit.wav",
    "priz.wav",
    "mnamna.wav",
    "truba.wav",
    "push.wav",
    "aa.wav",
    "green.wav",
    "dead.wav",
    "finish1.wav",
    "finish2.wav",
    "finish3.wav",
];

/// Paths discovered inside a game asset directory.
#[derive(Debug, Clone)]
pub struct GameAssets {
    pub root: PathBuf,
    pub playlist: Option<PathBuf>,
    pub level_packs: Vec<PathBuf>,
    pub media_files: Vec<PathBuf>,
    pub wav_files: Vec<PathBuf>,
}

/// Summary metadata for reporting discovered assets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInventory {
    pub root: PathBuf,
    pub playlist_entries: Vec<String>,
    pub level_pack_names: Vec<String>,
    pub media_file_names: Vec<String>,
    pub wav_file_names: Vec<String>,
    pub missing_custom_wavs: Vec<&'static str>,
}

impl GameAssets {
    /// Scans a game data directory (such as `assets/` or `ethalon/`) for levels and audio.
    pub fn discover(root: impl AsRef<Path>) -> io::Result<Self> {
        let root = root.as_ref().to_path_buf();
        if !root.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("game directory not found: {}", root.display()),
            ));
        }

        let playlist = existing_file(root.join("WinPlex.m3u"));

        let level_packs = collect_files(&root.join("Levels"), Some("levels."))?;
        let media_files = collect_files(&root.join("media"), None)?;
        let wav_files = collect_files(&root.join("Wav"), None)?;

        Ok(Self {
            root,
            playlist,
            level_packs,
            media_files,
            wav_files,
        })
    }

    /// Builds a structured summary of discovered files and playlist entries.
    pub fn inventory(&self) -> io::Result<AssetInventory> {
        let playlist_entries = match &self.playlist {
            Some(path) => fs::read_to_string(path)?
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(ToOwned::to_owned)
                .collect(),
            None => Vec::new(),
        };

        let wav_file_names = file_names(&self.wav_files);
        let missing_custom_wavs = EXPECTED_WAV_SOUNDS
            .iter()
            .copied()
            .filter(|expected| {
                !wav_file_names
                    .iter()
                    .any(|present| present.eq_ignore_ascii_case(expected))
            })
            .collect();

        Ok(AssetInventory {
            root: self.root.clone(),
            playlist_entries,
            level_pack_names: file_names(&self.level_packs),
            media_file_names: file_names(&self.media_files),
            wav_file_names,
            missing_custom_wavs,
        })
    }
}

fn existing_file(path: PathBuf) -> Option<PathBuf> {
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

fn collect_files(dir: &Path, name_prefix: Option<&str>) -> io::Result<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }

    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        if let Some(prefix) = name_prefix {
            let matches = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.to_ascii_lowercase().starts_with(prefix));
            if !matches {
                continue;
            }
        }
        files.push(path);
    }
    files.sort();
    Ok(files)
}

fn file_names(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(ToOwned::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_workspace_assets_if_present() {
        let app_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ethalon");
        if !app_dir.exists() {
            return;
        }

        let assets = GameAssets::discover(&app_dir).expect("discover game assets");
        let inv = assets.inventory().expect("build inventory");
        assert_eq!(inv.level_pack_names.len(), 22);
        assert_eq!(inv.playlist_entries, vec!["MEDIA\\china.mid", "MEDIA\\irish.mid"]);
        assert_eq!(inv.missing_custom_wavs.len(), EXPECTED_WAV_SOUNDS.len());
    }
}
