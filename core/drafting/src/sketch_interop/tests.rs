// SPDX-License-Identifier: MIT
//! Tests of sketch interop (mitcad#4754): each sketch curve comes as the
//! drafting entity of its shape and lies where the curve lies; a sketch's
//! clip carries its layers and millimeters and pastes as any clip, scaled
//! into an inch drawing; a drawing's clip comes as the sketch's DXF import
//! takes it, scaled to millimeters, block references broken up and what a
//! sketch has no place for counted; and curves go there and back unchanged.
//! A sketch's construction geometry and center lines carry MitCad's mark
//! through a paste, a copy and a DXF file, and the mark, not the layer,
//! gives each piece its role (mitcad#5190).

use super::*;
use crate::clipboard::{copy, paste};
use crate::entity::{InfiniteLine, Polyline, Text, Vertex};
use crate::space::{Drafting, SpaceId};
use crate::tables::BlockDef;
use crate::units::{DrawingUnits, Units};
use mitcad_geom2d::geometry::Nurbs;

/// Whether `p` lies on `curve`.
fn on(curve: &Curve2, p: P2) -> bool {
    curve.closest(p).1 < 1e-7
}

/// The one curve an entity kind takes on the plane.
fn only_curve(kind: &EntityKind) -> Curve2 {
    match kind.outline() {
        Outline::Curves { curves, .. } if curves.len() == 1 => curves[0].clone(),
        other => panic!("one curve, not {other:?}"),
    }
}

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// A cubic spline through four control points, clamped.
fn cubic() -> Curve2 {
    Curve2::Nurbs(Nurbs {
        degree: 3,
        control: vec![[0.0, 0.0], [10.0, 20.0], [30.0, -10.0], [40.0, 5.0]],
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    })
}

fn curves() -> Vec<Curve2> {
    vec![
        Curve2::Line {
            a: [1.0, 2.0],
            b: [11.0, 7.0],
        },
        Curve2::Circle {
            center: [5.0, 5.0],
            radius: 3.0,
            start: 0.7,
        },
        // An arc across the angle 0.
        Curve2::Arc {
            center: [0.0, 0.0],
            radius: 4.0,
            start: -0.5,
            end: 1.0,
        },
        // A longer second axis: the drafting ellipse's major axis is it.
        Curve2::Ellipse {
            center: [2.0, 3.0],
            major: 10.0,
            minor: 20.0,
            rotation: 0.3,
        },
        Curve2::EllipticalArc {
            center: [2.0, 3.0],
            major: 10.0,
            minor: 20.0,
            rotation: 0.3,
            start: 0.2,
            end: 2.5,
        },
        Curve2::EllipticalArc {
            center: [-4.0, 1.0],
            major: 8.0,
            minor: 3.0,
            rotation: -1.1,
            // Across the parameter 2π.
            start: 5.0,
            end: 7.0,
        },
        cubic(),
    ]
}

#[test]
fn each_sketch_curve_comes_as_the_entity_of_its_shape_where_the_curve_lies() {
    for curve in curves() {
        let kind = kind_of_curve(&curve).unwrap_or_else(|| panic!("{curve:?}"));
        let same_kind = matches!(
            (&curve, &kind),
            (Curve2::Line { .. }, EntityKind::Line(_))
                | (Curve2::Circle { .. }, EntityKind::Circle(_))
                | (Curve2::Arc { .. }, EntityKind::Arc(_))
                | (Curve2::Ellipse { .. }, EntityKind::Ellipse(_))
                | (Curve2::EllipticalArc { .. }, EntityKind::Ellipse(_))
                | (Curve2::Nurbs(_), EntityKind::Spline(_))
        );
        assert!(same_kind, "{curve:?} came as {kind:?}");
        let drawn = only_curve(&kind);
        let (lo, hi) = curve.domain();
        for p in curve.sample(lo, hi) {
            assert!(on(&drawn, p), "{p:?} of {curve:?} is off {drawn:?}");
        }
        // The same ends, in the same order.
        if let (Some(a), Some(b)) = (curve.ends(), drawn.ends()) {
            assert!(near(a.0, b.0) && near(a.1, b.1), "{curve:?}: {a:?} {b:?}");
        }
    }
    // The longer axis is the major one.
    let Some(EntityKind::Ellipse(e)) = kind_of_curve(&curves()[3]) else {
        panic!("an ellipse")
    };
    assert!((e.ratio - 0.5).abs() < 1e-12, "{e:?}");
    assert!((e.major_axis[0].hypot(e.major_axis[1]) - 20.0).abs() < 1e-12);
}

