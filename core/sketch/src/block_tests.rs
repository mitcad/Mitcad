// SPDX-License-Identifier: MIT
//! Sketch blocks (mitcad#2110): a block from a selection, instances placed
//! and turned by constraints, an edited block's instances following, a
//! lost constraint, explode, nesting, the refusals and equation curves;
//! curves drawn in an open block from points outside it (mitcad#6912), and
//! their offsets (mitcad#7073).

use std::f64::consts::FRAC_PI_6;

use super::block::{SketchBlock, holds, sync_nested};
use super::edit::{PointInput, SketchEdit};
use super::equation::{EquationInput, follow_formulas};
use super::geometry::P2;
use super::modify::Item;
use super::tools::SlotMode;
use super::*;
use crate::def::SketchDef;
use crate::expr::{ParamSpec, Unit};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::values::ValueInput;

const TOL: f64 = 1e-6;

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < TOL && (a[1] - b[1]).abs() < TOL
}

fn turn(p: P2, angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

/// A sketch with a slot from (0, 0) to (20, 0), 6 wide, and its curves.
fn slot_sketch(params: &mut Parameters) -> (SketchDef, Vec<EntityUid>) {
    let mut edit = SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1");
    let curves = edit
        .slot(
            SlotMode::CenterToCenter {
                a: PointInput::At([0.0, 0.0]),
                b: PointInput::At([20.0, 0.0]),
            },
            6.0,
            false,
        )
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    (def, curves)
}

/// Every point and curve of the sketch as a selection.
fn everything(def: &SketchDef) -> Vec<Item> {
    def.entities
        .iter()
        .map(|e| Item::Entity(e.as_ref()))
        .collect()
}

/// The slot of `slot_sketch` made a block, base point at its middle.
fn slot_block(params: &mut Parameters) -> (SketchDef, SketchBlock) {
    let (def, _) = slot_sketch(params);
    let items = everything(&def);
    let mut edit = SketchEdit::new(def, params, FeatureUid(1), "Sketch1");
    let (block, _) = edit
        .make_block(1, "Slot", &items, [10.0, 0.0], 0.0, true)
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    (def, block)
}

/// The block's points placed at `at` turned by `angle`.
fn placed_points(block: &SketchBlock, at: P2, angle: f64) -> Vec<P2> {
    block
        .content
        .entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at: q } => {
                let t = turn(q, angle);
                Some([at[0] + t[0], at[1] + t[1]])
            }
            _ => None,
        })
        .collect()
}

/// The positions of an instance's block points, in the block's order.
fn instance_points(def: &SketchDef, id: ConstraintUid, block: &SketchBlock) -> Vec<P2> {
    let instance = def.blocks.iter().find(|b| b.id == id).unwrap();
    let index = EntityIndex::new(&def.entities);
    block
        .content
        .entities
        .iter()
        .filter(|e| e.is_point())
        .map(|e| index.point(instance.entities[&e.as_ref()].uid()).unwrap())
        .collect()
}

#[test]
fn a_selection_becomes_a_block_and_an_instance_in_place() {
    let mut params = Parameters::default();
    let (before, _) = slot_sketch(&mut params);
    let (def, block) = slot_block(&mut params);
    assert_eq!(block.name, "Slot");
    assert_eq!(def.blocks.len(), 1);
    let instance = &def.blocks[0];
    // The selection keeps its ids and places.
    for e in before.entities.iter() {
        assert_eq!(instance.entities[&e.as_ref()], e.as_ref());
        if let EntityKind::Point { at } = e.kind {
            let now = def.entity(e.id).unwrap();
            assert!(matches!(now.kind, EntityKind::Point { at: p } if near(p, at)));
        }
    }
    // Its constraints and dimensions are the block's now, in its frame.
    assert!(def.constraints.is_empty(), "{:?}", def.constraints);
    assert!(!block.content.constraints.is_empty());
    let local: Vec<P2> = placed_points(&block, [0.0, 0.0], 0.0);
    assert!(local.iter().any(|p| near(*p, [-10.0, 0.0])));
    assert!(local.iter().any(|p| near(*p, [10.0, 0.0])));
    // One rigid piece: the base point and the turn are free.
    let edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let solved = edit.solved().unwrap();
    assert_eq!(solved.status.dof, 3);
    assert!(
        solved.status.redundant.is_empty(),
        "{:?}",
        solved.status.redundant
    );
    // Its region is there as it was.
    let regions = edit.def.regions_of(&solved, &[]);
    assert_eq!(regions.len(), 1);
    let area = 20.0 * 6.0 + std::f64::consts::PI * 9.0;
    assert!((regions[0].area - area).abs() < 1e-6, "{}", regions[0].area);
}

#[test]
fn an_inserted_instance_has_the_blocks_exact_geometry() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let id = edit
        .insert_block(&block, [50.0, 30.0], std::f64::consts::FRAC_PI_2)
        .unwrap();
    let (def, report) = edit.finish().unwrap();
    assert_eq!(report.status.dof, 6);
    let got = instance_points(&def, id, &block);
    let want = placed_points(&block, [50.0, 30.0], std::f64::consts::FRAC_PI_2);
    for (g, w) in got.iter().zip(&want) {
        assert!(near(*g, *w), "{g:?} {w:?}");
    }
}

