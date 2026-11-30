//! Colors for the cisco/junos highlighter, loaded from theme.toml.
//!
//! theme.toml lives next to MarkdownCFG.exe. If it's missing, we write
//! one with the default colors so you have something to edit.
//! Edit it in any text editor (or in Markdown CFG itself), then use
//! View > Reload colors.

use crate::highlight::Kind;
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The colors as they appear in theme.toml: "#RRGGBB" strings.
///
/// Serialize/Deserialize let the `toml` crate convert this struct to
/// and from text automatically. `#[serde(default)]` means any color
/// missing from the file falls back to the default instead of failing.
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct CodeColors {
    pub background: String,
    pub text: String,
    pub comment: String,
    pub command: String,
    pub interface: String,
    pub address: String,
    pub permit: String,
    pub deny: String,
    pub number: String,
    // bash blocks
    pub keyword: String,
    pub variable: String,
    pub string: String,
    pub flag: String,
}

impl Default for CodeColors {
    fn default() -> Self {
        // A dark, VS Code-like palette.
        CodeColors {
            background: "#1E1E1E".into(),
            text: "#D4D4D4".into(),
            comment: "#6A9955".into(),
            command: "#569CD6".into(),
            interface: "#4EC9B0".into(),
            address: "#CE9178".into(),
            permit: "#6CCB5F".into(),
            deny: "#F44747".into(),
            number: "#DCDCAA".into(),
            keyword: "#C586C0".into(),
            variable: "#9CDCFE".into(),
            string: "#CE9178".into(),
            flag: "#D7BA7D".into(),
        }
    }
}

/// The whole theme.toml file:
///   [code]  - colors by category, shared by cisco, junos and bash blocks
///   [words] - optional: a color for one specific word, e.g. shutdown = "#FF5555".
///             Overrides the category color wherever that word appears.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Theme {
    pub code: CodeColors,
    // BTreeMap = a sorted dictionary (like a Python dict), word -> "#RRGGBB"
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub words: BTreeMap<String, String>,
}

impl Theme {
    /// Where theme.toml lives: in the same folder as the program.
    pub fn path() -> Option<PathBuf> {
        // `?` means: if this step fails, stop and return None right away.
        let exe = std::env::current_exe().ok()?;
        Some(exe.parent()?.join("theme.toml"))
    }

    /// Load theme.toml. Returns the theme plus a message for the status bar.
    /// Never fails: on any problem we fall back to the default colors.
    pub fn load() -> (Theme, String) {
        let Some(path) = Theme::path() else {
            return (Theme::default(), "Using default colors".into());
        };

        if !path.exists() {
            let theme = Theme::default();
            // Write a starter file. If that fails (read-only folder),
            // just carry on with the defaults.
            let text = toml::to_string_pretty(&theme).unwrap_or_default();
            let msg = match std::fs::write(&path, format!("{HEADER}\n{text}")) {
                Ok(()) => "Created theme.toml (your colors file)".to_string(),
                Err(_) => "Using default colors".into(),
            };
            return (theme, msg);
        }

        match std::fs::read_to_string(&path) {
            Ok(mut text) => {
                // A file made by an older version: bring it up to date
                // (keeps every color you set, adds any new ones).
                if let Some(updated) = upgrade(&text)
                    && std::fs::write(&path, &updated).is_ok()
                {
                    text = updated;
                }
                match toml::from_str::<Theme>(&text) {
                    Ok(mut theme) => {
                        theme.words.extend(word_colors_in_code(&text));
                        let msg = match bad_colors(&theme) {
                            Some(list) => format!("theme.toml: not a \"#RRGGBB\" color: {list}"),
                            None => "Colors loaded from theme.toml".to_string(),
                        };
                        (theme, msg)
                    }
                    Err(e) => (Theme::default(), format!("theme.toml has an error, using defaults: {e}")),
                }
            }
            Err(e) => (Theme::default(), format!("Couldn't read theme.toml: {e}")),
        }
    }

