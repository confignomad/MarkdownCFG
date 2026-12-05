//! Colors for the cisco/junos/bash highlighter, loaded from theme.toml,
//! plus the soft-gray look of the light theme.
//!
//! theme.toml lives next to MarkdownCFG.exe. If it's missing, we write
//! one with the default colors so you have something to edit.
//! Code blocks look like a terminal window in both the dark and the light
//! theme, so there's one set of code colors: [code]. Change them with
//! View > Colors... (a color picker), or edit the file by hand
//! (View > Edit theme.toml).

use crate::highlight::Kind;
use eframe::egui::{Color32, Stroke};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

// ---------------------------------------------------------------------
// The light theme's background shades. egui's own light theme is almost
// pure white (too bright to stare at all day), so we use soft grays,
// each layer a little darker than the one in front of it:
//   editor (where you type)  >  panels (preview, menus)
// Code blocks stay dark (terminal style) in both themes.
// ---------------------------------------------------------------------

/// Panels: the preview, menu bar, toolbar, status bar and windows.
pub const LIGHT_PANEL: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xE2);
/// The editor and text boxes: a bit lighter than the panels around them.
pub const LIGHT_EDITOR: Color32 = Color32::from_rgb(0xEE, 0xEE, 0xEA);
/// The File · Edit · View row: a darker band, so it stands apart from the toolbar.
pub const LIGHT_MENU_BAR: Color32 = Color32::from_rgb(0xD0, 0xD0, 0xCA);
/// `inline code` background in the light theme.
pub const LIGHT_INLINE_CODE: Color32 = Color32::from_rgb(0xDC, 0xDD, 0xD8);
/// Buttons: clearly darker than the panel, with a visible edge,
/// so the toolbar buttons stand out (and a darker shade on hover).
const LIGHT_BUTTON: Color32 = Color32::from_rgb(0xCB, 0xCB, 0xC5);
const LIGHT_BUTTON_HOVER: Color32 = Color32::from_rgb(0xBC, 0xBC, 0xB6);
const LIGHT_BUTTON_EDGE: Color32 = Color32::from_rgb(0xA8, 0xA8, 0xA2);
/// Button labels (B, I, <>, File, Edit...): near-black instead of egui's mid-gray.
const LIGHT_BUTTON_TEXT: Color32 = Color32::from_gray(25);

/// Code block background: terminal black (the Windows Terminal shade).
const TERMINAL_BG: &str = "#0C0C0C";
/// What v0.4-v0.5 used, so upgrade() can swap it for the darker one.
const OLD_CODE_BG: &str = "#1E1E1E";

/// egui's light theme with our softer backgrounds.
pub fn soft_light_visuals() -> eframe::egui::Visuals {
    let mut v = eframe::egui::Visuals::light();
    v.panel_fill = LIGHT_PANEL;
    v.window_fill = LIGHT_PANEL;
    v.extreme_bg_color = LIGHT_EDITOR; // text boxes (find bar, hex fields)
    v.code_bg_color = LIGHT_INLINE_CODE; // `inline code` in the preview
    v.widgets.noninteractive.bg_fill = LIGHT_PANEL;
    v.widgets.noninteractive.weak_bg_fill = LIGHT_PANEL;
    // Buttons: darker than the panel, with a thin edge and dark labels, so
    // they clearly look clickable. `Stroke` = a line: (width, color).
    for w in [&mut v.widgets.inactive, &mut v.widgets.open] {
        w.bg_fill = LIGHT_BUTTON;
        w.weak_bg_fill = LIGHT_BUTTON;
        w.bg_stroke = Stroke::new(1.0, LIGHT_BUTTON_EDGE);
        w.fg_stroke = Stroke::new(1.0, LIGHT_BUTTON_TEXT);
    }
    v.widgets.hovered.bg_fill = LIGHT_BUTTON_HOVER;
    v.widgets.hovered.weak_bg_fill = LIGHT_BUTTON_HOVER;
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, Color32::BLACK);
    v
}

