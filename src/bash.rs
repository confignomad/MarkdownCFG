//! Highlighter for ```bash / ```sh / ```shell blocks.
//!
//! Unlike Cisco configs, shell lines have strings with spaces in them
//! ("link down on eth0"), so this reads the line character by character
//! instead of word by word. Still one line at a time, no big library.

use crate::highlight::{is_address, Kind};

/// Shell keywords: the structure words of a script.
const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "while", "until", "case",
    "esac", "function", "return", "export", "local", "readonly", "declare", "select", "break",
    "continue", "exit", "source", "time",
];

/// After these, the next word is a command again: `if ping ...`, `do echo ...`
const STARTS_COMMAND: &[&str] = &[
    "if", "then", "else", "elif", "do", "while", "until", "time", "!", "sudo", "exec",
];

/// Color one line of a shell script, adding (text, kind) pieces to `out`.
pub fn line(line: &str, out: &mut Vec<(String, Kind)>) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut command_next = true; // is the next word in "command position"?

    // Helper to push a run of characters with a kind.
    let push = |out: &mut Vec<(String, Kind)>, from: usize, to: usize, kind: Kind| {
        if from < to {
            out.push((chars[from..to].iter().collect(), kind));
        }
    };

    while i < chars.len() {
        let c = chars[i];

        // Whitespace
        if c.is_whitespace() {
            let start = i;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            push(out, start, i, Kind::Text);
            continue;
        }

        // Comment: # at the start of a word runs to the end of the line
        if c == '#' {
            push(out, i, chars.len(), Kind::Comment);
            return;
        }

        // 'single quotes': everything inside is literal
        if c == '\'' {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                i += 1;
            }
            i = (i + 1).min(chars.len());
            push(out, start, i, Kind::Str);
            command_next = false;
            continue;
        }

        // "double quotes": a string, but $VARIABLES inside still stand out
        if c == '"' {
            let mut run = i;
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' {
                    i += 2; // skip escaped character, e.g. \"
                    continue;
                }
                if chars[i] == '$' {
                    let end = variable_end(&chars, i);
                    if end > i + 1 {
                        push(out, run, i, Kind::Str);
                        push(out, i, end, Kind::Variable);
                        i = end;
                        run = i;
                        continue;
                    }
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            push(out, run, i, Kind::Str);
            command_next = false;
            continue;
        }

        // $VARIABLE, ${VAR}, $1, $?, and the "$(" of a command substitution
        if c == '$' {
            let end = variable_end(&chars, i);
            if end > i + 1 {
                push(out, i, end, Kind::Variable);
                i = end;
                command_next = false;
                continue;
            }
            if chars.get(i + 1) == Some(&'(') {
                push(out, i, i + 2, Kind::Variable);
                i += 2;
                command_next = true; // $(command ...)
                continue;
            }
        }

        // Operators: | || & && ; ( ) < > - after most of these a new command starts
        if "|&;()<>".contains(c) {
            let start = i;
            while i < chars.len() && "|&;()<>".contains(chars[i]) {
                i += 1;
            }
            push(out, start, i, Kind::Text);
            let op: String = chars[start..i].iter().collect();
            command_next = !op.starts_with('<') && !op.starts_with('>') && op != ")";
            continue;
        }

        // A plain word: read until whitespace, a quote or an operator
        let start = i;
        while i < chars.len()
            && !chars[i].is_whitespace()
            && !"|&;()<>\"'".contains(chars[i])
            && !(chars[i] == '$' && i > start)
        {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();

        // NAME=value at the start of a command is a variable assignment
        if command_next
            && let Some(eq) = word.find('=')
            && eq > 0
            && word[..eq].chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            out.push((word[..eq].to_string(), Kind::Variable));
            out.push((word[eq..].to_string(), Kind::Text));
            continue; // still command position: `VAR=1 cmd` is allowed
        }

        let kind = if KEYWORDS.contains(&word.as_str()) {
            Kind::Keyword
        } else if command_next {
            Kind::Command
        } else if word.starts_with('-') && word.len() > 1 && !word[1..].starts_with(|ch: char| ch.is_ascii_digit()) {
            Kind::Flag // -r, --dry-run (but not -1)
        } else if is_address(&word) {
            Kind::Address
        } else if word.chars().all(|ch| ch.is_ascii_digit()) {
            Kind::Number
        } else {
            Kind::Text
        };
        out.push((word.clone(), kind));
        command_next = STARTS_COMMAND.contains(&word.as_str());
    }
}

