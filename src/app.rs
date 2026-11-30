//! The app itself: what it remembers (state) and how the window is laid out.
//!
//! egui is "immediate mode": `ui` runs every frame (many times a
//! second) and simply describes the whole window from the current state.
//! No callbacks to wire up - if a button was clicked, `clicked()` is
//! true on that frame and we act on it right there.

use crate::{about, editor, editor::Action, file_ops, preview, theme::Theme};
use eframe::egui;
use egui_commonmark::CommonMarkCache;
use std::path::PathBuf;

/// Shown when the app starts with no file, so you can see what it does.
/// (Addresses are RFC 1918 private and 2001:db8::/32 documentation ranges.)
const WELCOME: &str = include_str!("../examples/welcome.md");

/// Something that would throw away the current text. If there are
/// unsaved changes we park it here and ask first.
enum Pending {
    New,
    Open,
    OpenPath(PathBuf),
    Quit,
}

/// Everything the app remembers between frames.
pub struct MdReader {
    ctx: egui::Context,        // handle to egui (cheap to keep around)
    text: String,              // the Markdown being edited
    path: Option<PathBuf>,     // the file it came from (None = not saved yet)
    dirty: bool,               // unsaved changes?
    crlf: bool,                // file had Windows \r\n line endings (kept on save)
    theme: Theme,              // highlight colors from theme.toml
    cache: CommonMarkCache,    // the Markdown renderer's scratch space
    status: String,            // message in the bottom bar
    pending: Option<Pending>,  // waiting on "Save changes?" answer
    allow_close: bool,         // true once it's OK to close the window
    about: about::AboutWindow, // the About window (opened with the ⓘ button)
    look: editor::EditorLook,  // the editor's Markdown coloring (cached)
    mono: bool,                // View > Monospace editor font
    // Undo for toolbar edits: (text before, text after) for each edit.
    // egui's own undo handles typing; this handles button changes.
    format_undo: Vec<(String, String)>,
    // Redo for toolbar edits: undone (before, after) pairs, newest last.
    format_redo: Vec<(String, String)>,
    last_title: String,        // so we only update the title when it changes
    refocus: u8,               // frames left to pull focus back to the editor
    refocus_selection: Option<egui::text_selection::CCursorRange>, // ...with this selection
}

impl MdReader {
    pub fn new(cc: &eframe::CreationContext<'_>, file: Option<PathBuf>) -> Self {
        // Teach egui how to load images (png/jpeg/gif from disk).
        egui_extras::install_image_loaders(&cc.egui_ctx);

        // Solid scroll bars that take their own space, instead of egui's
        // default thin ones that float over the text and fade out.
        cc.egui_ctx.all_styles_mut(|style| style.spacing.scroll = egui::style::ScrollStyle::solid());

        // Restore the zoom level from last time, if there is one.
        // and_then: "if there is storage, try to read 'zoom' from it".
        if let Some(zoom) = cc.storage.and_then(|s| eframe::get_value::<f32>(s, "zoom")) {
            cc.egui_ctx.set_zoom_factor(zoom);
        }

        let (theme, status) = Theme::load();
        let mut app = MdReader {
            ctx: cc.egui_ctx.clone(),
            text: WELCOME.to_string(),
            path: None,
            dirty: false,
            crlf: false,
            theme,
            cache: CommonMarkCache::default(),
            status,
            pending: None,
            allow_close: false,
            about: about::AboutWindow::default(),
            look: editor::EditorLook::default(),
            mono: cc.storage.and_then(|s| eframe::get_value(s, "mono")).unwrap_or(false),
            format_undo: Vec::new(),
            format_redo: Vec::new(),
            last_title: String::new(),
            refocus: 0,
            refocus_selection: None,
        };
        if let Some(path) = file {
            app.open_path(path);
        }
        app
    }

    // ----- actions that might lose work --------------------------------

    /// Run `action` now if there's nothing to lose, otherwise ask first.
    fn request(&mut self, action: Pending) {
        if self.dirty {
            self.pending = Some(action);
        } else {
            self.perform(action);
        }
    }

