// SPDX-License-Identifier: MIT
//! What the editor of a page needs (mitcad#8137): for each line of the text
//! the user sees, which of its characters are Markdown's signs and which
//! words are bold, a link or a table's cell ([`marks`]), and the ties of its
//! to-dos, whose markers (` ^C12`) the user never sees ([`unmarked`],
//! [`tie_markers`]).
//!
//! Every place is counted in UTF-16 units from the start of its line, as the
//! application's text has them.

use serde::Serialize;

use super::blocks::{Block, BlockKind, Span, blocks, table_cells};
use super::{TodoLine, checkbox, code_lines, list_sign, split_marker, todo_lines};
use crate::document::CommentStatus;

/// A run of a line's words in one style.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MarkRun {
    pub from: usize,
    pub to: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub code: bool,
    /// The text's link it is, from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<usize>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub embed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// A line as it is shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineMarks {
    pub kind: BlockKind,
    /// Which line of its block it is, from 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub part: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub level: usize,
    /// The sign it begins with (`- `, `3. `, `- [ ] `), which a bullet or a
    /// box takes the place of; a number stays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<(usize, usize)>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub numbered: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<CommentStatus>,
    /// The Markdown that is not shown while the line is only read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<(usize, usize)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<MarkRun>,
    /// A table line's cells, without the spaces around their words.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<(usize, usize)>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's signature
fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The UTF-16 units before byte `at` of `line`.
fn units(line: &str, at: usize) -> usize {
    line[..at].encode_utf16().count()
}

/// What the editor shows of each line of `text`; `todos` as in
/// [`blocks`].
pub fn marks(text: &str, todos: bool) -> Vec<LineMarks> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut starts = Vec::with_capacity(lines.len());
    let mut start = 0;
    for line in &lines {
        starts.push(start);
        start += line.len() + 1;
    }
    let mut out = Vec::with_capacity(lines.len());
    for block in blocks(text, todos) {
        for part in 0..block.lines {
            let at = block.line + part;
            out.push(line_marks(&block, part, lines[at], starts[at]));
        }
    }
    out
}

fn line_marks(block: &Block, part: usize, line: &str, start: usize) -> LineMarks {
    let mut marks = LineMarks {
        kind: block.kind,
        part,
        level: block.level,
        lead: None,
        numbered: false,
        note: block.note.clone().filter(|_| part == 0),
        status: block.status.filter(|_| part == 0),
        hide: Vec::new(),
        runs: Vec::new(),
        cells: Vec::new(),
    };
    let whole = |marks: &mut LineMarks| {
        if !line.is_empty() {
            marks.hide.push((0, units(line, line.len())));
        }
    };
    match block.kind {
        BlockKind::Blank | BlockKind::Properties => return marks,
        BlockKind::Rule => {
            whole(&mut marks);
            return marks;
        }
        BlockKind::Code => {
            // The fences; the lines between them are shown as they are.
            let sign = line.trim_start();
            let fence = sign.starts_with("```") || sign.starts_with("~~~");
            if fence && (part == 0 || part + 1 == block.lines) {
                whole(&mut marks);
            }
            return marks;
        }
        BlockKind::Table if part == 1 => {
            whole(&mut marks);
            return marks;
        }
        _ => {}
    }
    // What stays in sight, in bytes of the line.
    let mut shown: Vec<(usize, usize)> = Vec::new();
    let indent = line.len() - line.trim_start().len();
    if block.kind == BlockKind::ListItem {
        let sign = list_sign(&line[indent..]).unwrap_or(0);
        marks.lead = Some((units(line, indent), units(line, indent + sign)));
        marks.numbered = block.number.is_some();
        shown.push((0, indent + sign));
    } else if block.kind == BlockKind::Todo && part == 0 {
        let sign = checkbox(line).map_or(indent, |(lead, _, _)| lead.len() + 3);
        let end = sign + usize::from(line[sign..].starts_with([' ', '\t']));
        marks.lead = Some((units(line, indent), units(line, end)));
        shown.push((0, end));
    } else {
        shown.push((0, indent));
    }
    let spans: Box<dyn Iterator<Item = &Span>> = if block.kind == BlockKind::Table {
        // The rule under the heading is no row.
        let row = if part == 0 { 0 } else { part - 1 };
        for (from, cell) in table_cells(line) {
            let from = from + cell.len() - cell.trim_start().len();
            let to = from + cell.trim().len();
            marks.cells.push((units(line, from), units(line, to)));
        }
        Box::new(block.rows.get(row).into_iter().flatten().flatten())
    } else {
        Box::new(block.spans.iter())
    };
    let end = start + line.len();
    for span in spans {
        for &(from, to) in &span.source {
            if to <= start || from >= end {
                continue;
            }
            let (from, to) = (from.max(start) - start, to.min(end) - start);
            shown.push((from, to));
            let styled = span.bold
                || span.italic
                || span.code
                || span.link.is_some()
                || span.address.is_some();
            if styled {
                marks.runs.push(MarkRun {
                    from: units(line, from),
                    to: units(line, to),
                    bold: span.bold,
                    italic: span.italic,
                    code: span.code,
                    link: span.link,
                    embed: span.embed,
                    address: span.address.clone(),
                });
            }
        }
    }
    shown.sort_unstable();
    let mut at = 0;
    for (from, to) in shown {
        if from > at {
            marks.hide.push((units(line, at), units(line, from)));
        }
        at = at.max(to);
    }
    if at < line.len() {
        marks.hide.push((units(line, at), units(line, line.len())));
    }
    marks
}