#[test]
fn a_curve_without_size_or_with_knots_that_do_not_fit_comes_as_nothing() {
    let flat = Curve2::Circle {
        center: [0.0, 0.0],
        radius: 0.0,
        start: 0.0,
    };
    assert_eq!(kind_of_curve(&flat), None);
    let Curve2::Nurbs(mut n) = cubic() else {
        unreachable!()
    };
    n.knots.pop();
    assert_eq!(kind_of_curve(&Curve2::Nurbs(n)), None);
    let lost = Curve2::Line {
        a: [f64::NAN, 0.0],
        b: [1.0, 0.0],
    };
    assert_eq!(kind_of_curve(&lost), None);
}

#[test]
fn a_sketch_clip_carries_its_layers_in_millimeters_and_counts_what_it_leaves_out() {
    let pieces = vec![
        SketchPiece::Curve {
            curve: curves()[0].clone(),
            construction: false,
        },
        SketchPiece::Curve {
            curve: curves()[1].clone(),
            construction: true,
        },
        SketchPiece::Point {
            at: [3.0, 4.0],
            construction: false,
        },
        SketchPiece::Curve {
            curve: Curve2::Circle {
                center: [0.0, 0.0],
                radius: -1.0,
                start: 0.0,
            },
            construction: false,
        },
    ];
    let clip = sketch_clip(&pieces, [1.0, 2.0]).unwrap();
    assert_eq!(clip.source, ClipSource::Sketch);
    assert_eq!(clip.mm_per_unit, Some(1.0));
    assert_eq!(clip.base, [1.0, 2.0]);
    assert_eq!(clip.entities.len(), 3);
    assert_eq!(clip.left_out, 1);
    let names: Vec<&str> = clip.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, [SKETCH_LAYER, CONSTRUCTION_LAYER]);
    let layer_of = |i: usize| {
        let h = clip.entities[i].common.layer;
        clip.layers
            .iter()
            .find(|l| l.handle == h)
            .unwrap()
            .name
            .clone()
    };
    assert_eq!(layer_of(0), SKETCH_LAYER);
    assert_eq!(layer_of(1), CONSTRUCTION_LAYER);
    assert!(matches!(clip.entities[2].kind, EntityKind::Point(_)));
    // Every handle once, the layers' too.
    let mut handles: Vec<Handle> = clip.entities.iter().map(|e| e.handle).collect();
    handles.extend(clip.layers.iter().map(|l| l.handle));
    let count = handles.len();
    handles.sort();
    handles.dedup();
    assert_eq!(handles.len(), count);

    // Read back from its JSON, as the clipboard gives it.
    let json = serde_json::to_value(&clip).unwrap();
    assert_eq!(json["source"], "sketch");
    assert_eq!(Clip::from_json(json).unwrap(), clip);

    // Nothing to copy, or nothing a drawing can hold: refused in words.
    assert!(sketch_clip(&[], [0.0, 0.0]).is_err());
    let error = sketch_clip(&pieces[3..], [0.0, 0.0]).unwrap_err();
    assert!(error.contains("cannot be copied"), "{error}");
}