    fn perform(&mut self, action: Pending) {
        match action {
            Pending::New => self.new_file(),
            Pending::Open => {
                if let Some(path) = file_ops::pick_open() {
                    self.open_path(path);
                }
            }
            Pending::OpenPath(path) => self.open_path(path),
            Pending::Quit => {
                self.allow_close = true;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    // ----- file actions ------------------------------------------------

    fn new_file(&mut self) {
        self.text.clear();
        self.path = None;
        self.crlf = false; // new files use plain \n (every editor reads it)
        self.dirty = false;
        self.status = "New file".into();
        self.format_undo.clear();
        self.format_redo.clear();
        editor::reset(&self.ctx);
        self.focus_editor_at_top();
    }

    fn open_path(&mut self, path: PathBuf) {
        match file_ops::read(&path) {
            // `(text, crlf)` unpacks the pair read() returns.
            Ok((text, crlf)) => {
                self.text = text;
                self.crlf = crlf;
                self.status = format!("Opened {}", file_ops::name(&path));
                self.path = Some(path);
                self.dirty = false;
                self.format_undo.clear();
                self.format_redo.clear();
                editor::reset(&self.ctx); // don't let Ctrl+Z undo into the old file
                self.focus_editor_at_top();
            }
            Err(e) => self.status = e,
        }
    }

    /// Put the keyboard in the editor with the cursor at the top, and redraw
    /// straight away (after a file dialog closes, egui would otherwise wait
    /// for the next mouse move before showing the change).
    fn focus_editor_at_top(&mut self) {
        let top = egui::text::CCursor::new(0);
        self.refocus_selection = Some(egui::text_selection::CCursorRange::one(top));
        self.refocus = 2;
        self.ctx.request_repaint();
    }

    fn save(&mut self) {
        // `.clone()` makes our own copy of the path, because save_to
        // needs to borrow `self` mutably at the same time.
        match self.path.clone() {
            Some(path) => self.save_to(path),
            None => self.save_as(),
        }
    }

    fn save_as(&mut self) {
        if let Some(path) = file_ops::pick_save(self.path.as_deref()) {
            self.save_to(path);
        }
    }

    fn save_to(&mut self, path: PathBuf) {
        match file_ops::write(&path, &self.text, self.crlf) {
            Ok(()) => {
                self.status = format!("Saved {}", file_ops::name(&path));
                // Saving the colors file applies the new colors right away.
                if Theme::path().as_deref() == Some(path.as_path()) {
                    self.reload_colors();
                    self.status = "Saved theme.toml - colors applied".into();
                }
                self.path = Some(path);
                self.dirty = false;
            }
            Err(e) => self.status = e,
        }
    }

    fn reload_colors(&mut self) {
        let (theme, status) = Theme::load();
        self.theme = theme;
        self.look.clear();
        self.status = status;
    }

    fn edit_colors(&mut self) {
        match Theme::path() {
            Some(path) if path.exists() => self.request(Pending::OpenPath(path)),
            _ => self.status = "theme.toml not found next to MarkdownCFG".into(),
        }
    }

    fn format(&mut self, action: Action) {
        // Image: ask which file first, then insert it like any other edit.
        let action = match action {
            Action::PickImage => {
                let Some(image) = file_ops::pick_image(self.path.as_deref()) else {
                    return; // cancelled
                };
                Action::Image(file_ops::image_link(&image, self.path.as_deref()))
            }
            other => other,
        };
        let before = self.text.clone();
        self.refocus_selection = Some(editor::apply(&self.ctx, &mut self.text, action));
        // Ask for editor focus over the next 2 frames: a menu that just
        // closed can grab focus back for one frame.
        self.refocus = 2;
        if self.text != before {
            self.format_undo.push((before, self.text.clone()));
            // A new edit starts a new history branch: old redos no longer apply.
            self.format_redo.clear();
            self.dirty = true;
        }
    }

    /// Ctrl+Z right after a toolbar edit (nothing typed since): put the
    /// text back the way it was. Returns false if it wasn't ours to undo,
    /// so egui's normal undo handles it instead.
    fn undo_format(&mut self) -> bool {
        // Only undo if the text is still exactly what the last toolbar
        // edit produced (i.e. nothing typed since).
        let is_ours = matches!(self.format_undo.last(), Some((_, after)) if *after == self.text);
        if !is_ours {
            return false;
        }
        let (before, after) = self.format_undo.pop().unwrap_or_default();
        self.text = before.clone();
        // Keep it so Ctrl+Y can put the toolbar edit back.
        self.format_redo.push((before, after));
        self.dirty = true;
        editor::reset(&self.ctx);
        true
    }

    /// Ctrl+Y (or Ctrl+Shift+Z) right after undoing a toolbar edit: redo it.
    /// Returns false if there's nothing of ours to redo (e.g. you typed
    /// since), so egui's normal redo handles the key instead.
    fn redo_format(&mut self) -> bool {
        // Same check as undo: only if the text is exactly what the undo left.
        let is_ours = matches!(self.format_redo.last(), Some((before, _)) if *before == self.text);
        if !is_ours {
            return false;
        }
        let (before, after) = self.format_redo.pop().unwrap_or_default();
        self.text = after.clone();
        // Back on the undo list, so Ctrl+Z can undo it again.
        self.format_undo.push((before, after));
        self.dirty = true;
        editor::reset(&self.ctx);
        true
    }

    // ----- window bits -------------------------------------------------

    fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled".into())
    }

    /// Window title: "notes.md * - Markdown CFG" (the * means unsaved).
    /// The welcome page, untouched, is titled "Welcome".
    fn title(&self) -> String {
        if self.path.is_none() && !self.dirty && self.text == WELCOME {
            return "Welcome - Markdown CFG".into();
        }
        let star = if self.dirty { " *" } else { "" };
        format!("{}{star} - Markdown CFG", self.file_name())
    }

    /// Keyboard shortcuts. (Zoom with Ctrl +, Ctrl -, Ctrl 0 is built into egui.)
    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let pressed = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));

