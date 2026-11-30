//! The left-hand pane: formatting toolbar + plain-text editor.

use crate::format::{self, Edit};
use crate::md_style::{self, Style};
use crate::theme::Theme;
use eframe::egui::{self, text::CCursor, text::LayoutJob, text_selection::CCursorRange, Color32, FontId, TextFormat};

/// A fixed ID for the editor widget, so the toolbar can find its
/// cursor/selection and undo history.
fn editor_id() -> egui::Id {
    egui::Id::unique("md_editor")
}

/// What a toolbar button (or shortcut) asks for.
#[derive(Clone)]
pub enum Action {
    Bold,
    Italic,
    InlineCode,
    Heading(usize), // 0 = normal text, 1-3 = heading level
    HorizontalRule,
    Fence(&'static str), // "cisco", "junos" or "" (plain)
    Bullets,
    Link,
    PickImage,     // toolbar button: the app shows a file picker first...
    Image(String), // ...then inserts the image with this path
}

/// Draw the toolbar. Returns the button that was clicked, if any.
pub fn toolbar(ui: &mut egui::Ui) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        // Slightly larger buttons than egui's default - easier to hit.
        ui.style_mut().spacing.button_padding = egui::vec2(8.0, 3.0);
        ui.style_mut().text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
        // Each line: draw a button; if clicked, remember what it was.
        // on_hover_text shows a tooltip when you hover the button.
        if ui.button(egui::RichText::new("B").strong()).on_hover_text("Bold (Ctrl+B)").clicked() {
            action = Some(Action::Bold);
        }
        if ui.button(egui::RichText::new("I").italics()).on_hover_text("Italic (Ctrl+I)").clicked() {
            action = Some(Action::Italic);
        }
        if ui.button(egui::RichText::new("<>").monospace()).on_hover_text("Inline code").clicked() {
            action = Some(Action::InlineCode);
        }

        ui.menu_button("Aa", |ui| {
            for (label, level, size) in [
                ("Heading 1", 1, 22.0),
                ("Heading 2", 2, 18.0),
                ("Heading 3", 3, 15.0),
                ("Normal text", 0, 13.0),
            ] {
                if ui.button(egui::RichText::new(label).size(size)).clicked() {
                    action = Some(Action::Heading(level));
                }
            }
        })
        .response
        .on_hover_text("Heading size");

        ui.menu_button("```", |ui| {
            for (label, tag) in [("bash", "bash"), ("cisco", "cisco"), ("junos", "junos"), ("plain", "")] {
                if ui.button(label).clicked() {
                    action = Some(Action::Fence(tag));
                }
            }
        })
        .response
        .on_hover_text("Code block (fence)");

        if ui.button("—").on_hover_text("Horizontal line").clicked() {
            action = Some(Action::HorizontalRule);
        }
        if ui.button("• List").on_hover_text("Bullet list").clicked() {
            action = Some(Action::Bullets);
        }
        if ui.button("Link").on_hover_text("Link: select text first, then paste the address").clicked() {
            action = Some(Action::Link);
        }
        if ui.button("Image").on_hover_text("Insert an image (PNG, JPEG, GIF)").clicked() {
            action = Some(Action::PickImage);
        }
    });
    action
}

/// Colors and fonts for the editor's Markdown highlighting.
/// Kept with a cache, so the text is only re-analyzed when it changes.
#[derive(Default)]
pub struct EditorLook {
    cache_key: Option<(String, bool)>, // (text, monospace?) the job was made for
    job: LayoutJob,
}

impl EditorLook {
    /// Call after the colors file is reloaded, so the editor redraws with them.
    pub fn clear(&mut self) {
        self.cache_key = None;
    }

    /// Turn the text into a colored LayoutJob (reusing the last one if
    /// nothing changed).
    fn job(&mut self, text: &str, mono: bool, theme: &Theme) -> LayoutJob {
        let fresh = matches!(&self.cache_key, Some((t, m)) if t == text && *m == mono);
        if !fresh {
            self.job = build_job(text, mono, theme);
            self.cache_key = Some((text.to_string(), mono));
        }
        self.job.clone()
    }
}

/// Font sizes. Prose uses a normal reading font unless `mono` is on;
/// code always uses monospace so configs stay lined up.
const TEXT_SIZE: f32 = 15.0;
const CODE_SIZE: f32 = 14.0;
const LINE_SPACING: f32 = 1.4; // line height = font size x this

