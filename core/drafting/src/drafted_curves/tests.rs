// SPDX-License-Identifier: MIT
//! The drafted curves a view shows (mitcad#6831): what counts as one, the
//! window and the layers, the blocks' contents through nested, arrayed,
//! mirrored, unequally scaled and clipped references, the nearest one to a
//! click, and each found again after the drafting changed.

use std::f64::consts::{FRAC_PI_2, PI};

use mitcad_geom2d::geometry::dist;

use super::*;
use crate::entity::{Arc, Circle, Common, Ellipse, Line, Polyline, Vertex};
use crate::space::{Drafting, SpaceId};
use crate::tables::BlockDef;
use crate::xref::clip::XClip;

fn line(start: P2, end: P2) -> EntityKind {
    EntityKind::Line(Line { start, end })
}

fn circle(center: P2, radius: f64) -> EntityKind {
    EntityKind::Circle(Circle { center, radius })
}

fn reference(block: Handle, at: P2) -> Insert {
    Insert {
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
    }
}

fn add(d: &mut Drafting, kind: EntityKind) -> Handle {
    let layer = d.tables.current_layer;
    d.add(&SpaceId::Model, Common::on(layer), kind).unwrap()
}

/// A block of these entities, on layer 0: its handle and theirs.
fn block(d: &mut Drafting, name: &str, base: P2, kinds: Vec<EntityKind>) -> (Handle, Vec<Handle>) {
    let layer = d.tables.current_layer;
    let handle = d.next_handle();
    let mut def = BlockDef::new(handle, name, base);
    let mut inside = Vec::new();
    for kind in kinds {
        let mut e = Entity::new(d.next_handle(), Common::on(layer), kind);
        d.place(&mut e);
        inside.push(e.handle);
        def.entities.push(e);
    }
    d.tables_mut().blocks.insert(def);
    (handle, inside)
}

fn view(d: &Drafting, window: Rect) -> CurveView<'_> {
    CurveView {
        tables: &d.tables,
        model: &d.model,
        frozen: &[],
        window,
    }
}

fn all(d: &Drafting) -> Vec<(DraftedItem, Curve2)> {
    let v = view(d, Rect::new([-1000.0, -1000.0], [1000.0, 1000.0]));
    v.curves(&v.window, usize::MAX)
}

/// Replaces an entity of the model space, its extent worked out again.
fn change(d: &mut Drafting, h: Handle, edit: impl FnOnce(&mut EntityKind)) {
    let mut e = Entity::clone(d.model.get(h).unwrap());
    edit(&mut e.kind);
    d.place(&mut e);
    assert!(d.model.replace(e));
}

fn ends(c: &Curve2) -> (P2, P2) {
    let (t0, t1) = c.domain();
    (c.point(t0), c.point(t1))
}

#[track_caller]
fn near(a: P2, b: P2) {
    assert!(dist(a, b) < 1e-9, "{a:?} is not {b:?}");
}

#[test]
fn lines_arcs_circles_and_polyline_segments_count() {
    let mut d = Drafting::new();
    let l = add(&mut d, line([0.0, 0.0], [10.0, 0.0]));
    let c = add(&mut d, circle([20.0, 0.0], 3.0));
    let a = add(
        &mut d,
        EntityKind::Arc(Arc {
            center: [40.0, 0.0],
            radius: 5.0,
            start_angle: 1.5 * PI,
            end_angle: FRAC_PI_2,
        }),
    );
    // A straight side, one without a length, then a half circle.
    let mut turn = Vertex::at([10.0, 20.0]);
    turn.bulge = 1.0;
    let p = add(
        &mut d,
        EntityKind::Polyline(Polyline::new(
            vec![
                Vertex::at([0.0, 20.0]),
                Vertex::at([10.0, 20.0]),
                turn,
                Vertex::at([10.0, 30.0]),
            ],
            false,
        )),
    );
    add(
        &mut d,
        EntityKind::Ellipse(Ellipse {
            center: [60.0, 0.0],
            major_axis: [8.0, 0.0],
            ratio: 0.5,
            start: 0.0,
            end: TAU,
        }),
    );
    let found = all(&d);
    let named: Vec<(Handle, Option<u32>)> =
        found.iter().map(|(i, _)| (i.entity, i.segment)).collect();
    assert_eq!(
        named,
        [(l, None), (c, None), (a, None), (p, Some(0)), (p, Some(2))]
    );
    let (from, to) = ends(&found[2].1);
    near(from, [40.0, -5.0]);
    near(to, [40.0, 5.0]);
    assert!(
        matches!(&found[4].1, Curve2::Arc { center, radius, .. }
            if dist(*center, [10.0, 25.0]) < 1e-9 && (radius - 5.0).abs() < 1e-9),
        "{:?}",
        found[4].1
    );
    // Each is found again by what names it.
    let v = view(&d, Rect::new([-100.0, -100.0], [100.0, 100.0]));
    for (item, curve) in &found {
        assert_eq!(v.curve(item).as_ref(), Ok(curve));
    }
    // No more than asked for.
    assert_eq!(v.curves(&v.window, 2).len(), 2);
}

