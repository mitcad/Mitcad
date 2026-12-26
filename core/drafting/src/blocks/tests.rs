// SPDX-License-Identifier: MIT
//! Blocks (mitcad#4747): definitions stay one however many references,
//! a changed definition changes every reference, attributes, explode with
//! by-block properties, nested blocks, the block edited in place, and the
//! renderer and the snaps reading blocks through references.

use std::collections::{BTreeMap, HashSet};
use std::f64::consts::FRAC_PI_2;

use super::*;
use crate::command::{CommandLine, Input, Registry, Ucs};
use crate::entity::{Arc, Circle, Line};
use crate::rect::Rect;
use crate::render::{ViewSpec, render_view, style_key};
use crate::save::{SavedDrafting, load, save_inline};
use crate::snap::{SnapAsk, SnapKind, SnapSettings, snap, snap_in};

const EPS: f64 = 1e-9;

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < EPS && (a[1] - b[1]).abs() < EPS
}

fn layer0(d: &Drafting) -> Handle {
    d.tables.layers.by_name("0").unwrap().handle
}

fn line(d: &mut Drafting, start: P2, end: P2) -> Handle {
    let common = Common::on(layer0(d));
    d.add(
        &SpaceId::Model,
        common,
        EntityKind::Line(Line { start, end }),
    )
    .unwrap()
}

fn lines(store: &Store<Entity>) -> Vec<(P2, P2)> {
    store
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some((l.start, l.end)),
            _ => None,
        })
        .collect()
}

fn attdef(tag: &str, value: &str, at: P2, modes: u8) -> EntityKind {
    EntityKind::AttDef(Box::new(AttDef {
        text: Text {
            at,
            align_at: None,
            height: 2.0,
            text: value.to_string(),
            rotation: 0.0,
            width_factor: 1.0,
            oblique: 0.0,
            style: Handle::NONE,
            halign: 0,
            valign: 0,
            flags: 0,
        },
        tag: tag.to_string(),
        prompt: format!("The {}", tag.to_lowercase()),
        modes,
        field_length: 0,
        lock_position: false,
    }))
}

/// A block "Door" of a line (0,0)-(10,0) with the base (0,0), defined
/// from the model and its originals removed.
fn door(d: &mut Drafting) -> Handle {
    let l = line(d, [0.0, 0.0], [10.0, 0.0]);
    d.define_block(&SpaceId::Model, "Door", [0.0, 0.0], &[l], Originals::Delete)
        .unwrap()
        .0
}

