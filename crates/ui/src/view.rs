// SPDX-FileCopyrightText: 2026 Hacking Labs APS
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Main window: archive commands, navigation, file table and job status.
use crate::artwork::{self, INK, Icon, MINT, icon};
use crate::theme::{ThemeChoice, tokens};
use crate::{Action, StatusKind, ZipCraftApp, human_size};
use egui::{Align, Button, Color32, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};
use std::sync::atomic::Ordering;
use zipcraft_engine::tree::Node;
use zipcraft_engine::{CommandId, EntryKind};
use zipcraft_i18n::{Key, Lang, trf};

fn preferences(app: &ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let (label, glyph) = match app.theme {
        ThemeChoice::Light => (Key::ThemeDark, Icon::Moon),
        ThemeChoice::Dark => (Key::ThemeLight, Icon::Sun),
    };
    let theme = format!("{}: {}", app.t(Key::MenuTheme), app.t(label));
    let white = Color32::WHITE;
    let small = ui.available_width() < 375.;
    let v = ui.visuals_mut();
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(39, 53, 88);
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(59, 76, 122);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(67, 79, 131);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if ui
            .add(Button::new((RichText::new(app.t(Key::MenuAbout)).size(if small { 13. } else { 14.5 }).color(white), icon(Icon::Info, MINT, 17.))))
            .on_hover_text("F1")
            .clicked()
        {
            actions.push(Action::About);
        }
        if ui.add(Button::new((RichText::new(theme).size(if small { 13. } else { 14.5 }).color(white), icon(glyph, MINT, 17.)))).clicked() {
            actions.push(Action::ToggleTheme);
        }
        egui::ComboBox::from_id_salt("language")
            .width(if small { 82. } else { 97. })
            .selected_text(RichText::new(app.lang.native_name()).color(white))
            .icon(|ui, rect, _, _| {
                let c = rect.center();
                ui.painter().add(egui::Shape::line(vec![c + vec2(-4., -2.), c + vec2(0., 2.), c + vec2(4., -2.)], Stroke::new(1.7, MINT)));
            })
            .show_ui(ui, |ui| {
                for lang in Lang::ALL {
                    if ui.selectable_label(app.lang == lang, lang.native_name()).clicked() {
                        actions.push(Action::SetLang(lang));
                    }
                }
            })
            .response
            .on_hover_text(app.t(Key::MenuLanguage));
    });
}

fn file_actions(app: &ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>, home: bool) {
    let p = app.theme.palette();
    let (fill, fg, secondary, border, h, w) = if home {
        (p.accent, p.on_accent, p.text, p.border, 46., 166.)
    } else {
        (MINT, INK, Color32::WHITE, Color32::from_rgb(77, 94, 137), 34., 0.)
    };
    let make = |kind, key, c| {
        Button::new((icon(kind, c, 19.), RichText::new(app.t(key)).size(if home { 16. } else { 14. }).color(c))).min_size(vec2(w, h)).gap(9.)
    };
    if ui.add_enabled(app.job.is_none(), make(Icon::Open, Key::MenuOpen, fg).fill(fill)).on_hover_text("Ctrl+O").clicked() {
        actions.push(Action::OpenDialog);
    }
    let new = make(Icon::Plus, Key::MenuNew, secondary).fill(if home { p.surface } else { INK }).stroke(Stroke::new(1., border));
    if ui.add_enabled(app.can(CommandId::Create).is_ok(), new).on_hover_text("Ctrl+N").clicked() {
        actions.push(Action::NewDialog);
    }
}

