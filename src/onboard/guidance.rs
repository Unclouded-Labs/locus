//! @locus component: locus.cli

//! What onboarding would write, decided before anything is written. A file is replaced only
//! when its bytes are ones Locus delivered; anything else belongs to the owner.

use super::released;
use anyhow::{Context, Result, ensure};
use locus::config::BUNDLED_SKILLS_DIR;
use locus::learning::fingerprint;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::io::{ErrorKind, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

pub(super) const AGENTS: &str = "AGENTS.md";
pub(super) const MANIFEST: &str = "manifest.json";
pub(super) const BEGIN: &str = "<!-- BEGIN locus-onboarding -->";
pub(super) const END: &str = "<!-- END locus-onboarding -->";
const NEW: &str = ".locus-new";

/// The revisions Locus delivered to this project.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Manifest {
    files: BTreeMap<String, Delivered>,
    agents_block: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Delivered {
    /// Last written in place of the bundled file.
    #[serde(skip_serializing_if = "Option::is_none")]
    installed: Option<String>,
    /// Last written beside a file the owner had edited.
    #[serde(skip_serializing_if = "Option::is_none")]
    offered: Option<String>,
}

impl Delivered {
    fn includes(&self, revision: &str) -> bool {
        [&self.installed, &self.offered]
            .into_iter()
            .any(|known| known.as_deref() == Some(revision))
    }

    /// Whether `bytes` are unedited guidance of the bundled file `name`.
    fn wrote(&self, name: &str, bytes: &[u8]) -> Result<bool> {
        let revision = revision(bytes)?;
        Ok(self.includes(&revision)
            || released::FILES
                .iter()
                .any(|(file, known)| *file == name && *known == revision))
    }
}

/// One file to create, or to replace while it still holds `before`.
struct Change {
    path: String,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
    done: String,
}

/// The writes onboarding would make and what it leaves to the owner.
pub(super) struct Plan<'a> {
    root: &'a Path,
    manifest: Manifest,
    changes: Vec<Change>,
    /// Edited guidance that newer text was not merged into.
    pub(super) pending: Vec<String>,
    /// The files the owner would edit to merge what is pending.
    merges: Vec<String>,
    /// Edited guidance with no newer text to merge.
    pub(super) kept: Vec<String>,
    /// The block to print because the one in AGENTS.md was left alone.
    pub(super) block: Option<String>,
    /// Whether the manifest must record what this plan delivers.
    delivers: bool,
}

