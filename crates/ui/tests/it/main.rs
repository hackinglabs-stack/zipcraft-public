// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! GUI tests: the same ZIP sequence as the CLI, driven through the egui
//! interface and its accessibility tree (egui_kittest, headless).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use zipcraft_ui::picker::NoPicker;
use zipcraft_ui::theme::{self, ThemeChoice};
use zipcraft_ui::{Action, Dialog, Lang, StatusKind, ZipCraftApp};

fn fixture(root: &Path) -> PathBuf {
    let src = root.join("src");
    fs::create_dir_all(src.join("docs/sub")).unwrap();
    fs::write(src.join("hello.txt"), b"Ciao mondo\n").unwrap();
    fs::write(src.join("docs/a.md"), "# A\n".repeat(100)).unwrap();
    fs::write(src.join("docs/sub/ñ.txt"), "unicode ✓\n").unwrap();
    src
}

fn harness(lang: Lang) -> Harness<'static, ZipCraftApp> {
    Harness::builder()
        .with_size(egui::vec2(1100.0, 720.0))
        .build_ui_state(|ui, app: &mut ZipCraftApp| app.ui(ui), ZipCraftApp::new(lang, Box::new(NoPicker)))
}

/// Steps the UI until no background job runs.
fn settle(h: &mut Harness<'_, ZipCraftApp>) {
    let start = Instant::now();
    loop {
        h.step();
        if h.state().job.is_none() {
            h.step();
            if h.state().job.is_none() {
                break;
            }
        }
        assert!(start.elapsed() < Duration::from_secs(60), "job did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(2);
}

#[test]
fn zip_sequence_through_the_gui() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("gui.zip");
    let mut h = harness(Lang::En);
    h.run_steps(2);
    h.get_by_label("No archive open");

    // Create: open the dialog with the toolbar button, fill it, press Create.
    h.get_by_label("New archive…").click();
    h.run_steps(2);
    match &mut h.state_mut().dialog {
        Some(Dialog::Create(form)) => {
            form.sources = vec![src.join("hello.txt"), src.join("docs")];
            form.output = archive.display().to_string();
        }
        other => panic!("expected create dialog, got {other:?}"),
    }
    h.run_steps(2);
    h.get_by_label("Create").click();
    settle(&mut h);
    assert!(archive.exists(), "status: {:?}", h.state().status);
    let opened = h.state().archive.as_ref().expect("archive opened after creation");
    assert_eq!(opened.entries.len(), 5);

    // Structure and navigation: enter docs from the structure panel, then go up.
    h.get_by_label("docs/");
    h.get_by_label("docs").click();
    h.run_steps(2);
    assert_eq!(h.state().folder, ["docs"]);
    h.get_by_label("sub/");
    h.get_by_label("Up").click();
    h.run_steps(2);
    assert!(h.state().folder.is_empty());

    // Filter.
    h.state_mut().filter = "*.md".into();
    h.run_steps(2);
    assert_eq!(h.state().rows().len(), 1);
    h.get_by_label("docs/a.md");
    h.state_mut().filter.clear();
    h.run_steps(2);

    // Test.
    h.get_by_label("Test").click();
    settle(&mut h);
    assert_eq!(h.state().status.kind, StatusKind::Success);
    assert!(h.state().status.text.contains("3 files checked"), "{:?}", h.state().status);

    // Select one file and extract the selection.
    h.get_by_label("hello.txt").click();
    h.run_steps(2);
    assert_eq!(h.state().selected.iter().cloned().collect::<Vec<_>>(), ["hello.txt"]);
    h.get_by_label("Extract selection…").click();
    h.run_steps(2);
    let sel_dir = tmp.path().join("sel");
    if let Some(Dialog::Extract(form)) = &mut h.state_mut().dialog {
        form.destination = sel_dir.display().to_string();
    } else {
        panic!("expected extract dialog");
    }
    h.run_steps(1);
    h.get_by_label("Extract").click();
    settle(&mut h);
    assert_eq!(fs::read(sel_dir.join("hello.txt")).unwrap(), b"Ciao mondo\n");
    assert!(!sel_dir.join("docs").exists());

    // Extract everything with the keyboard shortcut.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    let all_dir = tmp.path().join("all");
    if let Some(Dialog::Extract(form)) = &mut h.state_mut().dialog {
        assert!(!form.selection_only);
        form.destination = all_dir.display().to_string();
    } else {
        panic!("expected extract dialog");
    }
    h.run_steps(1);
    h.get_by_label("Extract").click();
    settle(&mut h);
    for rel in ["hello.txt", "docs/a.md", "docs/sub/ñ.txt"] {
        assert_eq!(fs::read(all_dir.join(rel)).unwrap(), fs::read(src.join(rel)).unwrap(), "{rel}");
    }

    // Preview the selected text file.
    h.get_by_label("Preview").click();
    settle(&mut h);
    match &h.state().dialog {
        Some(Dialog::Preview(p)) => assert_eq!(p.text, "Ciao mondo\n"),
        other => panic!("expected preview, got {other:?}"),
    }
    h.get_by_label("Close").click();
    h.run_steps(2);

    // Remove with the Delete key and confirm.
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    h.get_by_label("Remove entries").click();
    settle(&mut h);
    let names: Vec<String> = h.state().archive.as_ref().unwrap().entries.iter().map(|e| e.name.clone()).collect();
    assert!(!names.iter().any(|n| n == "hello.txt"), "{names:?}");
    assert_eq!(names.len(), 4);
}

#[test]
fn password_prompt_and_language_and_theme() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("secret.zip");
    // Prepare a protected archive through the engine directly.
    let cancel = zipcraft_engine::CancelToken::new();
    let params = zipcraft_engine::CreateParams {
        output: archive.clone(),
        format: None,
        sources: vec![src.join("hello.txt")],
        level: zipcraft_engine::CompressionLevel::DEFAULT,
        password: zipcraft_engine::Password::new("pw-123".into()),
        overwrite: false,
    };
    zipcraft_engine::execute(&zipcraft_engine::Command::Create(params), &zipcraft_engine::Context::new(&cancel, &zipcraft_engine::NoProgress))
        .unwrap();

    let mut h = harness(Lang::It);
    h.run_steps(2);
    h.get_by_label("Nessun archivio aperto");
    let notify = || {};
    h.state_mut().apply(Action::OpenPath(archive.clone()), notify);
    settle(&mut h);
    h.get_by_label("Estrai tutto…").click();
    h.run_steps(2);
    let out = tmp.path().join("out");
    if let Some(Dialog::Extract(form)) = &mut h.state_mut().dialog {
        form.destination = out.display().to_string();
    }
    h.run_steps(1);
    h.get_by_label("Estrai").click();
    settle(&mut h);
    assert!(matches!(h.state().dialog, Some(Dialog::Password { .. })), "{:?}", h.state().dialog);
    h.get_by_label("Questo archivio è protetto. Inserisci la password:");
    if let Some(Dialog::Password { input, .. }) = &mut h.state_mut().dialog {
        *input = "pw-123".into();
    }
    h.run_steps(1);
    h.get_by_label("OK").click();
    settle(&mut h);
    assert_eq!(fs::read(out.join("hello.txt")).unwrap(), b"Ciao mondo\n");

    // Language switch to English through the state action, then the theme toggle button.
    h.state_mut().apply(Action::SetLang(Lang::En), notify);
    h.run_steps(2);
    h.get_by_label("Open…");
    h.get_by_label("Theme: Dark").click();
    h.run_steps(2);
    assert_eq!(h.state().theme, ThemeChoice::Dark);
}