#[test]
fn instances_are_placed_and_turned_by_constraints_and_follow_an_edited_block() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let id = edit.insert_block(&block, [40.0, 10.0], 0.2).unwrap();
    // A fixed corner and a fixed horizontal line to place it by.
    let corner = edit.add_point([100.0, 20.0]);
    let a = edit.add_point([0.0, -50.0]);
    let b = edit.add_point([10.0, -50.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    edit.set_fixed(&[Ref::Point(corner), Ref::Curve(line)], true)
        .unwrap();
    let instance = edit.def.blocks.iter().find(|b| b.id == id).unwrap().clone();
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(instance.base),
        entity: Ref::Point(corner),
    });
    edit.add_dimension(
        DimensionKind::Angle {
            a: line,
            b: instance.direction,
            reverse_a: None,
            reverse_b: None,
        },
        Some(&ValueInput::Number(FRAC_PI_6)),
        false,
        None,
    )
    .unwrap();
    let (def, report) = edit.finish().unwrap();
    assert!(
        report.status.redundant.is_empty(),
        "{:?}",
        report.status.redundant
    );
    let got = instance_points(&def, id, &block);
    let want = placed_points(&block, [100.0, 20.0], FRAC_PI_6);
    for (g, w) in got.iter().zip(&want) {
        assert!(near(*g, *w), "{g:?} {w:?}");
    }
    // The block edited: the slot 10 longer to the right.
    let mut longer = block.clone();
    for e in &mut longer.content.entities {
        if let EntityKind::Point { at } = &mut e.kind
            && at[0] > 5.0
        {
            at[0] += 10.0;
        }
    }
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    assert_eq!(edit.sync_block(&longer).unwrap(), 0);
    let (def, report) = edit.finish().unwrap();
    assert!(report.status.conflicts.is_empty());
    let got = instance_points(&def, id, &longer);
    let want = placed_points(&longer, [100.0, 20.0], FRAC_PI_6);
    for (g, w) in got.iter().zip(&want) {
        assert!(near(*g, *w), "{g:?} {w:?}");
    }
}

#[test]
fn a_constraint_on_geometry_the_edit_removed_is_lost_and_the_sketch_solves() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let id = edit.insert_block(&block, [0.0, 40.0], 0.0).unwrap();
    let instance = edit.def.blocks.iter().find(|b| b.id == id).unwrap().clone();
    // A point on the instance's first line.
    let line = block
        .content
        .entities
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Line { .. }) && !e.construction)
        .unwrap()
        .clone();
    let on = instance.entities[&line.as_ref()].uid();
    let free = edit.add_point([3.0, 43.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(free),
        entity: Ref::Curve(on),
    });
    let (def, _) = edit.finish().unwrap();
    // The block without that line (and what holds on it).
    let mut less = block.clone();
    less.content.entities.retain(|e| e.id != line.id);
    less.content
        .constraints
        .retain(|c| !c.kind.refs().contains(&line.as_ref()));
    less.content
        .dimensions
        .retain(|d| !d.kind.refs().contains(&line.as_ref()));
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    assert_eq!(edit.sync_block(&less).unwrap(), 1);
    let (def, report) = edit.finish().unwrap();
    assert!(report.status.conflicts.is_empty());
    let instance = def.blocks.iter().find(|b| b.id == id).unwrap();
    assert_eq!(instance.lost.len(), 1);
    assert_eq!(instance.lost[0].what, "coincident");
    assert!(def.entity(on).is_none());
    assert!(def.entity(free).is_some());
}

#[test]
fn an_exploded_instance_is_plain_geometry_with_the_blocks_constraints() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let id = edit.insert_block(&block, [0.0, 40.0], 0.5).unwrap();
    let (def, _) = edit.finish().unwrap();
    let points = instance_points(&def, id, &block);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let left_out = edit.explode_block(id, &block).unwrap();
    assert_eq!(left_out, 0);
    let (def, report) = edit.finish().unwrap();
    assert!(def.blocks.iter().all(|b| b.id != id));
    assert!(report.status.conflicts.is_empty());
    // The block's constraints are the sketch's, and the geometry stayed.
    assert!(def.constraints.len() >= block.content.constraints.len());
    let index = EntityIndex::new(&def.entities);
    for p in points {
        assert!(
            def.entities
                .iter()
                .any(|e| e.is_point() && index.point(e.id).is_some_and(|q| near(q, p)))
        );
    }
    // Now it can be trimmed and dimensioned like any geometry.
    let line = def
        .entities
        .iter()
        .find(|e| {
            matches!(e.kind, EntityKind::Line { .. })
                && !e.construction
                && def.instance_of(e.id).is_none()
        })
        .unwrap()
        .id;
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.add_dimension(DimensionKind::Length { line }, None, true, None)
        .unwrap();
    edit.finish().unwrap();
}

