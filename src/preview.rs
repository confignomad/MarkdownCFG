//! The right-hand pane: renders the Markdown.
//!
//! The Markdown library doesn't know about our terminal-style code blocks
//! or cisco/junos/bash highlighting, so we split the document into pieces first:
//!   - normal Markdown  -> drawn by egui_commonmark
//!   - ``` code blocks  -> drawn by us like a terminal window, colored with
//!     highlight.rs for cisco/junos/bash (plain text for other languages)
//!   - tables           -> drawn by us too, because egui_commonmark ignores
//!     a column's alignment (`:---:` center, `---:` right)
//!
//! Then we draw the pieces one after another, top to bottom.

use crate::highlight::{self, Lang};
use crate::theme::Theme;
use eframe::egui::{self, text::LayoutJob, FontId, TextFormat};
use std::ops::Range;
use egui_commonmark::{Alert, AlertBundle, CommonMarkCache, CommonMarkViewer};

/// One piece of the document.
///
/// An `enum` with data inside each variant: a Segment is *either*
/// Markdown text *or* a Code block.
#[derive(Debug, PartialEq)]
pub enum Segment<'a> {
    Markdown(&'a str),
    Code {
        /// The language if we color it (cisco, junos, bash), else None.
        lang: Option<Lang>,
        /// The tag after ``` as written ("python", or "" for none).
        tag: &'a str,
        body: &'a str,
        /// How far the opening ``` was indented. A block written inside a
        /// list item is indented to sit under the item's text; that indent
        /// belongs to the Markdown, not to the config, so it comes off
        /// again before the block is drawn.
        indent: usize,
    },
    /// A table: its lines, header row first, then the |---| row.
    Table(&'a str),
}

/// Add a stretch of Markdown to the pieces, cutting tables out of it.
///
/// A table starts at a row with a | in it that has the |---| row right
/// under it (with as many cells), at the start of the piece or after a
/// blank line or a heading. It runs until a blank line. Anything that
/// doesn't fit stays Markdown, for egui_commonmark to draw as before.
fn push_markdown<'a>(segments: &mut Vec<(usize, Segment<'a>)>, start: usize, md: &'a str) {
    use crate::format::{is_delimiter_row, table_cells};
    let lines: Vec<(usize, &str)> = md
        .split_inclusive('\n')
        .scan(0, |at, line| {
            let here = *at;
            *at += line.len();
            Some((here, line))
        })
        .collect();
    let mut md_from = 0; // where the Markdown not yet pushed begins
    let mut i = 0;
    while i < lines.len() {
        let (at, line) = lines[i];
        let indent = line.len() - line.trim_start_matches(' ').len();
        let after_break = i == 0 || {
            let above = lines[i - 1].1.trim();
            above.is_empty() || above.starts_with('#')
        };
        let starts_table = after_break
            && indent <= 3
            && line.contains('|')
            && lines.get(i + 1).is_some_and(|(_, next)| {
                is_delimiter_row(next) && table_cells(next).len() == table_cells(line).len()
            });
        if !starts_table {
            i += 1;
            continue;
        }
        // The table runs to the next blank line.
        let mut end = i + 2;
        while end < lines.len() && !lines[end].1.trim().is_empty() {
            end += 1;
        }
        let table_end = lines.get(end).map_or(md.len(), |(at, _)| *at);
        if md_from < at {
            segments.push((start + md_from, Segment::Markdown(&md[md_from..at])));
        }
        segments.push((start + at, Segment::Table(&md[at..table_end])));
        md_from = table_end;
        i = end;
    }
    if md_from < md.len() {
        segments.push((start + md_from, Segment::Markdown(&md[md_from..])));
    }
}

/// How far in the text of the current list item starts, in spaces.
///
/// A fence may be up to three spaces further in than whatever contains
/// it. At the top of the document that means three. Inside `1. `, whose
/// text starts three in, it means three *past* that - so the usual
/// four-space indent under a numbered item is still a fence, and not a
/// plain indented code block.
#[derive(Default)]
struct ListIndent(usize);

impl ListIndent {
    /// What a fence on the next line is measured against.
    fn base(&self) -> usize {
        self.0
    }