impl<'a> Plan<'a> {
    pub(super) fn new(root: &'a Path) -> Result<Self> {
        let path = format!("{BUNDLED_SKILLS_DIR}/{MANIFEST}");
        let manifest = match read(&root.join(&path))? {
            // Without records only released and current text is recognized, so nothing the
            // owner wrote can be replaced.
            Some(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                println!("Ignoring unreadable {path}: {error}");
                Manifest::default()
            }),
            None => Manifest::default(),
        };
        Ok(Self {
            root,
            manifest,
            changes: Vec::new(),
            pending: Vec::new(),
            merges: Vec::new(),
            kept: Vec::new(),
            block: None,
            delivers: false,
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// The project-relative files this plan would write.
    pub(super) fn writes(&self) -> impl Iterator<Item = &str> {
        self.changes.iter().map(|change| change.path.as_str())
    }

    /// The files written by this plan, and those the owner would edit to finish it.
    pub(super) fn touched(&self) -> impl Iterator<Item = &str> {
        self.writes().chain(self.merges.iter().map(String::as_str))
    }

    fn leave(&mut self, path: &str, message: String) {
        self.merges.push(path.into());
        self.pending.push(message);
    }

    /// Create a project file that is absent.
    pub(super) fn create(&mut self, path: &str, bytes: &[u8]) {
        self.change(path, None, bytes, format!("Created {path}"));
    }

    fn change(&mut self, path: &str, before: Option<Vec<u8>>, after: &[u8], done: String) {
        self.changes.push(Change {
            path: path.into(),
            before,
            after: after.into(),
            done,
        });
    }

    /// Plan one bundled file. Only an update may touch one that differs.
    pub(super) fn bundled(&mut self, name: &str, new: &[u8], update: bool) -> Result<()> {
        let path = format!("{BUNDLED_SKILLS_DIR}/{name}");
        let current = read(&self.root.join(&path))?;
        let record = self.manifest.files.entry(name.into()).or_default();
        match current {
            None => {
                self.delivers = true;
                self.create(&path, new);
            }
            Some(current) if same(&current, new) => {}
            Some(current) => {
                ensure!(
                    update,
                    "Bundled file conflicts with {}; run `locus onboard --update` to get the new \
                     text and keep your edits",
                    self.root.join(&path).display()
                );
                if !record.wrote(name, &current)? {
                    return self.edited(name, new, &current);
                }
                let after = in_endings_of(new, &current);
                self.change(&path, Some(current), &after, format!("Updated {path}"));
            }
        }
        *self.manifest.files.entry(name.into()).or_default() = Delivered {
            installed: Some(revision(new)?),
            offered: None,
        };
        Ok(())
    }

    /// Leave an edited bundled file and put newer text beside it, once.
    fn edited(&mut self, name: &str, new: &[u8], own: &[u8]) -> Result<()> {
        let path = format!("{BUNDLED_SKILLS_DIR}/{name}");
        let beside = format!("{path}{NEW}");
        let current = read(&self.root.join(&beside))?;
        let revision = revision(new)?;
        let record = self.manifest.files.entry(name.into()).or_default();
        let merge = format!("{path}: merge {beside} into it, then delete {beside}");
        if record.includes(&revision) {
            // Deleting the offered text is how the owner says the merge is done.
            if record.offered.as_deref() == Some(revision.as_str()) && current.is_some() {
                self.leave(&path, merge);
            } else {
                self.kept.push(path);
            }
            return Ok(());
        }
        match current {
            None => self.create(&beside, &in_endings_of(new, own)),
            Some(current) if same(&current, new) => {}
            Some(current) if record.wrote(name, &current)? => {
                let after = in_endings_of(new, &current);
                self.change(&beside, Some(current), &after, format!("Updated {beside}"));
            }
            Some(_) => {
                let message = format!(
                    "{path}: {beside} holds your changes; move it elsewhere and run the update \
                     again"
                );
                self.leave(&path, message);
                return Ok(());
            }
        }
        self.manifest.files.entry(name.into()).or_default().offered = Some(revision);
        self.leave(&path, merge);
        Ok(())
    }

    /// Plan the guidance block. Every byte of AGENTS.md outside it stays.
    pub(super) fn agents(&mut self, block: &str, update: bool) -> Result<()> {
        let before = read(&self.root.join(AGENTS))?;
        let existing = before.as_deref().unwrap_or_default();
        let revision = revision(block.as_bytes())?;
        let found = find_block(existing);
        let after = match found {
            Block::Absent => {
                let text = lf(existing);
                let separator = if text.is_empty() || text.ends_with(b"\n\n") {
                    ""
                } else if text.ends_with(b"\n") {
                    "\n"
                } else {
                    "\n\n"
                };
                let added = format!("{separator}{block}\n");
                [existing, &in_endings_of(added.as_bytes(), existing)].concat()
            }
            Block::At(ref range) if same(&existing[range.clone()], block.as_bytes()) => {
                self.manifest.agents_block = Some(revision);
                return Ok(());
            }
            _ if !update => {
                println!(
                    "Preserved existing Locus guidance in {AGENTS}; refresh it with locus onboard \
                     --update"
                );
                return Ok(());
            }
            Block::Broken {
                ref begins,
                ref ends,
            } => {
                let message = format!(
                    "{AGENTS}: the Locus markers do not delimit one block ({}; {}); leave one \
                     BEGIN and one END line around the block, or neither, by changing or deleting \
                     the others, then run the update again",
                    marker_lines("BEGIN", begins),
                    marker_lines("END", ends)
                );
                self.leave(AGENTS, message);
                return Ok(());
            }
            Block::At(ref range) if self.wrote_block(&existing[range.clone()])? => {
                let own = &existing[range.clone()];
                [
                    &existing[..range.start],
                    &in_endings_of(block.as_bytes(), own),
                    &existing[range.end..],
                ]
                .concat()
            }
            Block::At(_) => {
                if self.manifest.agents_block.as_ref() == Some(&revision) {
                    self.kept.push(format!("Locus block in {AGENTS}"));
                } else {
                    let message = format!(
                        "{AGENTS}: its Locus block was edited, so it stayed; replace it, markers \
                         included, with the block below and keep your own text outside them"
                    );
                    self.leave(AGENTS, message);
                    self.block = Some(block.into());
                }
                return Ok(());
            }
        };
        let done = if matches!(found, Block::Absent) {
            format!("Added Locus guidance to {AGENTS}")
        } else {
            format!("Updated Locus guidance in {AGENTS}")
        };
        self.change(AGENTS, before, &after, done);
        self.manifest.agents_block = Some(revision);
        self.delivers = true;
        Ok(())
    }

    fn wrote_block(&self, block: &[u8]) -> Result<bool> {
        let revision = revision(block)?;
        Ok(revision == released::AGENTS_BLOCK
            || self.manifest.agents_block.as_ref() == Some(&revision))
    }

    /// Plan the manifest. Plain onboarding records only what it delivers, so that running it
    /// again changes nothing.
    pub(super) fn record(&mut self, update: bool) -> Result<()> {
        if !update && !self.delivers {
            return Ok(());
        }
        self.manifest
            .files
            .retain(|_, file| file.installed.is_some() || file.offered.is_some());
        let path = format!("{BUNDLED_SKILLS_DIR}/{MANIFEST}");
        let before = read(&self.root.join(&path))?;
        let mut after = serde_json::to_vec_pretty(&self.manifest)?;
        after.push(b'\n');
        if let Some(before) = &before {
            after = in_endings_of(&after, before);
        }
        if before.as_ref() != Some(&after) {
            let done = format!("Recorded the installed guidance in {path}");
            self.change(&path, before, &after, done);
        }
        Ok(())
    }

    /// Make the planned writes in order.
    pub(super) fn apply(&self) -> Result<()> {
        for change in &self.changes {
            let destination = self.root.join(&change.path);
            if let Some(before) = &change.before {
                replace(&destination, before, &change.after)?;
            } else {
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent)
                        .with_context(|| format!("Cannot create {}", parent.display()))?;
                }
                write_new(&destination, &change.after)?;
            }
            println!("{}", change.done);
        }
        Ok(())
    }

