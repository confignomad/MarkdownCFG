//! The formatting toolbar's actions: bold, italic, headings, fences ...
//!
//! Every function here works on plain text and returns a new version of
//! the text plus where the selection should end up. Nothing here knows
//! about egui, which makes it easy to test (see the tests at the bottom).
//!
//! Positions are *byte* offsets into the text, and `Range<usize>` is a
//! start..end pair, like Python's slice text[start:end].

use std::ops::Range;

/// The result of an action: the new text and the new selection.
pub struct Edit {
    pub text: String,
    pub selection: Range<usize>,
}

/// Wrap the selection in markers, e.g. `**bold**` or `*italic*`.
///
/// - Nothing selected: insert `prefix + placeholder + suffix` and select
///   the placeholder, so you can just type over it.
/// - Already wrapped: remove the markers (so the button toggles).
pub fn wrap(text: &str, sel: Range<usize>, prefix: &str, suffix: &str, placeholder: &str) -> Edit {
    let (start, end) = (sel.start, sel.end);

    // Toggle off: the markers sit right outside the selection.
    // Count the marker characters on each side first, so Italic (`*`)
    // doesn't eat one star of a **bold** word:
    //   *x*     1 star  -> italic: remove
    //   **x**   2 stars -> bold, not italic: leave it (Italic adds *)
    //   ***x*** 3 stars -> bold + italic: either button removes its part
    let run = marker_run(text, start, end, prefix);
    if start != end && (run == prefix.len() || run == 3) {
        let mut out = String::with_capacity(text.len());
        out.push_str(&text[..start - prefix.len()]);
        out.push_str(&text[start..end]);
        out.push_str(&text[end + suffix.len()..]);
        let new_start = start - prefix.len();
        return Edit { text: out, selection: new_start..new_start + (end - start) };
    }

    let inner = if start == end { placeholder } else { &text[start..end] };
    let out = format!("{}{prefix}{inner}{suffix}{}", &text[..start], &text[end..]);
    let inner_start = start + prefix.len();
    Edit { text: out, selection: inner_start..inner_start + inner.len() }
}

/// How many marker characters (e.g. `*`) sit right outside the selection:
/// the smaller of the count before `start` and the count after `end`.
/// `prefix` and `suffix` are always the same in our buttons, so we only
/// need one marker character.
fn marker_run(text: &str, start: usize, end: usize, prefix: &str) -> usize {
    let Some(mark) = prefix.chars().next() else {
        return 0;
    };
    let before = text[..start].chars().rev().take_while(|&c| c == mark).count();
    let after = text[end..].chars().take_while(|&c| c == mark).count();
    before.min(after)
}

/// Make the current line a heading of `level` (1-3), or normal text (0).
/// Any existing `#` marks on the line are replaced.
pub fn heading(text: &str, sel: Range<usize>, level: usize) -> Edit {
    let line_start = text[..sel.start].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[line_start..];
    // How many characters of "### " are already there?
    let hashes = line.len() - line.trim_start_matches('#').len();
    let mut old_mark = hashes;
    if hashes > 0 && line[hashes..].starts_with(' ') {
        old_mark += 1;
    }
    let new_mark = if level == 0 { String::new() } else { format!("{} ", "#".repeat(level)) };

    let out = format!("{}{new_mark}{}", &text[..line_start], &text[line_start + old_mark..]);
    // Shift the selection by however much the line grew or shrank.
    let shift = |p: usize| (p.max(line_start + old_mark) + new_mark.len()) - old_mark;
    Edit { text: out, selection: shift(sel.start)..shift(sel.end) }
}

/// Insert a horizontal line (`---`) on its own line at the cursor.
pub fn horizontal_rule(text: &str, sel: Range<usize>) -> Edit {
    let at = sel.end;
    // A blank line before `---` matters: right under text, `---` would
    // turn that text into a heading instead of drawing a line.
    let before = if at == 0 || text[..at].ends_with("\n\n") {
        ""
    } else if text[..at].ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let after = if text[at..].starts_with("\n\n") {
        ""
    } else if text[at..].starts_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let insert = format!("{before}---{after}");
    let out = format!("{}{insert}{}", &text[..at], &text[at..]);
    // Cursor goes on the line below the `---` (reusing an existing
    // blank line if there was one).
    let cursor = at + insert.len() + if after.is_empty() { 1 } else { 0 };
    Edit { text: out, selection: cursor..cursor }
}

/// Table templates for the Table button. Example addresses are RFC 1918.
pub const PORT_TABLE: &str = "| Port | VLAN | Status | Description |\n\
                              |------|------|--------|-------------|\n\
                              | Gi1/0/1 | 10 | up | Uplink to CORE-SW1 |\n\
                              | Gi1/0/2 | 20 | down |  |\n";
pub const IP_PLAN_TABLE: &str = "| VLAN | Subnet | Gateway | Purpose |\n\
                                 |------|--------|---------|---------|\n\
                                 | 10 | 10.10.10.0/24 | 10.10.10.1 | Users |\n\
                                 | 20 | 10.10.20.0/24 | 10.10.20.1 | Voice |\n";

/// Insert a block (like a table) on its own lines below the cursor's line,
/// with a blank line before and after it: Markdown needs that, or a table
/// right under a line of text is read as part of that paragraph, and a
/// line right under a table becomes one more row.
pub fn insert_block(text: &str, sel: Range<usize>, block: &str) -> Edit {
    // After the line the cursor is on, so a line isn't cut in two.
    let at = text[sel.end..].find('\n').map_or(text.len(), |i| sel.end + i + 1);
    let before = if at == 0 || text[..at].ends_with("\n\n") {
        ""
    } else if text[..at].ends_with('\n') {
        "\n"
    } else {
        "\n\n" // the last line had no line break yet
    };
    let after = if at == text.len() || text[at..].starts_with('\n') { "" } else { "\n" };
    let insert = format!("{before}{block}{after}");
    let out = format!("{}{insert}{}", &text[..at], &text[at..]);
    let end = at + before.len() + block.len();
    Edit { text: out, selection: end..end }
}

