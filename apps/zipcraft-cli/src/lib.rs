// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! `zipcraft-cli`: the ZipCraft engine from the command line.
//!
//! Exit codes: 0 success, 1 failure (including entries refused for safety),
//! 2 usage error, 130 cancelled (Ctrl+C). With `--json`, exactly one JSON
//! document is written to standard output; diagnostics go to standard error.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use serde_json::json;
use zipcraft_engine::select::filter_matches;
use zipcraft_engine::{
    AddParams, ArchiveFormat, CancelToken, Command, CommandId, CompressionLevel, ConflictPolicy, Context, CreateParams, EntryInfo, EntryKind, Error,
    ExtractParams, Limits, ListParams, NoProgress, Outcome, Password, PreviewParams, RemoveParams, Selection, tree,
};
use zipcraft_i18n::{Key, Lang, error_key, tr, trf};

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILURE: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_CANCELLED: i32 = 130;

#[derive(Debug, Parser)]
#[command(name = "zipcraft-cli", version, about = "ZipCraft — ZIP and 7Z archive manager (Developed by Hacking Labs APS)")]
struct Cli {
    /// Print one JSON document on standard output.
    #[arg(long, global = true)]
    json: bool,
    /// Message language: it or en (default: from the environment).
    #[arg(long, global = true, value_name = "LANG")]
    lang: Option<String>,
    /// Read the password from the first line of standard input.
    #[arg(long, global = true, conflicts_with = "ask_password")]
    password_stdin: bool,
    /// Ask for the password on the terminal without echoing it.
    #[arg(long, global = true)]
    ask_password: bool,
    #[command(flatten)]
    limits: LimitArgs,
    #[command(subcommand)]
    command: Sub,
}

/// Extraction limits; unset values keep the defaults (those of ProZipHL).
#[derive(Debug, clap::Args)]
struct LimitArgs {
    /// Most entries an archive may list [default: 1000000].
    #[arg(long, global = true, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
    max_entries: Option<u64>,
    /// Most bytes one extraction may write; suffixes K, M, G, T (powers of 1024) [default: 1T].
    #[arg(long, global = true, value_name = "SIZE", value_parser = parse_size)]
    max_total_size: Option<u64>,
    /// Largest ratio between bytes written and archive size, checked after the first GiB [default: 10000].
    #[arg(long, global = true, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
    max_ratio: Option<u64>,
    /// Free space always left on the destination volume [default: 256M].
    #[arg(long, global = true, value_name = "SIZE", value_parser = parse_size)]
    min_free_space: Option<u64>,
}

impl LimitArgs {
    fn apply(&self, mut limits: Limits) -> Limits {
        limits.max_entries = self.max_entries.unwrap_or(limits.max_entries);
        limits.max_total_bytes = self.max_total_size.unwrap_or(limits.max_total_bytes);
        limits.max_ratio = self.max_ratio.unwrap_or(limits.max_ratio);
        limits.min_free_bytes = self.min_free_space.unwrap_or(limits.min_free_bytes);
        limits
    }
}

/// Parses `123`, `64K`, `512M`, `2G`, `1T` (binary multiples; `KiB`, `MB` and
/// lower case are accepted too).
fn parse_size(text: &str) -> Result<u64, String> {
    let t = text.trim();
    let digits = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let (number, unit) = t.split_at(digits);
    let value: u64 = number.parse().map_err(|_| format!("'{text}' is not a size (examples: 4096, 512M, 2G)"))?;
    let shift = match unit.trim().to_ascii_lowercase().trim_end_matches("ib").trim_end_matches('b') {
        "" => 0,
        "k" => 10,
        "m" => 20,
        "g" => 30,
        "t" => 40,
        _ => return Err(format!("unknown size unit in '{text}' (use K, M, G or T)")),
    };
    value.checked_mul(1u64 << shift).ok_or_else(|| format!("'{text}' is too large"))
}

