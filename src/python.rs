//! Highlighter for ```python blocks (also `py`, `python3`) and .py files:
//! the scripts a network engineer keeps next to their notes (Netmiko,
//! NAPALM, small parsers).
//!
//! Same colors as the other blocks, so theme.toml needs nothing new:
//!
//!   def, if, for, import ...      -> Keyword
//!   my_func (after def / class),
//!   print, len, range ...         -> Command
//!   "text", '''docstring''', f"x" -> Str
//!   # note                        -> Comment
//!   42, 0x1F, 3.14                -> Number
//!   @decorator                    -> Flag
//!   self, cls                     -> Variable
//!
//! Unlike the config highlighters this reads the whole block at once, not
//! line by line, so a """docstring""" over several lines stays a string.

use crate::highlight::Kind;

/// Python's keywords.
const KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in",
    "is", "lambda", "match", "case", "nonlocal", "not", "or", "pass", "raise", "return", "try",
    "while", "with", "yield",
];

/// Built-in functions and exceptions you see most in network scripts.
const BUILTINS: &[&str] = &[
    "print", "len", "range", "open", "str", "int", "float", "bool", "list", "dict", "set", "tuple",
    "type", "isinstance", "enumerate", "zip", "map", "filter", "sorted", "sum", "min", "max", "abs",
    "input", "super", "object", "any", "all", "round", "repr", "format", "getattr", "setattr",
    "hasattr", "Exception", "ValueError", "TypeError", "KeyError", "IndexError", "OSError",
    "TimeoutError", "ConnectionError", "RuntimeError", "FileNotFoundError",
];

/// Color a whole Python block. Glued back together, the pieces are exactly
/// the original text.
pub fn highlight(code: &str) -> Vec<(String, Kind)> {
    let chars: Vec<char> = code.chars().collect();
    let mut out: Vec<(String, Kind)> = Vec::new();
    let mut i = 0;
    let mut line_start = true; // only whitespace so far on this line
    let mut after_def = false; // the last word was `def` or `class`

    let push = |out: &mut Vec<(String, Kind)>, from: usize, to: usize, kind: Kind| {
        if from < to {
            out.push((chars[from..to].iter().collect(), kind));
        }
    };

    while i < chars.len() {
        let c = chars[i];
        let start = i;

        // Whitespace (a newline starts a new line).
        if c.is_whitespace() {
            while i < chars.len() && chars[i].is_whitespace() {
                if chars[i] == '\n' {
                    line_start = true;
                }
                i += 1;
            }
            push(&mut out, start, i, Kind::Text);
            continue;
        }

        // A comment runs to the end of the line.
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            push(&mut out, start, i, Kind::Comment);
            line_start = false;
            continue;
        }

        // A string, maybe with a prefix such as f"..." r'...' b"..." rb"...".
        if let Some(quote_at) = string_start(&chars, i) {
            i = string_end(&chars, quote_at);
            push(&mut out, start, i, Kind::Str);
            line_start = false;
            after_def = false;
            continue;
        }

        // A number: 42, 3.14, .5, 0x1F, 1_000, 1e-3.
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
            while i < chars.len() {
                let d = chars[i];
                let exponent_sign = (d == '-' || d == '+') && matches!(chars[i - 1], 'e' | 'E');
                if d.is_ascii_alphanumeric() || d == '_' || d == '.' || exponent_sign {
                    i += 1;
                } else {
                    break;
                }
            }
            push(&mut out, start, i, Kind::Number);
            line_start = false;
            continue;
        }

        // @decorator at the start of a line.
        if c == '@' && line_start {
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                i += 1;
            }
            push(&mut out, start, i, Kind::Flag);
            line_start = false;
            continue;
        }

        // A name: keyword, function name, built-in, self, or plain text.
        if c.is_alphabetic() || c == '_' {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let kind = if after_def {
                Kind::Command // the name being defined: def check_bgp / class Device
            } else if KEYWORDS.contains(&word.as_str()) {
                Kind::Keyword
            } else if BUILTINS.contains(&word.as_str()) {
                Kind::Command
            } else if word == "self" || word == "cls" {
                Kind::Variable
            } else {
                Kind::Text
            };
            after_def = word == "def" || word == "class";
            out.push((word, kind));
            line_start = false;
            continue;
        }

        // Anything else (brackets, operators, dots): plain text.
        i += 1;
        push(&mut out, start, i, Kind::Text);
        line_start = false;
    }
    out
}

