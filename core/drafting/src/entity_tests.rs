// SPDX-License-Identifier: MIT
//! Tests of the drafting entities and tables (mitcad#4733): every entity
//! kind written and read back, the saved forms of the properties, what
//! each kind takes on the plane, and the tables of a new drawing.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::entity::*;
use crate::handle::Handle;
use crate::kinds::*;
use crate::outline::{Outline, bulge_segment};
use crate::query::Spatial;
use crate::raw::{Attached, RawEntity, RawGroup, RawObject, XData};
use crate::rect::{Extent, Rect};
use crate::space::{Drafting, SpaceId};
use crate::store::StoreItem;
use crate::tables::{BlockDef, Tables};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near_rect(e: Extent, min: [f64; 2], max: [f64; 2]) -> bool {
    match e {
        Extent::Rect(r) => {
            near(r.min[0], min[0])
                && near(r.min[1], min[1])
                && near(r.max[0], max[0])
                && near(r.max[1], max[1])
        }
        _ => false,
    }
}

/// The handles a sample drawing's entities name.
pub(crate) struct Names {
    pub layer: Handle,
    pub text_style: Handle,
    pub dim_style: Handle,
    pub block: Handle,
}

fn vertex(at: [f64; 2], bulge: f64) -> Vertex {
    Vertex {
        at,
        bulge,
        start_width: 0.0,
        end_width: 0.0,
    }
}

/// The first of the handles `every_kind(first, …)` gives what its
/// entities own (a block reference's attribute, the records after an
/// unknown entity): three, apart from the entities' own.
pub(crate) fn owned_from(first: u64) -> u64 {
    first + 0x400
}

