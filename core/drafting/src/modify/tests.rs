// SPDX-License-Identifier: MIT
//! Tests of what the modify commands do to a space (mitcad#4741): moves
//! and copies by handle in draw order, a hatch's and a leader's links, a
//! dimension's block, erase, the draw order, stretch, the places of a
//! path array, and `$MIRRTEXT`.

use std::f64::consts::FRAC_PI_2;

use super::*;
use crate::entity::{Circle, Common, Line, Polyline, Vertex};
use crate::entity_tests::{Names, every_kind};
use crate::header::HeaderVar;
use crate::raw::RawGroup;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn near_p(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

const MODEL: SpaceId = SpaceId::Model;

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let layer = d.tables.current_layer;
    d.add(&MODEL, Common::on(layer), kind)
        .expect("the model space")
}

fn line(d: &mut Drafting, a: P2, b: P2) -> Handle {
    add(d, EntityKind::Line(Line { start: a, end: b }))
}

fn line_of(d: &Drafting, h: Handle) -> (P2, P2) {
    match &d.model.get(h).expect("in the model").kind {
        EntityKind::Line(l) => (l.start, l.end),
        other => panic!("not a line: {}", other.dxf_type()),
    }
}

fn order(d: &Drafting) -> Vec<Handle> {
    d.model.iter().map(|e| e.handle).collect()
}

fn names() -> Names {
    Names {
        layer: Handle(0x10),
        text_style: Handle(0x11),
        dim_style: Handle(0x12),
        block: Handle(0x13),
    }
}

/// Moved in place: the same handles, the same draw order.
#[test]
fn a_move_keeps_the_handles_and_the_order() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [0.0, 5.0], [10.0, 5.0]);
    let c = line(&mut d, [0.0, 9.0], [10.0, 9.0]);
    let moved = transform(
        &mut d,
        &MODEL,
        &[c, a, c],
        &Similarity::translation([1.0, 2.0]),
        false,
    )
    .unwrap();
    assert_eq!(moved, [a, c], "in draw order, each once");
    assert_eq!(order(&d), [a, b, c]);
    assert_eq!(line_of(&d, a), ([1.0, 2.0], [11.0, 2.0]));
    assert_eq!(line_of(&d, b), ([0.0, 5.0], [10.0, 5.0]));
    assert_eq!(line_of(&d, c), ([1.0, 11.0], [11.0, 11.0]));
    // The spatial index follows.
    assert_eq!(d.model.crossing(&Rect::new([10.5, 1.5], [11.5, 2.5])), [a]);
}

/// Copies go on top in the selection's order with new handles; the
/// originals stay.
#[test]
fn copies_go_on_top_with_handles_of_their_own() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [0.0, 5.0], [10.0, 5.0]);
    let copies = transform(
        &mut d,
        &MODEL,
        &[b, a],
        &Similarity::rotation([0.0, 0.0], FRAC_PI_2),
        true,
    )
    .unwrap();
    assert_eq!(copies.len(), 2);
    assert!(!copies.contains(&a) && !copies.contains(&b));
    assert_eq!(order(&d), [a, b, copies[0], copies[1]]);
    let (s, e) = line_of(&d, copies[0]);
    assert!(near_p(s, [0.0, 0.0]) && near_p(e, [0.0, 10.0]));
    let (s, e) = line_of(&d, copies[1]);
    assert!(near_p(s, [-5.0, 0.0]) && near_p(e, [-5.0, 10.0]));
    assert_eq!(line_of(&d, a), ([0.0, 0.0], [10.0, 0.0]));
}

/// What cannot be moved exactly refuses the whole selection.
#[test]
fn a_selection_with_a_region_is_refused_whole() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let region = every_kind(0x100, &names())
        .into_iter()
        .find(|e| matches!(e.kind, EntityKind::Region(_)))
        .expect("every_kind has a region");
    let r = add(&mut d, region.kind);
    let before = d.clone();
    let why = transform(
        &mut d,
        &MODEL,
        &[a, r],
        &Similarity::translation([1.0, 0.0]),
        false,
    )
    .unwrap_err();
    assert!(why.ends_with("select the others."), "{why}");
    assert_eq!(d, before);
}