fn insert_of(d: &Drafting, h: Handle) -> Insert {
    match &d.model.get(h).unwrap().kind {
        EntityKind::Insert(i) => i.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn ten_thousand_references_keep_one_definition_and_follow_its_change() {
    let mut d = Drafting::new();
    let block = door(&mut d);
    let layer = layer0(&d);
    let mut references = Vec::new();
    for i in 0..10_000 {
        let spec = InsertSpec::at(block, [(i % 100) as f64 * 20.0, (i / 100) as f64 * 20.0]);
        references.push(
            d.insert_block(&SpaceId::Model, Common::on(layer), &spec)
                .unwrap(),
        );
    }
    assert_eq!(d.tables.blocks.len(), 1);
    assert_eq!(d.tables.blocks.get(block).unwrap().entities.len(), 1);
    assert_eq!(d.model.len(), 10_000);
    assert!(
        d.model
            .iter()
            .all(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block == block))
    );
    let extent = insert_of(&d, references[123]).extent.unwrap();
    assert!((extent.width() - 10.0).abs() < EPS);

    // The definition edited by its name: a second line, longer.
    d.open_block_edit(&SpaceId::Model, None, Some(block))
        .unwrap();
    assert_eq!(d.model.len(), 10_001, "the working copy");
    line(&mut d, [0.0, 0.0], [0.0, 15.0]);
    d.close_block_edit(true).unwrap();
    assert!(d.block_edit().is_none());
    assert_eq!(d.model.len(), 10_000, "the working entities left");
    assert_eq!(d.tables.blocks.get(block).unwrap().entities.len(), 2);
    for h in &references {
        let extent = insert_of(&d, *h).extent.unwrap();
        assert!((extent.height() - 15.0).abs() < EPS);
    }
    // The spatial index follows: a pick where only the new line shows.
    let at = insert_of(&d, references[0]).at;
    assert_eq!(
        reference_at(&d.model, [at[0], at[1] + 14.0]),
        Some(references[0])
    );
}

#[test]
fn a_block_is_defined_keeping_converting_or_deleting_its_entities() {
    let mut d = Drafting::new();
    let a = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let b = line(&mut d, [10.0, 0.0], [10.0, 5.0]);
    let (keep, none) = d
        .define_block(
            &SpaceId::Model,
            "Kept",
            [0.0, 0.0],
            &[b, a],
            Originals::Keep,
        )
        .unwrap();
    assert!(none.is_none());
    assert_eq!(d.model.len(), 2, "the originals stay");
    let kept = d.tables.blocks.get(keep).unwrap();
    // In draw order, with handles of their own.
    assert_eq!(lines(&kept.entities)[0], ([0.0, 0.0], [10.0, 0.0]));
    assert!(kept.entities.iter().all(|e| e.handle != a && e.handle != b));

    let (block, reference) = d
        .define_block(
            &SpaceId::Model,
            "Corner",
            [10.0, 0.0],
            &[a, b],
            Originals::Convert,
        )
        .unwrap();
    let reference = reference.unwrap();
    assert_eq!(d.model.len(), 1);
    let i = insert_of(&d, reference);
    assert_eq!((i.block, i.at), (block, [10.0, 0.0]));
    assert!(near(i.extent.unwrap().corners()[0], [0.0, 0.0]));

    // Names: taken (any case), empty, with a character a name cannot have.
    let c = line(&mut d, [0.0, 0.0], [1.0, 1.0]);
    for name in ["corner", " ", "a/b", "*U1"] {
        assert!(
            d.define_block(&SpaceId::Model, name, [0.0, 0.0], &[c], Originals::Keep)
                .is_err(),
            "{name}"
        );
    }
    // Entities on a locked layer are moved into a block only kept.
    let layer = layer0(&d);
    d.tables_mut().layers.get_mut(layer).unwrap().locked = true;
    assert!(
        d.define_block(&SpaceId::Model, "L", [0.0, 0.0], &[c], Originals::Convert)
            .is_err()
    );
    assert!(
        d.define_block(&SpaceId::Model, "L", [0.0, 0.0], &[c], Originals::Keep)
            .is_ok()
    );
}

#[test]
fn references_carry_attribute_values_placed_by_the_reference() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    let l = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let tag = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            attdef("TAG", "D1", [1.0, 1.0], 0),
        )
        .unwrap();
    let secret = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            attdef("SECRET", "x", [1.0, 3.0], ATTRIBUTE_INVISIBLE),
        )
        .unwrap();
    let maker = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            attdef("MAKER", "MitCad", [1.0, 5.0], ATTRIBUTE_CONSTANT),
        )
        .unwrap();
    let (block, _) = d
        .define_block(
            &SpaceId::Model,
            "Door",
            [0.0, 0.0],
            &[l, tag, secret, maker],
            Originals::Delete,
        )
        .unwrap();
    assert!(d.tables.blocks.get(block).unwrap().attributes);
    let tags: Vec<&str> = attribute_defs(d.tables.blocks.get(block).unwrap())
        .iter()
        .map(|a| a.tag.as_str())
        .collect();
    assert_eq!(tags, ["TAG", "SECRET"], "a constant one carries no value");

    let mut spec = InsertSpec::at(block, [100.0, 0.0]);
    spec.scale = [2.0, 2.0];
    spec.rotation = FRAC_PI_2;
    spec.values = BTreeMap::from([("tag".to_string(), "D7".to_string())]);
    let h = d
        .insert_block(&SpaceId::Model, Common::on(layer), &spec)
        .unwrap();
    let i = insert_of(&d, h);
    assert_eq!(i.attributes.len(), 2);
    let a = &i.attributes[0];
    assert_eq!((a.tag.as_str(), a.text.as_str()), ("TAG", "D7"));
    assert!(near(a.at, [98.0, 2.0]), "{:?}", a.at);
    assert!((a.height - 4.0).abs() < EPS);
    assert!((a.rotation - FRAC_PI_2).abs() < EPS);
    assert_eq!(i.attributes[1].text, "x", "the default");
    assert!(i.attributes[1].invisible);

    // An unknown tag is refused; values set by tag.
    spec.values = BTreeMap::from([("NONE".to_string(), "1".to_string())]);
    assert!(
        d.insert_block(&SpaceId::Model, Common::on(layer), &spec)
            .is_err()
    );
    d.set_attributes(
        &SpaceId::Model,
        h,
        &BTreeMap::from([("Tag".to_string(), "D9".to_string())]),
    )
    .unwrap();
    assert_eq!(insert_of(&d, h).attributes[0].text, "D9");
    assert!(
        d.set_attributes(
            &SpaceId::Model,
            h,
            &BTreeMap::from([("NONE".to_string(), "1".to_string())]),
        )
        .is_err()
    );
}