/// Turn selected rows copied from Excel (tab-separated) or a CSV file
/// (comma-separated) into a Markdown table; the first row becomes the header.
/// Returns the text unchanged if there's nothing to convert (no selection,
/// or no tabs or commas to split on).
pub fn table_from_selection(text: &str, sel: Range<usize>) -> Edit {
    let unchanged = Edit { text: text.to_string(), selection: sel.clone() };
    if sel.start == sel.end {
        return unchanged;
    }
    let (start, end) = line_block(text, &sel);
    let rows: Vec<&str> = text[start..end].lines().filter(|l| !l.trim().is_empty()).collect();
    // Excel copies use tabs; CSV uses commas.
    let sep = if rows.iter().any(|r| r.contains('\t')) {
        '\t'
    } else if rows.iter().any(|r| r.contains(',')) {
        ','
    } else {
        return unchanged;
    };
    // Each cell: split the CSV way (a quoted cell can hold a comma),
    // trimmed, and any | escaped so it doesn't start a new column.
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|r| split_row(r, sep).iter().map(|c| c.trim().replace('|', "\\|")).collect())
        .collect();
    let cols = cells.iter().map(Vec::len).max().unwrap_or(0);
    let line = |row: &Vec<String>| {
        let padded: Vec<&str> = (0..cols).map(|i| row.get(i).map_or("", String::as_str)).collect();
        format!("| {} |", padded.join(" | "))
    };
    let mut table = vec![line(&cells[0]), format!("|{}", "---|".repeat(cols))];
    table.extend(cells[1..].iter().map(line));

    // A blank line before the table if there's text right above it.
    let before = if start == 0 || text[..start].ends_with("\n\n") { "" } else { "\n" };
    let block = format!("{before}{}", table.join("\n"));
    let out = format!("{}{block}{}", &text[..start], &text[end..]);
    let cursor = start + block.len();
    Edit { text: out, selection: cursor..cursor }
}

/// How a table column lines up (Table > Align column).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Split a Markdown table row into its cells, without the outer pipes.
/// An escaped pipe (\|) stays inside its cell. Also returns where each
/// cell starts and ends in the line, in bytes.
pub fn table_cells(line: &str) -> Vec<Range<usize>> {
    let line = line.trim_end_matches(['\n', '\r']);
    let b = line.as_bytes();
    let mut pipes: Vec<usize> = (0..b.len()).filter(|&i| b[i] == b'|' && (i == 0 || b[i - 1] != b'\\')).collect();
    let first = line.len() - line.trim_start().len();
    let last = line.trim_end().len();
    // A leading / trailing pipe only closes the row: it doesn't start a cell.
    let lead = pipes.first() == Some(&first);
    let trail = last > first && pipes.last() == Some(&(last - 1)) && !(lead && pipes.len() == 1);
    let start = if lead { pipes.remove(0) + 1 } else { first };
    let end = if trail { pipes.pop().unwrap_or(last) } else { last };
    let mut cells = Vec::new();
    let mut at = start;
    for p in pipes.into_iter().filter(|&p| p >= start && p < end) {
        cells.push(at..p);
        at = p + 1;
    }
    cells.push(at..end.max(at));
    cells
}

/// Is this the row under a table's header: |---|:---:|---:| ?
pub fn is_delimiter_row(line: &str) -> bool {
    line.contains('-')
        && table_cells(line).iter().all(|c| {
            let cell = line[c.clone()].trim();
            let dashes = cell.trim_start_matches(':').trim_end_matches(':');
            !dashes.is_empty() && dashes.chars().all(|ch| ch == '-')
        })
}

/// Table > Align column: line up the column the cursor is in - or every
/// column the selection covers - by changing its part of the |---| row
/// (`:---` left, `:---:` center, `---:` right). Not in a table: the text
/// is left as it is.
pub fn align_column(text: &str, sel: Range<usize>, align: Align) -> Edit {
    let unchanged = Edit { text: text.to_string(), selection: sel.clone() };
    // The lines of the text, with where each starts.
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        lines.push((at, line));
        at += line.len();
    }
    let Some(here) = lines.iter().rposition(|(start, _)| *start <= sel.start) else {
        return unchanged;
    };
    // Walk up to the table's first row (rows aren't blank and have a |).
    let in_table = |i: usize| lines.get(i).is_some_and(|(_, l)| !l.trim().is_empty() && l.contains('|'));
    if !in_table(here) {
        return unchanged;
    }
    let mut top = here;
    while top > 0 && in_table(top - 1) {
        top -= 1;
    }
    let Some(&(delim_start, delim)) = lines.get(top + 1).filter(|(_, l)| is_delimiter_row(l)) else {
        return unchanged;
    };
    // Which columns: the one the cursor is in, or every column the
    // selection covers - all of them when it runs over more than one row.
    let column_at = |pos: usize, i: usize| {
        let (line_start, line) = lines[i];
        table_cells(line).iter().filter(|c| c.end < pos - line_start).count()
    };
    let cells = table_cells(delim);
    let last_col = cells.len() - 1;
    // The line the selection ends on (a selection ending just after a line
    // break ends on the line before).
    let end_pos = if sel.end > sel.start { sel.end - 1 } else { sel.end };
    let end_line = lines.iter().rposition(|(start, _)| *start <= end_pos).unwrap_or(here);
    let columns = if end_line != here {
        0..=last_col
    } else {
        column_at(sel.start, here).min(last_col)..=column_at(sel.end, here).min(last_col)
    };

    // Build the new |---| row: only the dashes of the chosen columns
    // change, spaces around them (`| --- |`) stay.
    let delim_line = delim.trim_end_matches(['\n', '\r']);
    let mut row = String::new();
    let mut from = 0;
    for (col, cell) in cells.iter().enumerate() {
        if !columns.contains(&col) {
            continue;
        }
        let raw = &delim_line[cell.clone()];
        let lead = raw.len() - raw.trim_start().len();
        let dash = "-".repeat(raw.trim().trim_matches(':').len().max(3));
        row.push_str(&delim_line[from..cell.start + lead]);
        row.push_str(&match align {
            Align::Left => format!(":{dash}"),
            Align::Center => format!(":{dash}:"),
            Align::Right => format!("{dash}:"),
        });
        from = cell.start + raw.trim_end().len();
    }
    row.push_str(&delim_line[from..]);
    let old_end = delim_start + delim_line.len();
    let out = format!("{}{row}{}", &text[..delim_start], &text[old_end..]);
    // Anything after the |---| row moves by how much it grew.
    let new_end = delim_start + row.len();
    let moved = |p: usize| if p >= old_end { p + new_end - old_end } else { p.min(new_end) };
    Edit { text: out, selection: moved(sel.start)..moved(sel.end) }
}

