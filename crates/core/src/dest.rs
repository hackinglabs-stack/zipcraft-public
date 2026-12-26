// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Confined writes below an extraction directory.
//!
//! Every path is resolved through a capability handle (`cap_std::fs::Dir`),
//! so neither `..`, absolute paths nor symbolic links can reach outside the
//! chosen directory. In addition, ZipCraft refuses to go through any symbolic
//! link that already exists below the destination, even one pointing inside.
//! Files are written to a temporary name first and renamed into place only
//! once complete; a failed or cancelled write removes the temporary file.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};

use crate::BLOCK;
use crate::cancel::{CancelToken, Progress};
use crate::error::{Error, Result};
use crate::limits::Budget;
use crate::model::ConflictPolicy;
use crate::path::RelPath;

/// Result of writing one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    Written(u64),
    /// The target already existed and the policy is [`ConflictPolicy::Skip`].
    SkippedExisting,
}

pub struct Destination {
    dir: Dir,
    root: PathBuf,
    policy: ConflictPolicy,
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl Destination {
    /// Opens (creating it if needed) the extraction directory.
    pub fn open(root: &Path, policy: ConflictPolicy) -> Result<Self> {
        if let Ok(meta) = std::fs::symlink_metadata(root)
            && !meta.is_dir()
        {
            return Err(Error::InvalidArgument(format!("destination is not a directory: {}", root.display())));
        }
        std::fs::create_dir_all(root).map_err(|e| Error::io("create directory", root, e))?;
        let dir = Dir::open_ambient_dir(root, ambient_authority()).map_err(|e| Error::io("open directory", root, e))?;
        Ok(Self { dir, root: root.to_path_buf(), policy })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn display(&self, rel: &RelPath) -> PathBuf {
        self.root.join(rel.to_path_buf())
    }

    /// Fails if any existing component of `rel` (including itself when
    /// `include_last`) is a symbolic link or a non-directory ancestor.
    fn check_no_links(&self, rel: &RelPath, include_last: bool) -> Result<()> {
        let parts = rel.components();
        let upto = if include_last { parts.len() } else { parts.len().saturating_sub(1) };
        let mut current = PathBuf::new();
        for (i, part) in parts.iter().take(upto).enumerate() {
            current.push(part);
            match self.dir.symlink_metadata(&current) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(Error::InvalidArgument(format!("refusing to write through a symbolic link: {}", self.root.join(&current).display())));
                }
                Ok(meta) if i + 1 < parts.len() && !meta.is_dir() => {
                    return Err(Error::AlreadyExists(format!("{} (a file is in the way of a folder)", self.root.join(&current).display())));
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(Error::io("inspect", self.root.join(&current), e)),
            }
        }
        Ok(())
    }

    /// Creates the directory `rel` and its parents.
    pub fn create_dir(&self, rel: &RelPath) -> Result<()> {
        if rel.is_empty() {
            return Ok(());
        }
        self.check_no_links(rel, true)?;
        self.dir.create_dir_all(rel.to_path_buf()).map_err(|e| Error::io("create directory", self.display(rel), e))
    }

    /// True if something (file, folder or link) already exists at `rel`.
    pub fn exists(&self, rel: &RelPath) -> bool {
        self.dir.symlink_metadata(rel.to_path_buf()).is_ok()
    }

    /// Streams `data` into the file `rel`, honouring the conflict policy and
    /// the budget. Partial output is removed on any error or cancellation.
    pub fn write_file(
        &self,
        rel: &RelPath,
        data: &mut dyn Read,
        budget: &mut Budget<'_>,
        cancel: &CancelToken,
        progress: &dyn Progress,
    ) -> Result<WriteOutcome> {
        let Some(name) = rel.file_name() else {
            return Err(Error::InvalidArgument(String::from("empty file name")));
        };
        self.check_no_links(rel, false)?;
        if self.exists(rel) && self.policy == ConflictPolicy::Skip {
            return Ok(WriteOutcome::SkippedExisting);
        }
        if let Some(parent) = rel.parent() {
            self.dir.create_dir_all(parent.to_path_buf()).map_err(|e| Error::io("create directory", self.display(&parent), e))?;
        }
        let parent_path = rel.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let (temp_rel, mut file) = self.create_temp(&parent_path, name)?;
        let copied = copy_bounded(data, &mut file, budget, cancel, progress).and_then(|n| {
            file.flush().map_err(|e| Error::io("write", self.display(rel), e))?;
            Ok(n)
        });
        drop(file);
        let outcome =
            copied.and_then(|n| self.commit(&temp_rel, rel).map(|o| if o == WriteOutcome::SkippedExisting { o } else { WriteOutcome::Written(n) }));
        if !matches!(outcome, Ok(WriteOutcome::Written(_))) {
            let _ = self.dir.remove_file(&temp_rel);
        }
        outcome
    }

    fn create_temp(&self, parent: &Path, name: &str) -> Result<(PathBuf, cap_std::fs::File)> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        let short: String = name.chars().take(32).collect();
        for _ in 0..64 {
            let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let temp = parent.join(format!(".{short}.zipcraft-{}-{n}.part", std::process::id()));
            match self.dir.open_with(&temp, &options) {
                Ok(file) => return Ok((temp, file)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(Error::io("create", self.root.join(&temp), e)),
            }
        }
        Err(Error::AlreadyExists(String::from("could not choose a temporary file name")))
    }

    fn commit(&self, temp: &Path, rel: &RelPath) -> Result<WriteOutcome> {
        let target = rel.to_path_buf();
        match self.dir.symlink_metadata(&target) {
            Ok(meta) => {
                if self.policy == ConflictPolicy::Skip {
                    return Ok(WriteOutcome::SkippedExisting);
                }
                if meta.is_dir() {
                    return Err(Error::AlreadyExists(format!("{} is a folder", self.display(rel).display())));
                }
                if meta.file_type().is_symlink() {
                    // Replace the link itself, never what it points to.
                    self.dir.remove_file(&target).map_err(|e| Error::io("remove", self.display(rel), e))?;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io("inspect", self.display(rel), e)),
        }
        self.dir.rename(temp, &self.dir, &target).map_err(|e| Error::io("rename into", self.display(rel), e))?;
        Ok(WriteOutcome::Written(0))
    }
}

/// Copies `reader` into `writer` in blocks, checking cancellation and the budget.
pub fn copy_bounded(
    reader: &mut dyn Read,
    writer: &mut dyn Write,
    budget: &mut Budget<'_>,
    cancel: &CancelToken,
    progress: &dyn Progress,
) -> Result<u64> {
    let mut buffer = vec![0u8; BLOCK];
    let mut total = 0u64;
    loop {
        cancel.check()?;
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::read(e)),
        };
        let chunk = buffer.get(..n).ok_or_else(|| Error::Corrupt(String::from("reader returned an invalid length")))?;
        budget.account(n as u64)?;
        writer.write_all(chunk).map_err(|e| Error::io("write", "<output>", e))?;
        total = total.saturating_add(n as u64);
        progress.bytes(n as u64);
    }
    Ok(total)
}
