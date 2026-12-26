// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The ZipCraft command engine.
//!
//! Every operation is a [`Command`] with a stable [`CommandId`], typed
//! parameters, an availability check ([`availability`]) and a typed
//! [`Outcome`] or [`Error`]. The desktop app and the CLI call [`execute`] and
//! nothing else, so both run exactly the same code.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod availability;
mod estimate;
mod extract;
mod modify;
mod preview;
pub mod select;
mod sources;
pub mod tree;
mod verify;

use std::path::PathBuf;

pub use availability::{Situation, Unavailable, availability};
pub use extract::ExtractReport;
pub use modify::WriteReport;
pub use preview::PreviewText;
use serde::Serialize;
pub use verify::TestReport;
pub use zipcraft_core::{
    ArchiveFormat, CancelToken, CompressionLevel, ConflictPolicy, EntryInfo, EntryKind, Error, ErrorCode, Limits, NoProgress, Password, Progress,
    Result, SpaceProbe,
};

/// Stable identifiers of the engine's commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum CommandId {
    List,
    Test,
    Extract,
    Create,
    Add,
    Remove,
    Preview,
}

impl CommandId {
    pub const ALL: [Self; 7] = [Self::List, Self::Test, Self::Extract, Self::Create, Self::Add, Self::Remove, Self::Preview];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "archive.list",
            Self::Test => "archive.test",
            Self::Extract => "archive.extract",
            Self::Create => "archive.create",
            Self::Add => "archive.add",
            Self::Remove => "archive.remove",
            Self::Preview => "entry.preview",
        }
    }
}

/// Which entries an operation applies to. A folder name selects everything below it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Selection {
    #[default]
    All,
    Entries(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct ListParams {
    pub archive: PathBuf,
    pub password: Option<Password>,
}

#[derive(Debug, Clone)]
pub struct ExtractParams {
    pub archive: PathBuf,
    pub password: Option<Password>,
    pub destination: PathBuf,
    pub selection: Selection,
    pub policy: ConflictPolicy,
}

#[derive(Debug, Clone)]
pub struct CreateParams {
    pub output: PathBuf,
    /// Taken from the output's extension when `None`.
    pub format: Option<ArchiveFormat>,
    pub sources: Vec<PathBuf>,
    pub level: CompressionLevel,
    pub password: Option<Password>,
    /// Replace an existing output file (explicit user choice).
    pub overwrite: bool,
}

#[derive(Debug, Clone)]
pub struct AddParams {
    pub archive: PathBuf,
    pub password: Option<Password>,
    pub sources: Vec<PathBuf>,
    /// Folder inside the archive that receives the sources (empty = root).
    pub prefix: String,
    pub level: CompressionLevel,
    pub policy: ConflictPolicy,
}

#[derive(Debug, Clone)]
pub struct RemoveParams {
    pub archive: PathBuf,
    pub password: Option<Password>,
    pub entries: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PreviewParams {
    pub archive: PathBuf,
    pub password: Option<Password>,
    pub entry: String,
}

#[derive(Debug, Clone)]
pub enum Command {
    List(ListParams),
    Test(ListParams),
    Extract(ExtractParams),
    Create(CreateParams),
    Add(AddParams),
    Remove(RemoveParams),
    Preview(PreviewParams),
}

impl Command {
    pub fn id(&self) -> CommandId {
        match self {
            Self::List(_) => CommandId::List,
            Self::Test(_) => CommandId::Test,
            Self::Extract(_) => CommandId::Extract,
            Self::Create(_) => CommandId::Create,
            Self::Add(_) => CommandId::Add,
            Self::Remove(_) => CommandId::Remove,
            Self::Preview(_) => CommandId::Preview,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Listing {
    pub format: ArchiveFormat,
    pub entries: Vec<EntryInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Outcome {
    Listing(Listing),
    Tested(TestReport),
    Extracted(ExtractReport),
    Written(WriteReport),
    Preview(PreviewText),
}

/// Shared context of one execution.
pub struct Context<'a> {
    pub cancel: &'a CancelToken,
    pub progress: &'a dyn Progress,
    pub limits: Limits,
    /// Replaces the operating system's free-space query (tests).
    pub space: Option<&'a dyn SpaceProbe>,
}

impl<'a> Context<'a> {
    pub fn new(cancel: &'a CancelToken, progress: &'a dyn Progress) -> Self {
        Self { cancel, progress, limits: Limits::default(), space: None }
    }
}

/// Detects the format and lists the entries of an archive.
pub fn list(params: &ListParams, ctx: &Context<'_>) -> Result<Listing> {
    let format = zipcraft_formats::detect(&params.archive)?;
    let read = zipcraft_formats::ReadOptions { password: params.password.as_ref(), limits: ctx.limits };
    let entries = zipcraft_formats::list(&params.archive, format, &read)?;
    Ok(Listing { format, entries })
}

/// Runs one command.
pub fn execute(command: &Command, ctx: &Context<'_>) -> Result<Outcome> {
    ctx.cancel.check()?;
    match command {
        Command::List(p) => list(p, ctx).map(Outcome::Listing),
        Command::Test(p) => verify::test(&p.archive, None, p.password.as_ref(), ctx).map(Outcome::Tested),
        Command::Extract(p) => extract::extract(p, ctx).map(Outcome::Extracted),
        Command::Create(p) => modify::create(p, ctx).map(Outcome::Written),
        Command::Add(p) => modify::add(p, ctx).map(Outcome::Written),
        Command::Remove(p) => modify::remove(p, ctx).map(Outcome::Written),
        Command::Preview(p) => preview::preview(p, ctx).map(Outcome::Preview),
    }
}
