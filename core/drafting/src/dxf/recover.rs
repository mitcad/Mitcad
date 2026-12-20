// SPDX-License-Identifier: MIT
//! A damaged DXF file's groups mended (Recover, mitcad#5229) before the
//! reader reads them:
//!
//! - lines that are no group (no group code, a code out of range, a code
//!   without its value) are skipped; after one, reading goes on at the
//!   next `0` line followed by a word (the next record);
//! - a section, table or block that breaks off (the next one starts, the
//!   file ends) is closed where it breaks; the entry the file's end cut
//!   off is left out;
//! - groups outside any section, and ends with nothing to end, are left
//!   out;
//! - a missing header or tables section, and a missing `EOF`, are made.
//!
//! What was mended is counted by kind ([`Mended`]); where each fault is
//! goes to `details`, for the log and the agents' answer.

use mitcad_dxf::{Pair, tokenize};

/// What was mended in a file's groups, counted by kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mended {
    /// Lines that are no group, skipped.
    pub lines_skipped: usize,
    /// Sections closed where they broke off.
    pub sections_closed: usize,
    /// Tables closed where they broke off.
    pub tables_closed: usize,
    /// Blocks closed where they broke off.
    pub blocks_closed: usize,
    /// Entries (entities, table entries, objects) cut off by the file's
    /// end, left out.
    pub entries_cut: usize,
    /// Groups outside any section, and ends with nothing to end, left out.
    pub groups_left_out: usize,
    /// Sections the file lacks, made (empty): their names.
    pub sections_made: Vec<String>,
    /// The file's `EOF` was missing and is made.
    pub end_made: bool,
    /// Where each fault is, for the log and the agents' answer.
    pub details: Vec<String>,
}

impl Mended {
    fn note(&mut self, text: String) {
        if self.details.len() < 200 {
            self.details.push(text);
        }
    }
}

/// The groups of a damaged ASCII DXF file as far as they can be read, and
/// what was mended. Refused when no group can be read at all, or when the
/// file is a binary DXF.
pub fn mend(bytes: &[u8]) -> Result<(Vec<Pair>, Mended), String> {
    if bytes.get(7..22) == Some(b" Binary DXF\r\n\x1a\x00".as_slice()) {
        return Err("binary DXF is not supported; save the file as ASCII DXF".to_owned());
    }
    let mut mended = Mended::default();
    let pairs = groups(bytes, &mut mended)?;
    if pairs.is_empty() {
        return Err("none of its lines are DXF groups".to_owned());
    }
    let pairs = structure(pairs, &mut mended);
    Ok((pairs, mended))
}

/// The line's text trimmed of ASCII white space.
fn trimmed(line: &[u8]) -> &[u8] {
    line.trim_ascii()
}

/// A group code: a whole number the format gives codes (-5 to 1071).
fn group_code(line: &[u8]) -> Option<i32> {
    let text = std::str::from_utf8(trimmed(line)).ok()?;
    let code: i32 = text.parse().ok()?;
    (-5..=1071).contains(&code).then_some(code)
}

/// A record's name: a word of capitals, digits and underscores starting
/// with a capital (`LINE`, `ENDSEC`, `ACDBDICTIONARYWDFLT`).
fn is_word(line: &[u8]) -> bool {
    let t = trimmed(line);
    t.first().is_some_and(u8::is_ascii_alphabetic) && t.iter().all(word_byte)
}

fn word_byte(b: &u8) -> bool {
    b.is_ascii_alphanumeric() || *b == b'_'
}