fn header(app: &ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let wide = ui.available_width() >= 860.;
    let open = app.archive.is_some();
    egui::Panel::top("brand").show_separator_line(false).frame(Frame::new().fill(INK).inner_margin(Margin::symmetric(20, 14))).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_height(36.);
            if !wide {
                ui.spacing_mut().button_padding.x = 6.;
                ui.spacing_mut().item_spacing.x = 5.;
            }
            ui.add(egui::WidgetAtom::new(icon(Icon::Logo, MINT, 35.)));
            ui.label(RichText::new("ZipCraft").size(25.).color(Color32::WHITE).strong());
            if wide || open {
                ui.add_space(if wide { 12. } else { 2. });
                if open {
                    file_actions(app, ui, actions, false);
                } else {
                    ui.label(RichText::new(app.t(Key::AppTagline)).color(Color32::from_rgb(179, 197, 228)).size(14.));
                }
            }
            preferences(app, ui, actions);
        });
    });
}

fn toolbar(app: &ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let p = app.theme.palette();
    let target = app.selected.first().cloned().unwrap_or_default();
    let items = [
        (Icon::Extract, CommandId::Extract, Key::MenuExtractAll, "Ctrl+E", Action::ExtractDialog { selection_only: false }),
        (Icon::Pick, CommandId::Extract, Key::MenuExtractSelected, "Ctrl+Shift+E", Action::ExtractDialog { selection_only: true }),
        (Icon::Verify, CommandId::Test, Key::MenuTest, "Ctrl+T", Action::Test),
        (Icon::Preview, CommandId::Preview, Key::MenuPreview, "Enter", Action::Preview(target)),
        (Icon::Plus, CommandId::Add, Key::MenuAdd, "Ctrl+Shift+A", Action::AddDialog),
        (Icon::Trash, CommandId::Remove, Key::MenuRemove, "Del", Action::RemoveSelected),
    ];
    let situation = app.situation();
    let compact = ui.available_width() < 835.;
    ui.spacing_mut().button_padding = vec2(if compact { 5. } else { 12. }, 7.);
    ui.spacing_mut().item_spacing.x = if compact { 2. } else { 9. };
    ui.horizontal_wrapped(|ui| {
        for (index, (glyph, cmd, key, shortcut, action)) in items.into_iter().enumerate() {
            if index == 2 || index == 4 {
                ui.separator();
            }
            let available = zipcraft_engine::availability(cmd, &situation);
            let reason = if index == 1 && available.is_ok() && app.selected.is_empty() {
                Some(app.t(Key::UnavailableNothingSelected))
            } else {
                available.err().map(|r| app.unavailable_text(r))
            };
            let color = match cmd {
                CommandId::Remove => p.danger,
                CommandId::Test => p.success,
                _ => p.accent,
            };
            let text = RichText::new(app.t(key)).size(if compact { 13. } else { 14.5 });
            let b = Button::new((icon(glyph, color, 18.), text)).gap(6.).frame_when_inactive(false);
            let response = ui.add_enabled(reason.is_none(), b);
            if let Some(message) = reason {
                response.on_disabled_hover_text(message);
            } else if response.on_hover_text(shortcut).clicked() {
                actions.push(action);
            }
        }
    });
}

fn welcome(app: &ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let p = app.theme.palette();
    let bounds = ui.available_rect_before_wrap();
    let hover = app.job.is_none() && app.dialog.is_none() && ui.input(|i| !i.raw.hovered_files.is_empty());
    let height = (bounds.height() - 154.).clamp(72., 214.);
    let extra = (bounds.height() - height - 150.).max(0.);
    if hover {
        ui.painter().rect_filled(bounds, 16, p.selection);
        ui.painter().rect_stroke(bounds, 16, Stroke::new(2., p.accent), egui::StrokeKind::Inside);
    }
    ui.vertical_centered(|ui| {
        ui.add_space(extra * 0.43);
        artwork::illustration(ui, height, p);
        ui.add_space(4.);
        ui.label(RichText::new(app.t(Key::DropTitle)).size(if height < 125. { 24. } else { 32. }).strong().color(p.text));
        ui.label(RichText::new(app.t(Key::NoArchiveHint)).size(15.5).color(p.text_weak));
        ui.add_space(16.);
        ui.allocate_ui_with_layout(vec2(344., 46.), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 12.;
            file_actions(app, ui, actions, true);
        });
    });
}

