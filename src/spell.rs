//! Spell check for the editor (View > Spell check).
//!
//! The engine is `spellbook` (MPL-2.0, pure Rust, reads Hunspell
//! dictionaries). The dictionary is the SCOWL en_US Hunspell list in
//! assets/dict/, built into the .exe (see assets/dict/license).
//!
//! Only prose is checked. Skipped: fenced code blocks, `inline code`,
//! URLs and link targets, HTML tags, and any word that looks technical -
//! ALL CAPS (VLAN, BGP), mixedCase (IPv6, camelCase), or part of a token
//! with digits, slashes, dots, colons or underscores in it (Gi0/1,
//! 10.0.0.1, switch.cfg, site_id).

use spellbook::Dictionary;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::OnceLock;

/// The dictionary, loaded once. Parsing takes a moment, so the app starts
/// it on a background thread (`load_in_background`) and the editor shows
/// no underlines until it's ready.
static DICT: OnceLock<Option<Dictionary>> = OnceLock::new();

const AFF: &str = include_str!("../assets/dict/index.aff");
const DIC: &str = include_str!("../assets/dict/index.dic");

/// Words a network engineer writes that the English dictionary doesn't
/// have. Lower case; a word is checked against this list in lower case.
const TECH_WORDS: &[&str] = &[
    "aaa", "acl", "acls", "api", "apis", "arp", "asa", "async", "auth", "autoconfig", "backend",
    "backup", "backups", "bgp", "bool", "boolean", "bootflash", "cdp", "changelog", "checkbox",
    "checkboxes", "cidr", "cisco", "cli", "config", "configs", "cpu", "crypto", "csv", "ctrl",
    "datacenter", "debian", "dhcp", "dialogs", "dns", "dropdown", "eigrp", "enum", "env", "esc",
    "etherchannel", "exe", "failover", "fastethernet", "filesystem", "firewall", "firewalls",
    "frontend", "gateway", "gigabitethernet", "github", "glyphs", "gui", "hostname",
    "hostnames", "hsrp", "html", "http", "https", "iana", "icmp", "ietf", "ios", "ip", "ips",
    "ipsec", "isp", "jinja", "json", "junos", "lacp", "lan", "lldp", "localhost", "login",
    "logins", "loopback", "loopbacks", "lte", "mac", "markdown", "md", "mgmt", "monospace",
    "mpls", "mtu", "multicast", "nat", "netmask", "netplan", "nmcli", "ntp", "nx", "ospf",
    "pdf", "plaintext", "portchannel", "pre", "prepend", "pvst", "qos", "radius", "readme",
    "redistributable", "renderer", "repo", "repos", "rfc", "rfcs", "rib", "roadmap", "runtime",
    "scp", "screenshot", "screenshots", "sftp", "snmp", "spanning", "ssh", "ssid",
    "strikethrough", "subinterface", "subinterfaces", "subnet", "subnets", "subnetting", "sudo",
    "syslog", "tacacs", "tcp", "telnet", "tftp", "timestamp", "timestamps", "toml", "toolbar",
    "traceroute", "trunked", "txt", "ubuntu", "udp", "unicast", "uplink", "uplinks", "url",
    "urls", "usb", "username", "usernames", "utf", "vlan", "vlans", "vpn", "vrf", "vrfs",
    "vrrp", "vty", "wan", "wi", "wlan", "workflow", "workflows", "xe", "yaml", "yml",
];

/// Start loading the dictionary on another thread, so the window opens
/// at once. `done` runs when it's ready (the app asks for a repaint).
pub fn load_in_background(done: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        dictionary();
        done();
    });
}

/// Load the dictionary right away, on this thread (for tests).
#[cfg(test)]
pub fn load_now() {
    dictionary();
}

/// The dictionary (loads it now if the background thread hasn't yet).
fn dictionary() -> Option<&'static Dictionary> {
    DICT.get_or_init(|| Dictionary::new(AFF, DIC).ok()).as_ref()
}

/// A misspelled word: where it is, in bytes and in characters (egui
/// counts characters), and the word itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Miss {
    pub bytes: Range<usize>,
    pub chars: Range<usize>,
    pub word: String,
}

/// The checker the app keeps: your own words, and the result for the
/// current text (worked out again only when the text changes).
#[derive(Default)]
pub struct Spell {
    /// Added with "Add to dictionary" (saved between runs), lower case.
    added: HashSet<String>,
    /// "Ignore" from the right-click menu: this run only, lower case.
    ignored: HashSet<String>,
    /// Every word already looked up: is it spelled right?
    known: HashMap<String, bool>,
    /// The text the misses belong to, and whether the dictionary was in.
    for_text: Option<(String, bool)>,
    misses: Vec<Miss>,
}

