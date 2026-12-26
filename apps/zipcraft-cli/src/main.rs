// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Entry point of `zipcraft-cli`. All logic lives in the library.

use std::io::{self, IsTerminal, Write};

use zipcraft_engine::CancelToken;

fn main() {
    let cancel = CancelToken::new();
    let handler = cancel.clone();
    // Ctrl+C asks the running operation to stop; it cleans up and exits 130.
    if ctrlc::set_handler(move || handler.cancel()).is_err() {
        eprintln!("zipcraft-cli: Ctrl+C handler unavailable; interruption will not clean up");
    }
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut out = io::stdout().lock();
    let mut err = io::stderr().lock();
    let ask = || rpassword::prompt_password("Password: ");
    let terminal = io::stdin().is_terminal();
    let code = {
        let mut streams =
            zipcraft_cli::Io { stdin: &mut input, out: &mut out, err: &mut err, ask_password: if terminal { Some(&ask) } else { None } };
        zipcraft_cli::run(std::env::args_os().collect(), &mut streams, &cancel)
    };
    let _ = out.flush();
    let _ = err.flush();
    std::process::exit(code);
}