fn build_job(text: &str, mono: bool, theme: &Theme) -> LayoutJob {
    let gray = Color32::from_gray;
    let mut job = LayoutJob::default();

    for (range, style) in md_style::style(text) {
        let code = matches!(style, Style::InlineCode | Style::CodeBlock | Style::Config(_));
        let size = match style {
            Style::Heading(1) => TEXT_SIZE * 1.5,
            Style::Heading(2) => TEXT_SIZE * 1.3,
            Style::Heading(3) => TEXT_SIZE * 1.15,
            _ if code => CODE_SIZE,
            _ => TEXT_SIZE,
        };
        let font = if code || mono { FontId::monospace(size) } else { FontId::proportional(size) };
        let color = match style {
            Style::Normal => gray(205),
            Style::Heading(_) | Style::Bold => gray(245),
            Style::Marker => gray(105),
            Style::Italic => gray(205),
            Style::InlineCode => Color32::from_rgb(0xCE, 0x91, 0x78),
            Style::LinkText => Color32::from_rgb(0x4F, 0xA3, 0xFF),
            Style::Url => gray(120),
            Style::ListBullet => Color32::from_rgb(0xFF, 0xB0, 0x20), // brand amber
            Style::Quote => gray(165),
            Style::CodeBlock => gray(200),
            Style::Config(kind) => theme.color_for(&text[range.clone()], kind),
        };
        let mut format = TextFormat::simple(font, color);
        format.italics = matches!(style, Style::Italic | Style::Quote);
        format.line_height = Some(size * LINE_SPACING);
        if style == Style::InlineCode {
            format.background = gray(50);
        }
        job.append(&text[range], 0.0, format);
    }
    job
}

/// Draw the editor. Returns true if the text changed this frame.
/// `refocus`: put the keyboard back in the editor (after a toolbar click,
/// which would otherwise leave focus on the button or menu), with this
/// selection - focusing can reset the selection, so we set it again.
pub fn show(
    ui: &mut egui::Ui,
    text: &mut String,
    refocus: Option<CCursorRange>,
    look: &mut EditorLook,
    theme: &Theme,
    mono: bool,
) -> bool {
    // The layouter is how egui lets us color the text ourselves: it's
    // called with the current text and returns the laid-out "galley".
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
        let mut job = look.job(buf.as_str(), mono, theme);
        job.wrap.max_width = wrap_width;
        ui.painter().layout_job(job)
    };

    let mut changed = false;
    egui::ScrollArea::vertical()
        .id_salt("editor")
        .auto_shrink(false)
        // Always show the scroll bar, so it's clear there's more to scroll.
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .show(ui, |ui| {
            let response = ui.add(
                egui::TextEdit::multiline(text)
                    .id(editor_id())
                    .layouter(&mut layouter)
                    // Shown when the document is empty, so a new file doesn't
                    // look like a blank, dead box.
                    .hint_text("Start typing Markdown here, or use File > Open...")
                    // Soft dark gray (not terminal black), with room around the text.
                    .background_color(Color32::from_gray(32))
                    .margin(egui::vec2(14.0, 12.0))
                    .desired_width(f32::INFINITY)
                    .desired_rows(40)
                    .lock_focus(true), // Tab key types a tab instead of leaving the editor
            );
            changed = response.changed();
            if let Some(selection) = refocus {
                response.request_focus();
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id()) {
                    state.cursor.set_char_range(Some(selection));
                    state.store(ui.ctx(), editor_id());
                }
            }
        });
    changed
}

/// Apply a toolbar action to the text at the current selection.
///
/// Steps: read the editor's saved state (cursor/selection), work out
/// the new text, then put the cursor where it belongs.
/// (Undo for toolbar edits is handled in app.rs.)
/// Returns the new selection, so the app can restore it when the editor
/// gets keyboard focus back.
pub fn apply(ctx: &egui::Context, text: &mut String, action: Action) -> CCursorRange {
    let mut state = egui::TextEdit::load_state(ctx, editor_id()).unwrap_or_default();

    // The selection, in characters (egui) -> converted to bytes (Rust strings).
    let old_range = state
        .cursor
        .char_range()
        .unwrap_or_else(|| CCursorRange::one(CCursor::end_of_str(text)));
    let [a, b] = old_range.sorted_cursors();
    let sel = format::char_to_byte(text, a.index.0)..format::char_to_byte(text, b.index.0);

    let Edit { text: new_text, selection } = match action {
        Action::Bold => format::wrap(text, sel, "**", "**", "bold"),
        Action::Italic => format::wrap(text, sel, "*", "*", "italic"),
        Action::InlineCode => format::wrap(text, sel, "`", "`", "code"),
        Action::Heading(level) => format::heading(text, sel, level),
        Action::HorizontalRule => format::horizontal_rule(text, sel),
        Action::Fence(tag) => format::fence(text, sel, tag),
        Action::Bullets => format::bullets(text, sel),
        Action::Link => format::link(text, sel),
        Action::Image(path) => format::image(text, sel, "image", &path),
        // The app turns PickImage into Image(path) before calling apply.
        Action::PickImage => Edit { text: text.clone(), selection: sel },
    };

    // Swap in the new text and select the right part of it.
    let start = format::byte_to_char(&new_text, selection.start);
    let end = format::byte_to_char(&new_text, selection.end);
    *text = new_text;
    let selection = CCursorRange::two(CCursor::new(start), CCursor::new(end));
    state.cursor.set_char_range(Some(selection));
    state.store(ctx, editor_id());
    selection
}

/// Forget the cursor and undo history (after New / Open), so Ctrl+Z
/// can't "undo" back into a different file.
pub fn reset(ctx: &egui::Context) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, editor_id()) {
        state.clear_undoer();
        state.cursor.set_char_range(None);
        state.store(ctx, editor_id());
    }
}

