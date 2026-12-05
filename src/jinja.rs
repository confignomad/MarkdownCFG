//! Highlighter for ```jinja blocks (also `jinja2`, `j2`) and .j2 / .jinja
//! files: config templates, mostly Cisco config with Jinja tags in it.
//!
//! So each line is colored as Cisco first (commands, interfaces, addresses,
//! `!` comments), then the Jinja tags are colored on top:
//!
//!   {{ hostname }}            -> Variable
//!   {% for vlan in vlans %}   -> Keyword
//!   {# a note #}              -> Comment
//!
//! A tag or comment left open at the end of a line carries on into the
//! next one, so a {# ... #} note over several lines stays a comment.

use crate::highlight::{self, Kind, Lang};
use std::ops::Range;

/// The three kinds of Jinja tag: how each opens and closes, and its color.
const TAGS: [(&str, &str, Kind); 3] =
    [("{{", "}}", Kind::Variable), ("{%", "%}", Kind::Keyword), ("{#", "#}", Kind::Comment)];

/// Color a whole Jinja block. Glued back together, the pieces are exactly
/// the original text.
pub fn highlight(code: &str) -> Vec<(String, Kind)> {
    let mut out = Vec::new();
    // A tag still open from an earlier line: (how it closes, its color).
    let mut open: Option<(&str, Kind)> = None;
    for line in code.split_inclusive('\n') {
        let tags = tags_in(line, &mut open);
        let cisco = highlight::highlight(line, Lang::Cisco);
        overlay(line, cisco, &tags, &mut out);
    }
    out
}

/// Where the Jinja tags are on one line (byte ranges) and their colors.
/// `open` carries a tag that hasn't closed yet from line to line.
fn tags_in(line: &str, open: &mut Option<(&'static str, Kind)>) -> Vec<(Range<usize>, Kind)> {
    // The line's own text, without its line break: a tag never covers that.
    let end = line.trim_end_matches(['\n', '\r']).len();
    let mut tags = Vec::new();
    let mut at = 0;
    loop {
        // Inside a tag: find where it closes (or it runs to the line's end).
        if let Some((close, kind)) = *open {
            match line[at..end].find(close) {
                Some(i) => {
                    let stop = at + i + close.len();
                    tags.push((at..stop, kind));
                    at = stop;
                    *open = None;
                }
                None => {
                    if at < end {
                        tags.push((at..end, kind));
                    }
                    return tags; // still open on the next line
                }
            }
        }
        // Outside: the next tag to open, whichever comes first.
        let next = TAGS
            .iter()
            .filter_map(|(start, close, kind)| line[at..end].find(start).map(|i| (at + i, *close, *kind)))
            .min_by_key(|(i, _, _)| *i);
        match next {
            Some((i, close, kind)) => {
                at = i;
                *open = Some((close, kind));
                // Step past the opening so its own "{" isn't read as a close.
                let opener = 2;
                let inner = at + opener;
                match line[inner..end].find(close) {
                    Some(j) => {
                        let stop = inner + j + close.len();
                        tags.push((at..stop, kind));
                        at = stop;
                        *open = None;
                    }
                    None => {
                        tags.push((at..end, kind));
                        return tags;
                    }
                }
            }
            None => return tags,
        }
    }
}

/// Put one line out: each Jinja tag whole, in its color, and the Cisco
/// coloring for the text between the tags.
fn overlay(line: &str, cisco: Vec<(String, Kind)>, tags: &[(Range<usize>, Kind)], out: &mut Vec<(String, Kind)>) {
    // Where each Cisco piece sits in the line.
    let mut pieces = Vec::with_capacity(cisco.len());
    let mut pos = 0;
    for (text, kind) in cisco {
        pieces.push((pos..pos + text.len(), kind));
        pos += text.len();
    }
    // The Cisco pieces (or parts of them) between `from` and `to`.
    let gap = |out: &mut Vec<(String, Kind)>, from: usize, to: usize| {
        for (r, kind) in &pieces {
            let (a, b) = (r.start.max(from), r.end.min(to));
            if a < b {
                out.push((line[a..b].to_string(), *kind));
            }
        }
    };
    let mut at = 0;
    for (r, kind) in tags {
        gap(out, at, r.start);
        out.push((line[r.clone()].to_string(), *kind));
        at = r.end;
    }
    gap(out, at, line.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(code: &str, piece: &str) -> Kind {
        highlight(code)
            .into_iter()
            .find(|(t, _)| t == piece)
            .map(|(_, k)| k)
            .unwrap_or_else(|| panic!("{piece:?} not found in {:?}", highlight(code)))
    }

    /// A made-up access-switch template.
    const TEMPLATE: &str = "hostname {{ hostname }}\n\
                            !\n\
                            {% for vlan in vlans %}\n\
                            vlan {{ vlan.id }}\n \
                            name {{ vlan.name }}\n\
                            {% endfor %}\n\
                            interface GigabitEthernet1/0/1\n \
                            ip address 10.1.1.2 255.255.255.0\n \
                            no shutdown\n\
                            {# uplinks come from the site sheet #}\n";

    #[test]
    fn nothing_lost() {
        let joined: String = highlight(TEMPLATE).into_iter().map(|(t, _)| t).collect();
        assert_eq!(joined, TEMPLATE);
    }

    #[test]
    fn tags_colored_over_cisco() {
        assert_eq!(kind_of(TEMPLATE, "hostname"), Kind::Command); // Cisco still colors the line
        assert_eq!(kind_of(TEMPLATE, "{{ hostname }}"), Kind::Variable);
        assert_eq!(kind_of(TEMPLATE, "{% for vlan in vlans %}"), Kind::Keyword);
        assert_eq!(kind_of(TEMPLATE, "{{ vlan.id }}"), Kind::Variable);
        assert_eq!(kind_of(TEMPLATE, "{% endfor %}"), Kind::Keyword);
        assert_eq!(kind_of(TEMPLATE, "GigabitEthernet1/0/1"), Kind::Interface);
        assert_eq!(kind_of(TEMPLATE, "10.1.1.2"), Kind::Address);
        assert_eq!(kind_of(TEMPLATE, "shutdown"), Kind::Permit); // "no shutdown"
        assert_eq!(kind_of(TEMPLATE, "{# uplinks come from the site sheet #}"), Kind::Comment);
    }

    #[test]
    fn comment_over_several_lines() {
        let code = "{# first line\nsecond line #}\nhostname SW1\n";
        assert_eq!(kind_of(code, "{# first line"), Kind::Comment);
        assert_eq!(kind_of(code, "second line #}"), Kind::Comment);
        assert_eq!(kind_of(code, "hostname"), Kind::Command); // back to Cisco after it
    }

    #[test]
    fn whitespace_control_and_two_tags_on_a_line() {
        let code = "{%- if mgmt -%} ip address {{ mgmt.ip }} {{ mgmt.mask }}{%- endif %}\n";
        assert_eq!(kind_of(code, "{%- if mgmt -%}"), Kind::Keyword);
        assert_eq!(kind_of(code, "{{ mgmt.ip }}"), Kind::Variable);
        assert_eq!(kind_of(code, "{{ mgmt.mask }}"), Kind::Variable);
        assert_eq!(kind_of(code, "{%- endif %}"), Kind::Keyword);
    }

    #[test]
    fn tag_inside_a_cisco_comment() {
        let code = "! site {{ site_id }} uplinks\n";
        assert_eq!(kind_of(code, "{{ site_id }}"), Kind::Variable);
        assert_eq!(kind_of(code, "! site "), Kind::Comment);
    }
}