/// A hatch moved with its boundary stays associative; copied with it, the
/// copy names the copied boundary; moved without it, it is no longer
/// associative.
#[test]
fn a_hatch_keeps_its_boundary_when_it_goes_with_it() {
    let hatch = |source: Handle| {
        let mut h = every_kind(0x100, &names())
            .into_iter()
            .find_map(|e| match e.kind {
                EntityKind::Hatch(h) => Some(h),
                _ => None,
            })
            .expect("every_kind has a hatch");
        h.associative = true;
        for l in &mut h.loops {
            l.sources = vec![source];
        }
        EntityKind::Hatch(h)
    };
    let sources_of = |d: &Drafting, h: Handle| match &d.model.get(h).unwrap().kind {
        EntityKind::Hatch(h) => (h.associative, h.loops[0].sources.clone()),
        _ => unreachable!(),
    };
    let mut d = Drafting::new();
    let boundary = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let h = add(&mut d, hatch(boundary));

    let copies = transform(
        &mut d,
        &MODEL,
        &[boundary, h],
        &Similarity::translation([0.0, 20.0]),
        true,
    )
    .unwrap();
    assert_eq!(sources_of(&d, copies[1]), (true, vec![copies[0]]));
    assert_eq!(sources_of(&d, h), (true, vec![boundary]));

    transform(
        &mut d,
        &MODEL,
        &[boundary, h],
        &Similarity::translation([1.0, 0.0]),
        false,
    )
    .unwrap();
    assert_eq!(sources_of(&d, h), (true, vec![boundary]));

    transform(
        &mut d,
        &MODEL,
        &[h],
        &Similarity::translation([1.0, 0.0]),
        false,
    )
    .unwrap();
    assert_eq!(sources_of(&d, h), (false, Vec::new()));
}

/// A dimension's block: mapped in place on a move, a new anonymous block
/// for a copy, the original block untouched.
#[test]
fn a_dimension_takes_its_block_with_it() {
    let mut d = Drafting::new();
    let block = d.next_handle();
    let drawn = d.next_handle();
    let mut def = BlockDef::new(block, "*D1", [0.0, 0.0]);
    def.anonymous = true;
    let layer = d.tables.current_layer;
    def.entities = Store::from_items([Entity::new(
        drawn,
        Common::on(layer),
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        }),
    )])
    .unwrap();
    d.tables_mut().blocks.insert(def);
    let mut dimension = every_kind(0x100, &names())
        .into_iter()
        .find_map(|e| match e.kind {
            EntityKind::Dimension(d) => Some(d),
            _ => None,
        })
        .expect("every_kind has a dimension");
    dimension.block = Some(block);
    let h = add(&mut d, EntityKind::Dimension(dimension));
    let block_of_dim = |d: &Drafting, h: Handle| match &d.model.get(h).unwrap().kind {
        EntityKind::Dimension(dim) => dim.block.unwrap(),
        _ => unreachable!(),
    };
    let first_line = |d: &Drafting, b: Handle| {
        let def = d.tables.blocks.get(b).expect("the block");
        match &def.entities.iter().next().unwrap().kind {
            EntityKind::Line(l) => (l.start, l.end),
            _ => unreachable!(),
        }
    };

    let copies = transform(
        &mut d,
        &MODEL,
        &[h],
        &Similarity::translation([0.0, 7.0]),
        true,
    )
    .unwrap();
    let copied = block_of_dim(&d, copies[0]);
    assert_ne!(copied, block);
    let def = d.tables.blocks.get(copied).unwrap();
    assert!(def.anonymous && def.name.starts_with("*D"), "{}", def.name);
    assert_ne!(def.name, "*D1");
    assert_eq!(first_line(&d, copied), ([0.0, 7.0], [10.0, 7.0]));
    assert_eq!(first_line(&d, block), ([0.0, 0.0], [10.0, 0.0]));

    transform(
        &mut d,
        &MODEL,
        &[h],
        &Similarity::translation([2.0, 0.0]),
        false,
    )
    .unwrap();
    assert_eq!(block_of_dim(&d, h), block, "its own block, mapped");
    assert_eq!(first_line(&d, block), ([2.0, 0.0], [12.0, 0.0]));
}

