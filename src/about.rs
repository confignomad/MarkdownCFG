//! The About window, opened from the ⓘ button at the top right.
//! Four tabs: About, Libraries, Shortcuts, License.

use eframe::egui;

/// When this project was first drafted. Fixed for the life of the project.
const FIRST_DRAFT: &str = "Sunday, November 29, 2026";
const GITHUB: &str = "https://github.com/confignomad/MarkdownCFG";

// `env!` reads values while the program is compiled:
// CARGO_PKG_* come from Cargo.toml, MD_READER_* are set by build.rs.
const VERSION: &str = env!("CARGO_PKG_VERSION");
const LICENSE_NAME: &str = env!("CARGO_PKG_LICENSE");
const RUST_VERSION: &str = env!("MD_READER_RUSTC");
const LIB_VERSIONS: &str = env!("MD_READER_LIBS");

/// The full MIT text, built into the program from the LICENSE file.
const LICENSE_TEXT: &str = include_str!("../LICENSE");

/// Main libraries: (crate name, what it does, its license).
const LIBRARIES: &[(&str, &str, &str)] = &[
    ("eframe", "Window and app framework", "MIT / Apache-2.0"),
    ("egui", "User interface", "MIT / Apache-2.0"),
    ("egui_commonmark", "Markdown preview", "MIT / Apache-2.0"),
    ("pulldown-cmark", "Markdown parser", "MIT"),
    ("rfd", "Open / Save dialogs", "MIT"),
    ("serde", "Reading settings", "MIT / Apache-2.0"),
    ("toml", "Settings file format", "MIT / Apache-2.0"),
    ("image", "PNG / JPEG / GIF images", "MIT / Apache-2.0"),
    ("spellbook", "Spell check", "MPL-2.0"),
];

/// The app's logo for the About tab: the 256 px icon, shown at half that
/// so it's sharp on high-DPI screens. Built into the program.
const LOGO: &[u8] = include_bytes!("../assets/icon-256.png");
/// How big the logo is drawn, in points.
const LOGO_SIZE: f32 = 128.0;

/// Keyboard shortcuts: (keys, action).
const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+N", "New file"),
    ("Ctrl+O", "Open"),
    ("Ctrl+S", "Save"),
    ("Ctrl+Shift+S", "Save As"),
    ("Ctrl+B", "Bold"),
    ("Ctrl+I", "Italic"),
    ("Ctrl+Shift+X", "Strikethrough"),
    ("Ctrl+Space", "Clear formatting"),
    ("Shift+Enter", "Line break (shows in every Markdown reader)"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Y", "Redo"),
    ("Ctrl+C / Ctrl+X / Ctrl+V", "Copy / Cut / Paste"),
    ("Ctrl+A", "Select all"),
    ("Ctrl+1 / Ctrl+2 / Ctrl+3", "Editor only / Split / Preview only"),
    ("Ctrl+Shift+P", "Publish check"),
    ("Ctrl+F", "Find"),
    ("Ctrl+H", "Find and replace"),
    ("Enter / F3", "Next match"),
    ("Shift+Enter / Shift+F3", "Previous match"),
    ("Esc", "Close the find bar"),
    ("Ctrl + / Ctrl =", "Zoom in"),
    ("Ctrl -", "Zoom out"),
    ("Ctrl 0", "Reset zoom"),
];

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tab {
    #[default]
    About,
    Libraries,
    Shortcuts,
    License,
}

/// What the About window remembers: is it open, and which tab.
#[derive(Default)]
pub struct AboutWindow {
    pub open: bool,
    tab: Tab,
}

impl AboutWindow {
    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
            // Same width for every tab, so the window doesn't jump around.
            ui.set_width(580.0);

            // --- tab buttons ---
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (Tab::About, "About"),
                    (Tab::Libraries, "Libraries"),
                    (Tab::Shortcuts, "Shortcuts"),
                    (Tab::License, "License"),
                ] {
                    // selectable_value: looks pressed when self.tab == tab,
                    // and sets self.tab = tab when clicked.
                    ui.selectable_value(&mut self.tab, tab, label);
                }
            });
            ui.separator();

            // --- tab contents, in a fixed-height area so the window
            //     doesn't jump in size when you switch tabs ---
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .min_scrolled_height(300.0)
                .auto_shrink([false, false])
                .show(ui, |ui| match self.tab {
                    Tab::About => about_tab(ui),
                    Tab::Libraries => libraries_tab(ui),
                    Tab::Shortcuts => shortcuts_tab(ui),
                    Tab::License => license_tab(ui),
                });

            ui.separator();
            ui.vertical_centered(|ui| {
                if ui.button("Close").clicked() {
                    ui.close();
                }
            });
        });
        // Closed by the button, Escape, or clicking outside the window.
        if modal.should_close() {
            self.open = false;
        }
    }
}

