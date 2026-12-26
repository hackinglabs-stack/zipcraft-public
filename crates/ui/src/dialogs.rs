// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Modal dialogs: password, new archive, extract, add, remove, preview, about.

use std::path::PathBuf;

use egui::{Id, Modal, RichText, Ui};
use zipcraft_engine::ArchiveFormat;
use zipcraft_i18n::{Key, Lang, tr, trf};

use crate::theme::tokens;
use crate::{Action, Dialog, ZipCraftApp};

fn buttons(ui: &mut Ui, lang: Lang, ok: Key, ok_enabled: bool, actions: &mut Vec<Action>, submit: Action) {
    ui.add_space(tokens::SPACE_M);
    ui.horizontal(|ui| {
        let p = if ui.visuals().dark_mode { crate::theme::DARK } else { crate::theme::LIGHT };
        let primary = if matches!(ok, Key::RemoveRun) { p.danger } else { p.accent };
        let button = egui::Button::new(RichText::new(tr(lang, ok)).color(p.on_accent)).fill(primary).min_size(egui::vec2(105., 34.));
        if ui.add_enabled(ok_enabled, button).clicked() {
            actions.push(submit);
        }
        if ui.button(tr(lang, Key::Cancel)).on_hover_text("Esc").clicked() {
            actions.push(Action::CloseDialog);
        }
    });
}

fn title(ui: &mut Ui, label: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::WidgetAtom::new(crate::artwork::icon(crate::artwork::Icon::Logo, crate::artwork::MINT, 26.)));
        ui.add(egui::Label::new(RichText::new(label).heading().strong()).truncate());
    });
    ui.add_space(4.);
    ui.separator();
    ui.add_space(4.);
}

fn path_field(ui: &mut Ui, label: &str, value: &mut String, placeholder: &str) -> egui::Response {
    let label = ui.label(label);
    ui.add(egui::TextEdit::singleline(value).hint_text(placeholder).desired_width((ui.available_width() - 136.).clamp(125., 360.)))
        .labelled_by(label.id)
}

fn source_list(ui: &mut Ui, lang: Lang, sources: &mut Vec<PathBuf>, input: &mut String, picker: &dyn crate::picker::Picker) {
    ui.label(tr(lang, Key::CreateSources));
    let mut remove = None;
    egui::ScrollArea::vertical().max_height(140.0).id_salt("sources").show(ui, |ui| {
        for (i, s) in sources.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button(tr(lang, Key::Remove)).clicked() {
                    remove = Some(i);
                }
                ui.label(RichText::new(s.display().to_string()).monospace());
            });
        }
    });
    if let Some(i) = remove {
        sources.remove(i);
    }
    ui.horizontal(|ui| {
        let response = ui.add(egui::TextEdit::singleline(input).hint_text(tr(lang, Key::PathPlaceholder)).desired_width(260.0));
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !input.trim().is_empty() {
            sources.push(PathBuf::from(input.trim()));
            input.clear();
        }
        if ui.button(tr(lang, Key::CreateAddFiles)).clicked() {
            sources.extend(picker.files());
        }
        if ui.button(tr(lang, Key::CreateAddFolder)).clicked()
            && let Some(folder) = picker.folder()
        {
            sources.push(folder);
        }
    });
}

