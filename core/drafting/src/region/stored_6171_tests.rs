// SPDX-License-Identifier: MIT
//! Regions in DXF files for the strict reader (mitcad#6171): a region
//! whose body MitCad could not read left out of a version that keeps
//! bodies in the other place, both ways, counted and said in words, in a
//! version chosen, in the drawing's own and in a `.dwg`; and the probe's
//! drawings of regions alone (holes, an elliptical arc, a clockwise arc, a
//! spline and a rational spline), together and one by one, with the lines
//! of a spline's record in the text form (mitcad#6387, its last interval
//! mitcad#6446) and a body MitCad wrote without that interval, its line cut
//! or not, written anew.

use std::f64::consts::{PI, TAU};

use super::sat::{Unwritten, body_groups, body_text, mask, sat_text, stored_groups, unwritten};
use super::*;
use crate::dxf::{DxfVersion, WriteOptions, in_version, read, regions_left_out, write};
use crate::raw::RawGroup;

/// The versions that keep a region's body in its entity.
const IN_ENTITY: [DxfVersion; 4] = [
    DxfVersion::R2000,
    DxfVersion::R2004,
    DxfVersion::R2007,
    DxfVersion::R2010,
];
/// The versions that keep it in the data storage section.
const APART: [DxfVersion; 2] = [DxfVersion::R2013, DxfVersion::R2018];

fn options(version: DxfVersion) -> WriteOptions {
    WriteOptions {
        version: Some(version),
        ..WriteOptions::default()
    }
}

/// A region as an R2010 file holds it whose text is no body's.
fn unread_text() -> Region {
    Region::of_file(
        vec![
            RawGroup::new(100, "AcDbModelerGeometry"),
            RawGroup::new(70, "1"),
            RawGroup::new(1, "body line"),
        ],
        None,
    )
}

/// A region as an R2018 file holds it whose stored bytes are no body's.
fn unread_stored() -> Region {
    let data = b"not a body";
    Region::of_file(stored_groups(Handle(0x2A), data), Some(data))
}

/// A region of an R2018 file that has no data record for it.
fn without_a_body() -> Region {
    Region::of_file(stored_groups(Handle(0x2A), &[]), None)
}

fn add(d: &mut Drafting, r: Region) -> Handle {
    let common = d.new_common();
    d.add(&SpaceId::Model, common, EntityKind::Region(r))
        .unwrap()
}

fn rectangle(min: P2, max: P2) -> RegionLoop {
    let corners = [min, [max[0], min[1]], max, [min[0], max[1]]];
    RegionLoop {
        edges: (0..4)
            .map(|i| HatchEdge::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect(),
    }
}

/// A loop turned into a hole's (clockwise).
fn hole(mut l: RegionLoop) -> RegionLoop {
    reverse_loop(&mut l);
    l
}

fn round(center: P2, radius: f64) -> RegionLoop {
    RegionLoop {
        edges: vec![HatchEdge::Arc {
            center,
            radius,
            start_angle: 0.0,
            end_angle: TAU,
            ccw: true,
        }],
    }
}

/// A drawing of the region given and one that reads (a 10 by 10 square);
/// their handles.
fn beside_a_square(r: Region) -> (Drafting, Handle, Handle) {
    let mut d = Drafting::new();
    let given = add(&mut d, r);
    let square = add(
        &mut d,
        Region::of_loops(vec![rectangle([0.0, 0.0], [10.0, 10.0])]),
    );
    (d, given, square)
}

/// The regions of a written file, by their handles.
fn regions_of(text: &str) -> Vec<(Handle, Region)> {
    let read = read(text.as_bytes()).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    read.drafting
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Region(r) => Some((e.handle, r.clone())),
            _ => None,
        })
        .collect()
}