/// The ⓘ button for the menu bar. Drawn by hand (a circle with an "i")
/// because the built-in fonts don't include an info symbol.
pub fn info_button(ui: &mut egui::Ui) -> egui::Response {
    let size = egui::vec2(22.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    // Brighter when the mouse is over it, like other buttons.
    // Same colors as button labels, so it matches File / Edit / View.
    let color = if response.hovered() {
        ui.visuals().widgets.hovered.fg_stroke.color
    } else {
        ui.visuals().widgets.inactive.fg_stroke.color
    };
    let painter = ui.painter();
    painter.circle_stroke(rect.center(), 8.0, egui::Stroke::new(1.5, color));
    painter.text(
        rect.center() + egui::vec2(0.0, 0.5),
        egui::Align2::CENTER_CENTER,
        "i",
        egui::FontId::proportional(13.0),
        color,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn about_tab(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        ui.heading("Markdown CFG");
        ui.label("A Markdown reader/editor for network engineers");
    });
    ui.add_space(12.0);
    // The details on the left, the logo in the lower right.
    ui.horizontal(|ui| {
        ui.vertical(details);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
            ui.add(
                egui::Image::from_bytes("bytes://icon-256.png", LOGO)
                    .fit_to_exact_size(egui::vec2(LOGO_SIZE, LOGO_SIZE)),
            );
        });
    });
}

/// The About tab's table: who, when, which version.
fn details(ui: &mut egui::Ui) {
    egui::Grid::new("about_grid").num_columns(2).spacing([20.0, 8.0]).show(ui, |ui| {
        let row = |ui: &mut egui::Ui, k: &str, v: &str| {
            ui.strong(k);
            ui.label(v);
            ui.end_row();
        };
        // Same wording as the README's Credits section.
        row(ui, "Concept, design & testing", "Ron Staples");
        row(ui, "Built with", "Claude AI");
        row(ui, "First draft", FIRST_DRAFT);
        row(ui, "Version", VERSION);
        row(ui, "Rust", RUST_VERSION);
        row(ui, "License", LICENSE_NAME);
        ui.strong("GitHub");
        ui.hyperlink_to("github.com/confignomad/MarkdownCFG", GITHUB);
        ui.end_row();
    });
}

/// Look up a library's version in the list build.rs made ("egui=0.37.0;...").
fn lib_version(name: &str) -> &'static str {
    LIB_VERSIONS
        .split(';')
        .find_map(|entry| entry.strip_prefix(name)?.strip_prefix('='))
        // "0.9.12+spec-1.1.0" -> "0.9.12" (drop build tags after +)
        .map(|v| v.split('+').next().unwrap_or(v))
        .unwrap_or("")
}

fn libraries_tab(ui: &mut egui::Ui) {
    ui.label("Markdown CFG is built on these open-source libraries:");
    ui.add_space(6.0);
    egui::Grid::new("libs_grid").num_columns(4).striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
        ui.strong("Library");
        ui.strong("Version");
        ui.strong("Used for");
        ui.strong("License");
        ui.end_row();
        for (name, purpose, license) in LIBRARIES {
            ui.monospace(*name);
            ui.label(lib_version(name));
            ui.label(*purpose);
            ui.label(*license);
            ui.end_row();
        }
    });
    ui.add_space(8.0);
    ui.small("These in turn use smaller supporting libraries, all under permissive licenses (MIT, Apache-2.0, BSD, Zlib, Unicode).");
}

fn shortcuts_tab(ui: &mut egui::Ui) {
    egui::Grid::new("keys_grid").num_columns(2).striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
        for (keys, action) in SHORTCUTS {
            ui.monospace(*keys);
            ui.label(*action);
            ui.end_row();
        }
    });
}

fn license_tab(ui: &mut egui::Ui) {
    ui.label(
        "Markdown CFG is free software under the MIT License: you can use, copy, modify and \
         share it, as long as the copyright notice below comes with it. It comes with no warranty.",
    );
    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        // The LICENSE file has hard line breaks; join each paragraph's lines
        // so the text wraps neatly to the window width. On Windows git may
        // check it out with "\r\n" endings, so drop the \r first or the
        // blank lines between paragraphs aren't found.
        let license = LICENSE_TEXT.replace('\r', "");
        for paragraph in license.split("\n\n") {
            let flowing = paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
            ui.label(flowing);
            ui.add_space(4.0);
        }
    });
    ui.add_space(6.0);
    ui.small("The libraries listed on the Libraries tab keep their own licenses.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_script_found_versions() {
        assert!(!RUST_VERSION.is_empty() && RUST_VERSION != "unknown");
        for (name, _, _) in LIBRARIES {
            assert!(!lib_version(name).is_empty(), "no version found for {name}");
        }
    }
}
