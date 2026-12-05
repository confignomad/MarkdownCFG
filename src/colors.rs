//! View > Colors...: a window with a color picker for every highlight color,
//! so you don't have to edit theme.toml by hand.
//!
//! Changes show in the preview straight away. Save writes them to
//! theme.toml; Cancel (or closing the window) puts the old colors back.

use crate::theme::{parse_hex, to_hex, CodeColors, Theme};
use eframe::egui;

/// The friendly name shown for each setting in theme.toml.
const LABELS: &[(&str, &str)] = &[
    ("background", "Block background (terminal)"),
    ("text", "Plain text"),
    ("comment", "Comments (! and #)"),
    ("command", "Commands (first word)"),
    ("interface", "Interfaces (Gi0/1, ge-0/0/0)"),
    ("address", "Addresses (IPv4, IPv6, MAC)"),
    ("permit", "Permit, accept, no shutdown"),
    ("deny", "Deny, reject, shutdown"),
    ("number", "Numbers (VLAN, ACL IDs)"),
    ("keyword", "Bash keywords (if, for, do)"),
    ("variable", "Bash variables ($HOST)"),
    ("string", "Bash \"strings\""),
    ("flag", "Bash flags (--dry-run)"),
];

/// What the window asks the app to do.
pub enum ColorsAction {
    Changed,  // a color changed: redraw the editor with it
    Save,     // write the colors to theme.toml
    Cancel,   // the old colors were put back: redraw
    EditFile, // open theme.toml in the editor (unsaved picks are put back first)
    OpenFolder, // show the folder theme.toml is in (Explorer / file manager)
}

#[derive(Default)]
pub struct ColorsWindow {
    pub open: bool,
    /// The colors when the window opened, for Cancel.
    before: Option<CodeColors>,
}

impl ColorsWindow {
    pub fn open(&mut self, theme: &Theme) {
        self.open = true;
        self.before = Some(theme.code.clone());
    }

    pub fn show(&mut self, ctx: &egui::Context, theme: &mut Theme) -> Option<ColorsAction> {
        if !self.open {
            return None;
        }
        let mut action = None;
        let mut window_open = true; // false when the window's X is clicked

        // A normal (non-blocking) window, so you can scroll the preview
        // behind it while you pick colors.
        egui::Window::new("Colors")
            .open(&mut window_open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.weak("Code block colors (the same in the dark and light theme).");
                // Where Save puts them, so the file can be found.
                if let Some(path) = crate::theme::Theme::path() {
                    ui.horizontal(|ui| {
                        ui.weak(format!("Saved in {}", path.display()));
                        if ui.small_button("Open folder").on_hover_text("Show the folder theme.toml is in").clicked() {
                            action = Some(ColorsAction::OpenFolder);
                        }
                    });
                }
                ui.separator();

                let colors = &mut theme.code;
                let defaults = CodeColors::default();
                if color_grid(ui, colors, &defaults) {
                    action = Some(ColorsAction::Changed);
                }

                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Reset all").on_hover_text("Back to the default colors").clicked() {
                        *colors = defaults.clone();
                        action = Some(ColorsAction::Changed);
                    }
                    if ui
                        .button("Edit theme.toml")
                        .on_hover_text("Open the colors file, e.g. to color single words")
                        .clicked()
                    {
                        action = Some(ColorsAction::EditFile);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            action = Some(ColorsAction::Cancel);
                        }
                        if ui.button("Save").clicked() {
                            action = Some(ColorsAction::Save);
                        }
                    });
                });
            });

        // Closing the window with X counts as Cancel.
        if !window_open {
            action = Some(ColorsAction::Cancel);
        }
        match action {
            // Cancel, or going to edit the file by hand: put back the colors
            // from when the window opened (the file is what counts then).
            Some(ColorsAction::Cancel) | Some(ColorsAction::EditFile) => {
                if let Some(code) = self.before.take() {
                    theme.code = code;
                }
                self.open = false;
            }
            Some(ColorsAction::Save) => {
                self.before = None;
                self.open = false;
            }
            _ => {}
        }
        action
    }
}

/// One row per color: name, color button, hex value, Reset.
/// Returns true if anything changed.
fn color_grid(ui: &mut egui::Ui, colors: &mut CodeColors, defaults: &CodeColors) -> bool {
    let mut changed = false;
    let defaults = defaults.fields();
    egui::Grid::new("colors_grid").num_columns(4).spacing([12.0, 6.0]).striped(true).show(ui, |ui| {
        for (name, value) in colors.fields_mut() {
            let label = LABELS.iter().find(|(n, _)| *n == name).map_or(name, |(_, l)| l);
            ui.label(label);

            // The color button opens egui's color picker. It works on
            // [r, g, b], so convert from "#RRGGBB" and back.
            let mut rgb = parse_hex(value).map_or([128, 128, 128], |c| [c.r(), c.g(), c.b()]);
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                *value = to_hex(rgb);
                changed = true;
            }

            // The hex value, editable for typing or pasting a color.
            let valid = parse_hex(value).is_some();
            let mut hex = egui::TextEdit::singleline(value).desired_width(70.0).font(egui::TextStyle::Monospace);
            if !valid {
                hex = hex.text_color(ui.visuals().error_fg_color);
            }
            if ui.add(hex).on_hover_text("#RRGGBB").changed() {
                changed = true;
            }

            // Reset this one color (only when it differs from the default).
            let default = defaults.iter().find(|(n, _)| *n == name).map(|(_, hex)| hex.clone());
            let is_default = default.as_deref().is_some_and(|d| d.eq_ignore_ascii_case(value));
            if ui.add_enabled(!is_default, egui::Button::new("Reset").small()).clicked()
                && let Some(d) = default
            {
                *value = d;
                changed = true;
            }
            ui.end_row();
        }
    });
    changed
}
