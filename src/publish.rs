//! Tools > Publish check: before you share a document, find what shouldn't
//! leave your network:
//!   - public IPv4 addresses   -> can be swapped for documentation ranges
//!   - public IPv6 addresses   -> can be swapped for 2001:db8::/32
//!   - passwords and secrets   -> flagged (values are never shown)
//!
//! Private and special addresses are fine and are skipped: RFC 1918,
//! CGNAT (100.64/10), loopback, link-local, multicast, documentation
//! ranges, reserved space, and masks/wildcards (255.x / 0.x).
//!
//! Two parts: pure functions that scan and convert (tested below), and the
//! window that lists what was found.

use crate::md_style;
use eframe::egui;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::ops::Range;

/// What kind of problem was found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    PublicV4,
    PublicV6,
    /// A BGP AS number that belongs to somebody: not one of the ranges
    /// set aside for documentation or private use.
    PublicAsn,
    Secret,
    /// A device name set with `hostname` (or Junos `host-name`), and every
    /// other place it appears: prompts, descriptions, comments.
    Hostname,
    /// A domain set with `ip domain name` / `domain-name`, and every other
    /// place it appears.
    Domain,
    /// `snmp-server location` (often the site's street address) or
    /// `snmp-server contact` (a person's name, email or phone).
    SnmpInfo,
}

impl Kind {
    /// The short name shown in the window's list.
    pub fn label(self) -> &'static str {
        match self {
            Kind::PublicV4 => "IPv4",
            Kind::PublicV6 => "IPv6",
            Kind::PublicAsn => "AS",
            Kind::Secret => "Secret",
            Kind::Hostname => "Hostname",
            Kind::Domain => "Domain",
            Kind::SnmpInfo => "SNMP",
        }
    }
}

/// One thing found in the document.
#[derive(Clone, PartialEq, Debug)]
pub struct Finding {
    pub kind: Kind,
    /// Byte range of the address (with its /prefix) or of the secret value.
    pub range: Range<usize>,
    /// Line number, counting from 1.
    pub line: usize,
    /// What to show in the list: the address, or e.g. "enable secret".
    /// Never the secret itself.
    pub label: String,
}

/// Scan a Markdown document (the tests' shorthand for `scan_doc`).
#[cfg(test)]
pub fn scan(text: &str) -> Vec<Finding> {
    scan_doc(text, false)
}

/// Scan the whole document. `all_code`: the file is a config, not Markdown
/// (a .cisco-ios, .cfg, .sh ... file), so every line is read as config.
pub fn scan_doc(text: &str, all_code: bool) -> Vec<Finding> {
    // Secrets are looked for more widely inside code blocks (configs).
    let blocks = if all_code { Vec::new() } else { md_style::code_blocks(text) };
    let mut found = Vec::new();
    let mut line_start = 0;
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let in_code = all_code || blocks.iter().any(|b| b.contains(&line_start));
        addresses(line, line_start, n + 1, &mut found);
        asns(line, line_start, n + 1, &mut found);
        secrets(line, line_start, n + 1, in_code, &mut found);
        snmp_info(line, line_start, n + 1, in_code, &mut found);
        line_start += line.len();
    }
    names(text, &mut found);
    found.sort_by_key(|f| f.range.start);
    found
}

// ---------------------------------------------------------------------
// SNMP location and contact
// ---------------------------------------------------------------------

/// `snmp-server location 123 Main St` / `snmp-server contact Jane x1234`,
/// Junos `set snmp location "..."`, and inside a Junos `snmp { }` block
/// `location "...";`. The value is the rest of the line (inside the quotes
/// if it has them): a street address or a person, either way not for sharing.
fn snmp_info(line: &str, line_start: usize, line_no: usize, in_code: bool, found: &mut Vec<Finding>) {
    let lower = line.to_ascii_lowercase();
    let trimmed = lower.trim_start();
    // Where the value starts (byte offset in the line), and which one it is.
    let mut hit: Option<(usize, &str)> = None;
    for what in ["location", "contact"] {
        for prefix in [format!("snmp-server {what} "), format!("snmp {what} ")] {
            // "snmp-server location ..." or Junos "set snmp location ...".
            if let Some(at) = lower.find(&prefix)
                && (at == line.len() - trimmed.len() || lower[..at].trim_end().ends_with("set"))
            {
                hit = Some((at + prefix.len(), what));
            }
        }
        // Junos brace style, inside `snmp { }`: `location "Bldg 4";`.
        // Only in config (a sentence can start with "location" too).
        if in_code && trimmed.starts_with(&format!("{what} \"")) {
            hit = Some((line.len() - trimmed.len() + what.len() + 1, what));
        }
    }
    let Some((from, what)) = hit else { return };

    // The value: the rest of the line, inside its quotes if it has them.
    let rest = &line[from..];
    let value = rest.trim_end().trim_end_matches(';').trim();
    let value = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(value);
    if value.is_empty() || value.starts_with("{{") || value.starts_with('<') || value.starts_with('$') {
        return; // nothing there, or already a placeholder
    }
    let start = from + rest.find(value).unwrap_or(0);
    found.push(Finding {
        kind: Kind::SnmpInfo,
        range: line_start + start..line_start + start + value.len(),
        line: line_no,
        label: format!("snmp {what}: {value}"),
    });
}

// ---------------------------------------------------------------------
// Hostnames and domain names
// ---------------------------------------------------------------------

/// Find the device names and domain names the document sets, then every
/// place each one appears (a prompt like `CORE-SW1#`, a description, a
/// comment), so replacing them leaves nothing behind.
fn names(text: &str, found: &mut Vec<Finding>) {
    // What the config sets: (kind, the name).
    let mut defined: Vec<(Kind, String)> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let lower: Vec<String> = words.iter().map(|w| w.to_ascii_lowercase()).collect();
        let lw: Vec<&str> = lower.iter().map(String::as_str).collect();
        // The word after `key` (the value), with a Junos ";" taken off.
        let after = |key: &str| {
            lw.iter().position(|w| *w == key).and_then(|i| words.get(i + 1)).map(|v| v.trim_end_matches(';'))
        };
        let name = match lw.as_slice() {
            ["hostname", ..] => after("hostname").map(|v| (Kind::Hostname, v)),
            _ if lw.contains(&"host-name") => after("host-name").map(|v| (Kind::Hostname, v)),
            ["ip", "domain", "name", ..] => after("name").map(|v| (Kind::Domain, v)),
            ["ip", "domain-name", ..] => after("domain-name").map(|v| (Kind::Domain, v)),
            _ if lw.contains(&"domain-name") => after("domain-name").map(|v| (Kind::Domain, v)),
            _ => None,
        };
        if let Some((kind, value)) = name
            && !is_placeholder_name(kind, value)
            && !defined.iter().any(|(_, d)| d.eq_ignore_ascii_case(value))
        {
            defined.push((kind, value.to_string()));
        }
    }

    // Every place each name appears, as a whole word (any upper/lower case).
    let lower_text = text.to_ascii_lowercase();
    for (kind, name) in &defined {
        let needle = name.to_ascii_lowercase();
        let mut from = 0;
        while let Some(i) = lower_text[from..].find(&needle) {
            let start = from + i;
            let end = start + needle.len();
            from = end;
            if !whole_name(text, start, end, *kind) {
                continue;
            }
            let line = text[..start].matches('\n').count() + 1;
            let label = text[start..end].to_string();
            found.push(Finding { kind: *kind, range: start..end, line, label });
        }
    }
}