/// The file's lines read as groups, lines that are none skipped: the
/// groups found put on lines of their own and read by the DXF reader's
/// tokenizer, each one's line set back to its line in the file.
fn groups(bytes: &[u8], mended: &mut Mended) -> Result<Vec<Pair>, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let lines: Vec<&[u8]> = bytes
        .split(|&b| b == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .collect();
    // The last lines are blank when the file ends with line breaks.
    let mut used = lines.len();
    while used > 0 && trimmed(lines[used - 1]).is_empty() {
        used -= 1;
    }
    let mut clean: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut origin: Vec<usize> = Vec::new();
    let mut lost = false;
    let mut first_lost = None;
    let mut i = 0;
    while i < used {
        let code = group_code(lines[i]);
        let value = lines.get(i + 1).filter(|_| i + 1 < used);
        let found = match (code, value) {
            (Some(0), Some(value)) => !lost || is_word(value),
            (Some(_), Some(_)) => !lost,
            _ => false,
        };
        if !found {
            if !lost {
                first_lost = Some(i + 1);
            }
            lost = true;
            mended.lines_skipped += 1;
            i += 1;
            continue;
        }
        if lost {
            if let Some(from) = first_lost.take() {
                mended.note(format!("lines {from} to {i} are no groups: skipped"));
            }
            lost = false;
        }
        clean.extend_from_slice(trimmed(lines[i]));
        clean.push(b'\n');
        clean.extend_from_slice(lines[i + 1]);
        clean.push(b'\n');
        origin.push(i + 1);
        i += 2;
    }
    if let Some(from) = first_lost {
        mended.note(format!("lines {from} to {used} are no groups: skipped"));
    }
    let mut pairs = tokenize(&clean).map_err(|e| e.to_string())?;
    for pair in &mut pairs {
        // The k-th group's code is on line 2k + 1 of the clean text.
        if let Some(&line) = origin.get(pair.line / 2) {
            pair.line = line;
        }
    }
    Ok(pairs)
}

fn group(code: i32, value: &str, line: usize) -> Pair {
    Pair {
        code,
        value: value.to_owned(),
        line,
    }
}

/// Where the mending is in the file's structure.
#[derive(Default)]
struct Open {
    /// The open section's name.
    section: Option<String>,
    table: bool,
    block: bool,
    /// The index (in the output) of the open section's last record's
    /// code-0 group, and whether that record is an entry (not a table's or
    /// a block's start or end).
    last_record: Option<(usize, bool)>,
}

/// Sections, tables and blocks closed where they break off, groups outside
/// any section left out, the missing sections and `EOF` made.
fn structure(pairs: Vec<Pair>, mended: &mut Mended) -> Vec<Pair> {
    let mut out: Vec<Pair> = Vec::with_capacity(pairs.len() + 8);
    let mut open = Open::default();
    let mut names: Vec<String> = Vec::new();
    let mut ended = false;
    let mut i = 0;
    while i < pairs.len() {
        let p = &pairs[i];
        let line = p.line;
        if p.is(0, "EOF") {
            close(&mut out, &mut open, line, mended, End::BrokeOff);
            out.push(group(0, "EOF", line));
            ended = true;
            break;
        }
        if p.is(0, "SECTION") {
            close(&mut out, &mut open, line, mended, End::BrokeOff);
            match pairs.get(i + 1).filter(|n| n.code == 2) {
                Some(name) => {
                    let name = name.value.trim().to_ascii_uppercase();
                    out.push(group(0, "SECTION", line));
                    out.push(group(2, &name, pairs[i + 1].line));
                    names.push(name.clone());
                    open.section = Some(name);
                    i += 2;
                }
                None => {
                    mended.groups_left_out += 1;
                    mended.note(format!("line {line}: a section without a name left out"));
                    i += 1;
                }
            }
            continue;
        }
        let Some(section) = open.section.clone() else {
            // Outside any section.
            mended.groups_left_out += 1;
            if p.code == 0 {
                mended.note(format!(
                    "line {line}: {} outside any section left out",
                    p.value
                ));
            }
            i += 1;
            continue;
        };
        if p.is(0, "ENDSEC") {
            close(&mut out, &mut open, line, mended, End::Marked);
            i += 1;
            continue;
        }
        if p.code == 0 {
            let kind = p.value.trim().to_ascii_uppercase();
            let mut entry = true;
            match (section.as_str(), kind.as_str()) {
                ("TABLES", "TABLE") => {
                    if open.table {
                        end_table(&mut out, &mut open, line, mended);
                    }
                    open.table = true;
                    entry = false;
                }
                ("TABLES", "ENDTAB") => {
                    if !open.table {
                        mended.groups_left_out += skip_record(&pairs, &mut i);
                        mended.note(format!("line {line}: an ENDTAB with no table left out"));
                        continue;
                    }
                    open.table = false;
                    entry = false;
                }
                ("BLOCKS", "BLOCK") => {
                    if open.block {
                        end_block(&mut out, &mut open, line, mended);
                    }
                    open.block = true;
                    entry = false;
                }
                ("BLOCKS", "ENDBLK") => {
                    if !open.block {
                        mended.groups_left_out += skip_record(&pairs, &mut i);
                        mended.note(format!("line {line}: an ENDBLK with no block left out"));
                        continue;
                    }
                    open.block = false;
                    entry = false;
                }
                _ => {}
            }
            open.last_record = Some((out.len(), entry));
        }
        out.push(group(p.code, &p.value, line));
        i += 1;
    }
    if !ended {
        let line = out.last().map_or(0, |p| p.line);
        close(&mut out, &mut open, line, mended, End::Cut);
    }
    // The sections the reader needs, made empty where missing: the header
    // first, the tables after it.
    let line = out.first().map_or(0, |p| p.line);
    let mut made: Vec<Pair> = Vec::new();
    for name in ["HEADER", "TABLES"] {
        if !names.iter().any(|n| n == name) {
            made.push(group(0, "SECTION", line));
            made.push(group(2, name, line));
            made.push(group(0, "ENDSEC", line));
            mended.sections_made.push(name.to_owned());
        }
    }
    if !made.is_empty() {
        // The tables after the header when the file has one.
        let header_end = out.iter().position(|p| p.is(0, "ENDSEC"));
        let at = match header_end {
            Some(e) if names.first().is_some_and(|n| n == "HEADER") => e + 1,
            _ => 0,
        };
        let tail = out.split_off(at);
        out.extend(made);
        out.extend(tail);
    }
    if !ended {
        let line = out.last().map_or(0, |p| p.line);
        out.push(group(0, "EOF", line));
        mended.end_made = true;
        mended.note("the file has no EOF: it is made".to_owned());
    }
    out
}

