// SPDX-License-Identifier: MIT
//! Tests of the DXF reader's dimensions (mitcad#4745): every kind of
//! `DIMENSION` and `ARC_DIMENSION`, their `*D` blocks, `Defpoints`, their
//! styles and overrides, kept through a save and a load; the 2D DXF
//! corpus's dimensions (`MITCAD_DXF2D_CORPUS`).

use std::path::PathBuf;

use super::tests::dxf;
use super::{read, read_file};
use crate::dimension::layout::value_of;
use crate::dimension::style::DimVars;
use crate::entity::{DimKind, Entity, EntityKind};
use crate::handle::Handle;
use crate::save::{SavedDrafting, load, save_inline};
use crate::space::Drafting;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn entity(d: &Drafting, handle: u64) -> Entity {
    let found = d.model.get(Handle(handle)).map(|e| (**e).clone());
    found.unwrap_or_else(|| panic!("no entity {handle:X}"))
}

const FILE: &str = "
0|SECTION|2|TABLES
0|TABLE|2|STYLE
0|STYLE|5|11|2|Standard|70|0|40|0|41|1|50|0|71|0|3|txt
0|ENDTAB
0|TABLE|2|DIMSTYLE
0|DIMSTYLE|105|13|2|Standard|70|0|40|1|41|2.5|42|0.625|140|2.5|271|2|78|8
0|DIMSTYLE|105|14|2|Tol|70|0|40|1|140|3.5|271|1|71|1|47|0.1|48|0.1
0|ENDTAB
0|ENDSEC
0|SECTION|2|BLOCKS
0|BLOCK|8|0|2|*D1|70|1|10|0|20|0|30|0
0|LINE|5|21|8|0|10|1|20|1|11|1|21|10
0|POINT|5|22|8|Defpoints|10|1|20|1|30|0
0|ENDBLK
0|ENDSEC
0|SECTION|2|ENTITIES
0|DIMENSION|5|A1|8|0|100|AcDbDimension|2|*D1|10|9|20|10|30|0|11|5|21|10.5|31|0|70|32
42|8|3|Standard|100|AcDbAlignedDimension|13|1|23|1|33|0|14|9|24|1|34|0|50|0
100|AcDbRotatedDimension
0|DIMENSION|5|A2|8|0|100|AcDbDimension|10|4|20|8|30|0|11|2|21|5|31|0|70|1
3|Standard|100|AcDbAlignedDimension|13|0|23|0|33|0|14|3|24|4|34|0
0|DIMENSION|5|A3|8|0|100|AcDbDimension|10|10|20|10|30|0|11|5|21|5|31|0|70|2
3|Standard|100|AcDb2LineAngularDimension|13|0|23|0|33|0|14|10|24|0|34|0
15|0|25|0|35|0|16|8|26|3|36|0
0|DIMENSION|5|A4|8|0|100|AcDbDimension|10|-2|20|0|30|0|11|4|21|0|31|0|70|163
3|Standard|100|AcDbDiametricDimension|15|2|25|0|35|0|40|0
0|DIMENSION|5|A5|8|0|100|AcDbDimension|10|0|20|0|30|0|11|3|21|0|31|0|70|36|1|4X <>
3|Standard|100|AcDbRadialDimension|15|0.3125|25|0|35|0|40|0
0|DIMENSION|5|A6|8|0|100|AcDbDimension|10|7|20|7|30|0|11|10|21|5|31|0|70|5
3|Standard|100|AcDb3PointAngularDimension|13|0|23|10|33|0|14|10|24|0|34|0|15|0|25|0|35|0
0|DIMENSION|5|A7|8|0|100|AcDbDimension|10|0|20|0|30|0|11|7|21|12|31|0|70|102
3|Standard|100|AcDbOrdinateDimension|13|7|23|3|33|0|14|7|24|12|34|0
0|DIMENSION|5|A8|8|0|100|AcDbDimension|10|0|20|20|30|0|11|5|21|21|31|0|70|0|71|5
3|Tol|100|AcDbAlignedDimension|13|0|23|15|33|0|14|10|24|15|34|0|50|0
100|AcDbRotatedDimension
1001|ACAD|1000|DSTYLE|1002|{|1070|271|1070|3|1070|140|1040|5|1070|71|1070|0|1002|}
0|ARC_DIMENSION|5|A9|8|0|100|AcDbDimension|10|0|20|12|30|0|11|0|21|13|31|0|70|5
3|Standard|100|AcDbArcDimension|13|10|23|0|33|0|14|-10|24|0|34|0|15|0|25|0|35|0
70|0|71|0|40|0|41|3.141592653589793
0|ENDSEC
0|EOF";