#[derive(Debug, Subcommand)]
enum Sub {
    /// List the entries of an archive.
    List {
        archive: PathBuf,
        /// Show only entries matching this text or glob (*, ?).
        #[arg(long)]
        filter: Option<String>,
        /// Show the folder structure.
        #[arg(long)]
        tree: bool,
    },
    /// Check the integrity of an archive without writing anything.
    Test { archive: PathBuf },
    /// Extract all entries, or the named entries and folders.
    Extract {
        archive: PathBuf,
        /// Destination folder (created if needed).
        #[arg(short = 'd', long, default_value = ".")]
        destination: PathBuf,
        /// Entry or folder to extract (repeatable). Default: everything.
        #[arg(long = "entry", value_name = "NAME")]
        entries: Vec<String>,
        /// Replace existing files instead of skipping them.
        #[arg(long)]
        overwrite: bool,
    },
    /// Create a new ZIP or 7Z archive.
    Create {
        output: PathBuf,
        #[arg(required = true)]
        sources: Vec<PathBuf>,
        /// zip or 7z (default: from the output extension).
        #[arg(long)]
        format: Option<String>,
        /// Compression level 0-9.
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u8).range(0..=9))]
        level: u8,
        /// Replace the output file if it exists.
        #[arg(long)]
        overwrite: bool,
    },
    /// Add files or folders to a ZIP or 7Z archive.
    Add {
        archive: PathBuf,
        #[arg(required = true)]
        sources: Vec<PathBuf>,
        /// Folder inside the archive that receives the sources.
        #[arg(long, default_value = "")]
        into: String,
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u8).range(0..=9))]
        level: u8,
        /// Replace entries with the same name instead of skipping them.
        #[arg(long)]
        overwrite: bool,
    },
    /// Remove entries (folders with their contents) from a ZIP or 7Z archive.
    Remove {
        archive: PathBuf,
        #[arg(required = true)]
        entries: Vec<String>,
    },
    /// Print the beginning (256 KiB) of a text entry.
    Preview { archive: PathBuf, entry: String },
    /// Show what each format supports.
    Formats,
    /// Show the engine's command identifiers.
    Commands,
}

/// The argument definitions, for generated documentation (manual pages).
pub fn command() -> clap::Command {
    <Cli as clap::CommandFactory>::command()
}

/// Standard streams and the password prompt, injectable for tests.
pub struct Io<'a> {
    pub stdin: &'a mut dyn BufRead,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    /// Asks for a password without echo (terminal only).
    pub ask_password: Option<&'a dyn Fn() -> std::io::Result<String>>,
}

struct Printer<'a, 'b> {
    io: &'a mut Io<'b>,
    lang: Lang,
}

impl Printer<'_, '_> {
    fn out(&mut self, line: &str) {
        let _ = writeln!(self.io.out, "{line}");
    }
    fn err(&mut self, line: &str) {
        let _ = writeln!(self.io.err, "{line}");
    }
    fn t(&self, key: Key) -> &'static str {
        tr(self.lang, key)
    }
}

fn read_password(cli: &Cli, io: &mut Io<'_>) -> Result<Option<Password>, String> {
    if cli.password_stdin {
        let mut line = String::new();
        io.stdin.read_line(&mut line).map_err(|e| format!("cannot read the password from standard input: {e}"))?;
        let value = line.trim_end_matches(['\n', '\r']).to_owned();
        return Ok(Password::new(value));
    }
    if cli.ask_password {
        let ask = io.ask_password.ok_or_else(|| String::from("--ask-password needs a terminal; use --password-stdin"))?;
        return ask().map(Password::new).map_err(|e| format!("cannot read the password: {e}"));
    }
    Ok(None)
}

fn kind_text(lang: Lang, kind: EntryKind) -> &'static str {
    tr(
        lang,
        match kind {
            EntryKind::File => Key::KindFile,
            EntryKind::Directory => Key::KindFolder,
            EntryKind::Symlink => Key::KindLink,
            EntryKind::Other => Key::KindOther,
        },
    )
}

fn build_command(sub: &Sub, password: Option<Password>) -> Result<Command, String> {
    Ok(match sub {
        Sub::List { archive, .. } => Command::List(ListParams { archive: archive.clone(), password }),
        Sub::Test { archive } => Command::Test(ListParams { archive: archive.clone(), password }),
        Sub::Extract { archive, destination, entries, overwrite } => Command::Extract(ExtractParams {
            archive: archive.clone(),
            password,
            destination: destination.clone(),
            selection: if entries.is_empty() { Selection::All } else { Selection::Entries(entries.clone()) },
            policy: if *overwrite { ConflictPolicy::Replace } else { ConflictPolicy::Skip },
        }),
        Sub::Create { output, sources, format, level, overwrite } => {
            let format = match format {
                Some(f) => Some(ArchiveFormat::from_id(f).ok_or_else(|| format!("unknown format '{f}' (use zip or 7z)"))?),
                None => None,
            };
            Command::Create(CreateParams {
                output: output.clone(),
                format,
                sources: sources.clone(),
                level: CompressionLevel::new(*level).unwrap_or_default(),
                password,
                overwrite: *overwrite,
            })
        }
        Sub::Add { archive, sources, into, level, overwrite } => Command::Add(AddParams {
            archive: archive.clone(),
            password,
            sources: sources.clone(),
            prefix: into.clone(),
            level: CompressionLevel::new(*level).unwrap_or_default(),
            policy: if *overwrite { ConflictPolicy::Replace } else { ConflictPolicy::Skip },
        }),
        Sub::Remove { archive, entries } => Command::Remove(RemoveParams { archive: archive.clone(), password, entries: entries.clone() }),
        Sub::Preview { archive, entry } => Command::Preview(PreviewParams { archive: archive.clone(), password, entry: entry.clone() }),
        Sub::Formats | Sub::Commands => return Err(String::from("not an engine command")),
    })
}