#[test]
fn explode_places_the_blocks_entities_keeping_their_look() {
    let mut d = Drafting::new();
    let zero = layer0(&d);
    let mut walls = d.tables.layers.get(zero).unwrap().clone();
    walls.handle = d.next_handle();
    walls.name = "Walls".to_string();
    let walls = {
        let h = walls.handle;
        d.tables_mut().layers.insert(walls);
        h
    };
    let mut by_block = Common::on(zero);
    by_block.color = Color::ByBlock;
    let l = d
        .add(
            &SpaceId::Model,
            by_block,
            EntityKind::Line(Line {
                start: [1.0, 0.0],
                end: [3.0, 0.0],
            }),
        )
        .unwrap();
    let tag = d
        .add(
            &SpaceId::Model,
            Common::on(zero),
            attdef("TAG", "A", [0.0, 2.0], 0),
        )
        .unwrap();
    let maker = d
        .add(
            &SpaceId::Model,
            Common::on(zero),
            attdef("MAKER", "M", [0.0, 4.0], ATTRIBUTE_CONSTANT),
        )
        .unwrap();
    let (block, _) = d
        .define_block(
            &SpaceId::Model,
            "B",
            [1.0, 0.0],
            &[l, tag, maker],
            Originals::Delete,
        )
        .unwrap();
    let mut common = Common::on(walls);
    common.color = Color::Index(1);
    let mut spec = InsertSpec::at(block, [10.0, 10.0]);
    spec.rotation = FRAC_PI_2;
    spec.columns = 2;
    spec.column_spacing = 5.0;
    let h = d.insert_block(&SpaceId::Model, common, &spec).unwrap();

    let made = d.explode(&SpaceId::Model, &[h]).unwrap();
    assert!(d.model.get(h).is_none(), "the reference is gone");
    // Two copies of the line and of the constant text, and the value.
    assert_eq!(made.len(), 5);
    let mut ends = lines(&d.model);
    ends.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
    // Turned a quarter: the column spacing goes up.
    assert!(near(ends[0].0, [10.0, 10.0]) && near(ends[0].1, [10.0, 12.0]));
    assert!(near(ends[1].0, [10.0, 15.0]) && near(ends[1].1, [10.0, 17.0]));
    for e in d.model.iter() {
        assert_eq!(e.common.layer, walls, "layer 0 becomes the reference's");
        if matches!(e.kind, EntityKind::Line(_)) {
            assert_eq!(e.common.color, Color::Index(1), "by block");
        }
    }
    let texts: Vec<String> = d
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Text(t) => Some(t.text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["M", "M", "A"]);
    assert!(
        !d.model
            .iter()
            .any(|e| matches!(e.kind, EntityKind::AttDef(_)))
    );
    // Only references explode.
    assert!(d.explode(&SpaceId::Model, &[made[0]]).is_err());
}