    /// Follow one line of the document.
    fn follow(&mut self, line: &str) {
        let line = line.trim_end_matches(['\n', '\r']);
        if line.trim().is_empty() {
            return; // a blank line doesn't end a list item
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if let Some(text_starts_at) = item_text_indent(&line[indent..], indent) {
            self.0 = text_starts_at;
        } else if indent < self.0 {
            // Less indented than the item's text and not a new item: the
            // list has ended and we're back at the top level.
            self.0 = 0;
        }
    }
}

/// For a line that starts a list item, where its text begins.
/// `-  Step one` starts a list item whose text begins three in.
fn item_text_indent(rest: &str, indent: usize) -> Option<usize> {
    let marker = if rest.starts_with(['-', '*', '+']) {
        1
    } else {
        // `1.` or `1)`, up to nine digits as CommonMark allows.
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits == 0 || digits > 9 || !rest[digits..].starts_with(['.', ')']) {
            return None;
        }
        digits + 1
    };
    let after = &rest[marker..];
    // A marker has to be followed by a space, or be an empty item.
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let spaces = after.len() - after.trim_start_matches(' ').len();
    // An empty item, or one followed by a lot of space, still starts its
    // text one space after the marker.
    Some(indent + marker + spaces.clamp(1, 4))
}

/// The fenced block we are inside while scanning.
struct Open<'a> {
    tag: &'a str,
    ch: char,
    len: usize,
    /// Where the opening ``` line begins (the piece starts here).
    fence_start: usize,
    /// Where the block's text begins.
    body_start: usize,
    /// Indent of the opening fence, taken off each line when it's drawn.
    indent: usize,
    /// What that fence was measured against (the list item's text start).
    base: usize,
}

/// Cut the document into Markdown pieces and code blocks.
///
/// The `'a` ("lifetime") tells Rust the pieces point into `text` and
/// can't outlive it. It lets us avoid copying the text - each Segment
/// is just a window onto the original.
pub fn split(text: &str) -> Vec<(usize, Segment<'_>)> {
    let mut segments = Vec::new();
    let mut md_start = 0; // where the current Markdown piece began
    let mut pos = 0; // byte position of the current line
    // Everything up to the matching closing fence belongs to the block, so a
    // ```cisco line shown *inside* a ````markdown example stays text.
    let mut open: Option<Open> = None;
    let mut list = ListIndent::default();

    for line in text.split_inclusive('\n') {
        let line_start = pos;
        pos += line.len();

        if let Some(block) = &open {
            // The closing fence is measured the same way the opening one was.
            if is_closing(parse_fence(line, block.base), block.ch, block.len) {
                let body = &text[block.body_start..line_start];
                segments.push((
                    block.fence_start,
                    Segment::Code {
                        lang: Lang::from_tag(block.tag),
                        tag: block.tag,
                        body,
                        indent: block.indent,
                    },
                ));
                open = None;
                md_start = pos;
            }
            continue;
        }

        // Follow the list structure first: this line may start an item, or
        // be far enough left to have ended one.
        list.follow(line);
        if let Some((ch, len, tag, indent)) = parse_fence(line, list.base()) {
            if md_start < line_start {
                push_markdown(&mut segments, md_start, &text[md_start..line_start]);
            }
            open = Some(Open {
                tag,
                ch,
                len,
                fence_start: line_start,
                body_start: pos,
                indent,
                base: list.base(),
            });
        }
    }

    // Reached the end of the file.
    if let Some(block) = open {
        // Block never closed: show what we have (like GitHub does).
        segments.push((
            block.fence_start,
            Segment::Code {
                lang: Lang::from_tag(block.tag),
                tag: block.tag,
                body: &text[block.body_start..],
                indent: block.indent,
            },
        ));
    } else if md_start < text.len() {
        push_markdown(&mut segments, md_start, &text[md_start..]);
    }
    segments
}

/// If `line` is a code fence (``` or ~~~), return its character, its
/// length, the language tag and how far it is indented.
///
/// `base` is where the text of the list item containing it starts, or 0
/// at the top level: a fence may sit up to three spaces past that.
fn parse_fence(line: &str, base: usize) -> Option<(char, usize, &str, usize)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent < base || indent - base > 3 {
        return None;
    }
    let rest = &line[indent..];
    let ch = rest.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let len = rest.len() - rest.trim_start_matches(ch).len();
    if len < 3 {
        return None;
    }
    let tag = rest[len..].split_whitespace().next().unwrap_or("");
    Some((ch, len, tag, indent))
}