/// One entity of every kind, most fields set, handles from `first` on
/// (and from [`owned_from`] for what they own).
pub(crate) fn every_kind(first: u64, n: &Names) -> Vec<Entity> {
    let owned = owned_from(first);
    let kinds = vec![
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 5.0],
        }),
        EntityKind::Polyline(Polyline {
            vertices: vec![
                Vertex {
                    at: [0.0, 0.0],
                    bulge: 0.0,
                    start_width: 0.5,
                    end_width: 1.0,
                },
                vertex([10.0, 0.0], 1.0),
                vertex([10.0, 10.0], -0.25),
            ],
            closed: true,
            width: 0.0,
            linetype_gen: false,
            curve: None,
        }),
        EntityKind::Circle(Circle {
            center: [5.0, 5.0],
            radius: 2.5,
        }),
        EntityKind::Arc(Arc {
            center: [0.0, 0.0],
            radius: 3.0,
            start_angle: 0.25,
            end_angle: 2.5,
        }),
        EntityKind::Ellipse(Ellipse {
            center: [1.0, 2.0],
            major_axis: [4.0, 0.0],
            ratio: 0.5,
            start: 0.0,
            end: std::f64::consts::TAU,
        }),
        EntityKind::Ellipse(Ellipse {
            center: [1.0, 2.0],
            major_axis: [0.0, 4.0],
            ratio: 0.25,
            start: 0.5,
            end: 2.0,
        }),
        EntityKind::Spline(Spline {
            degree: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control: vec![[0.0, 0.0], [1.0, 2.0], [3.0, 2.0], [4.0, 0.0]],
            weights: vec![1.0, 0.5, 0.5, 1.0],
            fit: vec![[0.0, 0.0], [4.0, 0.0]],
            closed: false,
            periodic: false,
            ..Default::default()
        }),
        EntityKind::Point(Point {
            at: [7.0, 7.0],
            angle: 0.1,
        }),
        EntityKind::XLine(InfiniteLine {
            base: [0.0, 1.0],
            direction: [1.0, 0.0],
        }),
        EntityKind::Ray(InfiniteLine {
            base: [0.0, 1.0],
            direction: [0.0, 1.0],
        }),
        EntityKind::Text(Text {
            at: [0.0, 20.0],
            align_at: Some([5.0, 20.0]),
            height: 2.5,
            text: "Ø20 H7 – 2×".to_string(),
            rotation: 0.2,
            width_factor: 0.8,
            oblique: 0.1,
            style: n.text_style,
            halign: 1,
            valign: 2,
            flags: 2,
        }),
        EntityKind::MText(MText {
            at: [0.0, 30.0],
            height: 3.5,
            width: 40.0,
            attachment: 5,
            rotation: 0.0,
            style: n.text_style,
            text: "{\\fArial|b1;Title}\\PSecond line".to_string(),
            line_spacing: 1.5,
            ..Default::default()
        }),
        EntityKind::Hatch(Hatch {
            pattern: "ANSI31".to_string(),
            solid: false,
            associative: true,
            style: 1,
            pattern_type: 1,
            angle: FRAC_PI_2,
            scale: 2.0,
            double: true,
            loops: vec![
                HatchLoop {
                    flags: 1,
                    boundary: Boundary::Edges {
                        edges: vec![
                            HatchEdge::Line {
                                start: [0.0, 0.0],
                                end: [10.0, 0.0],
                            },
                            HatchEdge::Arc {
                                center: [10.0, 5.0],
                                radius: 5.0,
                                start_angle: -FRAC_PI_2,
                                end_angle: FRAC_PI_2,
                                ccw: true,
                            },
                            HatchEdge::Ellipse {
                                center: [5.0, 10.0],
                                major_axis: [5.0, 0.0],
                                ratio: 0.2,
                                start: 0.0,
                                end: PI,
                                ccw: true,
                            },
                            HatchEdge::Spline {
                                degree: 1,
                                knots: vec![0.0, 0.0, 1.0, 1.0],
                                control: vec![[0.0, 10.0], [0.0, 0.0]],
                                weights: Vec::new(),
                            },
                        ],
                    },
                    sources: vec![Handle(0x40)],
                },
                HatchLoop {
                    flags: 2,
                    boundary: Boundary::Polyline {
                        vertices: vec![
                            vertex([4.0, 4.0], 0.0),
                            vertex([6.0, 4.0], 0.0),
                            vertex([6.0, 6.0], 0.0),
                        ],
                        closed: true,
                    },
                    sources: Vec::new(),
                },
            ],
            pattern_lines: vec![PatternLine {
                angle: PI / 4.0,
                base: [0.0, 0.0],
                offset: [-2.24, 2.24],
                dashes: vec![3.0, -1.0],
            }],
            seeds: vec![[1.0, 1.0]],
            gradient: None,
        }),
        EntityKind::Dimension(Box::new(Dimension {
            kind: DimKind::Linear,
            definition: [0.0, 15.0],
            text_at: [5.0, 15.0],
            p13: Some([0.0, 0.0]),
            p14: Some([10.0, 0.0]),
            p15: None,
            p16: None,
            rotation: 0.0,
            oblique: 0.0,
            text_rotation: 0.0,
            text: "<> TYP".to_string(),
            style: n.dim_style,
            block: Some(Handle(0x41)),
            measurement: Some(10.0),
            leader_length: 0.0,
            ordinate_x: false,
            text_moved: true,
            extra: Vec::new(),
            links: Vec::new(),
        })),
        EntityKind::Leader(Leader {
            vertices: vec![[0.0, 0.0], [5.0, 5.0], [8.0, 5.0]],
            arrow: true,
            spline: false,
            style: n.dim_style,
            annotation: Some(Handle(0x42)),
            hookline: true,
            extra: Vec::new(),
        }),
        EntityKind::Insert(Insert {
            block: n.block,
            at: [50.0, 50.0],
            scale: [2.0, 1.0],
            rotation: 0.3,
            columns: 2,
            rows: 3,
            column_spacing: 20.0,
            row_spacing: 15.0,
            attributes: vec![Attrib {
                handle: Handle(owned),
                tag: "PART".to_string(),
                text: "Bracket".to_string(),
                at: [50.0, 45.0],
                height: 2.5,
                rotation: 0.0,
                style: n.text_style,
                invisible: false,
            }],
            extent: Some(Rect::new([40.0, 40.0], [90.0, 100.0])),
        }),
        EntityKind::Wipeout(Wipeout::new(vec![
            [0.0, 0.0],
            [5.0, 0.0],
            [5.0, 3.0],
            [0.0, 3.0],
        ])),
        EntityKind::AttDef(Box::new(AttDef {
            text: Text {
                at: [1.0, 1.0],
                align_at: None,
                height: 2.5,
                text: "M8".to_string(),
                rotation: 0.0,
                width_factor: 1.0,
                oblique: 0.0,
                style: n.text_style,
                halign: 0,
                valign: 0,
                flags: 0,
            },
            tag: "SIZE".to_string(),
            prompt: "Thread size".to_string(),
            modes: 8,
            field_length: 0,
            lock_position: true,
        })),
        EntityKind::Solid(Solid {
            corners: [[0.0, 0.0], [4.0, 0.0], [0.0, 3.0], [4.0, 3.0]],
            thickness: 0.0,
        }),
        EntityKind::Trace(Solid {
            corners: [[0.0, -1.0], [10.0, -1.0], [0.0, 1.0], [10.0, 1.0]],
            thickness: 0.5,
        }),
        EntityKind::Image(Box::new(Image {
            at: [-0.5, -0.5],
            u: [0.1, 0.0],
            v: [0.0, 0.1],
            size: [640.0, 480.0],
            definition: Handle(0x44),
            reactor: Handle(0x45),
            display: 7,
            clipping: true,
            brightness: 60,
            contrast: 50,
            fade: 10,
            clip_type: 1,
            clip: vec![[-0.5, -0.5], [639.5, 479.5]],
            clip_inverted: false,
        })),
        EntityKind::MLine(MLine {
            style: Handle(0x46),
            scale: 20.0,
            justification: 1,
            flags: 1,
            start: [0.0, 0.0],
            vertices: [[0.0, 0.0], [100.0, 0.0], [100.0, 50.0]]
                .iter()
                .map(|at| MLineVertex {
                    at: *at,
                    direction: [1.0, 0.0],
                    miter: [0.0, 1.0],
                    elements: vec![
                        MLineParams {
                            params: vec![0.5, 0.0],
                            fill: Vec::new(),
                        },
                        MLineParams {
                            params: vec![-0.5, 0.0],
                            fill: Vec::new(),
                        },
                    ],
                })
                .collect(),
        }),
        EntityKind::Region(Region {
            body: vec![
                RawGroup::new(70, "1"),
                RawGroup::new(1, "21200 113 1 0"),
                RawGroup::new(3, "body"),
            ],
            loops: Vec::new(),
            stored: Vec::new(),
        }),
        EntityKind::Tolerance(Tolerance {
            at: [20.0, 20.0],
            text: "{\\Fgdt;j}%%v{\\Fgdt;n}0.1%%vA".to_string(),
            direction: [1.0, 0.0],
            style: n.dim_style,
            extent: Some(Rect::new([20.0, 17.5], [40.0, 22.5])),
        }),
        EntityKind::ArcDimension(Box::new(ArcDimension {
            dimension: Dimension {
                kind: DimKind::Linear,
                definition: [0.0, 12.0],
                text_at: [0.0, 13.0],
                p13: Some([10.0, 0.0]),
                p14: Some([-10.0, 0.0]),
                p15: Some([0.0, 0.0]),
                p16: None,
                rotation: 0.0,
                oblique: 0.0,
                text_rotation: 0.0,
                text: String::new(),
                style: n.dim_style,
                block: None,
                measurement: Some(31.4159),
                leader_length: 0.0,
                ordinate_x: false,
                text_moved: false,
                extra: Vec::new(),
                links: Vec::new(),
            },
            start_angle: 0.0,
            end_angle: PI,
            partial: false,
            has_leader: true,
            p17: Some([5.0, 15.0]),
        })),
        EntityKind::MLeader(Box::new(MLeader {
            style: Handle(0x47),
            leader_type: 1,
            landing: true,
            dogleg: true,
            arrow: None,
            arrow_size: 2.5,
            landing_gap: 1.0,
            scale: 1.0,
            content: MLeaderContent::Text {
                text: "Weld".to_string(),
                at: [12.0, 12.0],
                height: 2.5,
                style: n.text_style,
                width: 0.0,
                attachment: 1,
                rotation: 0.0,
            },
            leaders: vec![MLeaderBranch {
                landing: [10.0, 10.0],
                direction: [1.0, 0.0],
                dogleg_length: 2.0,
                lines: vec![vec![[0.0, 0.0], [5.0, 8.0]]],
            }],
            extra: Vec::new(),
        })),
        EntityKind::Table(Box::new(TableEntity {
            block: Some(Handle(0x48)),
            at: [0.0, 100.0],
            direction: [1.0, 0.0],
            style: Handle(0x49),
            row_heights: vec![9.0, 6.0],
            column_widths: vec![30.0, 20.0],
            cells: vec![
                TableCell {
                    kind: 1,
                    text: "Title".to_string(),
                    span: [2, 1],
                    merged: false,
                    block: None,
                    rotation: 0.0,
                },
                TableCell {
                    kind: 1,
                    text: String::new(),
                    span: [1, 1],
                    merged: true,
                    block: None,
                    rotation: 0.0,
                },
            ],
            extra: Vec::new(),
        })),
        EntityKind::Viewport(Box::new(Viewport {
            center: [148.5, 105.0],
            width: 250.0,
            height: 180.0,
            id: 2,
            status: 1,
            view_center: [50.0, 40.0],
            view_height: 360.0,
            twist: 0.0,
            view_direction: [0.0, 0.0, 1.0],
            view_target: [0.0, 0.0, 0.0],
            flags: 32864,
            frozen_layers: vec![Handle(0x4A)],
            clip: None,
            extra: vec![RawGroup::new(281, "0"), RawGroup::new(71, "1")],
        })),
        EntityKind::Unknown(RawEntity {
            dxf_type: "POLYLINE".to_string(),
            groups: vec![
                RawGroup::new(100, "AcDb3dPolyline"),
                RawGroup::new(66, "1"),
                RawGroup::new(10, "0.0"),
                RawGroup::new(20, "0.0"),
                RawGroup::new(30, "0.0"),
                RawGroup::new(70, "8"),
            ],
            followers: vec![
                RawObject {
                    kind: "VERTEX".to_string(),
                    handle: Handle(owned + 1),
                    groups: vec![
                        RawGroup::new(8, "0"),
                        RawGroup::new(100, "AcDbEntity"),
                        RawGroup::new(100, "AcDbVertex"),
                        RawGroup::new(100, "AcDb3dPolylineVertex"),
                        RawGroup::new(10, "1.5"),
                        RawGroup::new(20, "2.5"),
                        RawGroup::new(30, "3.5"),
                        RawGroup::new(70, "32"),
                    ],
                },
                RawObject {
                    kind: "SEQEND".to_string(),
                    handle: Handle(owned + 2),
                    groups: vec![RawGroup::new(8, "0")],
                },
            ],
        }),
    ];
    let commons = [
        Common::on(n.layer),
        Common {
            color: Color::Rgb([255, 128, 0]),
            linetype: LinetypeRef::ByBlock,
            lineweight: Lineweight::Hundredths(35),
            linetype_scale: 2.0,
            transparency: Transparency::Alpha(128),
            visible: false,
            ..Common::on(n.layer)
        },
        Common {
            color: Color::Index(1),
            linetype: LinetypeRef::Handle(Handle(0x20)),
            lineweight: Lineweight::ByBlock,
            transparency: Transparency::ByBlock,
            ..Common::on(n.layer)
        },
        Common {
            color: Color::ByBlock,
            lineweight: Lineweight::Default,
            ..Common::on(n.layer)
        },
        Common {
            plot_style: PlotStyleRef::Handle(Handle(0x4B)),
            attached: Attached {
                xdictionary: Handle(0x4C),
                reactors: vec![Handle(0x4D)],
                xdata: vec![XData {
                    app: "MITCAD_TEST".to_string(),
                    groups: vec![
                        RawGroup::new(1000, "kept as it is "),
                        RawGroup::new(1040, "2.5"),
                        RawGroup::new(1071, "42"),
                    ],
                }],
                app_groups: Vec::new(),
            },
            ..Common::on(n.layer)
        },
    ];
    kinds
        .into_iter()
        .enumerate()
        .map(|(i, kind)| Entity::new(Handle(first + i as u64), commons[i % 5].clone(), kind))
        .collect()
}

