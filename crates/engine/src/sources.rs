// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Turns the files and folders a user picked into archive [`Source`]s.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use zipcraft_core::error::LimitKind;
use zipcraft_core::path::sanitize;
use zipcraft_core::{CancelToken, Error, PathPolicy, Result};
use zipcraft_formats::{Source, SourceKind};

/// Maximum folder depth followed when collecting sources.
pub const MAX_SOURCE_DEPTH: usize = 128;

#[derive(Debug, Default)]
pub struct Collected {
    pub sources: Vec<Source>,
    /// Items left out: `(path, reason)` (links, special files, bad names).
    pub skipped: Vec<(String, String)>,
}

#[cfg(unix)]
fn mode(meta: &fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode())
}

#[cfg(not(unix))]
fn mode(_meta: &fs::Metadata) -> Option<u32> {
    None
}

struct Walker<'a> {
    out: Collected,
    names: BTreeSet<String>,
    exclude: Vec<PathBuf>,
    cancel: &'a CancelToken,
}

impl Walker<'_> {
    fn push(&mut self, name: String, kind: SourceKind, mode: Option<u32>) -> Result<()> {
        if !self.names.insert(name.clone()) {
            return Err(Error::InvalidArgument(format!("two sources would be stored as '{name}'")));
        }
        self.out.sources.push(Source { name, kind, mode });
        Ok(())
    }

    fn visit(&mut self, path: &Path, name: String, depth: usize) -> Result<()> {
        self.cancel.check()?;
        if depth > MAX_SOURCE_DEPTH {
            return Err(Error::LimitExceeded { kind: LimitKind::SourceDepth, limit: MAX_SOURCE_DEPTH as u64 });
        }
        let meta = fs::symlink_metadata(path).map_err(|e| Error::io("inspect", path, e))?;
        if let Ok(canonical) = fs::canonicalize(path)
            && self.exclude.contains(&canonical)
        {
            self.out.skipped.push((path.display().to_string(), String::from("the archive being written")));
            return Ok(());
        }
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            self.out.skipped.push((path.display().to_string(), String::from("symbolic link (not followed)")));
        } else if file_type.is_dir() {
            self.push(name.clone(), SourceKind::Directory, mode(&meta))?;
            let mut children: Vec<(String, PathBuf)> = Vec::new();
            for item in fs::read_dir(path).map_err(|e| Error::io("read folder", path, e))? {
                let item = item.map_err(|e| Error::io("read folder", path, e))?;
                match item.file_name().into_string() {
                    Ok(child) => children.push((child, item.path())),
                    Err(_) => self.out.skipped.push((item.path().display().to_string(), String::from("name is not valid Unicode"))),
                }
            }
            children.sort();
            for (child, child_path) in children {
                match sanitize(&child, PathPolicy::native()) {
                    Ok(rel) if rel.components().len() == 1 => self.visit(&child_path, format!("{name}/{child}"), depth + 1)?,
                    Ok(_) | Err(_) => self.out.skipped.push((child_path.display().to_string(), String::from("name not allowed in archives"))),
                }
            }
        } else if file_type.is_file() {
            self.push(name, SourceKind::File { path: path.to_path_buf(), size: meta.len() }, mode(&meta))?;
        } else {
            self.out.skipped.push((path.display().to_string(), String::from("special file")));
        }
        Ok(())
    }
}

/// Collects `paths` (files or folders, folders recursively) under `prefix`.
/// Symbolic links are never followed; `exclude` (canonical paths) is skipped.
pub fn collect(paths: &[PathBuf], prefix: &str, exclude: &[PathBuf], cancel: &CancelToken) -> Result<Collected> {
    if paths.is_empty() {
        return Err(Error::InvalidArgument(String::from("no files or folders to add")));
    }
    let prefix = if prefix.trim_matches(['/', '\\', ' ']).is_empty() {
        String::new()
    } else {
        sanitize(prefix, PathPolicy::native()).map_err(|r| Error::InvalidArgument(format!("folder inside the archive: {r}")))?.to_archive_name()
    };
    let mut walker = Walker { out: Collected::default(), names: BTreeSet::new(), exclude: exclude.to_vec(), cancel };
    for path in paths {
        let base = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error::InvalidArgument(format!("cannot use '{}' as a source (no valid file name)", path.display())))?;
        let rel = sanitize(base, PathPolicy::native()).map_err(|r| Error::InvalidArgument(format!("'{}': {r}", path.display())))?;
        let name = if prefix.is_empty() { rel.to_archive_name() } else { format!("{prefix}/{}", rel.to_archive_name()) };
        walker.visit(path, name, 0)?;
    }
    Ok(walker.out)
}