#[test]
fn a_mirrored_reference_turns_arcs_the_other_way() {
    let arc = EntityKind::Arc(Arc {
        center: [0.0, 0.0],
        radius: 2.0,
        start_angle: 0.0,
        end_angle: FRAC_PI_2,
    });
    let insert = Insert {
        block: Handle::NONE,
        at: [0.0, 0.0],
        scale: [-1.0, 1.0],
        rotation: 0.0,
        columns: 1,
        rows: 1,
        column_spacing: 0.0,
        row_spacing: 0.0,
        attributes: Vec::new(),
        extent: None,
    };
    let m = Placement::of_insert(&insert, [0.0, 0.0], 0, 0);
    let EntityKind::Arc(placed) = place_kind(&arc, &m).unwrap() else {
        panic!()
    };
    // The quarter from +x to +y mirrored: from +y to -x.
    assert!((placed.start_angle - FRAC_PI_2).abs() < EPS);
    assert!((placed.end_angle - std::f64::consts::PI).abs() < EPS);
    // Unequal scales keep a line, refuse an arc.
    let stretched = Insert {
        scale: [2.0, 1.0],
        ..insert
    };
    let m = Placement::of_insert(&stretched, [0.0, 0.0], 0, 0);
    assert!(place_kind(&arc, &m).is_err());
    assert!(near(
        m.inverse().unwrap().then(&m).apply([3.0, 4.0]),
        [3.0, 4.0]
    ));
}

fn reference(scale: [f64; 2]) -> Insert {
    Insert {
        block: Handle::NONE,
        at: [10.0, 0.0],
        scale,
        rotation: 0.0,
        columns: 1,
        rows: 1,
        column_spacing: 0.0,
        row_spacing: 0.0,
        attributes: Vec::new(),
        extent: None,
    }
}

/// A reference scaled unequally keeps #4747's affine placement: what
/// stays its kind is placed, the rest refused in the same words; one
/// scaled alike is a similarity, placed by the modify commands'
/// transforms.
#[test]
fn a_reference_scaled_unequally_places_only_what_stays_its_kind() {
    use crate::entity::{Polyline, Vertex};
    let m = Placement::of_insert(&reference([2.0, 1.0]), [0.0, 0.0], 0, 0);
    assert!(m.similarity().is_none() && m.conformal().is_none());
    let EntityKind::Line(l) = place_kind(
        &EntityKind::Line(Line {
            start: [1.0, 1.0],
            end: [2.0, 3.0],
        }),
        &m,
    )
    .unwrap() else {
        panic!("a line")
    };
    assert!(near(l.start, [12.0, 1.0]) && near(l.end, [14.0, 3.0]));
    let straight = |bulge: f64| {
        EntityKind::Polyline(Polyline {
            vertices: vec![
                Vertex {
                    bulge,
                    ..Vertex::at([0.0, 0.0])
                },
                Vertex::at([1.0, 1.0]),
            ],
            closed: false,
            width: 0.0,
            linetype_gen: false,
            curve: None,
        })
    };
    let EntityKind::Polyline(p) = place_kind(&straight(0.0), &m).unwrap() else {
        panic!("a polyline")
    };
    assert!(near(p.vertices[1].at, [12.0, 1.0]));
    let unequal = "A block reference scaled differently along x and y can only be broken into \
                   lines, straight polylines, points, splines and solid fills; its block has \
                   circles, arcs, texts or other shapes.";
    assert_eq!(place_kind(&straight(0.5), &m).unwrap_err(), unequal);
    let circle = EntityKind::Circle(Circle {
        center: [0.0, 0.0],
        radius: 1.0,
    });
    assert_eq!(place_kind(&circle, &m).unwrap_err(), unequal);
    let unknown = EntityKind::Unknown(crate::raw::RawEntity {
        dxf_type: "ACAD_PROXY_ENTITY".to_string(),
        groups: Vec::new(),
        followers: Vec::new(),
    });
    let kept = "A block's entity of a kind MitCad keeps as the file has it cannot be placed \
                out of its block.";
    assert_eq!(place_kind(&unknown, &m).unwrap_err(), kept);

    // Scaled alike: a similarity, the circle placed, the same refusal.
    let alike = Placement::of_insert(&reference([2.0, 2.0]), [0.0, 0.0], 0, 0);
    assert!(alike.similarity().is_some());
    let EntityKind::Circle(c) = place_kind(&circle, &alike).unwrap() else {
        panic!("a circle")
    };
    assert!(near(c.center, [10.0, 0.0]) && (c.radius - 2.0).abs() < EPS);
    assert_eq!(place_kind(&unknown, &alike).unwrap_err(), kept);
    // The block editor's way back.
    let back = m.inverse().unwrap();
    assert!(near(back.apply(m.apply([3.0, -4.0])), [3.0, -4.0]));
}

