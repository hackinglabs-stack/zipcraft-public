// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The ZipCraft desktop interface (egui). It only builds engine commands and
//! shows their outcomes; all archive work happens in `zipcraft-engine` on a
//! background thread.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod artwork;
mod dialogs;
pub mod jobs;
pub mod picker;
pub mod theme;
mod view;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use egui::{Key as EKey, KeyboardShortcut, Modifiers};
use zipcraft_engine::select::{filter_matches, normalise};
use zipcraft_engine::tree::{self, Node};
use zipcraft_engine::{
    AddParams, ArchiveFormat, Command, CommandId, CompressionLevel, ConflictPolicy, CreateParams, EntryInfo, EntryKind, Error, ExtractParams, Limits,
    ListParams, Outcome, Password, PreviewParams, RemoveParams, Selection, Situation, Unavailable,
};
pub use zipcraft_i18n::Lang;
use zipcraft_i18n::{Key, error_key, tr, trf};

use crate::jobs::Job;
use crate::picker::Picker;
use crate::theme::ThemeChoice;

/// The archive currently shown.
pub struct OpenArchive {
    pub path: PathBuf,
    pub format: ArchiveFormat,
    pub entries: Vec<EntryInfo>,
    pub tree: Node,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub kind: StatusKind,
    pub text: String,
}

/// Form state of the "new archive" dialog.
#[derive(Debug, Clone, Default)]
pub struct CreateForm {
    pub sources: Vec<PathBuf>,
    pub source_input: String,
    pub output: String,
    pub format: Option<ArchiveFormat>,
    pub level: u8,
    pub password: String,
    pub overwrite: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ExtractForm {
    pub destination: String,
    pub subfolder: String,
    pub replace: bool,
    pub selection_only: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AddForm {
    pub sources: Vec<PathBuf>,
    pub source_input: String,
    pub into: String,
    pub replace: bool,
}

#[derive(Debug, Clone)]
pub enum Dialog {
    Password { input: String, show: bool, retry: Box<Command> },
    Create(CreateForm),
    Extract(ExtractForm),
    Add(AddForm),
    ConfirmRemove(Vec<String>),
    Preview(zipcraft_engine::PreviewText),
    About,
}

/// Everything the user can trigger. Collected while drawing, applied after.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    OpenDialog,
    OpenPath(PathBuf),
    NewDialog,
    AddDialog,
    RemoveSelected,
    ExtractDialog { selection_only: bool },
    Test,
    Preview(String),
    EnterFolder(Vec<String>),
    Up,
    Click { name: String, toggle: bool },
    SelectAll,
    SelectNone,
    CancelJob,
    SubmitCreate,
    SubmitExtract,
    SubmitAdd,
    ConfirmRemove,
    SubmitPassword,
    CloseDialog,
    ToggleTheme,
    SetLang(Lang),
    About,
    FocusFilter,
    MoveCursor(i32),
    ActivateCursor,
    ToggleCursor,
}

/// One row of the entry list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub packed: Option<u64>,
    pub modified: Option<String>,
    pub encrypted: bool,
    pub kind: EntryKind,
}

pub struct ZipCraftApp {
    pub lang: Lang,
    pub theme: ThemeChoice,
    theme_applied: Option<ThemeChoice>,
    pub archive: Option<OpenArchive>,
    pub folder: Vec<String>,
    pub filter: String,
    pub selected: BTreeSet<String>,
    pub cursor: usize,
    pub password: Option<Password>,
    pub dialog: Option<Dialog>,
    pub job: Option<Job>,
    pub status: Status,
    pub limits: Limits,
    picker: Box<dyn Picker>,
    focus_filter: bool,
}

impl ZipCraftApp {
    pub fn new(lang: Lang, picker: Box<dyn Picker>) -> Self {
        Self {
            lang,
            theme: ThemeChoice::default(),
            theme_applied: None,
            archive: None,
            folder: Vec::new(),
            filter: String::new(),
            selected: BTreeSet::new(),
            cursor: 0,
            password: None,
            dialog: None,
            job: None,
            status: Status { kind: StatusKind::Info, text: tr(lang, Key::Ready).to_owned() },
            limits: Limits::default(),
            picker,
            focus_filter: false,
        }
    }