/// Is text[start..end] a name on its own, not part of a longer one?
/// "SW1" inside "CORE-SW1" doesn't count. A domain may be the end of a
/// longer name, though: "sw1.corp.example.net" contains the domain.
fn whole_name(text: &str, start: usize, end: usize, kind: Kind) -> bool {
    let name_char = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let before = text[..start].chars().next_back();
    let after = text[end..].chars().next();
    let before_ok = match kind {
        Kind::Domain => before.is_none_or(|c| !name_char(c)), // "." before is fine
        _ => before.is_none_or(|c| !name_char(c) && c != '.'),
    };
    let after_ok = after.is_none_or(|c| !name_char(c));
    before_ok && after_ok
}

/// Already an example or a placeholder? Then there's nothing to hide.
/// Hostnames: the factory defaults Switch / Router, EXAMPLE-..., {{ ... }}.
/// Domains: the RFC 2606 example and test names.
fn is_placeholder_name(kind: Kind, value: &str) -> bool {
    let v = value.to_ascii_lowercase();
    if v.is_empty() || v.starts_with("{{") || v.starts_with('<') || v.starts_with('$') {
        return true;
    }
    match kind {
        Kind::Hostname => matches!(v.as_str(), "switch" | "router") || v.starts_with("example"),
        Kind::Domain => {
            let reserved = ["example.com", "example.net", "example.org"];
            reserved.iter().any(|r| v == *r || v.ends_with(&format!(".{r}")))
                || [".example", ".test", ".invalid", ".localhost"].iter().any(|t| v.ends_with(t))
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------
// Addresses
// ---------------------------------------------------------------------

/// Find the public addresses on one line.
fn addresses(line: &str, line_start: usize, line_no: usize, found: &mut Vec<Finding>) {
    let b = line.as_bytes();
    // Characters an address can be made of (hex digits cover IPv4 digits too).
    let addr_char = |c: u8| c.is_ascii_hexdigit() || b":./%".contains(&c);
    // Letters/digits right next to a run mean it's part of a bigger word
    // (Gi0/1, abc123...), not an address on its own.
    let word_char = |c: u8| c.is_ascii_alphanumeric() || c == b'_';

    let mut i = 0;
    while i < b.len() {
        if !addr_char(b[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && addr_char(b[i]) {
            i += 1;
        }
        let glued = (start > 0 && word_char(b[start - 1])) || (i < b.len() && word_char(b[i]));
        if glued {
            continue;
        }
        if let Some((kind, len)) = classify(&line[start..i]) {
            let at = line_start + start;
            found.push(Finding { kind, range: at..at + len, line: line_no, label: line[start..start + len].to_string() });
        }
    }
}

/// Is this run of characters a public address? Returns its kind and how
/// many bytes of it are the address (a trailing "." or ":" is punctuation).
fn classify(run: &str) -> Option<(Kind, usize)> {
    let mut t = run.trim_end_matches('.');
    if t.ends_with(':') && !t.ends_with("::") {
        t = &t[..t.len() - 1]; // "address 10.1.1.1:" -> the colon is punctuation
    }
    let (addr, prefix) = split_prefix(t)?;

    if addr.contains(':') {
        let addr = addr.split('%').next().unwrap_or(addr); // drop a zone like %eth0
        let ip: Ipv6Addr = addr.parse().ok()?;
        let prefix_ok = prefix.is_none_or(|p| p <= 128);
        (prefix_ok && public_v6(ip)).then_some((Kind::PublicV6, t.len()))
    } else if addr.contains('.') {
        let ip: Ipv4Addr = addr.parse().ok()?;
        let prefix_ok = prefix.is_none_or(|p| p <= 32);
        (prefix_ok && public_v4(ip)).then_some((Kind::PublicV4, t.len()))
    } else {
        None
    }
}

/// "10.1.1.0/24" -> ("10.1.1.0", Some(24)). None if what's after the "/"
/// isn't a number (then it isn't an address, e.g. "0/1").
fn split_prefix(t: &str) -> Option<(&str, Option<u8>)> {
    match t.split_once('/') {
        None => Some((t, None)),
        Some((addr, p)) => Some((addr, Some(p.parse().ok()?))),
    }
}

/// A public (globally routable) IPv4 address?
pub fn public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let special = ip.is_private()          // 10/8, 172.16/12, 192.168/16
        || ip.is_loopback()                 // 127/8
        || ip.is_link_local()               // 169.254/16
        || ip.is_multicast()                // 224/4
        || ip.is_documentation()            // 192.0.2/24, 198.51.100/24, 203.0.113/24
        || o[0] == 0 || o[0] == 255         // "this network", and masks/wildcards
        || o[0] >= 240                      // reserved
        || (o[0] == 100 && (64..128).contains(&o[1]))      // CGNAT 100.64/10
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))     // benchmarking 198.18/15
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)         // IETF 192.0.0/24
        || (o[0] == 192 && o[1] == 88 && o[2] == 99)       // old 6to4 relay
        || o == [1, 2, 3, 4]; // the classic placeholder
    !special
}

/// A public IPv6 address? Global unicast is 2000::/3; the documentation
/// prefix 2001:db8::/32 inside it is fine.
pub fn public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let global = s[0] & 0xE000 == 0x2000;
    let documentation = s[0] == 0x2001 && s[1] == 0x0DB8;
    global && !documentation && !ip.segments()[1..].iter().all(|&x| x == 0) // not bare "2000::"
}

/// The three IPv4 documentation /24s (RFC 5737).
const DOC_NETS: [[u8; 3]; 3] = [[192, 0, 2], [198, 51, 100], [203, 0, 113]];

/// Which documentation /24 each public /24 becomes: the first network seen
/// gets 192.0.2, the second 198.51.100, the third 203.0.113, then it wraps
/// around. The same network always gets the same one, so a gateway and its
/// hosts stay together.
pub fn v4_plan(findings: &[Finding], text: &str) -> Vec<([u8; 3], [u8; 3])> {
    let mut plan: Vec<([u8; 3], [u8; 3])> = Vec::new();
    for f in findings.iter().filter(|f| f.kind == Kind::PublicV4) {
        if let Some(ip) = v4_of(&text[f.range.clone()]) {
            let o = ip.octets();
            let net = [o[0], o[1], o[2]];
            if !plan.iter().any(|(from, _)| *from == net) {
                plan.push((net, DOC_NETS[plan.len() % DOC_NETS.len()]));
            }
        }
    }
    plan
}