#[test]
fn nested_blocks_follow_and_cannot_hold_themselves() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    let inner = door(&mut d);
    let r = d
        .insert_block(
            &SpaceId::Model,
            Common::on(layer),
            &InsertSpec::at(inner, [0.0, 0.0]),
        )
        .unwrap();
    let c = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            EntityKind::Circle(Circle {
                center: [5.0, 20.0],
                radius: 1.0,
            }),
        )
        .unwrap();
    let (outer, _) = d
        .define_block(
            &SpaceId::Model,
            "Room",
            [0.0, 0.0],
            &[r, c],
            Originals::Delete,
        )
        .unwrap();
    assert!(holds(&d.tables, outer, inner));
    assert!(!holds(&d.tables, inner, outer));
    let top = d
        .insert_block(
            &SpaceId::Model,
            Common::on(layer),
            &InsertSpec::at(outer, [0.0, 0.0]),
        )
        .unwrap();
    assert!((insert_of(&d, top).extent.unwrap().width() - 10.0).abs() < EPS);

    // The inner block made longer: the outer block's reference of it and
    // the top reference follow.
    d.open_block_edit(&SpaceId::Model, None, Some(inner))
        .unwrap();
    let working = d.block_edit().unwrap().working.clone();
    d.model.modify(working[0], |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end = [30.0, 0.0];
        }
    });
    d.close_block_edit(true).unwrap();
    assert!((insert_of(&d, top).extent.unwrap().width() - 30.0).abs() < EPS);

    // A reference of the outer block put into the inner one is refused.
    d.open_block_edit(&SpaceId::Model, None, Some(inner))
        .unwrap();
    d.insert_block(
        &SpaceId::Model,
        Common::on(layer),
        &InsertSpec::at(outer, [50.0, 0.0]),
    )
    .unwrap();
    assert!(d.close_block_edit(true).is_err());
    assert!(d.block_edit().is_some(), "still open");
    d.close_block_edit(false).unwrap();
    assert_eq!(d.model.len(), 1, "discarded: only the top reference");
    assert_eq!(d.tables.blocks.get(inner).unwrap().entities.len(), 1);
}

#[test]
fn a_block_edited_through_a_reference_maps_back_into_the_block() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    let block = door(&mut d);
    let mut spec = InsertSpec::at(block, [100.0, 50.0]);
    spec.scale = [2.0, 2.0];
    spec.rotation = FRAC_PI_2;
    let r = d
        .insert_block(&SpaceId::Model, Common::on(layer), &spec)
        .unwrap();
    let other = d
        .insert_block(
            &SpaceId::Model,
            Common::on(layer),
            &InsertSpec::at(block, [0.0, 0.0]),
        )
        .unwrap();
    d.open_block_edit(&SpaceId::Model, Some(r), None).unwrap();
    assert!(d.open_block_edit(&SpaceId::Model, Some(r), None).is_err());
    // The working copy shows where the reference shows the block.
    let edit = d.block_edit().unwrap().clone();
    let shown = lines(&d.model);
    assert!(near(shown[0].0, [100.0, 50.0]) && near(shown[0].1, [100.0, 70.0]));

    // Saved in the drawing (its JSON) and read back.
    let json = serde_json::to_value(save_inline(&d)).unwrap();
    let saved: SavedDrafting = serde_json::from_value(json).unwrap();
    let mut d = load(&saved, None, None).unwrap();
    assert_eq!(d.block_edit(), Some(&edit));

    // A line drawn where the reference shows its block's (5,0)-(5,5).
    line(&mut d, [100.0, 60.0], [90.0, 60.0]);
    d.close_block_edit(true).unwrap();
    let def = d.tables.blocks.get(block).unwrap();
    let ends = lines(&def.entities);
    assert_eq!(ends.len(), 2);
    assert!(near(ends[1].0, [5.0, 0.0]) && near(ends[1].1, [5.0, 5.0]));
    // Every reference shows it.
    assert!((insert_of(&d, other).extent.unwrap().height() - 5.0).abs() < EPS);
    assert_eq!(d.model.len(), 2);
}

