//! Syntax highlighter for ```cisco and ```junos code blocks
//! (```bash blocks are handled in bash.rs, using the same Kind colors).
//!
//! How it works (no magic, no big library):
//!   1. Go through the block one line at a time.
//!   2. If the line is a comment, color the whole line as a comment.
//!   3. Otherwise split the line into words and decide what each word is
//!      (address, interface, permit, deny, number, command, plain text).
//!
//! `cisco` covers IOS, IOS-XE, NX-OS and ASA - their syntax is close
//! enough that one set of rules works for all of them.

/// The kinds of things we color. Each one gets a color in theme.toml.
///
/// `#[derive(...)]` asks the compiler to write some standard code for us:
/// Debug = printable for tests, Clone/Copy = cheap to copy around,
/// PartialEq = can be compared with `==`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Comment,
    Command,
    Interface,
    Address,
    Permit,
    Deny,
    Number,
    Text,
    // Used by bash blocks:
    Keyword,  // if then fi for do done ...
    Variable, // $HOST ${IFACE} $1
    Str,      // "quoted" or 'quoted' text
    Flag,     // -r --dry-run
}

/// Which language a code block is written in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lang {
    Cisco,
    Junos,
    Bash,
    Show, // command output (```show or ```output)
    Yaml, // inventories, playbooks, API output
    Json,
    Python, // scripts: Netmiko, NAPALM, parsers
    Jinja,  // config templates: Cisco config with {{ }} / {% %} tags
}

impl Lang {
    /// The name shown on a code block in the preview.
    pub fn label(self) -> &'static str {
        match self {
            Lang::Cisco => "cisco",
            Lang::Junos => "junos",
            Lang::Bash => "bash",
            Lang::Show => "show",
            Lang::Yaml => "yaml",
            Lang::Json => "json",
            Lang::Python => "python",
            Lang::Jinja => "jinja",
        }
    }

    /// Turn the tag after ``` into a Lang. Returns None for tags we
    /// don't highlight (those blocks are left to the normal renderer).
    ///
    /// `Option<Lang>` means "either Some(lang) or None" - Rust's way of
    /// saying "there might not be an answer" without using null.
    pub fn from_tag(tag: &str) -> Option<Lang> {
        match tag.to_ascii_lowercase().as_str() {
            "cisco" => Some(Lang::Cisco),
            "junos" => Some(Lang::Junos),
            "bash" | "sh" | "shell" => Some(Lang::Bash),
            "show" | "output" => Some(Lang::Show),
            "yaml" | "yml" => Some(Lang::Yaml),
            "json" => Some(Lang::Json),
            "python" | "py" | "python3" => Some(Lang::Python),
            "jinja" | "jinja2" | "j2" => Some(Lang::Jinja),
            _ => None,
        }
    }
}

/// Words that allow / enable something.
const PERMIT_WORDS: &[&str] = &["permit", "accept", "allow", "enable", "active"];

/// Words that block / disable something.
const DENY_WORDS: &[&str] = &[
    "deny", "reject", "discard", "drop", "shutdown", "disable", "inactive",
];

/// Interface name prefixes. A word counts as an interface when it starts
/// with one of these (any case) and the rest is digits and / . : -
/// e.g. Gi0/1, GigabitEthernet1/0/24, Po10, Vlan100, ge-0/0/0, ae0, lo0
const INTERFACE_PREFIXES: &[&str] = &[
    // Cisco (long names first so they win over the short ones)
    "hundredgige", "fortygigabitethernet", "twentyfivegige", "tengigabitethernet",
    "gigabitethernet", "fastethernet", "ethernet", "port-channel", "loopback",
    "tunnel", "serial", "vlan", "management", "mgmt", "bdi", "nve",
    "hu", "fo", "twe", "te", "gi", "fa", "eth", "et", "po", "lo", "tu", "se", "vl",
    // Junos
    "ge-", "xe-", "et-", "mge-", "ae", "irb", "fxp", "em", "reth",
];

/// Split one code block into colored pieces.
///
/// Returns a list of (text, kind) pairs. Glued back together, the text
/// pieces are exactly the original block - nothing is added or lost.
///
/// `&str` is a borrowed piece of text: we only read it, we don't own it.
/// `Vec<...>` is a growable list (like a Python list).
pub fn highlight(code: &str, lang: Lang) -> Vec<(String, Kind)> {
    // These two read the whole block at once (a Python docstring or a Jinja
    // {# comment #} can run over several lines), not line by line.
    match lang {
        Lang::Python => return crate::python::highlight(code),
        Lang::Jinja => return crate::jinja::highlight(code),
        _ => {}
    }
    let mut out = Vec::new();

    // split_inclusive keeps the '\n' on each line, so nothing gets lost.
    for line in code.split_inclusive('\n') {
        match lang {
            Lang::Bash => {
                crate::bash::line(line, &mut out);
                continue;
            }
            Lang::Show => {
                crate::show::line(line, &mut out);
                continue;
            }
            Lang::Yaml => {
                crate::data::yaml_line(line, &mut out);
                continue;
            }
            Lang::Json => {
                crate::data::json_line(line, &mut out);
                continue;
            }
            _ => {}
        }
        if is_comment(line, lang) {
            out.push((line.to_string(), Kind::Comment));
            continue;
        }
        highlight_line(line, &mut out);
    }
    out
}

