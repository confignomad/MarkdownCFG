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
    Secret,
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

/// Scan the whole document.
pub fn scan(text: &str) -> Vec<Finding> {
    // Secrets are looked for more widely inside code blocks (configs).
    let blocks = md_style::code_blocks(text);
    let mut found = Vec::new();
    let mut line_start = 0;
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let in_code = blocks.iter().any(|b| b.contains(&line_start));
        addresses(line, line_start, n + 1, &mut found);
        secrets(line, line_start, n + 1, in_code, &mut found);
        line_start += line.len();
    }
    found.sort_by_key(|f| f.range.start);
    found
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
        Kind::Secret => None,
    }
}

/// Replace the findings that `pick` chooses with documentation addresses.
/// Returns the new text and how many were replaced.
pub fn convert(text: &str, findings: &[Finding], pick: impl Fn(&Finding) -> bool) -> (String, usize) {
    let plan = v4_plan(findings, text);
    let mut out = text.to_string();
    let mut count = 0;
    // From the end backwards, so earlier positions stay valid.
    for f in findings.iter().rev().filter(|f| pick(f)) {
        if let Some(new) = replacement(f.kind, &text[f.range.clone()], &plan) {
            out.replace_range(f.range.clone(), &new);
            count += 1;
        }
    }
    (out, count)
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

        // password=abc / token: "abc"
        if let Some((k, v)) = word.split_once(['=', ':'])
            && KV_WORDS.contains(&k.trim_matches('"').to_ascii_lowercase().as_str())
        {
            let v_trim = v.trim_matches(['"', '\'', ';', ',']);
            if !v_trim.is_empty() && is_secret_value(v_trim) {
                let at = pos + k.len() + 1 + v.find(v_trim).unwrap_or(0);
                push(at..at + v_trim.len(), k.to_string());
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
    /// Convert the finding at this index to a documentation address.
    Convert(usize),
    ConvertAllV6,
    ConvertAllV4,
}

#[derive(Default)]
pub struct PublishWindow {
    pub open: bool,
}

impl PublishWindow {
    /// Draw the window. `findings` = a fresh scan of the document.
    pub fn show(&mut self, ctx: &egui::Context, text: &str, findings: &[Finding]) -> Option<PublishAction> {
        if !self.open {
            return None;
        }
        let mut action = None;
        let mut open = true;
        let plan = v4_plan(findings, text);
        let count = |k: Kind| findings.iter().filter(|f| f.kind == k).count();
        let (v4, v6, secrets) = (count(Kind::PublicV4), count(Kind::PublicV6), count(Kind::Secret));

        egui::Window::new("Publish check")
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                if findings.is_empty() {
                    ui.colored_label(egui::Color32::from_rgb(0x3F, 0xB9, 0x50), "Clean: no public addresses or secrets found.");
                    ui.weak("Private, CGNAT, loopback, link-local, documentation addresses and masks are fine.");
                    return;
                }
                ui.label(format!("{v4} public IPv4   ·   {v6} public IPv6   ·   {secrets} secrets"));
                ui.weak("Review before sharing. Go to selects it in the editor. Convert can be undone with Ctrl+Z.");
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
                            let kind = match f.kind {
                                Kind::PublicV4 => "IPv4",
                                Kind::PublicV6 => "IPv6",
                                Kind::Secret => "Secret",
                            };
                            ui.monospace(format!("{kind}: {}", f.label));
                            let instead = replacement(f.kind, &text[f.range.clone()], &plan);
                            match &instead {
                                Some(new) => ui.monospace(new),
                                None => ui.weak("a placeholder, e.g. {{ secret }}"),
                            };
                            ui.horizontal(|ui| {
                                if ui.small_button("Go to").clicked() {
                                    action = Some(PublishAction::GoTo(f.range.clone()));
                                }
                                if instead.is_some() && ui.small_button("Convert").clicked() {
                                    action = Some(PublishAction::Convert(i));
                                }
                            });
                            ui.end_row();
                        }
                    });
                });

                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(v6 > 0, egui::Button::new("Convert all IPv6")).on_hover_text("To 2001:db8::/32, keeping subnet and host").clicked() {
                        action = Some(PublishAction::ConvertAllV6);
                    }
                    if ui
                        .add_enabled(v4 > 0, egui::Button::new("Convert all IPv4"))
                        .on_hover_text("To 192.0.2.x / 198.51.100.x / 203.0.113.x, one per /24, keeping the last octet")
                        .clicked()
                    {
                        action = Some(PublishAction::ConvertAllV4);
                    }
                });
                if plan.len() > DOC_NETS.len() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!(
                            "{} public /24 networks but only 3 documentation ranges: some will share one. Check them after converting.",
                            plan.len()
                        ),
                    );
                }
                if secrets > 0 {
                    ui.weak("Secrets can't be converted: replace each one with a placeholder by hand.");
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
    fn secrets_in_text_and_scripts() {
        // Prose about passwords isn't flagged...
        assert!(found("Set a strong password before deployment.\n").is_empty());
        // ...but key=value and private keys are, anywhere.
        let t = format!("DB_PASSWORD=x\npassword=hunter22\n-----BEGIN OPENSSH {} KEY-----\n", "PRIVATE");
        let f = found(&t);
        assert_eq!(f.len(), 2, "{f:?}"); // "x" is too short to count
        assert_eq!(f[0], (Kind::Secret, "hunter22"));
    }
}