/// Split one row of CSV (or tab-separated) text into cells.
///
/// A cell in "double quotes" can hold the separator - "Preferred contact,
/// email" is one cell - and "" inside quotes is a literal quote. The quotes
/// around a cell are dropped.
fn split_row(row: &str, sep: char) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut quoted = false; // inside "..." right now
    let mut chars = row.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"'); // "" = one quote
                chars.next();
            }
            '"' if quoted => quoted = false,
            // A quote opens a quoted cell only at the start of the cell.
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            c if c == sep && !quoted => cells.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    cells.push(cell);
    cells
}

/// The ``` button.
///
/// - Cursor or selection in a code block (its fence lines included): change
///   that block's tag - "plain" ("") takes the tag off. A new fence is NOT
///   put inside the block.
/// - Otherwise: wrap the selection in a fenced code block, ```tag ... ```.
///   With nothing selected, insert an empty block with the cursor inside.
pub fn fence(text: &str, sel: Range<usize>, tag: &str) -> Edit {
    if let Some(block) = block_at(text, sel.start) {
        return retag(text, block, tag, sel);
    }
    let (start, end) = (sel.start, sel.end);
    let before = if start == 0 || text[..start].ends_with('\n') { "" } else { "\n" };
    let body = text[start..end].trim_end_matches('\n');
    let open = format!("{before}```{tag}\n");
    let close = if text[end..].starts_with('\n') { "\n```" } else { "\n```\n" };

    let out = format!("{}{open}{body}{close}{}", &text[..start], &text[end..]);
    let body_start = start + open.len();
    Edit { text: out, selection: body_start..body_start + body.len() }
}

/// The fenced code block that `pos` is in, from the start of its opening
/// fence line to the end of its closing one. A cursor just after a block's
/// last line break is on the next line, outside it.
fn block_at(text: &str, pos: usize) -> Option<Range<usize>> {
    crate::md_style::code_blocks(text)
        .into_iter()
        .find(|b| b.start <= pos && (pos < b.end || (pos == b.end && !text[..pos].ends_with('\n'))))
}

/// Give a block's opening fence a new tag (or none). The selection moves
/// with the text after it.
fn retag(text: &str, block: Range<usize>, tag: &str, sel: Range<usize>) -> Edit {
    let line_end = text[block.start..].find('\n').map_or(text.len(), |i| block.start + i);
    let line = &text[block.start..line_end];
    let indent = line.len() - line.trim_start_matches(' ').len();
    let fence_char = line[indent..].chars().next().unwrap_or('`');
    let run = line[indent..].len() - line[indent..].trim_start_matches(fence_char).len();
    let tag_start = block.start + indent + run; // where the old tag begins
    let out = format!("{}{tag}{}", &text[..tag_start], &text[line_end..]);
    // Positions after the fence line shift by how much longer the tag got;
    // a position inside the old tag goes to the end of the new one.
    let moved = |p: usize| {
        if p >= line_end {
            p + tag.len() + tag_start - line_end
        } else if p > tag_start {
            tag_start + tag.len()
        } else {
            p
        }
    };
    Edit { text: out, selection: moved(sel.start)..moved(sel.end) }
}

/// Take the fence lines off a code block, keeping what's inside.
fn unfence(text: &str, block: Range<usize>) -> Edit {
    let content = &text[block.clone()];
    let lines: Vec<&str> = content.split_inclusive('\n').collect();
    let open_len = lines.first().map_or(0, |l| l.len());
    // The closing fence, if the block has one (an unclosed block runs to
    // the end of the text).
    let is_fence = |l: &str| {
        let t = l.trim();
        t.len() >= 3 && (t.chars().all(|c| c == '`') || t.chars().all(|c| c == '~'))
    };
    let close_len = match lines.last() {
        Some(last) if lines.len() > 1 && is_fence(last) => last.len(),
        _ => 0,
    };
    let body = &content[open_len..content.len() - close_len];
    let out = format!("{}{body}{}", &text[..block.start], &text[block.end..]);
    Edit { text: out, selection: block.start..block.start + body.len() }
}

/// Bullet list button ("- "). See `list` for how it works.
pub fn bullets(text: &str, sel: Range<usize>) -> Edit {
    list(text, sel, ListKind::Bullet)
}

/// Numbered list button ("1. ", "2. " ...). See `list` for how it works.
pub fn numbers(text: &str, sel: Range<usize>) -> Edit {
    list(text, sel, ListKind::Number)
}

/// Checklist button ("- [ ] "): task items that show as checkboxes in the
/// preview. Type an x in the brackets ("- [x] ") to tick one off.
pub fn checklist(text: &str, sel: Range<usize>) -> Edit {
    list(text, sel, ListKind::Task)
}

/// The three kinds of list the toolbar can make.
#[derive(Clone, Copy, PartialEq)]
enum ListKind {
    Bullet, // - item
    Number, // 1. item
    Task,   // - [ ] item
}

/// The whole lines the selection touches: (start of the first line,
/// end of the last line). A selection ending right at the start of a line
/// (after a triple-click, say) doesn't count that line.
fn line_block(text: &str, sel: &Range<usize>) -> (usize, usize) {
    let line_start = text[..sel.start].rfind('\n').map_or(0, |i| i + 1);
    let block_end = if sel.end > sel.start && text[..sel.end].ends_with('\n') {
        sel.end - 1
    } else {
        text[sel.end..].find('\n').map_or(text.len(), |i| sel.end + i)
    };
    (line_start, block_end.max(line_start))
}

