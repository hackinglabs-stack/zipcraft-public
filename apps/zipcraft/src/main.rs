// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! ZipCraft desktop application: an eframe window around `zipcraft-ui`.
//!
//! Usage: `zipcraft [ARCHIVE]` — opens ARCHIVE at start-up if given.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod icon;

use std::path::PathBuf;

use zipcraft_ui::picker::Picker;
use zipcraft_ui::{Action, Lang, ZipCraftApp};

/// Native file dialogs (XDG portal on Linux, common dialogs on Windows).
struct RfdPicker;

const ARCHIVE_EXTENSIONS: [&str; 20] =
    ["zip", "7z", "tar", "gz", "tgz", "xz", "txz", "bz2", "tbz2", "zst", "tzst", "lz4", "cpio", "a", "ar", "iso", "cab", "lzh", "lha", "jar"];

impl Picker for RfdPicker {
    fn open_archive(&self) -> Option<PathBuf> {
        rfd::FileDialog::new().add_filter("Archives", &ARCHIVE_EXTENSIONS).add_filter("*", &["*"]).pick_file()
    }
    fn files(&self) -> Vec<PathBuf> {
        rfd::FileDialog::new().pick_files().unwrap_or_default()
    }
    fn folder(&self) -> Option<PathBuf> {
        rfd::FileDialog::new().pick_folder()
    }
    fn save_archive(&self, suggested: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_file_name(suggested).add_filter("ZIP", &["zip"]).add_filter("7Z", &["7z"]).save_file()
    }
}

struct Desktop {
    app: ZipCraftApp,
}

impl eframe::App for Desktop {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.app.ui(ui);
    }
}

/// The window icon (original, drawn in code: `icon.rs`).
fn window_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    egui::IconData { rgba: icon::rgba(SIZE), width: SIZE, height: SIZE }
}

fn build_app() -> ZipCraftApp {
    let mut app = ZipCraftApp::new(Lang::from_env(), Box::new(RfdPicker));
    // Optional start-up theme (also used to produce documentation screenshots).
    if std::env::var("ZIPCRAFT_THEME").is_ok_and(|v| v.eq_ignore_ascii_case("dark")) {
        app.apply(Action::ToggleTheme, || {});
    }
    if let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) {
        app.apply(Action::OpenPath(path), || {});
    }
    app
}

fn run(renderer: eframe::Renderer) -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title("ZipCraft")
        .with_app_id("zipcraft")
        .with_inner_size([1100.0, 700.0])
        .with_min_inner_size([720.0, 440.0])
        .with_icon(window_icon());
    let options = eframe::NativeOptions { viewport, renderer, ..Default::default() };
    eframe::run_native("ZipCraft", options, Box::new(|_cc| Ok(Box::new(Desktop { app: build_app() }))))
}

fn main() -> eframe::Result {
    let first = run(eframe::Renderer::Glow);
    #[cfg(windows)]
    if let Err(error) = &first {
        // No usable OpenGL (some VMs, remote sessions, CI runners): try Direct3D.
        eprintln!("zipcraft: OpenGL renderer failed ({error}); retrying with Direct3D (wgpu)");
        return run(eframe::Renderer::Wgpu);
    }
    if let Err(error) = &first {
        eprintln!("zipcraft: cannot open the window: {error}");
    }
    first
}