#[test]
fn an_instance_refuses_inner_dimensions_and_trims_in_words() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let instance = def.blocks[0].clone();
    let line = block
        .content
        .entities
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Line { .. }) && !e.construction)
        .unwrap();
    let on = instance.entities[&line.as_ref()].uid();
    let mut edit = SketchEdit::new(def.clone(), &mut params, FeatureUid(1), "Sketch1");
    edit.add_dimension(DimensionKind::Length { line: on }, None, true, None)
        .unwrap();
    let error = edit.finish().unwrap_err();
    assert!(error.contains("explode it first"), "{error}");
    let mut edit = SketchEdit::new(def.clone(), &mut params, FeatureUid(1), "Sketch1");
    let error = edit.trim(on, [10.0, 3.0]).unwrap_err();
    assert!(error.contains("explode it first"), "{error}");
    // A horizontal constraint turns it: allowed.
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.add_constraint(ConstraintKind::Horizontal {
        line: instance.direction,
    });
    edit.finish().unwrap();
}

#[test]
fn a_delete_takes_the_instance_whole() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let instance = def.blocks[0].clone();
    let line = block
        .content
        .entities
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Line { .. }) && !e.construction)
        .unwrap();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.remove(&[Item::Entity(instance.entities[&line.as_ref()])])
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!(def.blocks.is_empty());
    assert!(def.entities.is_empty(), "{:?}", def.entities);
}

#[test]
fn projected_geometry_cannot_go_into_a_block() {
    let mut params = Parameters::default();
    let (mut def, curves) = slot_sketch(&mut params);
    def.entity_mut(curves[0]).unwrap().reference = true;
    let items = everything(&def);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let error = edit
        .make_block(1, "Slot", &items, [0.0, 0.0], 0.0, true)
        .unwrap_err();
    assert!(error.contains("projected"), "{error}");
}

#[test]
fn a_block_nests_an_instance_and_follows_its_edit() {
    let mut params = Parameters::default();
    let (def, inner) = slot_block(&mut params);
    // A circle beside the slot's instance, both made block 2.
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let center = edit.add_point([40.0, 0.0]);
    edit.add_curve(EntityKind::Circle {
        center,
        radius: 4.0,
        start: 0.0,
    });
    let items = everything(&edit.def);
    let (outer, _) = edit
        .make_block(2, "Pair", &items, [0.0, 0.0], 0.0, true)
        .unwrap();
    let (def, report) = edit.finish().unwrap();
    assert_eq!(report.status.dof, 3);
    assert_eq!(def.blocks.len(), 1);
    assert_eq!(outer.instances.len(), 1);
    assert_eq!(outer.instances[0].block, 1);
    let blocks = vec![inner.clone(), outer.clone()];
    assert!(holds(&blocks, 2, 1));
    assert!(holds(&blocks, 1, 1));
    assert!(
        !holds(&blocks, 1, 2),
        "a block cannot hold one that holds it"
    );
    // The inner block made longer: the outer's content follows.
    let mut longer = inner.clone();
    for e in &mut longer.content.entities {
        if let EntityKind::Point { at } = &mut e.kind
            && at[0] > 5.0
        {
            at[0] += 10.0;
        }
    }
    let mut outer2 = outer.clone();
    assert!(sync_nested(&mut outer2, &longer).unwrap());
    // The slot's right centre, at (20, 0) of the sketch, is at (30, 0).
    let points: Vec<P2> = outer2
        .content
        .entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some(at),
            _ => None,
        })
        .collect();
    assert!(points.iter().any(|p| near(*p, [30.0, 0.0])), "{points:?}");
    assert!(!points.iter().any(|p| near(*p, [20.0, 0.0])), "{points:?}");
    // An instance of the outer block solves as one rigid piece.
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.insert_block(&outer2, [0.0, 100.0], 0.0).unwrap();
    let (_, report) = edit.finish().unwrap();
    assert_eq!(report.status.dof, 6);
}

#[test]
fn a_block_edited_in_place_takes_what_the_edit_made() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let id = def.blocks[0].id;
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.open_block(id, &block, false).unwrap();
    // A line drawn while it is open joins the block.
    let a = edit.add_point([10.0, -10.0]);
    let b = edit.add_point([10.0, 10.0]);
    edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    let closed = edit.close_block(id).unwrap();
    let (def, report) = edit.finish().unwrap();
    assert_eq!(report.status.dof, 3);
    assert_eq!(
        closed.content.entities.len(),
        block.content.entities.len() + 3
    );
    // The new line in the block's frame: through its base point.
    let made: Vec<P2> = closed
        .content
        .entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some(at),
            _ => None,
        })
        .collect();
    assert!(made.iter().any(|p| near(*p, [0.0, -10.0])));
    assert!(made.iter().any(|p| near(*p, [0.0, 10.0])));
    assert_eq!(
        closed.content.constraints.len(),
        block.content.constraints.len()
    );
    assert!(def.blocks[0].open.is_none());
    assert!(def.constraints.is_empty(), "{:?}", def.constraints);
}

