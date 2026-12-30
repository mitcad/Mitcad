// SPDX-License-Identifier: MIT
//! Where the reference names each query, command and feature type
//! (mitcad#7436), read once: the reference is some 8 MB and names over a
//! thousand of them, and a lookup that read it from end to end took longer
//! with each section added. Only what [`is_name`] takes is here; a lookup
//! of another text reads the lines ([`Reference::scan_rows`],
//! [`Reference::scan_naming`]).

use std::collections::HashMap;

use super::{BlockKind, Reference, first_cell, is_name, listed, normal};

/// The kinds a table's row and an example's key are of, in the order of
/// [`kind_index`].
const KINDS: [&str; 2] = ["query", "command"];

/// The place of `query` or `command` in a pair.
fn kind_index(kind: &str) -> usize {
    usize::from(kind != KINDS[0])
}

/// A table row that has a name in its first cell.
struct Row {
    /// The line of its table's header.
    header: usize,
    line: usize,
    /// Whether it is the name's row as a query's and as a command's.
    kinds: [bool; 2],
}

/// Where one name is: lines of the reference and indices of its blocks,
/// each in order.
#[derive(Default)]
struct Places {
    rows: Vec<Row>,
    /// The prose and tables with it in backticks.
    ticked: Vec<usize>,
    /// The prose and tables with it in quotes.
    quoted: Vec<usize>,
    /// The code with it as the value of each kind's key.
    keyed: [Vec<usize>; 2],
    /// The prose and tables with it as the value of each kind's key.
    shown: [Vec<usize>; 2],
    /// The first line of code that defines a feature of this type.
    defined: Option<usize>,
}

/// The names of a reference.
#[derive(Default)]
pub(super) struct Names {
    places: HashMap<String, Places>,
    /// The headings that list each name, by their indices.
    listing: HashMap<String, Vec<usize>>,
}

/// The texts between a mark and the next one in a line.
fn between(line: &str, mark: char) -> impl Iterator<Item = &str> {
    let mut parts = line.split(mark).skip(1).peekable();
    std::iter::from_fn(move || {
        let part = parts.next()?;
        // After the last mark the text is open.
        parts.peek().is_some().then_some(part)
    })
}

/// The strings a line gives as the values of a JSON key: `"key": "value"`
/// or `"key":"value"`; `key` with its quotes and colon.
fn values<'a>(line: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    line.split(key).skip(1).filter_map(|rest| {
        let value = rest.strip_prefix(' ').unwrap_or(rest).strip_prefix('"')?;
        value.split_once('"').map(|(value, _)| value)
    })
}

/// Adds a block once.
fn add(blocks: &mut Vec<usize>, block: usize) {
    if blocks.last() != Some(&block) {
        blocks.push(block);
    }
}

impl Names {
    pub(super) fn of(reference: &Reference) -> Self {
        let mut names = Self::default();
        names.read_headings(reference);
        names.read_rows(reference);
        names.read_blocks(reference);
        names.read_definitions(reference);
        names
    }

    fn at(&mut self, name: &str) -> &mut Places {
        self.places.entry(name.to_owned()).or_default()
    }

    fn read_headings(&mut self, reference: &Reference) {
        for (i, heading) in reference.headings.iter().enumerate() {
            if heading.level < 2 {
                continue;
            }
            for name in listed(&heading.title) {
                add(self.listing.entry(name).or_default(), i);
            }
        }
    }

    fn read_rows(&mut self, reference: &Reference) {
        for table in reference.tables() {
            let header = normal(first_cell(&reference.lines[table.start]));
            let of_kind = KINDS.map(|kind| header.contains(kind));
            for line in table.start + 2..table.end {
                let cell = first_cell(&reference.lines[line]);
                if of_kind.contains(&true) {
                    for token in cell.split('`').skip(1).step_by(2).map(str::trim) {
                        self.add_row(token, table.start, line, of_kind);
                    }
                }
                let cell = normal(cell);
                for kind in KINDS {
                    if let Some(name) = cell
                        .strip_prefix(kind)
                        .and_then(|rest| rest.strip_prefix(' '))
                    {
                        self.add_row(name, table.start, line, KINDS.map(|of| of == kind));
                    }
                }
            }
        }
    }

