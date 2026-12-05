//! Highlighting for the *editor* pane: works out which parts of the
//! Markdown source are headings, bold, links, code and so on, so the
//! editor can color them while you type.
//!
//! Like highlight.rs, this knows nothing about egui. It returns a list of
//! (byte range, Style) pieces covering the whole text, in order.

use crate::highlight::{self, Lang};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Style {
    Normal,
    Heading(u8),            // 1..=6
    Marker,                 // the Markdown symbols themselves: # ** ` [ ]( ) > ---
    Bold,
    Italic,
    InlineCode,
    LinkText,
    Url,
    ListBullet,
    Quote,
    Fence,                  // the ``` lines that open and close a code block
    CodeBlock,              // inside ``` ... ``` for languages we don't color
    Config(highlight::Kind), // inside ```cisco / ```junos: same colors as the preview
}

/// Split `text` into styled pieces.
pub fn style(text: &str) -> Vec<(Range<usize>, Style)> {
    let mut out = Vec::new();
    let mut pos = 0;
    // Inside a fenced block: (fence char, fence length, language if we color it)
    let mut fence: Option<(char, usize, Option<Lang>)> = None;

    for line in text.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        let fence_here = parse_fence(body);

        // --- inside a code block ---
        if let Some((ch, len, lang)) = fence {
            let closes = matches!(fence_here, Some((c, l, tag)) if c == ch && l >= len && tag.is_empty());
            if closes {
                out.push((start..pos, Style::Fence));
                fence = None;
            } else if let Some(lang) = lang {
                // Reuse the cisco/junos highlighter, one line at a time.
                let mut at = start;
                for (piece, kind) in highlight::highlight(line, lang) {
                    out.push((at..at + piece.len(), Style::Config(kind)));
                    at += piece.len();
                }
            } else {
                out.push((start..pos, Style::CodeBlock));
            }
            continue;
        }

        // --- opening fence ---
        if let Some((ch, len, tag)) = fence_here {
            fence = Some((ch, len, Lang::from_tag(tag)));
            out.push((start..pos, Style::Fence));
            continue;
        }

        line_style(body, start, &mut out);
        if body.len() < line.len() {
            out.push((start + body.len()..pos, Style::Normal)); // the line break
        }
    }
    out
}

/// Where the fenced code blocks are: one byte range per block, from the
/// start of its opening ``` line to the end of its closing ``` line (or the
/// end of the text if it's never closed). The editor draws a dark
/// "terminal" band behind each one.
pub fn code_blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let mut pos = 0;
    let mut open: Option<(char, usize, usize)> = None; // (fence char, length, block start)
    for line in text.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let fence_here = parse_fence(line.trim_end_matches(['\n', '\r']));
        match (open, fence_here) {
            // Inside a block: is this the closing fence?
            (Some((ch, len, block_start)), Some((c, l, tag))) if c == ch && l >= len && tag.is_empty() => {
                blocks.push(block_start..pos);
                open = None;
            }
            (Some(_), _) => {}
            // Outside: an opening fence starts a block.
            (None, Some((ch, len, _))) => open = Some((ch, len, start)),
            (None, None) => {}
        }
    }
    if let Some((_, _, block_start)) = open {
        blocks.push(block_start..text.len());
    }
    blocks
}

/// Style one ordinary (non-code-block) line.
fn line_style(line: &str, start: usize, out: &mut Vec<(Range<usize>, Style)>) {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();

    // Horizontal rule: --- *** ___
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() >= 3
        && (compact.chars().all(|c| c == '-') || compact.chars().all(|c| c == '*') || compact.chars().all(|c| c == '_'))
    {
        out.push((start..start + line.len(), Style::Marker));
        return;
    }

    // Heading: "## Title"
    let hashes = trimmed.len() - trimmed.trim_start_matches('#').len();
    if (1..=6).contains(&hashes) && (trimmed.len() == hashes || trimmed[hashes..].starts_with(' ')) {
        let mark_end = start + indent + hashes + usize::from(trimmed.len() > hashes);
        out.push((start..mark_end, Style::Marker));
        push_inline(line, start, mark_end, start + line.len(), Style::Heading(hashes as u8), out);
        return;
    }

    // Block quote: "> text"
    if let Some(rest) = trimmed.strip_prefix('>') {
        let mark_end = start + indent + 1 + usize::from(rest.starts_with(' '));
        out.push((start..mark_end, Style::Marker));
        push_inline(line, start, mark_end, start + line.len(), Style::Quote, out);
        return;
    }

    // List item: "- ", "* ", "+ ", "1. ", "1) "
    let bullet_len = list_marker_len(trimmed);
    if bullet_len > 0 {
        let mark_end = start + indent + bullet_len;
        out.push((start..mark_end, Style::ListBullet));
        push_inline(line, start, mark_end, start + line.len(), Style::Normal, out);
        return;
    }

    push_inline(line, start, start, start + line.len(), Style::Normal, out);
}

fn list_marker_len(t: &str) -> usize {
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        return 2;
    }
    let digits = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) {
        return digits + 2;
    }
    0
}