/// The code colors as they appear in theme.toml: "#RRGGBB" strings.
///
/// Serialize/Deserialize let the `toml` crate convert this struct to
/// and from text automatically. `#[serde(default)]` means any color
/// missing from the file falls back to the default instead of failing.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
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
    /// A VS Code-like palette on a terminal-black background.
    fn default() -> Self {
        CodeColors {
            background: TERMINAL_BG.into(),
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

impl CodeColors {
    /// Every color with its name in theme.toml, so other code can loop
    /// over them (the Colors window, saving, checking for typos) instead
    /// of listing all 13 by hand each time.
    /// `&mut String` = permission to change that color in place.
    pub fn fields_mut(&mut self) -> [(&'static str, &mut String); 13] {
        [
            ("background", &mut self.background),
            ("text", &mut self.text),
            ("comment", &mut self.comment),
            ("command", &mut self.command),
            ("interface", &mut self.interface),
            ("address", &mut self.address),
            ("permit", &mut self.permit),
            ("deny", &mut self.deny),
            ("number", &mut self.number),
            ("keyword", &mut self.keyword),
            ("variable", &mut self.variable),
            ("string", &mut self.string),
            ("flag", &mut self.flag),
        ]
    }

    /// Read-only version of `fields_mut`: (name, "#RRGGBB").
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        // Work on a copy, then hand back the names with their values.
        let mut copy = self.clone();
        copy.fields_mut().into_iter().map(|(name, value)| (name, value.clone())).collect()
    }
}

/// The whole theme.toml file:
///   [code]  - code block colors by category (cisco, junos and bash blocks)
///   [words] - optional: a color for one specific word, e.g. shutdown = "#FF5555".
///             Overrides the category color wherever that word appears.
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Theme {
    pub code: CodeColors,
    // BTreeMap = a sorted dictionary (like a Python dict), word -> "#RRGGBB"
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub words: BTreeMap<String, String>,
    /// Is the app in the dark theme right now? Not saved in the file: the
    /// app sets it every frame from View > Theme. Code blocks don't change
    /// with it, but the editor's Markdown colors do.
    #[serde(skip)]
    pub dark: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Theme { code: CodeColors::default(), words: BTreeMap::new(), dark: true }
    }
}

impl Theme {
    /// Where theme.toml lives: in your own settings folder, next to the
    /// app's other settings (Windows: %APPDATA%\MarkdownCFG\data). Never
    /// next to the program, so the app works from a folder you can't write
    /// to (Program Files, a read-only share).
    pub fn path() -> Option<PathBuf> {
        Some(eframe::storage_dir(crate::APP_ID)?.join("theme.toml"))
    }

    /// Where theme.toml was kept up to v1.1: next to the program.
    fn old_path() -> Option<PathBuf> {
        // `?` means: if this step fails, stop and return None right away.
        let exe = std::env::current_exe().ok()?;
        Some(exe.parent()?.join("theme.toml"))
    }

    /// Load theme.toml. Returns the theme plus a message for the status bar.
    /// Never fails: on any problem we fall back to the default colors.
    ///
    /// No file is made here: the built-in colors are used until you save
    /// some in View > Colors (or open Edit theme.toml).
    pub fn load() -> (Theme, String) {
        let Some(path) = Theme::path() else {
            return (Theme::default(), "Using default colors".into());
        };

        if !path.exists() {
            // A colors file from an older version, next to the program:
            // copy it over once. The old one is left where it is.
            let copied = Theme::old_path().filter(|old| old.exists()).is_some_and(|old| {
                path.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
                    && std::fs::copy(&old, &path).is_ok()
            });
            if !copied {
                return (Theme::default(), "Using default colors".into());
            }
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
                match parse(&text) {
                    Ok(theme) => {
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

    /// Write the code colors to theme.toml (used by the Colors window).
    /// Only the color lines change: your comments and word colors stay.
    pub fn save_colors(&self) -> Result<(), String> {
        let path = Theme::path().ok_or("Couldn't find your settings folder")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
        }
        let mut text = std::fs::read_to_string(&path).unwrap_or_else(|_| starter_file());
        for (name, hex) in self.code.fields() {
            text = set_key(&text, "code", name, &format!("\"{hex}\""));
        }
        std::fs::write(&path, text).map_err(|e| format!("Couldn't save theme.toml: {e}"))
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

    /// The color for one piece of a code block: a word color for this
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

    /// The code block ("terminal screen") background.
    pub fn background(&self) -> Color32 {
        parse_hex(&self.code.background).unwrap_or(Color32::from_rgb(12, 12, 12))
    }

    /// The strip across the top of a code block (like a terminal window's
    /// title bar): a little lighter than the block itself.
    pub fn title_bar(&self) -> Color32 {
        lighten(self.background(), 28)
    }

    /// The thin line around a code block, so it stands out on a dark page too.
    pub fn border(&self) -> Color32 {
        lighten(self.background(), 48)
    }
}

/// A color made lighter by adding `by` to red, green and blue
/// (saturating_add stops at 255 instead of wrapping around).
fn lighten(c: Color32, by: u8) -> Color32 {
    Color32::from_rgb(c.r().saturating_add(by), c.g().saturating_add(by), c.b().saturating_add(by))
}

/// The comment lines at the top of theme.toml.
const HEADER: &str = "# Markdown CFG colors. Use \"#RRGGBB\" hex values.\n\
                      # Easiest: View > Colors... in Markdown CFG (a color picker).\n\
                      # Or edit this file and save it (Ctrl+S in Markdown CFG): colors apply right away.\n\
                      #\n\
                      # Code blocks look like a terminal in both the dark and light theme,\n\
                      # so [code] is used for both. (A [code_light] section from v0.5 is\n\
                      # no longer used; you can delete it.)\n\
                      # To color one specific word in config blocks, add a line with that\n\
                      # word under [code], for example:\n\
                      #   shutdown = \"#FF5555\"\n";

/// Headers written by older versions, so upgrade() can recognize them and
/// swap in the current one. Only an exact match is replaced, so your own
/// notes at the top of the file are never lost.
const OLD_HEADERS: [&str; 2] = [
    // v0.4.x
    "# Markdown CFG colors. Use \"#RRGGBB\" hex values.\n\
     # Save this file (Ctrl+S in Markdown CFG) and the colors apply right away.\n\
     #\n\
     #\n\
     # The names below color whole categories. To color one specific word\n\
     # in config blocks, add a line with that word, for example:\n\
     #   shutdown = \"#FF5555\"\n",
    // v0.5.x
    "# Markdown CFG colors. Use \"#RRGGBB\" hex values.\n\
     # Easiest: View > Colors... in Markdown CFG (a color picker).\n\
     # Or edit this file and save it (Ctrl+S in Markdown CFG): colors apply right away.\n\
     #\n\
     # [code] is used with the dark theme, [code_light] with the light theme.\n\
     # To color one specific word in config blocks (both themes), add a line\n\
     # with that word under [code], for example:\n\
     #   shutdown = \"#FF5555\"\n",
];

/// A brand-new theme.toml: the header plus all the default colors.
fn starter_file() -> String {
    let text = toml::to_string_pretty(&Theme::default()).unwrap_or_default();
    format!("{HEADER}\n{text}")
}

/// Turn the file's text into a Theme.
fn parse(text: &str) -> Result<Theme, toml::de::Error> {
    let mut theme: Theme = toml::from_str(text)?;
    theme.words.extend(word_colors_in_code(text));
    Ok(theme)
}

/// Bring a theme.toml from an older version up to date. Returns the new
/// text, or None if nothing needed changing.
/// - replaces an old header (the comment lines at the top) with the current one
/// - adds any colors the file doesn't have yet (with their default values),
///   leaving every color already in the file exactly as it is
/// - swaps the old default code background (#1E1E1E) for terminal black,
///   but only if it's still exactly the old default
fn upgrade(text: &str) -> Option<String> {
    let mut out = text.to_string();

    // 1. Old header -> new header.
    if out.starts_with("# md-reader colors") {
        let body_start = out.find("\n[").map_or(out.len(), |i| i + 1);
        out = format!("{HEADER}\n{}", &out[body_start..]);
    } else if let Some(rest) = OLD_HEADERS.iter().find_map(|old| out.strip_prefix(old)) {
        out = format!("{HEADER}{rest}");
    }

    // 2. Missing colors.
    let have: toml::Table = toml::from_str(&out).ok()?;
    let have_code = have.get("code").and_then(|v| v.as_table()).cloned().unwrap_or_default();
    for (name, hex) in CodeColors::default().fields() {
        if !have_code.contains_key(name) {
            out = set_key(&out, "code", name, &format!("\"{hex}\""));
        }
    }

    // 3. Old default background -> terminal black. A color you picked stays.
    let bg = have_code.get("background").and_then(|v| v.as_str());
    if bg.is_some_and(|bg| bg.eq_ignore_ascii_case(OLD_CODE_BG)) {
        out = set_key(&out, "code", "background", &format!("\"{TERMINAL_BG}\""));
    }

    (out != text).then_some(out)
}

/// Set `key = value` in `[section]` of a TOML file's text, and return the
/// new text. Everything else (comments, other settings) is left as it is.
/// - key already there: that line is replaced
/// - key missing: a line is added at the end of the section
/// - section missing: the section is added at the end of the file
///
/// `value` is written as-is, so strings need their quotes: "\"#FF0000\"".
fn set_key(text: &str, section: &str, key: &str, value: &str) -> String {
    let new_line = format!("{key} = {value}\n");
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }

    // Walk the lines, keeping track of which section we're in.
    // `pos` is the byte position where each line starts.
    let mut pos = 0;
    let mut in_section = false;
    let mut section_end = None; // where to add the key if it's missing
    for line in out.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with('[') {
            if in_section {
                section_end = Some(pos); // next section starts: ours ended
                break;
            }
            in_section = t == format!("[{section}]");
        } else if in_section && line_key(t) == Some(key) {
            out.replace_range(pos..pos + line.len(), &new_line);
            return out;
        }
        pos += line.len();
    }

    match (in_section, section_end) {
        // Our section was the last one: add at the end of the file.
        (true, None) => out.push_str(&new_line),
        // Add before the next section. If there's a blank line right
        // before it, add above that, so the gap between sections stays.
        (_, Some(at)) => {
            let at = if out[..at].ends_with("\n\n") { at - 1 } else { at };
            out.insert_str(at, &new_line);
        }
        // No such section yet.
        (false, None) => out.push_str(&format!("\n[{section}]\n{new_line}")),
    }
    out
}

/// The key on a `key = value` line ("deny" for `deny = "#F44747"`).
/// None for comments, blank lines and anything else.
fn line_key(line: &str) -> Option<&str> {
    if line.starts_with('#') {
        return None;
    }
    let (key, _) = line.split_once('=')?;
    Some(key.trim().trim_matches('"'))
}

/// Names under [code] that aren't one of the categories are words to color:
///   shutdown = "#F44747"  ->  the word "shutdown" is shown in that color.
fn word_colors_in_code(text: &str) -> BTreeMap<String, String> {
    let Ok(file) = toml::from_str::<toml::Table>(text) else {
        return BTreeMap::new();
    };
    let known: Vec<&str> = CodeColors::default().fields().into_iter().map(|(name, _)| name).collect();
    file.get("code")
        .and_then(|v| v.as_table())
        .map(|code| {
            code.iter()
                .filter(|(k, _)| !known.contains(&k.as_str()))
                .filter_map(|(k, v)| v.as_str().map(|hex| (k.clone(), hex.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// Settings whose value isn't a valid "#RRGGBB" color, e.g. "deny, shutdown",
/// so a typo is reported instead of silently falling back to a default.
fn bad_colors(theme: &Theme) -> Option<String> {
    let categories = theme.code.fields().into_iter().map(|(name, hex)| (name.to_string(), hex));
    let words = theme.words.iter().map(|(w, h)| (w.clone(), h.clone()));
    let bad: Vec<String> = categories
        .chain(words)
        .filter(|(_, hex)| parse_hex(hex).is_none())
        .map(|(name, _)| name)
        .collect();
    (!bad.is_empty()).then(|| bad.join(", "))
}

/// "#RRGGBB" (or "RRGGBB") -> Color32. None if it isn't valid hex.
pub fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

/// [r, g, b] -> "#RRGGBB" (the format theme.toml uses).
pub fn to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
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
        assert_eq!(to_hex([0x1E, 0xA0, 0xFF]), "#1EA0FF");
    }

    #[test]
    fn upgrades_old_file() {
        let old = "# md-reader colors. Use \"#RRGGBB\" hex values.\n# After editing, choose View > Reload colors.\n\n[code]\ndeny = \"#FF0000\"\n";
        let new = upgrade(old).expect("should change");
        assert!(new.starts_with(HEADER));
        assert!(new.contains("deny = \"#FF0000\"")); // the user's color is kept
        assert!(new.contains("keyword = \"#C586C0\"")); // new colors added
        assert_eq!(parse(&new).unwrap().code.deny, "#FF0000");
        // Running it again changes nothing.
        assert!(upgrade(&new).is_none());
    }

    #[test]
    fn upgrades_v04_and_v05_files() {
        for old_header in OLD_HEADERS {
            // A v0.5 file with the old dark background and a [code_light] section.
            let old = format!(
                "{old_header}\n[code]\nbackground = \"#1E1E1E\"\ndeny = \"#FF0000\"\n\n[code_light]\ntext = \"#24292F\"\n"
            );
            let new = upgrade(&old).unwrap();
            assert!(new.starts_with(HEADER));
            let theme = parse(&new).unwrap();
            assert_eq!(theme.code.background, TERMINAL_BG); // darker now
            assert_eq!(theme.code.deny, "#FF0000"); // kept
            assert!(!theme.words.contains_key("text")); // [code_light] isn't read as words
        }
    }

    #[test]
    fn own_background_is_kept() {
        let text = "[code]\nbackground = \"#101820\"\n";
        let new = upgrade(text).unwrap(); // adds the missing colors...
        assert_eq!(parse(&new).unwrap().code.background, "#101820"); // ...but not this one
    }

    #[test]
    fn upgrade_inserts_inside_code_section() {
        let text = "[code]\ndeny = \"#FF0000\"\n\n[words]\nshutdown = \"#FF5555\"\n";
        let new = upgrade(text).unwrap();
        let theme = parse(&new).unwrap();
        assert_eq!(theme.code.keyword, "#C586C0"); // landed in [code], not [words]
        assert_eq!(theme.words.get("shutdown").map(String::as_str), Some("#FF5555"));
        assert!(!theme.words.contains_key("keyword"));
    }

    #[test]
    fn starter_file_is_complete() {
        let text = starter_file();
        assert!(upgrade(&text).is_none()); // nothing missing
        assert_eq!(parse(&text).unwrap().code, CodeColors::default());
    }

    #[test]
    fn set_key_keeps_the_rest() {
        let text = "# my notes\n[code]\ndeny = \"#FF0000\" \nshutdown = \"#123456\"\n\n[words]\nno = \"#AA0000\"\n";
        // Replace a color: only that line changes.
        let out = set_key(text, "code", "deny", "\"#00FF00\"");
        assert_eq!(out, text.replace("deny = \"#FF0000\" \n", "deny = \"#00FF00\"\n"));
        // Add a missing key: goes at the end of its section, above the blank line.
        let out = set_key(text, "code", "flag", "\"#111111\"");
        assert!(out.contains("shutdown = \"#123456\"\nflag = \"#111111\"\n\n[words]"));
        // Missing section: added at the end.
        let out = set_key("[code]\n", "words", "no", "\"#222222\"");
        assert_eq!(out, "[code]\n\n[words]\nno = \"#222222\"\n");
    }

    #[test]
    fn terminal_shades() {
        let theme = Theme::default();
        assert_eq!(theme.background(), Color32::from_rgb(12, 12, 12));
        assert_eq!(theme.title_bar(), Color32::from_rgb(40, 40, 40));
        assert_eq!(lighten(Color32::from_rgb(250, 10, 0), 20), Color32::from_rgb(255, 30, 20));
    }

    #[test]
    fn word_colors() {
        // Words can go right under [code] (or in a [words] section).
        let text = "[code]\nshutdown = \"#FF0000\"\ndeny = \"#00FF00\"\n\n[words]\nNo = \"#0000FF\"\n";
        let theme = parse(text).unwrap();
        assert_eq!(theme.color_for("shutdown", Kind::Permit), Color32::from_rgb(255, 0, 0));
        assert_eq!(theme.color_for("no", Kind::Command), Color32::from_rgb(0, 0, 255));
        assert_eq!(theme.color_for("permit", Kind::Permit), theme.color(Kind::Permit));
        assert!(!theme.words.contains_key("deny")); // a category, not a word
        assert!(bad_colors(&theme).is_none());
    }

    #[test]
    fn reports_bad_colors() {
        let text = "[code]\ndeny = \"red\"\nshutdown = \"#12345\"\n";
        let theme = parse(text).unwrap();
        assert_eq!(bad_colors(&theme).as_deref(), Some("deny, shutdown"));
    }

    #[test]
    fn partial_file_keeps_defaults() {
        // Only one color given: the rest should come from the defaults.
        let theme = parse("[code]\ndeny = \"#FF0000\"\n").unwrap();
        assert_eq!(theme.code.deny, "#FF0000");
        assert_eq!(theme.code.comment, CodeColors::default().comment);
    }
}