/// Turn every line in the selection into a list item of `kind`.
///
/// - If every (non-blank) line is already that kind of list, remove the
///   markers (so the button toggles, like Bold).
/// - Otherwise convert them all: plain lines get a marker, and the other
///   kinds of list are switched over (bullets, numbers, checkboxes).
/// - Numbers count up separately for each indent level, so nested lists
///   (indented lines) start again at 1.
///
/// Blank lines are left blank, and indentation is kept.
fn list(text: &str, sel: Range<usize>, kind: ListKind) -> Edit {
    let (line_start, block_end) = line_block(text, &sel);
    let lines: Vec<&str> = text[line_start..block_end].split('\n').collect();

    // The length of this button's marker if a line already has one.
    // `fn(&str) -> usize` is a function we can pass around like a value.
    let own_len: fn(&str) -> usize = match kind {
        ListKind::Bullet => |b| if task_len(b) > 0 { 0 } else { bullet_len(b) }, // "- [ ]" isn't a plain bullet
        ListKind::Number => number_len,
        ListKind::Task => task_len,
    };

    // Toggle off only if there's at least one line and no plain lines.
    let has_text = lines.iter().any(|l| !l.trim().is_empty());
    let all_ours = has_text
        && lines.iter().all(|l| l.trim().is_empty() || own_len(l.trim_start()) > 0);

    // Numbering: one counter per indent level, e.g. [(0, 3), (2, 1)] means
    // "3 items so far at the left edge, 1 so far indented by 2 spaces".
    let mut counters: Vec<(usize, usize)> = Vec::new();

    let block: String = lines
        .iter()
        .map(|line| {
            // Split "   - text" into indent "   " and "- text".
            let body = line.trim_start();
            let indent = &line[..line.len() - body.len()];

            if body.is_empty() {
                // Cursor on an empty line: start a new item there.
                // Blank lines between items are left alone.
                return match (has_text, kind) {
                    (true, _) => line.to_string(),
                    (false, ListKind::Bullet) => format!("{line}- "),
                    (false, ListKind::Number) => format!("{line}1. "),
                    (false, ListKind::Task) => format!("{line}- [ ] "),
                };
            }

            // The text after any list marker that's already there.
            let content = &body[bullet_len(body).max(number_len(body)).max(task_len(body))..];
            if all_ours {
                return format!("{indent}{content}"); // toggle off
            }
            match kind {
                ListKind::Bullet => return format!("{indent}- {content}"),
                ListKind::Task => return format!("{indent}- [ ] {content}"),
                ListKind::Number => {} // numbered below
            }
            // Next number for this indent level: forget deeper levels,
            // then count up (or start at 1).
            counters.retain(|&(level, _)| level <= indent.len());
            let n = match counters.last_mut() {
                Some((level, n)) if *level == indent.len() => {
                    *n += 1;
                    *n
                }
                _ => {
                    counters.push((indent.len(), 1));
                    1
                }
            };
            format!("{indent}{n}. {content}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let out = format!("{}{block}{}", &text[..line_start], &text[block_end..]);
    let end = line_start + block.len();
    Edit { text: out, selection: end..end }
}

/// Length of a bullet marker ("- ", "* " or "+ ") at the start of `body`
/// (a line with its indentation already removed). 0 if it isn't a bullet.
fn bullet_len(body: &str) -> usize {
    if body.starts_with("- ") || body.starts_with("* ") || body.starts_with("+ ") {
        2
    } else {
        0
    }
}

/// Length of a checkbox marker ("- [ ] ", "- [x] ") at the start of `body`.
/// 0 if it isn't one.
fn task_len(body: &str) -> usize {
    let after = &body[bullet_len(body)..];
    let is_task = bullet_len(body) > 0
        && (after.starts_with("[ ] ") || after.starts_with("[x] ") || after.starts_with("[X] "));
    if is_task { bullet_len(body) + 4 } else { 0 }
}

/// Break button: end the line with a backslash, so the next line starts on a
/// new line in every Markdown reader (normally lines in a paragraph flow
/// together into one). With several lines selected, each one gets it.
/// Click again to take them off (toggle).
///
/// Skipped where a backslash would show up as a plain "\" instead: the last
/// line of a paragraph (blank line or end of file after it), a line followed
/// by a new list item, heading, quote, table or fence, headings themselves,
/// and lines inside code blocks.
pub fn line_breaks(text: &str, sel: Range<usize>) -> Edit {
    let (start, end) = line_block(text, &sel);
    let code = crate::md_style::code_blocks(text);

    // Byte range of each selected line (without its "\n").
    let mut lines = Vec::new();
    let mut pos = start;
    for line in text[start..end].split('\n') {
        lines.push(pos..pos + line.len());
        pos += line.len() + 1;
    }

    // Lines where a break works: text that the next line continues.
    let targets: Vec<Range<usize>> = lines
        .into_iter()
        .filter(|r| {
            let line = &text[r.clone()];
            let next = text.get(r.end + 1..).map(|rest| rest.split('\n').next().unwrap_or(""));
            !line.trim().is_empty()
                && !line.trim_start().starts_with('#')
                && !code.iter().any(|b| b.contains(&r.start))
                && r.end < text.len() // there is a next line at all
                && next.is_some_and(continues_paragraph)
        })
        .collect();
    if targets.is_empty() {
        return Edit { text: text.to_string(), selection: sel };
    }

    // Toggle: if every one already ends with "\", take them off.
    let remove = targets.iter().all(|r| text[r.clone()].ends_with('\\'));
    let mut out = text.to_string();
    let mut shift: isize = 0; // how much the end of the selection moves
    // From the last line backwards, so earlier positions stay valid.
    for r in targets.iter().rev() {
        if remove {
            out.remove(r.end - 1);
            shift -= 1;
        } else if !text[r.clone()].ends_with('\\') {
            out.insert(r.end, '\\');
            shift += 1;
        }
    }
    let cursor = (end as isize + shift) as usize;
    Edit { text: out, selection: cursor..cursor }
}

/// Shift+Enter: a line break right here, i.e. "\" and a new line, so the
/// new line shows as a new line in every Markdown reader.
pub fn break_here(text: &str, sel: Range<usize>) -> Edit {
    let out = format!("{}\\\n{}", &text[..sel.start], &text[sel.end..]);
    let cursor = sel.start + 2;
    Edit { text: out, selection: cursor..cursor }
}

/// Does `line` carry on the paragraph above it? (Rather than starting
/// something new: a blank line, list item, heading, quote, table, fence
/// or horizontal rule.)
fn continues_paragraph(line: &str) -> bool {
    let t = line.trim_start();
    let starts_new = t.is_empty()
        || t.starts_with('#')
        || t.starts_with('>')
        || t.starts_with('|')
        || t.starts_with("```")
        || t.starts_with("~~~")
        || bullet_len(t) > 0
        || number_len(t) > 0
        || t.starts_with("---")
        || t.starts_with("***");
    !starts_new
}

/// Quote button: put "> " in front of every line in the selection, or
/// take it off again if they all have it (toggle).
/// Blank lines inside a quote get a bare ">" so the quote doesn't break in two.
pub fn quote(text: &str, sel: Range<usize>) -> Edit {
    let (line_start, block_end) = line_block(text, &sel);
    let lines: Vec<&str> = text[line_start..block_end].split('\n').collect();
    let has_text = lines.iter().any(|l| !l.trim().is_empty());
    let all_quoted = has_text && lines.iter().all(|l| l.trim_start().starts_with('>'));

    let block: String = lines
        .iter()
        .map(|line| {
            let body = line.trim_start();
            if all_quoted {
                // "> text" -> "text", ">" -> ""
                let rest = &body[1..];
                rest.strip_prefix(' ').unwrap_or(rest).to_string()
            } else if body.is_empty() {
                if has_text { ">".to_string() } else { "> ".to_string() }
            } else {
                format!("> {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let out = format!("{}{block}{}", &text[..line_start], &text[block_end..]);
    let end = line_start + block.len();
    Edit { text: out, selection: end..end }
}

/// Callout box (GitHub style), e.g. a warning:
///
/// ```text
/// > [!WARNING]
/// > This reboots the switch.
/// ```
///
/// `kind` is NOTE, TIP, IMPORTANT, WARNING or CAUTION. The selected lines
/// go inside the box; with nothing selected the cursor lands inside it.
pub fn callout(text: &str, sel: Range<usize>, kind: &str) -> Edit {
    let (line_start, block_end) = line_block(text, &sel);
    let body: Vec<String> = text[line_start..block_end]
        .split('\n')
        .map(|line| if line.trim().is_empty() { ">".to_string() } else { format!("> {line}") })
        .collect();
    let empty = text[line_start..block_end].trim().is_empty();
    let inner = if empty { "> ".to_string() } else { body.join("\n") };
    let block = format!("> [!{kind}]\n{inner}");
    let out = format!("{}{block}{}", &text[..line_start], &text[block_end..]);
    let end = line_start + block.len();
    Edit { text: out, selection: end..end }
}

/// Clear formatting: remove bold, italic, strikethrough and `code` marks
/// from the selection, including marks right around it (so selecting just
/// the word inside **word** works too). With nothing selected, the word
/// under the cursor is cleared.
///
/// Underscores inside words are left alone, so names like
/// `ip_address` or `MGMT_VLAN` survive.
pub fn clear_format(text: &str, sel: Range<usize>) -> Edit {
    // In a code block: Clear takes the block's fences off.
    if let Some(block) = block_at(text, sel.start) {
        return unfence(text, block);
    }
    let (mut start, mut end) = (sel.start, sel.end);

    // Nothing selected: take the whole word (up to spaces) around the cursor.
    if start == end {
        start = text[..start].rfind(char::is_whitespace).map_or(0, |i| i + 1);
        end = text[end..].find(char::is_whitespace).map_or(text.len(), |i| end + i);
    }

    // Widen over marks that sit right outside the selection, as long as the
    // same mark is on both sides: "**" + "word" + "**".
    const MARKS: [&str; 6] = ["**", "__", "~~", "*", "_", "`"];
    while let Some(m) = MARKS
        .iter()
        .find(|m| text[..start].ends_with(**m) && text[end..].starts_with(**m))
    {
        start -= m.len();
        end += m.len();
    }

    // Remove the marks from the text in between.
    let inner = &text[start..end];
    let mut cleaned: String = inner.replace("**", "").replace("~~", "").replace(['*', '`'], "");
    // Underscores only at the very start or end (that's _italic_ or __bold__);
    // ones in the middle are part of names.
    cleaned = cleaned.trim_matches('_').to_string();

    let out = format!("{}{cleaned}{}", &text[..start], &text[end..]);
    Edit { text: out, selection: start..start + cleaned.len() }
}

/// Length of a number marker ("1. " or "12) ") at the start of `body`.
/// 0 if it doesn't start with one.
fn number_len(body: &str) -> usize {
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && (body[digits..].starts_with(". ") || body[digits..].starts_with(") ")) {
        digits + 2
    } else {
        0
    }
}

/// Turn the selection into a link: [selection](url), with "url" selected
/// so you can paste the address straight in.
pub fn link(text: &str, sel: Range<usize>) -> Edit {
    let label = if sel.start == sel.end { "link text" } else { &text[sel.clone()] };
    let out = format!("{}[{label}](url){}", &text[..sel.start], &text[sel.end..]);
    let url_start = sel.start + label.len() + 3; // past "[", label, "]("
    Edit { text: out, selection: url_start..url_start + 3 }
}

/// Insert an image: ![alt](path). The alt text (the description shown if
/// the image can't load) is selected so you can type over it.
/// If text was selected, it becomes the alt text.
pub fn image(text: &str, sel: Range<usize>, default_alt: &str, path: &str) -> Edit {
    let alt = if sel.start == sel.end { default_alt } else { &text[sel.clone()] };
    let out = format!("{}![{alt}]({path}){}", &text[..sel.start], &text[sel.end..]);
    let alt_start = sel.start + 2; // past "!["
    Edit { text: out, selection: alt_start..alt_start + alt.len() }
}

// ---------------------------------------------------------------------
// Character <-> byte positions.
// egui counts positions in characters, Rust strings are indexed in bytes.
// They only differ for non-ASCII text (é, ü, emoji ...), but they must be
// converted or a cut could land in the middle of a character.
// ---------------------------------------------------------------------

/// A whole config as one Markdown code block: how a config file opens
/// (as a new note), so there's room to write notes above and below it. The fence is longer than any run of
/// backticks starting a line inside, so nothing in the config can close it.
pub fn fence_whole(text: &str, tag: &str) -> String {
    let longest = text
        .lines()
        .map(|line| line.trim_start().len() - line.trim_start().trim_start_matches('`').len())
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    let newline = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    format!("{fence}{tag}\n{text}{newline}{fence}\n")
}

pub fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices().nth(char_index).map_or(text.len(), |(b, _)| b)
}

pub fn byte_to_char(text: &str, byte_index: usize) -> usize {
    text[..byte_index].chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run an action on text where [ and ] mark the selection,
    /// and return the result with [ ] marking the new selection.
    /// e.g. "a [b] c" means "b" is selected.
    fn run(marked: &str, f: impl Fn(&str, Range<usize>) -> Edit) -> String {
        let start = marked.find('[').unwrap();
        let end = marked.find(']').unwrap() - 1;
        let text = marked.replacen('[', "", 1).replacen(']', "", 1);
        let e = f(&text, start..end);
        let mut out = e.text.clone();
        out.insert(e.selection.end, ']');
        out.insert(e.selection.start, '[');
        out
    }

    #[test]
    fn bold_wraps_and_toggles() {
        assert_eq!(run("say [hi] now", |t, s| wrap(t, s, "**", "**", "bold")), "say **[hi]** now");
        assert_eq!(run("say **[hi]** now", |t, s| wrap(t, s, "**", "**", "bold")), "say [hi] now");
        assert_eq!(run("x []", |t, s| wrap(t, s, "**", "**", "bold")), "x **[bold]**");
    }

    #[test]
    fn italic_and_bold_dont_mix_up() {
        let italic = |t: &str, s| wrap(t, s, "*", "*", "italic");
        let bold = |t: &str, s| wrap(t, s, "**", "**", "bold");
        // Italic on a bold word adds italic instead of breaking the bold.
        assert_eq!(run("**[hi]**", italic), "***[hi]***");
        // Bold + italic: each button removes only its own markers.
        assert_eq!(run("***[hi]***", italic), "**[hi]**");
        assert_eq!(run("***[hi]***", bold), "*[hi]*");
        // Plain italic still toggles off.
        assert_eq!(run("*[hi]*", italic), "[hi]");
    }

    #[test]
    fn headings() {
        assert_eq!(run("intro\nTi[]tle\n", |t, s| heading(t, s, 2)), "intro\n## Ti[]tle\n");
        assert_eq!(run("## Ti[]tle", |t, s| heading(t, s, 1)), "# Ti[]tle");
        assert_eq!(run("### Ti[]tle", |t, s| heading(t, s, 0)), "Ti[]tle");
    }

    #[test]
    fn horizontal_rules() {
        assert_eq!(run("text[]", horizontal_rule), "text\n\n---\n\n[]");
        assert_eq!(run("text\n\n[]", horizontal_rule), "text\n\n---\n\n[]");
        // At the end of a line that already has a blank line after it:
        // no extra blank lines pile up.
        assert_eq!(run("title[]\n\nnext", horizontal_rule), "title\n\n---\n[]\nnext");
    }

    #[test]
    fn fences() {
        assert_eq!(run("[]", |t, s| fence(t, s, "cisco")), "```cisco\n[]\n```\n");
        assert_eq!(
            run("[hostname R1\n]rest", |t, s| fence(t, s, "cisco")),
            "```cisco\n[hostname R1]\n```\nrest"
        );
        assert_eq!(run("abc[]", |t, s| fence(t, s, "junos")), "abc\n```junos\n[]\n```\n");
    }

    #[test]
    fn bullet_lines() {
        assert_eq!(run("[one\ntwo]\nthree", bullets), "- one\n- two[]\nthree");
        // All bullets already: the button removes them (toggle).
        assert_eq!(run("- a[]", bullets), "a[]");
        assert_eq!(run("[- one\n* two]", bullets), "one\ntwo[]");
        // Blank lines stay blank; a mix of plain and bullet lines all become bullets.
        assert_eq!(run("[one\n\n- two]", bullets), "- one\n\n- two[]");
        // Numbered lines become bullets; indentation (nesting) is kept.
        assert_eq!(run("[1. one\n  2) two]", bullets), "- one\n  - two[]");
        // Empty line: start a new bullet with the cursor after it.
        assert_eq!(run("a\n[]", bullets), "a\n- []");
    }

    #[test]
    fn strikethrough_toggles() {
        let strike = |t: &str, s| wrap(t, s, "~~", "~~", "strikethrough");
        assert_eq!(run("old [vlan] 20", strike), "old ~~[vlan]~~ 20");
        assert_eq!(run("old ~~[vlan]~~ 20", strike), "old [vlan] 20");
    }

    #[test]
    fn table_templates() {
        // Inserted below the cursor's line, with a blank line before it and
        // after it (a line right under a table would become a table row).
        let e = insert_block("intro text\nmore", 3..3, PORT_TABLE);
        assert_eq!(e.text, format!("intro text\n\n{PORT_TABLE}\nmore"));
        // At the end of a file with no final line break.
        let e = insert_block("intro", 5..5, IP_PLAN_TABLE);
        assert_eq!(e.text, format!("intro\n\n{IP_PLAN_TABLE}"));
    }

    #[test]
    fn tables_from_excel_and_csv() {
        // Excel copy: tab-separated, the first row is the header.
        let t = "Port\tVLAN\tStatus\nGi1/0/1\t10\tup\nGi1/0/2\t20\n";
        let e = table_from_selection(t, 0..t.len());
        assert_eq!(e.text, "| Port | VLAN | Status |\n|---|---|---|\n| Gi1/0/1 | 10 | up |\n| Gi1/0/2 | 20 |  |\n");
        // CSV with quotes, and a | in a cell is escaped.
        let t = "name,desc\n\"SW1\",\"core | dist\"";
        let e = table_from_selection(t, 0..t.len());
        assert_eq!(e.text, "| name | desc |\n|---|---|\n| SW1 | core \\| dist |");
        // Nothing to split on, or nothing selected: unchanged.
        assert_eq!(table_from_selection("just text", 0..9).text, "just text");
        assert_eq!(table_from_selection("a,b", 1..1).text, "a,b");
    }

    #[test]
    fn clears_formatting() {
        // Marks around the selection are removed too.
        assert_eq!(run("a **[bold]** b", clear_format), "a [bold] b");
        assert_eq!(run("a [**bold** and *it*] b", clear_format), "a [bold and it] b");
        assert_eq!(run("x ~~[gone]~~", clear_format), "x [gone]");
        assert_eq!(run("x `[code]`", clear_format), "x [code]");
        // Nothing selected: the word under the cursor.
        assert_eq!(run("set ***imp[]ortant*** now", clear_format), "set [important] now");
        // Underscores inside names stay; _italic_ around a word goes.
        assert_eq!(run("[_MGMT_VLAN_]", clear_format), "[MGMT_VLAN]");
    }

    #[test]
    fn checklists() {
        // Checkboxes use [ ] themselves, so these are checked directly
        // (the `run` helper uses [ ] to mark the selection).
        // f(text, whole text selected) -> new text
        let all = |f: fn(&str, Range<usize>) -> Edit, t: &str| f(t, 0..t.len()).text;
        assert_eq!(all(checklist, "backup\nupgrade"), "- [ ] backup\n- [ ] upgrade");
        // Bullets and numbers become checkboxes.
        assert_eq!(all(checklist, "- a\n2. b"), "- [ ] a\n- [ ] b");
        // Already a checklist (ticked or not): toggle off.
        assert_eq!(all(checklist, "- [x] a\n- [ ] b"), "a\nb");
        // The bullet button turns checkboxes back into plain bullets.
        assert_eq!(all(bullets, "- [ ] a"), "- a");
        // Empty line: a new checkbox, cursor after it.
        let e = checklist("", 0..0);
        assert_eq!((e.text.as_str(), e.selection), ("- [ ] ", 6..6));
    }

    #[test]
    fn line_break_button() {
        // Backslashes again: check directly (the run helper uses [ ]).
        let all = |t: &str| line_breaks(t, 0..t.len()).text;
        // Each line that the next one continues gets a "\"; the last line of
        // the paragraph doesn't (it would show as a plain backslash).
        assert_eq!(all("Use the toolbar,\nand Ctrl + to zoom.\n"), "Use the toolbar,\\\nand Ctrl + to zoom.\n");
        assert_eq!(all("one\ntwo\nthree"), "one\\\ntwo\\\nthree");
        // Click again: removed.
        assert_eq!(all("one\\\ntwo\\\nthree"), "one\ntwo\nthree");
        // Not before a blank line, a list item or a heading, and not on a heading.
        assert_eq!(all("para\n\nnext"), "para\n\nnext");
        assert_eq!(all("text\n- item"), "text\n- item");
        assert_eq!(all("# Title\ntext"), "# Title\ntext");
        // Not inside a code block.
        let code = "```\nline one\nline two\n```\n";
        assert_eq!(all(code), code);
        // Cursor on a line (nothing selected): just that line.
        let e = line_breaks("first\nsecond\nthird", 2..2);
        assert_eq!(e.text, "first\\\nsecond\nthird");
    }

    #[test]
    fn shift_enter_breaks_here() {
        let e = break_here("Use the toolbar, and zoom", 16..17);
        assert_eq!(e.text, "Use the toolbar,\\\nand zoom");
        assert_eq!(e.selection, 18..18); // start of the new line
    }

    #[test]
    fn quotes() {
        assert_eq!(run("[one\n\ntwo]", quote), "> one\n>\n> two[]");
        assert_eq!(run("[> one\n>\n> two]", quote), "one\n\ntwo[]");
        assert_eq!(run("[]", quote), "> []");
    }

    #[test]
    fn callouts() {
        // [!WARNING] has brackets too: check directly.
        let t = "Reboots the switch";
        assert_eq!(callout(t, 0..t.len(), "WARNING").text, "> [!WARNING]\n> Reboots the switch");
        let e = callout("a\n", 2..2, "NOTE");
        assert_eq!(e.text, "a\n> [!NOTE]\n> ");
        assert_eq!(e.selection, e.text.len()..e.text.len()); // cursor inside the box
    }

    #[test]
    fn numbered_lines() {
        // Plain lines are numbered in order.
        assert_eq!(run("[one\ntwo\nthree]", numbers), "1. one\n2. two\n3. three[]");
        // Bullets switch over to numbers; a blank line is kept.
        assert_eq!(run("[- one\n\n* two]", numbers), "1. one\n\n2. two[]");
        // Indented lines get their own count, and the outer count carries on.
        assert_eq!(run("[a\n  b\n  c\nd]", numbers), "1. a\n  1. b\n  2. c\n2. d[]");
        // Already numbered (even wrongly): toggle off.
        assert_eq!(run("[1. one\n5) two]", numbers), "one\ntwo[]");
        // Empty line: start a numbered list.
        assert_eq!(run("[]", numbers), "1. []");
        // And numbers switch back to bullets with the other button.
        assert_eq!(run("[1. one\n2. two]", bullets), "- one\n- two[]");
    }

    #[test]
    fn links() {
        // Links use [ ] themselves, so check this one directly.
        let e = link("see docs here", 4..8);
        assert_eq!(e.text, "see [docs](url) here");
        assert_eq!(&e.text[e.selection], "url");
        let e = link("", 0..0);
        assert_eq!(e.text, "[link text](url)");
        assert_eq!(&e.text[e.selection], "url");
    }

    #[test]
    fn images() {
        let e = image("see ", 4..4, "diagram", "img/net.png");
        assert_eq!(e.text, "see ![diagram](img/net.png)");
        assert_eq!(&e.text[e.selection], "diagram");
        let e = image("Core switch", 0..11, "x", "a.png");
        assert_eq!(e.text, "![Core switch](a.png)");
    }

    #[test]
    fn non_ascii_positions() {
        let t = "héllo";
        assert_eq!(char_to_byte(t, 2), 3); // 'é' is 2 bytes
        assert_eq!(byte_to_char(t, 3), 2);
        assert_eq!(char_to_byte(t, 99), t.len());
    }

    #[test]
    fn whole_document_in_a_fence() {
        assert_eq!(fence_whole("hostname R1\n!\nend\n", "cisco"), "```cisco\nhostname R1\n!\nend\n```\n");
        // No newline at the end: one is added before the closing fence.
        assert_eq!(fence_whole("x", ""), "```\nx\n```\n");
        // Backticks inside: the fence grows so they can't close it.
        assert!(fence_whole("```\ninside\n", "text").starts_with("````text\n"));
    }

    #[test]
    fn fence_button_retags_the_block_it_is_in() {
        let t = "intro\n\n```cisco\nhostname R1\n```\n\nafter\n";
        let open = t.find("```cisco").unwrap();
        // Cursor on the fence line, in the body, or a selection of the
        // fence line: all change the tag. Nothing is nested.
        for sel in [open + 4..open + 4, open + 12..open + 12, open..open + 8] {
            let out = fence(t, sel, "bash");
            assert_eq!(out.text, "intro\n\n```bash\nhostname R1\n```\n\nafter\n");
        }
        // The selection moves with the text: still on "hostname".
        let body = t.find("hostname").unwrap();
        let out = fence(t, body..body + 8, "yaml");
        assert_eq!(&out.text[out.selection.clone()], "hostname");
        // Plain takes the tag off; tildes and longer fences are kept.
        assert_eq!(fence(t, body..body, "").text, "intro\n\n```\nhostname R1\n```\n\nafter\n");
        assert_eq!(fence("~~~~cisco\nx\n~~~~\n", 11..11, "junos").text, "~~~~junos\nx\n~~~~\n");
        // Outside any block: wraps as before.
        assert_eq!(fence(t, 0..5, "cisco").text, "```cisco\nintro\n```\n\n```cisco\nhostname R1\n```\n\nafter\n");
        // Just after the closing fence's line break is outside the block.
        let after = t.find("\nafter").unwrap();
        assert!(fence(t, after..after, "bash").text.contains("```cisco\nhostname R1"));
    }

    #[test]
    fn clear_takes_the_fences_off() {
        let t = "intro\n```cisco\nhostname R1\n!\n```\nafter\n";
        let body = t.find("hostname").unwrap();
        let out = clear_format(t, body..body);
        assert_eq!(out.text, "intro\nhostname R1\n!\nafter\n");
        assert_eq!(&out.text[out.selection], "hostname R1\n!\n");
        // An unclosed block: just the opening fence goes.
        assert_eq!(clear_format("```bash\nls\n", 9..9).text, "ls\n");
        // Outside a block, Clear still clears inline marks.
        assert_eq!(clear_format("**bold**", 2..6).text, "bold");
    }

    #[test]
    fn table_from_csv_keeps_quoted_commas_in_one_cell() {
        let csv = "id,full_name,notes\n102,Bob Jones,\"Preferred contact, email\"\n103,\"Say \"\"hi\"\"\",VIP member\n";
        let out = table_from_selection(csv, 0..csv.len());
        assert_eq!(
            out.text,
            "| id | full_name | notes |\n|---|---|---|\n| 102 | Bob Jones | Preferred contact, email |\n| 103 | Say \"hi\" | VIP member |\n"
        );
    }

    #[test]
    fn align_the_column_the_cursor_is_in() {
        let t = "| id | name | balance |\n|---|---|---|\n| 1 | Alice | 10.50 |\n";
        let in_balance = t.find("10.50").unwrap();
        assert_eq!(
            align_column(t, in_balance..in_balance, Align::Right).text,
            "| id | name | balance |\n|---|---|---:|\n| 1 | Alice | 10.50 |\n"
        );
        let in_name = t.find("name").unwrap();
        let out = align_column(t, in_name..in_name, Align::Center);
        assert_eq!(out.text, "| id | name | balance |\n|---|:---:|---|\n| 1 | Alice | 10.50 |\n");
        // Again with Left: replaces the old alignment, keeps the dashes.
        let out = align_column(&out.text, in_name..in_name, Align::Left);
        assert_eq!(out.text, "| id | name | balance |\n|---|:---|---|\n| 1 | Alice | 10.50 |\n");
        // The cursor stays on the same text.
        let out = align_column(t, in_balance..in_balance + 5, Align::Center);
        assert_eq!(&out.text[out.selection], "10.50");
        // Not in a table: nothing changes.
        assert_eq!(align_column("plain text\n", 2..2, Align::Right).text, "plain text\n");
        // No outer pipes, and an escaped pipe inside a cell.
        let t = "a | b \\| c\n--- | ---\nx | y\n";
        let y = t.find('y').unwrap();
        assert_eq!(align_column(t, y..y, Align::Right).text, "a | b \\| c\n--- | ---:\nx | y\n");
    }

    #[test]
    fn align_every_column_the_selection_covers() {
        let t = "| id | name | balance |\n|---|---|---|\n| 1 | Alice | 10.50 |\n";
        // The whole table selected: every column.
        let out = align_column(t, 0..t.len(), Align::Center);
        assert_eq!(out.text, "| id | name | balance |\n|:---:|:---:|:---:|\n| 1 | Alice | 10.50 |\n");
        assert_eq!(out.selection, 0..out.text.len(), "still all selected");
        // Part of one row, from "name" to "balance": those two only.
        let (a, b) = (t.find("name").unwrap(), t.find("balance").unwrap() + 3);
        assert_eq!(
            align_column(t, a..b, Align::Right).text,
            "| id | name | balance |\n|---|---:|---:|\n| 1 | Alice | 10.50 |\n"
        );
    }
}