    /// The color for one kind of token.
    pub fn color(&self, kind: Kind) -> Color32 {
        let c = &self.code;
        let hex = match kind {
            Kind::Comment => &c.comment,
            Kind::Command => &c.command,
            Kind::Interface => &c.interface,
            Kind::Address => &c.address,
            Kind::Permit => &c.permit,
            Kind::Deny => &c.deny,
            Kind::Number => &c.number,
            Kind::Text => &c.text,
            Kind::Keyword => &c.keyword,
            Kind::Variable => &c.variable,
            Kind::Str => &c.string,
            Kind::Flag => &c.flag,
        };
        parse_hex(hex).unwrap_or(Color32::LIGHT_GRAY)
    }

    /// The color for one piece of a code block: a [words] entry for this
    /// exact word wins (any upper/lower case); otherwise its category color.
    pub fn color_for(&self, text: &str, kind: Kind) -> Color32 {
        if !self.words.is_empty() && kind != Kind::Comment {
            let word = text.trim().trim_end_matches([';', '{', '}']).to_lowercase();
            if let Some(hex) = self.words.iter().find(|(w, _)| w.to_lowercase() == word).map(|(_, h)| h)
                && let Some(color) = parse_hex(hex)
            {
                return color;
            }
        }
        self.color(kind)
    }

    pub fn background(&self) -> Color32 {
        parse_hex(&self.code.background).unwrap_or(Color32::from_rgb(30, 30, 30))
    }
}

/// The comment lines at the top of theme.toml.
const HEADER: &str = "# Markdown CFG colors. Use \"#RRGGBB\" hex values.\n\
                      # Save this file (Ctrl+S in Markdown CFG) and the colors apply right away.\n\
                      #\n\
                      #\n\
                      # The names below color whole categories. To color one specific word\n\
                      # in config blocks, add a line with that word, for example:\n\
                      #   shutdown = \"#FF5555\"\n";

/// Bring a theme.toml from an older version up to date. Returns the new
/// text, or None if nothing needed changing.
/// - replaces the old "md-reader" comment lines at the top with the current ones
/// - adds any colors the file doesn't have yet (with their default values),
///   leaving every color already in the file exactly as it is
fn upgrade(text: &str) -> Option<String> {
    let mut out = text.to_string();

    // 1. Old header -> new header.
    if out.starts_with("# md-reader colors") {
        let body_start = out.find("\n[").map_or(out.len(), |i| i + 1);
        out = format!("{HEADER}\n{}", &out[body_start..]);
    }

    // 2. Missing colors: add them at the end of the [code] section
    //    (just before the next [section], or at the end of the file).
    let have: toml::Table = toml::from_str(&out).ok()?;
    let have_code = have.get("code").and_then(|v| v.as_table()).cloned().unwrap_or_default();
    let defaults = toml::Table::try_from(CodeColors::default()).ok()?;
    let mut added = String::new();
    for (key, value) in &defaults {
        if !have_code.contains_key(key) {
            added.push_str(&format!("{key} = {value}\n"));
        }
    }
    if !added.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        // Byte position where each line starts, to find the [code] block's end.
        let mut pos = 0;
        let mut in_code = false;
        let mut insert_at = None;
        for line in out.split_inclusive('\n') {
            let t = line.trim();
            if t.starts_with('[') {
                if in_code {
                    insert_at = Some(pos);
                    break;
                }
                in_code = t == "[code]";
            }
            pos += line.len();
        }
        match (in_code || insert_at.is_some(), insert_at) {
            (true, Some(at)) => out.insert_str(at, &added),
            (true, None) => out.push_str(&added),
            _ => out.push_str(&format!("\n[code]\n{added}")), // no [code] at all
        }
    }

    (out != text).then_some(out)
}

