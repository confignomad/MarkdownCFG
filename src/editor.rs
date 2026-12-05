//! The left-hand pane: formatting toolbar + plain-text editor.

use crate::file_ops::DocKind;
use crate::format::{self, Edit};
use crate::highlight;
use crate::md_style::{self, Style};
use crate::theme::Theme;
use eframe::egui::{self, text::CCursor, text::LayoutJob, text_selection::CCursorRange, Color32, FontId, TextFormat};
use std::ops::Range;

/// A fixed ID for the editor widget, so the toolbar can find its
/// cursor/selection and undo history.
fn editor_id() -> egui::Id {
    egui::Id::unique("md_editor")
}

/// Is the keyboard in the editor right now? (Shift+Enter only means
/// "line break" there; in the find box it means "previous match".)
pub fn has_focus(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.has_focus(editor_id()))
}

/// What a toolbar button (or shortcut) asks for.
#[derive(Clone, PartialEq)]
pub enum Action {
    Bold,
    Italic,
    Strike,
    ClearFormat,
    InlineCode,
    Heading(usize), // 0 = normal text, 1-3 = heading level
    HorizontalRule,
    LineBreak, // Break button: "\" at the end of the line(s)
    BreakHere, // Shift+Enter: "\" and a new line at the cursor
    Fence(&'static str), // "cisco", "junos" or "" (plain)
    Bullets,
    Numbers,
    Checklist,
    Table(&'static str), // insert this table template
    TableFromSelection,    // selected Excel / CSV rows -> table
    Quote,
    Callout(&'static str), // "NOTE", "TIP", "IMPORTANT", "WARNING" or "CAUTION"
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
        if ui
            .button(egui::RichText::new("S").strikethrough())
            .on_hover_text("Strikethrough (Ctrl+Shift+X)")
            .clicked()
        {
            action = Some(Action::Strike);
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
            // The languages A-Z, then plain text (not a language) on its own.
            for (label, tag) in [
                ("bash", "bash"),
                ("cisco", "cisco"),
                ("jinja (template)", "jinja"),
                ("json", "json"),
                ("junos", "junos"),
                ("python", "python"),
                ("show (command output)", "show"),
                ("yaml", "yaml"),
            ] {
                if ui.button(label).clicked() {
                    action = Some(Action::Fence(tag));
                }
            }
            ui.separator();
            if ui.button("plain").on_hover_text("A code block with no colors").clicked() {
                action = Some(Action::Fence(""));
            }
        })
        .response
        .on_hover_text("Code block (fence)");

        if ui.button("—").on_hover_text("Horizontal line").clicked() {
            action = Some(Action::HorizontalRule);
        }
        if ui
            .button("Break")
            .on_hover_text(
                "Line break: ends the line with \\ so the next line starts on a new line in every \
                 Markdown reader (lines otherwise flow together). Click again to remove. Shift+Enter",
            )
            .clicked()
        {
            action = Some(Action::LineBreak);
        }
        // The three kinds of list share one menu. Each toggles: pick the
        // same one again to remove it, or another to switch the list over.
        ui.menu_button("List", |ui| {
            if ui.button("•  Bullets").clicked() {
                action = Some(Action::Bullets);
            }
            if ui.button("1.  Numbered").clicked() {
                action = Some(Action::Numbers);
            }
            if ui.button("[ ]  Checklist").on_hover_text("Type x in the brackets to tick an item").clicked() {
                action = Some(Action::Checklist);
            }
        })
        .response
        .on_hover_text("Bullet, numbered or checklist (pick again to remove)");

        // Table templates, or turn rows copied from Excel / CSV into a table.
        ui.menu_button("Table", |ui| {
            if ui.button("Port table").on_hover_text("Port / VLAN / Status / Description").clicked() {
                action = Some(Action::Table(format::PORT_TABLE));
            }
            if ui.button("IP plan").on_hover_text("VLAN / Subnet / Gateway / Purpose").clicked() {
                action = Some(Action::Table(format::IP_PLAN_TABLE));
            }
            ui.separator();
            if ui
                .button("From selection (Excel / CSV)")
                .on_hover_text("Paste rows from Excel or a CSV file, select them, then click: the first row becomes the header")
                .clicked()
            {
                action = Some(Action::TableFromSelection);
            }
        })
        .response
        .on_hover_text("Insert a table");
        // Quote and the GitHub-style callout boxes share one menu.
        ui.menu_button("Quote", |ui| {
            if ui.button("Quote  >").on_hover_text("Click again to remove").clicked() {
                action = Some(Action::Quote);
            }
            ui.separator();
            for (label, kind) in [
                ("Note", "NOTE"),
                ("Tip", "TIP"),
                ("Important", "IMPORTANT"),
                ("Warning", "WARNING"),
                ("Caution", "CAUTION"),
            ] {
                if ui.button(label).clicked() {
                    action = Some(Action::Callout(kind));
                }
            }
        })
        .response
        .on_hover_text("Quote, or a Note / Warning box");
        if ui.button("Link").on_hover_text("Link: select text first, then paste the address").clicked() {
            action = Some(Action::Link);
        }
        if ui.button("Image").on_hover_text("Insert an image (PNG, JPEG, GIF)").clicked() {
            action = Some(Action::PickImage);
        }
        if ui
            .button("Clear")
            .on_hover_text("Clear formatting: removes bold, italic, strikethrough and `code` \
                            from the selection (or the word at the cursor). Ctrl+Space")
            .clicked()
        {
            action = Some(Action::ClearFormat);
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
    kind: DocKind,
    text_size: f32,
}

/// Colors and fonts for the editor's Markdown highlighting.
/// Kept with a cache, so the text is only re-analyzed when it changes.
#[derive(Default)]
pub struct EditorLook {
    cache_key: Option<LookKey>,
    job: LayoutJob,
    /// Where the fenced code blocks are, as *character* ranges (egui counts
    /// characters), for drawing the dark bands behind them.
    blocks: Vec<Range<usize>>,
    /// The finished, indented galley and the wrap width it was laid out
    /// for. Indenting means copying the galley (see `layout`), so keep the
    /// result and re-use it until the text, the colors or the width change.
    galley: Option<std::sync::Arc<egui::Galley>>,
    galley_width: Option<f32>,
    /// The selection at the moment of a right-click, held until the button
    /// is let go (see `show`).
    right_click_kept: Option<CCursorRange>,
}

impl EditorLook {
    /// Call after colors change (theme.toml reloaded, Colors window),
    /// so the editor redraws with them.
    pub fn clear(&mut self) {
        self.cache_key = None;
    }

    /// The laid-out text, re-using the last one whenever nothing has
    /// changed.
    ///
    /// Three things are kept from frame to frame: the colored LayoutJob,
    /// where the code blocks are, and the finished galley. Scrolling
    /// changes none of them, so it must not rebuild - or even copy - any
    /// of it: on a long file, copying the job means copying the whole
    /// document and every color change in it, every frame.
    fn galley(&mut self, ui: &egui::Ui, text: &str, how: Looks, wrap_width: f32) -> std::sync::Arc<egui::Galley> {
        let Looks { mono, theme, marks, kind, text_size } = how;
        let fresh = matches!(&self.cache_key,
            Some(k) if k.text == text && k.mono == mono && k.dark == theme.dark && k.marks == *marks
                && k.kind == kind && k.text_size == text_size);

        // Same text, same colors, same width as last frame: hand back the
        // very same galley. This is the scrolling case, and it costs one
        // text comparison.
        if fresh
            && self.galley_width == Some(wrap_width)
            && let Some(galley) = &self.galley
        {
            return galley.clone();
        }

        if !fresh {
            self.job = build_job(text, how);
            // Dark bands go behind the code blocks of a Markdown document. A
            // config file has none: the whole editor is the terminal.
            self.blocks = match kind {
                DocKind::Markdown => md_style::code_blocks(text)
                    .into_iter()
                    .map(|r| format::byte_to_char(text, r.start)..format::byte_to_char(text, r.end))
                    .collect(),
                DocKind::Code(_) => Vec::new(),
            };
            self.cache_key = Some(LookKey { text: text.to_string(), mono, dark: theme.dark, marks: marks.clone(), kind, text_size });
            self.galley = None; // belongs to the old text
        }

        // Wrap early by the indent, so a row that is pushed in can't then
        // run off the right-hand edge of the pane. Only when there is
        // something to indent: plain prose keeps the full width.
        let mut base = self.job.clone();
        let room = if self.blocks.is_empty() { 0.0 } else { CODE_INDENT };
        base.wrap.max_width = (wrap_width - room).max(1.0);
        let mut galley = ui.painter().layout_job(base);
        // `make_mut` copies the galley out of egui's cache so we can move
        // its rows without disturbing the cached original.
        indent_code_rows(std::sync::Arc::make_mut(&mut galley), &self.blocks);
        self.galley = Some(galley.clone());
        self.galley_width = Some(wrap_width);
        galley
    }
}

/// Everything besides the text that decides how it's colored and laid out
/// (bundled so the layout function doesn't take a long list of arguments).
#[derive(Clone, Copy)]
struct Looks<'a> {
    mono: bool,
    theme: &'a Theme,
    marks: &'a Marks,
    kind: DocKind,
    /// View > Text size, in points.
    text_size: f32,
}

/// How far code lines are pushed in, in the editor: about one tab
/// (4 characters of the 14 px code font). Display only: the file text
/// isn't changed.
const CODE_INDENT: f32 = 32.0;
/// Corner rounding of the dark band behind a code block.
const BAND_CORNER: u8 = 6;

/// Push every row that belongs to a fenced code block in by `CODE_INDENT`,
/// so the whole block - including the extra rows a long line wraps onto -
/// sits on the dark band drawn behind it.
fn indent_code_rows(galley: &mut egui::Galley, blocks: &[Range<usize>]) {
    let mut char_at = 0;
    let mut b = 0; // the block we're looking at
    let mut widest = galley.rect.max.x;
    for row in &mut galley.rows {
        let row_start = char_at;
        char_at += row.char_count_including_newline().0;
        // Skip blocks that ended before this row (rows and blocks are in order).
        while b < blocks.len() && blocks[b].end <= row_start {
            b += 1;
        }
        if b < blocks.len() && blocks[b].start <= row_start {
            row.pos.x += CODE_INDENT;
            widest = widest.max(row.rect().right());
        }
    }
    // Keep the galley's own width in step with the rows we moved.
    galley.rect.max.x = widest;
}

/// The dark "terminal" bands behind the code blocks, plus a lighter title
/// strip on each opening ``` line. `origin` is where the text starts on
/// screen and `right` is how far the bands reach.
fn code_bands(galley: &egui::Galley, origin: egui::Pos2, blocks: &[Range<usize>], right: f32, theme: &Theme) -> Vec<egui::Shape> {
    let mut shapes = Vec::new();
    let left = origin.x + CODE_INDENT - 10.0;

    // Draw one block: (top, bottom, bottom of its first row).
    let mut draw = |top: f32, bottom: f32, title_bottom: f32| {
        let band = egui::Rect::from_min_max(egui::pos2(left, top - 3.0), egui::pos2(right, bottom + 3.0));
        shapes.push(egui::Shape::rect_filled(band, BAND_CORNER, theme.background()));
        let title = egui::Rect::from_min_max(band.min, egui::pos2(right, title_bottom));
        let top_corners = egui::CornerRadius { nw: BAND_CORNER, ne: BAND_CORNER, sw: 0, se: 0 };
        shapes.push(egui::Shape::rect_filled(title, top_corners, theme.title_bar()));
        shapes.push(egui::Shape::rect_stroke(
            band,
            BAND_CORNER,
            egui::Stroke::new(1.0, theme.border()),
            egui::StrokeKind::Inside,
        ));
    };

    // Walk the laid-out rows, counting characters, to see which rows fall
    // inside which block. Rows and blocks are both in order.
    let mut b = 0; // the block we're looking at
    let mut current: Option<(f32, f32, f32)> = None; // that block's rows so far
    let mut char_at = 0;
    for row in &galley.rows {
        let row_start = char_at;
        char_at += row.char_count_including_newline().0;
        // Finished with blocks that end before this row: draw them.
        while b < blocks.len() && blocks[b].end <= row_start {
            if let Some((top, bottom, title)) = current.take() {
                draw(top, bottom, title);
            }
            b += 1;
        }
        if b < blocks.len() && blocks[b].start <= row_start {
            let r = row.rect().translate(origin.to_vec2());
            current = Some(match current {
                None => (r.top(), r.bottom(), r.bottom()), // first row = title strip
                Some((top, _, title)) => (top, r.bottom(), title),
            });
        }
    }
    if let Some((top, bottom, title)) = current {
        draw(top, bottom, title);
    }
    shapes
}

/// The editor's own colors for Markdown (not the config-block colors,
/// which come from theme.toml). One set for dark, one for light.
/// The color of ordinary text in the editor; the preview uses it too, so
/// the two panes look the same (egui's default body gray is dimmer).
pub fn text_color(dark: bool) -> Color32 {
    md_color(Style::Normal, dark)
}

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
        // Code blocks sit on a dark terminal band in both themes, so they
        // use dark-theme shades either way.
        (Style::CodeBlock, _) => gray(200),
        (Style::Fence, _) => gray(120),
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

/// Text size (View > Text size) when nothing else is set, in points. The
/// editor and the preview both use it, so they match: prose at this size,
/// code one point smaller, headings scaled up from it.
pub const DEFAULT_TEXT_SIZE: f32 = 15.0;
/// The smallest and largest text size you can pick.
pub const TEXT_SIZES: std::ops::RangeInclusive<f32> = 10.0..=28.0;
/// Code is one point smaller than prose: monospace looks bigger at the same size.
pub fn code_size(text_size: f32) -> f32 {
    text_size - 1.0
}
pub const LINE_SPACING: f32 = 1.4; // line height = font size x this (the preview's code blocks use it too)

fn build_job(text: &str, how: Looks) -> LayoutJob {
    let Looks { mono, theme, marks, kind, text_size } = how;
    let mut job = LayoutJob::default();
    let (mark_bg, current_bg) = mark_colors(theme.dark);
    // `inline code` background: a shade darker than the editor.
    let code_bg = if theme.dark { Color32::from_gray(50) } else { crate::theme::LIGHT_INLINE_CODE };
    // Search highlights on the dark code bands always use the dark-theme shades.
    let (band_mark_bg, band_current_bg) = mark_colors(true);
    let mut m = 0; // index of the next search match that could apply

    // A Markdown document is styled as Markdown; a config file is colored
    // as its language from top to bottom.
    let pieces = match kind {
        DocKind::Markdown => md_style::style(text),
        DocKind::Code(lang) => code_pieces(text, lang),
    };
    for (range, style) in pieces {
        // Part of a fenced code block (drawn on a dark band, one tab in)?
        let in_block = matches!(style, Style::Fence | Style::CodeBlock | Style::Config(_));
        let code = in_block || style == Style::InlineCode;
        let (mark_bg, current_bg) = if in_block { (band_mark_bg, band_current_bg) } else { (mark_bg, current_bg) };
        let size = match style {
            // Six levels, each smaller than the last. Without the last
            // three, #### ##### and ###### all came out at body size and
            // looked the same as each other.
            Style::Heading(1) => text_size * 1.6,
            Style::Heading(2) => text_size * 1.4,
            Style::Heading(3) => text_size * 1.25,
            Style::Heading(4) => text_size * 1.15,
            Style::Heading(5) => text_size * 1.07,
            Style::Heading(6) => text_size,
            _ if code => code_size(text_size),
            _ => text_size,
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
            // No leading space: the code indent is applied to the finished
            // rows instead (see `indent_code_rows`), so that a line which
            // wraps gets it on every row, not just its first.
            job.append(&text[start..end], 0.0, part);
            start = end;
        }
    }
    job
}

/// A whole config file as styled pieces: colored as `lang`, or plain code
/// text for a .txt / .log file (None).
fn code_pieces(text: &str, lang: Option<highlight::Lang>) -> Vec<(Range<usize>, Style)> {
    let Some(lang) = lang else {
        return vec![(0..text.len(), Style::CodeBlock)];
    };
    // The highlighter hands back (text, kind) pieces that, put together,
    // are exactly the original text: turn them back into byte ranges.
    let mut at = 0;
    highlight::highlight(text, lang)
        .into_iter()
        .map(|(piece, kind)| {
            let range = at..at + piece.len();
            at += piece.len();
            (range, Style::Config(kind))
        })
        .collect()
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
    /// Put the view back at the top (a file was just opened).
    ///
    /// egui remembers how far each scroll area was scrolled, even across
    /// runs, so without this a short file opened after a long one would
    /// show an empty editor: the view would still be a page down, past
    /// the end of the new text.
    pub scroll_top: bool,
    /// Markdown, or a config file shown as it is (see `file_ops::doc_kind`).
    pub kind: DocKind,
    /// View > Text size, in points (the preview uses the same).
    pub text_size: f32,
}

/// What the editor did this frame.
pub struct Shown {
    /// The text was edited.
    pub changed: bool,
    /// Which byte of the text is at the top of the view. The preview
    /// follows this so the two panes show the same part of the document.
    pub top: usize,
    /// What was selected while the editor had the keyboard, or None if
    /// it didn't. Clicking a toolbar button takes the keyboard away and
    /// the selection goes with it, so app.rs keeps the last one and
    /// hands it back when a button asks what to work on.
    pub selection: Option<CCursorRange>,
    /// What was picked in the right-click menu this frame, if anything.
    pub menu: Option<MenuItem>,
}

/// Draw the editor.
pub fn show(ui: &mut egui::Ui, text: &mut String, look: &mut EditorLook, view: EditorView) -> Shown {
    let EditorView { theme, mono, refocus, marks, scroll_to, scroll_top, kind, text_size } = view;

    let mut changed = false;
    let mut top = 0;
    let mut selection = None;
    let mut menu = None; // what was picked in the right-click menu
    // egui's text box moves the cursor on a press of ANY mouse button, so
    // a right-click would throw away the selection before the menu opens.
    // Remember it now, and put it back after the text box has run.
    // It doesn't stop at the press: while the button is held it treats it as
    // a drag and pulls the selection in again, frame after frame. So the
    // saved selection is put back on every frame until the button comes up.
    let (pressed, held, released) =
        ui.input(|i| (i.pointer.secondary_pressed(), i.pointer.secondary_down(), i.pointer.secondary_released()));
    if pressed {
        look.right_click_kept = egui::TextEdit::load_state(ui.ctx(), editor_id())
            .and_then(|s| s.cursor.char_range())
            .filter(|range| !range.is_empty());
    }
    let kept = if pressed || held || released { look.right_click_kept } else { None };
    // The menu works from that same saved selection for as long as it's open:
    // pressing on a menu item takes the keyboard from the text box, and the
    // text box drops its selection when that happens - so a "live" check
    // would grey out Cut and Copy before the click was even finished.
    let menu_selection = look.right_click_kept;
    let mut menu_open = false;
    let mut area = egui::ScrollArea::vertical().id_salt("editor");
    if scroll_top {
        area = area.vertical_scroll_offset(0.0);
    }
    area
        .auto_shrink(false)
        // Always show the scroll bar, so it's clear there's more to scroll.
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .show(ui, |ui| {
            // The editor background and the dark code-block bands must be
            // painted *under* the text, but we only know where the rows are
            // after the text is laid out. So: reserve a spot in the paint
            // list now (it draws first = underneath), fill it in afterwards.
            let background_slot = ui.painter().add(egui::Shape::Noop);

            // The layouter is how egui lets us color the text ourselves: it's
            // called with the current text and returns the laid-out "galley".
            let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                // Not just layout_job: code lines that wrap need their
                // continuation rows indented onto the band as well.
                look.galley(ui, buf.as_str(), Looks { mono, theme, marks, kind, text_size }, wrap_width)
            };

            // .show() instead of ui.add() also hands back the laid-out text
            // (the "galley"), which we need for the bands and to find where
            // a search match is on screen.
            let output = egui::TextEdit::multiline(text)
                .id(editor_id())
                .layouter(&mut layouter)
                // Shown when the document is empty, so a new file doesn't
                // look like a blank, dead box.
                .hint_text("Start typing Markdown here, or use File > Open...")
                // See-through: we paint the background ourselves (above).
                .background_color(Color32::TRANSPARENT)
                .margin(egui::vec2(14.0, 12.0))
                .desired_width(f32::INFINITY)
                .desired_rows(40)
                .lock_focus(true) // Tab key types a tab instead of leaving the editor
                .show(ui);
            let response = output.response.response;
            changed = response.changed();
            if response.has_focus() {
                selection = output.state.cursor.char_range();
            }
            // A right-click: put back the selection the click moved.
            if let Some(range) = kept {
                let mut state = output.state.clone();
                state.cursor.set_char_range(Some(range));
                state.store(ui.ctx(), editor_id());
                selection = Some(range);
            }

            // The right-click menu, working from the selection saved when it
            // was opened (see `menu_selection` above).
            let has_selection = menu_selection.is_some();
            response.context_menu(|ui| {
                menu = context_menu(ui, has_selection, kind);
                // Cut, Copy and Paste go the same way as Ctrl+X / C / V: the
                // window sends the text box a cut, copy or paste, with the
                // keyboard put back in the editor so the text box takes it.
                let request = match menu {
                    Some(MenuItem::Cut) => Some(egui::ViewportCommand::RequestCut),
                    Some(MenuItem::Copy) => Some(egui::ViewportCommand::RequestCopy),
                    Some(MenuItem::Paste) => Some(egui::ViewportCommand::RequestPaste),
                    _ => None,
                };
                if let Some(request) = request {
                    // Put the saved selection back first: the click on the
                    // menu item cleared it.
                    if let Some(range) = menu_selection
                        && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id())
                    {
                        state.cursor.set_char_range(Some(range));
                        state.store(ui.ctx(), editor_id());
                    }
                    response.request_focus();
                    ui.ctx().send_viewport_cmd(request);
                }
            });
            menu_open = response.context_menu_opened();
            // Which line is at the top of the visible area? `clip_rect` is
            // what's on screen, `galley_pos` where the text starts, so the
            // difference is how far into the text we've scrolled.
            top = top_byte(&output.galley, output.galley_pos.y, ui.clip_rect().top(), text);

            // Now fill in the background: the editor color (soft dark gray or
            // off-white), then a dark band behind each code block.
            let corner = ui.visuals().widgets.inactive.corner_radius;
            // A config file: the whole editor is the terminal (its colors are
            // made for the dark code background, in both themes).
            let background = match kind {
                DocKind::Markdown => editor_background(theme.dark),
                DocKind::Code(_) => theme.background(),
            };
            let mut shapes = vec![egui::Shape::rect_filled(response.rect, corner, background)];
            shapes.extend(code_bands(&output.galley, output.galley_pos, &look.blocks, response.rect.right() - 6.0, theme));
            ui.painter().set(background_slot, egui::Shape::Vec(shapes));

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
    // The right-click is over once the button is up and the menu has closed.
    if !pressed && !held && !menu_open {
        look.right_click_kept = None;
    }
    Shown { changed, top, selection, menu }
}

/// What can be picked in the editor's right-click menu.
#[derive(Clone, PartialEq)]
pub enum MenuItem {
    /// Cut, Copy and Paste are handled here in the editor (they go to the
    /// text box, like the shortcuts); the app does nothing with them.
    Cut,
    Copy,
    Paste,
    SelectAll,
    /// A toolbar action: Bold, Italic, Link ...
    Format(Action),
}

/// Draw the right-click menu; returns what was picked.
/// Formatting is only offered for Markdown - a config file has no use for **bold**.
fn context_menu(ui: &mut egui::Ui, has_selection: bool, kind: DocKind) -> Option<MenuItem> {
    let mut picked = None;
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, keys: &str, what: MenuItem| {
        if ui.add_enabled(enabled, egui::Button::new(label).shortcut_text(keys)).clicked() {
            picked = Some(what);
            ui.close();
        }
    };
    item(ui, has_selection, "Cut", "Ctrl+X", MenuItem::Cut);
    item(ui, has_selection, "Copy", "Ctrl+C", MenuItem::Copy);
    item(ui, true, "Paste", "Ctrl+V", MenuItem::Paste);
    item(ui, true, "Select all", "Ctrl+A", MenuItem::SelectAll);
    if kind == DocKind::Markdown {
        ui.separator();
        item(ui, true, "Bold", "Ctrl+B", MenuItem::Format(Action::Bold));
        item(ui, true, "Italic", "Ctrl+I", MenuItem::Format(Action::Italic));
        item(ui, true, "Strikethrough", "Ctrl+Shift+X", MenuItem::Format(Action::Strike));
        item(ui, true, "Inline code", "", MenuItem::Format(Action::InlineCode));
        ui.separator();
        item(ui, true, "Link", "", MenuItem::Format(Action::Link));
        item(ui, true, "Line break", "Shift+Enter", MenuItem::Format(Action::LineBreak));
        ui.separator();
        item(ui, true, "Clear formatting", "Ctrl+Space", MenuItem::Format(Action::ClearFormat));
    }
    picked
}

/// The byte of `text` shown at the top of the editor.
///
/// Walks the laid-out rows until one reaches the top of the visible area,
/// counting characters as it goes. Rows are in order, so this stops as
/// soon as it gets there.
fn top_byte(galley: &egui::Galley, galley_y: f32, clip_top: f32, text: &str) -> usize {
    let want = clip_top - galley_y; // how far down the text we are
    let mut char_at = 0;
    for row in &galley.rows {
        if row.rect().bottom() >= want {
            return format::char_to_byte(text, char_at);
        }
        char_at += row.char_count_including_newline().0;
    }
    text.len()
}

/// Apply a toolbar action to the text at the current selection.
///
/// Steps: read the editor's saved state (cursor/selection), work out
/// the new text, then put the cursor where it belongs.
/// (Undo for toolbar edits is handled in app.rs.)
/// Returns the new selection, so the app can restore it when the editor
/// gets keyboard focus back.
pub fn apply(
    ctx: &egui::Context,
    text: &mut String,
    action: Action,
    remembered: Option<CCursorRange>,
) -> CCursorRange {
    let mut state = egui::TextEdit::load_state(ctx, editor_id()).unwrap_or_default();

    // Where to work. A toolbar button or menu takes the keyboard from the
    // editor, and the selection it had goes with it: ask the editor only
    // while it still has the keyboard, and otherwise use the one app.rs
    // remembered from the last frame it did. Without this, selecting a few
    // lines and clicking Bold, a fence, or Table > From selection acted on
    // an empty selection at the end of the file - so nothing happened.
    let live = ctx.memory(|m| m.has_focus(editor_id()));
    let old_range = state
        .cursor
        .char_range()
        .filter(|_| live)
        .or(remembered)
        .unwrap_or_else(|| CCursorRange::one(CCursor::end_of_str(text)));
    let [a, b] = old_range.sorted_cursors();
    let sel = format::char_to_byte(text, a.index.0)..format::char_to_byte(text, b.index.0);

    let Edit { text: new_text, selection } = match action {
        Action::Bold => format::wrap(text, sel, "**", "**", "bold"),
        Action::Italic => format::wrap(text, sel, "*", "*", "italic"),
        Action::Strike => format::wrap(text, sel, "~~", "~~", "strikethrough"),
        Action::ClearFormat => format::clear_format(text, sel),
        Action::InlineCode => format::wrap(text, sel, "`", "`", "code"),
        Action::Heading(level) => format::heading(text, sel, level),
        Action::HorizontalRule => format::horizontal_rule(text, sel),
        Action::LineBreak => format::line_breaks(text, sel),
        Action::BreakHere => format::break_here(text, sel),
        Action::Fence(tag) => format::fence(text, sel, tag),
        Action::Bullets => format::bullets(text, sel),
        Action::Numbers => format::numbers(text, sel),
        Action::Checklist => format::checklist(text, sel),
        Action::Table(template) => format::insert_block(text, sel, template),
        Action::TableFromSelection => format::table_from_selection(text, sel),
        Action::Quote => format::quote(text, sel),
        Action::Callout(kind) => format::callout(text, sel, kind),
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


#[cfg(test)]
mod tests {
    use super::*;

    /// The bug this guards against: clicking a toolbar button takes the
    /// keyboard from the editor, and the selection went with it, so the
    /// action ran against an empty selection at the end of the file -
    /// selecting lines and clicking Bold, a fence, or Table > From
    /// selection did nothing at all.
    #[test]
    fn a_toolbar_action_uses_the_remembered_selection() {
        let ctx = egui::Context::default();
        let mut text = "one\ntwo\n".to_string();
        // What the editor had before the click: the word "one".
        let had = CCursorRange::two(CCursor::new(0), CCursor::new(3));

        apply(&ctx, &mut text, Action::Bold, Some(had));
        assert_eq!(text, "**one**\ntwo\n");
    }

    /// With nothing remembered it still has to do something sensible:
    /// Bold with no selection puts a placeholder at the cursor.
    #[test]
    fn with_nothing_remembered_it_falls_back() {
        let ctx = egui::Context::default();
        let mut text = "one\n".to_string();
        apply(&ctx, &mut text, Action::Bold, None);
        assert!(text.starts_with("one\n**"), "{text}");
    }

    // ----- the right-click menu, driven through real egui frames ---------

    /// Runs the editor in a headless egui, one frame per call, the way the
    /// window would: mouse and keyboard events in, the clipboard and window
    /// requests out.
    struct Harness {
        ctx: egui::Context,
        text: String,
        look: EditorLook,
        theme: Theme,
        marks: Marks,
    }

    impl Harness {
        fn new(text: &str) -> Harness {
            Harness {
                ctx: egui::Context::default(),
                text: text.to_string(),
                look: EditorLook::default(),
                theme: Theme::default(),
                marks: Marks::default(),
            }
        }

        /// One frame. Returns what the editor reported, the text put on the
        /// clipboard, and the requests sent to the window.
        fn frame(&mut self, events: Vec<egui::Event>) -> (Shown, Vec<String>, Vec<egui::ViewportCommand>) {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let mut shown = None;
            let (text, look, theme, marks) = (&mut self.text, &mut self.look, &self.theme, &self.marks);
            let out = self.ctx.run_ui(raw, |ui| {
                let view = EditorView {
                    theme,
                    mono: false,
                    refocus: None,
                    marks,
                    scroll_to: None,
                    scroll_top: false,
                    kind: DocKind::Markdown,
                    text_size: DEFAULT_TEXT_SIZE,
                };
                shown = Some(show(ui, text, look, view));
            });
            let mut out = out;
            out.textures_delta.clear(); // no screen to upload fonts to
            let copied = out
                .platform_output
                .commands
                .iter()
                .filter_map(|c| match c {
                    egui::OutputCommand::CopyText(t) => Some(t.clone()),
                    _ => None,
                })
                .collect();
            let requests = out.viewport_output.values().flat_map(|v| v.commands.clone()).collect();
            (shown.expect("the editor ran"), copied, requests)
        }

        fn click(&mut self, button: egui::PointerButton, at: egui::Pos2) -> (Shown, Vec<String>, Vec<egui::ViewportCommand>) {
            let press = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() };
            self.frame(vec![egui::Event::PointerMoved(at), press(true)]);
            self.frame(vec![press(false)])
        }

        fn selection(&self) -> Option<Range<usize>> {
            let range = egui::TextEdit::load_state(&self.ctx, editor_id())?.cursor.char_range()?;
            let [a, b] = range.sorted_cursors();
            Some(a.index.0..b.index.0)
        }
    }

    /// Select "hello", right-click on it, and click `want` in the menu.
    /// Returns the harness right after the click, or None if no point below
    /// the right-click turned out to be that menu item. (egui places the
    /// menu at the pointer; trying points below it finds the item without
    /// hard-coding the menu's layout.)
    fn right_click_and_pick(want: MenuItem) -> Option<(Harness, Vec<egui::ViewportCommand>)> {
        use egui::PointerButton::{Primary, Secondary};
        let on_text = egui::pos2(40.0, 30.0);
        for dy in (4..200).step_by(4) {
            let mut h = Harness::new("hello world\nsecond line\n");
            h.frame(vec![]); // first layout
            h.click(Primary, on_text); // keyboard into the editor
            select(&h.ctx, &h.text, 0..5); // "hello"
            h.frame(vec![]);
            h.click(Secondary, on_text); // right-click on the text
            h.frame(vec![]); // the menu opens

            let at = on_text + egui::vec2(30.0, dy as f32);
            let press = |pressed| egui::Event::PointerButton { pos: at, button: Primary, pressed, modifiers: Default::default() };
            h.frame(vec![egui::Event::PointerMoved(at)]); // hover, like a real mouse
            h.frame(vec![press(true)]);
            let (shown, _, requests) = h.frame(vec![press(false)]);
            if shown.menu.as_ref() == Some(&want) {
                return Some((h, requests));
            }
        }
        None
    }

    /// The bug this guards against: pressing on a menu item takes the
    /// keyboard from the text box, which drops its selection - so Cut and
    /// Copy greyed themselves out mid-click and never fired. Paste (which
    /// doesn't need a selection) still worked.
    #[test]
    fn right_click_keeps_the_selection() {
        use egui::PointerButton::{Primary, Secondary};
        let mut h = Harness::new("hello world\nsecond line\n");
        h.frame(vec![]);
        let on_text = egui::pos2(40.0, 30.0);
        h.click(Primary, on_text);
        select(&h.ctx, &h.text, 0..5);
        h.frame(vec![]);
        h.click(Secondary, on_text); // would move the cursor to the click
        h.frame(vec![]);
        assert_eq!(h.selection(), Some(0..5));
    }

    #[test]
    fn right_click_copy_copies_the_selection() {
        let (mut h, requests) = right_click_and_pick(MenuItem::Copy).expect("Copy is in the menu and enabled");
        assert!(requests.contains(&egui::ViewportCommand::RequestCopy), "{requests:?}");
        assert_eq!(h.selection(), Some(0..5), "the selection is back for the copy");
        // The window answers RequestCopy with a Copy event, as for Ctrl+C.
        let (_, copied, _) = h.frame(vec![egui::Event::Copy]);
        assert_eq!(copied, vec!["hello".to_string()]);
    }

    #[test]
    fn right_click_cut_cuts_the_selection() {
        let (mut h, requests) = right_click_and_pick(MenuItem::Cut).expect("Cut is in the menu and enabled");
        assert!(requests.contains(&egui::ViewportCommand::RequestCut), "{requests:?}");
        let (shown, copied, _) = h.frame(vec![egui::Event::Cut]);
        assert_eq!(copied, vec!["hello".to_string()]);
        assert!(shown.changed);
        assert_eq!(h.text, " world\nsecond line\n");
    }
}
