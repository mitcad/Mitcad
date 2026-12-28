// SPDX-License-Identifier: MIT
//! The format's constraint groups read from their stored bytes
//! (mitcad#5117): every kind MitCad has a form for read from a group of an
//! R2010 drawing (its names and expressions the variables', its dynamic
//! dimensions and its network with everything it owns gone), written in
//! MitCad's records and read again, an edited constraint going round as
//! edited; a group with what MitCad's constraints do not take, or of a
//! layout not known, kept and counted; a drawing of another version
//! keeping its groups; a kept group left out of a write, with its dynamic
//! dimensions, once the drawing moved or erased what it holds (a line, a
//! polyline's segment, a block reference).
//!
//! The fixture is a DXF text with the proxy objects a `.dwg` drawing's
//! conversion makes (`mitcad-dwg`'s `{MITCAD_DWG` groups), their bytes
//! written in the layout read from the files of R2010
//! (`core/drafting/README.md`, "The format's constraint objects").

use std::collections::BTreeSet;

use mitcad_dwg::bits::BitWriter;

use super::constraints::{FileConstraints, export_notes};
use super::native_constraints::{DYNAMIC_LAYER, fixture, stale};
use super::tests::dxf;
use super::{DxfVersion, WriteOptions, read, write, write_bytes};
use crate::constraint::{self, Kind, Part, Ref};
use crate::entity::EntityKind;
use crate::handle::Handle;
use crate::raw::RawGroup;
use crate::space::Drafting;

/// Keeps a file written for a strict reader's probe, when asked
/// (`MITCAD_DXF_PROBE_DIR`, under `5117/`).
fn probe(bytes: &[u8], name: &str) {
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let dir = std::path::PathBuf::from(dir).join("5117");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.dxf")), bytes).unwrap();
    }
}

// The classes, by their numbers (500 on, in the CLASSES section's order).
const NETWORK: u16 = 500;
const GROUP: u16 = 501;
const VARIABLE: u16 = 502;
const GEOMETRY: u16 = 503;
const VALUE: u16 = 504;
const DEPENDENCY: u16 = 505;

// The entities.
const L1: u64 = 0x26;
const L2: u64 = 0x27;
const C1: u64 = 0x28;
const A1: u64 = 0x29;
const L3: u64 = 0x2A;
const L4: u64 = 0x2B;
const C2: u64 = 0x2C;
const L5: u64 = 0x2D;
const DIMENSIONS: [u64; 4] = [0x30, 0x31, 0x32, 0x33];

// The objects: the space's network dictionary, the network, the group,
// the geometry dependencies (one per curve, in CURVES' order), the value
// and dimension dependencies, the variables.
const DICT: u64 = 0x60;
const NET: u64 = 0x61;
const GRP: u64 = 0x62;
const CURVES: [u64; 8] = [L1, L2, L3, L4, C1, A1, C2, L5];
const GEOMETRY_DEPS: [u64; 8] = [0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77];
const VALUE_DEPS: [u64; 4] = [0x80, 0x81, 0x82, 0x83];
const DIMENSION_DEPS: [u64; 4] = [0x84, 0x85, 0x86, 0x87];
const VARIABLES: [(u64, &str, &str); 5] = [
    (0x90, "width", "10"),
    (0x91, "height", "width/2"),
    (0x92, "dia", "4"),
    (0x93, "rad", "SHAFT"),
    (0x94, "SHAFT", "3"),
];

/// A node of a constraint group (a dynamic block's group too,
/// `dynamic/constraint_tests.rs`, mitcad#5230).
pub(crate) enum N {
    /// Id, dependency, start, end.
    Line(i32, u64, [f64; 2], [f64; 2]),
    Datum(i32),
    /// Id, dependency, center, radius.
    Circle(i32, u64, [f64; 2], f64),
    /// Id, dependency, center, radius, start, end.
    Arc(i32, u64, [f64; 2], f64, [f64; 2], [f64; 2]),
    /// Id, which point (0 start, 1 end, 2 middle, 3 center), curve.
    Point(i32, u8, i32),
    /// Id, members.
    Rigid(i32, Vec<i32>),
    Rel {
        id: i32,
        class: &'static str,
        links: Vec<i32>,
        implied: bool,
        datum: Option<i32>,
        dependencies: Option<(u64, u64)>,
        direction: Option<[f64; 3]>,
    },
}

pub(crate) fn rel(id: i32, class: &'static str, links: &[i32]) -> N {
    N::Rel {
        id,
        class,
        links: links.to_vec(),
        implied: false,
        datum: None,
        dependencies: None,
        direction: None,
    }
}

fn p3(p: [f64; 2]) -> [f64; 3] {
    [p[0], p[1], 0.0]
}

