// SPDX-License-Identifier: MIT
//! Tables, table styles, fields and the field list written (mitcad#4877):
//! the 2D test drawing's ([`crate::sample2d`]) come back from the writer
//! with the same groups in every version that has them; R2007's fields
//! written in R2004 read in R2004's layout and come back from it; merged
//! and block cells come back in each table layout; R2000 leaves fields
//! out; a cell's and the whole table's overrides of their style and
//! borders, and a field's values of every type, come back.

use mitcad_dxf::Pair;

use super::*;
use crate::sample2d::{self, handles};
use crate::to_dxf::convert;

/// The tables' layouts: written too, though left out of a file
/// ([`refused`]), and no other unchecked layout.
fn write(pairs: &[Pair], options: &Options) -> Result<Written, DwgError> {
    let beyond = Beyond {
        tables: true,
        ..Beyond::default()
    };
    write_beyond(pairs, options, beyond)
}

fn options(v: Version, kept: Version) -> Options {
    Options {
        version: v,
        kept_version: Some(kept),
        time: Some(1_800_000_000.0),
    }
}

/// The records of the groups: each `0` group with the groups up to the
/// next one.
fn records(pairs: &[Pair]) -> Vec<(&str, &[Pair])> {
    let mut out = Vec::new();
    let mut start = 0;
    for k in 1..=pairs.len() {
        if k == pairs.len() || pairs[k].code == 0 {
            out.push((pairs[start].value.as_str(), &pairs[start + 1..k]));
            start = k;
        }
    }
    out
}

/// A record's handle (group 5 before its first subclass).
fn handle_of(groups: &[Pair]) -> Option<u64> {
    groups
        .iter()
        .take_while(|p| p.code != 100)
        .find(|p| p.code == 5)
        .map(|p| hex_handle(&p.value))
}

/// The record of a handle: its type and groups.
fn by_handle(pairs: &[Pair], handle: u64) -> Option<(&str, &[Pair])> {
    records(pairs)
        .into_iter()
        .find(|(_, g)| handle_of(g) == Some(handle))
}

/// The records of a type.
fn of_kind<'a>(pairs: &'a [Pair], kind: &str) -> Vec<&'a [Pair]> {
    records(pairs)
        .into_iter()
        .filter(|(k, _)| *k == kind)
        .map(|(_, g)| g)
        .collect()
}

fn values(groups: &[Pair], code: i32) -> Vec<&str> {
    groups
        .iter()
        .filter(|p| p.code == code)
        .map(|p| p.value.as_str())
        .collect()
}

/// Whether two groups' values are the same: texts equal, numbers equal to
/// a part in 10^9.
fn same_value(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
        _ => false,
    }
}

/// The first difference of two records' groups.
fn compare(a: &[Pair], b: &[Pair]) -> Result<(), String> {
    for (k, (x, y)) in a.iter().zip(b).enumerate() {
        if x.code != y.code || !same_value(&x.value, &y.value) {
            return Err(format!(
                "group {k}: {} {:?} against {} {:?}",
                x.code, x.value, y.code, y.value
            ));
        }
    }
    if a.len() != b.len() {
        return Err(format!("{} groups against {}", a.len(), b.len()));
    }
    Ok(())
}

/// The records of the kinds of this part, by handle, the same in `a` and
/// `b`.
fn same_records(a: &[Pair], b: &[Pair], kinds: &[&str], what: &str) {
    let mut n = 0;
    for (kind, groups) in records(a) {
        if !kinds.contains(&kind) {
            continue;
        }
        let h = handle_of(groups).unwrap_or_else(|| panic!("{what}: a {kind} without a handle"));
        let Some((k, theirs)) = by_handle(b, h) else {
            panic!("{what}: {kind} {h:X} did not come back");
        };
        assert_eq!(k, kind, "{what}: {h:X}");
        if let Err(e) = compare(groups, theirs) {
            panic!("{what}: {kind} {h:X}: {e}");
        }
        n += 1;
    }
    assert!(n > 0, "{what}: none of {kinds:?}");
}

const KINDS: [&str; 4] = ["ACAD_TABLE", "TABLESTYLE", "FIELD", "FIELDLIST"];