/// The text without its to-dos' markers, as the user sees it. Every line
/// stays the line it was.
pub fn unmarked(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let code = code_lines(&lines);
    let mut out = String::with_capacity(text.len());
    for (line, code) in lines.iter().zip(code) {
        if !out.is_empty() || !std::ptr::eq(line.as_ptr(), text.as_ptr()) {
            out.push('\n');
        }
        let cut = checkbox(line).filter(|_| !code).and_then(|(_, _, rest)| {
            let (words, id) = split_marker(rest);
            id?;
            // `rest` ends where the line's words do.
            let from = rest.as_ptr() as usize - line.as_ptr() as usize;
            Some(if words.is_empty() {
                from
            } else {
                from + words.len()
            })
        });
        out.push_str(cut.map_or(line, |cut| &line[..cut]));
    }
    out
}

/// How alike two to-dos' words are, from 0 to 1: the pairs of letters they
/// share.
fn alike(a: &str, b: &str) -> f64 {
    let pairs = |text: &str| {
        let letters: Vec<char> = text.to_lowercase().chars().collect();
        let mut pairs: Vec<(char, char)> = letters.windows(2).map(|w| (w[0], w[1])).collect();
        pairs.sort_unstable();
        pairs
    };
    let (a, b) = (pairs(a), pairs(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (mut i, mut j, mut both) = (0, 0, 0_u32);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                both += 1;
                i += 1;
                j += 1;
            }
        }
    }
    #[allow(clippy::cast_precision_loss)] // the lengths of a line
    let all = (a.len() + b.len()) as f64;
    2.0 * f64::from(both) / all
}