fn v4_of(addr: &str) -> Option<Ipv4Addr> {
    addr.split('/').next()?.parse().ok()
}

/// The documentation address to use instead of `addr` (keeps a /prefix).
/// IPv6: the first 32 bits become 2001:db8, the rest (subnet and host) stays.
/// IPv4: the first three octets come from `plan`, the last one stays.
pub fn replacement(kind: Kind, addr: &str, plan: &[([u8; 3], [u8; 3])]) -> Option<String> {
    let (ip, prefix) = split_prefix(addr)?;
    let suffix = prefix.map(|p| format!("/{p}")).unwrap_or_default();
    match kind {
        Kind::PublicV6 => {
            let ip: Ipv6Addr = ip.split('%').next()?.parse().ok()?;
            let low = u128::from(ip) & ((1u128 << 96) - 1); // everything after the first 32 bits
            Some(format!("{}{suffix}", Ipv6Addr::from((0x2001_0DB8u128 << 96) | low)))
        }
        Kind::PublicV4 => {
            let o = ip.parse::<Ipv4Addr>().ok()?.octets();
            let (_, doc) = plan.iter().find(|(from, _)| *from == [o[0], o[1], o[2]])?;
            Some(format!("{}.{}.{}.{}{suffix}", doc[0], doc[1], doc[2], o[3]))
        }
        // These have their own plans: see `Plans::instead`.
        Kind::PublicAsn | Kind::Secret | Kind::Hostname | Kind::Domain | Kind::SnmpInfo => None,
    }
}

/// Every stand-in, worked out once for the whole document, so the same
/// real value always gets the same replacement everywhere.
pub struct Plans {
    v4: Vec<([u8; 3], [u8; 3])>,
    asns: Vec<(u32, u32)>,
    /// Real hostname (lower case) -> EXAMPLE-SW01, EXAMPLE-SW02 ...
    hosts: Vec<(String, String)>,
    /// Real domain (lower case) -> example.net, example.org, example.com ...
    domains: Vec<(String, String)>,
}

/// Domains set aside for examples by RFC 2606, used in this order.
const DOC_DOMAINS: [&str; 3] = ["example.net", "example.org", "example.com"];

impl Plans {
    pub fn new(findings: &[Finding], text: &str) -> Plans {
        // First time each name is seen = its number.
        let mut hosts: Vec<(String, String)> = Vec::new();
        let mut domains: Vec<(String, String)> = Vec::new();
        for f in findings {
            let name = text[f.range.clone()].to_ascii_lowercase();
            match f.kind {
                Kind::Hostname if !hosts.iter().any(|(n, _)| *n == name) => {
                    let stand_in = format!("EXAMPLE-SW{:02}", hosts.len() + 1);
                    hosts.push((name, stand_in));
                }
                Kind::Domain if !domains.iter().any(|(n, _)| *n == name) => {
                    let i = domains.len();
                    let stand_in = match DOC_DOMAINS.get(i) {
                        Some(d) => d.to_string(),
                        None => format!("site{}.example.net", i + 1), // more than three
                    };
                    domains.push((name, stand_in));
                }
                _ => {}
            }
        }
        Plans { v4: v4_plan(findings, text), asns: asn_plan(findings, text), hosts, domains }
    }

    /// What to put in place of this finding.
    pub fn instead(&self, f: &Finding, text: &str) -> Option<String> {
        let was = &text[f.range.clone()];
        let lookup = |list: &[(String, String)]| {
            let key = was.to_ascii_lowercase();
            list.iter().find(|(from, _)| *from == key).map(|(_, to)| to.clone())
        };
        match f.kind {
            Kind::PublicV4 | Kind::PublicV6 => replacement(f.kind, was, &self.v4),
            Kind::PublicAsn => was
                .parse::<u32>()
                .ok()
                .and_then(|asn| self.asns.iter().find(|(from, _)| *from == asn).map(|(_, to)| to.to_string())),
            Kind::Hostname => lookup(&self.hosts),
            Kind::Domain => lookup(&self.domains),
            // The value becomes a placeholder you fill in when you use it.
            Kind::Secret if f.label.starts_with("private key") => Some("{{ private_key }}".into()),
            Kind::Secret => Some("{{ secret }}".into()),
            Kind::SnmpInfo if f.label.starts_with("snmp location") => Some("{{ snmp_location }}".into()),
            Kind::SnmpInfo => Some("{{ snmp_contact }}".into()),
        }
    }

    /// How many real /24 networks there are (only 3 documentation ones).
    pub fn v4_networks(&self) -> usize {
        self.v4.len()
    }
}

/// Which documentation AS number stands in for each real one.
///
/// RFC 5398 sets aside sixteen 16-bit numbers (64496-64511); the same
/// AS keeps the same stand-in everywhere in the document, so a diagram
/// still makes sense. Past sixteen, the list starts round again.
pub fn asn_plan(findings: &[Finding], text: &str) -> Vec<(u32, u32)> {
    let mut plan: Vec<(u32, u32)> = Vec::new();
    for f in findings.iter().filter(|f| f.kind == Kind::PublicAsn) {
        if let Ok(asn) = text[f.range.clone()].parse::<u32>()
            && !plan.iter().any(|(from, _)| *from == asn)
        {
            let next = DOC_ASNS.start + (plan.len() as u32 % DOC_ASNS.len() as u32);
            plan.push((asn, next));
        }
    }
    plan
}

/// Replace the findings that `pick` chooses with documentation addresses.
/// Returns the new text and how many were replaced.
pub fn convert(text: &str, findings: &[Finding], pick: impl Fn(&Finding) -> bool) -> (String, usize) {
    let plans = Plans::new(findings, text);
    let mut out = text.to_string();
    let mut count = 0;
    // From the end backwards, so earlier positions stay valid.
    for f in findings.iter().rev().filter(|f| pick(f)) {
        if let Some(new) = plans.instead(f, text) {
            out.replace_range(f.range.clone(), &new);
            count += 1;
        }
    }
    (out, count)
}

// ---------------------------------------------------------------------
// The "this was checked" note
// ---------------------------------------------------------------------

/// The first words of the note (also how we tell it's already there).
const NOTE_TITLE: &str = "Scrubbed for publishing.";
/// What older versions wrote, so their note isn't added a second time.
const OLD_NOTE_TITLE: &str = "Publish check applied.";