#[test]
fn every_kind_of_dimension_is_read_with_its_block_style_and_overrides() {
    let read = read(&dxf(FILE)).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert!(read.not_read.is_empty(), "{:?}", read.not_read);
    assert_eq!(read.read.get("DIMENSION"), Some(&8));
    assert_eq!(read.read.get("ARC_DIMENSION"), Some(&1));
    let d = &read.drafting;
    let dim = |h: u64| match entity(d, h).kind {
        EntityKind::Dimension(x) => *x,
        other => panic!("{other:?}"),
    };

    // A rotated linear dimension with its block.
    let linear = dim(0xA1);
    assert_eq!(linear.kind, DimKind::Linear);
    let block = linear.block.expect("its block");
    assert_eq!(
        d.tables.blocks.get(block).map(|b| b.name.as_str()),
        Some("*D1")
    );
    assert_eq!(linear.p13, Some([1.0, 1.0]));
    assert_eq!(linear.measurement, Some(8.0));
    // Its defining points' layer is not plotted.
    let defpoints = d.tables.layers.by_name("Defpoints").expect("Defpoints");
    assert!(!defpoints.plot);

    assert_eq!(dim(0xA2).kind, DimKind::Aligned);
    let angular = dim(0xA3);
    assert_eq!(angular.kind, DimKind::Angular);
    assert_eq!(angular.p16, Some([8.0, 3.0]));
    let diameter = dim(0xA4);
    assert_eq!(diameter.kind, DimKind::Diameter);
    assert!(diameter.text_moved);
    let radius = dim(0xA5);
    assert_eq!(radius.kind, DimKind::Radius);
    assert_eq!(radius.text, "4X <>");
    assert_eq!(dim(0xA6).kind, DimKind::Angular3Point);
    let ordinate = dim(0xA7);
    assert_eq!(ordinate.kind, DimKind::Ordinate);
    assert!(ordinate.ordinate_x);
    // A group it does not use is kept.
    let toleranced = dim(0xA8);
    assert!(toleranced.extra.iter().any(|g| g.0 == 71 && g.1 == "5"));

    // Values as its style and overrides write them.
    let vars = |h: u64| DimVars::of_entity(d, &entity(d, h)).unwrap();
    let text = |h: u64| value_of(&entity(d, h), &vars(h)).unwrap();
    assert_eq!(text(0xA1).main, "8");
    assert_eq!(text(0xA2).main, "5");
    assert_eq!(text(0xA3).main, "45°");
    assert_eq!(text(0xA4).main, "Ø4");
    assert_eq!(text(0xA5).main, "4X R0.31");
    assert_eq!(text(0xA6).main, "90°");
    assert_eq!(text(0xA7).main, "7");
    // The override: three decimals, 5 high, no tolerance.
    let v = vars(0xA8);
    assert_eq!(v.decimals, 3);
    assert!(close(v.text_height, 5.0));
    assert!(!v.tolerance);
    assert_eq!(text(0xA8).main, "10");
    // The style's own tolerance where nothing overrides it.
    let tol = DimVars::of(d, toleranced.style, &Default::default());
    assert!(tol.tolerance && close(tol.plus, 0.1));

    match &entity(d, 0xA9).kind {
        EntityKind::ArcDimension(a) => {
            assert!(close(a.end_angle, std::f64::consts::PI));
            let v = value_of(&entity(d, 0xA9), &vars(0xA9)).unwrap();
            assert_eq!(v.main, "\u{2312}31.42");
        }
        other => panic!("{other:?}"),
    }

    // Kept through a save and a load.
    let text = serde_json::to_string(&save_inline(d)).unwrap();
    let saved: SavedDrafting = serde_json::from_str(&text).unwrap();
    assert!(load(&saved, None, None).unwrap() == *d);
}

/// A dimension without the points its kind needs is a defect, kept as the
/// file has it.
#[test]
fn a_dimension_without_its_points_is_a_defect() {
    let text = "0|SECTION|2|ENTITIES
        0|DIMENSION|5|B1|8|0|10|0|20|0|70|0
        0|DIMENSION|5|B2|8|0|10|0|20|0|70|7|13|0|23|0|14|1|24|0
        0|ENDSEC|0|EOF";
    let read = read(&dxf(text)).unwrap();
    assert_eq!(read.defects.len(), 2, "{:?}", read.defects);
    assert!(read.not_read.is_empty(), "{:?}", read.not_read);
    let d = &read.drafting;
    assert!(matches!(entity(d, 0xB1).kind, EntityKind::Unknown(_)));
}