/// Draws the open dialog, if any.
pub fn draw(app: &mut ZipCraftApp, ctx: &egui::Context, actions: &mut Vec<Action>) {
    let lang = app.lang;
    let Some(mut dialog) = app.dialog.take() else { return };
    let picker = app.picker();
    let p = app.theme.palette();
    let frame = egui::Frame::window(&ctx.global_style()).inner_margin(20).corner_radius(15).fill(p.surface);
    let response = Modal::new(Id::unique("zipcraft-dialog"))
        .frame(frame)
        .backdrop_color(egui::Color32::from_rgba_unmultiplied(10, 18, 40, 120))
        .show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.set_max_height((ctx.content_rect().height() - 76.).max(160.));
            egui::ScrollArea::vertical().id_salt(std::mem::discriminant(&dialog)).show(ui, |ui| match &mut dialog {
                Dialog::Password { input, show, .. } => {
                    title(ui, tr(lang, Key::PasswordTitle));
                    let prompt = ui.label(tr(lang, Key::PasswordPrompt));
                    let field = ui.add(egui::TextEdit::singleline(input).password(!*show).desired_width(320.0)).labelled_by(prompt.id);
                    field.request_focus();
                    ui.checkbox(show, tr(lang, Key::ShowPassword));
                    ui.label(RichText::new(tr(lang, Key::PasswordNotStored)).small());
                    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        actions.push(Action::SubmitPassword);
                    }
                    buttons(ui, lang, Key::Ok, !input.is_empty(), actions, Action::SubmitPassword);
                }
                Dialog::Create(form) => {
                    title(ui, tr(lang, Key::CreateTitle));
                    source_list(ui, lang, &mut form.sources, &mut form.source_input, picker);
                    ui.add_space(tokens::SPACE_S);
                    ui.horizontal(|ui| {
                        ui.label(tr(lang, Key::CreateFormat));
                        let current = form.format.unwrap_or(ArchiveFormat::Zip);
                        for f in [ArchiveFormat::Zip, ArchiveFormat::SevenZip] {
                            if ui.radio(current == f, f.id().to_uppercase()).clicked() {
                                form.format = Some(f);
                            }
                        }
                    });
                    ui.add(egui::Slider::new(&mut form.level, 0..=9).text(tr(lang, Key::CreateLevel)));
                    ui.label(RichText::new(tr(lang, Key::CreateLevelHint)).small());
                    let zip = form.format.unwrap_or(ArchiveFormat::Zip) == ArchiveFormat::Zip;
                    ui.add_enabled_ui(zip, |ui| {
                        let label = ui.label(tr(lang, Key::CreatePassword));
                        ui.add(egui::TextEdit::singleline(&mut form.password).password(true).desired_width(320.0)).labelled_by(label.id);
                    });
                    if !zip {
                        form.password.clear();
                    }
                    ui.add_space(tokens::SPACE_S);
                    ui.horizontal(|ui| {
                        path_field(ui, tr(lang, Key::CreateDestination), &mut form.output, "archive.zip");
                        if ui.button(tr(lang, Key::CreateChooseDestination)).clicked()
                            && let Some(path) = picker.save_archive("archive.zip")
                        {
                            form.output = path.display().to_string();
                        }
                    });
                    ui.checkbox(&mut form.overwrite, tr(lang, Key::CreateOverwrite));
                    let ready = !form.output.trim().is_empty() && (!form.sources.is_empty() || !form.source_input.trim().is_empty());
                    buttons(ui, lang, Key::CreateRun, ready, actions, Action::SubmitCreate);
                }
                Dialog::Extract(form) => {
                    title(ui, tr(lang, if form.selection_only { Key::MenuExtractSelected } else { Key::ExtractTitle }));
                    ui.horizontal(|ui| {
                        path_field(ui, tr(lang, Key::ExtractDestination), &mut form.destination, tr(lang, Key::PathPlaceholder));
                        if ui.button(tr(lang, Key::ExtractChoose)).clicked()
                            && let Some(path) = picker.folder()
                        {
                            form.destination = path.display().to_string();
                        }
                    });
                    path_field(ui, tr(lang, Key::ExtractSubfolder), &mut form.subfolder, "");
                    ui.add_space(tokens::SPACE_S);
                    ui.label(tr(lang, Key::ExtractConflicts));
                    ui.radio_value(&mut form.replace, false, tr(lang, Key::ExtractSkip));
                    ui.radio_value(&mut form.replace, true, tr(lang, Key::ExtractReplace));
                    let ready = !form.destination.trim().is_empty();
                    buttons(ui, lang, Key::ExtractRun, ready, actions, Action::SubmitExtract);
                }
                Dialog::Add(form) => {
                    title(ui, tr(lang, Key::AddTitle));
                    source_list(ui, lang, &mut form.sources, &mut form.source_input, picker);
                    path_field(ui, tr(lang, Key::AddInto), &mut form.into, "");
                    ui.label(tr(lang, Key::ExtractConflicts));
                    ui.radio_value(&mut form.replace, false, tr(lang, Key::ExtractSkip));
                    ui.radio_value(&mut form.replace, true, tr(lang, Key::ExtractReplace));
                    let ready = !form.sources.is_empty() || !form.source_input.trim().is_empty();
                    buttons(ui, lang, Key::AddRun, ready, actions, Action::SubmitAdd);
                }
                Dialog::ConfirmRemove(entries) => {
                    title(ui, tr(lang, Key::MenuRemove));
                    ui.label(trf(lang, Key::RemoveConfirm, &[&entries.len().to_string()]));
                    egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                        for e in entries.iter() {
                            ui.label(RichText::new(e).monospace());
                        }
                    });
                    buttons(ui, lang, Key::RemoveRun, true, actions, Action::ConfirmRemove);
                }
                Dialog::Preview(preview) => {
                    title(ui, &trf(lang, Key::PreviewTitle, &[&preview.name]));
                    if preview.binary {
                        ui.label(tr(lang, Key::ResBinary));
                    } else {
                        if preview.truncated {
                            ui.label(RichText::new(tr(lang, Key::ResTruncated)).small());
                        }
                        egui::ScrollArea::both().max_height(420.0).show(ui, |ui| {
                            let mut text = preview.text.as_str();
                            ui.add(egui::TextEdit::multiline(&mut text).code_editor().desired_width(520.0));
                        });
                    }
                    ui.add_space(tokens::SPACE_S);
                    if ui.button(tr(lang, Key::Close)).clicked() {
                        actions.push(Action::CloseDialog);
                    }
                }
                Dialog::About => {
                    title(ui, tr(lang, Key::AboutTitle));
                    ui.label(RichText::new(format!("ZipCraft {}", env!("CARGO_PKG_VERSION"))).strong());
                    ui.label(tr(lang, Key::AppTagline));
                    ui.label(RichText::new(tr(lang, Key::DevelopedBy)).strong());
                    ui.add_space(tokens::SPACE_S);
                    ui.label(tr(lang, Key::AboutBody));
                    ui.label(tr(lang, Key::AboutNotAffiliated));
                    ui.label(RichText::new(tr(lang, Key::AboutLicence)).small());
                    ui.add_space(tokens::SPACE_S);
                    ui.label(RichText::new(tr(lang, Key::ShortcutsTitle)).strong());
                    ui.label(RichText::new(SHORTCUTS).monospace().small());
                    ui.add_space(tokens::SPACE_S);
                    if ui.button(tr(lang, Key::Close)).clicked() {
                        actions.push(Action::CloseDialog);
                    }
                }
            });
        });
    if response.should_close() && !actions.contains(&Action::CloseDialog) {
        actions.push(Action::CloseDialog);
    }
    if app.dialog.is_none() {
        app.dialog = Some(dialog);
    }
}

const SHORTCUTS: &str = "Ctrl+O  open        Ctrl+N  new\nCtrl+E  extract all Ctrl+Shift+E  extract selection\nCtrl+T  test        Ctrl+Shift+A  add\nDel     remove      Ctrl+F  filter   Ctrl+A  select all\nUp/Down move        Space   select   Enter   open/preview\nBackspace  up       F1  about       Esc  cancel/close";