    /// How many planned writes create or replace bundled guidance.
    pub(super) fn bundled_writes(&self) -> usize {
        self.changes
            .iter()
            .filter(|change| {
                change.path.starts_with(BUNDLED_SKILLS_DIR)
                    && !change.path.ends_with(NEW)
                    && !change.path.ends_with(MANIFEST)
            })
            .count()
    }
}

enum Block {
    Absent,
    /// From the start of the opening marker to the end of the closing one.
    At(Range<usize>),
    /// Markers that do not delimit one block, with the line numbers of each kind.
    Broken {
        begins: Vec<usize>,
        ends: Vec<usize>,
    },
}

fn find_block(text: &[u8]) -> Block {
    let mut offset = 0;
    let (mut begins, mut ends) = (Vec::new(), Vec::new());
    for (index, line) in text.split_inclusive(|byte| *byte == b'\n').enumerate() {
        let content = line.strip_suffix(b"\n").unwrap_or(line);
        let content = content.strip_suffix(b"\r").unwrap_or(content);
        if content == BEGIN.as_bytes() {
            begins.push((index + 1, offset));
        } else if content == END.as_bytes() {
            ends.push((index + 1, offset + content.len()));
        }
        offset += line.len();
    }
    match (begins.as_slice(), ends.as_slice()) {
        ([], []) => Block::Absent,
        (&[(first, start)], &[(last, end)]) if first < last => Block::At(start..end),
        _ => Block::Broken {
            begins: begins.into_iter().map(|(line, _)| line).collect(),
            ends: ends.into_iter().map(|(line, _)| line).collect(),
        },
    }
}

