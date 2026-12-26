// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bounded text preview of one entry.

use std::io::Read;

use serde::Serialize;
use zipcraft_core::{EntryInfo, EntryKind, Error, Result};
use zipcraft_formats::{ReadOptions, Visitor};

use crate::select::normalise;
use crate::{Context, PreviewParams};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PreviewText {
    pub name: String,
    pub text: String,
    /// More data follows the previewed part.
    pub truncated: bool,
    /// The data is not UTF-8 text; `text` is empty.
    pub binary: bool,
}

struct Previewer<'a> {
    wanted: String,
    limit: u64,
    found: Option<PreviewText>,
    cancel: &'a zipcraft_core::CancelToken,
}

impl Visitor for Previewer<'_> {
    fn wants(&mut self, entry: &EntryInfo) -> Result<bool> {
        self.cancel.check()?;
        Ok(self.found.is_none() && entry.kind == EntryKind::File && normalise(&entry.name) == self.wanted)
    }

    fn visit(&mut self, entry: &EntryInfo, data: &mut dyn Read) -> Result<()> {
        let mut sample = Vec::new();
        data.take(self.limit.saturating_add(1)).read_to_end(&mut sample).map_err(Error::read)?;
        let truncated = sample.len() as u64 > self.limit;
        sample.truncate(usize::try_from(self.limit).unwrap_or(usize::MAX));
        let text = match std::str::from_utf8(&sample) {
            Ok(text) => Some(text.to_owned()),
            // A character cut at the limit is not a reason to call it binary.
            Err(e) if truncated && e.error_len().is_none() => {
                sample.get(..e.valid_up_to()).and_then(|s| std::str::from_utf8(s).ok()).map(str::to_owned)
            }
            Err(_) => None,
        };
        let binary = text.as_ref().is_none_or(|t| t.contains('\0'));
        self.found =
            Some(PreviewText { name: entry.name.clone(), text: if binary { String::new() } else { text.unwrap_or_default() }, truncated, binary });
        Ok(())
    }
}

pub(crate) fn preview(params: &PreviewParams, ctx: &Context<'_>) -> Result<PreviewText> {
    let format = zipcraft_formats::detect(&params.archive)?;
    let read = ReadOptions { password: params.password.as_ref(), limits: ctx.limits };
    let mut previewer = Previewer { wanted: normalise(&params.entry), limit: ctx.limits.preview_bytes, found: None, cancel: ctx.cancel };
    zipcraft_formats::visit(&params.archive, format, &read, &mut previewer)?;
    previewer.found.ok_or_else(|| Error::NotFound(params.entry.clone()))
}