/// Is this whole line a comment?
///   Cisco: lines starting with !
///   Junos: lines starting with # or /*
fn is_comment(line: &str, lang: Lang) -> bool {
    let t = line.trim_start();
    match lang {
        Lang::Cisco => t.starts_with('!'),
        Lang::Junos => t.starts_with('#') || t.starts_with("/*"),
        Lang::Bash => t.starts_with('#'),
        Lang::Show => false, // output has no comments
        // These two never reach here: highlight() hands their lines
        // straight to data.rs, which finds their comments itself.
        Lang::Yaml | Lang::Json => false,
        // Never reach here either: highlight() hands them to their own files.
        Lang::Python | Lang::Jinja => false,
    }
}

/// Color the words of one (non-comment) line.
///
/// `out: &mut Vec<...>` means we borrow the list *with permission to
/// change it* - that's how this function adds to the caller's list.
fn highlight_line(line: &str, out: &mut Vec<(String, Kind)>) {
    let mut first_word = true;
    let mut after_no = false; // was the previous word "no"?
    let mut piece = String::new(); // the word or space-run being collected
    let mut in_space = false;

    // Walk the line character by character, cutting it into runs of
    // "word" and runs of "whitespace".
    for ch in line.chars() {
        let is_space = ch.is_whitespace();
        if !piece.is_empty() && is_space != in_space {
            flush(&mut piece, in_space, &mut first_word, &mut after_no, out);
        }
        in_space = is_space;
        piece.push(ch);
    }
    if !piece.is_empty() {
        flush(&mut piece, in_space, &mut first_word, &mut after_no, out);
    }
}

/// Hand a finished run of text to the output list with its color.
fn flush(
    piece: &mut String,
    is_space: bool,
    first_word: &mut bool,
    after_no: &mut bool,
    out: &mut Vec<(String, Kind)>,
) {
    // std::mem::take moves the text out and leaves an empty String behind,
    // so we can keep reusing `piece` without copying.
    let text = std::mem::take(piece);
    if is_space {
        out.push((text, Kind::Text));
        return;
    }

    // Junos lines end with ; and use { } - peel those off so "ge-0/0/0;"
    // is still recognized, then color the punctuation as plain text.
    let core = text.trim_end_matches([';', '{', '}']);
    let tail = &text[core.len()..];

    if !core.is_empty() {
        let mut kind = classify(core, *first_word);
        // "no" reverses the meaning: "no shutdown" turns something ON,
        // so swap the deny/permit colors for the word after "no".
        if *after_no {
            kind = match kind {
                Kind::Deny => Kind::Permit,
                Kind::Permit => Kind::Deny,
                other => other,
            };
        }
        *after_no = core.eq_ignore_ascii_case("no");
        out.push((core.to_string(), kind));
    }
    if !tail.is_empty() {
        out.push((tail.to_string(), Kind::Text));
    }
    *first_word = false;
}

/// Decide what one word is. Order matters: the first match wins.
fn classify(word: &str, first_word: bool) -> Kind {
    let lower = word.to_ascii_lowercase();

    if is_address(word) {
        Kind::Address
    } else if is_interface(&lower) {
        Kind::Interface
    } else if DENY_WORDS.contains(&lower.as_str()) {
        Kind::Deny
    } else if PERMIT_WORDS.contains(&lower.as_str()) {
        Kind::Permit
    } else if word.chars().all(|c| c.is_ascii_digit()) {
        Kind::Number
    } else if first_word {
        // The first word on a line is the command: interface, router,
        // hostname, set, delete, show ...
        Kind::Command
    } else {
        Kind::Text
    }
}

pub(crate) fn is_interface(lower: &str) -> bool {
    INTERFACE_PREFIXES.iter().any(|prefix| {
        // strip_prefix gives Some(rest) if `lower` starts with `prefix`.
        match lower.strip_prefix(prefix) {
            Some(rest) => {
                rest.starts_with(|c: char| c.is_ascii_digit())
                    && rest.chars().all(|c| c.is_ascii_digit() || "/.:-".contains(c))
            }
            None => false,
        }
    })
}

/// IPv4 (with optional /prefix), IPv6 (with optional /prefix) or a MAC.
pub(crate) fn is_address(word: &str) -> bool {
    is_ipv4(word) || is_ipv6(word) || is_mac(word)
}

fn is_ipv4(word: &str) -> bool {
    // Allow an optional "/24" style prefix length on the end.
    let (addr, prefix) = match word.split_once('/') {
        Some((a, p)) => (a, Some(p)),
        None => (word, None),
    };
    if let Some(p) = prefix {
        match p.parse::<u8>() {
            Ok(n) if n <= 32 => {}
            _ => return false,
        }
    }
    let octets: Vec<&str> = addr.split('.').collect();
    octets.len() == 4
        && octets
            .iter()
            .all(|o| !o.is_empty() && o.len() <= 3 && o.parse::<u8>().is_ok())
}