#[test]
fn erase_removes_the_selection_only() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [0.0, 5.0], [10.0, 5.0]);
    assert_eq!(erase(&mut d, &MODEL, &[a, Handle(0xFFFF)]), 1);
    assert_eq!(order(&d), [b]);
}

/// The draw order: front, back, above and under an entity, the selection
/// keeping its own order.
#[test]
fn the_draw_order_moves_the_selection_in_its_order() {
    let mut d = Drafting::new();
    let h: Vec<Handle> = (0..5)
        .map(|i| line(&mut d, [0.0, i as f64], [1.0, i as f64]))
        .collect();
    draw_order(&mut d, &MODEL, &[h[3], h[1]], Order::Front).unwrap();
    assert_eq!(order(&d), [h[0], h[2], h[4], h[1], h[3]]);
    draw_order(&mut d, &MODEL, &[h[3], h[1]], Order::Back).unwrap();
    assert_eq!(order(&d), [h[1], h[3], h[0], h[2], h[4]]);
    draw_order(&mut d, &MODEL, &[h[1], h[3]], Order::Above(h[2])).unwrap();
    assert_eq!(order(&d), [h[0], h[2], h[1], h[3], h[4]]);
    draw_order(&mut d, &MODEL, &[h[4], h[0]], Order::Under(h[2])).unwrap();
    assert_eq!(order(&d), [h[0], h[4], h[2], h[1], h[3]]);
    assert!(draw_order(&mut d, &MODEL, &[h[1]], Order::Above(h[1])).is_err());
    assert!(draw_order(&mut d, &MODEL, &[h[1]], Order::Above(Handle(0xFFFF))).is_err());
}

/// Stretch: what the window holds moves; a line it crosses moves the end
/// inside; a circle whose center is outside stays.
#[test]
fn stretch_moves_the_points_inside_the_window() {
    let mut d = Drafting::new();
    let crossed = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let inside = line(&mut d, [9.0, 1.0], [10.0, 1.0]);
    let outside = line(&mut d, [0.0, 3.0], [1.0, 3.0]);
    let circle = add(
        &mut d,
        EntityKind::Circle(Circle {
            center: [5.0, 0.0],
            radius: 5.0,
        }),
    );
    let polyline = add(
        &mut d,
        EntityKind::Polyline(Polyline {
            vertices: vec![
                Vertex::at([0.0, -2.0]),
                Vertex::at([10.0, -2.0]),
                Vertex::at([10.0, -4.0]),
            ],
            closed: false,
            width: 0.0,
            linetype_gen: false,
            curve: None,
        }),
    );
    let window = Rect::new([8.0, -5.0], [12.0, 2.0]);
    let changed = stretch(&mut d, &MODEL, &window, [5.0, 0.0]).unwrap();
    // The crossed line, the line inside and the polyline; the circle's
    // center is outside.
    assert_eq!(changed, 3);
    assert_eq!(line_of(&d, crossed), ([0.0, 0.0], [15.0, 0.0]));
    assert_eq!(line_of(&d, inside), ([14.0, 1.0], [15.0, 1.0]));
    assert_eq!(line_of(&d, outside), ([0.0, 3.0], [1.0, 3.0]));
    match &d.model.get(circle).unwrap().kind {
        EntityKind::Circle(c) => assert_eq!(c.center, [5.0, 0.0]),
        _ => unreachable!(),
    }
    match &d.model.get(polyline).unwrap().kind {
        EntityKind::Polyline(p) => {
            let at: Vec<P2> = p.vertices.iter().map(|v| v.at).collect();
            assert_eq!(at, [[0.0, -2.0], [15.0, -2.0], [15.0, -4.0]]);
        }
        _ => unreachable!(),
    }
}

