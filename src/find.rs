//! Find (Ctrl+F) and Find & Replace (Ctrl+H).
//!
//! Two parts:
//!   - pure functions that search and replace in plain text (tested below)
//!   - the find bar that sits above the editor (egui)
//!
//! Positions are *byte* ranges into the text, like in format.rs.

use eframe::egui;
use std::ops::Range;

/// Every place `query` appears in `text`, in order, never overlapping.
/// `match_case: false` treats upper and lower case as the same
/// ("VLAN" finds "vlan" and "Vlan").
pub fn find_all(text: &str, query: &str, match_case: bool) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    if match_case {
        // The standard library does exact searching for us.
        return text.match_indices(query).map(|(at, m)| at..at + m.len()).collect();
    }

    // Ignore case: try a match at every character position. Comparing
    // character by character (not lowercasing the whole text first) keeps
    // the positions right even for letters like "ß" whose lowercase/
    // uppercase forms have a different length.
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        match match_len_ignore_case(&text[at..], query) {
            Some(len) => {
                found.push(at..at + len);
                at += len; // continue after the match (no overlaps)
            }
            // No match here: move on by one character (which may be 1-4 bytes).
            None => at += text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

/// Does `hay` start with `query` (ignoring case)? If so, how many bytes
/// of `hay` does the match cover?
fn match_len_ignore_case(hay: &str, query: &str) -> Option<usize> {
    let mut hay_chars = hay.char_indices();
    for q in query.chars() {
        let (_, h) = hay_chars.next()?;
        // Same letter, or the same once both are lowercase.
        if h != q && !h.to_lowercase().eq(q.to_lowercase()) {
            return None;
        }
    }
    // Where the next character starts = how far the match reached.
    Some(hay_chars.next().map_or(hay.len(), |(i, _)| i))
}

/// Replace every match of `query` with `with`.
/// Returns the new text and how many were replaced.
pub fn replace_all(text: &str, query: &str, with: &str, match_case: bool) -> (String, usize) {
    let matches = find_all(text, query, match_case);
    let mut out = String::with_capacity(text.len());
    let mut last = 0; // end of the previous match
    for m in &matches {
        out.push_str(&text[last..m.start]); // the text between matches
        out.push_str(with);
        last = m.end;
    }
    out.push_str(&text[last..]);
    (out, matches.len())
}

/// Which match to start on: the first one at or after `cursor`
/// (so searching continues from where you are), or the first one in the
/// document if there's none further down. None if there are no matches.
pub fn first_from(matches: &[Range<usize>], cursor: usize) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    Some(matches.iter().position(|m| m.start >= cursor).unwrap_or(0))
}

// ---------------------------------------------------------------------
// The find bar
// ---------------------------------------------------------------------

/// What the find bar asks the app to do this frame.
pub enum FindAction {
    QueryChanged, // the search text or "Match case" changed
    Next,
    Prev,
    Replace,
    ReplaceAll,
    Close,
}

/// What the find bar remembers.
#[derive(Default)]
pub struct FindBar {
    pub open: bool,
    pub query: String,
    pub replace: String,
    pub show_replace: bool, // Ctrl+H shows the Replace row too
    pub match_case: bool,
    /// Put the keyboard in the search box on the next frame.
    focus_query: bool,
}

impl FindBar {
    /// Open the bar (Ctrl+F: `replace` false, Ctrl+H: true).
    /// `selected`: text selected in the editor becomes the search text,
    /// if it's on one line.
    pub fn open(&mut self, replace: bool, selected: Option<String>) {
        self.open = true;
        self.show_replace = replace;
        if let Some(s) = selected.filter(|s| !s.is_empty() && !s.contains('\n')) {
            self.query = s;
        }
        self.focus_query = true;
    }

    /// Draw the bar. `count` = how many matches there are right now,
    /// `current` = which one is selected (counting from 0).
    pub fn show(&mut self, ui: &mut egui::Ui, count: usize, current: Option<usize>) -> Option<FindAction> {
        let mut action = None;
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let shift = ui.input(|i| i.modifiers.shift);

        // Escape closes the bar (from anywhere while it's open).
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Some(FindAction::Close);
        }