/// A closing fence uses the same character, is at least as long as the
/// opening one, and has nothing after it.
fn is_closing(fence: Option<(char, usize, &str, usize)>, ch_open: char, len_open: usize) -> bool {
    matches!(fence, Some((ch, len, tag, _)) if ch == ch_open && len >= len_open && tag.is_empty())
}

/// Take up to `n` leading spaces off every line.
///
/// A block indented under a list item carries that indent on every line;
/// the config itself starts at the fence's indent, so this gives back the
/// text as it was written, with its own indentation intact.
fn dedent(code: &str, n: usize) -> String {
    if n == 0 {
        return code.to_string();
    }
    let mut out = String::with_capacity(code.len());
    for (i, line) in code.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let spaces = line.len() - line.trim_start_matches(' ').len();
        out.push_str(&line[spaces.min(n)..]);
    }
    out
}

/// Where each piece of the document ended up, from the last time the
/// preview was drawn.
///
/// The preview can only be scrolled to a place in the document if we know
/// where that place ended up on screen, and we only know that *after*
/// drawing. So the map is measured each frame and used on the next one:
/// a frame behind, which nobody can see while scrolling.
#[derive(Default)]
pub struct PreviewState {
    /// For each piece: its byte range in the text, and its top and bottom
    /// in the preview, measured from the top of the whole preview.
    pieces: Vec<(Range<usize>, Range<f32>)>,
}

impl PreviewState {
    /// How far down the preview a byte of the document is, or None if the
    /// map is empty or doesn't reach that far.
    fn offset_of(&self, byte: usize) -> Option<f32> {
        let piece = self.pieces.iter().find(|(source, _)| source.contains(&byte))?;
        let (source, y) = piece;
        // Where in the piece the byte falls, 0.0 at its start and 1.0 at
        // its end, so a long piece of prose scrolls smoothly too.
        let through = if source.len() > 1 {
            (byte - source.start) as f32 / (source.len() - 1) as f32
        } else {
            0.0
        };
        Some(y.start + (y.end - y.start) * through)
    }
}

/// What the preview needs each frame, besides the text itself.
pub struct PreviewView<'a> {
    pub theme: &'a Theme,
    /// The folder of the open file, so `![](img/x.png)` finds img/x.png
    /// next to your .md file.
    pub image_base: &'a str,
    /// Put the view back at the top: a file was just opened. egui
    /// remembers how far a scroll area was scrolled, even across runs.
    pub scroll_top: bool,
    /// Scroll so this byte of the document is at the top: the editor has
    /// been scrolled and the preview is following it. None leaves the
    /// preview where the reader put it.
    pub follow: Option<usize>,
    /// View > Text size, in points: the same as the editor's.
    pub text_size: f32,
}

/// Make the preview's text the same size and color as the editor's.
///
/// The Markdown library sizes everything from egui's text styles (Body for
/// text, Monospace for code, Heading for # titles) and colors plain text
/// with egui's default text color. Changing them on this `ui` only affects
/// the preview, not the menus or dialogs.
fn use_text_size(ui: &mut egui::Ui, text_size: f32, dark: bool) {
    use egui::TextStyle;
    ui.visuals_mut().widgets.noninteractive.fg_stroke.color = crate::editor::text_color(dark);
    let code = crate::editor::code_size(text_size);
    let styles = &mut ui.style_mut().text_styles;
    for (style, size) in [
        (TextStyle::Body, text_size),
        (TextStyle::Monospace, code),
        // The editor's # heading is 1.6x the text size; the library scales
        // the smaller heading levels down from this one.
        (TextStyle::Heading, text_size * 1.6),
        (TextStyle::Small, text_size * 0.75),
    ] {
        if let Some(font) = styles.get_mut(&style) {
            font.size = size;
        }
    }
}