#[test]
fn a_copied_instance_pastes_as_an_instance() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let first = def.blocks[0].id;
    let items = everything(&def);
    let fragment = super::clipboard::copy(&def, &params, FeatureUid(1), &items).unwrap();
    assert_eq!(fragment.instances.len(), 1);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.paste(&fragment, [0.0, 50.0]).unwrap();
    let (def, report) = edit.finish().unwrap();
    assert_eq!(def.blocks.len(), 2);
    assert_eq!(report.status.dof, 6);
    // The new one lies 50 mm above the first, not turned.
    let pasted = def.blocks.iter().find(|b| b.id != first).unwrap().id;
    let got = instance_points(&def, pasted, &block);
    let want = placed_points(&block, [10.0, 50.0], 0.0);
    for (g, w) in got.iter().zip(&want) {
        assert!(near(*g, *w), "{g:?} {w:?}");
    }
    // Each region is a slot.
    let edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let solved = edit.solved().unwrap();
    let regions = edit.def.regions_of(&solved, &[]);
    assert_eq!(regions.len(), 2);
    let area = 20.0 * 6.0 + std::f64::consts::PI * 9.0;
    for region in &regions {
        assert!((region.area - area).abs() < 1e-6, "{}", region.area);
    }
}

#[test]
fn a_coincident_between_two_instances_base_points_stays_a_constraint() {
    // Both base points end a direction line, so a Coincident between them
    // would merge two curve ends; an instance's points are its own, so it
    // stays a constraint and both instances stay.
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let a = edit.insert_block(&block, [40.0, 0.0], 0.0).unwrap();
    let b = edit.insert_block(&block, [40.0, 30.0], 0.0).unwrap();
    let base =
        |edit: &SketchEdit<'_>, id| edit.def.blocks.iter().find(|i| i.id == id).unwrap().base;
    let kind = ConstraintKind::Coincident {
        point: Ref::Point(base(&edit, b)),
        entity: Ref::Point(base(&edit, a)),
    };
    assert_eq!(edit.coincident_merge(&kind), None);
    edit.add_constraint(kind);
    let (def, _) = edit.finish().unwrap();
    assert!(def.blocks.iter().any(|i| i.id == a));
    assert!(def.blocks.iter().any(|i| i.id == b));
}

/// An equation curve made a block is a plain spline of its instance, free
/// with it (mitcad#6907). A design made before that has the formulas and
/// the fixed points still: the next solve lets go of them, whatever the
/// parameter is now.
#[test]
fn an_equation_curve_in_an_instance_has_no_formulas_and_free_points() {
    let mut params = Parameters::default();
    let h = params
        .add(ParamSpec::user("h", "8 mm", Unit::MM), None)
        .unwrap();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let made = edit
        .equation_curve(&EquationInput {
            y: Some("h * (1 + x^2 / 100)".to_owned()),
            start: Some(ValueInput::Name("0".to_owned())),
            end: Some(ValueInput::Name("10".to_owned())),
            ..EquationInput::default()
        })
        .unwrap();
    let (before, _) = edit.finish().unwrap();
    let record = before.equations[0].clone();
    let mut edit = SketchEdit::new(before, &mut params, FeatureUid(1), "Sketch1");
    let (block, id) = edit
        .make_block(
            1,
            "Arch",
            &[Item::Entity(Ref::Curve(made.curve))],
            [0.0, 8.0],
            0.0,
            true,
        )
        .unwrap();
    let (def, report) = edit.finish().unwrap();
    let free = |def: &SketchDef| {
        def.equations.is_empty() && made.points.iter().all(|p| !def.entity(*p).unwrap().fixed)
    };
    assert!(free(&def), "{:?}", def.equations);
    assert_eq!(report.status.dof, 3);

    // As it was saved before, the parameter changed since.
    let mut older = def;
    older.equations.push(record);
    for p in &made.points {
        older.entity_mut(*p).unwrap().fixed = true;
    }
    params.set_expression(h, "4 mm").unwrap();
    let mut followed = older.clone();
    let warnings = follow_formulas(&mut followed, params.table());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(free(&followed), "{:?}", followed.equations);
    let edit = SketchEdit::new(older, &mut params, FeatureUid(1), "Sketch1");
    let (older, report) = edit.finish().unwrap();
    assert!(free(&older), "{:?}", older.equations);
    assert_eq!(report.status.dof, 3);
    let got = instance_points(&older, id, &block);
    let want = placed_points(&block, [0.0, 8.0], 0.0);
    for (g, w) in got.iter().zip(&want) {
        assert!(near(*g, *w), "{g:?} {w:?}");
    }
}

// Curves drawn in an open block from points outside it (mitcad#6912).