fn is_ipv6(word: &str) -> bool {
    let addr = word.split('/').next().unwrap_or(word);
    let colons = addr.matches(':').count();
    if colons < 2 || !addr.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
        return false;
    }
    // Avoid treating times like 12:30:45 as addresses: real IPv6 has
    // "::", or more than two colons, or hex letters.
    addr.contains("::") || colons > 2 || addr.chars().any(|c| c.is_ascii_alphabetic())
}

/// Cisco style aabb.ccdd.eeff
fn is_mac(word: &str) -> bool {
    let groups: Vec<&str> = word.split('.').collect();
    groups.len() == 3
        && groups
            .iter()
            .all(|g| g.len() == 4 && g.chars().all(|c| c.is_ascii_hexdigit()))
}

// ---------------------------------------------------------------------
// Tests: run with `cargo test`. Each one checks a small example.
// All addresses are private (RFC 1918) or documentation (2001:db8::/32).
// ---------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: find the kind given to a specific word.
    fn kind_of(code: &str, lang: Lang, word: &str) -> Kind {
        highlight(code, lang)
            .into_iter()
            .find(|(t, _)| t == word)
            .map(|(_, k)| k)
            .unwrap_or_else(|| panic!("word {word:?} not found"))
    }

    #[test]
    fn nothing_lost() {
        let code = "interface Gi0/1\n ip address 10.1.1.2 255.255.255.0\n!\n";
        let joined: String = highlight(code, Lang::Cisco).into_iter().map(|(t, _)| t).collect();
        assert_eq!(joined, code);
    }

    #[test]
    fn cisco_basics() {
        let code = "interface GigabitEthernet0/1\n ip address 10.1.1.2 255.255.255.0\n no shutdown\n! a comment\n";
        assert_eq!(kind_of(code, Lang::Cisco, "interface"), Kind::Command);
        assert_eq!(kind_of(code, Lang::Cisco, "GigabitEthernet0/1"), Kind::Interface);
        assert_eq!(kind_of(code, Lang::Cisco, "10.1.1.2"), Kind::Address);
        assert_eq!(kind_of(code, Lang::Cisco, "255.255.255.0"), Kind::Address);
        assert_eq!(kind_of(code, Lang::Cisco, "shutdown"), Kind::Permit); // "no shutdown" = up
        assert_eq!(kind_of(code, Lang::Cisco, "! a comment\n"), Kind::Comment);
        assert_eq!(kind_of(" shutdown\n", Lang::Cisco, "shutdown"), Kind::Deny);
    }

    #[test]
    fn cisco_acl_and_short_names() {
        let code = "access-list 10 permit 192.168.0.0 0.0.255.255\naccess-list 10 deny any\ninterface Po10\n";
        assert_eq!(kind_of(code, Lang::Cisco, "permit"), Kind::Permit);
        assert_eq!(kind_of(code, Lang::Cisco, "deny"), Kind::Deny);
        assert_eq!(kind_of(code, Lang::Cisco, "10"), Kind::Number);
        assert_eq!(kind_of(code, Lang::Cisco, "Po10"), Kind::Interface);
    }

    #[test]
    fn junos_set_and_braces() {
        let code = "# comment\nset interfaces ge-0/0/0 unit 0 family inet address 172.16.0.1/30\ninterfaces {\n    ae0;\n}\n";
        assert_eq!(kind_of(code, Lang::Junos, "# comment\n"), Kind::Comment);
        assert_eq!(kind_of(code, Lang::Junos, "set"), Kind::Command);
        assert_eq!(kind_of(code, Lang::Junos, "ge-0/0/0"), Kind::Interface);
        assert_eq!(kind_of(code, Lang::Junos, "172.16.0.1/30"), Kind::Address);
        assert_eq!(kind_of(code, Lang::Junos, "ae0"), Kind::Interface);
        assert_eq!(kind_of(code, Lang::Junos, ";"), Kind::Text);
    }

    #[test]
    fn addresses() {
        assert!(is_ipv6("2001:db8::1/64"));
        assert!(is_ipv6("fe80::1"));
        assert!(!is_ipv6("12:30:45")); // a time, not an address
        assert!(is_mac("0011.2233.aabb"));
        assert!(!is_ipv4("300.1.1.1"));
        assert!(!is_ipv4("10.1.1.1/33"));
    }

    #[test]
    fn words_that_only_look_like_interfaces() {
        assert!(!is_interface("power"));
        assert!(!is_interface("telnet"));
        assert!(!is_interface("gi")); // prefix with no number
    }

    #[test]
    fn tags() {
        assert_eq!(Lang::from_tag("Cisco"), Some(Lang::Cisco));
        assert_eq!(Lang::from_tag("junos"), Some(Lang::Junos));
        assert_eq!(Lang::from_tag("sh"), Some(Lang::Bash));
        assert_eq!(Lang::from_tag("rust"), None); // a language we don't color
        assert_eq!(Lang::from_tag("py"), Some(Lang::Python));
        assert_eq!(Lang::from_tag("j2"), Some(Lang::Jinja));
    }
}