/// Draw the whole preview.
pub fn show(ui: &mut egui::Ui, cache: &mut CommonMarkCache, text: &str, view: PreviewView, state: &mut PreviewState) {
    let PreviewView { theme, image_base, scroll_top, follow, text_size } = view;
    use_text_size(ui, text_size, theme.dark);
    let mut area = egui::ScrollArea::vertical().id_salt("preview");
    if scroll_top {
        area = area.vertical_scroll_offset(0.0);
    } else if let Some(offset) = follow.and_then(|byte| state.offset_of(byte)) {
        area = area.vertical_scroll_offset(offset);
    }
    area
        .auto_shrink(false)
        // Always show the scroll bar, so it's clear there's more to scroll.
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .show(ui, |ui| {
            if text.trim().is_empty() {
                ui.add_space(8.0);
                ui.weak("The preview appears here as you type.");
                return;
            }
            // Reference links are defined once and used anywhere in the
            // document, so every piece needs the same list of definitions.
            let defs = link_definitions(text);
            let pieces = split(text);
            // Everything is measured from the top of the preview's content,
            // which is where the scroll offset is measured from too.
            let top = ui.min_rect().top();
            let visible = ui.clip_rect();
            let mut map = Vec::with_capacity(pieces.len());

            for (i, (start, segment)) in pieces.iter().enumerate() {
                // Each piece runs until the next one starts.
                let end = pieces.get(i + 1).map_or(text.len(), |(next, _)| *next);
                let source = *start..end;
                let y = ui.cursor().top();

                // How tall this piece was last time, if it is still the same
                // piece. Drawing a piece means parsing and laying out its
                // Markdown, so on a long document most of the work is for
                // text nobody can see: leave a gap of the same height
                // instead, and everything below it stays where it was.
                let was_tall = state
                    .pieces
                    .get(i)
                    .filter(|(before, _)| *before == source)
                    .map(|(_, y)| y.end - y.start);
                if let Some(height) = was_tall
                    && (y + height < visible.top() || y > visible.bottom())
                {
                    ui.add_space(height);
                    map.push((source, y - top..y + height - top));
                    continue;
                }

                // push_id gives each piece its own ID so egui doesn't
                // mix up widgets from different pieces.
                let drawn = ui.push_id(i, |ui| match segment {
                    Segment::Markdown(md) => {
                        // Definitions render as nothing, so adding them to
                        // the end of a piece only makes its links work.
                        let md = if defs.is_empty() {
                            std::borrow::Cow::Borrowed(*md)
                        } else {
                            std::borrow::Cow::Owned(format!("{md}\n\n{defs}"))
                        };
                        CommonMarkViewer::new()
                            .default_implicit_uri_scheme(image_base)
                            .alerts(alerts())
                            .show(ui, cache, &md);
                    }
                    Segment::Code { lang, tag, body, indent } => {
                        code_block(ui, body, *lang, tag, theme, *indent)
                    }
                    Segment::Table(rows) => table(ui, rows, &defs, theme.dark),
                });
                let rect = drawn.response.rect;
                map.push((source, rect.top() - top..rect.bottom() - top));
            }
            *state = PreviewState { pieces: map };
        });
}

/// The Note / Tip / Important / Warning / Caution boxes (`> [!WARNING]`).
/// Same as the library's GitHub-style set, but with plain-character icons:
/// its emoji icons (💡 ⚠ ...) show as empty boxes because we don't ship
/// the emoji fonts (keeps the .exe small).
fn alerts() -> AlertBundle {
    let alert = |r, g, b, icon, id: &str, label: &str| Alert {
        accent_color: egui::Color32::from_rgb(r, g, b),
        icon,
        identifier: id.to_owned(),
        identifier_rendered: label.to_owned(),
    };
    AlertBundle::from_alerts(vec![
        alert(10, 80, 210, 'i', "NOTE", "Note"),
        alert(0, 130, 20, '*', "TIP", "Tip"),
        alert(150, 30, 140, '!', "IMPORTANT", "Important"),
        alert(200, 120, 0, '!', "WARNING", "Warning"),
        alert(220, 0, 0, '!', "CAUTION", "Caution"),
    ])
}

/// Every link reference definition in the document, as lines.
///
/// `[rfc]: https://example.com` on a line of its own defines a link that
/// `[text][rfc]` can then use. The preview draws the document in pieces -
/// one per code block - and each piece only knows about the definitions
/// inside it, so a link defined at the bottom of the file wouldn't work
/// higher up. Collecting them here lets every piece get the whole list.
pub fn link_definitions(text: &str) -> String {
    let blocks = crate::md_style::code_blocks(text);
    let mut defs = String::new();
    let mut b = 0; // the code block we're looking at
    let mut at = 0; // byte offset of the line we're on

    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        // Skip blocks that ended before this line (both are in order).
        while b < blocks.len() && blocks[b].end <= start {
            b += 1;
        }
        // A definition inside a ``` block is code, not a definition.
        let in_block = b < blocks.len() && blocks[b].start <= start;
        if !in_block && is_definition(line) {
            defs.push_str(line.trim_end_matches(['\n', '\r']));
            defs.push('\n');
        }
    }
    defs
}