#[test]
fn the_renderer_hides_the_edited_reference_and_fades_the_rest() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    let l = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let maker = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            attdef("MAKER", "Made", [0.0, 2.0], ATTRIBUTE_CONSTANT),
        )
        .unwrap();
    let (block, _) = d
        .define_block(
            &SpaceId::Model,
            "B",
            [0.0, 0.0],
            &[l, maker],
            Originals::Delete,
        )
        .unwrap();
    let r = d
        .insert_block(
            &SpaceId::Model,
            Common::on(layer),
            &InsertSpec::at(block, [0.0, 0.0]),
        )
        .unwrap();
    line(&mut d, [0.0, 20.0], [10.0, 20.0]);
    let spec = ViewSpec {
        window: Rect::new([-50.0, -50.0], [50.0, 50.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let render =
        |d: &Drafting| render_view(d, &SpaceId::Model, &spec, &HashSet::new(), &|_| false).unwrap();
    let v = render(&d);
    let texts: Vec<String> = v
        .tiles
        .iter()
        .flat_map(|t| t.groups.iter())
        .flat_map(|g| g.texts.iter().map(|t| t.text.clone()))
        .collect();
    assert_eq!(texts, ["Made"], "a constant attribute shows its value");
    assert!(
        v.tiles
            .iter()
            .flat_map(|t| &t.groups)
            .all(|g| g.alpha.is_none())
    );

    let before = style_key(&d);
    d.open_block_edit(&SpaceId::Model, Some(r), None).unwrap();
    assert_ne!(style_key(&d), before, "every tile drawn again");
    let v = render(&d);
    let groups: Vec<_> = v.tiles.iter().flat_map(|t| &t.groups).collect();
    // The other line faded; the working copy as it is; the reference
    // hidden (its line would be a second unfaded one).
    let faded: usize = groups
        .iter()
        .filter(|g| g.alpha.is_some())
        .map(|g| g.lines.len())
        .sum();
    let plain: usize = groups
        .iter()
        .filter(|g| g.alpha.is_none())
        .map(|g| g.lines.len())
        .sum();
    assert_eq!((faded, plain), (1, 1));
}

#[test]
fn snaps_reach_into_references() {
    let mut d = Drafting::new();
    let layer = layer0(&d);
    let block = door(&mut d);
    let mut spec = InsertSpec::at(block, [100.0, 0.0]);
    spec.rotation = FRAC_PI_2;
    spec.rows = 3;
    spec.row_spacing = 50.0;
    let r = d
        .insert_block(&SpaceId::Model, Common::on(layer), &spec)
        .unwrap();
    let settings = SnapSettings {
        running: vec![SnapKind::Endpoint],
        tracking: false,
        polar: false,
        ..SnapSettings::default()
    };
    // The far end of the third row's copy: turned a quarter, the rows go
    // to -x.
    let ask = SnapAsk {
        cursor: [0.3, 10.2],
        aperture: 1.0,
        base: None,
        only: None,
        acquired: &[],
        ucs: Ucs::WORLD,
        settings: &settings,
    };
    let s = snap_in(&d.tables, &d.model, &ask);
    assert_eq!(s.snap, Some(SnapKind::Endpoint));
    assert!(near(s.point, [0.0, 10.0]), "{:?}", s.point);
    assert_eq!(s.entities, [r]);
    // Without the tables the reference offers only its insertion point.
    assert_ne!(snap(&d.model, &ask).snap, Some(SnapKind::Endpoint));
}

#[test]
fn the_command_line_defines_inserts_edits_and_explodes_a_block() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut cl = CommandLine::new(Registry::standard());
    let text = |t: &str| Input::Text {
        text: t.to_string(),
        cursor: None,
    };
    let point = |at: P2| Input::Point { at };
    line(&mut d, [0.0, 0.0], [10.0, 0.0]);

    // Attribute Definition: tag, prompt, default, start point, height.
    for input in ["att", "TAG", "Door number", "D1", "1,1", "2"] {
        let r = cl.input(&mut d, &model, text(input));
        assert!(r.message.is_none(), "{input}: {:?}", r.message);
    }
    assert_eq!(d.model.len(), 2);

    // Block by a window (W at the selection prompt, then Enter gives what
    // it found), its entities converted.
    for input in ["b", "Door", "0,0", "window", "-1,-1", "20,5", "", ""] {
        let r = cl.input(&mut d, &model, text(input));
        assert!(r.message.is_none(), "{input}: {:?}", r.message);
    }
    let block = d.tables.blocks.by_name("door").unwrap().handle;
    assert_eq!(d.model.len(), 1);

    // Insert with a value, then the value edited.
    for input in ["i", "Door", "100,0", "2", "0", "D7"] {
        let r = cl.input(&mut d, &model, text(input));
        assert!(r.message.is_none(), "{input}: {:?}", r.message);
    }
    let h = d.model.last().unwrap().handle;
    assert_eq!(insert_of(&d, h).attributes[0].text, "D7");
    cl.input(&mut d, &model, text("ate"));
    cl.input(&mut d, &model, point([105.0, 0.0]));
    cl.input(&mut d, &model, text("D8"));
    assert_eq!(insert_of(&d, h).attributes[0].text, "D8");

    // Edit Block through the reference, a line added, Close Block.
    cl.input(&mut d, &model, text("be"));
    cl.input(&mut d, &model, point([105.0, 0.0]));
    assert!(d.block_edit().is_some());
    for input in ["l", "100,0", "100,10", ""] {
        cl.input(&mut d, &model, text(input));
    }
    cl.input(&mut d, &model, text("bc"));
    cl.input(&mut d, &model, text(""));
    assert!(d.block_edit().is_none());
    let def = d.tables.blocks.get(block).unwrap();
    let ends = lines(&def.entities);
    assert!(near(ends[1].0, [0.0, 0.0]) && near(ends[1].1, [0.0, 5.0]));

    // Explode by a window, Enter giving what it found.
    for input in ["x", "window", "90,-5", "130,30", ""] {
        let r = cl.input(&mut d, &model, text(input));
        assert!(r.message.is_none(), "{input}: {:?}", r.message);
    }
    assert!(d.model.get(h).is_none());
    assert_eq!(lines(&d.model).len(), 2);
}

/// While a block is edited in place in a sheet's paper space, all that the
/// sheet's model space viewports show is drawn faded, as the rest of the
/// sheet is (mitcad#6121): with the sheet's plot styles shown too, but not
/// in another sheet's viewports, the model space's own view or a plot.
#[test]
fn a_sheets_viewports_fade_while_a_block_is_edited_in_place_on_the_sheet() {
    use crate::plot::{PlotPens, display_view, plot_view};
    use crate::render::{ViewTiles, render_view_holding};

    let mut d = Drafting::new();
    let block = door(&mut d);
    let layer = layer0(&d);
    // The model space: a line, and one drawn through a reference.
    line(&mut d, [0.0, 20.0], [10.0, 20.0]);
    let in_model = d
        .insert_block(
            &SpaceId::Model,
            Common::on(layer),
            &InsertSpec::at(block, [0.0, 0.0]),
        )
        .unwrap();
    let sheet = SpaceId::Paper("P1".to_string());
    for key in ["P1", "P2"] {
        d.papers.insert(key.to_string(), Store::new());
    }
    let on_sheet = d
        .insert_block(
            &sheet,
            Common::on(layer),
            &InsertSpec::at(block, [100.0, 100.0]),
        )
        .unwrap();

    let spec = ViewSpec {
        window: Rect::new([-50.0, -50.0], [50.0, 50.0]),
        pixel: 0.01,
        viewport_scale: Some(1.0),
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let none = |_: &Entity| false;
    // Each pen's opacity and how many lines it draws.
    let pens_of = |tiles: ViewTiles| -> Vec<(Option<u8>, usize)> {
        tiles
            .tiles
            .iter()
            .flat_map(|t| &t.groups)
            .map(|g| (g.alpha, g.lines.len()))
            .collect()
    };
    let shown = |d: &Drafting, sheet: Option<&str>| {
        let known = HashSet::new();
        pens_of(render_view_holding(d, &SpaceId::Model, &spec, &known, &[], &none, sheet).unwrap())
    };
    let pens = PlotPens::new(&d, None, true, 1.0);
    let with_styles = |d: &Drafting| {
        let known = HashSet::new();
        pens_of(
            display_view(
                d,
                &SpaceId::Model,
                &spec,
                &known,
                &[],
                &none,
                Some("P1"),
                &pens,
            )
            .unwrap(),
        )
    };
    let plotted =
        |d: &Drafting| pens_of(plot_view(d, &SpaceId::Model, &spec, &pens, &none).unwrap());
    let plain = vec![(None, 2)];
    let faded = vec![(Some(128), 2)];
    assert_eq!(shown(&d, Some("P1")), plain, "nothing is edited yet");

    let before = style_key(&d);
    d.open_block_edit(&sheet, Some(on_sheet), None).unwrap();
    assert_ne!(style_key(&d), before, "a view asks for its tiles again");
    assert_eq!(shown(&d, Some("P1")), faded);
    assert_eq!(with_styles(&d), faded);
    assert_eq!(shown(&d, Some("P2")), plain, "another sheet's viewport");
    assert_eq!(shown(&d, None), plain, "the model space's own view");
    assert_eq!(plotted(&d), plain, "a plot draws the drawing as it is");
    d.close_block_edit(false).unwrap();
    assert_eq!(shown(&d, Some("P1")), plain);

    // Edited in the model space: a viewport shows the working copy as it
    // is and the rest faded, as the model space's own view does.
    d.open_block_edit(&SpaceId::Model, Some(in_model), None)
        .unwrap();
    let mut both = shown(&d, Some("P1"));
    both.sort();
    assert_eq!(both, [(None, 1), (Some(128), 1)]);
}

/// A snap into a reference takes only what the reference shows
/// (mitcad#6468): not a block's line on a layer that is off, nor its line
/// on layer 0 where the reference's own layer is off; and not the hidden
/// reference a block is edited in place through.
#[test]
fn snaps_into_references_take_only_what_shows() {
    use crate::layers::LayerEdit;

    let mut d = Drafting::new();
    let walls = {
        let Drafting { tables, seed, .. } = &mut d;
        std::sync::Arc::make_mut(tables)
            .add_layer(seed, "Walls")
            .unwrap()
    };
    let plain = line(&mut d, [0.0, 0.0], [10.0, 0.0]);
    let on_walls = d
        .add(
            &SpaceId::Model,
            Common::on(walls),
            EntityKind::Line(Line {
                start: [0.0, 5.0],
                end: [10.0, 5.0],
            }),
        )
        .unwrap();
    let block = d
        .define_block(
            &SpaceId::Model,
            "Pair",
            [0.0, 0.0],
            &[plain, on_walls],
            Originals::Delete,
        )
        .unwrap()
        .0;
    let layer = layer0(&d);
    let first = d
        .insert_block(
            &SpaceId::Model,
            Common::on(layer),
            &InsertSpec::at(block, [100.0, 0.0]),
        )
        .unwrap();
    let second = d
        .insert_block(
            &SpaceId::Model,
            Common::on(walls),
            &InsertSpec::at(block, [200.0, 0.0]),
        )
        .unwrap();
    let settings = SnapSettings {
        running: vec![SnapKind::Endpoint],
        tracking: false,
        polar: false,
        ..SnapSettings::default()
    };
    let found = |d: &Drafting, cursor: P2| {
        let ask = SnapAsk {
            cursor,
            aperture: 1.0,
            base: None,
            only: None,
            acquired: &[],
            ucs: Ucs::WORLD,
            settings: &settings,
        };
        snap_in(&d.tables, &d.model, &ask).entities
    };
    assert_eq!(found(&d, [110.0, 5.2]), [first]);
    assert_eq!(found(&d, [210.0, 0.2]), [second]);
    let off = LayerEdit {
        on: Some(false),
        ..LayerEdit::default()
    };
    std::sync::Arc::make_mut(&mut d.tables)
        .edit_layer(walls, &off)
        .unwrap();
    assert_eq!(found(&d, [110.0, 0.2]), [first], "its line on layer 0");
    assert!(
        found(&d, [110.0, 5.2]).is_empty(),
        "its line on the layer off"
    );
    assert!(found(&d, [210.0, 0.2]).is_empty(), "a reference on it");
    d.open_block_edit(&SpaceId::Model, Some(first), None)
        .unwrap();
    let edited = found(&d, [110.0, 0.2]);
    assert_eq!(edited.len(), 1);
    assert_ne!(edited, [first], "the working line, not the reference");
}
