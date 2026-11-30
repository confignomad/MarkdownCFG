//! The left-hand pane: formatting toolbar + plain-text editor.

use crate::format::{self, Edit};
use crate::md_style::{self, Style};
use crate::theme::Theme;
use eframe::egui::{self, text::CCursor, text::LayoutJob, text_selection::CCursorRange, Color32, FontId, TextFormat};
use std::ops::Range;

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
    Numbers,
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
        if ui.button("• List").on_hover_text("Bullet list (click again to remove)").clicked() {
            action = Some(Action::Bullets);
        }
        if ui.button("1. List").on_hover_text("Numbered list (click again to remove)").clicked() {
            action = Some(Action::Numbers);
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

/// Search matches to highlight in the editor (from the find bar).
/// `ranges` are byte ranges, in order; `current` is the selected one.
#[derive(Clone, Default, PartialEq)]
pub struct Marks {
    pub ranges: Vec<Range<usize>>,
    pub current: Option<usize>,
}

/// Everything the colored text depends on. If none of it changed since
/// last frame, the old LayoutJob is reused.
#[derive(PartialEq)]
struct LookKey {
    text: String,
    mono: bool,
    dark: bool,
    marks: Marks,
}

/// Colors and fonts for the editor's Markdown highlighting.
/// Kept with a cache, so the text is only re-analyzed when it changes.
#[derive(Default)]
pub struct EditorLook {
    cache_key: Option<LookKey>,
    job: LayoutJob,
}

impl EditorLook {
    /// Call after colors change (theme.toml reloaded, Colors window),
    /// so the editor redraws with them.
    pub fn clear(&mut self) {
        self.cache_key = None;
    }

    /// Turn the text into a colored LayoutJob (reusing the last one if
    /// nothing changed).
    fn job(&mut self, text: &str, mono: bool, theme: &Theme, marks: &Marks) -> LayoutJob {
        let fresh = matches!(&self.cache_key,
            Some(k) if k.text == text && k.mono == mono && k.dark == theme.dark && k.marks == *marks);
        if !fresh {
            self.job = build_job(text, mono, theme, marks);
            self.cache_key = Some(LookKey { text: text.to_string(), mono, dark: theme.dark, marks: marks.clone() });
        }
        self.job.clone()
    }
}

/// The editor's own colors for Markdown (not the config-block colors,
/// which come from theme.toml). One set for dark, one for light.
fn md_color(style: Style, dark: bool) -> Color32 {
    let gray = Color32::from_gray;
    let rgb = Color32::from_rgb;
    match (style, dark) {
        (Style::Normal, true) => gray(205),
        (Style::Normal, false) => gray(36),
        (Style::Heading(_) | Style::Bold, true) => gray(245),
        (Style::Heading(_) | Style::Bold, false) => gray(0),
        (Style::Marker, true) => gray(105),
        (Style::Marker, false) => gray(150),
        (Style::Italic, true) => gray(205),
        (Style::Italic, false) => gray(36),
        (Style::InlineCode, true) => rgb(0xCE, 0x91, 0x78),
        (Style::InlineCode, false) => rgb(0x95, 0x38, 0x00),
        (Style::LinkText, true) => rgb(0x4F, 0xA3, 0xFF),
        (Style::LinkText, false) => rgb(0x09, 0x69, 0xDA),
        (Style::Url, true) => gray(120),
        (Style::Url, false) => gray(130),
        (Style::ListBullet, true) => rgb(0xFF, 0xB0, 0x20), // brand amber
        (Style::ListBullet, false) => rgb(0xB2, 0x6B, 0x00), // darker amber, readable on white
        (Style::Quote, true) => gray(165),
        (Style::Quote, false) => gray(90),
        (Style::CodeBlock, true) => gray(200),
        (Style::CodeBlock, false) => gray(50),
        // Config blocks are colored from theme.toml in build_job.
        (Style::Config(_), _) => gray(128),
    }
}

/// Background behind search matches: (other matches, the current one).
fn mark_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (Color32::from_rgb(0x4A, 0x3A, 0x12), Color32::from_rgb(0x8A, 0x5A, 0x00))
    } else {
        (Color32::from_rgb(0xFF, 0xF1, 0xA8), Color32::from_rgb(0xFF, 0xC8, 0x3D))
    }
}

/// The editor's own background color. Light: a soft off-white, not pure
/// white (see theme::LIGHT_EDITOR).
fn editor_background(dark: bool) -> Color32 {
    if dark { Color32::from_gray(32) } else { crate::theme::LIGHT_EDITOR }
}

/// Font sizes. Prose uses a normal reading font unless `mono` is on;
/// code always uses monospace so configs stay lined up.
const TEXT_SIZE: f32 = 15.0;
const CODE_SIZE: f32 = 14.0;
const LINE_SPACING: f32 = 1.4; // line height = font size x this