impl N {
    fn class(&self) -> &'static str {
        match self {
            N::Line(..) => "AcConstrainedBoundedLine",
            N::Datum(..) => "AcConstrainedDatumLine",
            N::Circle(..) => "AcConstrainedCircle",
            N::Arc(..) => "AcConstrainedArc",
            N::Point(..) => "AcConstrainedImplicitPoint",
            N::Rigid(..) => "AcConstrainedRigidSet",
            N::Rel { class, .. } => class,
        }
    }

    /// Its handles in the group's handle stream.
    fn handles(&self) -> Vec<(u8, u64)> {
        match self {
            N::Line(_, dep, ..) | N::Circle(_, dep, ..) | N::Arc(_, dep, ..) => vec![(4, *dep)],
            N::Datum(..) | N::Point(..) | N::Rigid(..) => vec![(4, 0)],
            N::Rel { dependencies, .. } => match dependencies {
                Some((value, dimension)) => vec![(5, *value), (5, *dimension)],
                None => Vec::new(),
            },
        }
    }

    fn write(&self, w: &mut BitWriter) {
        let (id, links): (i32, Vec<i32>) = match self {
            N::Line(id, ..)
            | N::Datum(id)
            | N::Circle(id, ..)
            | N::Arc(id, ..)
            | N::Point(id, ..)
            | N::Rigid(id, _) => (*id, Vec::new()),
            N::Rel { id, links, .. } => (*id, links.clone()),
        };
        w.bl(id);
        w.bl(links.len() as i32);
        for l in &links {
            w.bl(*l);
        }
        match self {
            N::Line(_, _, start, end) => {
                w.bl(0);
                w.bd3(p3(*start));
                w.bd3([end[0] - start[0], end[1] - start[1], 0.0]);
                w.bit(false);
                w.bd3(p3(*start));
                w.bd3(p3(*end));
            }
            N::Datum(_) => {
                w.bl(0);
                w.bd3([0.0, 0.0, 0.0]);
                w.bd3([1.0, 0.0, 0.0]);
            }
            N::Circle(_, _, center, radius) | N::Arc(_, _, center, radius, ..) => {
                w.bl(0);
                w.bd3(p3(*center));
                w.bd3([0.0, 0.0, 1.0]);
                w.bd3([1.0, 0.0, 0.0]);
                w.bd(*radius);
                w.bd(0.0);
                w.bd(std::f64::consts::TAU);
                if let N::Arc(_, _, _, _, start, end) = self {
                    w.bd3(p3(*start));
                    w.bd3(p3(*end));
                }
            }
            N::Point(_, at, curve) => {
                w.bl(0);
                w.rc(*at);
                w.bl(-1);
                w.bl(*curve);
            }
            N::Rigid(_, members) => {
                w.bl(0);
                w.bit(false);
                for i in 0..16u32 {
                    w.bd(if i.is_multiple_of(5) { 1.0 } else { 0.0 });
                }
                w.bl(members.len() as i32);
                for m in members {
                    w.bl(*m);
                }
            }
            N::Rel {
                implied,
                datum,
                dependencies,
                direction,
                ..
            } => {
                w.bl(0);
                w.bit(*implied);
                if let Some(datum) = datum {
                    w.bl(*datum);
                }
                if dependencies.is_some() {
                    w.rc(1);
                }
                if let Some(d) = direction {
                    w.bd3(*d);
                }
            }
        }
    }
}

/// The group's nodes: eight curves, two datum lines, six implicit points,
/// a constraint of each kind and two of the format's own.
fn nodes() -> Vec<N> {
    let dims = |i: usize| Some((VALUE_DEPS[i], DIMENSION_DEPS[i]));
    let mut out = vec![
        N::Line(1, GEOMETRY_DEPS[0], [0.0, 0.0], [10.0, 0.0]),
        N::Line(2, GEOMETRY_DEPS[1], [10.0, 0.0], [10.0, 5.0]),
        N::Line(3, GEOMETRY_DEPS[2], [0.0, 5.0], [10.0, 5.0]),
        N::Line(4, GEOMETRY_DEPS[3], [20.0, 5.0], [30.0, 5.0]),
        N::Circle(5, GEOMETRY_DEPS[4], [40.0, 0.0], 2.0),
        N::Arc(
            6,
            GEOMETRY_DEPS[5],
            [40.0, 0.0],
            3.0,
            [43.0, 0.0],
            [40.0, 3.0],
        ),
        N::Circle(7, GEOMETRY_DEPS[6], [50.0, 0.0], 3.0),
        N::Line(8, GEOMETRY_DEPS[7], [47.0, 3.0], [53.0, 3.0]),
        N::Datum(9),
        N::Datum(10),
        N::Point(11, 0, 1),
        N::Point(12, 1, 1),
        N::Point(13, 0, 2),
        N::Point(14, 1, 2),
        N::Point(15, 0, 4),
        N::Point(16, 2, 1),
    ];
    let mut horizontal = rel(20, "AcHorizontalConstraint", &[1, 9]);
    if let N::Rel { datum, .. } = &mut horizontal {
        *datum = Some(9);
    }
    let mut vertical = rel(21, "AcVerticalConstraint", &[2, 10]);
    if let N::Rel { datum, .. } = &mut vertical {
        *datum = Some(10);
    }
    out.extend([
        horizontal,
        vertical,
        rel(22, "AcPointCoincidenceConstraint", &[12, 13]),
        rel(23, "AcPointCurveConstraint", &[15, 3]),
        rel(24, "AcColinearConstraint", &[3, 4]),
        rel(25, "AcConcentricConstraint", &[5, 6]),
        rel(26, "AcEqualLengthConstraint", &[1, 3]),
        rel(27, "AcEqualRadiusConstraint", &[6, 7]),
        rel(28, "AcFixedConstraint", &[11]),
        rel(29, "AcParallelConstraint", &[1, 3]),
        rel(30, "AcPerpendicularConstraint", &[1, 2]),
        rel(31, "AcTangentConstraint", &[7, 8]),
    ]);
    for (i, (id, class, links, direction)) in [
        (32, "AcDistanceConstraint", [11, 12], Some([1.0, 0.0, 0.0])),
        (33, "AcDistanceConstraint", [13, 14], Some([0.0, 1.0, 0.0])),
        (34, "AcRadiusDiameterConstraint", [5, 5], None),
        (35, "AcRadiusDiameterConstraint", [6, 6], None),
    ]
    .into_iter()
    .enumerate()
    {
        let links = if direction.is_some() {
            links.to_vec()
        } else {
            vec![links[0]]
        };
        out.push(N::Rel {
            id,
            class,
            links,
            implied: false,
            datum: None,
            dependencies: dims(i),
            direction,
        });
    }
    for (id, class, links) in [
        (36, "AcPointCurveConstraint", [11, 1]),
        (37, "AcMidPointConstraint", [16, 1]),
    ] {
        out.push(N::Rel {
            id,
            class,
            links: links.to_vec(),
            implied: true,
            datum: None,
            dependencies: None,
            direction: None,
        });
    }
    out
}