        // Check Save As before Save, since Ctrl+Shift+S also contains Ctrl+S.
        if pressed(KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)) {
            self.save_as();
        } else if pressed(ctrl(Key::S)) {
            self.save();
        }
        if pressed(ctrl(Key::O)) {
            self.request(Pending::Open);
        }
        if pressed(ctrl(Key::N)) {
            self.request(Pending::New);
        }
        if pressed(ctrl(Key::B)) {
            self.format(Action::Bold);
        }
        if pressed(ctrl(Key::I)) {
            self.format(Action::Italic);
        }

        // Ctrl+Z: only grab it if it's undoing a toolbar edit; otherwise
        // leave the key press alone so the editor's own undo gets it.
        let ctrl_z = ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(Key::Z));
        if ctrl_z && self.undo_format() {
            ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        }

        // Ctrl+Y or Ctrl+Shift+Z: same idea for redo.
        let ctrl_y = ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(Key::Y));
        let ctrl_shift_z = ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::Z));
        if (ctrl_y || ctrl_shift_z) && self.redo_format() {
            ctx.input_mut(|i| {
                i.consume_key(Modifiers::COMMAND, Key::Y);
                i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            });
        }
    }

    /// The "Save changes?" box, shown while an action is waiting.
    fn unsaved_prompt(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let mut choice = None; // "save", "discard" or "cancel"
        let modal = egui::Modal::new(egui::Id::unique("unsaved")).show(ctx, |ui| {
            ui.heading("Unsaved changes");
            ui.label(format!("Save changes to {} first?", self.file_name()));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some("save");
                }
                if ui.button("Don't save").clicked() {
                    choice = Some("discard");
                }
                if ui.button("Cancel").clicked() {
                    choice = Some("cancel");
                }
            });
        });
        if modal.should_close() && choice.is_none() {
            choice = Some("cancel"); // Escape or click outside = Cancel
        }

        match choice {
            Some("save") => {
                self.save();
                // Only carry on if the save worked (not cancelled/failed).
                if !self.dirty {
                    if let Some(action) = self.pending.take() {
                        self.perform(action);
                    }
                } else {
                    self.pending = None;
                }
            }
            Some("discard") => {
                // Don't clear `dirty` here: if the Open dialog is then
                // cancelled, the edits are still on screen and must still
                // count as unsaved. Each action clears it itself once it
                // really replaces the text (and Quit uses allow_close).
                if let Some(action) = self.pending.take() {
                    self.perform(action);
                }
            }
            Some(_) => self.pending = None,
            None => {}
        }
    }
}