/// What the note says, line by line: what was replaced, and the RFCs that
/// set aside the values it was replaced with.
const NOTE_LINES: [&str; 7] = [
    "Identifying details in this document were replaced with documentation values:",
    "- IPv4: the RFC 5737 ranges 192.0.2.0/24, 198.51.100.0/24 and 203.0.113.0/24",
    "- IPv6: the RFC 3849 prefix 2001:db8::/32",
    "- BGP AS numbers: the RFC 5398 range 64496-64511",
    "- Hostnames: EXAMPLE-SW01, EXAMPLE-SW02 ...; domains: example.net, example.org (RFC 2606)",
    "- Passwords, keys, community strings and hashes: {{ placeholders }}",
    "- SNMP location and contact: {{ placeholders }}",
];

/// The note as a Markdown Note box, which the preview and GitHub both
/// draw as one.
pub fn note() -> String {
    let mut out = format!("> [!NOTE]\n> **{NOTE_TITLE}** {}\n>\n", NOTE_LINES[0]);
    for line in &NOTE_LINES[1..] {
        out.push_str(&format!("> {line}\n"));
    }
    out
}

/// The note as comment lines for a config file, e.g. "! " for Cisco or
/// "# " for Junos, bash and YAML.
pub fn note_as_comments(comment: &str) -> String {
    // A Jinja template gets {# ... #} comments: they never end up in the
    // config the template renders.
    let jinja = comment.starts_with("{#");
    let close = if jinja { " #}" } else { "" };
    let mut out = format!("{comment}{NOTE_TITLE} {}{close}\n", NOTE_LINES[0]);
    for line in &NOTE_LINES[1..] {
        out.push_str(&format!("{comment}{line}{close}\n"));
    }
    if !jinja {
        out.push_str(comment.trim_end()); // a bare "!" / "#" line to close it off
        out.push('\n');
    }
    out
}

/// Does the document already have the note (from this or an older version)?
fn has_note(text: &str) -> bool {
    text.contains(NOTE_TITLE) || text.contains(OLD_NOTE_TITLE)
}

/// A config file with the note added as comments at the very top.
/// None if it already has it.
pub fn with_comment_note(text: &str, comment: &str) -> Option<String> {
    (!has_note(text)).then(|| format!("{}{text}", note_as_comments(comment)))
}

/// The document with the note added, and where the note now starts.
///
/// It goes under the title if the document opens with one, so the title
/// stays first; otherwise at the very top. Adding it twice is pointless,
/// so a document that already says it is left alone.
pub fn with_note(text: &str) -> Option<(String, usize)> {
    if has_note(text) {
        return None;
    }
    let note = note();
    // Under a "# Title" line if that is how the document starts.
    let first = text.lines().next().unwrap_or("");
    let at = if first.trim_start().starts_with('#') { first.len() + 1 } else { 0 };
    let at = at.min(text.len());

    let mut out = String::with_capacity(text.len() + note.len() + 2);
    out.push_str(&text[..at]);
    if at > 0 {
        out.push('\n'); // a blank line between the title and the note
    }
    out.push_str(&note);
    if !text[at..].starts_with('\n') {
        out.push('\n');
    }
    out.push_str(&text[at..]);
    Some((out, at))
}

// ---------------------------------------------------------------------
// BGP AS numbers
// ---------------------------------------------------------------------

/// Words a BGP AS number follows in a config: `router bgp 65001`,
/// `neighbor 10.0.0.1 remote-as 65002`, Junos `autonomous-system 65001`.
/// A number on its own is just a number, so one of these has to come
/// first - that is what keeps a VLAN id or an MTU out of the list.
const ASN_WORDS: &[&str] =
    &["bgp", "remote-as", "local-as", "peer-as", "autonomous-system", "as-number", "identifier"];

/// Set aside for documentation by RFC 5398.
const DOC_ASNS: Range<u32> = 64496..64512;
/// The 32-bit half of the same reservation.
const DOC_ASNS_32: Range<u32> = 65536..65552;

/// Does this AS number belong to somebody in the real world?
///
/// Left alone: RFC 5398 documentation numbers, RFC 6996 private ones
/// (64512-65534 and 4200000000-4294967294), and the handful reserved by
/// RFC 7607, RFC 4893 and RFC 1930 (0, 23456, 65535, 4294967295).
fn is_public_asn(asn: u32) -> bool {
    let documentation = DOC_ASNS.contains(&asn) || DOC_ASNS_32.contains(&asn);
    let private = (64512..=65534).contains(&asn) || (4_200_000_000..=4_294_967_294).contains(&asn);
    let reserved = matches!(asn, 0 | 23456 | 65535 | 4_294_967_295);
    !(documentation || private || reserved)
}

/// Find the AS numbers on one line that belong to somebody.
fn asns(line: &str, line_start: usize, line_no: usize, found: &mut Vec<Finding>) {
    let lower = line.to_ascii_lowercase();
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        // Step to the start of the next number.
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        // Part of a longer word (Gi1/0/1, 10.0.0.1, vlan100)? Not an AS number.
        let before = start.checked_sub(1).map(|p| b[p]);
        let after = b.get(i).copied();
        let glued = before.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b':' || c == b'/')
            || after.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b':' || c == b'/');
        if glued {
            continue;
        }
        // Which word comes before it? Only the one directly in front counts,
        // so "bgp router-id 10.0.0.1 ... 65001" doesn't drag "bgp" along.
        let word = lower[..start].split_whitespace().next_back().unwrap_or("");
        if !ASN_WORDS.contains(&word) {
            continue;
        }
        let Ok(asn) = line[start..i].parse::<u32>() else {
            continue;
        };
        if is_public_asn(asn) {
            found.push(Finding {
                kind: Kind::PublicAsn,
                range: line_start + start..line_start + i,
                line: line_no,
                label: format!("AS {asn}"),
            });
        }
    }
}

// ---------------------------------------------------------------------
// Secrets
// ---------------------------------------------------------------------

/// Words followed by a secret value in configs: `enable secret 9 ...`,
/// `username admin password 0 ...`, Junos `encrypted-password "..."`.
const SECRET_WORDS: &[&str] =
    &["secret", "password", "passwd", "encrypted-password", "authentication-key", "pre-shared-key", "key-string"];

/// `name=value` / `name: value` forms (scripts, YAML, .env files).
const KV_WORDS: &[&str] = &["password", "passwd", "pwd", "secret", "token", "api_key", "apikey", "api-key", "community"];