fn line_between(edit: &mut SketchEdit<'_>, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

/// Every point that the block's curves name is in the block.
#[track_caller]
fn names_its_own_points(content: &super::clipboard::Fragment) {
    let index = EntityIndex::new(&content.entities);
    for e in &content.entities {
        for p in e.kind.points() {
            assert!(index.point(p).is_some(), "{p:?} of {e:?} is not there");
        }
    }
}

/// Where the instance's `curve` starts in its block's frame.
fn start_in_block(def: &SketchDef, content: &super::clipboard::Fragment, curve: EntityUid) -> P2 {
    let (from, _) = def.blocks[0]
        .entities
        .iter()
        .find(|(_, to)| to.uid() == curve)
        .expect("the curve is the block's");
    let index = EntityIndex::new(&content.entities);
    let (start, _) = index.get(from.uid()).unwrap().kind.ends().unwrap();
    index.point(start).unwrap()
}

fn start_of(def: &SketchDef, curve: EntityUid) -> EntityUid {
    def.entity(curve).unwrap().kind.ends().unwrap().0
}

/// The Coincident constraints of the sketch between two points.
fn joins(def: &SketchDef) -> Vec<(EntityUid, EntityUid)> {
    def.constraints
        .iter()
        .filter_map(|c| match c.kind {
            ConstraintKind::Coincident {
                point: Ref::Point(a),
                entity: Ref::Point(b),
            } => Some((a, b)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_curve_in_an_open_block_gets_a_point_of_its_own_for_each_kind_of_point_outside() {
    // What the line starts on, where that is in the block's frame (its base
    // point is at (10, 0)), and whether a Coincident holds the two after.
    let cases = [
        ("free", [40.0, 5.0], true),
        ("fixed", [40.0, 5.0], true),
        ("origin", [-10.0, 0.0], true),
        ("other instance", [0.0, 50.0], true),
        ("base", [0.0, 0.0], false),
        ("tip", [f64::NAN; 2], false),
    ];
    for (name, local, joined) in cases {
        let mut params = Parameters::default();
        let (def, block) = slot_block(&mut params);
        let instance = def.blocks[0].clone();
        let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
        let other = SketchBlock {
            id: 2,
            name: "Other".to_owned(),
            ..block.clone()
        };
        let tip = instance.tip(&EntityIndex::new(&edit.def.entities)).unwrap();
        let on = match name {
            "free" => edit.add_point([50.0, 5.0]),
            "fixed" => {
                let p = edit.add_point([50.0, 5.0]);
                edit.set_fixed(&[Ref::Point(p)], true).unwrap();
                p
            }
            "origin" => edit.origin(),
            "other instance" => {
                let id = edit.insert_block(&other, [10.0, 50.0], 0.0).unwrap();
                edit.def.blocks.iter().find(|b| b.id == id).unwrap().base
            }
            "base" => instance.base,
            _ => tip,
        };
        let place = edit.at(on).unwrap();
        let local = if local[0].is_nan() {
            [place[0] - 10.0, place[1]]
        } else {
            local
        };
        edit.open_block(instance.id, &block, false).unwrap();
        let end = edit.add_point([5.0, -30.0]);
        let line = line_between(&mut edit, on, end);
        let closed = edit.close_block(instance.id).unwrap();
        names_its_own_points(&closed.content);
        let (def, report) = edit
            .finish()
            .unwrap_or_else(|e| panic!("on the {name} point: {e}"));
        assert!(report.status.conflicts.is_empty(), "{name}");
        assert!(report.status.redundant.is_empty(), "{name}");
        let at = start_in_block(&def, &closed.content, line);
        assert!(near(at, local), "{name}: {at:?}, not {local:?}");
        // The sketch's point is where it was, and only the instance's base
        // point is the line's as well.
        let index = EntityIndex::new(&def.entities);
        assert!(near(index.point(on).unwrap(), place), "{name}");
        let own = start_of(&def, line);
        assert_eq!(own == on, name == "base", "{name}");
        assert!(near(index.point(own).unwrap(), place), "{name}");
        let want = if joined { vec![(own, on)] } else { Vec::new() };
        assert_eq!(joins(&def), want, "{name}");
    }
}

#[test]
fn what_holds_a_block_to_the_point_a_curve_starts_on_goes_into_the_block() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let id = def.blocks[0].id;
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    // The sketch's own line, upright, on the point.
    let on = edit.add_point([50.0, 0.0]);
    let top = edit.add_point([50.0, 30.0]);
    let outer = line_between(&mut edit, on, top);
    let upright = edit.add_constraint(ConstraintKind::Vertical { line: outer });
    let height = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(on),
                b: Ref::Point(top),
            },
            Some(&ValueInput::Number(30.0)),
            false,
            None,
        )
        .unwrap();
    edit.open_block(id, &block, false).unwrap();
    let end = edit.add_point([80.0, 0.0]);
    let line = line_between(&mut edit, on, end);
    let level = edit.add_constraint(ConstraintKind::HorizontalPoints {
        a: Ref::Point(on),
        b: Ref::Point(end),
    });
    let length = edit
        .add_dimension(
            DimensionKind::Distance {
                a: Ref::Point(on),
                b: Ref::Point(end),
            },
            Some(&ValueInput::Number(30.0)),
            false,
            None,
        )
        .unwrap();
    let closed = edit.close_block(id).unwrap();
    names_its_own_points(&closed.content);
    let (def, report) = edit.finish().unwrap();
    assert!(report.status.redundant.is_empty());
    // The instance's turn, the point, and nothing more of the upright line.
    assert_eq!(report.status.dof, 3);
    let content = EntityIndex::new(&closed.content.entities);
    let refs = |k: ConstraintUid| -> Vec<Ref> {
        let constraint = closed.content.constraints.iter().find(|c| c.id == k);
        let dimension = closed.content.dimensions.iter().find(|d| d.id == k);
        match (constraint, dimension) {
            (Some(c), _) => c.kind.refs(),
            (_, Some(d)) => d.kind.refs(),
            _ => panic!("{k} is not in the block"),
        }
    };
    for k in [level, length] {
        let at: Vec<P2> = refs(k)
            .iter()
            .map(|r| content.point(r.uid()).expect("a point of the block"))
            .collect();
        assert!(
            near(at[0], [40.0, 0.0]) && near(at[1], [70.0, 0.0]),
            "{at:?}"
        );
        assert!(def.constraints.iter().all(|c| c.id != k));
        assert!(def.dimensions.iter().all(|d| d.id != k));
    }
    // The sketch's line and what holds it are as they were.
    assert_eq!(
        def.entity(outer).unwrap().kind.ends(),
        Some((on, top)),
        "the sketch's line keeps the point"
    );
    assert!(def.constraints.iter().any(|c| c.id == upright));
    let kept = def.dimensions.iter().find(|d| d.id == height).unwrap();
    assert_eq!(kept.kind.refs(), vec![Ref::Point(on), Ref::Point(top)]);
    let own = start_of(&def, line);
    assert_eq!(joins(&def), vec![(own, on)]);

    // Opened again, a second line from the same point: in the block the two
    // lines are joined, and the instance stays on the sketch's point.
    let block = SketchBlock {
        content: closed.content,
        ..block
    };
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.open_block(id, &block, false).unwrap();
    let end = edit.add_point([70.0, -20.0]);
    let second = line_between(&mut edit, on, end);
    let closed = edit.close_block(id).unwrap();
    names_its_own_points(&closed.content);
    assert_eq!(
        closed.content.constraints.len(),
        block.content.constraints.len() + 1
    );
    let (def, report) = edit.finish().unwrap();
    assert!(report.status.redundant.is_empty());
    assert_eq!(report.status.dof, 3);
    assert_eq!(joins(&def), vec![(start_of(&def, second), on)]);
}

#[test]
fn a_handle_relation_of_two_splines_on_the_point_names_each_ones_own_point() {
    use super::spline_handles::{HandleRef, HandleTo};
    use super::spline_tangents::HandleSide;

    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let id = def.blocks[0].id;
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let spline = |edit: &mut SketchEdit<'_>, points: Vec<EntityUid>| {
        edit.add_curve(EntityKind::FittedSpline {
            points,
            closed: false,
            tangents: Vec::new(),
        })
    };
    let from = edit.add_point([30.0, 40.0]);
    let on = edit.add_point([50.0, 40.0]);
    let outer = spline(&mut edit, vec![from, on]);
    edit.open_block(id, &block, false).unwrap();
    let to = edit.add_point([70.0, 40.0]);
    let inner = spline(&mut edit, vec![on, to]);
    let handle = |curve, side| HandleRef {
        curve,
        point: on,
        side,
    };
    let smooth = edit.add_constraint(ConstraintKind::HandleParallel {
        handle: handle(outer, HandleSide::Before),
        to: HandleTo::Handle(handle(inner, HandleSide::After)),
    });
    let closed = edit.close_block(id).unwrap();
    names_its_own_points(&closed.content);
    let own = start_of(&edit.def, inner);
    assert_ne!(own, on);
    let kept = edit.def.constraints.iter().find(|c| c.id == smooth);
    assert_eq!(
        kept.expect("it stays in the sketch").kind,
        ConstraintKind::HandleParallel {
            handle: handle(outer, HandleSide::Before),
            to: HandleTo::Handle(HandleRef {
                curve: inner,
                point: own,
                side: HandleSide::After,
            }),
        }
    );
    edit.def.check_definition().unwrap();
}

#[test]
fn a_pattern_in_the_block_keeps_its_copies_when_its_curve_gets_a_point() {
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let id = def.blocks[0].id;
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let on = edit.add_point([50.0, 0.0]);
    edit.open_block(id, &block, false).unwrap();
    let end = edit.add_point([60.0, 0.0]);
    let line = line_between(&mut edit, on, end);
    let step = ValueInput::Number(5.0);
    edit.rectangular_pattern(
        &[Ref::Curve(line)],
        [0.0, 1.0],
        None,
        [3, 1],
        [&step, &step],
        [false, false],
    )
    .unwrap();
    // The copied lines, and where each starts.
    let starts = |def: &SketchDef, lines: &[EntityUid]| -> Vec<P2> {
        let index = EntityIndex::new(&def.entities);
        lines
            .iter()
            .map(|line| index.point(start_of(def, *line)).unwrap())
            .collect()
    };
    let copies: Vec<EntityUid> = edit.def.patterns[0]
        .copies
        .iter()
        .flat_map(|copy| copy.entities.values())
        .filter(|made| !made.is_point())
        .map(|made| made.uid())
        .collect();
    assert_eq!(copies.len(), 2);
    let before = starts(&edit.def, &copies);
    let closed = edit.close_block(id).unwrap();
    names_its_own_points(&closed.content);
    // The line and its two copies, three entities each.
    assert_eq!(
        closed.content.entities.len(),
        block.content.entities.len() + 9
    );
    // They are plain lines of the block, which no pattern makes again
    // (mitcad#6919).
    assert!(edit.def.patterns.is_empty());
    let (def, _) = edit.finish().unwrap();
    assert_ne!(start_of(&def, line), on);
    for (was, now) in before.into_iter().zip(starts(&def, &copies)) {
        assert!(near(was, now), "a copy went from {was:?} to {now:?}");
    }
}

/// The Coincident constraints of `def` that hold a point on `curve`.
fn held_on(def: &SketchDef, curve: EntityUid) -> usize {
    def.constraints
        .iter()
        .filter(|c| {
            matches!(c.kind, ConstraintKind::Coincident { entity, .. } if entity == Ref::Curve(curve))
        })
        .count()
}

#[test]
fn a_line_trimmed_at_a_block_stays_where_it_was_cut_when_the_edit_is_canceled() {
    // A circle block of radius 10, and one of radius 5 made 10 while it is
    // open: a level line 8 above the centre, trimmed at the circle, ends at
    // (6, 8). Back at radius 5 the circle does not reach the line: the end
    // is no longer held on it, and the sketch solves.
    for (radius, holds) in [(10.0, 1), (5.0, 0)] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let center = edit.add_point([0.0, 0.0]);
        let circle = edit.add_curve(EntityKind::Circle {
            center,
            radius,
            start: 0.0,
        });
        let items = [
            Item::Entity(Ref::Point(center)),
            Item::Entity(Ref::Curve(circle)),
        ];
        let (block, id) = edit
            .make_block(1, "Hole", &items, [0.0, 0.0], 0.0, true)
            .unwrap();
        let start = edit.add_point([-20.0, 8.0]);
        let end = edit.add_point([20.0, 8.0]);
        let line = edit.add_curve(EntityKind::Line {
            start,
            end,
            centerline: false,
        });
        edit.def.entity_mut(start).unwrap().fixed = true;
        edit.add_constraint(ConstraintKind::Horizontal { line });

        edit.open_block(id, &block, false).unwrap();
        if let EntityKind::Circle { radius, .. } = &mut edit.def.entity_mut(circle).unwrap().kind {
            *radius = 10.0;
        }
        edit.trim(line, [15.0, 8.0]).unwrap();
        assert_eq!(held_on(&edit.def, circle), 1);
        edit.cancel_block(id, &block).unwrap();
        let (def, _) = edit.finish().unwrap();

        let index = EntityIndex::new(&def.entities);
        let Some(EntityKind::Line { start, end, .. }) = index.get(line).map(|e| &e.kind) else {
            panic!("the line is gone");
        };
        assert!(near(index.point(*start).unwrap(), [-20.0, 8.0]));
        assert!(near(index.point(*end).unwrap(), [6.0, 8.0]));
        assert_eq!(held_on(&def, circle), holds, "radius {radius}");
        assert!(matches!(
            index.get(circle).unwrap().kind,
            EntityKind::Circle { radius: r, .. } if (r - radius).abs() < TOL
        ));
        assert!(def.blocks[0].open.is_none());
    }
}