#[test]
fn a_sketch_clip_pastes_into_an_inch_drawing_scaled_on_its_own_layer_0() {
    let pieces = vec![
        SketchPiece::Curve {
            curve: Curve2::Line {
                a: [10.0, 10.0],
                b: [35.4, 10.0],
            },
            construction: false,
        },
        SketchPiece::Curve {
            curve: Curve2::Circle {
                center: [10.0, 10.0],
                radius: 12.7,
                start: 0.0,
            },
            construction: true,
        },
    ];
    let clip = sketch_clip(&pieces, [10.0, 10.0]).unwrap();
    let mut d = Drafting::new_in(DrawingUnits::of(Units::Inches), Handle(1));
    let layer0 = d.tables.current_layer;
    let layers_before = d.tables.layers.len();
    let pasted = paste(&mut d, &SpaceId::Model, &clip, [1.0, 1.0]).unwrap();
    assert_eq!(pasted.len(), 2);
    let line = d.model.get(pasted[0]).unwrap();
    let EntityKind::Line(l) = &line.kind else {
        panic!("a line")
    };
    assert!(
        near(l.start, [1.0, 1.0]) && near(l.end, [2.0, 1.0]),
        "{l:?}"
    );
    // The drawing's own layer 0; the construction layer added.
    assert_eq!(line.common.layer, layer0);
    assert_eq!(d.tables.layers.len(), layers_before + 1);
    let circle = d.model.get(pasted[1]).unwrap();
    let EntityKind::Circle(c) = &circle.kind else {
        panic!("a circle")
    };
    assert!((c.radius - 0.5).abs() < 1e-12 && near(c.center, [1.0, 1.0]));
    let layer = d.tables.layers.get(circle.common.layer).unwrap();
    assert_eq!(layer.name, CONSTRUCTION_LAYER);
}

/// An inch drawing with a line, a polyline with a half circle, a circle, a
/// text, a block reference of a block holding a circle (at 5,0 and twice
/// its size) and a construction line, copied with the base point 1,1.
fn inch_clip() -> Clip {
    let mut d = Drafting::new_in(DrawingUnits::of(Units::Inches), Handle(1));
    let l0 = d.tables.current_layer;
    let style = d.tables.current_text_style;
    let add =
        |d: &mut Drafting, kind: EntityKind| d.add(&SpaceId::Model, Common::on(l0), kind).unwrap();
    let mut handles = vec![
        add(
            &mut d,
            EntityKind::Line(Line {
                start: [0.0, 0.0],
                end: [2.0, 0.0],
            }),
        ),
        add(
            &mut d,
            EntityKind::Polyline(Polyline {
                vertices: vec![
                    Vertex {
                        bulge: 1.0,
                        ..Vertex::at([0.0, 1.0])
                    },
                    Vertex::at([2.0, 1.0]),
                    Vertex::at([2.0, 3.0]),
                ],
                closed: false,
                width: 0.25,
                linetype_gen: false,
                curve: None,
            }),
        ),
        add(
            &mut d,
            EntityKind::Circle(Circle {
                center: [4.0, 4.0],
                radius: 1.0,
            }),
        ),
        add(
            &mut d,
            EntityKind::Text(Text {
                at: [1.0, 5.0],
                align_at: None,
                height: 0.5,
                text: "Plate %%c10".to_string(),
                rotation: 0.0,
                width_factor: 1.0,
                oblique: 0.0,
                style,
                halign: 0,
                valign: 0,
                flags: 0,
            }),
        ),
    ];
    let block = d.next_handle();
    let mut def = BlockDef::new(block, "Washer", [0.0, 0.0]);
    let inner = d.next_handle();
    def.entities.push(Entity::new(
        inner,
        Common::on(l0),
        EntityKind::Circle(Circle {
            center: [0.0, 0.0],
            radius: 0.5,
        }),
    ));
    d.tables_mut().blocks.insert(def);
    handles.push(add(
        &mut d,
        EntityKind::Insert(Insert {
            block,
            at: [5.0, 0.0],
            scale: [2.0, 2.0],
            rotation: 0.0,
            columns: 1,
            rows: 1,
            column_spacing: 0.0,
            row_spacing: 0.0,
            attributes: Vec::new(),
            extent: None,
        }),
    ));
    handles.push(add(
        &mut d,
        EntityKind::XLine(InfiniteLine {
            base: [0.0, 0.0],
            direction: [1.0, 0.0],
        }),
    ));
    copy(&d, &SpaceId::Model, &handles, [1.0, 1.0]).unwrap()
}

