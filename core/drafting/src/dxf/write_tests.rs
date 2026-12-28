// SPDX-License-Identifier: MIT
//! Tests of the drafting DXF writer (mitcad#4748): what the reader reads
//! written and read back the same: units and the header, the file's
//! handles, other applications' data and raw objects, the further kinds,
//! leaders, multileaders and tables with their styles, complex line
//! types, named UCSs with the paper space's and a viewport's UCS,
//! annotative objects at two scales with their context data, clockwise
//! hatch edges, layouts, a block written as a file, and the 2D DXF corpus
//! (`MITCAD_DXF2D_CORPUS`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::annotation_tests::FILE as ANNOTATION_FILE;
use super::fidelity_tests::{KEPT, KINDS};
use super::linetype_tests::gas_file;
use super::tests::{dxf, dxf_files, known_defects};
use super::{
    DxfRead, DxfVersion, LayoutOut, NEW_VERSION, ViewportOut, WriteOptions, read, regions_left_out,
    version, write, write_block, write_bytes,
};
use crate::annotation::{AnnoScale, Annotative, ScaleRep};
use crate::command::Ucs;
use crate::entity::{Boundary, Common, Entity, EntityKind, Hatch, HatchEdge, HatchLoop, Text};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::ucs::UcsSet;

/// Written with no layouts named, and read again.
fn again(d: &Drafting) -> DxfRead {
    let bytes = write_bytes(d, &WriteOptions::default());
    read(&bytes).unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
}

/// Every entity of the first drawing's model space is in the second's,
/// the same.
fn same_model(a: &Drafting, b: &Drafting) {
    assert_eq!(a.model.len(), b.model.len());
    for e in a.model.iter() {
        let other = b.model.get(e.handle).map(|x| (**x).clone());
        assert_eq!(other.as_ref(), Some(&**e), "{}", e.handle.hex());
    }
}

/// Written twice over, the same text: what was read back writes the
/// same again.
fn stable(d: &Drafting) {
    let first = again(d);
    let second = again(&first.drafting);
    let options = WriteOptions::default();
    assert_eq!(
        write(&first.drafting, &options),
        write(&second.drafting, &options)
    );
}

fn header_file(unit: i64, measurement: i64) -> Vec<u8> {
    dxf(&format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|{unit}
        9|$MEASUREMENT|70|{measurement}|9|$LTSCALE|40|2.5|9|$LUPREC|70|3
        9|$PROJECTNAME|1|kept as it is|0|ENDSEC
        0|SECTION|2|ENTITIES
        0|LINE|5|30|8|0|10|0|20|0|11|12.5|21|3
        0|CIRCLE|5|31|8|0|10|1.25|20|-2|40|0.75
        0|ENDSEC|0|EOF"
    ))
}

#[test]
fn inch_metre_and_unitless_drawings_keep_their_values_and_header() {
    for (unit, measurement) in [(1, 0), (6, 1), (0, 1)] {
        let first = read(&header_file(unit, measurement)).unwrap();
        // Saved and opened again first, as the app does.
        let json = serde_json::to_string(&crate::save::save_inline(&first.drafting)).unwrap();
        let saved: crate::save::SavedDrafting = serde_json::from_str(&json).unwrap();
        let opened = crate::save::load(&saved, None, None).unwrap();
        let second = again(&opened);
        assert_eq!(first.drafting.header, second.drafting.header, "unit {unit}");
        same_model(&first.drafting, &second.drafting);
    }
}