/// An arc with one end in the window keeps its height over its chord.
#[test]
fn a_stretched_arc_keeps_its_height() {
    let mut kind = EntityKind::Arc(ArcEntity {
        center: [0.0, 0.0],
        radius: 5.0,
        start_angle: 0.0,
        end_angle: std::f64::consts::PI,
    });
    // Its start [5, 0] inside, its end [-5, 0] not.
    assert!(kind.stretch(&Rect::new([4.0, -1.0], [6.0, 1.0]), [5.0, 0.0]));
    let EntityKind::Arc(a) = kind else {
        unreachable!()
    };
    let start = [
        a.center[0] + a.radius * a.start_angle.cos(),
        a.center[1] + a.radius * a.start_angle.sin(),
    ];
    let end = [
        a.center[0] + a.radius * a.end_angle.cos(),
        a.center[1] + a.radius * a.end_angle.sin(),
    ];
    assert!(near_p(start, [10.0, 0.0]), "{start:?}");
    assert!(near_p(end, [-5.0, 0.0]), "{end:?}");
    // The height over the chord: 5 before, 5 after.
    let top = a.center[1] + a.radius;
    assert!(near(top, 5.0), "{a:?}");
}

/// A dimension stretched loses its drawn block and its measurement, to be
/// drawn again from its points.
#[test]
fn a_stretched_dimension_is_drawn_again() {
    let mut dimension = every_kind(0x100, &names())
        .into_iter()
        .find_map(|e| match e.kind {
            EntityKind::Dimension(d) => Some(d),
            _ => None,
        })
        .expect("every_kind has a dimension");
    dimension.p14 = Some([10.0, 0.0]);
    let mut kind = EntityKind::Dimension(dimension);
    assert!(kind.stretch(&Rect::new([9.0, -1.0], [11.0, 1.0]), [2.0, 0.0]));
    let EntityKind::Dimension(d) = kind else {
        unreachable!()
    };
    assert_eq!(d.p14, Some([12.0, 0.0]));
    assert_eq!(d.block, None);
    assert_eq!(d.measurement, None);
}

/// The places along a line: its ends and evenly between; along a closed
/// polyline: round it.
#[test]
fn path_stations_are_evenly_spaced_by_length() {
    let line = EntityKind::Line(Line {
        start: [0.0, 0.0],
        end: [0.0, 9.0],
    });
    let at = path_stations(&line, 4).unwrap();
    assert_eq!(at.len(), 4);
    for (k, (p, angle)) in at.iter().enumerate() {
        assert!(near_p(*p, [0.0, 3.0 * k as f64]), "{p:?}");
        assert!(near(*angle, FRAC_PI_2));
    }
    let square = EntityKind::Polyline(Polyline {
        vertices: vec![
            Vertex::at([0.0, 0.0]),
            Vertex::at([4.0, 0.0]),
            Vertex::at([4.0, 4.0]),
            Vertex::at([0.0, 4.0]),
        ],
        closed: true,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    });
    let at = path_stations(&square, 4).unwrap();
    let points: Vec<P2> = at.iter().map(|(p, _)| *p).collect();
    for (got, want) in points
        .iter()
        .zip([[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]])
    {
        assert!(near_p(*got, want), "{points:?}");
    }
    // An open polyline with a corner: the angle of each place's segment.
    let bent = EntityKind::Polyline(Polyline {
        vertices: vec![
            Vertex::at([0.0, 0.0]),
            Vertex::at([6.0, 0.0]),
            Vertex::at([6.0, 6.0]),
        ],
        closed: false,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    });
    let at = path_stations(&bent, 3).unwrap();
    assert!(near_p(at[0].0, [0.0, 0.0]) && near(at[0].1, 0.0));
    assert!(near_p(at[1].0, [6.0, 0.0]));
    assert!(near_p(at[2].0, [6.0, 6.0]) && near(at[2].1, FRAC_PI_2));
    // A circle, measured along its curve: its quarter points, the angle
    // the way it runs.
    let circle = EntityKind::Circle(Circle {
        center: [0.0, 0.0],
        radius: 1.0,
    });
    let at = path_stations(&circle, 4).unwrap();
    assert_eq!(at.len(), 4);
    for ((p, _), want) in at
        .iter()
        .zip([[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]])
    {
        assert!(dist(*p, want) < 1e-6, "{at:?}");
    }
    assert!((at[0].1 - FRAC_PI_2).abs() < 1e-6, "{at:?}");
    let xline = every_kind(0x100, &names())
        .into_iter()
        .find(|e| matches!(e.kind, EntityKind::XLine(_)))
        .unwrap();
    assert!(path_stations(&xline.kind, 3).is_err());
}