#[test]
fn a_canceled_trim_of_the_blocks_own_line_keeps_what_the_sketch_holds_on_it() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let line = |edit: &mut SketchEdit<'_>, a: P2, b: P2| {
        let (start, end) = (edit.add_point(a), edit.add_point(b));
        edit.add_curve(EntityKind::Line {
            start,
            end,
            centerline: false,
        })
    };
    let upright = line(&mut edit, [0.0, -10.0], [0.0, 10.0]);
    let items = everything(&edit.def);
    let (block, id) = edit
        .make_block(1, "Rib", &items, [0.0, -10.0], 0.0, true)
        .unwrap();
    let across = line(&mut edit, [-20.0, 0.0], [20.0, 0.0]);
    let held = edit.add_point([0.0, -5.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(held),
        entity: Ref::Curve(upright),
    });

    edit.open_block(id, &block, false).unwrap();
    edit.trim(upright, [0.0, 5.0]).unwrap();
    edit.cancel_block(id, &block).unwrap();
    let (def, _) = edit.finish().unwrap();

    let index = EntityIndex::new(&def.entities);
    let ends = |curve: EntityUid| {
        let (a, b) = index.get(curve).unwrap().kind.ends().unwrap();
        [index.point(a).unwrap(), index.point(b).unwrap()]
    };
    let [low, high] = ends(upright);
    assert!(near(low, [0.0, -10.0]) && near(high, [0.0, 10.0]));
    let [left, right] = ends(across);
    assert!(near(left, [-20.0, 0.0]) && near(right, [20.0, 0.0]));
    assert_eq!(held_on(&def, upright), 1);
    assert!(def.blocks[0].lost.is_empty());
}