impl Spell {
    pub fn new(added: Vec<String>) -> Spell {
        Spell { added: added.into_iter().map(|w| w.to_lowercase()).collect(), ..Default::default() }
    }

    /// Your added words, sorted (the app saves these).
    pub fn added_words(&self) -> Vec<String> {
        let mut words: Vec<String> = self.added.iter().cloned().collect();
        words.sort();
        words
    }

    /// Bring the misses up to date with `text`. Cheap when nothing changed.
    pub fn refresh(&mut self, text: &str) {
        let ready = DICT.get().is_some_and(|d| d.is_some());
        if matches!(&self.for_text, Some((t, r)) if t == text && *r == ready) {
            return;
        }
        self.misses = if ready { self.find_misses(text) } else { Vec::new() };
        self.for_text = Some((text.to_string(), ready));
    }

    pub fn misses(&self) -> &[Miss] {
        &self.misses
    }

    /// Up to `max` suggestions for a word, best first.
    pub fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(dict) = dictionary() {
            dict.suggest(word, &mut out);
        }
        out.truncate(max);
        out
    }

    pub fn add(&mut self, word: &str) {
        self.added.insert(word.to_lowercase());
        self.forget(word);
    }

    pub fn ignore(&mut self, word: &str) {
        self.ignored.insert(word.to_lowercase());
        self.forget(word);
    }

    /// A word's answer changed: check the text again.
    fn forget(&mut self, word: &str) {
        self.known.remove(word);
        self.for_text = None;
    }

    fn find_misses(&mut self, text: &str) -> Vec<Miss> {
        let mut misses = Vec::new();
        // Characters counted as we go, for the char ranges.
        let (mut char_at, mut byte_at) = (0, 0);
        for word in words(text) {
            if self.is_right(&text[word.clone()]) {
                continue;
            }
            char_at += text[byte_at..word.start].chars().count();
            let len = text[word.clone()].chars().count();
            misses.push(Miss { chars: char_at..char_at + len, word: text[word.clone()].to_string(), bytes: word.clone() });
            char_at += len;
            byte_at = word.end;
        }
        misses
    }

    fn is_right(&mut self, word: &str) -> bool {
        if let Some(&right) = self.known.get(word) {
            return right;
        }
        let lower = word.to_lowercase();
        let right = TECH_WORDS.binary_search(&lower.as_str()).is_ok()
            || self.added.contains(&lower)
            || self.ignored.contains(&lower)
            || dictionary().is_none_or(|d| d.check(word));
        self.known.insert(word.to_string(), right);
        right
    }
}

/// The words to check, as byte ranges, in order. See the module notes for
/// what's skipped.
pub fn words(text: &str) -> Vec<Range<usize>> {
    let skip = skipped(text);
    let mut out = Vec::new();
    let mut s = 0; // index into `skip` (sorted)
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        // Next token: a run of non-whitespace.
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < text.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        while s < skip.len() && skip[s].end <= start {
            s += 1;
        }
        if s < skip.len() && skip[s].start < i {
            // Part of the token is code / a URL: check only the part
            // before it (e.g. "word`code`" checks "word").
            if skip[s].start <= start {
                continue;
            }
            token_words(text, start..skip[s].start, &mut out);
            continue;
        }
        token_words(text, start..i, &mut out);
    }
    out
}