/// `impl eframe::App for MdReader` = "MdReader is an eframe app".
/// eframe calls `ui` every frame and hands us the whole window as `ui`.
impl eframe::App for MdReader {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The Context is egui's shared state (input, clipboard, window).
        // Cloning it is cheap - it's just another handle to the same thing.
        let ctx = ui.ctx().clone();

        // Closing the window with unsaved changes: stop and ask first.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(Pending::Quit);
        }

        // Shortcuts only when no dialog is open.
        if self.pending.is_none() && !self.about.open {
            self.shortcuts(&ctx);
        }

        // --- menu bar ---
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.add(egui::Button::new("New").shortcut_text("Ctrl+N")).clicked() {
                        self.request(Pending::New);
                    }
                    if ui.add(egui::Button::new("Open...").shortcut_text("Ctrl+O")).clicked() {
                        self.request(Pending::Open);
                    }
                    if ui.add(egui::Button::new("Save").shortcut_text("Ctrl+S")).clicked() {
                        self.save();
                    }
                    if ui.add(egui::Button::new("Save As...").shortcut_text("Ctrl+Shift+S")).clicked() {
                        self.save_as();
                    }
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        self.request(Pending::Quit);
                    }
                });
                ui.menu_button("View", |ui| {
                    // Zoom In / Zoom Out / Reset Zoom, with their shortcuts.
                    egui::gui_zoom::zoom_menu_buttons(ui);
                    ui.separator();
                    ui.checkbox(&mut self.mono, "Monospace editor font");
                    ui.separator();
                    if ui.button("Edit colors (theme.toml)").clicked() {
                        self.edit_colors();
                    }
                    if ui.button("Reload colors").clicked() {
                        self.reload_colors();
                    }
                });
                // ⓘ at the far right: one click opens the About window.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if about::info_button(ui).on_hover_text("About Markdown CFG").clicked() {
                        self.about.open = true;
                    }
                });
            });
        });

        // --- status bar ---
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                // Hover the status bar to see the full path of the open file.
                let status = ui.label(&self.status);
                if let Some(path) = &self.path {
                    status.on_hover_text(path.display().to_string());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("Zoom {:.0}%", ctx.zoom_factor() * 100.0));
                });
            });
        });

        // --- left: toolbar + editor (drag the divider to resize) ---
        // The divider can move between 25% and 75% of the window width,
        // so neither side can be squashed to nothing.
        let width = ctx.content_rect().width();
        egui::Panel::left("editor_panel")
            .resizable(true)
            .default_size(width / 2.0)
            .size_range(width * 0.25..=width * 0.75)
            .show(ui, |ui| {
                if let Some(action) = editor::toolbar(ui) {
                    self.format(action);
                }
                ui.separator();
                let refocus = if self.refocus > 0 { self.refocus_selection } else { None };
                if editor::show(ui, &mut self.text, refocus, &mut self.look, &self.theme, self.mono) {
                    self.dirty = true;
                }
                self.refocus = self.refocus.saturating_sub(1);

            });

        // --- right: preview (takes the remaining space) ---
        let base = file_ops::image_base(self.path.as_deref());
        egui::CentralPanel::default().show(ui, |ui| {
            preview::show(ui, &mut self.cache, &self.text, &self.theme, &base);
        });

        // --- dialogs (drawn last so they sit on top) ---
        self.about.show(&ctx);
        self.unsaved_prompt(&ctx);

        // Window title last, so it reflects anything done this frame
        // (e.g. a file just opened). Only send it when it changes -
        // sending it every frame would make egui redraw nonstop (high CPU).
        let title = self.title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    /// Called by eframe when closing (and every so often): remember the zoom
    /// and the editor font choice.
    /// Window size and position are remembered automatically.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "zoom", &self.ctx.zoom_factor());
        eframe::set_value(storage, "mono", &self.mono);
    }
}