/// The test drawing's table and table style (and from R2007 its fields and
/// field list) are written in every version from R2004 and read back with
/// the same groups; none is kept as stored or left out. R2000 has no
/// tables: the table and its style are left out there.
#[test]
fn tables_and_fields_come_back_in_every_version() {
    let r2000 = convert(&sample2d::drawing(Version::R2000)).unwrap();
    let written = write(&r2000.pairs, &options(Version::R2000, Version::R2000)).unwrap();
    for kind in ["ACAD_TABLE", "TABLESTYLE"] {
        assert!(written.left_out.contains_key(kind), "{kind}");
    }
    for v in VERSIONS
        .into_iter()
        .filter(|v| super::table::written_in(*v))
    {
        let first = convert(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let written = write(&first.pairs, &options(v, v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        if v >= Version::R2007 {
            keep("table-field", v, &written.bytes);
        }
        for kind in KINDS {
            assert_eq!(written.left_out.get(kind), None, "{v}: {kind}");
        }
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        for kind in KINDS {
            assert_eq!(again.kept_raw.get(kind), None, "{v}: {kind}");
        }
        same_records(&first.pairs, &again.pairs, &KINDS, &v.to_string());
        let fields = of_kind(&again.pairs, "FIELD").len();
        assert_eq!(fields, if v >= Version::R2007 { 4 } else { 0 }, "{v}");
        // The field cell's text, as its field shows it.
        let (_, table) = by_handle(&again.pairs, handles::TABLE).unwrap();
        let texts = values(table, 1);
        let expected = if v >= Version::R2007 { "$378.00" } else { "B2" };
        assert_eq!(texts.last().copied(), Some(expected), "{v}");
    }
}

/// R2007's fields written in R2004 read in R2004's layout (its format, its
/// typed values' data type and data only): the four fields and their list
/// are the drawing's own objects again, with their evaluators, codes,
/// children, values and texts; the table keeps its field cell's text and
/// its first cell's override of its alignment; written in R2004 again they
/// come back the same. In R2000 the fields and the list are left out.
#[test]
fn fields_are_written_in_r2004() {
    let first = convert(&sample2d::drawing(Version::R2007)).unwrap();
    let options_2004 = options(Version::R2004, Version::R2007);
    let written = write(&first.pairs, &options_2004).unwrap();
    for kind in KINDS {
        assert_eq!(written.left_out.get(kind), None, "{kind}");
    }
    let r2004 = convert(&written.bytes).unwrap();
    assert_eq!(r2004.version, Version::R2004);
    assert_eq!(r2004.failed, 0, "{:?}", r2004.warnings);
    assert_eq!(r2004.kept_raw.get("FIELD"), None, "{:?}", r2004.warnings);
    assert_eq!(r2004.kept_raw.get("FIELDLIST"), None);
    assert_eq!(of_kind(&r2004.pairs, "FIELD").len(), 4);

    let (kind, text) = by_handle(&r2004.pairs, handles::TEXT_FIELD).unwrap();
    assert_eq!(kind, "FIELD");
    assert_eq!(values(text, 1)[0], "_text");
    assert_eq!(values(text, 2), vec!["%<\\_FldIdx 0>%"]);
    assert_eq!(values(text, 360), vec!["6E"]);
    assert_eq!(values(text, 6), vec!["ACFD_FIELDTEXT_CHECKSUM"]);
    let (_, var) = by_handle(&r2004.pairs, handles::TEXT_FIELD_VALUE).unwrap();
    assert_eq!(values(var, 1), vec!["AcVar", "Title", "Hello"]);
    assert_eq!(values(var, 301), vec!["Hello"]);
    let (_, expr) = by_handle(&r2004.pairs, handles::CELL_FIELD_VALUE).unwrap();
    assert_eq!(values(expr, 140), vec!["378"]);
    assert_eq!(values(expr, 301), vec!["$378.00"]);
    let (kind, list) = by_handle(&r2004.pairs, handles::FIELD_LIST).unwrap();
    assert_eq!(kind, "FIELDLIST");
    let ids = list
        .iter()
        .position(|p| p.code == 100 && p.value == "AcDbIdSet")
        .expect("its id set");
    assert_eq!(values(&list[ids..], 330), vec!["6D", "6E", "6F", "70"]);
    let (_, table) = by_handle(&r2004.pairs, handles::TABLE).unwrap();
    assert_eq!(values(table, 1).last().copied(), Some("$378.00"));
    assert_eq!(values(table, 170), vec!["5"]);

    // Written in R2004 again: the same.
    let again = write(&r2004.pairs, &options(Version::R2004, Version::R2004)).unwrap();
    let again = convert(&again.bytes).unwrap();
    assert_eq!(again.failed, 0, "{:?}", again.warnings);
    same_records(&r2004.pairs, &again.pairs, &KINDS, "R2004 again");

    // R2000 has no fields, nor tables.
    let r2000 = write(&first.pairs, &options(Version::R2000, Version::R2007)).unwrap();
    assert_eq!(r2000.left_out.get("FIELD"), Some(&4));
    assert_eq!(r2000.left_out.get("FIELDLIST"), Some(&1));
    assert_eq!(r2000.left_out.get("ACAD_TABLE"), Some(&1));
    let back = convert(&r2000.bytes).unwrap();
    assert_eq!(back.failed, 0, "{:?}", back.warnings);
    assert!(by_handle(&back.pairs, handles::TABLE).is_none());
}

/// The test drawing's groups with its table's cells changed by `change`
/// (each cell's groups from its 171, by its place).
fn with_cells(pairs: &[Pair], change: impl Fn(usize, &mut Vec<Pair>)) -> Vec<Pair> {
    let start = pairs
        .iter()
        .position(|p| p.code == 0 && p.value == "ACAD_TABLE")
        .expect("a table");
    let end = pairs[start + 1..]
        .iter()
        .position(|p| p.code == 0)
        .map_or(pairs.len(), |k| start + 1 + k);
    let record = &pairs[start..end];
    let first = record.iter().position(|p| p.code == 171).unwrap();
    let mut out: Vec<Pair> = pairs[..start].iter().map(copy).collect();
    out.extend(record[..first].iter().map(copy));
    let mut k = first;
    let mut n = 0;
    while k < record.len() {
        let next = record[k + 1..]
            .iter()
            .position(|p| p.code == 171)
            .map_or(record.len(), |p| k + 1 + p);
        let mut cell: Vec<Pair> = record[k..next].iter().map(copy).collect();
        change(n, &mut cell);
        out.extend(cell);
        n += 1;
        k = next;
    }
    out.extend(pairs[end..].iter().map(copy));
    out
}

fn pair(code: i32, value: &str) -> Pair {
    Pair {
        code,
        value: value.to_string(),
        line: 0,
    }
}

fn copy(p: &Pair) -> Pair {
    pair(p.code, &p.value)
}

fn set(cell: &mut [Pair], code: i32, value: &str) {
    if let Some(p) = cell.iter_mut().find(|p| p.code == code) {
        p.value = value.to_string();
    }
}

/// Cells of the table's groups after its 171s, by place.
fn cells(table: &[Pair]) -> Vec<Vec<Pair>> {
    let mut out: Vec<Vec<Pair>> = Vec::new();
    for p in table {
        if p.code == 171 {
            out.push(Vec::new());
        }
        if let Some(c) = out.last_mut() {
            c.push(copy(p));
        }
    }
    out
}

/// A table's first cell spanning two columns (its neighbour merged into
/// it) and a block cell (the block `Bolt` with its attribute's value)
/// come back in each table layout: as the cells store them before R2010,
/// as the merged range and the block content from R2010.
#[test]
fn merged_and_block_cells_come_back() {
    for v in VERSIONS.into_iter().filter(|v| *v >= Version::R2004) {
        let first = convert(&sample2d::drawing(v)).unwrap();
        let changed = with_cells(&first.pairs, |n, cell| match n {
            0 => set(cell, 175, "2"),
            1 => set(cell, 173, "1"),
            2 => {
                set(cell, 171, "2");
                cell.retain(|p| !matches!(p.code, 1 | 2 | 344));
                cell.extend([
                    pair(144, "1"),
                    pair(179, "1"),
                    pair(179, "1"),
                    pair(300, "M10"),
                    pair(340, "1A"),
                    pair(331, "22"),
                ]);
            }
            _ => {}
        });
        let written = write(&changed, &options(v, v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        keep("table-cells", v, &written.bytes);
        let back = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        assert_eq!(
            back.kept_raw.get("ACAD_TABLE"),
            None,
            "{v}: {:?}",
            back.warnings
        );
        let (_, table) = by_handle(&back.pairs, handles::TABLE).unwrap();
        let c = cells(table);
        assert_eq!(c.len(), 4, "{v}");
        assert_eq!(values(&c[0], 175), vec!["2"], "{v}");
        if v >= Version::R2010 {
            assert_eq!(values(&c[0], 176), vec!["1"], "{v}");
        }
        assert_eq!(values(&c[1], 173), vec!["1"], "{v}");
        assert_eq!(values(&c[2], 171), vec!["2"], "{v}");
        assert_eq!(values(&c[2], 340), vec!["1A"], "{v}");
        assert_eq!(values(&c[2], 331), vec!["22"], "{v}");
        assert_eq!(values(&c[2], 300), vec!["M10"], "{v}");
        assert_eq!(values(&c[2], 179), vec!["1", "1"], "{v}");
        assert!(values(&c[2], 1).is_empty(), "{v}");
    }
}

/// Keeps a file as a layout's probe ([`super::probe_file_tests`]):
/// `layout-<name>-<version>.dwg`, though a drawing's file may leave the
/// layout out.
fn keep(name: &str, v: Version, bytes: &[u8]) {
    super::probe_file_tests::keep(&format!("layout-{name}"), v, bytes);
}

/// The groups with a record's (by its handle) changed by `change` (its
/// groups after its `0`).
fn with_record(pairs: &[Pair], handle: u64, change: impl Fn(&mut Vec<Pair>)) -> Vec<Pair> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < pairs.len() {
        let end = pairs[k + 1..]
            .iter()
            .position(|p| p.code == 0)
            .map_or(pairs.len(), |p| k + 1 + p);
        out.push(copy(&pairs[k]));
        let mut groups: Vec<Pair> = pairs[k + 1..end].iter().map(copy).collect();
        if handle_of(&groups) == Some(handle) {
            change(&mut groups);
        }
        out.extend(groups);
        k = end;
    }
    out
}

/// The groups with those of a range replaced by others.
fn replace(g: &mut Vec<Pair>, range: std::ops::Range<usize>, by: Vec<Pair>) {
    let tail = g.split_off(range.end);
    g.truncate(range.start);
    g.extend(by);
    g.extend(tail);
}

/// The whole table's overrides of its style, every one set, and of its
/// borders' colors, line weights and visibility, each of the 18 set, as
/// the reader writes them.
fn table_override_groups() -> Vec<Pair> {
    let mut g = vec![
        pair(93, "8388605"),
        pair(280, "1"),
        pair(281, "1"),
        pair(70, "1"),
        pair(40, "1.5"),
        pair(41, "0.75"),
    ];
    for (code, values) in [
        (64, ["1", "2", "3"]),
        (283, ["1", "0", "1"]),
        (63, ["5", "6", "7"]),
        (170, ["1", "2", "3"]),
        (7, ["Standard"; 3]),
        (140, ["4", "5", "6"]),
    ] {
        for value in values {
            g.push(pair(code, value));
        }
    }
    g.push(pair(94, "262143"));
    for k in 0..18 {
        let code = [64, 65, 66, 63, 68, 69][k % 6];
        g.push(pair(code, &(k % 7 + 1).to_string()));
    }
    g.push(pair(95, "262143"));
    for k in 0..18 {
        g.push(pair(274 + k % 6, "25"));
    }
    g.push(pair(96, "262143"));
    for k in 0..18 {
        g.push(pair(284 + k % 6, "1"));
    }
    g
}

/// A cell's overrides of its style, every one set: alignment, fill, its
/// colors, text height, each border's color, line weight and visibility,
/// and its text style.
fn cell_override_groups() -> Vec<Pair> {
    let mut g = vec![
        pair(91, "262143"),
        pair(178, "0"),
        pair(170, "4"),
        pair(283, "1"),
        pair(63, "3"),
        pair(64, "4"),
        pair(140, "2.5"),
    ];
    for [c, w, s] in [
        [69, 279, 289],
        [65, 275, 285],
        [66, 276, 286],
        [68, 278, 288],
    ] {
        g.extend([pair(c, "2"), pair(w, "30"), pair(s, "1")]);
    }
    g.push(pair(7, "Standard"));
    g
}

/// The table's groups before its cells.
fn head_of(table: &[Pair]) -> &[Pair] {
    let first = table
        .iter()
        .position(|p| p.code == 171)
        .unwrap_or(table.len());
    &table[..first]
}

/// A cell's overrides of its style (its borders' and text style's too)
/// and the whole table's overrides of its style and borders: up to R2007
/// written and read back with every value, the cell's and the table's
/// text styles by name; written again, the same. From R2010 a cell's
/// content format holds its alignment, color, text style and height, and
/// its own cell style its fill and borders, read back as its overrides;
/// the whole table's overrides are not written, and the warnings say so.
/// Kept for a strict reader as `4877/layout-table-overrides-<version>`.
#[test]
fn cell_and_table_overrides_come_back() {
    for v in VERSIONS
        .into_iter()
        .filter(|v| super::table::written_in(*v))
    {
        let first = convert(&sample2d::drawing(v)).unwrap();
        let overridden = with_cells(&first.pairs, |n, cell| {
            if n == 1 {
                cell.extend(cell_override_groups());
            }
        });
        let changed = with_record(&overridden, handles::TABLE, |g| {
            let at = g.iter().position(|p| p.code == 93).expect("its 93");
            replace(g, at..at + 1, table_override_groups());
        });
        let written = write(&changed, &options(v, v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        keep("table-overrides", v, &written.bytes);
        assert_eq!(written.left_out.get("ACAD_TABLE"), None, "{v}");
        let back = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        assert_eq!(
            back.kept_raw.get("ACAD_TABLE"),
            None,
            "{v}: {:?}",
            back.warnings
        );
        let (_, table) = by_handle(&back.pairs, handles::TABLE).unwrap();
        let c = cells(table);
        for (code, want) in [
            (7, "Standard"),
            (91, "262143"),
            (170, "4"),
            (283, "1"),
            (63, "3"),
            (64, "4"),
            (140, "2.5"),
            (279, "30"),
            (288, "1"),
            (69, "2"),
        ] {
            assert_eq!(values(&c[1], code), vec![want], "{v}: {code}");
        }
        let head = head_of(table);
        if v < Version::R2010 {
            assert_eq!(values(head, 93), vec!["8388605"], "{v}");
            assert_eq!(values(head, 281), vec!["1"], "{v}");
            assert_eq!(values(head, 7), vec!["Standard"; 3], "{v}");
            assert_eq!(values(head, 140), vec!["4", "5", "6"], "{v}");
            for code in [94, 95, 96] {
                assert_eq!(values(head, code), vec!["262143"], "{v}: {code}");
            }
            assert_eq!(values(head, 274).len(), 3, "{v}");
        } else {
            assert_eq!(values(head, 93), vec!["0"], "{v}");
            assert!(
                written
                    .warnings
                    .iter()
                    .any(|w| w.contains("not written in R2010")),
                "{v}: {:?}",
                written.warnings
            );
        }
        // Written again: the same.
        let again = write(&back.pairs, &options(v, v)).unwrap();
        let again = convert(&again.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        same_records(&back.pairs, &again.pairs, &["ACAD_TABLE"], &v.to_string());
    }
}

/// The parts of a table's file told apart for a strict reader
/// (mitcad#6406), where a file leaves its table out: the drawing without
/// it (`4877/layout-table-none-<version>`), with a table of plain texts
/// (`layout-table-plain-…`), with its field's cell too
/// (`layout-table-field-…`; from R2007), with a merged and a block cell
/// (`layout-table-cells-…`), with overrides (`layout-table-overrides-…`).
/// The plain table reads back with its four texts and no field.
#[test]
fn a_plain_table_comes_back() {
    for v in VERSIONS
        .into_iter()
        .filter(|v| super::table::written_in(*v))
    {
        let first = convert(&sample2d::drawing(v)).unwrap();
        let none = super::write(&first.pairs, &options(v, v)).unwrap();
        if refused("ACAD_TABLE", v) {
            keep("table-none", v, &none.bytes);
        }
        let plain = plain_with(&first.pairs, &[]);
        let written = write(&plain, &options(v, v)).unwrap();
        keep("table-plain", v, &written.bytes);
        let back = convert(&written.bytes).unwrap();
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        assert_eq!(back.kept_raw.get("ACAD_TABLE"), None, "{v}");
        let (_, table) = by_handle(&back.pairs, handles::TABLE).unwrap();
        assert_eq!(values(table, 1), ["A1", "B1", "A2", "B2"], "{v}");
        assert!(values(table, 344).is_empty(), "{v}");
    }
}

/// The test drawing with a table of plain texts, its second cell with
/// these groups too.
fn plain_with(first: &[Pair], groups: &[Pair]) -> Vec<Pair> {
    with_cells(first, |n, cell| {
        cell.retain(|p| !matches!(p.code, 1 | 2 | 91 | 178 | 170 | 344));
        cell.push(pair(1, ["A1", "B1", "A2", "B2"][n]));
        if n == 1 {
            cell.extend(groups.iter().map(copy));
        }
    })
}

/// A cell's overrides of its style in parts, a file each (mitcad#6522): of
/// them the sample drawings' tables hold an alignment's only, so that the
/// others' layouts are the specification's, unchecked in R2007 too. Each
/// comes back alone, and is kept for a strict reader as
/// `4877/layout-table-overrides-<part>-<version>`; the whole table's
/// overrides, which R2010 has no place for, as `-whole-`.
#[test]
fn each_part_of_the_overrides_comes_back_alone() {
    let all = cell_override_groups();
    let borders = [69, 279, 289, 65, 275, 285, 66, 276, 286, 68, 278, 288];
    let parts: [(&str, &str, &[i32]); 4] = [
        ("alignment", "1", &[170]),
        ("fill", "6", &[283, 63]),
        ("text", "56", &[64, 140, 7]),
        ("borders", "262080", &borders),
    ];
    for v in VERSIONS
        .into_iter()
        .filter(|v| super::table::written_in(*v))
    {
        let first = convert(&sample2d::drawing(v)).unwrap();
        for (part, flags, codes) in parts {
            let what = format!("{v} {part}");
            let mut groups = vec![pair(91, flags), pair(178, "0")];
            groups.extend(all.iter().filter(|p| codes.contains(&p.code)).map(copy));
            let changed = plain_with(&first.pairs, &groups);
            let written = write(&changed, &options(v, v)).unwrap();
            keep(&format!("table-overrides-{part}"), v, &written.bytes);
            let back = convert(&written.bytes).unwrap();
            assert_eq!(back.failed, 0, "{what}: {:?}", back.warnings);
            assert_eq!(back.kept_raw.get("ACAD_TABLE"), None, "{what}");
            let (_, table) = by_handle(&back.pairs, handles::TABLE).unwrap();
            let c = cells(table);
            assert_eq!(values(&c[1], 91), [flags], "{what}");
            for code in [170, 283, 63, 64, 140, 7].into_iter().chain(borders) {
                let want: Vec<&str> = if codes.contains(&code) {
                    values(&all, code)
                } else {
                    Vec::new()
                };
                assert_eq!(values(&c[1], code), want, "{what}: {code}");
            }
        }
        if v >= Version::R2010 {
            continue;
        }
        let changed = with_record(&plain_with(&first.pairs, &[]), handles::TABLE, |g| {
            let at = g.iter().position(|p| p.code == 93).expect("its 93");
            replace(g, at..at + 1, table_override_groups());
        });
        let written = write(&changed, &options(v, v)).unwrap();
        keep("table-overrides-whole", v, &written.bytes);
        let back = convert(&written.bytes).unwrap();
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        let (_, table) = by_handle(&back.pairs, handles::TABLE).unwrap();
        assert_eq!(values(head_of(table), 93), ["8388605"], "{v}");
        assert!(cells(table).iter().all(|c| values(c, 91).is_empty()), "{v}");
    }
}

/// Every object of a file as stored (its bytes from its type on), by its
/// handle.
fn stored_objects(file: &[u8]) -> Vec<(u64, Vec<u8>)> {
    let (v, sections) = crate::container::read(file).unwrap();
    let classes = crate::classes::read(&sections.classes, v, sections.maintenance).unwrap();
    crate::objmap::read(&sections.handles)
        .unwrap()
        .into_iter()
        .map(|(h, at)| {
            let o = crate::to_dxf::frame::read(&sections.objects, at as usize, v, &classes);
            (h, o.unwrap().raw.to_vec())
        })
        .collect()
}

/// A table's record in the two places where the specification's text and
/// the writer differ (mitcad#6522), kept for a strict reader, for
/// information, beside the file that has it as the writer writes it: in
/// R2004 a cell's alignment override as a raw short
/// (`4877/specified-alignment-R2004` beside
/// `layout-table-overrides-alignment-R2004`), and from R2010 on the table
/// without its block reference's part (`specified-no-reference-<version>`
/// beside `layout-table-plain-<version>`). The files differ in the table's
/// record only, so which of the two opens tells which layout is right.
#[test]
fn a_table_as_the_specification_s_text_has_it_differs_in_its_record_only() {
    let alignment = [pair(91, "1"), pair(178, "0"), pair(170, "4")];
    let nothing: &[Pair] = &[];
    for v in VERSIONS
        .into_iter()
        .filter(|v| super::table::written_in(*v) && refused("ACAD_TABLE", *v))
    {
        let early = v < Version::R2010;
        let (name, groups) = if early {
            ("specified-alignment", &alignment[..])
        } else {
            ("specified-no-reference", nothing)
        };
        let first = convert(&sample2d::drawing(v)).unwrap();
        let pairs = plain_with(&first.pairs, groups);
        let ours = write(&pairs, &options(v, v)).unwrap();
        let beyond = Beyond {
            tables: true,
            raw_alignment: early,
            no_reference: !early,
            ..Beyond::default()
        };
        let theirs = write_beyond(&pairs, &options(v, v), beyond).unwrap();
        super::probe_file_tests::keep(name, v, &theirs.bytes);
        let (a, b) = (stored_objects(&ours.bytes), stored_objects(&theirs.bytes));
        let handles_of = |list: &[(u64, Vec<u8>)]| list.iter().map(|o| o.0).collect::<Vec<_>>();
        assert_eq!(handles_of(&a), handles_of(&b), "{v}");
        let differ: Vec<u64> = a
            .iter()
            .zip(&b)
            .filter(|(x, y)| x != y)
            .map(|(x, _)| x.0)
            .collect();
        assert_eq!(differ, [handles::TABLE], "{v}");
    }
}

/// A file kept for a table's layout has no other unchecked kind
/// (mitcad#6522): the test drawing's multileader is left out of it where
/// [`refused`] leaves it out, and what is kept as stored is there as
/// stored. The table is the one kind it has beyond a drawing's file, with
/// its cell's field and that field's child, which go with a table left out
/// (mitcad#6524).
#[test]
fn a_table_s_probe_has_no_other_unchecked_kind() {
    for v in VERSIONS
        .into_iter()
        .filter(|v| super::table::written_in(*v))
    {
        let first = convert(&sample2d::drawing(v)).unwrap();
        let mut own = super::write(&first.pairs, &options(v, v)).unwrap().left_out;
        own.remove("ACAD_TABLE");
        // The drawing has fields from R2007 on.
        let without = refused("ACAD_TABLE", v) && v >= Version::R2007;
        assert_eq!(own.remove("FIELD"), without.then_some(2), "{v}");
        let written = write(&first.pairs, &options(v, v)).unwrap();
        assert_eq!(written.left_out, own, "{v}");
        let left = refused("MULTILEADER", v) || !mleader::written_in(v);
        assert_eq!(own.contains_key("MULTILEADER"), left, "{v}");
    }
}

/// A field's cell in R2004 (mitcad#6406): its handle after the block's and
/// the style's, NULL for a cell of a text of its own, and no text beside
/// the field; read back with the field and the field's text.
#[test]
fn a_cell_of_r2004_names_its_field() {
    let v = Version::R2004;
    let first = convert(&sample2d::drawing(Version::R2007)).unwrap();
    let written = write(&first.pairs, &options(v, Version::R2007)).unwrap();
    let back = convert(&written.bytes).unwrap();
    assert_eq!(back.failed, 0, "{:?}", back.warnings);
    let (_, table) = by_handle(&back.pairs, handles::TABLE).unwrap();
    let field = format!("{:X}", handles::CELL_FIELD);
    let c = cells(table);
    let fields: Vec<Vec<&str>> = c.iter().map(|c| values(c, 344)).collect();
    let none: Vec<&str> = Vec::new();
    assert_eq!(fields, [none.clone(), none.clone(), none, vec![&*field]]);
    let texts: Vec<Vec<&str>> = c.iter().map(|c| values(c, 1)).collect();
    assert_eq!(texts, [["A1"], ["B1"], ["A2"], ["$378.00"]]);
}

/// A file a drawing gives has its table styles from R2004 on and its table
/// in R2007, the version whose tables are checked against the format's
/// own drawings; in the others the table is left out, counted and said
/// ([`refused`]).
#[test]
fn a_file_has_its_table_in_r2007_and_its_table_styles_from_r2004() {
    for v in VERSIONS {
        let first = convert(&sample2d::drawing(v)).unwrap();
        let written = super::write(&first.pairs, &options(v, v)).unwrap();
        let back = convert(&written.bytes).unwrap();
        assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
        let r2007 = v == Version::R2007;
        assert_eq!(written.left_out.contains_key("ACAD_TABLE"), !r2007, "{v}");
        assert_eq!(of_kind(&back.pairs, "ACAD_TABLE").len(), usize::from(r2007));
        let styles = v >= Version::R2004;
        assert_eq!(written.left_out.contains_key("TABLESTYLE"), !styles, "{v}");
        assert_eq!(!of_kind(&back.pairs, "TABLESTYLE").is_empty(), styles);
        let said = written.warnings.iter().any(|w| w.contains(REFUSED));
        assert_eq!(said, !r2007 && styles, "{v}: {:?}", written.warnings);
    }
}

/// A typed value of a field of this data type, its text shown `Shown`.
fn typed_value(data_type: i32) -> Vec<Pair> {
    let mut g = vec![pair(93, "0"), pair(90, &data_type.to_string())];
    match data_type {
        16 => g.extend([pair(10, "1.5"), pair(20, "2.5")]),
        32 => g.extend([pair(10, "1.5"), pair(20, "2.5"), pair(30, "3.5")]),
        128 | 256 => g.extend([pair(92, "4"), pair(310, "01020304")]),
        _ => g.push(pair(1, "General")),
    }
    g.extend([
        pair(94, "0"),
        pair(300, ""),
        pair(302, "Shown"),
        pair(304, "ACVALUE_END"),
    ]);
    g
}

/// A field's value of each data type the sample drawings' fields do not
/// hold (a 2D point, a 3D point, a buffer, a result buffer, a general
/// value) is written from R2004 and read back with its data; written
/// again, the same. It is the value of the text's field, which every
/// version has: the table's fields go with a table left out
/// (mitcad#6524), the only ones that do. Kept for a strict reader as
/// `4877/layout-field-<type>-<version>`, the file a drawing gives: its
/// table is in it in R2007 only, so that a refusal is about the field
/// (mitcad#6522).
#[test]
fn field_values_of_every_type_come_back() {
    let first = convert(&sample2d::drawing(Version::R2007)).unwrap();
    for data_type in [16, 32, 128, 256, 512] {
        let changed = with_record(&first.pairs, handles::TEXT_FIELD_VALUE, |g| {
            let at = g
                .iter()
                .position(|p| p.code == 7 && p.value == "ACFD_FIELD_VALUE")
                .expect("its value");
            let end = g[at..]
                .iter()
                .position(|p| p.code == 304)
                .map(|p| at + p)
                .expect("its value's end");
            replace(g, at + 1..end + 1, typed_value(data_type));
        });
        for v in VERSIONS.into_iter().filter(|v| *v >= Version::R2004) {
            let what = format!("{v} {data_type}");
            let written = super::write(&changed, &options(v, Version::R2007)).unwrap();
            keep(&format!("field-{data_type}"), v, &written.bytes);
            let the_table_s = refused("ACAD_TABLE", v).then_some(&2);
            assert_eq!(written.left_out.get("FIELD"), the_table_s, "{what}");
            let back = convert(&written.bytes).unwrap();
            assert_eq!(back.failed, 0, "{what}: {:?}", back.warnings);
            assert_eq!(
                back.kept_raw.get("FIELD"),
                None,
                "{what}: {:?}",
                back.warnings
            );
            let (_, field) = by_handle(&back.pairs, handles::TEXT_FIELD_VALUE).unwrap();
            assert!(
                values(field, 90).contains(&data_type.to_string().as_str()),
                "{what}"
            );
            match data_type {
                16 | 32 => assert_eq!(values(field, 20), vec!["2.5"], "{what}"),
                128 | 256 => assert_eq!(values(field, 310), vec!["01020304"], "{what}"),
                _ => assert!(values(field, 1).contains(&"General"), "{what}"),
            }
            let again = super::write(&back.pairs, &options(v, v)).unwrap();
            let again = convert(&again.bytes).unwrap();
            same_records(&back.pairs, &again.pairs, &["FIELD"], &what);
        }
    }
}