/// Is this line `[label]: somewhere`? Up to three spaces in front, as
/// with a heading; four would make it an indented code block.
fn is_definition(line: &str) -> bool {
    let line = line.trim_end_matches(['\n', '\r']);
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return false;
    }
    let Some(rest) = line[indent..].strip_prefix('[') else {
        return false;
    };
    // The label runs to "]:", and can't hold another "[".
    match rest.split_once("]:") {
        Some((label, destination)) => {
            !label.is_empty() && !label.contains('[') && !destination.trim().is_empty()
        }
        None => false,
    }
}

/// Draw a table, each column lined up the way its |---| cell says:
/// `:---` left (also the default), `:---:` center, `---:` right.
/// Looks like egui_commonmark's own tables: a light box, striped rows,
/// scrolls sideways if it's too wide. The header row is bold.
fn table(ui: &mut egui::Ui, rows: &str, defs: &str, dark: bool) {
    use crate::format::table_cells;
    let lines: Vec<&str> = rows.lines().filter(|l| !l.trim().is_empty()).collect();
    let Some((header, rest)) = lines.split_first() else {
        return;
    };
    let delimiter = rest.first().copied().unwrap_or("");
    let aligns: Vec<egui::Align> = table_cells(delimiter)
        .iter()
        .map(|c| {
            let cell = delimiter[c.clone()].trim();
            match (cell.starts_with(':'), cell.ends_with(':')) {
                (true, true) => egui::Align::Center,
                (false, true) => egui::Align::Max, // right
                _ => egui::Align::Min,             // left
            }
        })
        .collect();
    let columns = aligns.len();
    let id = ui.scope_id().with("table");
    ui.add_space(4.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt(id.with("scroll")).show(ui, |ui| {
            egui::Grid::new(id).striped(true).show(ui, |ui| {
                let body = rest.iter().skip(1);
                for (r, row) in std::iter::once(header).chain(body).enumerate() {
                    let cells = table_cells(row);
                    // Short rows are filled out, long ones cut, as in GitHub.
                    for (c, align) in aligns.iter().enumerate().take(columns) {
                        let cell = cells.get(c).map_or("", |range| row[range.clone()].trim());
                        ui.with_layout(egui::Layout::top_down(*align), |ui| {
                            table_cell(ui, cell, defs, r == 0, dark);
                        });
                    }
                    ui.end_row();
                }
            });
        });
    });
    ui.add_space(4.0);
}

/// One table cell: its inline Markdown (**bold**, *italic*, `code`,
/// ~~strike~~, links) as one label, so the column can line it up. A cell
/// with a link opens it when clicked.
fn table_cell(ui: &mut egui::Ui, cell: &str, defs: &str, header: bool, dark: bool) {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let body = egui::TextStyle::Body.resolve(ui.style());
    let code = egui::TextStyle::Monospace.resolve(ui.style());
    let text_color = ui.visuals().widgets.noninteractive.fg_stroke.color;
    let link_color = ui.visuals().hyperlink_color;
    let code_bg = if dark { egui::Color32::from_gray(45) } else { egui::Color32::from_gray(225) };
    // What the text is right now, as the events go by.
    let (mut strong, mut italic, mut strike) = (header as u32, 0u32, 0u32);
    let mut link: Option<String> = None;
    let mut first_link: Option<String> = None;
    let mut job = LayoutJob::default();
    // The link definitions go along so [text][ref] works in a cell too.
    let source = format!("{cell}\n\n{defs}");
    for event in Parser::new_ext(&source, Options::ENABLE_STRIKETHROUGH) {
        let add = |job: &mut LayoutJob, text: &str, is_code: bool| {
            let mut format = TextFormat::simple(if is_code { code.clone() } else { body.clone() }, text_color);
            if strong > 0 {
                // egui has no bold font: a brighter color stands in, as in egui_commonmark.
                format.color = ui.visuals().strong_text_color();
            }
            format.italics = italic > 0;
            if strike > 0 {
                format.strikethrough = egui::Stroke::new(1.0, format.color);
            }
            if is_code {
                format.background = code_bg;
            }
            if link.is_some() {
                format.color = link_color;
                format.underline = egui::Stroke::new(1.0, link_color);
            }
            job.append(text, 0.0, format);
        };
        match event {
            Event::Start(Tag::Strong) => strong += 1,
            Event::End(TagEnd::Strong) => strong = strong.saturating_sub(1),
            Event::Start(Tag::Emphasis) => italic += 1,
            Event::End(TagEnd::Emphasis) => italic = italic.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => strike += 1,
            Event::End(TagEnd::Strikethrough) => strike = strike.saturating_sub(1),
            Event::Start(Tag::Link { dest_url, .. }) => {
                first_link.get_or_insert_with(|| dest_url.to_string());
                link = Some(dest_url.to_string());
            }
            Event::End(TagEnd::Link) => link = None,
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => add(&mut job, &t, false),
            Event::Code(t) => add(&mut job, &t, true),
            Event::SoftBreak | Event::HardBreak => add(&mut job, " ", false),
            _ => {} // paragraphs, image tags (their alt text comes as Text)
        }
    }
    match first_link {
        Some(url) => {
            let response = ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend).sense(egui::Sense::click())).on_hover_text(&url);
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        }
        None => {
            // One line per cell, like egui_commonmark: a wide table scrolls sideways.
            ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
        }
    }
}