/// A dimension's start as the writer writes it.
fn dimension_record(h: u64) -> String {
    format!("  0\nDIMENSION\n  5\n{h:X}\n")
}

/// The groups as one DXF line.
fn line_of(groups: &[RawGroup]) -> String {
    groups
        .iter()
        .map(|g| format!("{}|{}", g.0, g.1))
        .collect::<Vec<_>>()
        .join("|")
}

/// A proxy object as the conversion of a `.dwg` drawing writes it.
fn proxy(handle: u64, owner: u64, class: u16, stored: &[RawGroup]) -> String {
    format!(
        "0|ACAD_PROXY_OBJECT|5|{handle:X}|330|{owner:X}|100|AcDbProxyObject|90|499|91|{class}|{}",
        line_of(stored)
    )
}

/// An object with no data of its own beyond its strings and handles.
fn plain(class: u16, handle: u64, owner: u64, strings: &[&str], handles: &[(u8, u64)]) -> String {
    proxy(
        handle,
        owner,
        class,
        &fixture::object(class, handle, owner, |_| {}, strings, handles),
    )
}

/// A constraint group's stored groups (R2010): its handle, its network
/// (its owner), the dependencies it owns and its nodes.
pub(crate) fn group_object(
    group: u64,
    network: u64,
    dependencies: &[u64],
    nodes: &[N],
) -> Vec<RawGroup> {
    let names: Vec<&str> = nodes.iter().map(N::class).collect();
    let mut handles: Vec<(u8, u64)> = vec![(4, network), (3, 0), (3, 0)];
    handles.extend(dependencies.iter().map(|h| (3, *h)));
    for n in nodes {
        handles.extend(n.handles());
    }
    fixture::object(
        GROUP,
        group,
        network,
        |w| {
            w.bs(1);
            for v in [0, 0, 0, 0, 0, 83, 76, 0] {
                w.bl(v);
            }
            // Seven bits not known, then the next id (a sample's).
            w.bits(0b000_1001, 7);
            w.bl(45);
            w.bl(nodes.len() as i32);
            for n in nodes {
                n.write(w);
            }
        },
        &names,
        &handles,
    )
}