/// Names under [code] that aren't one of the categories are words to color:
///   shutdown = "#F44747"  ->  the word "shutdown" is shown in that color.
fn word_colors_in_code(text: &str) -> BTreeMap<String, String> {
    let Ok(file) = toml::from_str::<toml::Table>(text) else {
        return BTreeMap::new();
    };
    let known = toml::Table::try_from(CodeColors::default()).unwrap_or_default();
    file.get("code")
        .and_then(|v| v.as_table())
        .map(|code| {
            code.iter()
                .filter(|(k, _)| !known.contains_key(*k))
                .filter_map(|(k, v)| v.as_str().map(|hex| (k.clone(), hex.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// Settings whose value isn't a valid "#RRGGBB" color, e.g. "deny, shutdown",
/// so a typo is reported instead of silently falling back to a default.
fn bad_colors(theme: &Theme) -> Option<String> {
    let c = &theme.code;
    let categories = [
        ("background", &c.background), ("text", &c.text), ("comment", &c.comment),
        ("command", &c.command), ("interface", &c.interface), ("address", &c.address),
        ("permit", &c.permit), ("deny", &c.deny), ("number", &c.number),
        ("keyword", &c.keyword), ("variable", &c.variable), ("string", &c.string), ("flag", &c.flag),
    ];
    let bad: Vec<String> = categories
        .iter()
        .map(|(name, hex)| (name.to_string(), hex.as_str()))
        .chain(theme.words.iter().map(|(w, h)| (w.clone(), h.as_str())))
        .filter(|(_, hex)| parse_hex(hex).is_none())
        .map(|(name, _)| name)
        .collect();
    (!bad.is_empty()).then(|| bad.join(", "))
}

/// "#RRGGBB" (or "RRGGBB") -> Color32. None if it isn't valid hex.
fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex("#FF0000"), Some(Color32::from_rgb(255, 0, 0)));
        assert_eq!(parse_hex("00ff00"), Some(Color32::from_rgb(0, 255, 0)));
        assert_eq!(parse_hex("#FFF"), None);
        assert_eq!(parse_hex("#GGGGGG"), None);
    }

    #[test]
    fn upgrades_old_file() {
        let old = "# md-reader colors. Use \"#RRGGBB\" hex values.\n# After editing, choose View > Reload colors.\n\n[code]\ndeny = \"#FF0000\"\n";
        let new = upgrade(old).expect("should change");
        assert!(new.starts_with("# Markdown CFG colors"));
        assert!(new.contains("deny = \"#FF0000\"")); // the user's color is kept
        assert!(new.contains("keyword = \"#C586C0\"")); // new colors added
        let theme: Theme = toml::from_str(&new).unwrap();
        assert_eq!(theme.code.deny, "#FF0000");
        // Running it again changes nothing.
        assert!(upgrade(&new).is_none());
    }

    #[test]
    fn upgrade_inserts_inside_code_section() {
        let text = "[code]\ndeny = \"#FF0000\"\n\n[words]\nshutdown = \"#FF5555\"\n";
        let new = upgrade(text).unwrap();
        let theme: Theme = toml::from_str(&new).unwrap();
        assert_eq!(theme.code.keyword, "#C586C0"); // landed in [code], not [words]
        assert_eq!(theme.words.get("shutdown").map(String::as_str), Some("#FF5555"));
        assert!(!theme.words.contains_key("keyword"));
    }

    #[test]
    fn word_colors() {
        // Words can go right under [code] (or in a [words] section).
        let text = "[code]\nshutdown = \"#FF0000\"\ndeny = \"#00FF00\"\n\n[words]\nNo = \"#0000FF\"\n";
        let mut theme: Theme = toml::from_str(text).unwrap();
        theme.words.extend(word_colors_in_code(text));
        assert_eq!(theme.color_for("shutdown", Kind::Permit), Color32::from_rgb(255, 0, 0));
        assert_eq!(theme.color_for("no", Kind::Command), Color32::from_rgb(0, 0, 255));
        assert_eq!(theme.color_for("permit", Kind::Permit), theme.color(Kind::Permit));
        assert!(!theme.words.contains_key("deny")); // a category, not a word
        assert!(bad_colors(&theme).is_none());
    }

    #[test]
    fn reports_bad_colors() {
        let text = "[code]\ndeny = \"red\"\nshutdown = \"#12345\"\n";
        let mut theme: Theme = toml::from_str(text).unwrap();
        theme.words.extend(word_colors_in_code(text));
        assert_eq!(bad_colors(&theme).as_deref(), Some("deny, shutdown"));
    }

    #[test]
    fn partial_file_keeps_defaults() {
        // Only one color given: the rest should come from the defaults.
        let theme: Theme = toml::from_str("[code]\ndeny = \"#FF0000\"\n").unwrap();
        assert_eq!(theme.code.deny, "#FF0000");
        assert_eq!(theme.code.comment, CodeColors::default().comment);
    }
}