/// The region given is left out of a file of the version and the square is
/// written; the loss is counted as `unread`.
fn left_out(d: &Drafting, given: Handle, square: Handle, version: DxfVersion, unread: bool) {
    let (formed, left) = in_version(d, version.code());
    assert!(formed.model.get(given).is_none(), "{version:?}");
    assert_eq!(
        (left.regions, left.unread_regions),
        if unread { (0, 1) } else { (1, 0) },
        "{version:?}"
    );
    assert_eq!(left, regions_left_out(d, version.code()), "{version:?}");
    let note = if unread {
        format!(
            "1 region that could not be read left out: a DXF file of {} keeps a region's shape \
             in another form",
            version.label()
        )
    } else {
        "1 region without a shape left out".to_string()
    };
    assert_eq!(left.notes(version.code()), vec![note]);
    let text = write(d, &options(version));
    let found = regions_of(&text);
    assert_eq!(found.len(), 1, "{version:?}");
    assert_eq!(found[0].0, square, "{version:?}");
    assert!((found[0].1.area() - 100.0).abs() < 1e-9, "{version:?}");
}

/// The region given is written as the file had it.
fn kept(d: &Drafting, given: Handle, version: DxfVersion) {
    let (_, left) = in_version(d, version.code());
    assert!(left.is_empty(), "{version:?}: {left:?}");
    assert!(regions_left_out(d, version.code()).is_empty());
    let found = regions_of(&write(d, &options(version)));
    assert_eq!(found.len(), 2, "{version:?}");
    let EntityKind::Region(before) = &d.model.get(given).unwrap().kind else {
        panic!("a region");
    };
    let after = found.iter().find(|r| r.0 == given).expect("the region");
    assert_eq!(&after.1, before, "{version:?}");
}

#[test]
fn an_unread_region_of_an_older_file_is_left_out_from_r2013_on() {
    let (d, given, square) = beside_a_square(unread_text());
    for version in IN_ENTITY {
        kept(&d, given, version);
    }
    for version in APART {
        left_out(&d, given, square, version, true);
        // Its text is nowhere in the file, and the only data record is
        // the square's.
        let text = write(&d, &options(version));
        assert!(!text.contains("\nbody line\n"), "{version:?}");
        assert_eq!(text.matches("  0\nACDSRECORD\n").count(), 1, "{version:?}");
    }
}

#[test]
fn an_unread_region_of_a_newer_file_is_left_out_before_r2013() {
    let (d, given, square) = beside_a_square(unread_stored());
    for version in APART {
        kept(&d, given, version);
    }
    for version in IN_ENTITY {
        left_out(&d, given, square, version, true);
        let text = write(&d, &options(version));
        assert!(!text.contains("ACDSDATA"), "{version:?}");
    }
}

#[test]
fn a_region_without_a_body_is_left_out_of_every_version() {
    let (d, given, square) = beside_a_square(without_a_body());
    for version in DxfVersion::ALL {
        left_out(&d, given, square, version, false);
    }
    assert_eq!(
        unwritten(&without_a_body(), "AC1032"),
        Some(Unwritten::NoShape)
    );
    assert_eq!(
        unwritten(&unread_text(), "AC1032"),
        Some(Unwritten::OtherForm)
    );
    assert_eq!(unwritten(&unread_text(), "AC1024"), None);
}

#[test]
fn regions_left_out_of_the_drawings_own_version_are_counted_in_every_space() {
    // A new drawing's own version is R2013: a region that came with its
    // text, in the model space and in a block.
    let (mut d, given, _) = beside_a_square(unread_text());
    let moved = [add(&mut d, unread_text()), add(&mut d, unread_text())];
    let space = SpaceId::Model;
    d.define_block(
        &space,
        "Plate",
        [0.0, 0.0],
        &moved,
        crate::blocks::Originals::Delete,
    )
    .unwrap();
    assert_eq!(crate::dxf::version(&d), "AC1027");
    let left = regions_left_out(&d, "AC1027");
    assert_eq!((left.regions, left.unread_regions), (0, 3));
    assert_eq!(left.regions_left_out(), 3);
    assert_eq!(
        left.notes("AC1027"),
        vec![
            "3 regions that could not be read left out: a DXF file of R2013 keeps a region's \
             shape in another form"
                .to_string()
        ]
    );
    let text = write(&d, &WriteOptions::default());
    assert!(!text.contains("\nbody line\n"));
    assert!(regions_of(&text).iter().all(|r| r.0 != given));
}

