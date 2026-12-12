//! @locus component: locus.learning

use super::placement::without_current_dir;
use crate::config::ProjectConfig;
use crate::scanner::collect_source_files;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

/// The file revisions and effective settings covered by an accepted work unit.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceState {
    settings: String,
    /// The settings without `[skills]`; absent from checkpoints saved before it was recorded.
    #[serde(default)]
    implementation_settings: Option<String>,
    files: BTreeMap<PathBuf, String>,
}

impl WorkspaceState {
    /// Read the current source, contract, skills, and declared evidence scope.
    ///
    /// # Errors
    /// Returns an error if the configuration or a selected file cannot be read.
    pub fn capture(root: &Path, config: &ProjectConfig) -> Result<Self> {
        let root = root.canonicalize()?;
        let mut unskilled = config.clone();
        unskilled.skills = None;
        let mut state = Self {
            settings: fingerprint(serde_json::to_vec(config)?.as_slice())?,
            implementation_settings: Some(fingerprint(serde_json::to_vec(&unskilled)?.as_slice())?),
            files: BTreeMap::new(),
        };
        for (_, file) in collect_source_files(&root, config)?.files {
            state.visit(&root, &file)?;
        }
        for path in Self::declared(config) {
            state.visit(&root, &root.join(path))?;
        }
        Ok(state)
    }

    /// The paths a checkpoint covers besides the scanned sources.
    fn declared(config: &ProjectConfig) -> impl Iterator<Item = PathBuf> {
        let map = config
            .contract
            .iter()
            .map(|contract| PathBuf::from(&contract.map));
        let skills = config.skills.clone().unwrap_or_default();
        let track = config.learning.iter().flat_map(|learning| &learning.track);
        map.chain(skills.roots)
            .chain(skills.evidence.into_values().flatten())
            .chain(["results", "evidence"].map(PathBuf::from))
            .chain(track.cloned())
    }

    /// Whether writing the project-relative `file` would change this state.
    pub(super) fn covers(&self, config: &ProjectConfig, file: &Path) -> bool {
        self.files.contains_key(file)
            || Self::declared(config).any(|path| file.starts_with(without_current_dir(&path)))
    }

    /// Whether a project-relative file differs, including when only one state has it.
    pub(super) fn changed(&self, current: &Self, file: &Path) -> bool {
        self.files.get(file) != current.files.get(file)
    }

    /// The first difference of any kind, which work outside a registered unit must not make.
    pub(super) fn difference(&self, current: &Self) -> Option<String> {
        self.first_difference(self.settings != current.settings, current, |_| true)
    }

    /// The first difference among the files `input` selects, or in the settings apart from
    /// `[skills]`, which may change freely before a placement.
    ///
    /// All settings count against a checkpoint saved before they were told apart.
    pub(super) fn implementation_difference(
        &self,
        current: &Self,
        input: impl Fn(&Path) -> bool,
    ) -> Option<String> {
        let settings_changed = match (
            &self.implementation_settings,
            &current.implementation_settings,
        ) {
            (Some(before), Some(after)) => before != after,
            _ => self.settings != current.settings,
        };
        self.first_difference(settings_changed, current, input)
    }

    fn first_difference(
        &self,
        settings_changed: bool,
        current: &Self,
        input: impl Fn(&Path) -> bool,
    ) -> Option<String> {
        if settings_changed {
            return Some("effective locus.toml settings".into());
        }
        self.files
            .iter()
            .filter(|(path, _)| input(path))
            .find(|(path, value)| current.files.get(*path) != Some(*value))
            .map(|(path, _)| path.display().to_string())
            .or_else(|| {
                current
                    .files
                    .keys()
                    .find(|path| input(path) && !self.files.contains_key(*path))
                    .map(|path| path.display().to_string())
            })
    }

    fn visit(&mut self, root: &Path, path: &Path) -> Result<()> {
        let relative = path.strip_prefix(root)?;
        if relative.starts_with(".locus") || relative.starts_with(".git") {
            return Ok(());
        }
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(error).with_context(|| format!("Cannot inspect {}", path.display()));
            }
        };
        if metadata.is_dir() {
            for entry in fs::read_dir(path)? {
                self.visit(root, &entry?.path())?;
            }
        } else if metadata.is_file() && !self.files.contains_key(relative) {
            let revision = fingerprint(fs::File::open(path)?)
                .with_context(|| format!("Cannot read {}", path.display()))?;
            self.files.insert(relative.to_path_buf(), revision);
        }
        Ok(())
    }
}

/// The revision of some content, for noticing that it changed.
///
/// # Errors
/// Returns an error when the content cannot be read.
pub fn fingerprint(mut reader: impl Read) -> Result<String> {
    // Stable change detection across builds. Work records are trusted project artifacts.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut bytes = [0; 16 * 1024];
    loop {
        let count = reader.read(&mut bytes)?;
        if count == 0 {
            return Ok(format!("{hash:016x}"));
        }
        for byte in &bytes[..count] {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