fn names() -> Names {
    Names {
        layer: Handle(0x10),
        text_style: Handle(0x11),
        dim_style: Handle(0x12),
        block: Handle(0x13),
    }
}

#[test]
fn every_kind_is_written_and_read_back_by_its_dxf_type() {
    let all = every_kind(0x100, &names());
    let mut types: Vec<&str> = all.iter().map(|e| e.kind.dxf_type()).collect();
    types.dedup();
    assert_eq!(
        types,
        [
            "LINE",
            "LWPOLYLINE",
            "CIRCLE",
            "ARC",
            "ELLIPSE",
            "SPLINE",
            "POINT",
            "XLINE",
            "RAY",
            "TEXT",
            "MTEXT",
            "HATCH",
            "DIMENSION",
            "LEADER",
            "INSERT",
            "WIPEOUT",
            "ATTDEF",
            "SOLID",
            "TRACE",
            "IMAGE",
            "MLINE",
            "REGION",
            "TOLERANCE",
            "ARC_DIMENSION",
            "MULTILEADER",
            "ACAD_TABLE",
            "VIEWPORT",
            "UNKNOWN"
        ]
    );
    // An unknown entity's type is its own in a DXF file.
    assert_eq!(all.last().unwrap().kind.dxf_name(), "POLYLINE");
    assert_eq!(all[0].kind.dxf_name(), "LINE");
    for e in &all {
        let text = serde_json::to_string(e).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["type"], e.kind.dxf_type(), "{text}");
        assert_eq!(value["handle"], e.handle.hex(), "{text}");
        let back: Entity = serde_json::from_str(&text).unwrap();
        assert_eq!(&back, e, "{text}");
    }
}