/// The drawing's file: its version, the group's nodes.
fn file(version: &str, nodes: &[N]) -> String {
    let dependencies: Vec<u64> = GEOMETRY_DEPS
        .iter()
        .chain(&VALUE_DEPS)
        .chain(&DIMENSION_DEPS)
        .copied()
        .collect();
    let group = group_object(GRP, NET, &dependencies, nodes);
    let mut objects = vec![
        "0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_ASSOCNETWORK|350|60".to_owned(),
        format!(
            "0|DICTIONARY|5|{DICT:X}|330|C|100|AcDbDictionary|280|1|281|1|3|ACAD_ASSOCNETWORK|\
             360|{NET:X}"
        ),
        plain(NETWORK, NET, DICT, &[], &[(4, 0)]),
        proxy(GRP, NET, GROUP, &group),
    ];
    for (dep, curve) in GEOMETRY_DEPS.iter().zip(CURVES) {
        objects.push(plain(GEOMETRY, *dep, GRP, &[], &[(4, curve)]));
    }
    for (dep, (variable, ..)) in VALUE_DEPS.iter().zip(VARIABLES) {
        objects.push(plain(VALUE, *dep, GRP, &[], &[(4, variable)]));
    }
    for (dep, dimension) in DIMENSION_DEPS.iter().zip(DIMENSIONS) {
        objects.push(plain(DEPENDENCY, *dep, GRP, &[], &[(4, dimension)]));
    }
    for (h, name, expression) in VARIABLES {
        objects.push(plain(
            VARIABLE,
            h,
            NET,
            &[name, expression, "AcDbCalc:1.0", ""],
            &[(4, NET), (3, 0)],
        ));
    }
    let class = |name: &str| format!("0|CLASS|1|{name}|2|{name}|3|ObjectDBX Classes|90|1025|91|1");
    let dim = |h: u64, rest: &str| {
        format!(
            "0|DIMENSION|5|{h:X}|8|{DYNAMIC_LAYER}|100|AcDbEntity|100|AcDbDimension|{rest}|\
             3|Standard"
        )
    };
    format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|{version}|9|$HANDSEED|5|400|0|ENDSEC
0|SECTION|2|CLASSES
{}
0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|5|26|102|{{ACAD_REACTORS|330|70|102|}}|8|0|10|0|20|0|11|10|21|0
0|LINE|5|27|8|0|10|10|20|0|11|10|21|5
0|CIRCLE|5|28|8|0|10|40|20|0|40|2
0|ARC|5|29|8|0|10|40|20|0|40|3|50|0|51|90
0|LINE|5|2A|8|0|10|0|20|5|11|10|21|5
0|LINE|5|2B|8|0|10|20|20|5|11|30|21|5
0|CIRCLE|5|2C|8|0|10|50|20|0|40|3
0|LINE|5|2D|8|0|10|47|20|3|11|53|21|3
{}
{}
{}
{}
0|ENDSEC
0|SECTION|2|OBJECTS
{}
0|ENDSEC
0|EOF",
        [
            "ACDBASSOCNETWORK",
            "ACDBASSOC2DCONSTRAINTGROUP",
            "ACDBASSOCVARIABLE",
            "ACDBASSOCGEOMDEPENDENCY",
            "ACDBASSOCVALUEDEPENDENCY",
            "ACDBASSOCDEPENDENCY",
        ]
        .map(class)
        .join("\n"),
        dim(
            0x30,
            "10|5|20|-2|11|5|21|-2|70|32|100|AcDbAlignedDimension|13|0|23|0|14|10|24|0|\
             100|AcDbRotatedDimension|50|0"
        ),
        dim(
            0x31,
            "10|12|20|0|11|12|21|2.5|70|32|100|AcDbAlignedDimension|13|10|23|0|14|10|24|5|\
             100|AcDbRotatedDimension|50|90"
        ),
        dim(
            0x32,
            "10|38|20|0|11|44|21|0|70|35|100|AcDbDiametricDimension|15|42|25|0|40|0"
        ),
        dim(
            0x33,
            "10|40|20|0|11|45|21|0|70|36|100|AcDbRadialDimension|15|43|25|0|40|0"
        ),
        objects.join("\n")
    )
}

fn read_file(version: &str, nodes: &[N]) -> super::DxfRead {
    read(&dxf(&file(version, nodes))).unwrap_or_else(|e| panic!("{e}"))
}

/// The drawing's constraints as (kind, parts, name, expression).
fn summary(d: &Drafting) -> BTreeSet<(String, Vec<Ref>, String, String)> {
    d.constraints
        .iter()
        .map(|c| {
            let (name, expression) = c
                .dimensional
                .as_ref()
                .map(|x| (x.name.clone(), x.expression.clone()))
                .unwrap_or_default();
            (c.kind.id().to_owned(), c.refs.clone(), name, expression)
        })
        .collect()
}

fn entry(
    kind: Kind,
    refs: &[Ref],
    name: &str,
    expression: &str,
) -> (String, Vec<Ref>, String, String) {
    (
        kind.id().to_owned(),
        refs.to_vec(),
        name.to_owned(),
        expression.to_owned(),
    )
}

fn whole(h: u64) -> Ref {
    Ref::whole(Handle(h))
}

fn part(h: u64, part: Part) -> Ref {
    Ref::new(Handle(h), part)
}

/// What the fixture's group reads as.
fn expected() -> BTreeSet<(String, Vec<Ref>, String, String)> {
    [
        entry(Kind::Horizontal, &[whole(L1)], "", ""),
        entry(Kind::Vertical, &[whole(L2)], "", ""),
        entry(
            Kind::Coincident,
            &[part(L1, Part::End), part(L2, Part::Start)],
            "",
            "",
        ),
        entry(
            Kind::Coincident,
            &[part(L4, Part::Start), whole(L3)],
            "",
            "",
        ),
        entry(Kind::Collinear, &[whole(L3), whole(L4)], "", ""),
        entry(Kind::Concentric, &[whole(C1), whole(A1)], "", ""),
        entry(Kind::Equal, &[whole(L1), whole(L3)], "", ""),
        entry(Kind::Equal, &[whole(A1), whole(C2)], "", ""),
        entry(Kind::Fix, &[part(L1, Part::Start)], "", ""),
        entry(Kind::Parallel, &[whole(L1), whole(L3)], "", ""),
        entry(Kind::Perpendicular, &[whole(L1), whole(L2)], "", ""),
        entry(Kind::Tangent, &[whole(C2), whole(L5)], "", ""),
        entry(
            Kind::HorizontalDistance,
            &[part(L1, Part::Start), part(L1, Part::End)],
            "width",
            "10",
        ),
        entry(
            Kind::VerticalDistance,
            &[part(L2, Part::Start), part(L2, Part::End)],
            "height",
            "width/2",
        ),
        entry(Kind::Diameter, &[whole(C1)], "dia", "4"),
        // Its expression uses a parameter of the file: its value. Its name
        // in the file, `rad`, is the unit of an expression: the next free
        // one of its kind.
        entry(Kind::Radius, &[whole(A1)], "rad1", "3"),
    ]
    .into_iter()
    .collect()
}