#[test]
fn handles_other_applications_data_and_raw_objects_are_written_back() {
    let first = read(&dxf(KEPT)).unwrap();
    let second = again(&first.drafting);
    let (a, b) = (&first.drafting, &second.drafting);
    same_model(a, b);
    assert_eq!(a.tables.layers, b.tables.layers);
    assert_eq!(a.tables.linetypes, b.tables.linetypes);
    assert_eq!(a.tables.text_styles, b.tables.text_styles);
    assert_eq!(a.tables.dim_styles, b.tables.dim_styles);
    assert_eq!(a.tables.blocks, b.tables.blocks);
    assert_eq!(a.tables.groups, b.tables.groups);
    // The file's classes, then those of the objects the writer made (the
    // plot style placeholder and the variables, mitcad#5033); a class
    // gains only the flags it lacked, after its own groups.
    assert!(b.tables.classes.len() >= a.tables.classes.len());
    for (x, y) in a.tables.classes.iter().zip(&b.tables.classes) {
        assert_eq!(&y[..x.len()], &x[..]);
        assert!(
            y[x.len()..].iter().all(|g| g.0 == 280 || g.0 == 281),
            "{y:?}"
        );
    }
    // Every raw object as it was; a dictionary keeps its entries.
    for o in a.objects.iter() {
        let other = b.objects.get(o.handle).expect("kept");
        if o.kind == "DICTIONARY" {
            for g in o.groups.iter().filter(|g| matches!(g.0, 3 | 350 | 360)) {
                assert!(other.groups.contains(g), "{} {g:?}", o.handle.hex());
            }
        } else {
            assert_eq!(**o, **other, "{}", o.handle.hex());
        }
    }
    assert!(b.seed.peek() >= a.seed.peek());
    stable(a);
}

#[test]
fn the_further_kinds_are_written_back() {
    let first = read(&dxf(KINDS)).unwrap();
    let second = again(&first.drafting);
    // The file names no version, so it is written as R2013, which keeps a
    // region's body in the data storage section: its region, whose text no
    // reader makes a body of, is left out and counted (mitcad#6171).
    // Everything else comes back the same.
    let region = Handle(0xE7);
    assert_eq!(version(&first.drafting), NEW_VERSION);
    let left = regions_left_out(&first.drafting, NEW_VERSION);
    assert_eq!((left.regions, left.unread_regions), (0, 1));
    let mut written = first.drafting.clone();
    assert_eq!(written.model.remove_many(&[region]).len(), 1);
    same_model(&written, &second.drafting);
    let mut kinds = first.read.clone();
    assert_eq!(kinds.remove("REGION"), Some(1));
    assert_eq!(kinds, second.read);
    // A version that keeps the body in the entity has the region as it was.
    let older = WriteOptions {
        version: Some(DxfVersion::R2010),
        ..WriteOptions::default()
    };
    let older = read(&write_bytes(&first.drafting, &older)).unwrap();
    assert_eq!(older.read.get("REGION"), Some(&1));
    let kept = older.drafting.model.get(region).expect("the region");
    assert_eq!(
        Some(&kept.kind),
        first.drafting.model.get(region).map(|e| &e.kind)
    );
    assert_eq!(
        first.drafting.tables.image_defs,
        second.drafting.tables.image_defs
    );
    assert_eq!(
        first.drafting.tables.mline_styles,
        second.drafting.tables.mline_styles
    );
    stable(&first.drafting);
}

#[test]
fn leaders_multileaders_tables_and_their_styles_are_written_back() {
    let first = read(&dxf(ANNOTATION_FILE)).unwrap();
    let second = again(&first.drafting);
    // Their extra groups too.
    same_model(&first.drafting, &second.drafting);
    assert_eq!(
        first.drafting.tables.mleader_styles,
        second.drafting.tables.mleader_styles
    );
    assert_eq!(
        first.drafting.tables.table_styles,
        second.drafting.tables.table_styles
    );
    stable(&first.drafting);
}