    fn add_row(&mut self, name: &str, header: usize, line: usize, kinds: [bool; 2]) {
        if !is_name(name) {
            return;
        }
        let rows = &mut self.at(name).rows;
        match rows.last_mut() {
            Some(row) if row.line == line => {
                for (known, more) in row.kinds.iter_mut().zip(kinds) {
                    *known |= more;
                }
            }
            _ => rows.push(Row {
                header,
                line,
                kinds,
            }),
        }
    }

    fn read_blocks(&mut self, reference: &Reference) {
        let keys = KINDS.map(|kind| format!("\"{}\":", Reference::key(kind)));
        for (i, block) in reference.blocks.iter().enumerate() {
            let code = block.kind == BlockKind::Code;
            for line in &reference.lines[block.lines.clone()] {
                for (kind, key) in keys.iter().enumerate() {
                    for name in values(line, key).filter(|name| is_name(name)) {
                        let places = self.at(name);
                        let blocks = if code {
                            &mut places.keyed
                        } else {
                            &mut places.shown
                        };
                        add(&mut blocks[kind], i);
                    }
                }
                if code {
                    continue;
                }
                for name in between(line, '`').filter(|name| is_name(name)) {
                    add(&mut self.at(name).ticked, i);
                }
                for name in between(line, '"').filter(|name| is_name(name)) {
                    add(&mut self.at(name).quoted, i);
                }
            }
        }
    }

    fn read_definitions(&mut self, reference: &Reference) {
        for (i, line) in reference.lines.iter().enumerate() {
            if !reference.code[i] {
                continue;
            }
            for name in values(line, "\"type\":").filter(|name| is_name(name)) {
                self.at(name).defined.get_or_insert(i);
            }
        }
    }

    /// The indices of the headings that list a name (as [`normal`] gives
    /// it).
    pub(super) fn listing(&self, name: &str) -> &[usize] {
        self.listing.get(name).map_or(&[], Vec::as_slice)
    }

    /// [`Reference::row_lines`] of a name.
    pub(super) fn rows(&self, kind: &str, name: &str) -> Vec<(usize, Vec<usize>)> {
        let kind = kind_index(kind);
        let mut tables: Vec<(usize, Vec<usize>)> = Vec::new();
        for row in self
            .places
            .get(name)
            .into_iter()
            .flat_map(|places| &places.rows)
            .filter(|row| row.kinds[kind])
        {
            match tables.last_mut() {
                Some((header, rows)) if *header == row.header => rows.push(row.line),
                _ => tables.push((row.header, vec![row.line])),
            }
        }
        tables
    }

    /// [`Reference::naming`] of a name.
    pub(super) fn naming(&self, kind: &str, name: &str) -> Vec<usize> {
        let Some(places) = self.places.get(name) else {
            return Vec::new();
        };
        let kind = kind_index(kind);
        let named = in_order(&places.ticked, &places.keyed[kind]);
        if named.is_empty() {
            places.shown[kind].clone()
        } else {
            named
        }
    }

    /// The blocks that can hold an example of a query or a command: the
    /// code with it as its key's value and the prose with it in quotes.
    pub(super) fn examples(&self, kind: &str, name: &str) -> Vec<usize> {
        self.places.get(name).map_or_else(Vec::new, |places| {
            in_order(&places.quoted, &places.keyed[kind_index(kind)])
        })
    }

    /// The first line of code that defines a feature of the type.
    pub(super) fn defined(&self, name: &str) -> Option<usize> {
        self.places.get(name)?.defined
    }
}

/// The blocks of prose and those of code together, in order.
fn in_order(prose: &[usize], code: &[usize]) -> Vec<usize> {
    let mut blocks = [prose, code].concat();
    blocks.sort_unstable();
    blocks
}