#[test]
fn every_kind_reads_from_the_file_s_group() {
    let first = read_file("AC1024", &nodes());
    let d = &first.drafting;
    assert_eq!(summary(d), expected());
    for c in d.constraints.iter() {
        if let Some(dim) = &c.dimensional {
            assert_eq!(dim.form, constraint::Form::Dynamic);
        }
        for h in c.entities() {
            assert!(
                d.model.get(h).unwrap().constrained_by.contains(&c.handle),
                "{}",
                h.hex()
            );
        }
    }
    for note in [
        "1 constraint group of the file read as 16 constraints",
        "1 expression of the file's constraints replaced by the value it gives: it uses a \
         parameter of the file or a form MitCad does not read",
        "1 parameter of the file left out: a drawing keeps its constraints' names only",
    ] {
        assert!(
            first.warnings.iter().any(|w| w == note),
            "{:?}",
            first.warnings
        );
    }
    assert!(
        !first
            .warnings
            .iter()
            .any(|w| w.contains("kept as they are")),
        "{:?}",
        first.warnings
    );
    // The network with all it owns, its dictionary's entry, the dynamic
    // dimensions and the reactors naming the dependencies are gone.
    assert_eq!(FileConstraints::of(d), FileConstraints::default());
    let gone = [NET, GRP]
        .into_iter()
        .chain(GEOMETRY_DEPS)
        .chain(VALUE_DEPS)
        .chain(DIMENSION_DEPS)
        .chain(VARIABLES.map(|v| v.0));
    for h in gone {
        assert!(d.objects.get(Handle(h)).is_none(), "{h:X}");
    }
    let dict = d.objects.get(Handle(DICT)).expect("the dictionary stays");
    assert!(!dict.groups.iter().any(|g| g.1 == "61"), "{dict:?}");
    for h in DIMENSIONS {
        assert!(d.model.get(Handle(h)).is_none(), "{h:X}");
    }
    assert!(
        d.model
            .get(Handle(L1))
            .unwrap()
            .common
            .attached
            .reactors
            .is_empty()
    );
}

#[test]
fn the_read_constraints_go_round_and_an_edit_goes_as_edited() {
    let mut d = read_file("AC1024", &nodes()).drafting;
    let text = write(&d, &WriteOptions::default());
    assert!(!text.contains("ACAD_PROXY_OBJECT"));
    assert!(export_notes(&d).is_empty(), "{:?}", export_notes(&d));
    let again = read(text.as_bytes()).unwrap();
    assert_eq!(summary(&again.drafting), expected());

    // Renamed: only the new name is written, no copy of the file's.
    let width = constraint::find(&d, &crate::space::SpaceId::Model, "width").expect("width");
    constraint::rename(&mut d, width, "span").unwrap();
    let edited = read(&write_bytes(&d, &WriteOptions::default())).unwrap();
    let names: Vec<String> = edited
        .drafting
        .constraints
        .iter()
        .filter_map(|c| c.name().map(str::to_owned))
        .collect();
    assert!(names.contains(&"span".to_owned()), "{names:?}");
    assert!(!names.contains(&"width".to_owned()), "{names:?}");
    assert_eq!(edited.drafting.constraints.len(), 16);
}