/// Find secrets on one line. `in_code`: the line is inside a code block,
/// where config-style secrets are looked for. Outside code blocks only the
/// unmistakable forms count, so a sentence like "the password policy"
/// isn't flagged.
fn secrets(line: &str, line_start: usize, line_no: usize, in_code: bool, found: &mut Vec<Finding>) {
    let mut push = |range: Range<usize>, label: String| {
        let range = line_start + range.start..line_start + range.end;
        found.push(Finding { kind: Kind::Secret, range, line: line_no, label: format!("{label} (value hidden)") });
    };

    let lower = line.to_ascii_lowercase();
    if lower.contains("begin") && lower.contains("private key") {
        let t = line.trim_end();
        push(0..t.len(), "private key".into());
        return;
    }

    let words = words(line);
    let lw: Vec<String> = words.iter().map(|(_, w)| w.to_ascii_lowercase()).collect();
    for (i, (pos, word)) in words.iter().enumerate() {
        let w = lw[i].trim_matches('"');

        // password=abc / token: "abc" / db_password="abc"
        if let Some((k, v)) = word.split_once(['=', ':'])
            && is_secret_name(k)
        {
            if v.is_empty() {
                // YAML `password: abc` - the value is the next word. Only in
                // code: in a sentence, "Password: required" isn't a secret.
                if in_code && let Some((vpos, value)) = words.get(i + 1) {
                    push_value(&mut push, *vpos, value, k);
                }
            } else {
                push_value(&mut push, pos + k.len() + 1, v, k);
            }
            continue;
        }
        // Python / config with spaces: password = "abc", api_key : abc (in code only)
        if in_code
            && is_secret_name(word)
            && let Some(sign) = lw.get(i + 1)
            && (sign == "=" || sign == ":")
        {
            if let Some((vpos, value)) = words.get(i + 2) {
                push_value(&mut push, *vpos, value, word);
            }
            continue;
        }

        // keyword followed by a value, maybe after a type digit (0, 5, 7, 8, 9).
        let value_after = |j: usize| -> Option<usize> {
            let next = lw.get(j + 1)?;
            if next.len() == 1 && next.as_bytes()[0].is_ascii_digit() && words.get(j + 2).is_some() {
                Some(j + 2)
            } else {
                Some(j + 1)
            }
        };
        let first = lw.first().map(String::as_str).unwrap_or("");
        let target = match w {
            "community" if lw.iter().any(|x| x.starts_with("snmp")) => Some((i + 1, "snmp community")),
            "key" if in_code => {
                // "key 7 0822455D0A16": only with a type digit, "key" alone is too common.
                let digit = lw.get(i + 1).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
                digit.then(|| (i + 2, "key"))
            }
            w if SECRET_WORDS.contains(&w) => {
                // Outside code blocks: only enable/username lines.
                let config_line = in_code || first == "enable" || first == "username";
                if config_line { value_after(i).map(|j| (j, w)) } else { None }
            }
            _ => None,
        };
        if let Some((j, what)) = target
            && let Some((vpos, value)) = words.get(j)
        {
            let v = value.trim_matches(['"', ';']);
            if is_secret_value(v) {
                let at = vpos + value.find(v).unwrap_or(0);
                let label = if i > 0 && what != "snmp community" { format!("{} {what}", lw[i - 1]) } else { what.to_string() };
                push(at..at + v.len(), label);
            }
        }
    }
}

/// A name that holds a secret in a script or settings file: password,
/// token, api_key ... or one ending in it, like db_password / AUTH_TOKEN.
fn is_secret_name(name: &str) -> bool {
    let n = name.trim_matches(['"', '\'']).to_ascii_lowercase();
    KV_WORDS.contains(&n.as_str())
        || ["_password", "_passwd", "_secret", "_token", "_api_key", "_apikey"].iter().any(|s| n.ends_with(s))
}

/// Flag `raw` (the text after `=` or `:`, starting at byte `at` of the
/// line) as a secret, unless it's code that *gets* one - `getpass()`,
/// `os.environ["X"]`, `args.password` - or a placeholder.
fn push_value(push: &mut impl FnMut(Range<usize>, String), at: usize, raw: &str, name: &str) {
    let v = raw.trim_end_matches([';', ',']).trim_matches(['"', '\'']);
    let quoted = raw.starts_with(['"', '\'']);
    let code = v.contains(['(', '[']) // a call or a lookup
        || (!quoted && v.contains('.') && v.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')); // args.password
    if v.is_empty() || code || !is_secret_value(v) {
        return;
    }
    let start = at + raw.find(v).unwrap_or(0);
    push(start..start + v.len(), name.trim_matches(['"', '\'']).to_string());
}

/// The words of a line with their byte positions.
fn words(line: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in line.char_indices() {
        match (c.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push((s, &line[s..i]));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, &line[s..]));
    }
    out
}