#[test]
fn mirrtext_is_read_from_the_header() {
    let mut d = Drafting::new();
    assert!(!mirror_text(&d.header));
    d.header_mut().others.push(HeaderVar {
        name: "$MIRRTEXT".to_string(),
        groups: vec![RawGroup(70, "1".to_string())],
    });
    assert!(mirror_text(&d.header));
}

// --- Annotative representations (mitcad#4901) ------------------------------------

/// A text annotative at 1:1 (its own fields) and 1:2, the 1:2
/// representation moved apart by 5 along x.
fn annotative_text(d: &mut Drafting) -> Handle {
    use crate::annotation::{AnnoScale, Annotative, ScaleRep};
    let mut common = Common::on(d.tables.current_layer);
    common.annotative = Some(Box::new(Annotative {
        scales: vec![
            ScaleRep::new(AnnoScale::new("1:1", 1.0, 1.0)),
            ScaleRep {
                offset: Some([5.0, 0.0]),
                ..ScaleRep::new(AnnoScale::new("1:2", 1.0, 2.0))
            },
        ],
    }));
    let text = EntityKind::Text(crate::entity::Text {
        at: [1.0, 0.0],
        align_at: None,
        height: 2.5,
        text: "A".to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: d.tables.current_text_style,
        halign: 0,
        valign: 0,
        flags: 0,
    });
    d.add(&MODEL, common, text).expect("the model space")
}

/// The text's own place, and its 1:2 representation's place and height.
fn shown_at_both(d: &Drafting, h: Handle) -> (P2, P2, f64) {
    let e = d.model.get(h).expect("the text");
    let rep = crate::annotation::at_representation(e, 1).expect("the 1:2 representation");
    match (&e.kind, &rep.kind) {
        (EntityKind::Text(t), EntityKind::Text(r)) => (t.at, r.at, r.height),
        _ => panic!("a text"),
    }
}