/// A group with a rigid set: kept, counted, written back; once a line it
/// holds is moved or erased, left out of the write with all its network
/// owns and the reactors naming them.
#[test]
fn a_group_mitcad_cannot_take_is_kept_until_what_it_holds_changes() {
    let mut nodes = nodes();
    nodes.push(N::Rigid(40, vec![1, 2]));
    let first = read_file("AC1024", &nodes);
    let mut d = first.drafting;
    assert!(d.constraints.is_empty());
    assert!(
        first.warnings.iter().any(|w| w
            == "1 constraint group of the file kept as they are and written back unchanged: \
                they hold objects or kinds MitCad's constraints do not take"),
        "{:?}",
        first.warnings
    );
    assert_eq!(FileConstraints::of(&d).groups, 1);
    assert_eq!(stale(&d).groups, 0);
    let text = write(&d, &WriteOptions::default());
    for h in [NET, GRP, 0x70] {
        assert!(
            text.contains(&format!("  0\nACAD_PROXY_OBJECT\n  5\n{h:X}\n")),
            "{h:X}"
        );
    }
    assert!(text.contains("330\n70\n"));
    // Its dynamic dimensions are written with it.
    for h in DIMENSIONS {
        assert!(text.contains(&dimension_record(h)), "{h:X}");
    }

    // A line it holds moved.
    d.model.modify(Handle(L1), |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end = [12.0, 0.0];
        }
    });
    let s = stale(&d);
    assert_eq!((s.groups, s.networks.clone()), (1, vec![Handle(NET)]));
    assert_eq!(s.dimensions, DIMENSIONS.map(Handle).to_vec());
    for note in [
        "1 constraint group of the file left out: an object they hold was erased or changed",
        "4 dimensions of the file left out with their constraint groups: they showed the \
         groups' dynamic constraints",
    ] {
        assert!(
            export_notes(&d).iter().any(|n| n == note),
            "{:?}",
            export_notes(&d)
        );
    }
    let text = write(&d, &WriteOptions::default());
    probe(text.as_bytes(), "stale-left-out");
    assert!(
        !text.contains("ACAD_PROXY_OBJECT"),
        "the network owns them all"
    );
    assert!(!text.contains("330\n70\n"), "no reactor names a dependency");
    assert!(!text.contains(&format!("360\n{NET:X}\n")));
    // Its dynamic dimensions left out with it, not plain dimensions; the
    // drawing keeps them for an undo.
    for h in DIMENSIONS {
        assert!(!text.contains(&dimension_record(h)), "{h:X}");
        assert!(d.model.get(Handle(h)).is_some(), "{h:X}");
    }
    let again = read(text.as_bytes()).unwrap();
    assert!(
        !again
            .drafting
            .model
            .iter()
            .any(|e| matches!(e.kind, EntityKind::Dimension(_))),
        "no dimension read back"
    );
    // Left out too in each version chosen (mitcad#5131).
    for v in DxfVersion::ALL {
        let options = WriteOptions {
            version: Some(v),
            ..WriteOptions::default()
        };
        let bytes = write_bytes(&d, &options);
        probe(&bytes, &format!("stale-left-out-{}", v.name()));
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("ACAD_PROXY_OBJECT"), "{v:?}");
        assert!(!text.contains(&format!("360\n{NET:X}\n")), "{v:?}");
        for h in DIMENSIONS {
            assert!(!text.contains(&dimension_record(h)), "{v:?} {h:X}");
        }
    }
    // The drawing itself keeps them: an undo brings the group back.
    assert_eq!(FileConstraints::of(&d).groups, 1);

    // A line it holds erased.
    let mut d = read_file("AC1024", &nodes).drafting;
    d.model.remove(Handle(L5));
    assert_eq!(stale(&d).groups, 1);
}

/// The fixture's file with the line `L5` replaced by another entity.
fn file_with_l5(entity: &str, blocks: &str) -> super::DxfRead {
    file_with_l5_nodes(entity, blocks, &nodes())
}

/// The same with the group's nodes given.
fn file_with_l5_nodes(entity: &str, blocks: &str, nodes: &[N]) -> super::DxfRead {
    let line = "0|LINE|5|2D|8|0|10|47|20|3|11|53|21|3";
    let text = file("AC1024", nodes);
    assert!(text.contains(line));
    let text = text.replace(line, entity).replace(
        "0|SECTION|2|ENTITIES",
        &format!("{blocks}\n0|SECTION|2|ENTITIES"),
    );
    read(&dxf(&text)).unwrap_or_else(|e| panic!("{e}"))
}

/// A group whose line is a polyline's segment, kept for its rigid set: stale
/// once that segment changes, not when another one does.
#[test]
fn a_polyline_s_group_is_stale_once_its_segment_changes() {
    let mut nodes = nodes();
    nodes.push(N::Rigid(40, vec![1, 2]));
    let first = file_with_l5_nodes(
        "0|LWPOLYLINE|5|2D|8|0|90|3|70|0|10|40|20|10|10|47|20|3|10|53|20|3",
        "",
        &nodes,
    );
    let mut d = first.drafting;
    assert!(d.constraints.is_empty());
    assert_eq!(FileConstraints::of(&d).groups, 1);
    assert_eq!(stale(&d).groups, 0);
    fn set_vertex(d: &mut Drafting, i: usize, at: [f64; 2]) {
        d.model.modify(Handle(L5), |e| {
            if let EntityKind::Polyline(p) = &mut e.kind {
                p.vertices[i].at = at;
            }
        });
    }
    // Another segment's end moved: the segment it holds is where it was.
    set_vertex(&mut d, 0, [41.0, 12.0]);
    assert_eq!(stale(&d).groups, 0);
    // Its segment's end moved.
    set_vertex(&mut d, 2, [54.0, 3.0]);
    let s = stale(&d);
    assert_eq!((s.groups, s.networks), (1, vec![Handle(NET)]));
    assert_eq!(s.dimensions, DIMENSIONS.map(Handle).to_vec());
}