fn marker_lines(marker: &str, lines: &[usize]) -> String {
    let numbers: Vec<_> = lines.iter().map(ToString::to_string).collect();
    match numbers.len() {
        0 => format!("no {marker} line"),
        1 => format!("{marker} on line {}", numbers[0]),
        _ => format!("{marker} on lines {}", numbers.join(", ")),
    }
}

/// Text as it reads with LF line endings, which is how guidance is compared and hashed.
fn lf(text: &[u8]) -> Cow<'_, [u8]> {
    if !text.windows(2).any(|pair| pair == b"\r\n") {
        return text.into();
    }
    let kept = text
        .iter()
        .enumerate()
        .filter(|&(index, &byte)| byte != b'\r' || text.get(index + 1) != Some(&b'\n'));
    kept.map(|(_, &byte)| byte).collect::<Vec<_>>().into()
}

fn same(one: &[u8], other: &[u8]) -> bool {
    lf(one) == lf(other)
}

fn revision(text: &[u8]) -> Result<String> {
    fingerprint(lf(text).as_ref())
}

/// `text` with the line endings that the text it replaces or joins already has.
fn in_endings_of(text: &[u8], existing: &[u8]) -> Vec<u8> {
    let text = lf(text);
    if !existing.windows(2).any(|pair| pair == b"\r\n") {
        return text.into_owned();
    }
    let mut converted = Vec::with_capacity(text.len());
    for &byte in text.iter() {
        if byte == b'\n' {
            converted.push(b'\r');
        }
        converted.push(byte);
    }
    converted
}

pub(super) fn inspect(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("Cannot inspect {}", path.display())),
    }
}

pub(super) fn is_file(path: &Path) -> Result<bool> {
    let Some(metadata) = inspect(path)? else {
        return Ok(false);
    };
    ensure!(
        metadata.is_file(),
        "Expected a regular file at {}",
        path.display()
    );
    Ok(true)
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    if !is_file(path)? {
        return Ok(None);
    }
    fs::read(path)
        .map(Some)
        .with_context(|| format!("Cannot read {}", path.display()))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file =
        fs::File::create_new(path).with_context(|| format!("Cannot create {}", path.display()))?;
    if let Err(error) = file.write_all(bytes) {
        drop(file);
        fs::remove_file(path).with_context(|| {
            format!(
                "Cannot remove incomplete file {} after {error}",
                path.display()
            )
        })?;
        return Err(error).with_context(|| format!("Cannot write {}", path.display()));
    }
    Ok(())
}

/// Swap in new content so that the file is never left partly written.
fn replace(path: &Path, before: &[u8], after: &[u8]) -> Result<()> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .context("Guidance files have UTF-8 names")?;
    let staged: PathBuf = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    write_new(&staged, after)?;
    let swapped = (|| -> Result<()> {
        fs::set_permissions(&staged, fs::metadata(path)?.permissions())?;
        ensure!(
            fs::read(path)? == before,
            "It changed while Locus was updating it; run the command again"
        );
        fs::rename(&staged, path)?;
        Ok(())
    })();
    if swapped.is_err() {
        fs::remove_file(&staged).with_context(|| format!("Cannot remove {}", staged.display()))?;
    }
    swapped.with_context(|| format!("Cannot replace {}", path.display()))
}