fn folder_tree(app: &ZipCraftApp, ui: &mut Ui, node: &Node, path: &mut Vec<String>, actions: &mut Vec<Action>) {
    for (name, child) in &node.folders {
        path.push(name.clone());
        let current = app.folder == *path;
        let id = ui.make_persistent_id(("tree", path.join("/")));
        let open = app.folder.starts_with(path);
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open)
            .show_header(ui, |ui| {
                if ui.add(Button::selectable(current, (icon(Icon::Folder, app.theme.palette().accent, 17.), name.as_str())).truncate()).clicked() {
                    actions.push(Action::EnterFolder(path.clone()));
                }
            })
            .body(|ui| folder_tree(app, ui, child, path, actions));
        path.pop();
    }
}

fn status_bar(app: &ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if let Some(job) = &app.job {
            let current = job.progress.current.lock().map(|c| c.clone()).unwrap_or_default();
            let bytes = job.progress.bytes.load(Ordering::Relaxed);
            ui.label(trf(app.lang, Key::Busy, &[job.id.as_str()]));
            match job.progress.fraction() {
                Some(fraction) => {
                    let percent = format!("{:.0} %", fraction * 100.0);
                    ui.add(egui::ProgressBar::new(fraction).desired_width(tokens::PROGRESS_WIDTH).text(percent));
                }
                None => {
                    ui.spinner();
                }
            }
            ui.add_sized(
                vec2((ui.available_width() - 140.).clamp(75., 320.), 24.),
                egui::Label::new(RichText::new(format!("{} · {current}", human_size(app.lang, bytes))).small()).truncate(),
            );
            if ui.button(app.t(Key::Cancel)).on_hover_text("Esc").clicked() {
                actions.push(Action::CancelJob);
            }
        } else {
            let p = app.theme.palette();
            let color = match app.status.kind {
                StatusKind::Info => p.text,
                StatusKind::Success => p.success,
                StatusKind::Error => p.danger,
            };
            let msg = if app.archive.is_none() && app.status.kind == StatusKind::Info { app.t(Key::NoArchive) } else { app.status.text.as_str() };
            let (dot, _) = ui.allocate_exact_size(vec2(10., 12.), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4., if app.status.kind == StatusKind::Info { p.accent } else { color });
            let width = (ui.available_width() - 244.).max(60.);
            cell(ui, width, false, egui::Label::new(RichText::new(msg).size(13.).color(color)).truncate()).on_hover_text(msg);
        }
        if app.job.is_some() {
            return;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(a) = &app.archive {
                let selected = app.selected.len();
                ui.label(if selected == 1 {
                    app.t(Key::OneSelected).to_owned()
                } else {
                    trf(app.lang, Key::SelectedCount, &[&selected.to_string()])
                });
                ui.separator();
                ui.label(RichText::new(trf(app.lang, Key::EntriesCount, &[&a.entries.len().to_string()])).color(app.theme.palette().text_weak));
            } else {
                ui.label(RichText::new(app.t(Key::DevelopedBy)).color(app.theme.palette().text_weak).size(13.));
            }
        });
    });
}