#[test]
fn a_changed_multileader_and_table_are_written_with_their_new_values() {
    let first = read(&dxf(ANNOTATION_FILE)).unwrap();
    let mut d = first.drafting.clone();
    d.model.modify(Handle(0xA2), |e| {
        if let EntityKind::MLeader(m) = &mut e.kind
            && let crate::kinds::MLeaderContent::Text { text, at, .. } = &mut m.content
        {
            *text = "Weld all round".to_string();
            *at = [20.0, 9.0];
        }
    });
    d.model.modify(Handle(0xA3), |e| {
        if let EntityKind::Table(t) = &mut e.kind {
            t.cells[2].text = "Washer".to_string();
            t.row_heights[1] = 9.5;
        }
    });
    let second = again(&d);
    // The groups kept from the file are written with the new values (the
    // values other programs read), so they come back changed; with them
    // in place, the rest comes back the same.
    use crate::raw::RawGroup;
    let kept = |d: &Drafting, h: u64| -> Vec<RawGroup> {
        match &d.model.get(Handle(h)).unwrap().kind {
            EntityKind::MLeader(m) => m.extra.clone(),
            EntityKind::Table(t) => t.extra.clone(),
            other => panic!("{other:?}"),
        }
    };
    let leader = kept(&second.drafting, 0xA2);
    for group in [
        RawGroup::new(304, "Weld all round"),
        RawGroup::new(12, "20.0"),
        RawGroup::new(22, "9.0"),
    ] {
        assert!(leader.contains(&group), "{group:?} in {leader:?}");
    }
    let table = kept(&second.drafting, 0xA3);
    for group in [RawGroup::new(1, "Washer"), RawGroup::new(141, "9.5")] {
        assert!(table.contains(&group), "{group:?} in {table:?}");
    }
    let mut want = d.clone();
    want.model.modify(Handle(0xA2), |e| {
        if let EntityKind::MLeader(m) = &mut e.kind {
            m.extra = leader.clone();
        }
    });
    want.model.modify(Handle(0xA3), |e| {
        if let EntityKind::Table(t) = &mut e.kind {
            t.extra = table.clone();
        }
    });
    same_model(&want, &second.drafting);
    // A table made in MitCad (no file groups) is written anew.
    let mut made = d.clone();
    made.model.modify(Handle(0xA3), |e| {
        if let EntityKind::Table(t) = &mut e.kind {
            t.extra.clear();
        }
    });
    let third = again(&made);
    match &third.drafting.model.get(Handle(0xA3)).unwrap().kind {
        EntityKind::Table(t) => {
            let EntityKind::Table(want) = &made.model.get(Handle(0xA3)).unwrap().kind else {
                unreachable!()
            };
            assert_eq!(t.cells, want.cells);
            assert_eq!(t.row_heights, want.row_heights);
            assert_eq!(t.column_widths, want.column_widths);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_complex_line_type_s_shapes_and_texts_are_written_back() {
    let first = read(&gas_file()).unwrap();
    let second = again(&first.drafting);
    assert_eq!(
        first.drafting.tables.linetypes,
        second.drafting.tables.linetypes
    );
    same_model(&first.drafting, &second.drafting);
}

const UCS_FILE: &str = "
0|SECTION|2|HEADER|9|$ACADVER|1|AC1027
9|$PUCSNAME|2|SITE|9|$PUCSORG|10|10|20|5|30|0|9|$PUCSXDIR|10|0|20|1|30|0
9|$PUCSYDIR|10|-1|20|0|30|0|0|ENDSEC
0|SECTION|2|TABLES|0|TABLE|2|UCS
0|UCS|5|40|100|AcDbSymbolTableRecord|100|AcDbUCSTableRecord|2|SITE|70|0
10|10|20|5|30|0|11|0|21|1|31|0|12|-1|22|0|32|0|79|0|146|0
0|ENDTAB|0|ENDSEC
0|SECTION|2|ENTITIES
0|VIEWPORT|5|50|8|0|67|1|100|AcDbViewport|10|100|20|100|30|0|40|200|41|150|68|1|69|1
12|100|22|100|45|150
0|VIEWPORT|5|51|8|0|67|1|100|AcDbViewport|10|100|20|100|30|0|40|100|41|80|68|2|69|2
12|50|22|40|45|800|51|0|16|0|26|0|36|1|17|0|27|0|37|0|90|32768
110|3|120|4|130|0|111|1|121|0|131|0|112|0|122|1|132|0|79|0|146|0|345|40
0|LINE|5|52|8|0|67|1|10|0|20|0|11|10|21|0
0|ENDSEC|0|EOF";

#[test]
fn named_ucss_the_paper_space_s_and_a_viewport_s_ucs_are_written_back() {
    let first = read(&dxf(UCS_FILE)).unwrap();
    let d = &first.drafting;
    assert_eq!(d.tables.ucss.len(), 1);
    let paper = d.header.ucs.papers.get("*Paper_Space").expect("$PUCS*");
    assert_eq!(paper.current.name, "SITE");
    assert!(d.header.other("$PUCSORG").is_none());
    let second = again(d);
    assert_eq!(d.tables.ucss, second.drafting.tables.ucss);
    assert_eq!(d.header, second.drafting.header);
    assert_eq!(d.papers, second.drafting.papers);
    // A sheet's viewport with a UCS of its own, written over the file's.
    let options = WriteOptions {
        layouts: vec![LayoutOut {
            key: "*Paper_Space".to_string(),
            name: "Plan".to_string(),
            viewports: Some(vec![ViewportOut {
                center: [120.0, 90.0],
                width: 160.0,
                height: 100.0,
                view_center: [30.0, 20.0],
                view_height: 1000.0,
                frozen_layers: Vec::new(),
                ucs: Some(UcsSet::unnamed(Ucs::new([1.0, 2.0], 0.5))),
                layer: None,
                twist: Default::default(),
                round: false,
            }]),
            paper: None,
        }],
        ..Default::default()
    };
    let third = read(&write_bytes(d, &options)).unwrap();
    assert_eq!(third.layouts.len(), 1);
    assert_eq!(third.layouts[0].name, "Plan");
    let viewport = third.drafting.papers["*Paper_Space"]
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Viewport(v) if v.id != 1 => Some(v.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(viewport.center, [120.0, 90.0]);
    assert_eq!(viewport.view_height, 1000.0);
    let value = |code: i32| {
        viewport
            .extra
            .iter()
            .find(|g| g.0 == code)
            .map(|g| g.1.parse::<f64>().unwrap())
    };
    assert_eq!(value(110), Some(1.0));
    assert_eq!(value(120), Some(2.0));
    assert_eq!(value(111), Some(0.5f64.cos()));
}

/// An annotative text at 1:50 and 1:5 (moved by 5, -3), the file's
/// context data.
const ANNOTATIVE_FILE: &str = "
0|SECTION|2|ENTITIES
0|TEXT|5|20|102|{ACAD_XDICTIONARY|360|21|102|}|8|0|10|0|20|0|40|125|1|NOTE
1001|AcadAnnotative|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|40|330|0|3|ACAD_SCALELIST|350|41
0|DICTIONARY|5|41|330|40|3|A0|350|30|3|A1|350|31
0|DICTIONARY|5|21|330|20|3|AcDbContextDataManager|360|22
0|DICTIONARY|5|22|330|21|3|ACDB_ANNOTATIONSCALES|360|23
0|DICTIONARY|5|23|330|22|3|*A1|360|24|3|*A2|360|25
0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|24|330|23|100|AcDbObjectContextData|70|4|290|1
100|AcDbAnnotScaleObjectContextData|340|30|70|0|50|0|10|0|20|0|30|0|11|0|21|0|31|0
0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|25|330|23|100|AcDbObjectContextData|70|4|290|0
100|AcDbAnnotScaleObjectContextData|340|31|70|0|50|0|10|5|20|-3|30|0|11|0|21|0|31|0
0|SCALE|5|30|330|41|100|AcDbScale|70|0|300|1:50|140|1|141|50|290|0
0|SCALE|5|31|330|41|100|AcDbScale|70|0|300|1:5|140|1|141|5|290|0
0|ENDSEC
0|EOF";

fn reps(e: &Entity) -> Vec<(String, Option<[f64; 2]>)> {
    e.common
        .annotative
        .as_ref()
        .expect("annotative")
        .scales
        .iter()
        .map(|r| (r.scale.name.clone(), r.offset))
        .collect()
}

#[test]
fn an_annotative_text_s_scales_and_context_data_are_written_back() {
    let first = read(&dxf(ANNOTATIVE_FILE)).unwrap();
    let d = &first.drafting;
    let second = again(d);
    let text = d.model.get(Handle(0x20)).unwrap();
    let back = second.drafting.model.get(Handle(0x20)).unwrap();
    assert_eq!(reps(text), reps(back));
    assert_eq!(text.kind, back.kind);
    // Moved apart at 1:5 in MitCad: the file's context data says so.
    let mut moved = d.clone();
    moved.model.modify(Handle(0x20), |e| {
        if let Some(a) = e.common.annotative.as_deref_mut() {
            a.scales[1].offset = Some([7.0, 1.0]);
        }
    });
    let third = again(&moved);
    assert_eq!(
        reps(third.drafting.model.get(Handle(0x20)).unwrap()),
        [
            ("1:50".to_string(), None),
            ("1:5".to_string(), Some([7.0, 1.0]))
        ]
    );
    // A scale taken away: its context data is left out.
    let mut one = d.clone();
    one.model.modify(Handle(0x20), |e| {
        if let Some(a) = e.common.annotative.as_deref_mut() {
            a.scales.truncate(1);
        }
    });
    let fourth = again(&one);
    assert_eq!(
        reps(fourth.drafting.model.get(Handle(0x20)).unwrap()),
        [("1:50".to_string(), None)]
    );
    assert!(fourth.drafting.objects.get(Handle(0x25)).is_none());
}

pub(super) fn hatch(edges: Vec<HatchEdge>) -> EntityKind {
    EntityKind::Hatch(Hatch {
        pattern: "SOLID".to_string(),
        solid: true,
        associative: false,
        style: 0,
        pattern_type: 1,
        angle: 0.0,
        scale: 1.0,
        double: false,
        loops: vec![HatchLoop {
            flags: 1,
            boundary: Boundary::Edges { edges },
            sources: Vec::new(),
        }],
        pattern_lines: Vec::new(),
        seeds: Vec::new(),
        gradient: None,
    })
}

pub(super) fn text(at: [f64; 2], words: &str) -> EntityKind {
    EntityKind::Text(Text {
        at,
        align_at: None,
        height: 2.5,
        text: words.to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: Handle::NONE,
        halign: 0,
        valign: 0,
        flags: 0,
    })
}

/// Two scales, the second moved apart.
pub(super) fn two_scales() -> Annotative {
    Annotative {
        scales: vec![
            ScaleRep::new(AnnoScale::new("1:1", 1.0, 1.0)),
            ScaleRep {
                offset: Some([4.0, 2.0]),
                ..ScaleRep::new(AnnoScale::new("1:10", 1.0, 10.0))
            },
        ],
    }
}

#[test]
fn annotative_objects_made_in_mitcad_get_their_context_data() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    let mut common: Common = d.new_common();
    common.annotative = Some(Box::new(two_scales()));
    let mut note = text([10.0, 20.0], "NOTE");
    if let EntityKind::Text(t) = &mut note {
        t.style = style;
    }
    let t = d.add(&SpaceId::Model, common.clone(), note).unwrap();
    let mut fill_common = common.clone();
    if let Some(a) = fill_common.annotative.as_deref_mut() {
        a.scales[1].offset = None;
    }
    let h = d
        .add(
            &SpaceId::Model,
            fill_common,
            hatch(vec![
                HatchEdge::Line {
                    start: [0.0, 0.0],
                    end: [10.0, 0.0],
                },
                HatchEdge::Arc {
                    center: [5.0, 0.0],
                    radius: 5.0,
                    start_angle: 0.0,
                    end_angle: std::f64::consts::PI,
                    ccw: true,
                },
            ]),
        )
        .unwrap();
    let back = again(&d);
    let names = |e: &Entity| -> Vec<String> { reps(e).into_iter().map(|r| r.0).collect() };
    let text_back = back.drafting.model.get(t).unwrap();
    assert_eq!(names(text_back), ["1:1", "1:10"]);
    assert_eq!(reps(text_back)[1].1, Some([4.0, 2.0]));
    assert_eq!(names(back.drafting.model.get(h).unwrap()), ["1:1", "1:10"]);
    // The scales are the file's list now.
    let list: Vec<&str> = back
        .drafting
        .tables
        .scales
        .iter()
        .map(|s| s.scale.name.as_str())
        .collect();
    assert!(list.contains(&"1:10"), "{list:?}");
    stable(&back.drafting);
}

/// An annotative dimension made in MitCad at two scales, the second
/// moved apart, with a style override and a group kept from a file: its
/// points, value, override, kept group and scales written back
/// (mitcad#4745, mitcad#4748). Its drawn `*D` blocks are the layout's:
/// tested where the layout is installed (`mitcad-model-drawing`).
#[test]
fn an_annotative_dimension_is_written_back_at_two_scales() {
    use crate::dimension::make;
    use crate::dimension::style::{dimension_of, overrides, set_override};
    use crate::raw::RawGroup;
    use crate::tables::DxfValue;

    let mut d = Drafting::new();
    let style = d.tables.current_dim_style;
    let mut common: Common = d.new_common();
    common.annotative = Some(Box::new(two_scales()));
    set_override(&mut common.attached, 271, Some(&DxfValue::Int(3)));
    let mut dim = make::linear([0.0, 0.0], [40.0, 0.0], [20.0, 10.0], Some(0.0), style);
    dim.extra.push(RawGroup::new(71, "5"));
    let h = d
        .add(
            &SpaceId::Model,
            common,
            EntityKind::Dimension(Box::new(dim.clone())),
        )
        .unwrap();
    let back = again(&d);
    let e = back.drafting.model.get(h).expect("the dimension");
    let names: Vec<String> = reps(e).into_iter().map(|r| r.0).collect();
    assert_eq!(names, ["1:1", "1:10"]);
    assert_eq!(reps(e)[1].1, Some([4.0, 2.0]));
    let b = dimension_of(&e.kind).expect("a dimension");
    assert_eq!(b.kind, dim.kind);
    assert_eq!(b.definition, dim.definition);
    assert_eq!(b.p13, dim.p13);
    assert_eq!(b.p14, dim.p14);
    assert_eq!(b.measurement, dim.measurement);
    assert!(b.extra.contains(&RawGroup::new(71, "5")), "{:?}", b.extra);
    assert!(
        overrides(&e.common.attached).contains(&(271, DxfValue::Int(3))),
        "{:?}",
        overrides(&e.common.attached)
    );
    stable(&back.drafting);
}

#[test]
fn a_hatch_s_clockwise_arc_and_ellipse_edges_are_written_back() {
    let mut d = Drafting::new();
    let common = d.new_common();
    let kind = hatch(vec![
        HatchEdge::Arc {
            center: [0.0, 0.0],
            radius: 5.0,
            start_angle: 0.3,
            end_angle: 2.9,
            ccw: false,
        },
        HatchEdge::Ellipse {
            center: [0.0, 0.0],
            major_axis: [6.0, 0.0],
            ratio: 0.5,
            start: 1.1,
            end: 4.25,
            ccw: false,
        },
        HatchEdge::Line {
            start: [1.0, 0.0],
            end: [5.0, 0.0],
        },
    ]);
    let h = d.add(&SpaceId::Model, common, kind.clone()).unwrap();
    let back = again(&d);
    assert_eq!(back.drafting.model.get(h).unwrap().kind, kind);
}

#[test]
fn a_sheet_s_paper_space_is_written_as_a_layout() {
    let mut d = Drafting::new();
    d.papers.insert("P1".to_string(), Default::default());
    let common = d.new_common();
    d.add(
        &SpaceId::Paper("P1".to_string()),
        common.clone(),
        text([20.0, 10.0], "TITLE"),
    )
    .unwrap();
    d.add(&SpaceId::Model, common, text([0.0, 0.0], "MODEL"))
        .unwrap();
    let options = WriteOptions {
        layouts: vec![LayoutOut {
            key: "P1".to_string(),
            name: "Ground floor".to_string(),
            viewports: Some(vec![ViewportOut {
                center: [100.0, 80.0],
                width: 150.0,
                height: 100.0,
                view_center: [0.0, 0.0],
                view_height: 500.0,
                frozen_layers: Vec::new(),
                ucs: None,
                layer: None,
                twist: Default::default(),
                round: false,
            }]),
            paper: None,
        }],
        ..Default::default()
    };
    let back = read(&write_bytes(&d, &options)).unwrap();
    assert_eq!(back.layouts.len(), 1);
    assert_eq!(back.layouts[0].name, "Ground floor");
    let paper = &back.drafting.papers[&back.layouts[0].key];
    let kinds: Vec<&str> = paper.iter().map(|e| e.kind.dxf_type()).collect();
    assert!(
        kinds.contains(&"TEXT") && kinds.contains(&"VIEWPORT"),
        "{kinds:?}"
    );
    assert_eq!(back.drafting.model.len(), 1);
}

#[test]
fn a_block_is_written_as_a_drawing_of_its_own() {
    let first = read(&dxf(KEPT)).unwrap();
    let mark = first.drafting.tables.blocks.by_name("Mark").unwrap().handle;
    let bytes = write_block(&first.drafting, mark).unwrap();
    let back = read(&bytes).unwrap();
    let kinds: Vec<&str> = back
        .drafting
        .model
        .iter()
        .map(|e| e.kind.dxf_type())
        .collect();
    assert_eq!(kinds, ["CIRCLE"]);
    // Its entities' handles once: not also a block of the new drawing's
    // (mitcad#5033).
    assert_eq!(back.handle_clashes, 0);
    assert!(back.drafting.tables.blocks.by_name("Mark").is_none());
    assert!(write_block(&first.drafting, Handle(0x7777)).is_err());
}

/// An entity count per space and block, by DXF type (a 2D `POLYLINE` is
/// read as a `LWPOLYLINE`).
fn counts(d: &Drafting) -> BTreeMap<String, usize> {
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    let mut add = |space: &str, e: &Entity| {
        *out.entry(format!("{space} {}", e.kind.dxf_name()))
            .or_default() += 1;
    };
    for e in d.model.iter() {
        add("model", e);
    }
    for (key, store) in &d.papers {
        for e in store.iter() {
            add(key, e);
        }
    }
    for b in d.tables.blocks.iter() {
        for e in b.entities.iter() {
            add(&b.name, e);
        }
    }
    out
}

/// The 2D DXF corpus written and read again: the same entities in each
/// space and block. A file that does not read is in `known.txt` (the
/// reader's corpus test checks that).
#[test]
#[ignore = "needs the drawings of MITCAD_DXF2D_CORPUS (the ctest core.drafting-dxf2d)"]
fn the_dxf_2d_corpus_is_written_back() {
    let Some(root) = std::env::var_os("MITCAD_DXF2D_CORPUS") else {
        eprintln!("MITCAD_DXF2D_CORPUS is not set: the 2D DXF corpus is skipped");
        return;
    };
    let root = PathBuf::from(root);
    let files = dxf_files(&root);
    assert!(!files.is_empty(), "no .dxf files under {}", root.display());
    let known = known_defects(&root);
    let mut failures = Vec::new();
    for (name, path) in &files {
        let Ok(first) = super::read_file(path) else {
            if !known.contains_key(name) {
                failures.push(format!("{name}: not read, not in known.txt"));
            }
            continue;
        };
        let bytes = write_bytes(&first.drafting, &WriteOptions::default());
        match read(&bytes) {
            Ok(second) => {
                let (a, b) = (counts(&first.drafting), counts(&second.drafting));
                eprintln!(
                    "{name}: {} entities written back",
                    a.values().sum::<usize>()
                );
                if a != b {
                    failures.push(format!("{name}: read {a:?}, read back {b:?}"));
                }
                if second.defects.len() > first.defects.len() {
                    failures.push(format!(
                        "{name}: {} defects read back (first: {:?})",
                        second.defects.len(),
                        second.defects.first()
                    ));
                }
            }
            Err(e) => failures.push(format!("{name}: not read back: {e}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A table's head or a class that a file has without what a strict reader
/// needs is written with it: the head's owner, subclass marker and count,
/// the class's was-a-proxy and is-an-entity flags (it discarded such a
/// drawing: "Class separator for class AcDbSymbolTable expected",
/// "Group 280 (was-a-zombie-flag) expected").
#[test]
fn a_bare_table_head_and_class_are_written_whole() {
    let file = "0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|0|ENDSEC|\
        0|SECTION|2|CLASSES|0|CLASS|1|MITCADDATA|2|MitcadData|3|ObjectDBX Classes|\
        90|1153|91|0|0|ENDSEC|\
        0|SECTION|2|TABLES|0|TABLE|2|STYLE|5|B3|\
        0|STYLE|5|11|330|B3|100|AcDbSymbolTableRecord|100|AcDbTextStyleTableRecord|\
        2|Standard|70|0|40|0|41|1|50|0|71|0|42|2.5|3|arial.ttf|4||0|ENDTAB|0|ENDSEC|0|EOF";
    let d = read(&dxf(file)).unwrap().drafting;
    let text = write(&d, &WriteOptions::default());
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    // The groups of the record that starts at `at` (its `0` line).
    let record = |at: usize| -> Vec<(&str, &str)> {
        lines[at + 2..]
            .chunks(2)
            .map(|c| (c[0], c.get(1).copied().unwrap_or("")))
            .take_while(|(code, _)| *code != "0")
            .collect()
    };
    let head = (0..lines.len().saturating_sub(3))
        .step_by(2)
        .find(|&i| lines[i..i + 4] == ["0", "TABLE", "2", "STYLE"])
        .expect("the STYLE table");
    let groups = record(head);
    assert!(groups.contains(&("100", "AcDbSymbolTable")), "{groups:?}");
    assert!(groups.contains(&("330", "0")), "{groups:?}");
    assert!(groups.iter().any(|(code, _)| *code == "70"), "{groups:?}");
    let class = (0..lines.len().saturating_sub(3))
        .step_by(2)
        .find(|&i| lines[i..i + 4] == ["0", "CLASS", "1", "MITCADDATA"])
        .expect("the class");
    let groups = record(class);
    assert!(groups.contains(&("280", "0")), "{groups:?}");
    assert!(groups.contains(&("281", "0")), "{groups:?}");
}

/// A detail view's viewport (mitcad#6960): written after the others, each
/// over its own `VIEWPORT` of the paper space, clipped by a `CIRCLE` of its
/// own, in DXF and in every DWG version.
#[test]
fn a_round_viewport_is_clipped_by_a_circle_in_every_format() {
    let viewport = |center: [f64; 2], round: bool| ViewportOut {
        center,
        width: 40.0,
        height: 40.0,
        view_center: [200.0, 100.0],
        view_height: 20.0,
        frozen_layers: Vec::new(),
        ucs: None,
        layer: None,
        twist: Default::default(),
        round,
    };
    let options = WriteOptions {
        layouts: vec![LayoutOut {
            key: "P1".to_string(),
            name: "Plan".to_string(),
            // The detail before a view added after it.
            viewports: Some(vec![
                viewport([300.0, 150.0], true),
                viewport([100.0, 80.0], false),
            ]),
            paper: None,
        }],
        ..Default::default()
    };
    let check = |paper: &crate::store::Store<Entity>, what: &str| {
        let mut round = 0;
        let mut plain = 0;
        for e in paper.iter() {
            let EntityKind::Viewport(vp) = &e.kind else {
                continue;
            };
            let Some(clip) = vp.clip.filter(|h| !h.is_none()) else {
                plain += usize::from(vp.center == [100.0, 80.0]);
                assert_eq!(vp.flags & 0x1_0000, 0, "{what}");
                continue;
            };
            round += 1;
            assert_eq!(vp.center, [300.0, 150.0], "{what}");
            assert_ne!(vp.flags & 0x1_0000, 0, "{what}");
            let boundary = paper
                .get(clip)
                .unwrap_or_else(|| panic!("{what}: no boundary"));
            let EntityKind::Circle(c) = &boundary.kind else {
                panic!("{what}: {boundary:?}");
            };
            assert_eq!((c.center, c.radius), ([300.0, 150.0], 20.0), "{what}");
        }
        assert_eq!((round, plain), (1, 1), "{what}");
    };
    // With no paper space, and with one that has a `VIEWPORT` for the view.
    let empty = Drafting::new();
    let back = read(&write_bytes(&empty, &options)).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    let paper = &back.drafting.papers[&back.layouts[0].key];
    check(paper, "DXF");
    let mut kept = Drafting::new();
    let only_plain: Vec<Entity> = paper
        .iter()
        .filter(|e| matches!(&e.kind, EntityKind::Viewport(vp) if vp.clip.is_none()))
        .map(|e| (**e).clone())
        .collect();
    let layer = kept.tables.current_layer;
    for mut e in only_plain {
        e.common = Common::on(layer);
        kept.seed.reserve(e.handle);
        kept.papers.entry("P1".to_string()).or_default().push(e);
    }
    let again = read(&write_bytes(&kept, &options)).unwrap();
    check(
        &again.drafting.papers[&again.layouts[0].key],
        "DXF over a paper space",
    );
    for v in mitcad_dwg::from_dxf::VERSIONS {
        let file = crate::dwg::write(&empty, &options, Some(v)).unwrap();
        let back = crate::dwg::read(&file.bytes).unwrap().dxf;
        check(
            &back.drafting.papers[&back.layouts[0].key],
            &format!("DWG {v}"),
        );
    }
}