#[test]
fn a_drawings_clip_comes_in_millimeters_with_its_blocks_broken_up_and_the_rest_counted() {
    let clip = inch_clip();
    assert_eq!(clip.mm_per_unit, Some(25.4));
    let flat = clip_drawing(&clip);
    assert!(near(flat.base, [25.4, 25.4]), "{:?}", flat.base);
    // The construction line has no place in a sketch.
    assert_eq!(flat.left_out, 1);
    assert_eq!(flat.drawing.units, DxfUnits::Millimeters);
    let g: Vec<&Geometry> = flat.drawing.entities.iter().map(|e| &e.geometry).collect();
    // The line; the polyline's arc and line; the circle; the text; the
    // block's circle.
    assert_eq!(g.len(), 6, "{g:?}");
    let Geometry::Line { start, end } = g[0] else {
        panic!("a line: {:?}", g[0])
    };
    assert!(start.distance(Point2::new(0.0, 0.0)) < 1e-9);
    assert!(end.distance(Point2::new(50.8, 0.0)) < 1e-9);
    let Geometry::Arc { center, radius, .. } = g[1] else {
        panic!("the polyline's arc: {:?}", g[1])
    };
    assert!(center.distance(Point2::new(25.4, 25.4)) < 1e-9 && (radius - 25.4).abs() < 1e-9);
    assert!(matches!(g[2], Geometry::Line { .. }), "{:?}", g[2]);
    let Geometry::Circle { center, radius } = g[3] else {
        panic!("a circle: {:?}", g[3])
    };
    assert!(center.distance(Point2::new(101.6, 101.6)) < 1e-9 && (radius - 25.4).abs() < 1e-9);
    let Geometry::Text(t) = g[4] else {
        panic!("a text: {:?}", g[4])
    };
    assert!((t.height - 12.7).abs() < 1e-9, "{t:?}");
    assert!(
        t.content.starts_with("Plate ") && t.content.ends_with("10"),
        "{t:?}"
    );
    assert!(!t.content.contains("%%"), "{t:?}");
    // The block's circle, where the reference puts it, twice its size.
    let Geometry::Circle { center, radius } = g[5] else {
        panic!("the block's circle: {:?}", g[5])
    };
    assert!(
        center.distance(Point2::new(127.0, 0.0)) < 1e-9,
        "{center:?}"
    );
    assert!((radius - 25.4).abs() < 1e-9);
}

#[test]
fn sketch_curves_go_into_a_drawing_and_back_unchanged() {
    let pieces: Vec<SketchPiece> = curves()
        .into_iter()
        .map(|curve| SketchPiece::Curve {
            curve,
            construction: false,
        })
        .collect();
    let clip = sketch_clip(&pieces, [3.0, 4.0]).unwrap();
    let flat = clip_drawing(&clip);
    assert_eq!(flat.left_out, 0);
    assert_eq!(flat.base, [3.0, 4.0]);
    assert_eq!(flat.drawing.entities.len(), pieces.len());
    for (piece, entity) in pieces.iter().zip(&flat.drawing.entities) {
        let SketchPiece::Curve { curve, .. } = piece else {
            unreachable!()
        };
        // A spline by the same control points, knots and weights.
        if let Geometry::Spline(spline) = &entity.geometry {
            let Curve2::Nurbs(n) = curve else {
                panic!("{curve:?} came back as a spline")
            };
            let control: Vec<P2> = spline.control_points.iter().map(|p| [p.x, p.y]).collect();
            assert_eq!(control, n.control);
            assert_eq!(spline.knots, n.knots);
            assert_eq!(spline.degree as usize, n.degree);
            continue;
        }
        let back = match &entity.geometry {
            Geometry::Line { start, end } => Curve2::Line {
                a: [start.x, start.y],
                b: [end.x, end.y],
            },
            Geometry::Circle { center, radius } => Curve2::Circle {
                center: [center.x, center.y],
                radius: *radius,
                start: 0.0,
            },
            Geometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => Curve2::Arc {
                center: [center.x, center.y],
                radius: *radius,
                start: *start_angle,
                end: *end_angle,
            },
            Geometry::Ellipse {
                center,
                major_axis,
                ratio,
                start_param,
                end_param,
            } => Curve2::EllipticalArc {
                center: [center.x, center.y],
                major: major_axis.length(),
                minor: major_axis.length() * ratio,
                rotation: major_axis.angle(),
                start: *start_param,
                end: *end_param,
            },
            other => panic!("{other:?}"),
        };
        // Each point of the curve on what came back, from its start to its
        // end: the other part of an arc's circle is not it.
        let (lo, hi) = curve.domain();
        for p in curve.sample(lo, hi) {
            assert!(on(&back, p), "{p:?} of {curve:?} is not on {back:?}");
        }
        if let Some(a) = curve.ends() {
            let b = back.ends().expect("an open curve");
            assert!(near(a.0, b.0) && near(a.1, b.1), "{curve:?}: {a:?} {b:?}");
        }
    }
}

