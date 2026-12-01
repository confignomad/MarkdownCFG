//! Highlighter for ```show (or ```output) blocks: command output pasted
//! from a device, e.g. `show ip interface brief` or `show interfaces status`.
//!
//! - A prompt line (`CORE-SW1#show ip int brief`, `admin@edge> show route`)
//!   gets the prompt and the command colored.
//! - In the output, interfaces and addresses get their usual colors, and
//!   status words stand out: up / connected / established in the permit
//!   color, down / notconnect / err-disabled in the deny color.

use crate::highlight::{is_address, is_interface, Kind};

/// Status words meaning "working".
const UP_WORDS: &[&str] = &["up", "connected", "established", "full", "forwarding", "fwd", "enabled", "running"];

/// Status words meaning "not working".
const DOWN_WORDS: &[&str] = &[
    "down", "notconnect", "notconnected", "err-disabled", "disabled", "administratively", "idle",
    "blocking", "blk", "inactive", "failed", "deleted",
];

/// Color one line of command output, adding (text, kind) pieces to `out`.
pub fn line(line: &str, out: &mut Vec<(String, Kind)>) {
    if let Some(end) = prompt_end(line) {
        out.push((line[..end].to_string(), Kind::Keyword)); // CORE-SW1#
        out.push((line[end..].to_string(), Kind::Command)); // show ip int brief
        return;
    }
    // Cut the line into runs of word / whitespace, like the cisco highlighter.
    let mut piece = String::new();
    let mut in_space = false;
    for ch in line.chars() {
        let is_space = ch.is_whitespace();
        if !piece.is_empty() && is_space != in_space {
            push(&mut piece, in_space, out);
        }
        in_space = is_space;
        piece.push(ch);
    }
    if !piece.is_empty() {
        push(&mut piece, in_space, out);
    }
}

/// Hand one finished run to `out` with its color.
fn push(piece: &mut String, is_space: bool, out: &mut Vec<(String, Kind)>) {
    let text = std::mem::take(piece);
    let kind = if is_space { Kind::Text } else { classify(&text) };
    out.push((text, kind));
}

/// What one word of output is.
fn classify(word: &str) -> Kind {
    let lower = word.to_ascii_lowercase();
    let lower = lower.trim_end_matches([',', ';', ':']);
    // "FULL/DR", "up/up", "down/down": the part before the slash decides.
    let status = lower.split('/').next().unwrap_or(lower);

    if is_address(lower) {
        Kind::Address
    } else if is_interface(lower) {
        Kind::Interface
    } else if UP_WORDS.contains(&status) {
        Kind::Permit
    } else if DOWN_WORDS.contains(&status) {
        Kind::Deny
    } else if lower.chars().all(|c| c.is_ascii_digit()) && !lower.is_empty() {
        Kind::Number
    } else {
        Kind::Text
    }
}

/// Where the prompt ends on a prompt line, e.g. 9 for "CORE-SW1#show ...".
/// A prompt is a hostname (letters, digits and . _ - @ ( ) : /) at the very
/// start of the line, followed by # (Cisco) or > (Cisco user mode, Junos).
fn prompt_end(line: &str) -> Option<usize> {
    let first = line.chars().next()?;
    if !first.is_ascii_alphanumeric() {
        return None; // output lines that start with spaces aren't prompts
    }
    for (i, c) in line.char_indices() {
        match c {
            '#' | '>' => return Some(i + 1),
            c if c.is_ascii_alphanumeric() || "._-@():/".contains(c) => {}
            _ => return None, // a space (or anything else) before # or >
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use crate::highlight::{highlight, Kind, Lang};

    fn kind_of(code: &str, word: &str) -> Kind {
        highlight(code, Lang::Show)
            .into_iter()
            .find(|(t, _)| t == word)
            .map(|(_, k)| k)
            .unwrap_or_else(|| panic!("{word:?} not found in {:?}", highlight(code, Lang::Show)))
    }

    #[test]
    fn nothing_lost() {
        let code = "SW1#show ip int brief\nGi1/0/1   10.1.1.1   YES manual up   up\n";
        let joined: String = highlight(code, Lang::Show).into_iter().map(|(t, _)| t).collect();
        assert_eq!(joined, code);
    }

    #[test]
    fn prompt_and_status() {
        let code = "CORE-SW1#show ip interface brief\n\
                    Interface              IP-Address      OK? Method Status                Protocol\n\
                    GigabitEthernet1/0/1   10.1.1.2        YES manual up                    up\n\
                    GigabitEthernet1/0/2   unassigned      YES unset  administratively down down\n\
                    Vlan100                192.168.100.1   YES NVRAM  down                  down\n";
        assert_eq!(kind_of(code, "CORE-SW1#"), Kind::Keyword);
        assert_eq!(kind_of(code, "show ip interface brief\n"), Kind::Command);
        assert_eq!(kind_of(code, "GigabitEthernet1/0/1"), Kind::Interface);
        assert_eq!(kind_of(code, "10.1.1.2"), Kind::Address);
        assert_eq!(kind_of(code, "up"), Kind::Permit);
        assert_eq!(kind_of(code, "administratively"), Kind::Deny);
        assert_eq!(kind_of(code, "down"), Kind::Deny);
        assert_eq!(kind_of(code, "Interface"), Kind::Text); // header, not a command
    }

    #[test]
    fn neighbors_and_junos_prompt() {
        let code = "admin@edge> show ospf neighbor\n10.0.0.2  FULL/DR  00:00:35  10.0.0.2  Gi0/0\nNeighbor 172.16.0.1 Idle\n";
        assert_eq!(kind_of(code, "admin@edge>"), Kind::Keyword);
        assert_eq!(kind_of(code, "FULL/DR"), Kind::Permit);
        assert_eq!(kind_of(code, "Idle"), Kind::Deny);
        assert_eq!(kind_of(code, "Gi0/0"), Kind::Interface);
        assert_eq!(kind_of(code, "00:00:35"), Kind::Text); // a timer, not an address
    }
}