/// If a variable starts at chars[i] ('$'), return where it ends.
/// Returns i + 1 (nothing) when '$' isn't followed by a variable name.
fn variable_end(chars: &[char], i: usize) -> usize {
    let mut j = i + 1;
    match chars.get(j) {
        Some('{') => {
            while j < chars.len() && chars[j] != '}' {
                j += 1;
            }
            (j + 1).min(chars.len())
        }
        // Special one-character variables: $? $# $@ $* $$ $! $0-$9
        Some(c) if "?#@*$!0123456789".contains(*c) => j + 1,
        Some(c) if c.is_ascii_alphabetic() || *c == '_' => {
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            j
        }
        _ => i + 1,
    }
}

#[cfg(test)]
mod tests {
    use crate::highlight::{highlight, Kind, Lang};

    fn kind_of(code: &str, word: &str) -> Kind {
        highlight(code, Lang::Bash)
            .into_iter()
            .find(|(t, _)| t == word)
            .map(|(_, k)| k)
            .unwrap_or_else(|| panic!("{word:?} not found in {:?}", highlight(code, Lang::Bash)))
    }

    #[test]
    fn nothing_lost() {
        let code = "#!/bin/bash\nfor h in $HOSTS; do ssh -o 'Batch yes' \"$h\" uptime; done # loop\n";
        let joined: String = highlight(code, Lang::Bash).into_iter().map(|(t, _)| t).collect();
        assert_eq!(joined, code);
    }

    #[test]
    fn basics() {
        let code = "if ping -c 1 10.0.0.1 > /dev/null; then\n  echo \"up on $IFACE\"\nfi\n";
        assert_eq!(kind_of(code, "if"), Kind::Keyword);
        assert_eq!(kind_of(code, "ping"), Kind::Command);
        assert_eq!(kind_of(code, "-c"), Kind::Flag);
        assert_eq!(kind_of(code, "1"), Kind::Number);
        assert_eq!(kind_of(code, "10.0.0.1"), Kind::Address);
        assert_eq!(kind_of(code, "echo"), Kind::Command);
        assert_eq!(kind_of(code, "\"up on "), Kind::Str);
        assert_eq!(kind_of(code, "$IFACE"), Kind::Variable);
        assert_eq!(kind_of(code, "fi"), Kind::Keyword);
    }

    #[test]
    fn comments_pipes_and_assignments() {
        let code = "# backup\nBACKUP_DIR=/srv/cfg ip -br addr | grep UP\n";
        assert_eq!(kind_of(code, "# backup\n"), Kind::Comment);
        assert_eq!(kind_of(code, "BACKUP_DIR"), Kind::Variable);
        assert_eq!(kind_of(code, "ip"), Kind::Command);
        assert_eq!(kind_of(code, "-br"), Kind::Flag);
        assert_eq!(kind_of(code, "grep"), Kind::Command); // after |
    }

    #[test]
    fn variables_and_substitution() {
        let code = "echo ${HOST}:$1 $(date +%F) '$NOT_A_VAR'\n";
        assert_eq!(kind_of(code, "${HOST}"), Kind::Variable);
        assert_eq!(kind_of(code, "$1"), Kind::Variable);
        assert_eq!(kind_of(code, "$("), Kind::Variable);
        assert_eq!(kind_of(code, "date"), Kind::Command);
        assert_eq!(kind_of(code, "'$NOT_A_VAR'"), Kind::Str);
    }
}

#[cfg(test)]
mod speed {
    #[test]
    #[ignore] // run with: cargo test --release -- --ignored --nocapture
    fn time_600_lines() {
        let code = "for i in 1 2 3; do\n  ip link set \"eth$i\" up  # bring up\ndone\n".repeat(200);
        let t = std::time::Instant::now();
        let n = crate::highlight::highlight(&code, crate::highlight::Lang::Bash).len();
        println!("ours: 600 lines in {:.2} ms ({n} tokens)", t.elapsed().as_secs_f64() * 1000.0);
    }
}