#[test]
fn the_dwg_writer_counts_the_regions_its_form_has_no_longer() {
    let mut d = Drafting::new();
    add(&mut d, unread_text());
    let written = crate::dwg::write(
        &d,
        &WriteOptions::default(),
        Some(mitcad_dwg::Version::R2018),
    )
    .unwrap();
    // Counted, so that a `.dwg` reference holding one is not saved back
    // without it (mitcad#5313).
    assert_eq!(written.left_out.get("REGION"), Some(&1));
}

/// A circle as a rational spline of degree 2: four quarters.
fn rational_circle(center: P2, radius: f64) -> RegionLoop {
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let around: [P2; 9] = [
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [0.0, -1.0],
        [1.0, -1.0],
        [1.0, 0.0],
    ];
    RegionLoop {
        edges: vec![HatchEdge::Spline {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0],
            control: around
                .iter()
                .map(|p| [center[0] + radius * p[0], center[1] + radius * p[1]])
                .collect(),
            weights: (0..9).map(|i| if i % 2 == 0 { 1.0 } else { w }).collect(),
        }],
    }
}

/// A drawing of regions alone, no curve beside them, so that a picture of
/// it shows regions: a plate with a round and a square hole, half an
/// ellipse closed by a line, a plate with a clockwise arc bitten into its
/// top, a closed cubic spline, and a rational spline's circle with a round
/// hole. Their handles and areas.
fn regions_alone() -> (Drafting, Vec<(Handle, f64)>) {
    let half = RegionLoop {
        edges: vec![
            HatchEdge::Ellipse {
                center: [100.0, 5.0],
                major_axis: [20.0, 0.0],
                ratio: 0.5,
                start: 0.0,
                end: PI,
                ccw: true,
            },
            HatchEdge::Line {
                start: [80.0, 5.0],
                end: [120.0, 5.0],
            },
        ],
    };
    let bitten = RegionLoop {
        edges: vec![
            HatchEdge::Line {
                start: [140.0, 0.0],
                end: [180.0, 0.0],
            },
            HatchEdge::Line {
                start: [180.0, 0.0],
                end: [180.0, 30.0],
            },
            HatchEdge::Line {
                start: [180.0, 30.0],
                end: [170.0, 30.0],
            },
            HatchEdge::Arc {
                center: [160.0, 30.0],
                radius: 10.0,
                start_angle: 0.0,
                end_angle: -PI,
                ccw: false,
            },
            HatchEdge::Line {
                start: [150.0, 30.0],
                end: [140.0, 30.0],
            },
            HatchEdge::Line {
                start: [140.0, 30.0],
                end: [140.0, 0.0],
            },
        ],
    };
    let spline = RegionLoop {
        edges: vec![HatchEdge::Spline {
            degree: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0, 4.0, 4.0],
            control: vec![
                [200.0, 0.0],
                [225.0, 0.0],
                [240.0, 10.0],
                [235.0, 35.0],
                [205.0, 30.0],
                [190.0, 15.0],
                [200.0, 0.0],
            ],
            weights: Vec::new(),
        }],
    };
    let mut d = Drafting::new();
    let mut made = Vec::new();
    for loops in [
        vec![
            rectangle([0.0, 0.0], [60.0, 40.0]),
            hole(round([15.0, 20.0], 8.0)),
            hole(rectangle([35.0, 12.0], [50.0, 28.0])),
        ],
        vec![half],
        vec![bitten],
        vec![spline],
        vec![
            rational_circle([280.0, 20.0], 20.0),
            hole(round([280.0, 20.0], 6.0)),
        ],
    ] {
        let r = Region::of_loops(loops);
        let area = r.area();
        made.push((add(&mut d, r), area));
    }
    (d, made)
}

