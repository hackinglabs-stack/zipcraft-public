// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! When a command can run. The GUI greys out buttons with the same rules.

use serde::Serialize;
use zipcraft_core::ArchiveFormat;

use crate::CommandId;

/// What the front end currently has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Situation {
    /// Format of the open archive, if any.
    pub format: Option<ArchiveFormat>,
    /// Selected entries (any kind).
    pub selected: usize,
    /// Selected entries that are regular files.
    pub selected_files: usize,
    /// Another operation is running.
    pub busy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unavailable {
    Busy,
    NoArchive,
    ReadOnlyFormat,
    NothingSelected,
    NeedsSingleFile,
}

impl Unavailable {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::NoArchive => "no-archive",
            Self::ReadOnlyFormat => "read-only-format",
            Self::NothingSelected => "nothing-selected",
            Self::NeedsSingleFile => "needs-single-file",
        }
    }
}

/// `Ok(())` when `id` can run in `situation`.
pub fn availability(id: CommandId, situation: &Situation) -> Result<(), Unavailable> {
    if situation.busy {
        return Err(Unavailable::Busy);
    }
    if id == CommandId::Create {
        return Ok(());
    }
    let format = situation.format.ok_or(Unavailable::NoArchive)?;
    match id {
        CommandId::List | CommandId::Test | CommandId::Extract | CommandId::Create => Ok(()),
        CommandId::Add => {
            if format.capabilities().modify {
                Ok(())
            } else {
                Err(Unavailable::ReadOnlyFormat)
            }
        }
        CommandId::Remove => {
            if !format.capabilities().modify {
                Err(Unavailable::ReadOnlyFormat)
            } else if situation.selected == 0 {
                Err(Unavailable::NothingSelected)
            } else {
                Ok(())
            }
        }
        CommandId::Preview => {
            if situation.selected == 1 && situation.selected_files == 1 {
                Ok(())
            } else {
                Err(Unavailable::NeedsSingleFile)
            }
        }
    }
}