// --- Construction geometry there and back (mitcad#5190) --------------------

/// A profile line, a construction line, a center line, a construction
/// point and a profile point.
fn marked_pieces() -> Vec<SketchPiece> {
    let line = |y: f64| Curve2::Line {
        a: [0.0, y],
        b: [30.0, y],
    };
    vec![
        SketchPiece::Curve {
            curve: line(0.0),
            construction: false,
        },
        SketchPiece::Curve {
            curve: line(10.0),
            construction: true,
        },
        SketchPiece::CenterLine { curve: line(20.0) },
        SketchPiece::Point {
            at: [50.0, 50.0],
            construction: true,
        },
        SketchPiece::Point {
            at: [60.0, 50.0],
            construction: false,
        },
    ]
}

/// The roles the marks of a space's entities say, in draw order.
fn marks_of(d: &Drafting) -> Vec<Option<SketchRole>> {
    d.model
        .iter()
        .map(|e| SketchRole::of(&e.common.attached))
        .collect()
}

#[test]
fn a_sketchs_construction_geometry_and_center_lines_carry_their_mark() {
    let clip = sketch_clip(&marked_pieces(), [0.0, 0.0]).unwrap();
    let marks: Vec<Option<SketchRole>> = clip
        .entities
        .iter()
        .map(|e| SketchRole::of(&e.common.attached))
        .collect();
    assert_eq!(
        marks,
        [
            None,
            Some(SketchRole::Construction),
            Some(SketchRole::CenterLine),
            Some(SketchRole::Construction),
            None
        ]
    );
    // The center line on the layer `construction`, as the sketch's DXF
    // export puts it.
    let center = clip.entities[2].common.layer;
    let layer = clip.layers.iter().find(|l| l.handle == center).unwrap();
    assert_eq!(layer.name, CONSTRUCTION_LAYER);
    // The mark as extended data of MitCad's own application.
    let x = clip.entities[2]
        .common
        .attached
        .xdata_of(SKETCH_APP)
        .unwrap();
    assert_eq!(x.groups, [RawGroup::new(1000, "centerline")]);
    // Kept in the clip's JSON.
    let json = serde_json::to_value(&clip).unwrap();
    assert_eq!(Clip::from_json(json).unwrap(), clip);

    // An unknown mark is construction geometry; the application's name in
    // any case.
    let unknown = Attached {
        xdata: vec![XData {
            app: "mitcad_sketch".to_string(),
            groups: vec![RawGroup::new(1000, "helper")],
        }],
        ..Attached::default()
    };
    assert_eq!(SketchRole::of(&unknown), Some(SketchRole::Construction));
    assert_eq!(SketchRole::of(&Attached::default()), None);
    assert_eq!(SketchRole::Profile.xdata(), None);
}

