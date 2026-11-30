//! Colors for the cisco/junos highlighter, loaded from theme.toml.
//!
//! theme.toml lives next to MarkdownCFG.exe. If it's missing, we write
//! one with the default colors so you have something to edit.
//! Edit it in any text editor (or in Markdown CFG itself), then use
//! View > Reload colors.

use crate::highlight::Kind;
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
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

/// The whole theme.toml file. Right now it has one section, [code],
/// shared by cisco, junos and bash blocks. More sections can be added later.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Theme {
    pub code: CodeColors,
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
            let header = "# Markdown CFG colors. Use \"#RRGGBB\" hex values.\n\
                          # After editing, choose View > Reload colors.\n\n";
            let msg = match std::fs::write(&path, format!("{header}{text}")) {
                Ok(()) => format!("Created {}", path.display()),
                Err(_) => "Using default colors".into(),
            };
            return (theme, msg);
        }

        match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Theme>(&text) {
                Ok(theme) => (theme, format!("Colors loaded from {}", path.display())),
                Err(e) => (Theme::default(), format!("theme.toml has an error, using defaults: {e}")),
            },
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

    pub fn background(&self) -> Color32 {
        parse_hex(&self.code.background).unwrap_or(Color32::from_rgb(30, 30, 30))
    }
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
    fn partial_file_keeps_defaults() {
        // Only one color given: the rest should come from the defaults.
        let theme: Theme = toml::from_str("[code]\ndeny = \"#FF0000\"\n").unwrap();
        assert_eq!(theme.code.deny, "#FF0000");
        assert_eq!(theme.code.comment, CodeColors::default().comment);
    }
}
