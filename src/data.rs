//! ` ```yaml ` and ` ```json ` blocks: Ansible inventories, NetBox exports,
//! REST API output - the other half of a network engineer's notes.
//!
//! Both are the same handful of pieces (a key, a quoted string, a number,
//! true/false/null), so one file covers the two of them. The colors are
//! the ones the config blocks already use, so `theme.toml` needs nothing
//! new and older color files keep working:
//!
//!   key      -> Command    (the first thing on the line, as in a config)
//!   "text"   -> Str
//!   123      -> Number
//!   true     -> Keyword
//!   # note   -> Comment
//!   &anchor  -> Variable   (YAML only)

use crate::highlight::Kind;

/// Words YAML and JSON both treat as values rather than text.
const WORDS: &[&str] = &["true", "false", "null", "yes", "no", "on", "off", "~"];

/// One line of YAML.
pub fn yaml_line(line: &str, out: &mut Vec<(String, Kind)>) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    // Leading spaces, and the "- " of a list item, are structure.
    i = take_while(&chars, i, out, Kind::Text, |c| c == ' ' || c == '-');

    // A whole-line comment.
    if chars.get(i) == Some(&'#') {
        push(out, &chars[i..], Kind::Comment);
        return;
    }

    // "key:" - everything up to the first colon, if there is one before
    // any quote. A colon inside a value ("http://...") doesn't count.
    if let Some(colon) = key_end(&chars, i) {
        push(out, &chars[i..colon], Kind::Command);
        push(out, &chars[colon..=colon], Kind::Text);
        i = colon + 1;
    }

    value(&chars, i, out);
}

/// One line of JSON.
pub fn json_line(line: &str, out: &mut Vec<(String, Kind)>) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                let end = string_end(&chars, i);
                // A string followed by a colon is a key, not a value.
                let after = chars[end..].iter().position(|c| !c.is_whitespace());
                let is_key = after.is_some_and(|n| chars.get(end + n) == Some(&':'));
                push(out, &chars[i..end], if is_key { Kind::Command } else { Kind::Str });
                i = end;
            }
            c if c.is_ascii_digit() || (c == '-' && chars.get(i + 1).is_some_and(char::is_ascii_digit)) => {
                let end = number_end(&chars, i);
                push(out, &chars[i..end], Kind::Number);
                i = end;
            }
            c if c.is_ascii_alphabetic() => {
                let end = take_word(&chars, i);
                let word: String = chars[i..end].iter().collect();
                let kind = if WORDS.contains(&word.to_ascii_lowercase().as_str()) {
                    Kind::Keyword
                } else {
                    Kind::Text
                };
                out.push((word, kind));
                i = end;
            }
            _ => {
                // Braces, commas, colons and spaces: structure.
                let end = take_until_interesting(&chars, i);
                push(out, &chars[i..end], Kind::Text);
                i = end;
            }
        }
    }
}

/// The part of a YAML line after the key.
fn value(chars: &[char], mut i: usize, out: &mut Vec<(String, Kind)>) {
    while i < chars.len() {
        match chars[i] {
            '#' => {
                // A comment, but only after a space: "a#b" is just text.
                if i == 0 || chars[i - 1] == ' ' {
                    push(out, &chars[i..], Kind::Comment);
                    return;
                }
                let end = take_until_interesting(chars, i + 1);
                push(out, &chars[i..end], Kind::Text);
                i = end;
            }
            '"' | '\'' => {
                let end = string_end(chars, i);
                push(out, &chars[i..end], Kind::Str);
                i = end;
            }
            '&' | '*' => {
                let end = take_word(chars, i + 1);
                push(out, &chars[i..end], Kind::Variable);
                i = end;
            }
            c if c.is_ascii_digit()
                || (c == '-' && chars.get(i + 1).is_some_and(char::is_ascii_digit)) =>
            {
                let end = number_end(chars, i);
                push(out, &chars[i..end], Kind::Number);
                i = end;
            }
            c if c.is_ascii_alphabetic() => {
                let end = take_word(chars, i);
                let word: String = chars[i..end].iter().collect();
                let kind = if WORDS.contains(&word.to_ascii_lowercase().as_str()) {
                    Kind::Keyword
                } else {
                    Kind::Text
                };
                out.push((word, kind));
                i = end;
            }
            _ => {
                let end = take_until_interesting(chars, i);
                push(out, &chars[i..end], Kind::Text);
                i = end;
            }
        }
    }
}

/// Where a `key:` ends, or None if this line has no key.
fn key_end(chars: &[char], from: usize) -> Option<usize> {
    for (at, &c) in chars.iter().enumerate().skip(from) {
        match c {
            // A colon ends the key when a space or the line end follows,
            // which is what separates "key: value" from "http://host".
            ':' if chars.get(at + 1).is_none_or(|n| *n == ' ' || *n == '\n' || *n == '\r') => {
                return Some(at);
            }
            '"' | '\'' | '#' => return None, // a value or a comment started
            _ => {}
        }
    }
    None
}

