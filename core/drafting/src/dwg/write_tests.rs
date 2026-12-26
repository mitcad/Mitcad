// SPDX-License-Identifier: MIT
//! Tests of the DWG writer (mitcad#4877): a drawing written as a `.dwg`
//! and read back by the DWG reader, the oracle, is the same drawing: its
//! model space, its layouts' paper spaces with their viewports, its
//! tables and blocks; MitCad's constraints come back as they were, and
//! the format's constraint group a `.dwg` gave goes back as it was stored.

use std::collections::BTreeMap;

use mitcad_dwg::from_dxf::VERSIONS;
use mitcad_dwg::{Version, sample2d};

use super::probe_file_tests::keep;
use super::{DwgRead, default_version, read, write};
use crate::dxf::WriteOptions;
use crate::dxf::constraint_tests::{constrained, constraints_of};
use crate::space::Drafting;

/// What a file of a version leaves out of the test drawing's entities:
/// what the version has none of, and the kinds whose layout in it is not
/// checked (`mitcad_dwg::from_dxf::refused`, mitcad#4877). R2000 and
/// R2004 have the multileader as its older form, so it is not left out
/// there; an arc length dimension has no place in R2000 (mitcad#5131).
fn left_out_of(v: Version) -> &'static [&'static str] {
    match v {
        Version::R2000 | Version::R2004 => &["ACAD_TABLE"],
        Version::R2007 => &[],
        _ => &["ACAD_TABLE", "MULTILEADER"],
    }
}

/// A space's entities by DXF type, without those left out (`left`, what
/// `DwgWritten::left_out` names). The drawing written back is compared
/// with the drawing in the `.dwg`'s form (`in_dwg_form`,
/// `crate::dxf::in_version`).
fn kinds(d: &Drafting, left: &BTreeMap<String, usize>) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for e in d.model.iter() {
        let kind = e.kind.dxf_type();
        if !left.contains_key(kind) {
            *out.entry(kind).or_default() += 1;
        }
    }
    out
}

fn paper_kinds(d: &Drafting) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for (key, store) in &d.papers {
        for e in store.iter() {
            *out.entry(format!("{key} {}", e.kind.dxf_type()))
                .or_default() += 1;
        }
    }
    out
}

fn written_and_read(name: &str, d: &Drafting, v: Version) -> DwgRead {
    written_and_read_left(name, d, v).0
}