#[test]
fn disabled_commands_explain_why_and_keyboard_navigation_works() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("k.7z");
    let cancel = zipcraft_engine::CancelToken::new();
    let params = zipcraft_engine::CreateParams {
        output: archive.clone(),
        format: None,
        sources: vec![src.join("docs"), src.join("hello.txt")],
        level: zipcraft_engine::CompressionLevel::DEFAULT,
        password: None,
        overwrite: false,
    };
    zipcraft_engine::execute(&zipcraft_engine::Command::Create(params), &zipcraft_engine::Context::new(&cancel, &zipcraft_engine::NoProgress))
        .unwrap();
    let mut h = harness(Lang::En);
    h.run_steps(2);
    assert!(h.get_by_label("Extract all…").accesskit_node().is_disabled());
    h.state_mut().apply(Action::OpenPath(archive), || {});
    settle(&mut h);
    assert!(!h.get_by_label("Extract all…").accesskit_node().is_disabled());
    assert!(h.get_by_label("Remove").accesskit_node().is_disabled(), "nothing selected yet");

    // Rows: docs/ (folder) then hello.txt. Move down, select with Space, preview with Enter.
    h.key_press(egui::Key::ArrowDown);
    h.key_press(egui::Key::Space);
    h.run_steps(2);
    assert_eq!(h.state().selected.iter().cloned().collect::<Vec<_>>(), ["hello.txt"]);
    assert!(!h.get_by_label("Remove").accesskit_node().is_disabled());
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    assert!(matches!(h.state().dialog, Some(Dialog::Preview(_))));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().dialog.is_none());
    // Enter on a folder opens it, Backspace goes back up.
    h.key_press(egui::Key::ArrowUp);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().folder, ["docs"]);
    h.key_press(egui::Key::Backspace);
    h.run_steps(2);
    assert!(h.state().folder.is_empty());
}