        let query_id = egui::Id::unique("find_query");
        ui.horizontal(|ui| {
            ui.label("Find");
            let query = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .id(query_id)
                    .hint_text("search text")
                    .desired_width(200.0),
            );
            if query.changed() {
                action = Some(FindAction::QueryChanged);
            }
            // Enter = next match, Shift+Enter = previous. A one-line text box
            // gives up the keyboard on Enter, so we take it straight back.
            if query.lost_focus() && enter {
                action = Some(if shift { FindAction::Prev } else { FindAction::Next });
                self.focus_query = true;
            }
            if self.focus_query {
                self.focus_query = false;
                query.request_focus();
                // Select the whole search text, so typing replaces it.
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), query_id) {
                    let all = egui::text::CCursor::new(self.query.chars().count());
                    state.cursor.set_char_range(Some(egui::text_selection::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        all,
                    )));
                    state.store(ui.ctx(), query_id);
                }
            }

            // "3 of 12", "No matches", or nothing while the box is empty.
            let found = match (count, current) {
                (_, _) if self.query.is_empty() => String::new(),
                (0, _) => "No matches".to_string(),
                (n, Some(i)) => format!("{} of {n}", i + 1),
                (n, None) => format!("{n} found"),
            };
            ui.label(found);

            if ui.button("Prev").on_hover_text("Previous match (Shift+Enter, Shift+F3)").clicked() {
                action = Some(FindAction::Prev);
            }
            if ui.button("Next").on_hover_text("Next match (Enter, F3)").clicked() {
                action = Some(FindAction::Next);
            }
            if ui.checkbox(&mut self.match_case, "Match case").changed() {
                action = Some(FindAction::QueryChanged);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").on_hover_text("Close (Esc)").clicked() {
                    action = Some(FindAction::Close);
                }
                // Show/hide the Replace row without closing the bar.
                let label = if self.show_replace { "Hide replace" } else { "Replace..." };
                if ui.button(label).clicked() {
                    self.show_replace = !self.show_replace;
                }
            });
        });

        if self.show_replace {
            ui.horizontal(|ui| {
                ui.label("With");
                ui.add(
                    egui::TextEdit::singleline(&mut self.replace)
                        .hint_text("replacement (can be empty)")
                        .desired_width(200.0),
                );
                // Nothing to replace: grey the buttons out.
                ui.add_enabled_ui(count > 0, |ui| {
                    if ui.button("Replace").on_hover_text("Replace this match, go to the next").clicked() {
                        action = Some(FindAction::Replace);
                    }
                    if ui.button("Replace all").on_hover_text("Ctrl+Z undoes it").clicked() {
                        action = Some(FindAction::ReplaceAll);
                    }
                });
            });
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The matched text, for easy checking.
    fn found<'a>(text: &'a str, query: &str, case: bool) -> Vec<&'a str> {
        find_all(text, query, case).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn finds_with_and_without_case() {
        let t = "vlan 10\n name USERS\ninterface Vlan10\n";
        assert_eq!(found(t, "vlan", false), vec!["vlan", "Vlan"]);
        assert_eq!(found(t, "vlan", true), vec!["vlan"]);
        assert!(find_all(t, "", false).is_empty());
        assert!(find_all(t, "trunk", false).is_empty());
    }

    #[test]
    fn no_overlaps_and_non_ascii() {
        assert_eq!(found("aaaa", "aa", false), vec!["aa", "aa"]);
        // é is 2 bytes: positions must land on character boundaries.
        let t = "Café CAFÉ";
        assert_eq!(found(t, "café", false), vec!["Café", "CAFÉ"]);
    }

    #[test]
    fn replaces() {
        let t = "deny any\nDENY tcp any\n";
        assert_eq!(replace_all(t, "deny", "permit", false), ("permit any\npermit tcp any\n".to_string(), 2));
        assert_eq!(replace_all(t, "deny", "permit", true), ("permit any\nDENY tcp any\n".to_string(), 1));
        assert_eq!(replace_all(t, "xyz", "q", false), (t.to_string(), 0));
    }

    #[test]
    fn starts_from_cursor() {
        let m = vec![0..2, 10..12, 20..22];
        assert_eq!(first_from(&m, 5), Some(1));
        assert_eq!(first_from(&m, 10), Some(1));
        assert_eq!(first_from(&m, 25), Some(0)); // past the last: wrap to the top
        assert_eq!(first_from(&[], 0), None);
    }
}