/// Gives the to-dos of `text`, which the user wrote without seeing a marker,
/// the markers they had in `before`: those whose words are the same first,
/// then the most alike, then one written anew in the place of another. A
/// to-do that none fits is new, and one that nothing fits is gone.
pub fn tie_markers(before: &str, text: &str) -> String {
    let text = unmarked(text);
    let old: Vec<TodoLine> = todo_lines(before)
        .into_iter()
        .filter(|t| t.id.is_some())
        .collect();
    let new = todo_lines(&text);
    // The place in `old` of each of `new`.
    let mut tied: Vec<Option<usize>> = vec![None; new.len()];
    let mut free: Vec<bool> = vec![true; old.len()];
    // In order from both ends, so that of two alike the right one stays.
    let mut head = 0;
    while head < new.len().min(old.len()) && new[head].text == old[head].text {
        (tied[head], free[head]) = (Some(head), false);
        head += 1;
    }
    let mut tail = 1;
    while tail <= new.len().min(old.len()) - head
        && new[new.len() - tail].text == old[old.len() - tail].text
    {
        (tied[new.len() - tail], free[old.len() - tail]) = (Some(old.len() - tail), false);
        tail += 1;
    }
    for (i, todo) in new.iter().enumerate() {
        if tied[i].is_none()
            && let Some(j) = (0..old.len()).find(|j| free[*j] && old[*j].text == todo.text)
        {
            (tied[i], free[j]) = (Some(j), false);
        }
    }
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, todo) in new.iter().enumerate().filter(|(i, _)| tied[*i].is_none()) {
        for (j, was) in old.iter().enumerate().filter(|(j, _)| free[*j]) {
            let like = alike(&todo.text, &was.text);
            if like >= 0.4 {
                pairs.push((like, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    for (_, i, j) in pairs {
        if tied[i].is_none() && free[j] {
            (tied[i], free[j]) = (Some(j), false);
        }
    }
    // The same line of the page, with other words.
    for (i, todo) in new.iter().enumerate() {
        if tied[i].is_none()
            && !todo.text.is_empty()
            && let Some(j) = (0..old.len()).find(|j| free[*j] && old[*j].line == todo.line)
        {
            (tied[i], free[j]) = (Some(j), false);
        }
    }
    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    for (todo, tie) in new.iter().zip(tied) {
        if let Some(id) = tie.and_then(|j| old[j].id) {
            let line = &mut lines[todo.line];
            line.truncate(line.trim_end().len());
            line.push_str(&format!(" ^C{id}"));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(line: &str, marks: &LineMarks) -> String {
        let units: Vec<u16> = line.encode_utf16().collect();
        let kept = units
            .iter()
            .enumerate()
            .filter(|(i, _)| !marks.hide.iter().any(|(from, to)| (*from..*to).contains(i)));
        String::from_utf16(&kept.map(|(_, u)| *u).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn only_the_signs_of_markdown_are_hidden() {
        let page = "## Grö𝄞ße *3* mm\nSee [[A/Rib 3|the rib]] and **`x`**\n- [?] do [[B]]\n\
                    | a | **b** |\n|---|---|\n| 1 | |\n> [!note] Hot\n```\na*b*\n```";
        let shown: Vec<String> = page
            .split('\n')
            .zip(marks(page, true))
            .map(|(line, marks)| seen(line, &marks))
            .collect();
        assert_eq!(
            shown,
            [
                "Grö𝄞ße 3 mm",
                "See the rib and x",
                "- [?] do B",
                "ab",
                "",
                "1",
                "Hot",
                "",
                "a*b*",
                ""
            ]
        );
        let marks = marks(page, true);
        assert_eq!(marks[2].lead, Some((0, 6)));
        assert_eq!(marks[1].runs[0].link, Some(0));
        assert_eq!(marks[3].cells.len(), 2);
    }

    #[test]
    fn the_user_never_sees_a_marker_and_each_to_do_keeps_its_own() {
        let before =
            "- [ ] Make the rib 3 mm ^C1\n  thick\n- [x] Paint ^C2\nx ^C9\n- [ ] Paint ^C3";
        let shown = unmarked(before);
        assert_eq!(
            shown,
            "- [ ] Make the rib 3 mm\n  thick\n- [x] Paint\nx ^C9\n- [ ] Paint"
        );
        assert_eq!(tie_markers(before, &shown), before);
        assert_eq!(unmarked("\n\na"), "\n\na");
        // One rewritten, one gone, one new, another moved to the end.
        assert_eq!(
            tie_markers(
                "- [ ] Make the rib 3 mm ^C1\n- [ ] Paint it ^C2\n- [ ] Drill ^C3",
                "- [ ] New\n- [ ] Drill\n- [?] Make the ribs 4 mm"
            ),
            "- [ ] New\n- [ ] Drill ^C3\n- [?] Make the ribs 4 mm ^C1"
        );
        assert_eq!(tie_markers("- [ ] a ^C1", "- [ ] other"), "- [ ] other ^C1");
        assert_eq!(tie_markers("- [ ] a ^C1", "text"), "text");
    }
}