/// A dimension's version (280, a file of R2010 or later, and every
/// dimension a `.dwg` of those gives) is written back as the first group
/// of its `AcDbDimension` part, where a reader looks for it: written
/// after the others, DWG TrueView discards the drawing.
#[test]
fn a_dimension_s_version_is_written_first_in_its_subclass() {
    let text = "0|SECTION|2|HEADER|9|$ACADVER|1|AC1032|0|ENDSEC
        0|SECTION|2|ENTITIES
        0|DIMENSION|5|C1|8|0|100|AcDbDimension|280|0|10|9|20|10|30|0|11|5|21|10.5|31|0
        70|0|71|5|3|Standard|100|AcDbAlignedDimension|13|1|23|1|33|0|14|9|24|1|34|0|50|0
        100|AcDbRotatedDimension
        0|ENDSEC|0|EOF";
    let first = read(&dxf(text)).unwrap();
    assert!(first.defects.is_empty(), "{:?}", first.defects);
    let bytes = super::write_bytes(&first.drafting, &super::WriteOptions::default());
    let written = String::from_utf8_lossy(&bytes).replace('\r', "");
    let lines: Vec<&str> = written.lines().map(str::trim).collect();
    let at = lines
        .iter()
        .position(|l| *l == "AcDbDimension")
        .unwrap_or_else(|| panic!("no AcDbDimension:\n{written}"));
    assert_eq!(&lines[at + 1..at + 3], ["280", "0"], "{written}");
    // Once in the dimension: its codes from there to its end.
    let codes: Vec<&str> = lines[at + 1..]
        .iter()
        .step_by(2)
        .take_while(|c| **c != "0")
        .copied()
        .collect();
    assert_eq!(
        codes.iter().filter(|c| **c == "280").count(),
        1,
        "{codes:?}"
    );
    // Read again, the same dimension.
    let again = read(&bytes).unwrap();
    assert_eq!(entity(&again.drafting, 0xC1), entity(&first.drafting, 0xC1));
}

/// A dimension style's groups each in their field: every value another than
/// the ISO style's the reader starts from, no two the same.
#[test]
fn a_dimension_style_s_groups_are_read_into_their_fields() {
    let text = "0|SECTION|2|TABLES
        0|TABLE|2|DIMSTYLE
        0|DIMSTYLE|105|13|2|Own|70|0|40|2|41|3|42|0.7|43|4|44|1.5|140|3.5|141|1.8|147|0.8
        77|0|78|12|271|5
        0|ENDTAB|0|ENDSEC|0|EOF";
    let read = read(&dxf(text)).unwrap();
    let own = read.drafting.tables.dim_styles.by_name("Own").expect("Own");
    assert_eq!(own.scale, 2.0);
    assert_eq!(own.arrow_size, 3.0);
    assert_eq!(own.extension_offset, 0.7);
    assert_eq!(own.baseline_spacing, 4.0);
    assert_eq!(own.extension_beyond, 1.5);
    assert_eq!(own.text_height, 3.5);
    assert_eq!(own.center_mark, 1.8);
    assert_eq!(own.text_gap, 0.8);
    assert_eq!(own.text_above, 0);
    assert_eq!(own.zeros, 12);
    assert_eq!(own.decimals, 5);
}

/// The corpus's dimensions are read, none refused: `sample-bracket.dxf`'s
/// six and `sample-floorplan.dxf`'s one. Skipped when the corpus is not
/// set.
#[test]
#[ignore = "needs the drawings of MITCAD_DXF2D_CORPUS (the ctest core.drafting-dxf2d)"]
fn the_corpus_dimensions_are_read() {
    let Some(root) = std::env::var_os("MITCAD_DXF2D_CORPUS") else {
        eprintln!("MITCAD_DXF2D_CORPUS is not set: the corpus's dimensions are skipped");
        return;
    };
    let root = PathBuf::from(root);
    for (name, count) in [("sample-bracket.dxf", 6), ("sample-floorplan.dxf", 1)] {
        let path = root.join(name);
        assert!(path.exists(), "{} is not in the corpus", path.display());
        let read = read_file(&path).unwrap();
        assert_eq!(read.read.get("DIMENSION"), Some(&count), "{name}");
        assert!(
            !read.not_read.keys().any(|k| k.contains("DIMENSION")),
            "{name}: {:?}",
            read.not_read
        );
        assert!(
            !read.defects.iter().any(|d| d.kind.contains("DIMENSION")),
            "{name}: {:?}",
            read.defects
        );
        // Each keeps its block and measures what its file says.
        for e in read.drafting.model.iter() {
            if let EntityKind::Dimension(dim) = &e.kind {
                assert!(dim.block.is_some(), "{name}: a dimension without its block");
                let measured = crate::dimension::value::measure(dim).unwrap();
                let file = dim.measurement.unwrap();
                assert!(
                    (measured - file).abs() < 1e-6 * file.abs().max(1.0),
                    "{name}: {measured} against the file's {file}"
                );
            }
        }
    }
}