/// A fixed-width cell with the given alignment.
fn cell(ui: &mut Ui, width: f32, right: bool, widget: impl egui::Widget) -> egui::Response {
    let layout = if right { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
    ui.allocate_ui_with_layout(egui::vec2(width, tokens::ROW_HEIGHT), layout, |ui| {
        ui.set_min_width(width);
        ui.add(widget)
    })
    .inner
}

fn navigation(app: &mut ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let p = app.theme.palette();
    let w = ui.available_width();
    let compact = w < 730.;
    ui.horizontal(|ui| {
        let up_enabled = !app.folder.is_empty() && app.filter.trim().is_empty();
        if ui.add_enabled(up_enabled, Button::new(app.t(Key::Up))).on_hover_text("Backspace").clicked() {
            actions.push(Action::Up);
        }
        let location = if app.folder.is_empty() { app.t(Key::AllEntries).to_owned() } else { format!("/{}", app.folder.join("/")) };
        cell(ui, (w - 610.).max(65.), false, egui::Label::new(RichText::new(&location).color(p.text_weak)).truncate()).on_hover_text(location);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !compact {
                select_buttons(app, ui, actions);
            }
            let hint = app.t(Key::FilterHint);
            let search =
                ui.add(egui::TextEdit::singleline(&mut app.filter).hint_text(hint).desired_width((ui.available_width() - 80.).clamp(90., 245.)));
            if app.take_focus_filter() {
                search.request_focus();
            }
            let label = ui.label(app.t(Key::Filter));
            ui.add(egui::WidgetAtom::new(icon(Icon::Search, p.accent, 16.)));
            search.labelled_by(label.id).on_hover_text("Ctrl+F");
        });
    });
    if compact {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| select_buttons(app, ui, actions));
        });
    }
}
fn select_buttons(app: &ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    if ui.button(app.t(Key::SelectNone)).clicked() {
        actions.push(Action::SelectNone);
    }
    if ui.button(app.t(Key::SelectAll)).on_hover_text("Ctrl+A").clicked() {
        actions.push(Action::SelectAll);
    }
}

fn entry_list(app: &mut ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    navigation(app, ui, actions);
    ui.add_space(6.);
    let rows = app.rows();
    let lang = app.lang;
    let palette = app.theme.palette();
    let w = ui.available_width();
    let date = w >= 585.;
    let show_packed = w >= 410.;
    let name_width = (w - 126. - if show_packed { 112. } else { 0. } - if date { 169. } else { 0. }).max(85.);
    let label = |key| egui::Label::new(RichText::new(app.t(key)).size(13.5).color(palette.text_weak).strong());
    ui.spacing_mut().item_spacing.y = 0.;
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, vec2(w, tokens::ROW_HEIGHT)), 7, palette.background);
    ui.horizontal(|ui| {
        ui.add_space(10.);
        cell(ui, name_width - 10., false, label(Key::ColName));
        cell(ui, 102., true, label(Key::ColSize));
        if show_packed {
            cell(ui, 104., true, label(Key::ColPacked));
        }
        if date {
            ui.add_space(15.);
            cell(ui, 138., false, label(Key::ColModified));
        }
    });
    if rows.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(34.);
            ui.label(RichText::new(app.t(if app.filter.trim().is_empty() { Key::EmptyFolder } else { Key::NoResults })).color(palette.text_weak));
        });
    }
    let cursor = app.cursor.min(rows.len().saturating_sub(1));
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, tokens::ROW_HEIGHT, rows.len(), |ui, range| {
        for index in range {
            let Some(row) = rows.get(index) else { continue };
            let selected = app.selected.contains(&row.name);
            let r = egui::Rect::from_min_size(ui.available_rect_before_wrap().min, vec2(ui.available_width(), tokens::ROW_HEIGHT));
            if selected || ui.rect_contains_pointer(r) {
                ui.painter().rect_filled(r, 6, if selected { palette.selection } else { palette.background });
            }
            if index == cursor && app.dialog.is_none() {
                ui.painter().rect_filled(egui::Rect::from_min_size(r.min + vec2(0., 6.), vec2(3., 24.)), 2, palette.accent);
            }
            ui.horizontal(|ui| {
                let marker = match row.kind {
                    EntryKind::Symlink => " (link)",
                    EntryKind::Other => " (!)",
                    EntryKind::File if row.encrypted => " *",
                    _ => "",
                };
                let glyph = if row.folder { Icon::Folder } else { Icon::File };
                let text = RichText::new(format!("{}{marker}", row.label)).size(15.);
                let name = Button::selectable(selected, (icon(glyph, artwork::file_color(&row.label), 20.), text, egui::Atom::grow()))
                    .truncate()
                    .frame_when_inactive(false)
                    .gap(9.);
                let response = cell(ui, name_width, false, name).on_hover_text(&row.label);
                let mut details = r;
                details.set_left(r.left() + name_width);
                let extra = ui.interact(details, ui.make_persistent_id(("details", index)), Sense::click());
                let response = response.union(extra);
                if response.double_clicked() {
                    if row.folder {
                        actions.push(Action::EnterFolder(row.name.split('/').map(str::to_owned).collect()));
                    } else if row.kind == EntryKind::File {
                        actions.push(Action::Preview(row.name.clone()));
                    }
                } else if response.clicked() {
                    app.cursor = index;
                    let toggle = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                    actions.push(Action::Click { name: row.name.clone(), toggle });
                }
                let secondary = |s: String| egui::Label::new(RichText::new(s).size(14.).color(palette.text_weak)).truncate();
                cell(ui, 102., true, egui::Label::new(human_size(lang, row.size)).truncate());
                if show_packed {
                    let packed = row.packed.map(|p| human_size(lang, p)).unwrap_or_else(|| String::from("—"));
                    cell(ui, 104., true, secondary(packed));
                }
                if date {
                    ui.add_space(15.);
                    cell(ui, 138., false, secondary(row.modified.clone().unwrap_or_default()));
                }
            });
        }
    });
}