/// A closed cubic spline around a point through many control points: a
/// record of eight lines of knots in the text form.
fn long_spline(center: P2, radius: f64) -> RegionLoop {
    let mut control: Vec<P2> = (0..39)
        .map(|i| {
            let a = TAU * f64::from(i) / 39.0;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect();
    control.push(control[0]);
    let mut knots = vec![0.0; 4];
    knots.extend((1..37).map(f64::from));
    knots.extend([37.0; 4]);
    RegionLoop {
        edges: vec![HatchEdge::Spline {
            degree: 3,
            knots,
            control,
            weights: Vec::new(),
        }],
    }
}

/// A drawing of the probe set: its file's name, what it holds, the drawing
/// and its regions' handles and areas.
type ProbeDrawing = (&'static str, &'static str, Drafting, Vec<(Handle, f64)>);

/// The bodies of [`regions_alone`], in its order: a file's name and what it
/// holds.
const BODIES: [(&str, &str); 5] = [
    (
        "plate-with-holes",
        "one region: a plate with a round and a square hole",
    ),
    (
        "half-ellipse",
        "one region: half an ellipse closed by a line",
    ),
    (
        "bitten-plate",
        "one region: a plate with an arc bitten into its top",
    ),
    ("closed-spline", "one region: a closed spline"),
    (
        "rational-spline-with-hole",
        "one region: a rational spline's circle with a round hole",
    ),
];

/// The probe's drawings: the five regions together, each of them alone
/// (mitcad#6387), so that a run names the body a reader does not take, and
/// a long spline.
fn probe_drawings() -> Vec<ProbeDrawing> {
    let (d, made) = regions_alone();
    let mut alone: Vec<ProbeDrawing> = Vec::new();
    for ((h, area), (name, holds)) in made.iter().zip(BODIES) {
        let EntityKind::Region(r) = &d.model.get(*h).unwrap().kind else {
            panic!("a region");
        };
        let mut one = Drafting::new();
        let h = add(&mut one, r.clone());
        alone.push((name, holds, one, vec![(h, *area)]));
    }
    let r = Region::of_loops(vec![long_spline([0.0, 0.0], 20.0)]);
    let area = r.area();
    let mut one = Drafting::new();
    let h = add(&mut one, r);
    alone.push((
        "long-spline",
        "one region: a closed spline of forty control points",
        one,
        vec![(h, area)],
    ));
    let mut out: Vec<ProbeDrawing> = vec![(
        "curves",
        "five regions and nothing else: a plate with a round and a square hole, half an ellipse, \
         a plate with an arc bitten into its top, a closed spline, a rational spline's circle \
         with a round hole",
        d,
        made,
    )];
    out.extend(alone);
    out
}

/// The probe's drawings of regions alone, written in each version and read
/// back with their loops and areas; with `MITCAD_DXF_PROBE_DIR` set kept as
/// `6171/<version>/<name>.dxf` (`curves.dxf` holds the five regions, each
/// other file one), named in `6171/manifest.tsv` (mitcad#5193's form), for
/// the strict reader's opening and its picture.
#[test]
fn regions_alone_are_written_for_the_strict_readers_picture() {
    let drawings = probe_drawings();
    assert_eq!(drawings.len(), 7);
    let made = &drawings[0].3;
    let expected = [
        2400.0 - PI * 64.0 - 240.0,
        PI * 100.0,
        1200.0 - PI * 50.0,
        made[3].1,
        PI * (400.0 - 36.0),
    ];
    for ((_, area), want) in made.iter().zip(expected) {
        assert!((area - want).abs() < 1e-5 * want, "{area} {want}");
    }
    assert!(made[3].1 > 500.0, "the spline's: {}", made[3].1);
    let probe = std::env::var_os("MITCAD_DXF_PROBE_DIR")
        .map(|dir| std::path::PathBuf::from(dir).join("6171"));
    let mut manifest = String::from("file\tversion\tholds\n");
    for version in [
        DxfVersion::R2000,
        DxfVersion::R2010,
        DxfVersion::R2013,
        DxfVersion::R2018,
    ] {
        for (name, holds, d, made) in &drawings {
            let (_, left) = in_version(d, version.code());
            assert!(left.is_empty(), "{version:?} {name}: {left:?}");
            let text = write(d, &options(version));
            let found = regions_of(&text);
            assert_eq!(found.len(), made.len(), "{version:?} {name}");
            for (h, area) in made {
                let r = &found.iter().find(|f| f.0 == *h).expect("the region").1;
                assert!(
                    (r.area() - area).abs() < 1e-6 * area,
                    "{version:?} {name} {h:?}: {} {area}",
                    r.area()
                );
                // Where the entity holds the text, no line is cut.
                no_line_cut(&r.body);
            }
            if let Some(root) = &probe {
                let folder = version.name();
                std::fs::create_dir_all(root.join(folder)).unwrap();
                std::fs::write(root.join(folder).join(format!("{name}.dxf")), &text).unwrap();
                manifest.push_str(&format!("{folder}/{name}.dxf\t{folder}\t{holds}\n"));
            }
        }
    }
    if let Some(root) = &probe {
        std::fs::write(root.join("manifest.tsv"), manifest).unwrap();
    }
}

/// No line of an entity's text goes on in a group 3 or is longer than a
/// group value.
fn no_line_cut(body: &[RawGroup]) {
    assert!(body.iter().all(|g| g.0 != 3), "{body:?}");
    assert!(body.iter().all(|g| g.1.len() <= 255), "{body:?}");
}

/// The lines of the first spline curve's record in a body's text.
fn spline_lines(text: &str) -> Vec<&str> {
    let lines = text
        .lines()
        .skip_while(|l| !l.starts_with("intcurve-curve "));
    let mut out = Vec::new();
    for l in lines {
        out.push(l);
        if l.ends_with('#') {
            break;
        }
    }
    out
}

/// The lines a spline's record ends with, as in every exact curve of the
/// version-400 bodies other writers saved: the last interval, empty, is
/// what a strict reader missed (mitcad#6446).
const END: [&str; 10] = [
    "0",
    "null_surface",
    "null_surface",
    "nullbs",
    "nullbs",
    "I I",
    "0",
    "0",
    "0",
    "F 1 F 0 } I I #",
];

/// The text form's splines line by line as a strict writer lays them out
/// (mitcad#6387): five knots a line, a control point a line with its
/// weight, a line per closing field.
#[test]
fn a_splines_record_goes_over_lines_as_a_strict_writers() {
    let text = sat_text(&[rational_circle([280.0, 20.0], 20.0)]).unwrap();
    let mut want = vec![
        "intcurve-curve $-1 forward { exactcur nurbs 2 open 5",
        "0.0 2 1.0 2 2.0 2 3.0 2 4.0 2",
        "300.0 20.0 0 1.0",
        "300.0 40.0 0 0.7071067811865476",
        "280.0 40.0 0 1.0",
        "260.0 40.0 0 0.7071067811865476",
        "260.0 20.0 0 1.0",
        "260.0 0.0 0 0.7071067811865476",
        "280.0 0.0 0 1.0",
        "300.0 0.0 0 0.7071067811865476",
        "300.0 20.0 0 1.0",
    ];
    want.extend(END);
    assert_eq!(spline_lines(&text), want);

    // Many knots: 38 values, five a line, and forty control points.
    let text = sat_text(&[long_spline([0.0, 0.0], 20.0)]).unwrap();
    let lines = spline_lines(&text);
    assert_eq!(
        lines[..3],
        [
            "intcurve-curve $-1 forward { exactcur nubs 3 open 38",
            "0.0 3 1.0 1 2.0 1 3.0 1 4.0 1",
            "5.0 1 6.0 1 7.0 1 8.0 1 9.0 1",
        ]
    );
    assert_eq!(lines[8], "35.0 1 36.0 1 37.0 3");
    assert_eq!(lines[9], "20.0 0.0 0");
    assert_eq!(lines.len(), 1 + 8 + 40 + END.len());
    assert_eq!(lines[49..], END);
}

/// A body's text as MitCad wrote it until mitcad#6446, a spline's data
/// without its last interval; the product given in its header.
fn older_text(loops: &[RegionLoop], product: &str) -> String {
    let text = sat_text(loops).unwrap();
    assert_eq!(text.matches("F 1 F 0 }").count(), 1);
    text.replace("F 1 F 0 }", "}")
        .replace("6 MitCad ", &format!("{} {product} ", product.len()))
}

/// [`older_text`] as an entity's groups, a line a group 1 (as from
/// mitcad#6387 to mitcad#6446, and a short spline before).
fn uncut_groups(loops: &[RegionLoop], product: &str) -> Vec<RawGroup> {
    let mut groups = vec![
        RawGroup::new(100, "AcDbModelerGeometry"),
        RawGroup::new(70, "1"),
    ];
    let text = older_text(loops, product);
    groups.extend(text.lines().map(|l| RawGroup::new(1, mask(l))));
    groups
}

/// [`older_text`] as an entity's groups as MitCad wrote it until
/// mitcad#6387: a spline's record on one line, cut after 253 characters
/// into groups 1 and 3.
fn cut_groups(loops: &[RegionLoop], product: &str) -> Vec<RawGroup> {
    let text = older_text(loops, product);
    let mut groups = vec![
        RawGroup::new(100, "AcDbModelerGeometry"),
        RawGroup::new(70, "1"),
    ];
    let mut lines = text.lines();
    while let Some(first) = lines.next() {
        let mut line = first.to_string();
        if first.starts_with("intcurve-curve ") {
            while !line.ends_with('#') {
                line.push(' ');
                line.push_str(lines.next().expect("the record's end"));
            }
        }
        let line = mask(&line);
        let (head, rest) = line.split_at(line.len().min(253));
        groups.push(RawGroup::new(1, head));
        if !rest.is_empty() {
            groups.push(RawGroup::new(3, rest));
        }
    }
    assert_eq!(groups.iter().filter(|g| g.0 == 3).count(), 1);
    groups
}

/// A body MitCad wrote without its spline's last interval, its line cut
/// (until mitcad#6387) or not (until mitcad#6446), is written anew; another
/// writer's text, the same but for its product, is kept, and so is the text
/// MitCad writes now.
#[test]
fn a_faulty_body_of_mitcad_is_written_anew_and_another_writers_kept() {
    let loops = [
        rational_circle([280.0, 20.0], 20.0),
        hole(round([280.0, 20.0], 6.0)),
    ];
    let area = Region::of_loops(loops.to_vec()).area();
    for (product, old, anew) in [
        ("MitCad", cut_groups(&loops, "MitCad"), true),
        ("MitCad", uncut_groups(&loops, "MitCad"), true),
        ("MitCad", body_groups(&loops), false),
        ("Other writer", cut_groups(&loops, "Other writer"), false),
        ("Other writer", uncut_groups(&loops, "Other writer"), false),
    ] {
        let r = Region::of_file(old.clone(), None);
        assert!((r.area() - area).abs() < 1e-6 * area, "{product}: read");
        let mut d = Drafting::new();
        let h = add(&mut d, r);
        for version in IN_ENTITY {
            let found = regions_of(&write(&d, &options(version)));
            assert_eq!(found.len(), 1, "{product} {version:?}");
            assert_eq!(found[0].0, h);
            let r = &found[0].1;
            assert!((r.area() - area).abs() < 1e-6 * area, "{version:?}");
            if anew {
                no_line_cut(&r.body);
                assert_eq!(spline_lines(&body_text(&r.body).unwrap())[11..], END);
            } else {
                assert_eq!(r.body, old, "{version:?}: kept");
            }
        }
    }
}