/// A group whose line is a block's, through a block reference: kept, and
/// stale once the reference moves.
#[test]
fn a_block_reference_s_group_is_stale_once_the_reference_moves() {
    let first = file_with_l5(
        "0|INSERT|5|2D|8|0|2|Bar|10|50|20|3",
        "0|SECTION|2|BLOCKS\n0|BLOCK|8|0|2|Bar|70|0|10|0|20|0\n\
         0|LINE|8|0|10|-3|20|0|11|3|21|0\n0|ENDBLK\n0|ENDSEC",
    );
    let mut d = first.drafting;
    assert!(d.constraints.is_empty());
    assert_eq!(FileConstraints::of(&d).groups, 1);
    assert_eq!(stale(&d).groups, 0);
    d.model.modify(Handle(L5), |e| {
        if let EntityKind::Insert(i) = &mut e.kind {
            i.at = [51.0, 3.0];
        }
    });
    let s = stale(&d);
    assert_eq!((s.groups, s.networks), (1, vec![Handle(NET)]));
}

/// A group with a node whose layout is not known: kept and counted.
#[test]
fn a_group_of_a_layout_not_known_is_kept() {
    let mut nodes = nodes();
    nodes.push(rel(41, "AcSymmetricConstraint", &[1, 3, 9]));
    let first = read_file("AC1024", &nodes);
    assert!(first.drafting.constraints.is_empty());
    assert!(
        first.warnings.iter().any(|w| w
            == "1 constraint group of the file kept as they are and written back unchanged: \
                they are not read as constraints, as their layout in the file is not known"),
        "{:?}",
        first.warnings
    );
    assert_eq!(stale(&first.drafting).groups, 0);
}

/// A drawing of another version keeps its groups as they are.
#[test]
fn another_version_keeps_its_groups() {
    let first = read_file("AC1027", &nodes());
    assert!(first.drafting.constraints.is_empty());
    assert_eq!(FileConstraints::of(&first.drafting).groups, 1);
    assert_eq!(first.drafting.model.len(), 12);
    assert!(
        first
            .warnings
            .iter()
            .any(|w| w.starts_with("1 constraint group of the file kept as they are")),
        "{:?}",
        first.warnings
    );
}

/// The groups of the sample drawings of R2010 (the folder
/// `mitcad_testfiles/dwg/samples` in `MITCAD_DWG_SAMPLES`): those of a
/// space with lines, arcs and circles read, those of blocks and the one
/// with a rigid set kept and not stale (their polylines' segments and the
/// block reference's block compared with the nodes); the constraints read
/// go round.
#[test]
#[ignore = "needs the drawings of MITCAD_DWG_SAMPLES (the ctest core.drafting-samples)"]
fn the_sample_drawings_groups_read() {
    let Some(root) = std::env::var_os("MITCAD_DWG_SAMPLES") else {
        eprintln!("MITCAD_DWG_SAMPLES is not set: the sample drawings are skipped");
        return;
    };
    let root = std::path::PathBuf::from(root).join("a");
    for (file, groups, constraints, kept) in [
        ("mechanical_example-imperial.dwg", 1, 91, 0),
        ("architectural_example-imperial.dwg", 1, 62, 3),
        ("civil_example-imperial.dwg", 0, 0, 3),
    ] {
        let dwg = crate::dwg::read_file(root.join(file)).unwrap_or_else(|e| panic!("{e}"));
        let warnings = &dwg.dxf.warnings;
        let d = &dwg.dxf.drafting;
        assert_eq!(d.constraints.len(), constraints, "{file}: {warnings:?}");
        if groups > 0 {
            let note = format!("1 constraint group of the file read as {constraints} constraints");
            assert!(warnings.contains(&note), "{file}: {warnings:?}");
        }
        if kept > 0 {
            let note = format!("{kept} constraint groups of the file kept as they are");
            assert!(
                warnings.iter().any(|w| w.starts_with(&note)),
                "{file}: {warnings:?}"
            );
        }
        assert_eq!(FileConstraints::of(d).groups, kept, "{file}");
        assert_eq!(stale(d).groups, 0, "{file}");
        let again = read(&write_bytes(d, &WriteOptions::default())).unwrap();
        assert_eq!(summary(&again.drafting), summary(d), "{file}");
    }
}

/// The fixture's expected constraints with the tangent on `L5` on its
/// polyline's segment `segment`, and those added.
fn expected_on_segment(
    segment: u32,
    added: &[(String, Vec<Ref>, String, String)],
) -> BTreeSet<(String, Vec<Ref>, String, String)> {
    let mut out = expected();
    assert!(out.remove(&entry(Kind::Tangent, &[whole(C2), whole(L5)], "", "")));
    out.insert(entry(
        Kind::Tangent,
        &[whole(C2), part(L5, Part::Segment(segment))],
        "",
        "",
    ));
    out.extend(added.iter().cloned());
    out
}