#[test]
fn the_mark_goes_through_a_paste_a_copy_and_a_dxf_file_and_decides_the_role() {
    let clip = sketch_clip(&marked_pieces(), [0.0, 0.0]).unwrap();
    let mut d = Drafting::new_in(DrawingUnits::of(Units::Millimeters), Handle(1));
    let mut handles = paste(&mut d, &SpaceId::Model, &clip, [0.0, 0.0]).unwrap();
    assert_eq!(marks_of(&d).iter().flatten().count(), 3);
    // The drawing's own circle on the layer `construction` the paste made.
    let construction = d.tables.layers.by_name(CONSTRUCTION_LAYER).unwrap().handle;
    handles.push(
        d.add(
            &SpaceId::Model,
            Common::on(construction),
            EntityKind::Circle(Circle {
                center: [80.0, 0.0],
                radius: 5.0,
            }),
        )
        .unwrap(),
    );

    let copied = copy(&d, &SpaceId::Model, &handles, [0.0, 0.0]).unwrap();
    assert_eq!(copied.source, ClipSource::Drafting);
    let flat = clip_drawing(&copied);
    assert_eq!(flat.roles.len(), flat.drawing.entities.len());
    assert_eq!(
        flat.roles,
        [
            SketchRole::Profile,
            SketchRole::Construction,
            SketchRole::CenterLine,
            SketchRole::Construction,
            SketchRole::Profile,
            // On the layer `construction`, without the mark: profile.
            SketchRole::Profile,
        ]
    );
    assert_eq!(flat.drawing.entities[5].layer, CONSTRUCTION_LAYER);

    // Saved as DXF and read back, the marks are there.
    let text = crate::dxf::write(&d, &crate::dxf::WriteOptions::default());
    assert!(text.contains(SKETCH_APP), "the application is registered");
    let read = crate::dxf::read(text.as_bytes()).unwrap();
    let marks = marks_of(&read.drafting);
    assert_eq!(
        marks.iter().flatten().copied().collect::<Vec<_>>(),
        [
            SketchRole::Construction,
            SketchRole::CenterLine,
            SketchRole::Construction
        ]
    );
}

#[test]
fn a_block_references_mark_gives_its_unmarked_block_entities_their_role() {
    let mut d = Drafting::new_in(DrawingUnits::of(Units::Millimeters), Handle(1));
    let l0 = d.tables.current_layer;
    let block = d.next_handle();
    let mut def = BlockDef::new(block, "Marks", [0.0, 0.0]);
    let plain = d.next_handle();
    def.entities.push(Entity::new(
        plain,
        Common::on(l0),
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        }),
    ));
    let marked = d.next_handle();
    let mut common = Common::on(l0);
    common.attached.xdata.extend(SketchRole::CenterLine.xdata());
    def.entities.push(Entity::new(
        marked,
        common,
        EntityKind::Line(Line {
            start: [0.0, 5.0],
            end: [10.0, 5.0],
        }),
    ));
    d.tables_mut().blocks.insert(def);
    let insert = |d: &mut Drafting, at: P2, role: SketchRole| {
        let mut common = Common::on(l0);
        common.attached.xdata.extend(role.xdata());
        d.add(
            &SpaceId::Model,
            common,
            EntityKind::Insert(Insert {
                block,
                at,
                scale: [1.0, 1.0],
                rotation: 0.0,
                columns: 1,
                rows: 1,
                column_spacing: 0.0,
                row_spacing: 0.0,
                attributes: Vec::new(),
                extent: None,
            }),
        )
        .unwrap()
    };
    let handles = vec![
        insert(&mut d, [0.0, 0.0], SketchRole::Construction),
        insert(&mut d, [0.0, 20.0], SketchRole::Profile),
    ];
    let clip = copy(&d, &SpaceId::Model, &handles, [0.0, 0.0]).unwrap();
    let flat = clip_drawing(&clip);
    assert_eq!(
        flat.roles,
        [
            SketchRole::Construction,
            SketchRole::CenterLine,
            SketchRole::Profile,
            SketchRole::CenterLine,
        ]
    );
}