#[test]
fn a_fillet_of_an_arc_and_a_line_beside_the_open_block_stays_in_the_sketch() {
    for cancel in [true, false] {
        let mut params = Parameters::default();
        let (def, block) = slot_block(&mut params);
        let id = def.blocks[0].id;
        let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
        let center = edit.add_point([100.0, 0.0]);
        let corner = edit.add_point([110.0, 0.0]);
        let top = edit.add_point([100.0, 10.0]);
        let far = edit.add_point([130.0, 0.0]);
        let arc = edit.add_curve(EntityKind::Arc {
            center,
            start: corner,
            end: top,
        });
        let line = edit.add_curve(EntityKind::Line {
            start: corner,
            end: far,
            centerline: false,
        });
        edit.open_block(id, &block, false).unwrap();
        let fillet = edit.fillet(arc, line, &ValueInput::Number(2.0)).unwrap();
        let points = edit.def.entity(fillet).unwrap().kind.points();
        if cancel {
            edit.cancel_block(id, &block).unwrap();
        } else {
            let closed = edit.close_block(id).unwrap();
            assert_eq!(
                closed.content.entities.len(),
                block.content.entities.len(),
                "nothing of the fillet goes into the block"
            );
        }
        let (def, _) = edit.finish().unwrap();
        assert!(def.entity(fillet).is_some(), "cancel {cancel}");
        assert!(def.entity(corner).is_some(), "cancel {cancel}");
        assert!(points.iter().all(|p| def.entity(*p).is_some()));
        assert!(matches!(
            def.entity(line).unwrap().kind,
            EntityKind::Line { start, .. } if points.contains(&start)
        ));
        assert!(
            def.blocks[0]
                .entities
                .values()
                .all(|r| r.uid() != fillet && !points.contains(&r.uid()))
        );
    }
}