/// The drawing written and read again, with what the writing left out.
fn written_and_read_left(
    name: &str,
    d: &Drafting,
    v: Version,
) -> (DwgRead, BTreeMap<String, usize>) {
    let written =
        write(d, &WriteOptions::default(), Some(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
    assert_eq!(written.version, v);
    keep(name, d, v, &written.bytes);
    let back = read(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
    assert_eq!(back.version, v);
    assert_eq!(back.failed, 0, "{v}: {:?}", back.warnings);
    (back, written.left_out)
}

/// The test drawing read from a `.dwg` of each version, written in it and
/// read again: the same entities in the model space (as the version has
/// them, [`crate::dxf::in_version`]) and the paper spaces, the same tables
/// and blocks.
#[test]
fn the_2d_drawing_comes_back_in_every_version_written() {
    for v in VERSIONS {
        let first = read(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let d = &first.dxf.drafting;
        assert_eq!(default_version(d), v);
        let (back, left) = written_and_read_left("sample2d", d, v);
        let e = &back.dxf.drafting;
        assert!(back.dxf.defects.is_empty(), "{v}: {:?}", back.dxf.defects);
        for kind in ["ACAD_TABLE", "MULTILEADER"] {
            let expected = left_out_of(v).contains(&kind);
            assert_eq!(left.contains_key(kind), expected, "{v}: {kind}: {left:?}");
        }
        let (bare, _) = super::write::in_dwg_form(d, v);
        let (formed, _) = crate::dxf::in_version(&bare, v.id());
        assert_eq!(kinds(e, &left), kinds(&formed, &left), "{v}: {left:?}");
        assert_eq!(paper_kinds(e), paper_kinds(d), "{v}");
        assert_eq!(e.papers.len(), d.papers.len(), "{v}");
        for name in ["0", "Walls"] {
            assert_eq!(
                e.tables.layers.by_name(name).map(|l| (l.off, l.locked)),
                d.tables.layers.by_name(name).map(|l| (l.off, l.locked)),
                "{v}: the layer {name}"
            );
        }
        assert!(e.tables.blocks.by_name("Bolt").is_some(), "{v}");
        assert!(e.tables.linetypes.by_name("Dashed").is_some(), "{v}");
        // The base point, as the file has it (mitcad#5192).
        assert_eq!(crate::xref::base_point(d), [5.0, 6.0], "{v}");
        assert_eq!(crate::xref::base_point(e), [5.0, 6.0], "{v}");
        // Each entity of the model space by its own handle, of the same
        // type and on the same layer.
        for x in formed.model.iter() {
            let kind = x.kind.dxf_type();
            if left.contains_key(kind) {
                continue;
            }
            let Some(y) = e.model.get(x.handle) else {
                panic!("{v}: {kind} {} lost", x.handle.hex());
            };
            assert_eq!(y.kind.dxf_type(), kind, "{v}");
            assert_eq!(y.common.layer, x.common.layer, "{v}");
        }
    }
}

/// A drawing read from a `.dxf` of another version is written in R2000
/// unless a version is chosen.
#[test]
fn a_drawing_of_no_version_written_goes_as_r2000() {
    let d = constrained("AC1009");
    assert_eq!(default_version(&d), Version::R2000);
    let d = constrained("AC1027");
    assert_eq!(default_version(&d), Version::R2013);
}

/// MitCad's constraints come back as they were in every version: their
/// records under the named object dictionary.
#[test]
fn mitcad_s_constraints_come_back_in_every_version() {
    let d = constrained("AC1015");
    for v in VERSIONS {
        let back = written_and_read("constraints", &d, v);
        assert_eq!(
            constraints_of(&back.dxf.drafting),
            constraints_of(&d),
            "{v}: {:?}",
            back.dxf.warnings
        );
    }
}

/// The format's constraint group a `.dwg` gave is written back as stored,
/// under its class, in the drawing's own version: read again, it is the
/// same object; from R2010 into R2013 it goes as a proxy of its class, and
/// into another version it is left out, counted (mitcad#4877).
#[test]
fn the_format_s_constraint_group_goes_back_as_stored() {
    for v in [Version::R2000, Version::R2010, Version::R2018] {
        let first = read(&sample2d::drawing_with(v, "ACDBASSOC2DCONSTRAINTGROUP"))
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        let d = &first.dxf.drafting;
        let back = written_and_read("constraint-group", d, v);
        assert_eq!(back.kept.get("ACDBASSOC2DCONSTRAINTGROUP"), Some(&1), "{v}");
        let other = if v == Version::R2000 {
            Version::R2018
        } else {
            Version::R2000
        };
        let written = write(d, &WriteOptions::default(), Some(other)).unwrap();
        assert!(
            written
                .left_out
                .keys()
                .any(|k| k.starts_with("ACAD_PROXY_OBJECT (stored in")),
            "{v}: {:?}",
            written.left_out
        );
        let again = read(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.kept.get("ACAD_PROXY_OBJECT"), None, "{v}");
        if v != Version::R2010 {
            continue;
        }
        let (proxied, left) = written_and_read_left("constraint-group-proxy", d, Version::R2013);
        assert!(
            !left.keys().any(|k| k.starts_with("ACAD_PROXY_OBJECT")),
            "{left:?}"
        );
        assert_eq!(proxied.kept.get("ACAD_PROXY_OBJECT"), Some(&1));
    }
}

/// A region comes back with its loops from a file of every version
/// (mitcad#4877): its body's text in the entity up to R2010, its binary
/// form in the file's data storage from R2013 on; nothing left out. Kept
/// for a strict reader as `4877/regions-<version>`.
#[test]
fn a_region_comes_back_in_every_version() {
    use crate::entity::{EntityKind, HatchEdge};
    use crate::kinds::Region;
    use crate::region::RegionLoop;
    let square = |at: f64, side: f64| {
        let p = [
            [at, at],
            [at + side, at],
            [at + side, at + side],
            [at, at + side],
        ];
        RegionLoop {
            edges: (0..4)
                .map(|k| HatchEdge::Line {
                    start: p[k],
                    end: p[(k + 1) % 4],
                })
                .collect(),
        }
    };
    let mut d = Drafting::new();
    for (at, side) in [(0.0, 10.0), (50.0, 20.0)] {
        let common = d.new_common();
        let region = Region::of_loops(vec![square(at, side)]);
        d.add(
            &crate::space::SpaceId::Model,
            common,
            EntityKind::Region(region),
        )
        .unwrap();
    }
    let areas = |d: &Drafting| -> Vec<(u64, f64)> {
        d.model
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Region(r) => {
                    let area: f64 = r.loops.iter().map(crate::region::loop_area).sum();
                    Some((e.handle.0, (area * 1e6).round() / 1e6))
                }
                _ => None,
            })
            .collect()
    };
    assert_eq!(areas(&d).len(), 2);
    for v in VERSIONS {
        let (back, left) = written_and_read_left("regions", &d, v);
        assert!(!left.contains_key("REGION"), "{v}: {left:?}");
        assert!(back.three_d.is_empty(), "{v}: {:?}", back.three_d);
        assert_eq!(back.plane_entities, 2, "{v}");
        assert_eq!(areas(&back.dxf.drafting), areas(&d), "{v}");
    }
}

/// R13 and R14 are not written.
#[test]
fn r13_and_r14_are_refused() {
    let d = constrained("AC1015");
    for v in [Version::R13, Version::R14] {
        assert!(write(&d, &WriteOptions::default(), Some(v)).is_err());
    }
}

/// The drawing's tables by handle, without the groups kept as the file had
/// them (`extra`, the writer's own again).
fn tables(d: &Drafting) -> Vec<(u64, crate::kinds::TableEntity)> {
    let mut out = Vec::new();
    for e in d.model.iter() {
        if let crate::entity::EntityKind::Table(t) = &e.kind {
            let mut t = (**t).clone();
            t.extra.clear();
            out.push((e.handle.0, t));
        }
    }
    out
}

/// The drawing's table styles by name, without their kept groups and the
/// color of a fill not shown (R2010 on stores none).
fn table_styles(d: &Drafting) -> Vec<crate::styles::TableStyle> {
    d.tables
        .table_styles
        .iter()
        .map(|s| {
            let mut s = s.clone();
            s.extra.clear();
            for cell in s.cells.iter_mut().filter(|c| !c.filled) {
                cell.fill_color = Default::default();
            }
            s
        })
        .collect()
}

/// The drawing's own objects of a type: their handles and their groups'
/// texts (`1`, `2`, `301`; the evaluator, code and value's text of a
/// field).
fn objects(d: &Drafting, kind: &str) -> Vec<(u64, Vec<String>)> {
    d.objects
        .iter()
        .filter(|o| o.kind == kind)
        .map(|o| {
            let texts = o
                .groups
                .iter()
                .filter(|g| matches!(g.0, 1 | 2 | 301))
                .map(|g| g.1.clone())
                .collect();
            (o.handle.0, texts)
        })
        .collect()
}

/// The drawing's tables in one read back from a file of `v`: the same in
/// R2007, none and counted in the other versions.
fn table_came_back(e: &Drafting, d: &Drafting, left: &BTreeMap<String, usize>, v: Version) {
    if v == Version::R2007 {
        assert!(!left.contains_key("ACAD_TABLE"), "{v}: {left:?}");
        assert_eq!(tables(e), tables(d), "{v}");
    } else {
        assert!(left.contains_key("ACAD_TABLE"), "{v}: {left:?}");
        assert!(tables(e).is_empty(), "{v}");
    }
}

/// Tables, their styles, fields and the field list (mitcad#4877): the
/// table styles come back from R2004 on, the table with its rows, columns
/// and cells from R2007 (the other versions leave it out, counted,
/// [`mitcad_dwg::from_dxf::refused`]); R2007's fields and field list
/// come back from R2004 on, a left-out table's cell's gone with it
/// (mitcad#6524), R2000 leaves them all out (its version has none).
/// Kept for a strict reader as `4877/tables-<version>` and
/// `4877/table-fields-<version>`.
#[test]
fn tables_and_fields_come_back() {
    for v in VERSIONS {
        let first = read(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let d = &first.dxf.drafting;
        assert!(!tables(d).is_empty(), "{v}");
        let (back, left) = written_and_read_left("tables", d, v);
        let e = &back.dxf.drafting;
        assert_eq!(back.kept.get("ACAD_TABLE"), None, "{v}");
        table_came_back(e, d, &left, v);
        if v >= Version::R2004 {
            assert!(!left.contains_key("TABLESTYLE"), "{v}: {left:?}");
            assert_eq!(table_styles(e), table_styles(d), "{v}");
        } else {
            assert!(left.contains_key("TABLESTYLE"), "{v}: {left:?}");
        }
    }
    let first = read(&sample2d::drawing(Version::R2007)).unwrap();
    let d = &first.dxf.drafting;
    assert_eq!(objects(d, "FIELD").len(), 4);
    for v in VERSIONS {
        let (back, left) = written_and_read_left("table-fields", d, v);
        let e = &back.dxf.drafting;
        assert_eq!(back.kept.get("FIELD"), None, "{v}");
        table_came_back(e, d, &left, v);
        if v == Version::R2000 {
            assert!(objects(e, "FIELD").is_empty(), "{v}");
            continue;
        }
        assert_eq!(table_styles(e), table_styles(d), "{v}");
        let mut fields = objects(d, "FIELD");
        if mitcad_dwg::from_dxf::refused("ACAD_TABLE", v) {
            use sample2d::handles::{CELL_FIELD, CELL_FIELD_VALUE};
            fields.retain(|(h, _)| ![CELL_FIELD, CELL_FIELD_VALUE].contains(h));
            assert_eq!(left.get("FIELD"), Some(&2), "{v}: {left:?}");
        }
        assert_eq!(objects(e, "FIELD"), fields, "{v}");
        assert_eq!(objects(e, "FIELDLIST").len(), 1, "{v}");
    }
}