/// If a string starts at chars[i] (after an optional prefix of up to two
/// letters from r, b, f, u), where its opening quote is.
fn string_start(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    while j < chars.len() && j - i < 2 && matches!(chars[j].to_ascii_lowercase(), 'r' | 'b' | 'f' | 'u') {
        j += 1;
    }
    // A prefix must be followed by the quote straight away (else it's a name).
    let quote = *chars.get(j)?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    // ...and must not be the end of a longer name, like `buf"` (not Python).
    if j > i && i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_') {
        return None;
    }
    Some(j)
}

/// Where the string opened at chars[q] ends (just past its closing quote).
/// A triple-quoted string can span lines; a plain one ends at the line's end
/// if it's never closed.
fn string_end(chars: &[char], q: usize) -> usize {
    let quote = chars[q];
    let triple = chars.get(q + 1) == Some(&quote) && chars.get(q + 2) == Some(&quote);
    let mut i = if triple { q + 3 } else { q + 1 };
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2, // an escaped character, e.g. \" or \n
            '\n' if !triple => return i, // unclosed: stop at the end of the line
            c if c == quote => {
                if !triple {
                    return i + 1;
                }
                if chars.get(i + 1) == Some(&quote) && chars.get(i + 2) == Some(&quote) {
                    return i + 3;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    chars.len() // never closed: the rest of the block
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

    #[test]
    fn nothing_lost() {
        let code = "@retry(3)\ndef show(dev, cmd=\"show ver\"):  # run it\n    \"\"\"Doc\n    more\"\"\"\n    return dev.send(cmd) * 2.5\n";
        let joined: String = highlight(code).into_iter().map(|(t, _)| t).collect();
        assert_eq!(joined, code);
    }

    #[test]
    fn netmiko_script() {
        let code = "from netmiko import ConnectHandler\n\
                    \n\
                    def get_version(host):\n    \
                    # one switch at a time\n    \
                    conn = ConnectHandler(host=host, device_type=\"cisco_ios\")\n    \
                    output = conn.send_command(f\"show version\")\n    \
                    print(len(output), 0x1F)\n    \
                    return output\n";
        assert_eq!(kind_of(code, "from"), Kind::Keyword);
        assert_eq!(kind_of(code, "import"), Kind::Keyword);
        assert_eq!(kind_of(code, "def"), Kind::Keyword);
        assert_eq!(kind_of(code, "get_version"), Kind::Command); // the function being defined
        assert_eq!(kind_of(code, "# one switch at a time"), Kind::Comment);
        assert_eq!(kind_of(code, "\"cisco_ios\""), Kind::Str);
        assert_eq!(kind_of(code, "f\"show version\""), Kind::Str); // f-string, prefix included
        assert_eq!(kind_of(code, "print"), Kind::Command);
        assert_eq!(kind_of(code, "0x1F"), Kind::Number);
        assert_eq!(kind_of(code, "return"), Kind::Keyword);
        assert_eq!(kind_of(code, "conn"), Kind::Text);
    }

    #[test]
    fn docstring_over_several_lines_stays_a_string() {
        let code = "def f():\n    \"\"\"First line\n    # not a comment\n    last\"\"\"\n    pass\n";
        assert_eq!(kind_of(code, "\"\"\"First line\n    # not a comment\n    last\"\"\""), Kind::Str);
        assert_eq!(kind_of(code, "pass"), Kind::Keyword);
    }

    #[test]
    fn strings_escapes_and_hashes() {
        let code = "s = 'it\\'s # fine'  # real comment\n";
        assert_eq!(kind_of(code, "'it\\'s # fine'"), Kind::Str);
        assert_eq!(kind_of(code, "# real comment"), Kind::Comment);
    }

    #[test]
    fn decorators_self_and_numbers() {
        let code = "class Device:\n    @property\n    def name(self):\n        return self.x + 1_000 + 2.5e-3\n";
        assert_eq!(kind_of(code, "Device"), Kind::Command);
        assert_eq!(kind_of(code, "@property"), Kind::Flag);
        assert_eq!(kind_of(code, "name"), Kind::Command);
        assert_eq!(kind_of(code, "self"), Kind::Variable);
        assert_eq!(kind_of(code, "1_000"), Kind::Number);
        assert_eq!(kind_of(code, "2.5e-3"), Kind::Number);
    }

    #[test]
    fn a_name_ending_in_a_prefix_letter_is_not_a_string() {
        // `bar` ends in r, `ref` starts with r: neither starts a string.
        let code = "bar = ref\n";
        assert_eq!(kind_of(code, "bar"), Kind::Text);
        assert_eq!(kind_of(code, "ref"), Kind::Text);
    }
}
