//! The outline: the document's headings, for the panel on the left.
//!
//! Pure functions with tests, like `format.rs`. The egui side lives in
//! `app.rs` (`outline_pane`).

use crate::md_style;

/// One heading found in the document.
#[derive(Debug, PartialEq)]
pub struct Heading {
    /// 1 for `# Title`, 2 for `## Title`, up to 6.
    pub level: u8,
    /// The text to show: the `#` markers, the spaces around it and any
    /// closing `#`s removed.
    pub text: String,
    /// Where the heading's line starts, as a byte offset into the document.
    /// Clicking the outline scrolls the editor to here.
    pub start: usize,
}

/// Every heading in the document, in the order they appear.
///
/// Lines inside a fenced block are skipped: `# Bring up each uplink` in a
/// ```bash block is a shell comment, not a heading.
pub fn headings(text: &str) -> Vec<Heading> {
    let blocks = md_style::code_blocks(text);
    let mut found = Vec::new();
    let mut b = 0; // the code block we're looking at
    let mut at = 0; // byte offset of the line we're on

    // split_inclusive keeps the "\n", so `at` stays in step with the text.
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        // Skip blocks that ended before this line (lines and blocks are in order).
        while b < blocks.len() && blocks[b].end <= start {
            b += 1;
        }
        let in_block = b < blocks.len() && blocks[b].start <= start;
        if !in_block && let Some(heading) = parse(line, start) {
            found.push(heading);
        }
    }
    found
}

/// One line: a heading, or `None` if it isn't one.
///
/// Only `#` headings count - the kind the toolbar writes. (The underline
/// style, `Title` over `=====`, is left out on purpose: `---` under a line
/// is also how a horizontal rule is written.)
fn parse(line: &str, start: usize) -> Option<Heading> {
    let line = line.trim_end_matches(['\n', '\r']);

    // Up to three spaces in front is still a heading; four would be code.
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let line = &line[indent..];

    // How many #'s? One to six, and then a space must follow, so that
    // `#tag` in a sentence isn't read as a heading.
    let hashes = line.len() - line.trim_start_matches('#').len();
    let rest = &line[hashes..];
    if !(1..=6).contains(&hashes) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }

    // `## Title ##`: a run of #'s at the end, after a space, is decoration.
    let body = rest.trim();
    let text = match body.rsplit_once(' ') {
        Some((head, tail)) if tail.chars().all(|c| c == '#') => head.trim_end(),
        _ if body.chars().all(|c| c == '#') => "", // `###` on its own
        _ => body,
    };
    if text.is_empty() {
        return None; // nothing to show in the panel
    }

    Some(Heading { level: hashes as u8, text: text.to_string(), start })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The headings as "1:One 2:Two", so the tests stay readable.
    fn found(text: &str) -> String {
        headings(text)
            .iter()
            .map(|h| format!("{}:{}", h.level, h.text))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn levels_and_text() {
        let doc = "# One\n\nsome text\n\n## Two\n### Three\n";
        assert_eq!(found(doc), "1:One 2:Two 3:Three");
    }

    #[test]
    fn needs_a_space_after_the_hashes() {
        // A tag in a sentence, and seven #'s, are not headings.
        assert_eq!(found("#tag\n####### Seven\n"), "");
    }

    #[test]
    fn closing_hashes_are_decoration() {
        assert_eq!(found("## Title ##\n"), "2:Title");
        // But a # that belongs to the text stays.
        assert_eq!(found("# The C# notes\n"), "1:The C# notes");
    }

    #[test]
    fn empty_headings_are_skipped() {
        assert_eq!(found("#\n###\n## ##\n"), "");
    }

    #[test]
    fn indent_up_to_three_spaces() {
        assert_eq!(found("   # Indented\n"), "1:Indented");
        assert_eq!(found("    # Four spaces\n"), "");
    }

    #[test]
    fn skips_headings_inside_code_blocks() {
        // The bash comment must not turn up in the outline.
        let doc = "# Real\n\n```bash\n# Bring up each uplink\nip link set eth0 up\n```\n\n## Also real\n";
        assert_eq!(found(doc), "1:Real 2:Also real");
    }

    #[test]
    fn offsets_point_at_the_start_of_the_line() {
        let doc = "intro\n\n## Second\n";
        let h = headings(doc);
        assert_eq!(h.len(), 1);
        assert_eq!(&doc[h[0].start..h[0].start + 2], "##");
    }

    #[test]
    fn no_headings_at_all() {
        assert_eq!(found("just a paragraph\n"), "");
    }
}
