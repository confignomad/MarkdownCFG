//! The right-hand pane: renders the Markdown.
//!
//! The Markdown library doesn't know about our cisco/junos highlighting,
//! so we split the document into pieces first:
//!   - normal Markdown  -> drawn by egui_commonmark
//!   - ```cisco / ```junos blocks -> drawn by us, using highlight.rs
//!
//! Then we draw the pieces one after another, top to bottom.

use crate::highlight::{self, Lang};
use crate::theme::Theme;
use eframe::egui::{self, text::LayoutJob, FontId, TextFormat};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

/// One piece of the document.
///
/// An `enum` with data inside each variant: a Segment is *either*
/// Markdown text *or* a Code block with a language and a body.
#[derive(Debug, PartialEq)]
pub enum Segment<'a> {
    Markdown(&'a str),
    Code { lang: Lang, body: &'a str },
}

/// Cut the document into Markdown and cisco/junos pieces.
///
/// The `'a` ("lifetime") tells Rust the pieces point into `text` and
/// can't outlive it. It lets us avoid copying the text - each Segment
/// is just a window onto the original.
pub fn split(text: &str) -> Vec<Segment<'_>> {
    let mut segments = Vec::new();
    let mut md_start = 0; // where the current Markdown piece began
    let mut pos = 0; // byte position of the current line
    // When inside a fenced block we're NOT highlighting (e.g. ```python),
    // remember its fence so a ```cisco line inside it isn't picked up.
    let mut other_fence: Option<(char, usize)> = None;
    // When inside a cisco/junos block: (lang, fence, body start).
    let mut ours: Option<(Lang, (char, usize), usize)> = None;

    for line in text.split_inclusive('\n') {
        let line_start = pos;
        pos += line.len();
        let fence = parse_fence(line);

        if let Some((lang, open, body_start)) = ours {
            if is_closing(fence, open) {
                segments.push(Segment::Code { lang, body: &text[body_start..line_start] });
                ours = None;
                md_start = pos;
            }
            continue;
        }

        if let Some(open) = other_fence {
            if is_closing(fence, open) {
                other_fence = None;
            }
            continue;
        }

        if let Some((ch, len, tag)) = fence {
            match Lang::from_tag(tag) {
                Some(lang) => {
                    if md_start < line_start {
                        segments.push(Segment::Markdown(&text[md_start..line_start]));
                    }
                    ours = Some((lang, (ch, len), pos));
                }
                None => other_fence = Some((ch, len)),
            }
        }
    }

    // Reached the end of the file.
    if let Some((lang, _, body_start)) = ours {
        // Block never closed: show what we have (like GitHub does).
        segments.push(Segment::Code { lang, body: &text[body_start..] });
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
pub fn show(ui: &mut egui::Ui, cache: &mut CommonMarkCache, text: &str, theme: &Theme, image_base: &str) {
    egui::ScrollArea::vertical()
        .id_salt("preview")
        .auto_shrink(false)
        // Always show the scroll bar, so it's clear there's more to scroll.
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .show(ui, |ui| {
            if text.trim().is_empty() {
                ui.add_space(8.0);
                ui.weak("The preview appears here as you type.");
                return;
            }
            for (i, segment) in split(text).into_iter().enumerate() {
                // push_id gives each piece its own ID so egui doesn't
                // mix up widgets from different pieces.
                ui.push_id(i, |ui| match segment {
                    Segment::Markdown(md) => {
                        CommonMarkViewer::new()
                            .default_implicit_uri_scheme(image_base)
                            .show(ui, cache, md);
                    }
                    Segment::Code { lang, body } => code_block(ui, body, lang, theme),
                });
            }
        });
}

/// Draw one cisco/junos block: colored monospace text on a dark box,
/// with a Copy button that copies just the config.
fn code_block(ui: &mut egui::Ui, body: &str, lang: Lang, theme: &Theme) {
    // A LayoutJob is a piece of text where each part can have its own
    // color/font. We add one part per highlighted token.
    let mut job = LayoutJob::default();
    let font = FontId::monospace(13.0);
    for (piece, kind) in highlight::highlight(body.trim_end_matches('\n'), lang) {
        job.append(&piece, 0.0, TextFormat::simple(font.clone(), theme.color_for(&piece, kind)));
    }

    ui.add_space(4.0);
    egui::Frame::new()
        .fill(theme.background())
        .corner_radius(4.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let label = lang.label();
                ui.label(egui::RichText::new(label).small().color(theme.color(highlight::Kind::Comment)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Copy").clicked() {
                        ui.ctx().copy_text(body.to_string());
                    }
                });
            });
            // Allow sideways scrolling for long config lines instead of wrapping.
            egui::ScrollArea::horizontal().show(ui, |ui| {
                // Extend: never wrap a code line (a wrapped line looks like two
                // commands); long lines scroll sideways instead.
                ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
            });
        });
    ui.add_space(4.0);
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
                Segment::Code { lang: Lang::Cisco, body: "hostname R1\n" },
                Segment::Markdown("\nAfter\n"),
            ]
        );
    }

    #[test]
    fn other_languages_stay_markdown() {
        let doc = "```python\nprint(1)\n```\n";
        assert_eq!(split(doc), vec![Segment::Markdown(doc)]);
    }

    #[test]
    fn cisco_inside_another_block_is_left_alone() {
        // A Markdown example *showing* a cisco fence must not be highlighted.
        let doc = "````markdown\n```cisco\nhostname R1\n```\n````\n";
        assert_eq!(split(doc), vec![Segment::Markdown(doc)]);
    }

    #[test]
    fn junos_and_unclosed_block() {
        let doc = "~~~junos\nset system host-name R2\n";
        assert_eq!(
            split(doc),
            vec![Segment::Code { lang: Lang::Junos, body: "set system host-name R2\n" }]
        );
    }

    #[test]
    fn empty_document() {
        assert!(split("").is_empty());
    }
}