#[test]
fn properties_by_layer_are_left_out_and_others_written_as_dxf_keeps_them() {
    let line = Entity::new(
        Handle(0x1F),
        Common::on(Handle(0xA)),
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [1.0, 2.0],
        }),
    );
    assert_eq!(
        serde_json::to_string(&line).unwrap(),
        r#"{"handle":"1F","layer":"A","type":"LINE","start":[0.0,0.0],"end":[1.0,2.0]}"#
    );
    let all = every_kind(1, &names());
    let text = serde_json::to_string(&all[1]).unwrap();
    for part in [
        r##""color":"#ff8000""##,
        r#""linetype":"by_block""#,
        r#""lineweight":35"#,
        r#""linetype_scale":2.0"#,
        r#""transparency":{"alpha":128}"#,
        r#""visible":false"#,
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let text = serde_json::to_string(&all[2]).unwrap();
    for part in [
        r#""color":1"#,
        r#""linetype":{"handle":"20"}"#,
        r#""lineweight":-2"#,
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let text = serde_json::to_string(&all[3]).unwrap();
    assert!(text.contains(r#""color":0"#), "{text}");
    assert!(text.contains(r#""lineweight":-3"#), "{text}");
    // A plot style name, an extension dictionary, reactors and extended
    // data are kept as the file has them.
    let text = serde_json::to_string(&all[4]).unwrap();
    for part in [
        r#""plot_style":{"handle":"4B"}"#,
        r#""xdictionary":"4C""#,
        r#""reactors":["4D"]"#,
        r#""xdata":[{"app":"MITCAD_TEST","groups":[[1000,"kept as it is "],[1040,"2.5"],[1071,"42"]]}]"#,
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let mut owned = Vec::new();
    for e in &all {
        e.push_owned_handles(&mut owned);
    }
    let first = owned_from(1);
    assert_eq!(owned, [Handle(first), Handle(first + 1), Handle(first + 2)]);

    // Colours and line weights out of range are refused in words.
    let read = |json: &str| serde_json::from_str::<Color>(json);
    assert_eq!(read("256").unwrap(), Color::ByLayer);
    assert_eq!(read("0").unwrap(), Color::ByBlock);
    assert_eq!(read("255").unwrap(), Color::Index(255));
    assert_eq!(read(r##""#0A0b0C""##).unwrap(), Color::Rgb([10, 11, 12]));
    assert!(read("257").is_err());
    assert!(read(r##""#12345""##).is_err());
    assert!(read(r#""red""#).is_err());
    let weight = |json: &str| serde_json::from_str::<Lineweight>(json);
    assert_eq!(weight("-1").unwrap(), Lineweight::ByLayer);
    assert_eq!(weight("-2").unwrap(), Lineweight::ByBlock);
    assert_eq!(weight("-3").unwrap(), Lineweight::Default);
    assert_eq!(weight("211").unwrap(), Lineweight::Hundredths(211));
    assert!(weight("212").is_err());
    assert!(weight("-4").is_err());
    assert_eq!(Lineweight::Hundredths(35).mm(), Some(0.35));
    // The 24 standard weights only (mitcad#4900).
    let standard: Vec<i16> = (0..=211)
        .filter(|w| weight(&w.to_string()).is_ok())
        .collect();
    let want: Vec<i16> = STANDARD_LINEWEIGHTS.iter().map(|w| *w as i16).collect();
    assert_eq!(standard, want);
    assert_eq!(standard.len(), 24);
    let refused = weight("33").unwrap_err().to_string();
    assert!(refused.contains("standard weight"), "{refused}");
    // A file's other weight: the nearest standard one.
    assert_eq!(Lineweight::from_dxf(33), Some(Lineweight::Hundredths(35)));
    assert_eq!(Lineweight::from_dxf(32), Some(Lineweight::Hundredths(30)));
    assert_eq!(Lineweight::from_dxf(205), Some(Lineweight::Hundredths(200)));
    assert_eq!(Lineweight::from_dxf(-2), Some(Lineweight::ByBlock));
    assert_eq!(Lineweight::from_dxf(212), None);
    assert_eq!(Lineweight::from_dxf(-4), None);
}

#[test]
fn polyline_bulges_are_arcs() {
    // A half circle below the chord, counter-clockwise from left to right.
    let c = bulge_segment([0.0, 0.0], [2.0, 0.0], 1.0);
    let (lo, hi) = c.bounds();
    assert!(near(lo[0], 0.0) && near(lo[1], -1.0) && near(hi[0], 2.0) && near(hi[1], 0.0));
    // Clockwise: above it.
    let c = bulge_segment([0.0, 0.0], [2.0, 0.0], -1.0);
    let (lo, hi) = c.bounds();
    assert!(near(lo[1], 0.0) && near(hi[1], 1.0), "{lo:?} {hi:?}");
    // A quarter: the included angle is four times the bulge's arc tangent.
    let c = bulge_segment([1.0, 0.0], [0.0, 1.0], (PI / 8.0).tan());
    let (t0, t1) = c.domain();
    assert!(near(t1 - t0, FRAC_PI_2), "{t0} {t1}");
    assert!(near(c.point(t0)[0], 1.0) && near(c.point(t1)[1], 1.0));

    let wide = Entity::new(
        Handle(1),
        Common::on(Handle(2)),
        EntityKind::Polyline(Polyline {
            vertices: vec![vertex([0.0, 0.0], 1.0), vertex([2.0, 0.0], 0.0)],
            closed: false,
            width: 0.4,
            linetype_gen: false,
            curve: None,
        }),
    );
    assert!(
        near_rect(wide.extent(), [-0.2, -1.2], [2.2, 0.2]),
        "{:?}",
        wide.extent()
    );
    assert!(near(wide.distance([1.0, -1.5]), 0.3));
    assert!(near(wide.distance([1.0, -1.1]), 0.0));
}

#[test]
fn each_kind_takes_its_place_on_the_plane() {
    let all = every_kind(1, &names());
    let by_type = |t: &str| all.iter().find(|e| e.kind.dxf_type() == t).unwrap();
    // An arc over angle zero reaches its radius there.
    let arc = Entity::new(
        Handle(1),
        Common::on(Handle(2)),
        EntityKind::Arc(Arc {
            center: [0.0, 0.0],
            radius: 1.0,
            start_angle: 350f64.to_radians(),
            end_angle: 10f64.to_radians(),
        }),
    );
    let r = arc.extent().rect().unwrap();
    assert!(
        near(r.max[0], 1.0) && near(r.min[0], 10f64.to_radians().cos()),
        "{r:?}"
    );
    assert!(near(arc.distance([2.0, 0.0]), 1.0));
    // Past its ends: from the nearer end.
    let end = [10f64.to_radians().cos(), 10f64.to_radians().sin()];
    assert!(near(
        arc.distance([-2.0, 0.0]),
        (end[0] + 2.0).hypot(end[1])
    ));

    // Construction lines are unbounded, a ray only ahead of its base.
    assert_eq!(by_type("XLINE").extent(), Extent::Unbounded);
    let ray = by_type("RAY");
    assert_eq!(ray.extent(), Extent::Unbounded);
    assert!(near(ray.distance([0.0, -3.0]), 4.0));
    assert!(near(ray.distance([2.0, 5.0]), 2.0));
    assert!(ray.touches(&Rect::around([0.0, 100.0], 1.0)));
    assert!(!ray.touches(&Rect::around([0.0, -100.0], 1.0)));

    // A text's box from its letters and height.
    let text = Entity::new(
        Handle(1),
        Common::on(Handle(2)),
        EntityKind::Text(Text {
            at: [0.0, 0.0],
            align_at: None,
            height: 2.5,
            text: "ABCD".to_string(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            style: Handle(3),
            halign: 0,
            valign: 0,
            flags: 0,
        }),
    );
    // As wide as the sheets' font writes it (mitcad#4744).
    let w = crate::text::fonts::text_width("ABCD", 2.5);
    assert!(
        near_rect(text.extent(), [0.0, 0.0], [w, 2.5]),
        "{:?}",
        text.extent()
    );
    assert!(near(text.distance([3.0, 1.0]), 0.0));
    let mut turned = text.clone();
    if let EntityKind::Text(t) = &mut turned.kind {
        t.rotation = FRAC_PI_2;
    }
    assert!(
        near_rect(turned.extent(), [-2.5, 0.0], [0.0, w]),
        "{:?}",
        turned.extent()
    );
    let mut blank = text.clone();
    if let EntityKind::Text(t) = &mut blank.kind {
        t.text = "  ".to_string();
    }
    assert_eq!(blank.extent(), Extent::Empty);
    assert_eq!(blank.kind.outline(), Outline::Nothing);

    // A multiline text around its middle, two lines.
    let mtext = Entity::new(
        Handle(1),
        Common::on(Handle(2)),
        EntityKind::MText(MText {
            at: [10.0, 10.0],
            height: 2.0,
            width: 20.0,
            attachment: 5,
            rotation: 0.0,
            style: Handle(3),
            text: "{\\H2;A}\\PB".to_string(),
            line_spacing: 1.0,
            ..Default::default()
        }),
    );
    let h = 2.0 + 2.0 * 5.0 / 3.0;
    let box_ = [0.0, 10.0 - h / 2.0];
    assert!(
        near_rect(mtext.extent(), box_, [20.0, 10.0 + h / 2.0]),
        "{:?}",
        mtext.extent()
    );

    // A hatch is found inside its area, not inside its island.
    let hatch = Entity::new(
        Handle(1),
        Common::on(Handle(2)),
        EntityKind::Hatch(Hatch {
            pattern: "SOLID".to_string(),
            solid: true,
            associative: false,
            style: 0,
            pattern_type: 1,
            angle: 0.0,
            scale: 1.0,
            double: false,
            loops: [
                [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
                [[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]],
            ]
            .iter()
            .map(|corners| HatchLoop {
                flags: 2,
                boundary: Boundary::Polyline {
                    vertices: corners.iter().map(|p| vertex(*p, 0.0)).collect(),
                    closed: true,
                },
                sources: Vec::new(),
            })
            .collect(),
            pattern_lines: Vec::new(),
            seeds: Vec::new(),
            gradient: None,
        }),
    );
    assert!(near_rect(hatch.extent(), [0.0, 0.0], [10.0, 10.0]));
    assert!(near(hatch.distance([2.0, 2.0]), 0.0));
    assert!(near(hatch.distance([12.0, 5.0]), 2.0));
    assert!(
        near(hatch.distance([5.0, 5.0]), 1.0),
        "the island is not the hatch's"
    );
    assert!(hatch.touches(&Rect::around([2.0, 2.0], 0.5)));
    assert!(!hatch.touches(&Rect::around([5.0, 5.0], 0.5)));
    assert!(hatch.inside(&Rect::new([-1.0, -1.0], [11.0, 11.0])));
    assert!(!hatch.inside(&Rect::new([-1.0, -1.0], [9.0, 11.0])));

    // A spline whose knots do not fit is found by its control polygon.
    let spline = Entity::new(
        Handle(1),
        Common::on(Handle(2)),
        EntityKind::Spline(Spline {
            degree: 3,
            knots: vec![0.0, 1.0],
            control: vec![[0.0, 0.0], [1.0, 2.0], [3.0, 2.0], [4.0, 0.0]],
            weights: Vec::new(),
            fit: Vec::new(),
            closed: false,
            periodic: false,
            ..Default::default()
        }),
    );
    assert!(near_rect(spline.extent(), [0.0, 0.0], [4.0, 2.0]));
    assert!(near(spline.distance([2.0, 3.0]), 1.0));

    // Every kind of the sample has a place and is found at it.
    for e in &all {
        match e.extent() {
            Extent::Rect(r) => {
                assert!(e.touches(&r.inflate(1e-6)), "{}", e.kind.dxf_type());
                assert!(e.inside(&r.inflate(1e-6)), "{}", e.kind.dxf_type());
            }
            Extent::Unbounded => assert!(e.touches(&Rect::around([0.0, 0.0], 50.0))),
            // A region's body and an unknown entity are not read.
            Extent::Empty => assert!(
                matches!(e.kind, EntityKind::Region(_) | EntityKind::Unknown(_)),
                "{} takes no place",
                e.kind.dxf_type()
            ),
        }
    }

    // A solid is drawn 10, 11, 13, 12: its middle is inside it.
    let solid = by_type("SOLID");
    assert!(near_rect(solid.extent(), [0.0, 0.0], [4.0, 3.0]));
    assert!(near(solid.distance([2.0, 1.5]), 0.0));
    // An image by its pixels, a viewport by its size on the sheet.
    assert!(near_rect(
        by_type("IMAGE").extent(),
        [-0.5, -0.5],
        [63.5, 47.5]
    ));
    let viewport = by_type("VIEWPORT");
    assert!(near_rect(viewport.extent(), [23.5, 15.0], [273.5, 195.0]));
    if let EntityKind::Viewport(v) = &viewport.kind {
        assert_eq!(v.scale(), Some(2.0));
    }
    // A multiline's lines along its vertices' miters.
    assert!(near_rect(
        by_type("MLINE").extent(),
        [0.0, -0.5],
        [100.0, 50.5]
    ));
    // A table from its top left corner down.
    assert!(near_rect(
        by_type("ACAD_TABLE").extent(),
        [0.0, 85.0],
        [50.0, 100.0]
    ));
    // A multileader's leader from its arrow to the landing and its dogleg.
    let mleader = by_type("MULTILEADER");
    assert!(near(mleader.distance([0.0, 0.0]), 0.0));
    assert!(near(mleader.distance([12.0, 10.0]), 0.0));
}

#[test]
fn a_tolerance_takes_its_frames_place() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let style = d.tables.current_dim_style;
    let tolerance = Tolerance {
        at: [10.0, 10.0],
        text: "AB%%vC".to_string(),
        direction: [1.0, 0.0],
        style,
        extent: None,
    };
    let h = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Tolerance(tolerance.clone()),
        )
        .unwrap();
    let placed = d.model.get(h).unwrap();
    // 2.5 high letters: three of 1.5 and two boxes of 2.5, one frame
    // twice the text's height from a text height above its point.
    assert!(
        near_rect(placed.extent(), [10.0, 7.5], [19.5, 12.5]),
        "{:?}",
        placed.extent()
    );
    // Without its style: at its point.
    let lost = Tolerance {
        style: Handle(0xFFFF),
        ..tolerance
    };
    assert_eq!(d.tables.tolerance_extent(&lost), None);
}

#[test]
fn a_new_drawing_has_the_tables_a_dxf_file_needs() {
    let d = Drafting::new();
    let t = &d.tables;
    let layer = t.layers.get(t.current_layer).unwrap();
    assert_eq!(layer.name, "0");
    assert_eq!(layer.color, Color::Index(7));
    assert_eq!(
        t.linetypes.get(layer.linetype).map(|l| l.name.as_str()),
        Some("Continuous")
    );
    assert_eq!(
        t.text_styles.by_name("STANDARD").map(|s| s.handle),
        Some(t.current_text_style)
    );
    let dim = t.dim_styles.by_name("standard").unwrap();
    assert_eq!(dim.handle, t.current_dim_style);
    assert_eq!(dim.text_style, t.current_text_style);
    assert_eq!(dim.text_height, 2.5);
    // The ISO set's (mitcad#4900): standard names, millimetres.
    let dashes = |name: &str| t.linetypes.by_name(name).unwrap().pattern.clone();
    assert_eq!(dashes("dashed"), [12.7, -6.35]);
    assert_eq!(dashes("CENTER"), [31.75, -6.35, 6.35, -6.35]);
    assert!(near(t.linetypes.by_name("PHANTOM").unwrap().length(), 63.5));
    assert!(t.linetypes.by_name("CHAIN").is_none(), "no standard name");
    assert_eq!(t.linetypes.len(), 4);
    let mut handles = t.handles();
    let count = handles.len();
    handles.sort();
    handles.dedup();
    assert_eq!(handles.len(), count, "every handle once");
    assert!(handles.iter().all(|h| *h < d.seed.peek()));

    // The tables are written and read back; a handle twice is refused.
    let text = serde_json::to_string(&**t).unwrap();
    let back: Tables = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, &**t);
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let first = value["layers"][0].clone();
    value["layers"].as_array_mut().unwrap().push(first);
    let err = serde_json::from_value::<Tables>(value)
        .unwrap_err()
        .to_string();
    assert!(err.contains("two table entries"), "{err}");
}

#[test]
fn a_block_reference_takes_its_blocks_place() {
    let mut d = Drafting::new();
    let block = d.next_handle();
    let line = d.next_handle();
    let layer = d.tables.current_layer;
    let mut def = BlockDef::new(block, "Plate", [0.0, 0.0]);
    def.entities.push(Entity::new(
        line,
        Common::on(layer),
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 5.0],
        }),
    ));
    d.tables_mut().blocks.insert(def);
    let insert = Insert {
        block,
        at: [100.0, 100.0],
        scale: [2.0, 2.0],
        rotation: FRAC_PI_2,
        columns: 2,
        rows: 1,
        column_spacing: 30.0,
        row_spacing: 0.0,
        attributes: Vec::new(),
        extent: None,
    };
    let h = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Insert(insert),
        )
        .unwrap();
    let placed = d.model.get(h).unwrap();
    assert!(
        near_rect(placed.extent(), [90.0, 100.0], [100.0, 150.0]),
        "{:?}",
        placed.extent()
    );
    assert_eq!(d.model.crossing(&Rect::around([95.0, 140.0], 1.0)), [h]);
    let point = EntityKind::Point(Point {
        at: [0.0, 0.0],
        angle: 0.0,
    });
    let paper = SpaceId::Paper("A1".to_string());
    assert_eq!(
        d.add(&paper, Common::on(layer), point),
        None,
        "no such paper space"
    );
    // Without its block a reference is found at its insertion point.
    let mut lost = (**d.model.get(h).unwrap()).clone();
    if let EntityKind::Insert(i) = &mut lost.kind {
        i.block = Handle(0xFFFF);
    }
    d.place(&mut lost);
    assert!(near_rect(lost.extent(), [100.0, 100.0], [100.0, 100.0]));
}

#[test]
fn line_types_follow_the_drawings_measurement() {
    use crate::header::Measurement;
    use crate::tables::{IMPERIAL_LINETYPES, ISO_LINETYPES, linetype_library};
    use crate::units::{DrawingUnits, Units};

    // An inch drawing: the imperial set, inches.
    let d = Drafting::new_in(DrawingUnits::of(Units::Inches), Handle(1));
    assert_eq!(d.header.measurement, Measurement::Imperial);
    let t = &d.tables;
    let names: Vec<&str> = t.linetypes.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Continuous", "DASHED", "CENTER", "PHANTOM"]);
    assert_eq!(t.linetypes.by_name("DASHED").unwrap().pattern, [0.5, -0.25]);
    // A metre drawing and a unitless one: the ISO set.
    for unit in [Units::Meters, Units::Unitless] {
        let d = Drafting::new_in(DrawingUnits::of(unit), Handle(1));
        assert_eq!(d.header.measurement, Measurement::Metric);
        assert_eq!(
            d.tables.linetypes.by_name("DASHED").unwrap().pattern,
            [12.7, -6.35]
        );
    }

    // Each set: standard names, once each, dashes and gaps that alternate.
    for set in [&ISO_LINETYPES[..], &IMPERIAL_LINETYPES[..]] {
        let mut names: Vec<String> = set.iter().map(|(n, ..)| n.to_uppercase()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), set.len());
        assert!(!names.iter().any(|n| n == "CHAIN"));
        for (name, _, pattern) in set {
            assert_eq!(pattern.len() % 2, 0, "{name}");
            for (i, d) in pattern.iter().enumerate() {
                assert_eq!(i % 2 == 1, *d < 0.0, "{name}: {pattern:?}");
            }
        }
    }
    for name in ["CENTER", "HIDDEN", "DASHED", "PHANTOM"] {
        let iso = ISO_LINETYPES.iter().find(|(n, ..)| *n == name).unwrap();
        let imperial = IMPERIAL_LINETYPES
            .iter()
            .find(|(n, ..)| *n == name)
            .unwrap();
        for (a, b) in iso.2.iter().zip(imperial.2) {
            assert!(near(*a, b * 25.4), "{name}: the same line in millimetres");
        }
    }
    assert!(ISO_LINETYPES.iter().any(|(n, ..)| *n == "ACAD_ISO02W100"));
    assert_eq!(linetype_library(Measurement::Imperial).len(), 9);

    // Loaded from the set when wanted: once, with a new handle.
    let mut d = Drafting::new();
    let mut seed = d.seed;
    let hidden = d
        .tables_mut()
        .load_linetype(&mut seed, "hidden", Measurement::Metric)
        .unwrap();
    d.seed = seed;
    assert_eq!(d.tables.linetypes.get(hidden).unwrap().name, "HIDDEN");
    let mut seed = d.seed;
    let again = d
        .tables_mut()
        .load_linetype(&mut seed, "HIDDEN", Measurement::Metric);
    assert_eq!(again, Some(hidden));
    assert_eq!(
        d.tables_mut()
            .load_linetype(&mut seed, "BORDER", Measurement::Metric),
        None,
        "the ISO set has no BORDER"
    );
}