/// Skips the record at `*i` (its code-0 group and the groups after it):
/// how many groups were skipped.
fn skip_record(pairs: &[Pair], i: &mut usize) -> usize {
    let start = *i;
    *i += 1;
    while *i < pairs.len() && pairs[*i].code != 0 {
        *i += 1;
    }
    *i - start
}

fn end_table(out: &mut Vec<Pair>, open: &mut Open, line: usize, mended: &mut Mended) {
    out.push(group(0, "ENDTAB", line));
    open.table = false;
    mended.tables_closed += 1;
    mended.note(format!("line {line}: a table broke off: closed"));
}

fn end_block(out: &mut Vec<Pair>, open: &mut Open, line: usize, mended: &mut Mended) {
    out.push(group(0, "ENDBLK", line));
    out.push(group(8, "0", line));
    open.block = false;
    mended.blocks_closed += 1;
    mended.note(format!("line {line}: a block broke off: closed"));
}

/// How a section ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// By its `ENDSEC`.
    Marked,
    /// The next section or the `EOF` starts.
    BrokeOff,
    /// The file ends.
    Cut,
}

/// Closes the open section, its open table or block first. When the file
/// ends with no end of it, its last entry, cut off, is left out.
fn close(out: &mut Vec<Pair>, open: &mut Open, line: usize, mended: &mut Mended, end: End) {
    let Some(section) = open.section.take() else {
        return;
    };
    if end == End::Cut
        && let Some((start, true)) = open.last_record
        && start < out.len()
    {
        out.truncate(start);
        mended.entries_cut += 1;
        mended.note(format!(
            "line {line}: the last entry of {section} is cut short: left out"
        ));
    }
    if open.table {
        end_table(out, open, line, mended);
    }
    if open.block {
        end_block(out, open, line, mended);
    }
    if end != End::Marked {
        mended.sections_closed += 1;
        mended.note(format!(
            "line {line}: the section {section} broke off: closed"
        ));
    }
    out.push(group(0, "ENDSEC", line));
    open.last_record = None;
}