#[test]
fn annotative_representations_go_with_move_and_rotate() {
    let mut d = Drafting::new();
    let h = annotative_text(&mut d);
    let (at, rep, height) = shown_at_both(&d, h);
    assert!(near_p(at, [1.0, 0.0]) && near_p(rep, [6.0, 0.0]), "{rep:?}");
    assert!(near(height, 5.0));

    transform(
        &mut d,
        &MODEL,
        &[h],
        &Similarity::translation([10.0, 3.0]),
        false,
    )
    .unwrap();
    let (at, rep, height) = shown_at_both(&d, h);
    assert!(
        near_p(at, [11.0, 3.0]) && near_p(rep, [16.0, 3.0]),
        "{rep:?}"
    );
    assert!(near(height, 5.0));

    // A quarter turn about the text's place: the representation moved
    // apart turns with it.
    transform(
        &mut d,
        &MODEL,
        &[h],
        &Similarity::rotation([11.0, 3.0], FRAC_PI_2),
        false,
    )
    .unwrap();
    let (at, rep, _) = shown_at_both(&d, h);
    assert!(
        near_p(at, [11.0, 3.0]) && near_p(rep, [11.0, 8.0]),
        "{rep:?}"
    );
    let offset = d
        .model
        .get(h)
        .unwrap()
        .common
        .annotative
        .as_ref()
        .unwrap()
        .scales[1]
        .offset;
    assert!(near_p(offset.unwrap(), [0.0, 5.0]));
}

/// A sheet rectangle's side as the model writes it (mitcad#5618): tied
/// to the rectangle `of` by MitCad's extended data.
fn side(d: &mut Drafting, a: P2, b: P2, of: Option<Handle>) -> Handle {
    let mut common = Common::on(d.tables.current_layer);
    if let Some(of) = of {
        common.attached.xdata.push(crate::raw::XData {
            app: crate::raw::SHEET_ITEM_APP.to_string(),
            groups: vec![
                RawGroup::new(1000, "rectangle"),
                RawGroup::new(1071, of.0.to_string()),
            ],
        });
    }
    let h = d
        .add(&MODEL, common, EntityKind::Line(Line { start: a, end: b }))
        .expect("the model space");
    if of.is_none() {
        // Its own first side: tied to itself.
        let mut e = (**d.model.get(h).unwrap()).clone();
        e.common.attached.xdata.push(crate::raw::XData {
            app: crate::raw::SHEET_ITEM_APP.to_string(),
            groups: vec![
                RawGroup::new(1000, "rectangle"),
                RawGroup::new(1071, h.0.to_string()),
            ],
        });
        assert!(d.model.replace(e));
    }
    h
}

fn tie(d: &Drafting, h: Handle) -> Option<u64> {
    d.model.get(h).unwrap().common.attached.sheet_rectangle()
}

/// Copies of a whole sheet rectangle are tied to the copy of its first
/// side; a side copied alone is a line of its own; a move keeps the tie
/// (mitcad#5618).
#[test]
fn a_copied_sheet_rectangle_is_tied_to_its_copies() {
    let mut d = Drafting::new();
    let first = side(&mut d, [0.0, 0.0], [10.0, 0.0], None);
    let mut sides = vec![first];
    for (a, b) in [
        ([10.0, 0.0], [10.0, 5.0]),
        ([10.0, 5.0], [0.0, 5.0]),
        ([0.0, 5.0], [0.0, 0.0]),
    ] {
        sides.push(side(&mut d, a, b, Some(first)));
    }
    assert!(sides.iter().all(|h| tie(&d, *h) == Some(first.0)));
    let copies = transform(
        &mut d,
        &MODEL,
        &sides,
        &Similarity::translation([20.0, 0.0]),
        true,
    )
    .unwrap();
    assert_eq!(copies.len(), 4);
    assert!(copies.iter().all(|h| tie(&d, *h) == Some(copies[0].0)));
    assert!(sides.iter().all(|h| tie(&d, *h) == Some(first.0)));
    let alone = transform(
        &mut d,
        &MODEL,
        &[sides[2]],
        &Similarity::translation([0.0, 20.0]),
        true,
    )
    .unwrap();
    assert_eq!(tie(&d, alone[0]), None);
    assert!(
        d.model
            .get(alone[0])
            .unwrap()
            .common
            .attached
            .xdata
            .is_empty()
    );
    transform(
        &mut d,
        &MODEL,
        &sides,
        &Similarity::translation([0.0, -3.0]),
        false,
    )
    .unwrap();
    assert!(sides.iter().all(|h| tie(&d, *h) == Some(first.0)));
}