/// Style the inline parts of a line between `from` and `to` (absolute
/// byte positions): `code`, **bold**, *italic*, [links](url).
/// Plain text gets `base` (e.g. Heading for heading lines).
fn push_inline(line: &str, line_start: usize, from: usize, to: usize, base: Style, out: &mut Vec<(Range<usize>, Style)>) {
    let s = &line[from - line_start..to - line_start];
    let mut plain_from = 0; // start of the current plain-text run (relative to s)
    let mut i = 0;
    let bytes = s.as_bytes();

    // Close off any plain text before position `upto`.
    let flush = |out: &mut Vec<(Range<usize>, Style)>, a: usize, b: usize| {
        if a < b {
            out.push((from + a..from + b, base));
        }
    };

    while i < s.len() {
        let rest = &s[i..];
        // Each rule: does a span start here? -> list of (len, style) parts.
        let span: Option<Vec<(usize, Style)>> = if let Some(after) = rest.strip_prefix('`') {
            after.find('`').map(|n| vec![(1, Style::Marker), (n, Style::InlineCode), (1, Style::Marker)])
        } else if rest.starts_with("**") || rest.starts_with("__") {
            let m = &rest[..2];
            rest[2..].find(m).filter(|&n| n > 0).map(|n| vec![(2, Style::Marker), (n, Style::Bold), (2, Style::Marker)])
        } else if (rest.starts_with('*') || rest.starts_with('_'))
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) // not snake_case
        {
            let m = &rest[..1];
            rest[1..]
                .find(m)
                .filter(|&n| n > 0 && !rest[1..].starts_with(' '))
                .map(|n| vec![(1, Style::Marker), (n, Style::Italic), (1, Style::Marker)])
        } else if rest.starts_with("![") || rest.starts_with('[') {
            let open = if rest.starts_with('!') { 2 } else { 1 };
            link_parts(&rest[open..]).map(|(text_len, url_len)| {
                vec![(open, Style::Marker), (text_len, Style::LinkText), (2, Style::Marker), (url_len, Style::Url), (1, Style::Marker)]
            })
        } else {
            None
        };

        match span {
            Some(parts) => {
                flush(out, plain_from, i);
                for (len, style) in parts {
                    if len > 0 {
                        out.push((from + i..from + i + len, style));
                    }
                    i += len;
                }
                plain_from = i;
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    flush(out, plain_from, s.len());
}

/// After "[": find "text](url)". Returns (text length, url length).
fn link_parts(s: &str) -> Option<(usize, usize)> {
    let close = s.find("](")?;
    let url_len = s[close + 2..].find(')')?;
    Some((close, url_len))
}

/// Same fence rules as the preview (preview.rs).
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
    Some((ch, len, rest[len..].split_whitespace().next().unwrap_or("")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text pieces with their styles, for easy checking.
    fn pieces(text: &str) -> Vec<(&str, Style)> {
        style(text).into_iter().map(|(r, s)| (&text[r], s)).collect()
    }

    fn style_of(text: &str, piece: &str) -> Style {
        pieces(text).into_iter().find(|(t, _)| *t == piece).unwrap_or_else(|| panic!("{piece:?} not found")).1
    }

    #[test]
    fn covers_everything_in_order() {
        let text = "# Hi **there**\n- item `code`\n\n```cisco\nhostname R1\n```\n[a](b) *x*\n";
        let mut pos = 0;
        for (r, _) in style(text) {
            assert_eq!(r.start, pos, "gap or overlap at {pos}");
            pos = r.end;
        }
        assert_eq!(pos, text.len());
    }

    #[test]
    fn headings_and_markers() {
        let t = "## Title\n";
        assert_eq!(style_of(t, "## "), Style::Marker);
        assert_eq!(style_of(t, "Title"), Style::Heading(2));
        assert_eq!(style_of("#hashtag\n", "#hashtag"), Style::Normal); // no space: not a heading
    }

    #[test]
    fn inline() {
        let t = "a **b** *c* `d` [e](f) snake_case_name\n";
        assert_eq!(style_of(t, "b"), Style::Bold);
        assert_eq!(style_of(t, "c"), Style::Italic);
        assert_eq!(style_of(t, "d"), Style::InlineCode);
        assert_eq!(style_of(t, "e"), Style::LinkText);
        assert_eq!(style_of(t, "f"), Style::Url);
        assert!(!pieces(t).iter().any(|(p, s)| *s == Style::Italic && p.contains("case")));
    }

    #[test]
    fn lists_quotes_rules() {
        assert_eq!(style_of("- one\n", "- "), Style::ListBullet);
        assert_eq!(style_of("12. twelve\n", "12. "), Style::ListBullet);
        assert_eq!(style_of("> quoted\n", "quoted"), Style::Quote);
        assert_eq!(style_of("---\n", "---"), Style::Marker);
    }

    #[test]
    fn code_blocks() {
        let t = "```cisco\ninterface Gi0/1\n```\n```rust\nlet x = 1;\n```\n";
        assert_eq!(style_of(t, "interface"), Style::Config(highlight::Kind::Command));
        assert_eq!(style_of(t, "Gi0/1"), Style::Config(highlight::Kind::Interface));
        assert_eq!(style_of(t, "let x = 1;\n"), Style::CodeBlock); // a language we don't color
        assert_eq!(style_of(t, "```cisco\n"), Style::Fence);
    }

    #[test]
    fn finds_code_blocks() {
        let t = "intro\n```cisco\nhostname R1\n```\ntext\n```\nopen";
        // super:: = the real code_blocks, not the test of the same name above.
        let blocks: Vec<&str> = super::code_blocks(t).into_iter().map(|r| &t[r]).collect();
        // The second block is never closed: it runs to the end.
        assert_eq!(blocks, vec!["```cisco\nhostname R1\n```\n", "```\nopen"]);
    }
}