fn print_listing(p: &mut Printer<'_, '_>, entries: &[EntryInfo], filter: Option<&str>, show_tree: bool) {
    let shown: Vec<&EntryInfo> = entries.iter().filter(|e| filter.is_none_or(|f| filter_matches(f, e))).collect();
    if show_tree {
        let owned: Vec<EntryInfo> = shown.iter().map(|e| (*e).clone()).collect();
        let root = tree::build(&owned);
        print_node(p, &root, &owned, 0);
        return;
    }
    let header =
        format!("{:<9} {:>14} {:>14} {:<16} {}", p.t(Key::ColKind), p.t(Key::ColSize), p.t(Key::ColPacked), p.t(Key::ColModified), p.t(Key::ColName));
    p.out(&header);
    for e in shown {
        let packed = e.compressed_size.map(|c| c.to_string()).unwrap_or_else(|| String::from("-"));
        let lock = if e.encrypted { " *" } else { "" };
        let line =
            format!("{:<9} {:>14} {:>14} {:<16} {}{}", kind_text(p.lang, e.kind), e.size, packed, e.modified.as_deref().unwrap_or("-"), e.name, lock);
        p.out(&line);
    }
}

fn print_node(p: &mut Printer<'_, '_>, node: &tree::Node, entries: &[EntryInfo], depth: usize) {
    for (name, child) in &node.folders {
        p.out(&format!("{}{name}/", "  ".repeat(depth)));
        print_node(p, child, entries, depth + 1);
    }
    for &i in &node.files {
        if let Some(e) = entries.get(i) {
            let base = e.name.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(&e.name);
            p.out(&format!("{}{base} ({})", "  ".repeat(depth), e.size));
        }
    }
}

fn print_formats(p: &mut Printer<'_, '_>, json: bool) {
    let rows: Vec<_> = ArchiveFormat::ALL.iter().map(|f| (f.id(), f.capabilities())).collect();
    if json {
        let value = json!({"ok": true, "command": "formats", "result": rows.iter().map(|(id, c)| json!({"format": id, "capabilities": c})).collect::<Vec<_>>()});
        p.out(&value.to_string());
        return;
    }
    let lang = p.lang;
    p.out(tr(lang, Key::FormatsHeader));
    let yn = |b: bool| tr(lang, if b { Key::Yes } else { Key::No });
    for (id, c) in rows {
        p.out(&format!("{id:<9} {:<8} {:<10} {:<9} {}/{}", yn(c.read), yn(c.create), yn(c.modify), yn(c.password_read), yn(c.password_create)));
    }
}

fn report_outcome(p: &mut Printer<'_, '_>, sub: &Sub, outcome: &Outcome) -> i32 {
    let lang = p.lang;
    match outcome {
        Outcome::Listing(listing) => {
            if let Sub::List { filter, tree, .. } = sub {
                print_listing(p, &listing.entries, filter.as_deref(), *tree);
            }
            EXIT_OK
        }
        Outcome::Tested(t) => {
            p.out(&trf(lang, Key::ResTestOk, &[&t.files_checked.to_string(), &t.bytes.to_string()]));
            EXIT_OK
        }
        Outcome::Extracted(r) => {
            let dest = match sub {
                Sub::Extract { destination, .. } => destination.display().to_string(),
                _ => String::new(),
            };
            p.out(&trf(lang, Key::ResExtracted, &[&r.files_written.to_string(), &r.bytes_written.to_string(), &dest]));
            if !r.skipped_existing.is_empty() {
                p.err(&trf(lang, Key::ResSkippedExisting, &[&r.skipped_existing.len().to_string()]));
            }
            if r.has_refusals() {
                p.err(&trf(lang, Key::ResRefused, &[&r.refused.len().to_string()]));
                for (name, reason) in &r.refused {
                    p.err(&format!("  {name:?}: {reason}"));
                }
                return EXIT_FAILURE;
            }
            EXIT_OK
        }
        Outcome::Written(w) => {
            p.out(&trf(lang, Key::ResWritten, &[&w.path.display().to_string(), &w.entries.to_string()]));
            if !w.skipped.is_empty() {
                let list: Vec<String> = w.skipped.iter().map(|(n, r)| format!("{n} ({r})")).collect();
                p.err(&trf(lang, Key::ResSkippedSources, &[&list.join(", ")]));
            }
            EXIT_OK
        }
        Outcome::Preview(preview) => {
            if preview.binary {
                p.err(p.t(Key::ResBinary));
                return EXIT_FAILURE;
            }
            let _ = p.io.out.write_all(preview.text.as_bytes());
            if preview.truncated {
                p.err(p.t(Key::ResTruncated));
            }
            EXIT_OK
        }
    }
}

