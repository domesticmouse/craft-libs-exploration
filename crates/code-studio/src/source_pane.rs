use circuit_core::model::{CircuitDoc, ErcIssue, ErcSeverity, ParseError, SelectionTarget};
use craft_text::find::{FindOptions, FindPattern};
use egui::{Color32, FontId, RichText, ScrollArea, TextEdit, Ui};
use std::collections::{HashMap, HashSet};

pub struct SourcePaneState {
    pub find_query: String,
    pub find_regex: bool,
    pub find_case: bool,
    pub edit_mode: bool,
}

impl Default for SourcePaneState {
    fn default() -> Self {
        Self {
            find_query: String::new(),
            find_regex: false,
            find_case: false,
            edit_mode: false,
        }
    }
}

pub enum SourcePaneAction {
    BufferEdited,
    SaveRequested,
    SelectLine(usize),
}

pub fn show_source_pane(
    ui: &mut Ui,
    pane_state: &mut SourcePaneState,
    buffer: &mut String,
    dirty: bool,
    doc: &CircuitDoc,
    parse_errors: &[ParseError],
    erc_issues: &[ErcIssue],
    selection: &SelectionTarget,
) -> Option<SourcePaneAction> {
    let mut action: Option<SourcePaneAction> = None;
    let selected_line = doc.line_for_selection(selection);

    // Search bar powered by `craft_text::find::FindPattern` + mode toggle
    ui.horizontal(|ui| {
        ui.label(RichText::new("Find (craft-text):").small().color(Color32::from_rgb(160, 175, 195)));
        ui.add(
            TextEdit::singleline(&mut pane_state.find_query)
                .desired_width(170.0)
                .hint_text("e.g. U1D or R[1-8]"),
        );
        ui.checkbox(&mut pane_state.find_regex, "Regex");
        ui.checkbox(&mut pane_state.find_case, "Aa");

        ui.separator();
        let mode_label = if pane_state.edit_mode {
            "Mode: Edit Buffer"
        } else {
            "Mode: Cross-Probe Lines"
        };
        if ui
            .selectable_label(pane_state.edit_mode, mode_label)
            .on_hover_text("Toggle between clickable cross-probe line view and raw text editor")
            .clicked()
        {
            pane_state.edit_mode = !pane_state.edit_mode;
        }
        if dirty && ui.button("Save (⌘S)").clicked() {
            action = Some(SourcePaneAction::SaveRequested);
        }
    });

    // Compile `craft-text` FindPattern
    let mut matching_lines: HashSet<usize> = HashSet::new();
    let mut match_count: usize = 0;
    let mut find_err: Option<String> = None;

    if !pane_state.find_query.is_empty() {
        let opts = FindOptions {
            match_case: pane_state.find_case,
            regex: pane_state.find_regex,
            ..Default::default()
        };
        match FindPattern::compile(&pane_state.find_query, &opts) {
            Ok(pattern) => {
                for (idx, line) in buffer.lines().enumerate() {
                    let hits = pattern.find_all(line, 32);
                    if !hits.is_empty() {
                        matching_lines.insert(idx + 1);
                        match_count += hits.len();
                    }
                }
            }
            Err(err) => {
                find_err = Some(err.to_string());
            }
        }
    }

    if let Some(err) = find_err {
        ui.label(RichText::new(format!("Find error: {err}")).small().color(Color32::from_rgb(245, 110, 110)));
    } else if !pane_state.find_query.is_empty() {
        ui.label(
            RichText::new(format!(
                "{match_count} match(es) across {} line(s)",
                matching_lines.len()
            ))
            .small()
            .color(Color32::from_rgb(138, 198, 255)),
        );
    }

    ui.separator();

    // Build line -> diagnostic marker map
    let mut line_diag: HashMap<usize, (ErcSeverity, String)> = HashMap::new();
    for e in erc_issues {
        line_diag
            .entry(e.line)
            .and_modify(|(sev, msg)| {
                if e.severity == ErcSeverity::Error {
                    *sev = ErcSeverity::Error;
                }
                msg.push_str(" | ");
                msg.push_str(&e.message);
            })
            .or_insert((e.severity, e.message.clone()));
    }
    for pe in parse_errors {
        line_diag.insert(pe.line, (ErcSeverity::Error, format!("Parse error: {}", pe.message)));
    }

    if pane_state.edit_mode {
        ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let edit = TextEdit::multiline(buffer)
                    .font(FontId::monospace(12.5))
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(36);
                if ui.add(edit).changed() {
                    action = Some(SourcePaneAction::BufferEdited);
                }
            });
    } else {
        ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (idx, line) in buffer.lines().enumerate() {
                    let line_no = idx + 1;
                    let is_selected = selected_line == Some(line_no);
                    let is_match = matching_lines.contains(&line_no);
                    let diag = line_diag.get(&line_no);

                    let bg = if is_selected {
                        Some(Color32::from_rgba_unmultiplied(255, 214, 70, 38))
                    } else if is_match {
                        Some(Color32::from_rgba_unmultiplied(92, 168, 255, 34))
                    } else if let Some((sev, _)) = diag {
                        if *sev == ErcSeverity::Error {
                            Some(Color32::from_rgba_unmultiplied(235, 72, 72, 30))
                        } else {
                            Some(Color32::from_rgba_unmultiplied(235, 168, 52, 24))
                        }
                    } else {
                        None
                    };

                    let frame = egui::Frame::NONE
                        .fill(bg.unwrap_or(Color32::TRANSPARENT))
                        .inner_margin(egui::Margin::symmetric(4, 1));

                    let resp = frame
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Gutter: line number + diagnostic dot
                                let gutter_col = if is_selected {
                                    Color32::from_rgb(255, 220, 90)
                                } else if diag.is_some() {
                                    Color32::from_rgb(245, 108, 108)
                                } else {
                                    Color32::from_rgb(105, 118, 136)
                                };
                                let marker = match diag {
                                    Some((ErcSeverity::Error, _)) => "●",
                                    Some((ErcSeverity::Warning, _)) => "▲",
                                    None if is_selected => "▶",
                                    None => " ",
                                };
                                ui.label(
                                    RichText::new(format!("{marker}{line_no:>3} "))
                                        .font(FontId::monospace(12.0))
                                        .color(gutter_col),
                                );

                                let text_color = line_color(line);
                                let line_resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(line)
                                            .font(FontId::monospace(12.0))
                                            .color(text_color),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if let Some((_, msg)) = diag {
                                    line_resp.clone().on_hover_text(msg);
                                }
                                if line_resp.clicked() {
                                    action = Some(SourcePaneAction::SelectLine(line_no));
                                }
                            });
                        })
                        .response;

                    if is_selected {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                }
            });
    }

    action
}

fn line_color(line: &str) -> Color32 {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        Color32::from_rgb(112, 132, 152)
    } else if trimmed.starts_with("circuit ") {
        Color32::from_rgb(168, 212, 255)
    } else if trimmed.starts_with("block ") {
        Color32::from_rgb(142, 186, 232)
    } else if trimmed.starts_with("part ") || trimmed.starts_with("unit ") {
        Color32::from_rgb(228, 234, 242)
    } else if trimmed.starts_with("net ") {
        Color32::from_rgb(138, 218, 172)
    } else if trimmed.starts_with("rail ") {
        Color32::from_rgb(240, 174, 128)
    } else {
        Color32::from_rgb(200, 206, 214)
    }
}
