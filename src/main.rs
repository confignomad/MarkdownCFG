// Markdown CFG: a lightweight Markdown reader/editor for network engineers.
// MIT License - see LICENSE.

// On Windows, don't open a black console window behind the app
// (only for release builds, so debug builds still show error output).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Each `mod` line pulls in one file from src/ (like `import` in Python).
mod about;
mod app;
mod bash;
mod colors;
mod data;
mod editor;
mod file_ops;
mod find;
mod format;
mod highlight;
mod jinja;
mod md_style;
mod outline;
mod preview;
mod publish;
mod python;
mod show;
mod spell;
mod theme;

/// The one-word name: used for the settings folder and the app id.
pub const APP_ID: &str = "MarkdownCFG";

fn main() -> eframe::Result {
    carry_over_settings();

    // `MarkdownCFG notes.md` opens that file straight away. This is also
    // what Windows uses for "Open with" / double-click.
    let file_arg = std::env::args().nth(1).map(std::path::PathBuf::from);

    // The window/taskbar icon (the simplified small-size design), built into
    // the program from assets/. The detailed version is in icon.ico for the .exe.
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-window.png"))
        .unwrap_or_default();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Markdown CFG")
            // Used by the OS (e.g. Linux taskbars) and for where settings are saved.
            .with_app_id(APP_ID)
            .with_icon(icon)
            .with_inner_size([1100.0, 700.0])
            // Smallest the window can get; below this things would squash.
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default() // everything else: default settings
    };

    // Start the window. The closure `|cc| ...` runs once to build the app.
    eframe::run_native(
        APP_ID,
        options,
        Box::new(|cc| Ok(Box::new(app::MdReader::new(cc, file_arg)))),
    )
}

/// The app used to be called md-reader. If there are saved settings
/// (zoom, window size, font choice) under the old name and none under the
/// new one, copy them over so nothing is lost after the rename.
fn carry_over_settings() {
    let (Some(old), Some(new)) = (eframe::storage_dir("md-reader"), eframe::storage_dir(APP_ID)) else {
        return;
    };
    if old.is_dir()
        && !new.exists()
        && std::fs::create_dir_all(&new).is_ok()
        && let Ok(entries) = std::fs::read_dir(&old)
    {
        for entry in entries.flatten() {
            let _ = std::fs::copy(entry.path(), new.join(entry.file_name()));
        }
    }
}