    pub fn t(&self, key: Key) -> &'static str {
        tr(self.lang, key)
    }

    /// The engine's view of what the user has.
    pub fn situation(&self) -> Situation {
        let selected_files = match &self.archive {
            Some(a) => a.entries.iter().filter(|e| e.kind == EntryKind::File && self.selected.contains(&normalise(&e.name))).count(),
            None => 0,
        };
        Situation { format: self.archive.as_ref().map(|a| a.format), selected: self.selected.len(), selected_files, busy: self.job.is_some() }
    }

    pub fn can(&self, id: CommandId) -> Result<(), Unavailable> {
        zipcraft_engine::availability(id, &self.situation())
    }

    pub fn unavailable_text(&self, reason: Unavailable) -> &'static str {
        self.t(match reason {
            Unavailable::Busy => Key::UnavailableBusy,
            Unavailable::NoArchive => Key::UnavailableNoArchive,
            Unavailable::ReadOnlyFormat => Key::UnavailableReadOnly,
            Unavailable::NothingSelected => Key::UnavailableNothingSelected,
            Unavailable::NeedsSingleFile => Key::UnavailableNeedsSingleFile,
        })
    }

    /// Rows of the current view: the current folder, or every match of the filter.
    pub fn rows(&self) -> Vec<Row> {
        let Some(archive) = &self.archive else {
            return Vec::new();
        };
        let to_row = |e: &EntryInfo, label: String| Row {
            label,
            name: normalise(&e.name),
            folder: e.kind == EntryKind::Directory,
            size: e.size,
            packed: e.compressed_size,
            modified: e.modified.clone(),
            encrypted: e.encrypted,
            kind: e.kind,
        };
        if !self.filter.trim().is_empty() {
            return archive.entries.iter().filter(|e| filter_matches(&self.filter, e)).map(|e| to_row(e, normalise(&e.name))).collect();
        }
        let Some(node) = archive.tree.get(&self.folder) else {
            return Vec::new();
        };
        let prefix = if self.folder.is_empty() { String::new() } else { format!("{}/", self.folder.join("/")) };
        let mut rows: Vec<Row> = node
            .folders
            .iter()
            .map(|(name, child)| Row {
                label: format!("{name}/"),
                name: format!("{prefix}{name}"),
                folder: true,
                size: child.size,
                packed: None,
                modified: None,
                encrypted: false,
                kind: EntryKind::Directory,
            })
            .collect();
        rows.extend(node.files.iter().filter_map(|&i| archive.entries.get(i)).map(|e| {
            let name = normalise(&e.name);
            let label = name.rsplit('/').next().unwrap_or(&name).to_owned();
            to_row(e, label)
        }));
        rows
    }

    fn set_status(&mut self, kind: StatusKind, text: String) {
        self.status = Status { kind, text };
    }

    fn error_text(&self, error: &Error) -> String {
        format!("{}: {error}", self.t(error_key(error.code().as_str())))
    }

    /// Starts a command in the background unless another one runs.
    pub fn start(&mut self, command: Command, notify: impl Fn() + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        self.job = Some(Job::spawn(command, self.limits, notify));
    }

    /// Opens `path` (asynchronously).
    pub fn open(&mut self, path: PathBuf, notify: impl Fn() + Send + 'static) {
        if self.archive.as_ref().is_none_or(|a| a.path != path) {
            self.password = None;
        }
        self.start(Command::List(ListParams { archive: path, password: self.password.clone() }), notify);
    }

    /// Applies a finished job's result. Returns true if a job finished.
    pub fn poll_job(&mut self, notify: impl Fn() + Send + Clone + 'static) -> bool {
        let Some(result) = self.job.as_ref().and_then(Job::poll) else {
            return false;
        };
        let Some(job) = self.job.take() else {
            return false;
        };
        self.finish(job.command, result, notify);
        true
    }

    /// Waits for the running job and applies its result (tests).
    pub fn wait_job(&mut self) {
        if let Some(job) = self.job.take() {
            let result = job.wait();
            self.finish(job.command, result, || {});
        }
    }

    fn finish(&mut self, command: Command, result: zipcraft_engine::Result<Outcome>, notify: impl Fn() + Send + Clone + 'static) {
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(Error::PasswordRequired | Error::WrongPassword) => {
                let wrong = self.password.is_some();
                self.password = None;
                self.dialog = Some(Dialog::Password { input: String::new(), show: false, retry: Box::new(command) });
                let key = if wrong { Key::ErrWrongPassword } else { Key::ErrPasswordRequired };
                self.set_status(StatusKind::Error, self.t(key).to_owned());
                return;
            }
            Err(error) => {
                let text = self.error_text(&error);
                self.set_status(StatusKind::Error, text);
                return;
            }
        };
        match outcome {
            Outcome::Listing(listing) => {
                let path = match &command {
                    Command::List(p) => p.archive.clone(),
                    _ => PathBuf::new(),
                };
                let same = self.archive.as_ref().is_some_and(|a| a.path == path);
                let tree = tree::build(&listing.entries);
                let count = listing.entries.len();
                if !same {
                    self.folder.clear();
                    self.filter.clear();
                }
                if tree.get(&self.folder).is_none() {
                    self.folder.clear();
                }
                self.selected
                    .retain(|s| listing.entries.iter().any(|e| normalise(&e.name) == *s || normalise(&e.name).starts_with(&format!("{s}/"))));
                self.cursor = 0;
                self.archive = Some(OpenArchive { path: path.clone(), format: listing.format, entries: listing.entries, tree });
                // After a change, keep the success message of the change itself.
                if !(same && self.status.kind == StatusKind::Success) {
                    let text = format!("{} — {}", path.display(), trf(self.lang, Key::EntriesCount, &[&count.to_string()]));
                    self.set_status(StatusKind::Info, text);
                }
            }
            Outcome::Tested(t) => {
                let mut text = trf(self.lang, Key::ResTestOk, &[&t.files_checked.to_string(), &t.bytes.to_string()]);
                if t.skipped_encrypted > 0 {
                    text = format!("{text} — {}", trf(self.lang, Key::ResEncryptedSkipped, &[&t.skipped_encrypted.to_string()]));
                }
                self.set_status(StatusKind::Success, text);
            }
            Outcome::Extracted(r) => {
                let dest = match &command {
                    Command::Extract(p) => p.destination.display().to_string(),
                    _ => String::new(),
                };
                let mut text = trf(self.lang, Key::ResExtracted, &[&r.files_written.to_string(), &r.bytes_written.to_string(), &dest]);
                if !r.skipped_existing.is_empty() {
                    text = format!("{text} — {}", trf(self.lang, Key::ResSkippedExisting, &[&r.skipped_existing.len().to_string()]));
                }
                let kind = if r.has_refusals() {
                    text = format!("{text} — {}", trf(self.lang, Key::ResRefused, &[&r.refused.len().to_string()]));
                    StatusKind::Error
                } else {
                    StatusKind::Success
                };
                self.set_status(kind, text);
            }
            Outcome::Written(w) => {
                let text = trf(self.lang, Key::ResWritten, &[&w.path.display().to_string(), &w.entries.to_string()]);
                self.set_status(StatusKind::Success, text.clone());
                if matches!(command, Command::Remove(_)) {
                    self.selected.clear();
                }
                // Show the new or changed archive.
                if !matches!(command, Command::Create(_)) || self.archive.is_none() || self.archive.as_ref().is_some_and(|a| a.path == w.path) {
                    self.start(Command::List(ListParams { archive: w.path, password: self.password.clone() }), notify);
                } else {
                    self.open(w.path, notify);
                }
                self.status = Status { kind: StatusKind::Success, text };
            }
            Outcome::Preview(p) => {
                self.dialog = Some(Dialog::Preview(p));
            }
        }
    }

    fn selection(&self) -> Vec<String> {
        self.selected.iter().cloned().collect()
    }

    fn default_extract_destination(&self) -> String {
        match &self.archive {
            Some(a) => {
                let parent = a.path.parent().map(Path::to_path_buf).unwrap_or_default();
                let stem = a.path.file_name().and_then(|n| n.to_str()).unwrap_or("archive");
                let stem = stem.split('.').next().filter(|s| !s.is_empty()).unwrap_or("archive");
                parent.join(stem).display().to_string()
            }
            None => String::new(),
        }
    }

    /// Applies one action.
    pub fn apply(&mut self, action: Action, notify: impl Fn() + Send + Clone + 'static) {
        match action {
            Action::OpenDialog => {
                if let Some(path) = self.picker.open_archive() {
                    self.open(path, notify);
                }
            }
            Action::OpenPath(path) => self.open(path, notify),
            Action::NewDialog => self.dialog = Some(Dialog::Create(CreateForm { level: CompressionLevel::DEFAULT.get(), ..CreateForm::default() })),
            Action::AddDialog => {
                if self.can(CommandId::Add).is_ok() {
                    self.dialog = Some(Dialog::Add(AddForm { into: self.folder.join("/"), ..AddForm::default() }));
                }
            }
            Action::RemoveSelected => {
                if self.can(CommandId::Remove).is_ok() {
                    self.dialog = Some(Dialog::ConfirmRemove(self.selection()));
                }
            }
            Action::ExtractDialog { selection_only } => {
                if self.can(CommandId::Extract).is_ok() && (!selection_only || !self.selected.is_empty()) {
                    self.dialog = Some(Dialog::Extract(ExtractForm {
                        destination: self.default_extract_destination(),
                        selection_only,
                        ..ExtractForm::default()
                    }));
                }
            }
            Action::Test => {
                if let (Ok(()), Some(a)) = (self.can(CommandId::Test), &self.archive) {
                    let command = Command::Test(ListParams { archive: a.path.clone(), password: self.password.clone() });
                    self.start(command, notify);
                }
            }
            Action::Preview(name) => {
                if let Some(a) = &self.archive {
                    let command = Command::Preview(PreviewParams { archive: a.path.clone(), password: self.password.clone(), entry: name });
                    self.start(command, notify);
                }
            }
            Action::EnterFolder(path) => {
                self.folder = path;
                self.filter.clear();
                self.cursor = 0;
            }
            Action::Up => {
                self.folder.pop();
                self.cursor = 0;
            }
            Action::Click { name, toggle } => {
                if toggle {
                    if !self.selected.remove(&name) {
                        self.selected.insert(name);
                    }
                } else {
                    self.selected.clear();
                    self.selected.insert(name);
                }
            }
            Action::SelectAll => self.selected = self.rows().into_iter().map(|r| r.name).collect(),
            Action::SelectNone => self.selected.clear(),
            Action::CancelJob => {
                if let Some(job) = &self.job {
                    job.cancel.cancel();
                } else {
                    self.dialog = None;
                }
            }
            Action::CloseDialog => self.dialog = None,
            Action::SubmitCreate => self.submit_create(notify),
            Action::SubmitExtract => self.submit_extract(notify),
            Action::SubmitAdd => self.submit_add(notify),
            Action::ConfirmRemove => {
                if let (Some(Dialog::ConfirmRemove(entries)), Some(a)) = (self.dialog.take(), &self.archive) {
                    let command = Command::Remove(RemoveParams { archive: a.path.clone(), password: self.password.clone(), entries });
                    self.start(command, notify);
                }
            }
            Action::SubmitPassword => {
                if let Some(Dialog::Password { input, retry, .. }) = self.dialog.take() {
                    self.password = Password::new(input);
                    let command = with_password(*retry, self.password.clone());
                    self.start(command, notify);
                }
            }
            Action::ToggleTheme => self.theme = self.theme.toggled(),
            Action::SetLang(lang) => self.lang = lang,
            Action::About => self.dialog = Some(Dialog::About),
            Action::FocusFilter => self.focus_filter = true,
            Action::MoveCursor(delta) => {
                let len = self.rows().len();
                if len > 0 {
                    let next = (self.cursor as i64 + i64::from(delta)).clamp(0, len as i64 - 1);
                    self.cursor = usize::try_from(next).unwrap_or(0);
                }
            }
            Action::ToggleCursor => {
                if let Some(row) = self.rows().get(self.cursor) {
                    let name = row.name.clone();
                    self.apply(Action::Click { name, toggle: true }, notify);
                }
            }
            Action::ActivateCursor => {
                if let Some(row) = self.rows().get(self.cursor).cloned() {
                    self.activate(&row, notify);
                }
            }
        }
    }

    fn activate(&mut self, row: &Row, notify: impl Fn() + Send + Clone + 'static) {
        if row.folder {
            let path = row.name.split('/').map(str::to_owned).collect();
            self.apply(Action::EnterFolder(path), notify);
        } else if row.kind == EntryKind::File {
            self.apply(Action::Preview(row.name.clone()), notify);
        }
    }

    fn submit_create(&mut self, notify: impl Fn() + Send + Clone + 'static) {
        let Some(Dialog::Create(form)) = &self.dialog else { return };
        let mut sources = form.sources.clone();
        if !form.source_input.trim().is_empty() {
            sources.push(PathBuf::from(form.source_input.trim()));
        }
        let mut output = PathBuf::from(form.output.trim());
        let format = form.format.unwrap_or(ArchiveFormat::Zip);
        if ArchiveFormat::from_file_name(&form.output).is_none() && !form.output.trim().is_empty() {
            output = PathBuf::from(format!("{}.{}", form.output.trim(), format.id()));
        }
        let command = Command::Create(CreateParams {
            output,
            format: Some(format),
            sources,
            level: CompressionLevel::new(form.level).unwrap_or_default(),
            password: Password::new(form.password.clone()),
            overwrite: form.overwrite,
        });
        self.dialog = None;
        self.start(command, notify);
    }

    fn submit_extract(&mut self, notify: impl Fn() + Send + Clone + 'static) {
        let (Some(Dialog::Extract(form)), Some(a)) = (&self.dialog, &self.archive) else { return };
        let mut destination = PathBuf::from(form.destination.trim());
        if !form.subfolder.trim().is_empty() {
            destination = destination.join(form.subfolder.trim());
        }
        let selection = if form.selection_only { Selection::Entries(self.selection()) } else { Selection::All };
        let command = Command::Extract(ExtractParams {
            archive: a.path.clone(),
            password: self.password.clone(),
            destination,
            selection,
            policy: if form.replace { ConflictPolicy::Replace } else { ConflictPolicy::Skip },
        });
        self.dialog = None;
        self.start(command, notify);
    }

    fn submit_add(&mut self, notify: impl Fn() + Send + Clone + 'static) {
        let (Some(Dialog::Add(form)), Some(a)) = (&self.dialog, &self.archive) else { return };
        let mut sources = form.sources.clone();
        if !form.source_input.trim().is_empty() {
            sources.push(PathBuf::from(form.source_input.trim()));
        }
        let command = Command::Add(AddParams {
            archive: a.path.clone(),
            password: self.password.clone(),
            sources,
            prefix: form.into.clone(),
            level: CompressionLevel::DEFAULT,
            policy: if form.replace { ConflictPolicy::Replace } else { ConflictPolicy::Skip },
        });
        self.dialog = None;
        self.start(command, notify);
    }

    /// Keyboard shortcuts (consumed so text fields do not see them).
    fn shortcuts(&self, ctx: &egui::Context) -> Vec<Action> {
        let mut actions = Vec::new();
        let typing = ctx.egui_wants_keyboard_input();
        ctx.input_mut(|i| {
            let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
            let cmd_shift = |k| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
            if i.consume_shortcut(&cmd(EKey::O)) {
                actions.push(Action::OpenDialog);
            }
            if i.consume_shortcut(&cmd(EKey::N)) {
                actions.push(Action::NewDialog);
            }
            if i.consume_shortcut(&cmd_shift(EKey::E)) {
                actions.push(Action::ExtractDialog { selection_only: true });
            }
            if i.consume_shortcut(&cmd(EKey::E)) {
                actions.push(Action::ExtractDialog { selection_only: false });
            }
            if i.consume_shortcut(&cmd(EKey::T)) {
                actions.push(Action::Test);
            }
            if i.consume_shortcut(&cmd_shift(EKey::A)) {
                actions.push(Action::AddDialog);
            }
            if i.consume_shortcut(&cmd(EKey::F)) {
                actions.push(Action::FocusFilter);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(Modifiers::NONE, EKey::F1)) {
                actions.push(Action::About);
            }
            if i.consume_shortcut(&KeyboardShortcut::new(Modifiers::NONE, EKey::Escape)) {
                actions.push(Action::CancelJob);
            }
            if typing || self.dialog.is_some() {
                return;
            }
            if i.consume_shortcut(&cmd(EKey::A)) {
                actions.push(Action::SelectAll);
            }
            let plain = |k| KeyboardShortcut::new(Modifiers::NONE, k);
            if i.consume_shortcut(&plain(EKey::Delete)) {
                actions.push(Action::RemoveSelected);
            }
            if i.consume_shortcut(&plain(EKey::Backspace)) || i.consume_shortcut(&KeyboardShortcut::new(Modifiers::ALT, EKey::ArrowUp)) {
                actions.push(Action::Up);
            }
            if i.consume_shortcut(&plain(EKey::ArrowDown)) {
                actions.push(Action::MoveCursor(1));
            }
            if i.consume_shortcut(&plain(EKey::ArrowUp)) {
                actions.push(Action::MoveCursor(-1));
            }
            if i.consume_shortcut(&plain(EKey::Space)) {
                actions.push(Action::ToggleCursor);
            }
            if i.consume_shortcut(&plain(EKey::Enter)) {
                actions.push(Action::ActivateCursor);
            }
        });
        actions
    }

    /// Draws one frame. Call from `eframe::App::ui` or a test harness.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.theme_applied != Some(self.theme) {
            theme::apply(&ctx, self.theme);
            self.theme_applied = Some(self.theme);
        }
        let waker = ctx.clone();
        let notify = move || waker.request_repaint();
        self.poll_job(notify.clone());
        let mut actions = self.shortcuts(&ctx);
        // Only a single local file can open an archive. Never replace a modal or interrupt a job.
        if self.job.is_none()
            && self.dialog.is_none()
            && actions.is_empty()
            && let Some(path) = ctx.input(|i| match i.raw.dropped_files.as_slice() {
                [file] => Some(file.path().to_path_buf()),
                _ => None,
            })
        {
            actions.push(Action::OpenPath(path));
        }
        view::draw(self, ui, &mut actions);
        dialogs::draw(self, &ctx, &mut actions);
        for action in actions {
            self.apply(action, notify.clone());
        }
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    pub(crate) fn take_focus_filter(&mut self) -> bool {
        std::mem::take(&mut self.focus_filter)
    }

    pub(crate) fn picker(&self) -> &dyn Picker {
        self.picker.as_ref()
    }
}

fn with_password(command: Command, password: Option<Password>) -> Command {
    match command {
        Command::List(p) => Command::List(ListParams { password, ..p }),
        Command::Test(p) => Command::Test(ListParams { password, ..p }),
        Command::Extract(p) => Command::Extract(ExtractParams { password, ..p }),
        Command::Add(p) => Command::Add(AddParams { password, ..p }),
        Command::Remove(p) => Command::Remove(RemoveParams { password, ..p }),
        Command::Preview(p) => Command::Preview(PreviewParams { password, ..p }),
        Command::Create(p) => Command::Create(p),
    }
}

/// Human-readable size (binary units), with the decimal separator of `lang`.
pub fn human_size(lang: Lang, bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let text = if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS.get(unit).copied().unwrap_or("B")) };
    if lang == Lang::It { text.replace('.', ",") } else { text }
}