fn build_job(text: &str, mono: bool, theme: &Theme, marks: &Marks) -> LayoutJob {
    let mut job = LayoutJob::default();
    let (mark_bg, current_bg) = mark_colors(theme.dark);
    // `inline code` background: a shade darker than the editor.
    let code_bg = if theme.dark { Color32::from_gray(50) } else { Color32::from_rgb(0xDC, 0xDD, 0xD8) };
    let mut m = 0; // index of the next search match that could apply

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
            Style::Config(kind) => theme.color_for(&text[range.clone()], kind),
            other => md_color(other, theme.dark),
        };
        let mut format = TextFormat::simple(font, color);
        format.italics = matches!(style, Style::Italic | Style::Quote);
        format.line_height = Some(size * LINE_SPACING);
        if style == Style::InlineCode {
            format.background = code_bg;
        }

        // Cut this piece where search matches start and end, so the
        // matched part can get a highlight background.
        // Pieces and matches are both in order, so `m` only moves forward.
        let mut start = range.start;
        while start < range.end {
            // Skip matches that ended before this point.
            while m < marks.ranges.len() && marks.ranges[m].end <= start {
                m += 1;
            }
            let (end, background) = match marks.ranges.get(m) {
                // Inside a match: highlight up to its end (or this piece's end).
                Some(hit) if hit.start <= start => {
                    let bg = if marks.current == Some(m) { current_bg } else { mark_bg };
                    (hit.end.min(range.end), Some(bg))
                }
                // A match starts later in this piece: plain text up to it.
                Some(hit) if hit.start < range.end => (hit.start, None),
                // No more matches in this piece.
                _ => (range.end, None),
            };
            let mut part = format.clone();
            if let Some(bg) = background {
                part.background = bg;
            }
            job.append(&text[start..end], 0.0, part);
            start = end;
        }
    }
    job
}

/// What the editor needs to know each frame, besides the text itself.
pub struct EditorView<'a> {
    pub theme: &'a Theme,
    pub mono: bool,
    /// Put the keyboard back in the editor (after a toolbar click, which
    /// would otherwise leave focus on the button or menu), with this
    /// selection - focusing can reset the selection, so we set it again.
    pub refocus: Option<CCursorRange>,
    /// Search matches to highlight.
    pub marks: &'a Marks,
    /// Scroll so this byte range is in view (the current search match).
    pub scroll_to: Option<Range<usize>>,
}

/// Draw the editor. Returns true if the text changed this frame.
pub fn show(ui: &mut egui::Ui, text: &mut String, look: &mut EditorLook, view: EditorView) -> bool {
    let EditorView { theme, mono, refocus, marks, scroll_to } = view;

    // The layouter is how egui lets us color the text ourselves: it's
    // called with the current text and returns the laid-out "galley".
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
        let mut job = look.job(buf.as_str(), mono, theme, marks);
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
            // .show() instead of ui.add() also hands back the laid-out text
            // (the "galley"), which we need to find where a match is on screen.
            let output = egui::TextEdit::multiline(text)
                .id(editor_id())
                .layouter(&mut layouter)
                // Shown when the document is empty, so a new file doesn't
                // look like a blank, dead box.
                .hint_text("Start typing Markdown here, or use File > Open...")
                // Soft dark gray (not terminal black) or white, with room around the text.
                .background_color(editor_background(theme.dark))
                .margin(egui::vec2(14.0, 12.0))
                .desired_width(f32::INFINITY)
                .desired_rows(40)
                .lock_focus(true) // Tab key types a tab instead of leaving the editor
                .show(ui);
            let response = output.response.response;
            changed = response.changed();

            // Scroll the current search match into the middle of the view.
            if let Some(range) = scroll_to {
                let at = CCursor::new(format::byte_to_char(text, range.start.min(text.len())));
                let rect = output.galley.pos_from_cursor(at).translate(output.galley_pos.to_vec2());
                ui.scroll_to_rect(rect, Some(egui::Align::Center));
            }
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
        Action::Numbers => format::numbers(text, sel),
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

/// The editor's selection as a byte range (start..end, in order).
/// None if the editor hasn't been clicked into yet.
fn selection(ctx: &egui::Context, text: &str) -> Option<Range<usize>> {
    let state = egui::TextEdit::load_state(ctx, editor_id())?;
    let [a, b] = state.cursor.char_range()?.sorted_cursors();
    Some(format::char_to_byte(text, a.index.0)..format::char_to_byte(text, b.index.0))
}

/// The selected text, if any (Ctrl+F uses it as the search text).
pub fn selected_text(ctx: &egui::Context, text: &str) -> Option<String> {
    selection(ctx, text).filter(|r| !r.is_empty()).map(|r| text[r].to_string())
}

/// Where the cursor is, as a byte position (0 if unknown).
pub fn cursor_byte(ctx: &egui::Context, text: &str) -> usize {
    selection(ctx, text).map_or(0, |r| r.start)
}

/// Select a byte range in the editor (e.g. a search match).
/// Returns it as egui's selection type, for refocusing the editor later.
pub fn select(ctx: &egui::Context, text: &str, range: Range<usize>) -> CCursorRange {
    let selection = CCursorRange::two(
        CCursor::new(format::byte_to_char(text, range.start)),
        CCursor::new(format::byte_to_char(text, range.end)),
    );
    let mut state = egui::TextEdit::load_state(ctx, editor_id()).unwrap_or_default();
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