/// How far code blocks are pushed in from the left: about one tab
/// (4 characters of 13 px monospace). Only the display is indented;
/// the Markdown text itself stays standard.
pub const CODE_INDENT: f32 = 28.0;

/// Corner rounding of a code block, in pixels.
const CORNER: u8 = 6;

/// Draw one cisco/junos/bash block like a small terminal window:
/// a title bar with the language and a Copy button (copies just the
/// config), then the colored text on a near-black background.
fn code_block(ui: &mut egui::Ui, body: &str, lang: Option<Lang>, tag: &str, theme: &Theme, indent: usize) {
    // A LayoutJob is a piece of text where each part can have its own
    // color/font. We add one part per highlighted token.
    let mut job = LayoutJob::default();
    // The preview's code size (set by `use_text_size`, to match the editor).
    let font: FontId = egui::TextStyle::Monospace.resolve(ui.style());
    // A block written inside a list item is indented to sit under the
    // item's text; that indent is Markdown, not config, so take it off.
    let dedented = dedent(body.trim_end_matches('\n'), indent);
    let code = dedented.as_str();
    // Same line spacing as the editor, so a config reads the same in both panes.
    let line_height = Some(font.size * crate::editor::LINE_SPACING);
    let format = |color| TextFormat { line_height, ..TextFormat::simple(font.clone(), color) };
    match lang {
        Some(lang) => {
            for (piece, kind) in highlight::highlight(code, lang) {
                job.append(&piece, 0.0, format(theme.color_for(&piece, kind)));
            }
        }
        // A language we don't color (python, plain ```): one plain color.
        None => job.append(code, 0.0, format(theme.color(highlight::Kind::Text))),
    }
    // Title bar label: "cisco", "python" ... or "text" for a plain ``` block.
    let label = match lang {
        Some(lang) => lang.label(),
        None if tag.is_empty() => "text",
        None => tag,
    };

    // The outer frame: the whole "window", with a thin border.
    // outer_margin = space *outside* the frame: one tab in on the left,
    // a little air above and below. (Don't put the block in a ui.horizontal
    // row for the indent: a row squeezes it to one line high and the text
    // disappears.)
    egui::Frame::new()
        .outer_margin(egui::Margin { left: CODE_INDENT as i8, right: 0, top: 6, bottom: 6 })
        .fill(theme.background())
        .stroke(egui::Stroke::new(1.0, theme.border()))
        .corner_radius(CORNER)
        .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0; // title bar sits right on top of the text

                // Title bar: lighter strip, rounded only at the top corners.
                egui::Frame::new()
                    .fill(theme.title_bar())
                    .corner_radius(egui::CornerRadius { nw: CORNER, ne: CORNER, sw: 0, se: 0 })
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(label).small().color(theme.color(highlight::Kind::Comment)));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // Fixed dark-button colors, so it looks the same in
                                // the light theme as in the dark one.
                                let copy = egui::Button::new(egui::RichText::new("Copy").small().color(egui::Color32::from_gray(220)))
                                    .fill(egui::Color32::from_gray(60))
                                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_gray(90)));
                                if ui.add(copy).on_hover_text("Copy this block (just the config)").clicked() {
                                    // Copy what's shown, without the list indent.
                                    ui.ctx().copy_text(code.to_string());
                                }
                            });
                        });
                    });

                // The code. Long lines scroll sideways instead of wrapping
                // (a wrapped line would look like two commands).
                egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                    egui::ScrollArea::horizontal()
                        // Full width; only as tall as the code.
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
                        });
                });
            });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_cisco_block_out() {
        let doc = "# Title\n\n```cisco\nhostname R1\n```\n\nAfter\n";
        assert_eq!(
            parts(doc),
            vec![
                Segment::Markdown("# Title\n\n"),
                Segment::Code { lang: Some(Lang::Cisco), tag: "cisco", body: "hostname R1\n", indent: 0 },
                Segment::Markdown("\nAfter\n"),
            ]
        );
    }

    /// The pieces without their offsets, for tests about the pieces.
    fn parts(doc: &str) -> Vec<Segment<'_>> {
        split(doc).into_iter().map(|(_, piece)| piece).collect()
    }

    /// Just the tags of the code blocks a document splits into.
    fn blocks(doc: &str) -> Vec<(&str, usize)> {
        parts(doc)
            .into_iter()
            .filter_map(|s| match s {
                Segment::Code { tag, indent, .. } => Some((tag, indent)),
                Segment::Markdown(_) | Segment::Table(_) => None,
            })
            .collect()
    }

    #[test]
    fn fence_indented_under_a_list_item() {
        // Four spaces under "1. " is a fence: the item's text starts three
        // in, so the fence is only one space past its container.
        let doc = "1. First step:\n\n    ```cisco\n    hostname R1\n    ```\n\n2. Second step.\n";
        assert_eq!(blocks(doc), vec![("cisco", 4)]);
        // Two spaces under "- " likewise.
        let doc = "- Step one:\n\n  ```bash\n  echo hi\n  ```\n";
        assert_eq!(blocks(doc), vec![("bash", 2)]);
    }

    #[test]
    fn four_spaces_at_the_top_level_is_not_a_fence() {
        // No list to sit under: four spaces means an indented code block,
        // which egui_commonmark draws itself.
        let doc = "Some text.\n\n    ```cisco\n    hostname R1\n    ```\n";
        assert_eq!(blocks(doc), vec![]);
        assert!(matches!(parts(doc).as_slice(), [Segment::Markdown(_)]));
    }

    #[test]
    fn a_list_that_has_ended_stops_counting() {
        // The paragraph is back at the left, so the fence after it is a
        // top-level one and four spaces would be too far in.
        let doc = "- Step one\n\nBack to a paragraph.\n\n    ```cisco\n    hostname R1\n    ```\n";
        assert_eq!(blocks(doc), vec![]);
    }

    #[test]
    fn the_list_indent_comes_off_the_block() {
        // Only the fence's own indent goes: the config keeps its shape.
        assert_eq!(dedent("interface Gi1/0/1\n ip address 10.0.0.1\n", 0), "interface Gi1/0/1\n ip address 10.0.0.1\n");
        assert_eq!(
            dedent("    interface Gi1/0/1\n     ip address 10.0.0.1\n", 4),
            "interface Gi1/0/1\n ip address 10.0.0.1\n"
        );
        // A line that is less indented than the fence just loses what it has.
        assert_eq!(dedent("  short\n    normal\n", 4), "short\nnormal\n");
    }

    #[test]
    fn pieces_say_where_they_start() {
        // The preview maps these offsets onto the screen to scroll along
        // with the editor, so they have to line up with the text.
        let doc = "# Title\n\n```cisco\nhostname R1\n```\n\nAfter\n";
        let pieces = split(doc);
        let starts: Vec<usize> = pieces.iter().map(|(start, _)| *start).collect();
        assert_eq!(starts, vec![0, 9, 34]);
        assert!(doc[9..].starts_with("```cisco"));
        assert!(doc[34..].starts_with("\nAfter"));
    }

    #[test]
    fn collects_reference_definitions() {
        let doc = "See [one][a] and [two][b].\n\n[a]: https://example.com\n   [b]: https://example.org \"Title\"\n";
        assert_eq!(
            link_definitions(doc),
            "[a]: https://example.com\n   [b]: https://example.org \"Title\"\n"
        );
    }

    #[test]
    fn definitions_inside_code_blocks_are_code() {
        let doc = "```bash\n[a]: not-a-definition\n```\n\n[b]: https://example.com\n";
        assert_eq!(link_definitions(doc), "[b]: https://example.com\n");
    }

    #[test]
    fn lines_that_only_look_like_definitions() {
        // A link in a sentence, an image, an empty destination, deep indent.
        let doc = "[text][ref] in a sentence.\n![alt](x.png)\n[a]:\n    [b]: https://example.com\n";
        assert_eq!(link_definitions(doc), "");
    }

    #[test]
    fn no_definitions_at_all() {
        assert_eq!(link_definitions("# Title\n\nJust text.\n"), "");
    }

    #[test]
    fn other_languages_are_plain_code_blocks() {
        // Still drawn as a terminal block, just without colors.
        let doc = "```rust\nlet x = 1;\n```\n";
        assert_eq!(parts(doc), vec![Segment::Code { lang: None, tag: "rust", body: "let x = 1;\n", indent: 0 }]);
        let doc = "```\nshow version\n```\n";
        assert_eq!(parts(doc), vec![Segment::Code { lang: None, tag: "", body: "show version\n", indent: 0 }]);
    }

    #[test]
    fn cisco_inside_another_block_is_left_alone() {
        // A Markdown example *showing* a cisco fence must not be highlighted:
        // it's all one plain "markdown" block.
        let doc = "````markdown\n```cisco\nhostname R1\n```\n````\n";
        assert_eq!(
            parts(doc),
            vec![Segment::Code { lang: None, tag: "markdown", body: "```cisco\nhostname R1\n```\n", indent: 0 }]
        );
    }

    #[test]
    fn junos_and_unclosed_block() {
        let doc = "~~~junos\nset system host-name R2\n";
        assert_eq!(
            parts(doc),
            vec![Segment::Code { lang: Some(Lang::Junos), tag: "junos", body: "set system host-name R2\n", indent: 0 }]
        );
    }

    #[test]
    fn empty_document() {
        assert!(split("").is_empty());
    }
    #[test]
    fn tables_are_their_own_pieces() {
        let doc = "Intro\n\n| a | b |\n|:---|---:|\n| 1 | 2 |\n\nAfter\n";
        assert_eq!(
            parts(doc),
            vec![
                Segment::Markdown("Intro\n\n"),
                Segment::Table("| a | b |\n|:---|---:|\n| 1 | 2 |\n"),
                Segment::Markdown("\nAfter\n"),
            ]
        );
        // A | in a sentence, or a table glued to a paragraph, stays Markdown.
        assert_eq!(parts("a | b\nnot a table\n"), vec![Segment::Markdown("a | b\nnot a table\n")]);
        assert_eq!(parts("text\n| a |\n|---|\n"), vec![Segment::Markdown("text\n| a |\n|---|\n")]);
    }
}

#[cfg(test)]
mod timing {
    /// Not a test of behaviour: prints what the two whole-document scans
    /// cost on every frame, so that a decision to cache them is based on a
    /// number. On a 4,000-line file they came to 1.5% of one core at 60
    /// frames a second, which is why they are not cached. Run with:
    ///
    ///   MDCFG_DOC=big.md cargo test --release timing -- --nocapture --ignored
    #[test]
    #[ignore]
    fn per_frame_scans() {
        let path = std::env::var("MDCFG_DOC").expect("set MDCFG_DOC to a .md file");
        let text = std::fs::read_to_string(path).unwrap();
        let rounds = 200;

        let start = std::time::Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(super::split(std::hint::black_box(&text)));
        }
        let split = start.elapsed() / rounds;

        let start = std::time::Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(super::link_definitions(std::hint::black_box(&text)));
        }
        let defs = start.elapsed() / rounds;

        println!("document: {} bytes, {} lines", text.len(), text.lines().count());
        println!("  split():            {split:?} per call");
        println!("  link_definitions(): {defs:?} per call");
        println!("  both, at 60 fps:    {:.1}% of one core",
                 (split + defs).as_secs_f64() * 60.0 * 100.0);
    }
}