/// Past a quoted string, including the closing quote.
fn string_end(chars: &[char], start: usize) -> usize {
    let quote = chars[start];
    let mut i = start + 1;
    while i < chars.len() {
        if chars[i] == '\\' {
            i += 2; // an escaped character, whatever it is
            continue;
        }
        if chars[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    chars.len() // never closed: the rest of the line
}

/// Past a number, including a decimal point or a minus in front.
fn number_end(chars: &[char], start: usize) -> usize {
    let mut i = if chars[start] == '-' { start + 1 } else { start };
    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == 'e') {
        i += 1;
    }
    i
}

/// Past a bare word.
fn take_word(chars: &[char], start: usize) -> usize {
    let mut i = start;
    while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '-') {
        i += 1;
    }
    i.max(start + 1)
}

/// Past the run of characters that aren't the start of something colored.
fn take_until_interesting(chars: &[char], start: usize) -> usize {
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        // A minus only matters when a number follows it, so that a
        // "- " list dash and a "-1.5" value are told apart.
        let negative = c == '-' && chars.get(i + 1).is_some_and(char::is_ascii_digit);
        if c == '"' || c == '\'' || c == '#' || c == '&' || c == '*' || negative || c.is_ascii_alphanumeric() {
            break;
        }
        i += 1;
    }
    i.max(start + 1)
}

/// Take characters while they match, as one piece.
fn take_while(
    chars: &[char],
    start: usize,
    out: &mut Vec<(String, Kind)>,
    kind: Kind,
    ok: impl Fn(char) -> bool,
) -> usize {
    let mut i = start;
    while i < chars.len() && ok(chars[i]) {
        i += 1;
    }
    push(out, &chars[start..i], kind);
    i
}

/// Add a piece, skipping empty ones.
fn push(out: &mut Vec<(String, Kind)>, chars: &[char], kind: Kind) {
    if !chars.is_empty() {
        out.push((chars.iter().collect(), kind));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "text|kind" for each piece, so a test reads in one line.
    fn pieces(line: &str, yaml: bool) -> String {
        let mut out = Vec::new();
        if yaml {
            yaml_line(line, &mut out);
        } else {
            json_line(line, &mut out);
        }
        out.iter().map(|(t, k)| format!("{t}|{k:?}")).collect::<Vec<_>>().join("  ")
    }

    /// Whatever the colors, every character must come back out.
    fn nothing_lost(line: &str) {
        for yaml in [true, false] {
            let mut out = Vec::new();
            if yaml {
                yaml_line(line, &mut out);
            } else {
                json_line(line, &mut out);
            }
            let joined: String = out.iter().map(|(t, _)| t.as_str()).collect();
            assert_eq!(joined, line, "{} lost characters", if yaml { "yaml" } else { "json" });
        }
    }

    #[test]
    fn yaml_key_and_value() {
        // "SITE-SW1" stays one word: a hyphen inside a word isn't a list dash.
        let out = pieces("hostname: SITE-SW1\n", true);
        assert!(out.starts_with("hostname|Command  :|Text"), "{out}");
        assert!(out.contains("SITE-SW1|Text"), "{out}");
    }

    #[test]
    fn yaml_comment_number_and_bool() {
        assert!(pieces("# a note\n", true).starts_with("# a note\n|Comment"));
        assert!(pieces("  mtu: 9216\n", true).contains("9216|Number"));
        assert!(pieces("  enabled: true\n", true).contains("true|Keyword"));
        assert!(pieces("  name: \"core switch\"\n", true).contains("\"core switch\"|Str"));
    }

    #[test]
    fn yaml_list_item_and_anchor() {
        assert!(pieces("  - vlan: 100\n", true).contains("100|Number"));
        assert!(pieces("  base: &defaults\n", true).contains("&defaults|Variable"));
    }

    #[test]
    fn yaml_url_is_not_a_key() {
        // The colon in http:// has no space after it, so it isn't a key.
        let out = pieces("  url: http://example.com\n", true);
        assert!(out.starts_with("  |Text  url|Command"), "{out}");
    }

    #[test]
    fn json_keys_and_values() {
        let out = pieces("  \"hostname\": \"SITE-SW1\",\n", false);
        assert!(out.contains("\"hostname\"|Command"), "{out}");
        assert!(out.contains("\"SITE-SW1\"|Str"), "{out}");
    }

    #[test]
    fn json_numbers_and_words() {
        assert!(pieces("  \"mtu\": 9216,\n", false).contains("9216|Number"));
        assert!(pieces("  \"up\": true,\n", false).contains("true|Keyword"));
        assert!(pieces("  \"vrf\": null\n", false).contains("null|Keyword"));
        assert!(pieces("  \"drop\": -1.5\n", false).contains("-1.5|Number"));
    }

    #[test]
    fn every_character_survives() {
        for line in [
            "hostname: SITE-SW1\n",
            "  - { vlan: 100, name: USERS }\n",
            "  \"interfaces\": [\"Gi1/0/1\", \"Gi1/0/2\"],\n",
            "  weird:   \"un\\\"closed\n",
            "   \n",
            "",
            "{}\n",
            "  url: http://example.com/a?b=c#d\n",
        ] {
            nothing_lost(line);
        }
    }
}