#[test]
fn palettes_meet_wcag_aa_contrast() {
    for choice in [ThemeChoice::Light, ThemeChoice::Dark] {
        let p = choice.palette();
        for (name, fg, bg) in [
            ("text/background", p.text, p.background),
            ("text/panel", p.text, p.panel),
            ("text/surface", p.text, p.surface),
            ("text/selection", p.text, p.selection),
            ("weak/background", p.text_weak, p.background),
            ("weak/panel", p.text_weak, p.panel),
            ("accent/background", p.accent, p.background),
            ("on_accent/accent", p.on_accent, p.accent),
            ("danger/panel", p.danger, p.panel),
            ("success/panel", p.success, p.panel),
        ] {
            let ratio = theme::contrast(fg, bg);
            assert!(ratio >= 4.5, "{choice:?} {name}: {ratio:.2}");
        }
        // Focus ring: non-text contrast 3:1 against panel and background.
        assert!(theme::contrast(p.focus, p.panel) >= 3.0, "{choice:?} focus");
        assert!(theme::contrast(p.focus, p.background) >= 3.0, "{choice:?} focus");
    }
}

#[test]
fn progress_fraction_is_known_only_with_a_total_and_clamped() {
    use zipcraft_engine::Progress;
    let counter = zipcraft_ui::jobs::Counter::default();
    counter.bytes(500);
    assert_eq!(counter.fraction(), None);
    counter.total(2000);
    assert_eq!(counter.fraction(), Some(0.25));
    counter.bytes(5000);
    assert_eq!(counter.fraction(), Some(1.0));
}

#[derive(Debug)]
struct LocalDrop(PathBuf);

impl egui::DroppedFile for LocalDrop {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("Only the filesystem path should be requested".into())
    }
}

#[test]
fn narrow_window_keeps_controls_and_accepts_only_one_drop_outside_dialogs() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture(tmp.path());
    let archive = tmp.path().join("drop.zip");
    let cmd = zipcraft_engine::Command::Create(zipcraft_engine::CreateParams {
        output: archive.clone(),
        format: None,
        sources: vec![src.join("hello.txt")],
        level: zipcraft_engine::CompressionLevel::DEFAULT,
        password: None,
        overwrite: false,
    });
    let cancel = zipcraft_engine::CancelToken::new();
    zipcraft_engine::execute(&cmd, &zipcraft_engine::Context::new(&cancel, &zipcraft_engine::NoProgress)).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(720., 440.))
        .build_ui_state(|ui, app: &mut ZipCraftApp| app.ui(ui), ZipCraftApp::new(Lang::It, Box::new(NoPicker)));
    h.run_steps(3);
    h.get_by_label("Trascina qui un archivio");
    let file: egui::DroppedFileHandle = std::sync::Arc::new(LocalDrop(archive.clone()));
    h.input_mut().dropped_files = vec![file.clone(), file.clone()];
    settle(&mut h);
    assert!(h.state().archive.is_none());
    h.get_by_label("Nuovo archivio…").click();
    h.run_steps(3);
    h.input_mut().dropped_files = vec![file.clone()];
    settle(&mut h);
    assert!(h.state().archive.is_none());
    assert!(matches!(h.state().dialog, Some(Dialog::Create(_))));
    h.state_mut().apply(Action::CloseDialog, || {});
    h.run_steps(2);
    h.input_mut().dropped_files = vec![file];
    settle(&mut h);
    assert_eq!(h.state().archive.as_ref().unwrap().path, archive);
    h.get_by_label("hello.txt").click();
    h.run_steps(2);
    h.get_by_label("1 selezionata");
    h.state_mut().filter = "*.png".into();
    h.run_steps(2);
    h.get_by_label("Nessun risultato per questo filtro");
}