/// A group whose line is an open polyline's segment reads on that exact
/// segment, its implicit points on the segment's vertices; written and read
/// again it is the same.
#[test]
fn a_polyline_s_segment_reads_as_that_segment() {
    let mut nodes = nodes();
    // The line's start and end, both fixed.
    nodes.extend([
        N::Point(17, 0, 8),
        N::Point(18, 1, 8),
        rel(38, "AcFixedConstraint", &[17]),
        rel(39, "AcFixedConstraint", &[18]),
    ]);
    let first = file_with_l5_nodes(
        "0|LWPOLYLINE|5|2D|8|0|90|3|70|0|10|40|20|10|10|47|20|3|10|53|20|3",
        "",
        &nodes,
    );
    let d = &first.drafting;
    let want = expected_on_segment(
        1,
        &[
            entry(Kind::Fix, &[part(L5, Part::Vertex(1))], "", ""),
            entry(Kind::Fix, &[part(L5, Part::Vertex(2))], "", ""),
        ],
    );
    assert_eq!(summary(d), want);
    assert!(
        first
            .warnings
            .iter()
            .any(|w| w == "1 constraint group of the file read as 18 constraints"),
        "{:?}",
        first.warnings
    );
    assert_eq!(FileConstraints::of(d), FileConstraints::default());
    let polyline = d.model.get(Handle(L5)).unwrap();
    assert_eq!(polyline.constrained_by.len(), 3);
    let again = read(&write_bytes(d, &WriteOptions::default())).unwrap();
    assert_eq!(summary(&again.drafting), want);
}

/// A closed polyline with a clockwise arc segment: the line and the arc on
/// their own segments, the arc's start (its segment's end) on the right
/// vertex, and the format's own coincidence at their shared vertex not
/// read as a constraint.
#[test]
fn a_closed_polyline_s_arc_segment_and_shared_vertex_read() {
    let mut nodes = nodes();
    nodes.extend([
        // The segment from (53, 3) clockwise to (59, 3): counter-clockwise
        // from (59, 3) to (53, 3) about (56, 3).
        N::Arc(
            17,
            GEOMETRY_DEPS[7],
            [56.0, 3.0],
            3.0,
            [59.0, 3.0],
            [53.0, 3.0],
        ),
        // The line's end and the arc's end: the vertex they share.
        N::Point(18, 1, 8),
        N::Point(19, 1, 17),
        // The arc's start.
        N::Point(42, 0, 17),
        N::Rel {
            id: 38,
            class: "AcPointCoincidenceConstraint",
            links: vec![18, 19],
            implied: true,
            datum: None,
            dependencies: None,
            direction: None,
        },
        rel(39, "AcFixedConstraint", &[42]),
    ]);
    let first = file_with_l5_nodes(
        "0|LWPOLYLINE|5|2D|8|0|90|5|70|1|10|47|20|3|10|53|20|3|42|-1|10|59|20|3|\
         10|59|20|-5|10|47|20|-5",
        "",
        &nodes,
    );
    let d = &first.drafting;
    let want = expected_on_segment(0, &[entry(Kind::Fix, &[part(L5, Part::Vertex(2))], "", "")]);
    assert_eq!(summary(d), want, "{:?}", first.warnings);
    assert_eq!(FileConstraints::of(d), FileConstraints::default());
    let again = read(&write_bytes(d, &WriteOptions::default())).unwrap();
    assert_eq!(summary(&again.drafting), want);

    // The format's coincidence of two different vertices is not its own:
    // the group stays as it is.
    let mut other = nodes;
    other.push(N::Point(43, 0, 8));
    if let Some(N::Rel { links, .. }) = other
        .iter_mut()
        .find(|n| matches!(n, N::Rel { id: 38, .. }))
    {
        *links = vec![43, 19];
    }
    let kept = file_with_l5_nodes(
        "0|LWPOLYLINE|5|2D|8|0|90|5|70|1|10|47|20|3|10|53|20|3|42|-1|10|59|20|3|\
         10|59|20|-5|10|47|20|-5",
        "",
        &other,
    );
    assert!(kept.drafting.constraints.is_empty());
    assert_eq!(FileConstraints::of(&kept.drafting).groups, 1);
}

/// A polyline with the node's segment twice, or a node on a segment's
/// middle: kept as it is, counted, and not stale.
#[test]
fn a_polyline_segment_mitcad_cannot_name_keeps_the_group() {
    let twice = "0|LWPOLYLINE|5|2D|8|0|90|5|70|0|10|40|20|10|10|47|20|3|10|53|20|3|\
                 10|47|20|3|10|53|20|3";
    let open = "0|LWPOLYLINE|5|2D|8|0|90|3|70|0|10|40|20|10|10|47|20|3|10|53|20|3";
    let mut middle = nodes();
    middle.extend([N::Point(17, 2, 8), rel(38, "AcFixedConstraint", &[17])]);
    for (entity, nodes) in [(twice, nodes()), (open, middle)] {
        let first = file_with_l5_nodes(entity, "", &nodes);
        assert!(first.drafting.constraints.is_empty(), "{entity}");
        assert!(
            first.warnings.iter().any(|w| w
                == "1 constraint group of the file kept as they are and written back unchanged: \
                    they hold objects or kinds MitCad's constraints do not take"),
            "{:?}",
            first.warnings
        );
        assert_eq!(FileConstraints::of(&first.drafting).groups, 1);
        assert_eq!(stale(&first.drafting).groups, 0);
    }
}