/// The offset of the block's own slot, whose lines touch its arcs, made
/// while the block is open: in the block its tangent corners are
/// constraints, and nothing there repeats another when it opens again.
#[test]
fn an_offset_inside_the_block_becomes_constraints_that_repeat_nothing() {
    let mut params = Parameters::default();
    let (_, curves) = slot_sketch(&mut params);
    let mut params = Parameters::default();
    let (def, block) = slot_block(&mut params);
    let id = def.blocks[0].id;
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.open_block(id, &block, false).unwrap();
    edit.offset(&curves, &ValueInput::Number(2.0)).unwrap();
    assert_eq!(edit.def.offsets.len(), 1);
    let closed = edit.close_block(id).unwrap();
    assert!(edit.def.offsets.is_empty());
    let (def, report) = edit.finish().unwrap();
    assert_eq!(report.status.dof, 3);
    assert!(def.constraints.is_empty(), "{:?}", def.constraints);
    assert!(def.dimensions.is_empty(), "{:?}", def.dimensions);
    let tangents = |block: &SketchBlock| {
        block
            .content
            .constraints
            .iter()
            .filter(|c| matches!(c.kind, ConstraintKind::Tangent { .. }))
            .count()
    };
    let block = SketchBlock {
        content: closed.content,
        instances: closed.instances,
        ..block
    };
    assert_eq!(tangents(&block), 8, "the slot's four and the offset's");
    assert!(
        block
            .content
            .dimensions
            .iter()
            .all(|d| matches!(d.kind, DimensionKind::Length { .. }))
    );
    assert_eq!(block.content.dimensions.len(), 2, "each arc's distance");

    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.open_block(id, &block, false).unwrap();
    let (_, report) = edit.finish().unwrap();
    assert!(
        report.status.redundant.is_empty(),
        "{:?}",
        report.status.redundant
    );
}

/// Offsets of curves drawn in the open block on points outside it
/// (mitcad#7073): the block holds their distance on points of its own, and
/// nothing there repeats another when it opens again.
#[test]
fn an_offset_of_a_curve_on_points_outside_the_block_keeps_its_distance_in_it() {
    for (name, own_dimension) in [
        ("circle", "length"),
        ("circle about the base", "length"),
        ("arc", "length"),
        ("line", "line_distance"),
    ] {
        let mut params = Parameters::default();
        let (def, block) = slot_block(&mut params);
        let instance = def.blocks[0].clone();
        let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
        let on = edit.add_point([50.0, 5.0]);
        let start = edit.add_point([60.0, 5.0]);
        edit.open_block(instance.id, &block, false).unwrap();
        let source = match name {
            "circle" | "circle about the base" => {
                let center = if name == "circle" { on } else { instance.base };
                edit.add_curve(EntityKind::Circle {
                    center,
                    radius: 7.0,
                    start: 0.0,
                })
            }
            "arc" => {
                let end = edit.add_point([50.0, 15.0]);
                edit.add_curve(EntityKind::Arc {
                    center: on,
                    start,
                    end,
                })
            }
            _ => line_between(&mut edit, on, start),
        };
        let (_, made) = edit.offset(&[source], &ValueInput::Number(2.0)).unwrap();
        let closed = edit.close_block(instance.id).unwrap();
        names_its_own_points(&closed.content);
        let (def, report) = edit.finish().unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(def.offsets.is_empty(), "{name}");
        assert!(def.dimensions.is_empty(), "{name}: {:?}", def.dimensions);
        assert!(
            report.notes.iter().all(|n| !n.contains("no longer linked")),
            "{name}: {:?}",
            report.notes
        );
        assert!(report.status.conflicts.is_empty(), "{name}");
        assert!(report.status.redundant.is_empty(), "{name}");
        assert!(
            def.blocks[0].entities.values().any(|r| r.uid() == made[0]),
            "{name}"
        );
        let distances: Vec<(&str, f64)> = closed
            .content
            .dimensions
            .iter()
            .skip(block.content.dimensions.len())
            .map(|d| (d.kind.type_name(), d.value.as_ref().unwrap().value))
            .collect();
        assert_eq!(distances, [(own_dimension, 2.0)], "{name}");

        let block = SketchBlock {
            content: closed.content,
            ..block
        };
        let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
        edit.open_block(instance.id, &block, false).unwrap();
        let (_, report) = edit.finish().unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            report.status.redundant.is_empty(),
            "{name}: {:?}",
            report.status.redundant
        );
    }
}