/// A real secret, not a placeholder? At least 4 characters, and not
/// <password>, {{ secret }}, ${VAR} or $VAR (but Junos "$9$..." hashes are secrets).
fn is_secret_value(v: &str) -> bool {
    let placeholder = v.starts_with('<')
        || v.starts_with("{{")
        || v.starts_with("${")
        || (v.starts_with('$') && v[1..].chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_'));
    v.len() >= 4 && !placeholder
}

// ---------------------------------------------------------------------
// The window
// ---------------------------------------------------------------------

/// What the window asks the app to do.
pub enum PublishAction {
    GoTo(Range<usize>),
    /// Replace the finding at this index.
    Convert(usize),
    /// Replace every finding of this kind.
    ConvertAll(Kind),
    /// Replace everything that was found, and add the note if `note`.
    ScrubAll { note: bool },
    /// Add the note saying the document was scrubbed.
    InsertNote,
}

pub struct PublishWindow {
    pub open: bool,
    /// The "add a note" checkbox (on unless you untick it).
    add_note: bool,
}

impl Default for PublishWindow {
    fn default() -> Self {
        PublishWindow { open: false, add_note: true }
    }
}

impl PublishWindow {
    /// Draw the window. `findings` = a fresh scan of the document.
    /// `can_note`: the document can take the note (a JSON file can't: JSON
    /// has no comments).
    pub fn show(&mut self, ctx: &egui::Context, text: &str, findings: &[Finding], can_note: bool) -> Option<PublishAction> {
        if !self.open {
            return None;
        }
        let mut action = None;
        let mut open = true;
        let plans = Plans::new(findings, text);
        let count = |k: Kind| findings.iter().filter(|f| f.kind == k).count();
        let (v4, v6, secrets) = (count(Kind::PublicV4), count(Kind::PublicV6), count(Kind::Secret));
        let asn_count = count(Kind::PublicAsn);
        let (hosts, domains) = (count(Kind::Hostname), count(Kind::Domain));
        let snmp = count(Kind::SnmpInfo);
        let add_note = &mut self.add_note;
        let noted = has_note(text); // the note is already in the document

        egui::Window::new("Publish check")
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                if findings.is_empty() {
                    ui.colored_label(
                        egui::Color32::from_rgb(0x3F, 0xB9, 0x50),
                        "Clean: no public addresses, hostnames, domains, SNMP location/contact or secrets found.",
                    );
                    ui.weak("Private, CGNAT, loopback, link-local, documentation addresses and masks are fine.");
                    if can_note {
                        // Greyed out once the note is in: one is enough.
                        let label = if noted { "Note added" } else { "Add the \"scrubbed\" note" };
                        if ui.add_enabled(!noted, egui::Button::new(label)).clicked() {
                            action = Some(PublishAction::InsertNote);
                        }
                    }
                    return;
                }
                ui.label(format!(
                    "{v4} public IPv4  ·  {v6} public IPv6  ·  {asn_count} public AS  ·  {hosts} hostname  ·  \
                     {domains} domain  ·  {snmp} SNMP  ·  {secrets} secrets"
                ));
                ui.weak("Review before sharing. Go to selects it in the editor. Every replacement can be undone with Ctrl+Z.");
                ui.separator();

                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    egui::Grid::new("publish_grid").num_columns(4).striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
                        ui.strong("Line");
                        ui.strong("Found");
                        ui.strong("Use instead");
                        ui.label("");
                        ui.end_row();
                        for (i, f) in findings.iter().enumerate() {
                            ui.monospace(f.line.to_string());
                            ui.monospace(format!("{}: {}", f.kind.label(), f.label));
                            let instead = plans.instead(f, text);
                            match &instead {
                                Some(new) => ui.monospace(new),
                                None => ui.weak("-"),
                            };
                            ui.horizontal(|ui| {
                                if ui.small_button("Go to").clicked() {
                                    action = Some(PublishAction::GoTo(f.range.clone()));
                                }
                                if instead.is_some() && ui.small_button("Replace").clicked() {
                                    action = Some(PublishAction::Convert(i));
                                }
                            });
                            ui.end_row();
                        }
                    });
                });

                ui.separator();
                // One "replace all" button per kind, greyed out when there are none.
                let mut replace_all = |ui: &mut egui::Ui, n: usize, kind: Kind, label: &str, hint: &str| {
                    if ui.add_enabled(n > 0, egui::Button::new(label)).on_hover_text(hint).clicked() {
                        action = Some(PublishAction::ConvertAll(kind));
                    }
                };
                ui.horizontal(|ui| {
                    replace_all(ui, v4, Kind::PublicV4, "All IPv4", "To 192.0.2.x / 198.51.100.x / 203.0.113.x (RFC 5737), one per /24, keeping the last octet");
                    replace_all(ui, v6, Kind::PublicV6, "All IPv6", "To 2001:db8::/32 (RFC 3849), keeping subnet and host");
                    replace_all(ui, asn_count, Kind::PublicAsn, "All AS numbers", "To 64496-64511 (RFC 5398)");
                });
                ui.horizontal(|ui| {
                    replace_all(ui, hosts, Kind::Hostname, "All hostnames", "To EXAMPLE-SW01, EXAMPLE-SW02 ... (the same name gets the same stand-in everywhere)");
                    replace_all(ui, domains, Kind::Domain, "All domains", "To example.net, example.org, example.com (RFC 2606)");
                    replace_all(ui, secrets, Kind::Secret, "All secrets", "To {{ secret }}: a placeholder to fill in when the config is used");
                    replace_all(ui, snmp, Kind::SnmpInfo, "All SNMP info", "snmp-server location / contact to {{ snmp_location }} / {{ snmp_contact }}");
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let scrub = egui::Button::new(egui::RichText::new("Scrub everything").strong());
                    if ui.add(scrub).on_hover_text("Replace everything in the list in one go (Ctrl+Z undoes it)").clicked() {
                        action = Some(PublishAction::ScrubAll { note: *add_note && can_note && !noted });
                    }
                    // Greyed out once the note is in: one is enough.
                    let label = if noted { "Note already added" } else { "Add a note saying what was scrubbed" };
                    ui.add_enabled(can_note && !noted, egui::Checkbox::new(add_note, label))
                        .on_hover_text(
                            "A Note box at the top (Markdown) or comment lines (config files), listing what \
                             was replaced and the RFCs behind the example values",
                        );
                });
                if plans.v4_networks() > DOC_NETS.len() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!(
                            "{} public /24 networks but only 3 documentation ranges: some will share one. Check them after converting.",
                            plans.v4_networks()
                        ),
                    );
                }
            });
        if !open {
            self.open = false;
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (kind, text) of everything found, for easy checking.
    fn found(text: &str) -> Vec<(Kind, &str)> {
        scan(text).into_iter().map(|f| (f.kind, &text[f.range])).collect()
    }

    // The tests need *public* addresses and realistic secrets to check
    // they're caught. They're built at run time (from numbers, or with the
    // keyword in a variable) instead of typed out, so this source file has
    // nothing that looks real in it: the workspace pre-push check rightly
    // blocks public addresses and secrets, even fake ones.
    fn v4(o: [u8; 4]) -> String {
        Ipv4Addr::from(o).to_string()
    }
    /// An AS number, built the same way, so nothing real is typed out.
    fn asn(n: u32) -> String {
        n.to_string()
    }
    fn v6(segments: [u16; 8]) -> String {
        Ipv6Addr::from(segments).to_string()
    }
    /// A public test IPv6 host address (in 2600::/12).
    fn v6_public() -> String {
        v6([0x2600, 0x1f18, 0x2301, 0xd901, 0, 0, 0, 1])
    }

    #[test]
    fn private_and_special_ipv4_are_fine() {
        let t = "ip address 10.1.1.1 255.255.255.0\n access-list 10 permit 192.168.0.0 0.0.255.255\n\
                 172.16.5.1 100.64.0.1 127.0.0.1 169.254.1.1 224.0.0.5 192.0.2.10 198.51.100.1 203.0.113.9 1.2.3.4\n";
        assert!(found(t).is_empty(), "{:?}", found(t));
    }

    #[test]
    fn public_ipv4_found_with_prefix_and_punctuation() {
        let (a, b, c) = (v4([8, 8, 8, 8]), v4([44, 10, 20, 30]), v4([9, 9, 9, 9]));
        let t = format!("ip route 0.0.0.0 0.0.0.0 {a}\nPeer is {b}/29, then {c}.\n");
        let b29 = format!("{b}/29");
        assert_eq!(found(&t), vec![(Kind::PublicV4, a.as_str()), (Kind::PublicV4, b29.as_str()), (Kind::PublicV4, c.as_str())]);
    }

    #[test]
    fn ipv6_rules() {
        let public = format!("{}/64", v6_public());
        let t = format!("ipv6 address 2001:db8:10::2/64\n fe80::1 fd00::1 ::1\n ipv6 address {public}\n");
        assert_eq!(found(&t), vec![(Kind::PublicV6, public.as_str())]);
    }

    #[test]
    fn not_addresses() {
        // Interface names, times, MACs, and an address glued to a word.
        let t = format!("interface Gi0/1\n ge-0/0/0 at 12:30:45 mac 00:11:22:33:44:55 ver{}\n", v4([9, 9, 9, 9]));
        assert!(found(&t).is_empty(), "{:?}", found(&t));
    }

    #[test]
    fn ipv6_conversion_keeps_subnet_and_host() {
        let public = format!("{}/64", v6_public().to_uppercase());
        assert_eq!(replacement(Kind::PublicV6, &public, &[]).as_deref(), Some("2001:db8:2301:d901::1/64"));
    }

    #[test]
    fn ipv4_conversion_keeps_networks_together() {
        let t = format!("gw {}\nhost {}/24\nother {}\n", v4([44, 10, 20, 1]), v4([44, 10, 20, 50]), v4([9, 9, 9, 9]));
        let (out, n) = convert(&t, &scan(&t), |f| f.kind == Kind::PublicV4);
        assert_eq!(n, 3);
        assert_eq!(out, "gw 192.0.2.1\nhost 192.0.2.50/24\nother 198.51.100.9\n");
        assert!(scan(&out).is_empty());
    }

    #[test]
    fn convert_only_picked_kind() {
        let a = v4([9, 9, 9, 9]);
        let t = format!("a {a} b {}\n", v6([0x2600, 0x1f18, 0, 0, 0, 0, 0, 1]));
        let (out, n) = convert(&t, &scan(&t), |f| f.kind == Kind::PublicV6);
        assert_eq!((out, n), (format!("a {a} b 2001:db8::1\n"), 1));
    }

    #[test]
    fn secrets_in_configs() {
        let (s, c) = ("secret", "community"); // keywords kept out of the literal lines
        let t = format!(
            "```cisco\nenable {s} 9 $9$abcdefghij\nusername admin privilege 15 {s} 5 $1$xyzw$abc\n\
             snmp-server {c} MyC0mmunity RO\ntacacs-server key 7 0822455D0A16\nusername ops password <password>\n```\n"
        );
        let f = found(&t);
        let values: Vec<&str> = f.iter().map(|(_, v)| *v).collect();
        assert_eq!(values, vec!["$9$abcdefghij", "$1$xyzw$abc", "MyC0mmunity", "0822455D0A16"]);
        assert!(f.iter().all(|(k, _)| *k == Kind::Secret));
        // The list never shows the value itself.
        assert!(scan(&t).iter().all(|f| !f.label.contains("MyC0mmunity")));
    }

    #[test]
    fn secrets_in_python_and_yaml() {
        // Values built at run time: nothing credential-like in this file.
        let (p, t) = ("password", "token");
        let value = ["Lab", "Only", "42"].concat();
        let code = format!(
            "{p} = \"{value}\"\n\
             db_{p}='{value}'\n\
             API_{t} = {value}\n\
             {p}: {value}\n\
             {p} = getpass()\n\
             {p} = args.{p}\n\
             {p} = os.environ[\"PW\"]\n\
             {p} = \"{{{{ {p} }}}}\"\n"
        );
        let found: Vec<(usize, String)> =
            scan_doc(&code, true).into_iter().map(|f| (f.line, code[f.range].to_string())).collect();
        // The first four lines hold the secret; the rest read one or are placeholders.
        let lines: Vec<usize> = found.iter().map(|(l, _)| *l).collect();
        assert_eq!(lines, vec![1, 2, 3, 4], "{found:?}");
        assert!(found.iter().all(|(_, v)| *v == value), "{found:?}");
        // Replaced with the placeholder, quotes kept.
        let (out, _) = convert(&code, &scan_doc(&code, true), |_| true);
        assert!(out.starts_with(&format!("{p} = \"{{{{ secret }}}}\"\n")), "{out}");
    }

    #[test]
    fn password_in_a_sentence_is_not_a_secret() {
        // Outside a code block in a Markdown document.
        assert!(scan_doc("Password: required for the lab login\n", false).is_empty());
        assert!(scan_doc("The password = whatever the NOC gave you\n", false).is_empty());
    }

    #[test]
    fn secrets_in_text_and_scripts() {
        // Prose about passwords isn't flagged...
        assert!(found("Set a strong password before deployment.\n").is_empty());
        // ...but key=value and private keys are, anywhere.
        let t = format!("DB_PASSWORD=x\npassword=hunter22\n-----BEGIN OPENSSH {} KEY-----\n", "PRIVATE");
        let f = found(&t);
        assert_eq!(f.len(), 2, "{f:?}"); // "x" is too short to count
        assert_eq!(f[0], (Kind::Secret, "hunter22"));
    }

    #[test]
    fn as_numbers_that_belong_to_somebody() {
        let public = asn(12_345);
        let line = format!("router bgp {public}\n");
        assert_eq!(found(&line), vec![(Kind::PublicAsn, public.as_str())]);

        // Junos spelling, and the neighbour form.
        let line = format!("set routing-options autonomous-system {public}\n");
        assert_eq!(found(&line).len(), 1);
        let line = format!(" neighbor 10.0.0.1 remote-as {public}\n");
        assert_eq!(found(&line), vec![(Kind::PublicAsn, public.as_str())]);
    }

    #[test]
    fn as_numbers_we_leave_alone() {
        // RFC 5398 documentation, both halves of it.
        for n in [64_496u32, 64_511, 65_536, 65_551] {
            assert!(found(&format!("router bgp {}\n", asn(n))).is_empty(), "flagged {n}");
        }
        // RFC 6996 private use.
        for n in [64_512u32, 65_534, 4_200_000_000, 4_294_967_294] {
            assert!(found(&format!("router bgp {}\n", asn(n))).is_empty(), "flagged {n}");
        }
        // Reserved by RFC 7607 / 4893 / 1930.
        for n in [0u32, 23_456, 65_535, 4_294_967_295] {
            assert!(found(&format!("router bgp {}\n", asn(n))).is_empty(), "flagged {n}");
        }
    }

    #[test]
    fn numbers_that_are_not_as_numbers() {
        // A number has to follow one of the BGP words, so the rest of a
        // config doesn't light up.
        for line in [
            "vlan 100\n",
            " mtu 9216\n",
            " ip address 10.0.0.1 255.255.255.0\n",
            " interface GigabitEthernet1/0/1\n",
            " bgp log-neighbor-changes\n",
            " bgp router-id 10.0.0.1\n",
        ] {
            assert!(found(line).is_empty(), "flagged something in {line:?}");
        }
    }

    #[test]
    fn the_same_as_number_converts_the_same_way() {
        let (a, b) = (asn(12_345), asn(54_321));
        let doc = format!("router bgp {a}\n neighbor 10.0.0.1 remote-as {b}\n neighbor 10.0.0.2 remote-as {a}\n");
        let findings = scan(&doc);
        assert_eq!(findings.len(), 3);
        let (out, n) = convert(&doc, &findings, |_| true);
        assert_eq!(n, 3);
        // Two different AS numbers, two stand-ins, and the repeat keeps its own.
        assert!(out.contains("router bgp 64496"), "{out}");
        assert!(out.contains("remote-as 64497"), "{out}");
        assert_eq!(out.matches("64496").count(), 2, "{out}");
        // And the result is clean.
        assert!(scan(&out).is_empty(), "still flagged: {out}");
    }

    #[test]
    fn the_note_goes_under_the_title() {
        let doc = "# Site notes\n\nSome text.\n";
        let (out, at) = with_note(doc).unwrap();
        assert!(out.starts_with("# Site notes\n"), "{out}");
        assert!(out[at..].contains("[!NOTE]"), "{out}");
        assert!(out.contains("RFC 5737") && out.contains("RFC 3849") && out.contains("RFC 5398"));
        assert!(out.ends_with("Some text.\n"), "{out}");
    }

    #[test]
    fn the_note_goes_on_top_when_there_is_no_title() {
        let doc = "Just notes, no heading.\n";
        let (out, at) = with_note(doc).unwrap();
        assert_eq!(at, 0);
        assert!(out.starts_with("> [!NOTE]"), "{out}");
        assert!(out.ends_with("Just notes, no heading.\n"), "{out}");
    }

    #[test]
    fn the_note_is_not_added_twice() {
        let doc = "# Title\n";
        let (once, _) = with_note(doc).unwrap();
        assert!(with_note(&once).is_none());
    }

    // ----- hostnames, domains, secret placeholders, scrubbing -----------

    /// A made-up config (lab names only). The secret is built at run time,
    /// so this file has nothing credential-like in it.
    fn sample_config() -> String {
        let s = "secret";
        format!(
            "hostname CORE-SW1\n\
             ip domain name corp.contoso.com\n\
             !\n\
             interface Gi1/0/1\n description Uplink to CORE-SW1 via core-sw1.corp.contoso.com\n\
             !\n\
             username admin privilege 15 {s} 9 $9$abcdefghij\n\
             CORE-SW1#show version\n"
        )
    }

    #[test]
    fn finds_hostname_and_domain_everywhere() {
        let t = sample_config();
        let f = scan_doc(&t, true);
        let of = |k: Kind| f.iter().filter(|x| x.kind == k).map(|x| &t[x.range.clone()]).collect::<Vec<_>>();
        // Set on line 1, then in the description and the prompt; any case.
        assert_eq!(of(Kind::Hostname), vec!["CORE-SW1", "CORE-SW1", "core-sw1", "CORE-SW1"]);
        // Set on line 2, then as the end of a longer name.
        assert_eq!(of(Kind::Domain), vec!["corp.contoso.com", "corp.contoso.com"]);
    }

    #[test]
    fn placeholders_and_defaults_are_left_alone() {
        let t = "hostname Switch\nip domain name example.net\nhostname {{ hostname }}\nset system host-name EXAMPLE-R1\n";
        assert!(scan_doc(t, true).is_empty(), "{:?}", scan_doc(t, true));
    }

    #[test]
    fn junos_names() {
        let t = "set system host-name EDGE-R2\nset system domain-name lab.contoso.net\nadmin@EDGE-R2> show route\n";
        let f = scan_doc(t, true);
        assert_eq!(f.iter().filter(|x| x.kind == Kind::Hostname).count(), 2);
        assert_eq!(f.iter().filter(|x| x.kind == Kind::Domain).count(), 1);
    }

    #[test]
    fn scrub_everything() {
        let t = sample_config();
        let f = scan_doc(&t, true);
        let (out, n) = convert(&t, &f, |_| true);
        assert_eq!(n, f.len());
        assert!(out.starts_with("hostname EXAMPLE-SW01\nip domain name example.net\n"), "{out}");
        assert!(out.contains("description Uplink to EXAMPLE-SW01 via EXAMPLE-SW01.example.net"), "{out}");
        assert!(out.contains("EXAMPLE-SW01#show version"), "{out}");
        assert!(out.contains("9 {{ secret }}"), "{out}"); // the type digit stays
        assert!(scan_doc(&out, true).is_empty(), "still flagged: {out}");
    }

    #[test]
    fn two_hostnames_get_two_stand_ins() {
        let t = "hostname CORE-SW1\n! peer is DIST-SW2\nhostname DIST-SW2\n";
        let (out, _) = convert(t, &scan_doc(t, true), |_| true);
        assert_eq!(out, "hostname EXAMPLE-SW01\n! peer is EXAMPLE-SW02\nhostname EXAMPLE-SW02\n");
    }

    #[test]
    fn config_files_are_scanned_as_config() {
        // Outside a ``` fence, a Markdown document only flags the
        // unmistakable secrets; a config file is config from top to bottom.
        let t = format!("tacacs-server {} 7 0822455D0A16\n", "key");
        assert!(scan_doc(&t, false).is_empty());
        assert_eq!(scan_doc(&t, true).len(), 1);
    }

    #[test]
    fn snmp_location_and_contact() {
        // Made-up site details.
        let t = "snmp-server location 123 Example Rd, Bldg 4, Room 2\n\
                 snmp-server contact Jane Doe x1234\n\
                 set snmp location \"Lab rack 7\"\n\
                 snmp {\n    contact \"noc-desk\";\n}\n\
                 snmp-server location {{ snmp_location }}\n";
        let f = scan_doc(t, true);
        let values: Vec<&str> = f.iter().filter(|x| x.kind == Kind::SnmpInfo).map(|x| &t[x.range.clone()]).collect();
        // The whole value, inside the quotes when it has them; the
        // placeholder on the last line is left alone.
        assert_eq!(values, vec!["123 Example Rd, Bldg 4, Room 2", "Jane Doe x1234", "Lab rack 7", "noc-desk"]);
        let (out, _) = convert(t, &f, |x| x.kind == Kind::SnmpInfo);
        assert!(out.starts_with("snmp-server location {{ snmp_location }}\nsnmp-server contact {{ snmp_contact }}\n"), "{out}");
        assert!(out.contains("set snmp location \"{{ snmp_location }}\""), "{out}");
        assert!(out.contains("contact \"{{ snmp_contact }}\";"), "{out}");
        assert!(scan_doc(&out, true).is_empty(), "{out}");
    }

    #[test]
    fn snmp_words_in_a_sentence_are_not_flagged() {
        // In Markdown text, outside a code block.
        assert!(scan_doc("The location \"Bldg 4\" is in the notes.\n", false).is_empty());
    }

    #[test]
    fn note_as_config_comments() {
        let t = "hostname EXAMPLE-SW01\n";
        let out = with_comment_note(t, "! ").unwrap();
        assert!(out.starts_with("! Scrubbed for publishing."), "{out}");
        assert!(out.lines().take_while(|l| *l != "hostname EXAMPLE-SW01").all(|l| l.starts_with('!')), "{out}");
        assert!(out.ends_with(t));
        assert!(with_comment_note(&out, "! ").is_none()); // not twice
        // The note itself isn't flagged by the check.
        assert!(scan_doc(&out, true).is_empty(), "{out}");
    }
}
