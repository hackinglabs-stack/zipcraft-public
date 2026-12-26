// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Folder structure of an archive, derived from its entry names (archives
//! need not list their folders explicitly).

use std::collections::BTreeMap;

use zipcraft_core::{EntryInfo, EntryKind};

use crate::select::normalise;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Node {
    /// Folders by name, sorted.
    pub folders: BTreeMap<String, Node>,
    /// Indices into the listing of the non-folder entries directly here.
    pub files: Vec<usize>,
    /// Total size of the files below this node.
    pub size: u64,
}

impl Node {
    pub fn get(&self, path: &[String]) -> Option<&Node> {
        let mut node = self;
        for part in path {
            node = node.folders.get(part)?;
        }
        Some(node)
    }

    pub fn file_count(&self) -> usize {
        self.files.len() + self.folders.values().map(Node::file_count).sum::<usize>()
    }
}

/// Builds the folder tree of `entries`.
pub fn build(entries: &[EntryInfo]) -> Node {
    let mut root = Node::default();
    for (position, entry) in entries.iter().enumerate() {
        let name = normalise(&entry.name);
        let mut parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
        let leaf = if entry.kind == EntryKind::Directory { None } else { parts.pop() };
        let mut node = &mut root;
        node.size = node.size.saturating_add(entry.size);
        for part in parts {
            node = node.folders.entry(part.to_owned()).or_default();
            node.size = node.size.saturating_add(entry.size);
        }
        if leaf.is_some() {
            node.files.push(position);
        }
    }
    root
}
