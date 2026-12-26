// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Manual pages: `zipcraft-cli(1)` and one page per subcommand are generated
//! from the CLI's own argument definitions (clap_mangen), so they cannot drift
//! from `--help`; `zipcraft(1)` for the desktop app is written here.

use std::path::Path;

const GUI_PAGE: &str = r#".TH ZIPCRAFT 1 "" "ZipCraft" "User Commands"
.SH NAME
zipcraft \- offline ZIP and 7Z archive manager (desktop)
.SH SYNOPSIS
.B zipcraft
[\fIARCHIVE\fR]
.SH DESCRIPTION
ZipCraft creates, browses, tests and extracts ZIP and 7Z archives, adds and
removes entries, and reads TAR, TAR.GZ/XZ/BZ2/ZST/LZ4, CPIO, AR, ISO 9660,
CAB, LHA/LZH and single GZ/XZ/BZ2/ZST/LZ4 files.
Extraction is confined to the chosen folder and limited against
decompression bombs and full disks.
ZipCraft makes no network connections and collects no telemetry.
.PP
With an \fIARCHIVE\fR argument the window opens it at start.
.SH ENVIRONMENT
.TP
.B ZIPCRAFT_THEME
\fBdark\fR starts with the dark theme.
.TP
.B LANG, LC_ALL, LC_MESSAGES
Choose the initial language (Italian or English); it can be changed in the
window.
.SH SEE ALSO
.BR zipcraft-cli (1)
.SH AUTHORS
Developed by Hacking Labs APS.
"#;

fn render(command: &clap::Command, dir: &Path, name: &str) -> Result<(), String> {
    let mut buffer = Vec::new();
    clap_mangen::Man::new(command.clone()).render(&mut buffer).map_err(|e| format!("{name}: {e}"))?;
    let path = dir.join(format!("{name}.1"));
    std::fs::write(&path, buffer).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `zipcraft.1`, `zipcraft-cli.1` and `zipcraft-cli-<sub>.1` into `dir`.
pub fn write_all(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let cli = zipcraft_cli::command();
    render(&cli, dir, "zipcraft-cli")?;
    for sub in cli.get_subcommands() {
        let name = format!("zipcraft-cli-{}", sub.get_name());
        let sub = sub.clone().display_name(name.clone()).bin_name(format!("zipcraft-cli {}", sub.get_name()));
        render(&sub, dir, &name)?;
    }
    let gui = dir.join("zipcraft.1");
    std::fs::write(&gui, GUI_PAGE).map_err(|e| format!("{}: {e}", gui.display()))?;
    eprintln!("manual pages written to {}", dir.display());
    Ok(())
}