/// The checkable words in one whitespace-separated token.
fn token_words(text: &str, token: Range<usize>, out: &mut Vec<Range<usize>>) {
    let t = &text[token.clone()];
    // Technical tokens: paths, addresses, hostnames, file names, numbers.
    let between = |c: char| {
        t.char_indices().any(|(i, ch)| {
            ch == c
                && t[..i].chars().next_back().is_some_and(char::is_alphanumeric)
                && t[i + 1..].chars().next().is_some_and(char::is_alphanumeric)
        })
    };
    if t.chars().any(|c| c.is_ascii_digit() || matches!(c, '/' | '\\' | '@' | '=' | '{' | '}' | '$' | '%'))
        || between('.')
        || between(':')
        || between('_')
    {
        return;
    }
    // Words: letters with apostrophes inside (don't, it's). A hyphen
    // splits a word (well-known checks "well" and "known").
    let mut chars = t.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if !c.is_alphabetic() {
            continue;
        }
        let mut end = i + c.len_utf8();
        while let Some(&(j, d)) = chars.peek() {
            let apostrophe = matches!(d, '\'' | '’') && t[j + d.len_utf8()..].chars().next().is_some_and(char::is_alphabetic);
            if d.is_alphabetic() || apostrophe {
                end = j + d.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        let word = &t[i..end];
        if looks_checkable(word) {
            out.push(token.start + i..token.start + end);
        }
    }
}

/// Short words, acronyms (VLAN) and mixedCase (IPv, iPhone) are left alone.
fn looks_checkable(word: &str) -> bool {
    word.chars().count() >= 2 && !word.chars().skip(1).any(char::is_uppercase)
}

/// The parts of the text that aren't prose, as sorted byte ranges.
fn skipped(text: &str) -> Vec<Range<usize>> {
    let mut skip = crate::md_style::code_blocks(text);
    let mut line_start = 0;
    for line in text.split_inclusive('\n') {
        let in_block = skip.iter().any(|b| b.start <= line_start && line_start < b.end);
        if !in_block {
            skip_in_line(line, line_start, &mut skip);
        }
        line_start += line.len();
    }
    skip.sort_by_key(|r| r.start);
    skip
}

/// Inline code, URLs, link targets, <tags> and reference definitions.
fn skip_in_line(line: &str, at: usize, skip: &mut Vec<Range<usize>>) {
    // [label]: https://... - the whole line is a link definition.
    let trimmed = line.trim_start();
    if trimmed.starts_with('[') && trimmed.contains("]:") {
        skip.push(at..at + line.len());
        return;
    }
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            // `code` (a run of n backticks closed by the same run).
            b'`' => {
                let run = b[i..].iter().take_while(|&&c| c == b'`').count();
                let fence = &line[i..i + run];
                match line[i + run..].find(fence) {
                    Some(close) => {
                        let end = i + run + close + run;
                        skip.push(at + i..at + end);
                        i = end;
                    }
                    None => i += run,
                }
            }
            // ](target) - a link or image destination.
            b']' if b.get(i + 1) == Some(&b'(') => {
                let end = line[i..].find(')').map_or(line.len(), |e| i + e + 1);
                skip.push(at + i..at + end);
                i = end;
            }
            // <tag>, </tag>, <https://...>
            b'<' if b.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'/' || *c == b'!') => {
                let end = line[i..].find('>').map_or(line.len(), |e| i + e + 1);
                skip.push(at + i..at + end);
                i = end;
            }
            _ => {
                let rest = &line[i..];
                let starts_word = i == 0 || !b[i - 1].is_ascii_alphanumeric();
                if starts_word && ["http://", "https://", "ftp://", "www.", "file:"].iter().any(|p| rest.starts_with(p)) {
                    let end = rest.find(|c: char| c.is_whitespace() || c == ')' || c == '>').map_or(line.len(), |e| i + e);
                    skip.push(at + i..at + end);
                    i = end;
                } else {
                    i += rest.chars().next().map_or(1, char::len_utf8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(text: &str) -> Vec<&str> {
        words(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn tech_words_are_sorted() {
        // binary_search needs it.
        assert!(TECH_WORDS.windows(2).all(|w| w[0] < w[1]), "TECH_WORDS must stay sorted and unique");
    }

    #[test]
    fn only_prose_is_checked() {
        let text = "Set the **hostnme** on Gi0/1 and `int vlan` see https://example.com/x.\n\
                    ```cisco\nhostname R1\n```\n\
                    Use [the guide](docs/guide.md) and VLAN IPv6 for switch.cfg <br> site_id don't well-known\n";
        assert_eq!(
            checked(text),
            ["Set", "the", "hostnme", "on", "and", "see", "Use", "the", "guide", "and", "for", "don't", "well", "known"]
        );
    }

    #[test]
    fn finds_misspellings_with_char_positions() {
        let mut spell = Spell::new(vec!["Ron".into()]);
        dictionary().expect("dictionary parses");
        let text = "Note \u{2014} recieve the configg, Ron.\n";
        spell.refresh(text);
        let words: Vec<&str> = spell.misses().iter().map(|m| m.word.as_str()).collect();
        assert_eq!(words, ["recieve", "configg"]);
        // The dash is 3 bytes but 1 character.
        let m = &spell.misses()[0];
        assert_eq!(m.bytes.start, m.chars.start + 2);
        assert!(spell.suggest("recieve", 5).contains(&"receive".to_string()));
        spell.add("configg");
        spell.refresh(text);
        assert_eq!(spell.misses().len(), 1);
        assert_eq!(spell.added_words(), ["configg", "ron"]);
    }
}