#[test]
fn the_window_and_the_layers_leave_curves_out() {
    let mut d = Drafting::new();
    let cut = add(&mut d, line([-50.0, 5.0], [50.0, 5.0]));
    let outside = add(&mut d, line([-50.0, 40.0], [50.0, 40.0]));
    let v = view(&d, Rect::new([0.0, 0.0], [20.0, 20.0]));
    let found = v.curves(&v.window, usize::MAX);
    // The one the window cuts is whole.
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0.entity, cut);
    let (from, to) = ends(&found[0].1);
    near(from, [-50.0, 5.0]);
    near(to, [50.0, 5.0]);
    let item = |entity| DraftedItem {
        entity,
        segment: None,
        references: Vec::new(),
    };
    assert!(v.curve(&item(outside)).unwrap_err().contains("outside"));
    assert!(v.curve(&item(Handle(0xFFFF))).unwrap_err().contains("gone"));
    let frozen = [d.tables.current_layer];
    let looked = CurveView {
        frozen: &frozen,
        ..v
    };
    assert!(looked.curves(&looked.window, usize::MAX).is_empty());
    assert!(looked.curve(&item(cut)).unwrap_err().contains("layer"));
}

#[test]
fn a_block_s_curves_are_found_through_its_references() {
    let mut d = Drafting::new();
    let (symbol, inside) = block(
        &mut d,
        "Symbol",
        [1.0, 0.0],
        vec![line([1.0, 0.0], [11.0, 0.0]), circle([6.0, 0.0], 2.0)],
    );
    let (frame, held) = block(
        &mut d,
        "Frame",
        [0.0, 0.0],
        vec![EntityKind::Insert(reference(symbol, [0.0, 5.0]))],
    );
    let mut placed = reference(frame, [100.0, 0.0]);
    placed.rotation = FRAC_PI_2;
    placed.scale = [2.0, 2.0];
    let top = add(&mut d, EntityKind::Insert(placed));
    let found = all(&d);
    assert_eq!(found.len(), 2);
    let (item, curve) = &found[0];
    assert_eq!(item.entity, inside[0]);
    let through: Vec<Handle> = item.references.iter().map(|r| r.reference).collect();
    assert_eq!(through, [top, held[0]]);
    let (from, to) = ends(curve);
    near(from, [90.0, 0.0]);
    near(to, [90.0, 20.0]);
    assert!(matches!(&found[1].1, Curve2::Circle { radius, .. } if (radius - 4.0).abs() < 1e-9));
    // The reference moved: the line with it.
    change(&mut d, top, |kind| {
        if let EntityKind::Insert(i) = kind {
            i.at = [200.0, 30.0];
        }
    });
    let v = view(&d, Rect::new([-1000.0, -1000.0], [1000.0, 1000.0]));
    let (from, to) = ends(&v.curve(item).unwrap());
    near(from, [190.0, 30.0]);
    near(to, [190.0, 50.0]);
    // Scaled unequally its line is still one, its circle an ellipse.
    change(&mut d, top, |kind| {
        if let EntityKind::Insert(i) = kind {
            i.scale = [2.0, 1.0];
        }
    });
    let found = all(&d);
    assert_eq!(found.len(), 1);
    assert_eq!(&found[0].0, item);
    // Deleted: gone.
    assert!(d.model.remove(top).is_some());
    let v = view(&d, Rect::new([-1000.0, -1000.0], [1000.0, 1000.0]));
    assert!(v.curve(item).unwrap_err().contains("gone"));
}

#[test]
fn a_mirrored_reference_keeps_an_arc_s_shape() {
    let mut d = Drafting::new();
    let (symbol, _) = block(
        &mut d,
        "Quarter",
        [0.0, 0.0],
        vec![EntityKind::Arc(Arc {
            center: [0.0, 0.0],
            radius: 3.0,
            start_angle: 0.0,
            end_angle: FRAC_PI_2,
        })],
    );
    let mut placed = reference(symbol, [10.0, 0.0]);
    placed.scale = [-1.0, 1.0];
    add(&mut d, EntityKind::Insert(placed));
    let found = all(&d);
    assert_eq!(found.len(), 1);
    let (from, to) = ends(&found[0].1);
    near(from, [10.0, 3.0]);
    near(to, [7.0, 0.0]);
    let (t0, t1) = found[0].1.domain();
    assert!((t1 - t0 - FRAC_PI_2).abs() < 1e-9, "{t0} to {t1}");
}

#[test]
fn an_arrayed_reference_s_copies_are_apart_and_a_clip_leaves_curves_out() {
    let mut d = Drafting::new();
    let (symbol, inside) = block(
        &mut d,
        "Pair",
        [0.0, 0.0],
        vec![line([0.0, 0.0], [4.0, 0.0]), line([0.0, 8.0], [4.0, 8.0])],
    );
    let mut row = reference(symbol, [0.0, 0.0]);
    row.columns = 3;
    row.column_spacing = 10.0;
    let array = add(&mut d, EntityKind::Insert(row));
    assert_eq!(all(&d).len(), 6);
    let v = view(&d, Rect::new([-100.0, -100.0], [100.0, 100.0]));
    let (item, _) = v.nearest([21.0, 0.5], 1.0).unwrap();
    assert_eq!(item.entity, inside[0]);
    assert_eq!(
        item.references,
        [ReferenceCopy {
            reference: array,
            column: 2,
            row: 0
        }]
    );
    let (from, _) = ends(&v.curve(&item).unwrap());
    near(from, [20.0, 0.0]);
    assert!(v.nearest([21.0, 4.0], 1.0).is_none());
    // Clipped to its lower part: the upper lines are not shown.
    let mut clipped = Entity::clone(d.model.get(array).unwrap());
    clipped.common.xclip = Some(Box::new(XClip::new(vec![[-1.0, -1.0], [5.0, 4.0]], false)));
    d.place(&mut clipped);
    assert!(d.model.replace(clipped));
    let found = all(&d);
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|(i, _)| i.entity == inside[0]));
}