fn outcome_ok(outcome: &Outcome) -> bool {
    match outcome {
        Outcome::Extracted(r) => !r.has_refusals(),
        Outcome::Preview(p) => !p.binary,
        _ => true,
    }
}

fn error_exit(p: &mut Printer<'_, '_>, json: bool, command: &str, error: &Error) -> i32 {
    let code = error.code().as_str();
    if json {
        p.out(&json!({"ok": false, "command": command, "error": {"code": code, "message": error.to_string()}}).to_string());
    } else {
        let summary = tr(p.lang, error_key(code));
        p.err(&format!("zipcraft-cli: {summary}: {error}"));
    }
    if matches!(error, Error::Cancelled) { EXIT_CANCELLED } else { EXIT_FAILURE }
}

/// Runs the CLI with `args` (including the program name) and returns the exit code.
pub fn run(args: Vec<OsString>, io: &mut Io<'_>, cancel: &CancelToken) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let use_stdout = matches!(e.kind(), clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion);
            let target: &mut dyn Write = if use_stdout { &mut *io.out } else { &mut *io.err };
            let _ = write!(target, "{}", e.render());
            return if use_stdout { EXIT_OK } else { EXIT_USAGE };
        }
    };
    let lang = match cli.lang.as_deref() {
        Some(code) => match Lang::from_code(code) {
            Some(l) => l,
            None => {
                let _ = writeln!(io.err, "zipcraft-cli: unknown language '{code}' (use it or en)");
                return EXIT_USAGE;
            }
        },
        None => Lang::from_env(),
    };
    let json = cli.json;
    match cli.command {
        Sub::Formats => {
            print_formats(&mut Printer { io, lang }, json);
            return EXIT_OK;
        }
        Sub::Commands => {
            let ids: Vec<&str> = CommandId::ALL.iter().map(|c| c.as_str()).collect();
            let mut p = Printer { io, lang };
            if json {
                p.out(&json!({"ok": true, "command": "commands", "result": ids}).to_string());
            } else {
                ids.iter().for_each(|id| p.out(id));
            }
            return EXIT_OK;
        }
        _ => {}
    }
    let password = match read_password(&cli, io) {
        Ok(p) => p,
        Err(message) => {
            let _ = writeln!(io.err, "zipcraft-cli: {message}");
            return EXIT_USAGE;
        }
    };
    let command = match build_command(&cli.command, password) {
        Ok(c) => c,
        Err(message) => {
            let _ = writeln!(io.err, "zipcraft-cli: {message}");
            return EXIT_USAGE;
        }
    };
    let id = command.id().as_str();
    let mut ctx = Context::new(cancel, &NoProgress);
    ctx.limits = cli.limits.apply(ctx.limits);
    let mut printer = Printer { io, lang };
    match zipcraft_engine::execute(&command, &ctx) {
        Ok(outcome) if json => {
            let mut value = json!({"ok": outcome_ok(&outcome), "command": id, "result": outcome});
            if let (Sub::List { filter: Some(f), .. }, Outcome::Listing(l)) = (&cli.command, &outcome) {
                let shown: Vec<&EntryInfo> = l.entries.iter().filter(|e| filter_matches(f, e)).collect();
                value["result"]["entries"] = json!(shown);
            }
            printer.out(&value.to_string());
            if outcome_ok(&outcome) { EXIT_OK } else { EXIT_FAILURE }
        }
        Ok(outcome) => report_outcome(&mut printer, &cli.command, &outcome),
        Err(error) => error_exit(&mut printer, json, id, &error),
    }
}