pub fn draw(app: &mut ZipCraftApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let p = app.theme.palette();
    header(app, ui, actions);
    egui::Panel::bottom("status")
        .frame(Frame::new().fill(p.panel).inner_margin(Margin::symmetric(18, 2)))
        .show(ui, |ui| status_bar(app, ui, actions));
    let tools = if app.archive.is_some() { egui::Panel::top("tools") } else { egui::Panel::bottom("idle-tools") };
    tools.frame(Frame::new().fill(p.surface).inner_margin(Margin::symmetric(14, 8))).show(ui, |ui| toolbar(app, ui, actions));
    if let Some(archive) = &app.archive {
        let max = (ui.available_width() * 0.32).clamp(180., 390.);
        egui::Panel::left("structure")
            .resizable(true)
            .default_size(226.)
            .size_range(168.0..=max)
            .frame(Frame::new().fill(p.panel).inner_margin(Margin::symmetric(14, 18)))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let name = archive.path.file_name().unwrap_or_default().to_string_lossy();
                let short = ui.available_height() < 300.;
                if !short {
                    Frame::new().fill(INK).corner_radius(12).inner_margin(12).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add(egui::WidgetAtom::new(icon(Icon::Logo, MINT, 24.)));
                            ui.label(RichText::new(archive.format.id().to_uppercase()).monospace().color(MINT).strong());
                        });
                        ui.add_space(3.);
                        ui.add(egui::Label::new(RichText::new(name.as_ref()).size(16.).color(Color32::WHITE)).truncate())
                            .on_hover_text(archive.path.display().to_string());
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                human_size(app.lang, archive.tree.size),
                                trf(app.lang, Key::EntriesCount, &[&archive.entries.len().to_string()])
                            ))
                            .color(Color32::from_rgb(193, 207, 239))
                            .size(13.),
                        );
                    });
                    ui.add_space(12.);
                } else {
                    ui.add(egui::Label::new(RichText::new(name.as_ref()).size(19.).strong()).truncate())
                        .on_hover_text(archive.path.display().to_string());
                    ui.separator();
                }
                ui.label(RichText::new(app.t(Key::Structure).to_uppercase()).size(12.).color(p.text_weak));
                egui::ScrollArea::both().show(ui, |ui| {
                    if ui
                        .add(Button::selectable(
                            app.folder.is_empty(),
                            (icon(Icon::Folder, p.accent, 18.), app.t(Key::AllEntries), egui::Atom::grow()),
                        ))
                        .clicked()
                    {
                        actions.push(Action::EnterFolder(Vec::new()));
                    }
                    folder_tree(app, ui, &archive.tree, &mut Vec::new(), actions);
                });
            });
    }
    let open = app.archive.is_some();
    egui::CentralPanel::default().frame(Frame::new().fill(if open { p.surface } else { p.background }).inner_margin(16)).show(ui, |ui| {
        if open {
            entry_list(app, ui, actions);
        } else {
            welcome(app, ui, actions);
        }
    });
}
