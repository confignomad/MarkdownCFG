//! The right-hand pane: renders the Markdown.
//!
//! The Markdown library doesn't know about our terminal-style code blocks
//! or cisco/junos/bash highlighting, so we split the document into pieces first:
//!   - normal Markdown  -> drawn by egui_commonmark
//!   - ``` code blocks  -> drawn by us like a terminal window, colored with
//!     highlight.rs for cisco/junos/bash (plain text for other languages)
//!
//! Then we draw the pieces one after another, top to bottom.

use crate::highlight::{self, Lang};
use crate::theme::Theme;
use eframe::egui::{self, text::LayoutJob, FontId, TextFormat};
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
    },
}

/// Cut the document into Markdown pieces and code blocks.
///
/// The `'a` ("lifetime") tells Rust the pieces point into `text` and
/// can't outlive it. It lets us avoid copying the text - each Segment
/// is just a window onto the original.
pub fn split(text: &str) -> Vec<Segment<'_>> {
    let mut segments = Vec::new();
    let mut md_start = 0; // where the current Markdown piece began
    let mut pos = 0; // byte position of the current line
    // When inside a code block: (tag, fence, body start).
    // Everything up to the matching closing fence belongs to the block, so a
    // ```cisco line shown *inside* a ````markdown example stays text.
    let mut open: Option<(&str, (char, usize), usize)> = None;

    for line in text.split_inclusive('\n') {
        let line_start = pos;
        pos += line.len();
        let fence = parse_fence(line);

        if let Some((tag, fence_open, body_start)) = open {
            if is_closing(fence, fence_open) {
                let body = &text[body_start..line_start];
                segments.push(Segment::Code { lang: Lang::from_tag(tag), tag, body });
                open = None;
                md_start = pos;
            }
            continue;
        }

        if let Some((ch, len, tag)) = fence {
            if md_start < line_start {
                segments.push(Segment::Markdown(&text[md_start..line_start]));
            }
            open = Some((tag, (ch, len), pos));
        }
    }

    // Reached the end of the file.
    if let Some((tag, _, body_start)) = open {
        // Block never closed: show what we have (like GitHub does).
        segments.push(Segment::Code { lang: Lang::from_tag(tag), tag, body: &text[body_start..] });
    } else if md_start < text.len() {
        segments.push(Segment::Markdown(&text[md_start..]));
    }
    segments
}

/// If `line` is a code fence (``` or ~~~, up to 3 spaces of indent),
/// return (fence char, fence length, language tag).
fn parse_fence(line: &str) -> Option<(char, usize, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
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
    Some((ch, len, tag))
}

/// A closing fence uses the same character, is at least as long as the
/// opening one, and has nothing after it.
fn is_closing(fence: Option<(char, usize, &str)>, open: (char, usize)) -> bool {
    matches!(fence, Some((ch, len, tag)) if ch == open.0 && len >= open.1 && tag.is_empty())
}

/// Draw the whole preview.
///
/// `image_base` is the folder of the open file, so `![](img/x.png)`
/// finds img/x.png next to your .md file.
pub fn show(
    ui: &mut egui::Ui,
    cache: &mut CommonMarkCache,
    text: &str,
    theme: &Theme,
    image_base: &str,
    // Put the view back at the top (a file was just opened). egui remembers
    // how far a scroll area was scrolled, even across runs.
    scroll_top: bool,
) {
    let mut area = egui::ScrollArea::vertical().id_salt("preview");
    if scroll_top {
        area = area.vertical_scroll_offset(0.0);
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
            for (i, segment) in split(text).into_iter().enumerate() {
                // push_id gives each piece its own ID so egui doesn't
                // mix up widgets from different pieces.
                ui.push_id(i, |ui| match segment {
                    Segment::Markdown(md) => {
                        // Definitions render as nothing, so adding them to
                        // the end of a piece only makes its links work.
                        let md = if defs.is_empty() {
                            std::borrow::Cow::Borrowed(md)
                        } else {
                            std::borrow::Cow::Owned(format!("{md}\n\n{defs}"))
                        };
                        CommonMarkViewer::new()
                            .default_implicit_uri_scheme(image_base)
                            .alerts(alerts())
                            .show(ui, cache, &md);
                    }
                    Segment::Code { lang, tag, body } => code_block(ui, body, lang, tag, theme),
                });
            }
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

/// How far code blocks are pushed in from the left: about one tab
/// (4 characters of 13 px monospace). Only the display is indented;
/// the Markdown text itself stays standard.
pub const CODE_INDENT: f32 = 28.0;

/// Corner rounding of a code block, in pixels.
const CORNER: u8 = 6;

/// Draw one cisco/junos/bash block like a small terminal window:
/// a title bar with the language and a Copy button (copies just the
/// config), then the colored text on a near-black background.
fn code_block(ui: &mut egui::Ui, body: &str, lang: Option<Lang>, tag: &str, theme: &Theme) {
    // A LayoutJob is a piece of text where each part can have its own
    // color/font. We add one part per highlighted token.
    let mut job = LayoutJob::default();
    let font = FontId::monospace(13.0);
    let code = body.trim_end_matches('\n');
    match lang {
        Some(lang) => {
            for (piece, kind) in highlight::highlight(code, lang) {
                job.append(&piece, 0.0, TextFormat::simple(font.clone(), theme.color_for(&piece, kind)));
            }
        }
        // A language we don't color (python, plain ```): one plain color.
        None => job.append(code, 0.0, TextFormat::simple(font.clone(), theme.color(highlight::Kind::Text))),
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
                                    ui.ctx().copy_text(body.to_string());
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
            split(doc),
            vec![
                Segment::Markdown("# Title\n\n"),
                Segment::Code { lang: Some(Lang::Cisco), tag: "cisco", body: "hostname R1\n" },
                Segment::Markdown("\nAfter\n"),
            ]
        );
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
        let doc = "```python\nprint(1)\n```\n";
        assert_eq!(split(doc), vec![Segment::Code { lang: None, tag: "python", body: "print(1)\n" }]);
        let doc = "```\nshow version\n```\n";
        assert_eq!(split(doc), vec![Segment::Code { lang: None, tag: "", body: "show version\n" }]);
    }

    #[test]
    fn cisco_inside_another_block_is_left_alone() {
        // A Markdown example *showing* a cisco fence must not be highlighted:
        // it's all one plain "markdown" block.
        let doc = "````markdown\n```cisco\nhostname R1\n```\n````\n";
        assert_eq!(
            split(doc),
            vec![Segment::Code { lang: None, tag: "markdown", body: "```cisco\nhostname R1\n```\n" }]
        );
    }

    #[test]
    fn junos_and_unclosed_block() {
        let doc = "~~~junos\nset system host-name R2\n";
        assert_eq!(
            split(doc),
            vec![Segment::Code { lang: Some(Lang::Junos), tag: "junos", body: "set system host-name R2\n" }]
        );
    }

    #[test]
    fn empty_document() {
        assert!(split("").is_empty());
    }
}
