// SPDX-License-Identifier: MIT
//! Tests of the drafting clipboard (mitcad#4750): copy and paste within a
//! drawing and into another, the table entries merged by name, the
//! handles remapped, nested blocks, anonymous blocks, the units' ratio and
//! what is not copied.

use super::*;
use crate::entity::{
    Boundary, Circle, Common, DimKind, Dimension, Hatch, HatchLoop, Insert, Line, Polyline, Vertex,
};
use crate::kinds::Region;
use crate::units::{DrawingUnits, Units};

fn layer(d: &mut Drafting, name: &str) -> Handle {
    let mut seed = d.seed;
    let h = d.tables_mut().add_layer(&mut seed, name).unwrap();
    d.seed = seed;
    h
}

fn add(d: &mut Drafting, layer: Handle, kind: EntityKind) -> Handle {
    d.add(&SpaceId::Model, Common::on(layer), kind).unwrap()
}

fn line(a: P2, b: P2) -> EntityKind {
    EntityKind::Line(Line { start: a, end: b })
}

fn circle(center: P2, radius: f64) -> EntityKind {
    EntityKind::Circle(Circle { center, radius })
}

fn entity(d: &Drafting, h: Handle) -> Entity {
    Entity::clone(d.model.get(h).expect("the entity"))
}

fn insert(block: Handle, at: P2) -> EntityKind {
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
    })
}

/// A block of this name holding a circle on `on`, and a block reference
/// of it.
fn block(d: &mut Drafting, name: &str, on: Handle, radius: f64) -> Handle {
    let handle = d.next_handle();
    let mut def = BlockDef::new(handle, name, [0.0, 0.0]);
    let inner = d.next_handle();
    def.entities.push(Entity::new(
        inner,
        Common::on(on),
        circle([0.0, 0.0], radius),
    ));
    d.tables_mut().blocks.insert(def);
    handle
}

fn assert_unique_handles(d: &Drafting) {
    let handles = d.handles();
    let unique: BTreeSet<Handle> = handles.iter().copied().collect();
    assert_eq!(unique.len(), handles.len(), "a handle is used twice");
}

#[test]
fn a_copy_pastes_within_its_drawing_moved_by_its_base_point_with_new_handles() {
    let mut d = Drafting::new();
    let walls = layer(&mut d, "Walls");
    let a = add(&mut d, walls, line([0.0, 0.0], [10.0, 0.0]));
    let b = add(&mut d, walls, line([10.0, 0.0], [10.0, 5.0]));
    let layers_before = d.tables.layers.len();

    let clip = copy(&d, &SpaceId::Model, &[b, a], [10.0, 0.0]).unwrap();
    assert_eq!(clip.entities.len(), 2);
    // In draw order, whatever the selection's order.
    assert_eq!(clip.entities[0].handle, a);
    assert_eq!(clip.layers.len(), 1);
    assert_eq!(clip.mm_per_unit, Some(1.0));

    let pasted = paste(&mut d, &SpaceId::Model, &clip, [100.0, 50.0]).unwrap();
    assert_eq!(pasted.len(), 2);
    assert!(!pasted.contains(&a) && !pasted.contains(&b));
    assert_eq!(d.model.len(), 4);
    // The base point is at the insertion point.
    let EntityKind::Line(l) = entity(&d, pasted[0]).kind else {
        panic!("a line")
    };
    assert_eq!((l.start, l.end), ([90.0, 50.0], [100.0, 50.0]));
    // The drawing's own layer, not a second one.
    assert_eq!(entity(&d, pasted[1]).common.layer, walls);
    assert_eq!(d.tables.layers.len(), layers_before);
    assert_unique_handles(&d);
}

#[test]
fn a_paste_into_another_drawing_brings_the_layers_blocks_and_references_it_needs() {
    let mut src = Drafting::new();
    let walls = layer(&mut src, "Walls");
    let hidden = layer(&mut src, "Hidden");
    let dashed = src.tables.linetype_named("DASHED").unwrap();
    src.tables_mut().layers.get_mut(hidden).unwrap().linetype = dashed;
    // A block holding a reference of another block (nested).
    let washer = block(&mut src, "Washer", hidden, 3.0);
    let bolt = block(&mut src, "Bolt", hidden, 2.0);
    let nested = src.next_handle();
    src.tables_mut()
        .blocks
        .get_mut(bolt)
        .unwrap()
        .entities
        .push(Entity::new(
            nested,
            Common::on(hidden),
            insert(washer, [0.0, 0.0]),
        ));
    let reference = add(&mut src, walls, insert(bolt, [20.0, 20.0]));
    // An associative hatch inside a circle, both copied.
    let around = add(&mut src, walls, circle([50.0, 50.0], 5.0));
    let hatch = add(
        &mut src,
        walls,
        EntityKind::Hatch(Hatch {
            pattern: "SOLID".to_string(),
            solid: true,
            associative: true,
            style: 0,
            pattern_type: 1,
            angle: 0.0,
            scale: 1.0,
            double: false,
            loops: vec![HatchLoop {
                flags: 1,
                boundary: Boundary::Polyline {
                    vertices: vec![
                        Vertex::at([45.0, 45.0]),
                        Vertex::at([55.0, 45.0]),
                        Vertex::at([55.0, 55.0]),
                    ],
                    closed: true,
                },
                sources: vec![around],
            }],
            pattern_lines: Vec::new(),
            seeds: Vec::new(),
            gradient: None,
        }),
    );
    let clip = copy(
        &src,
        &SpaceId::Model,
        &[reference, around, hatch],
        [0.0, 0.0],
    )
    .unwrap();
    assert_eq!(clip.blocks.len(), 2, "the block and the block it holds");

    // Another drawing whose handles overlap the source's.
    let mut target = Drafting::new();
    let pasted = paste(&mut target, &SpaceId::Model, &clip, [0.0, 0.0]).unwrap();
    assert_eq!(pasted.len(), 3);
    assert_unique_handles(&target);

    let t = &target.tables;
    let walls2 = t.layer_named("Walls").expect("the layer copied");
    let hidden2 = t.layer_named("Hidden").expect("the block's layer copied");
    assert_eq!(
        t.layers.get(hidden2).unwrap().linetype,
        t.linetype_named("DASHED").unwrap()
    );
    let bolt2 = t.blocks.by_name("Bolt").expect("the block copied");
    let washer2 = t.blocks.by_name("Washer").expect("the nested block copied");
    // The block's entities on the target's layer, the nested reference
    // naming the target's block.
    let inner: Vec<&Entity> = bolt2.entities.iter().map(|e| e.as_ref()).collect();
    assert_eq!(inner.len(), 2);
    assert!(inner.iter().all(|e| e.common.layer == hidden2));
    assert!(
        inner
            .iter()
            .any(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block == washer2.handle))
    );

    let reference2 = entity(&target, pasted[0]);
    assert_eq!(reference2.common.layer, walls2);
    let EntityKind::Insert(i) = &reference2.kind else {
        panic!("a block reference")
    };
    assert_eq!(i.block, bolt2.handle);
    assert!(i.extent.is_some(), "its extent worked out in the target");
    // The hatch follows the pasted circle.
    let EntityKind::Hatch(h) = entity(&target, pasted[2]).kind else {
        panic!("a hatch")
    };
    assert_eq!(h.loops[0].sources, vec![pasted[1]]);
    assert!(h.associative);
}

#[test]
fn the_targets_entries_win_by_name_and_references_left_behind_are_dropped() {
    let mut src = Drafting::new();
    let walls = layer(&mut src, "Walls");
    let bolt = block(&mut src, "Bolt", walls, 2.0);
    let reference = add(&mut src, walls, insert(bolt, [0.0, 0.0]));
    let around = add(&mut src, walls, circle([50.0, 50.0], 5.0));
    let hatch = add(
        &mut src,
        walls,
        EntityKind::Hatch(Hatch {
            pattern: "SOLID".to_string(),
            solid: true,
            associative: true,
            style: 0,
            pattern_type: 1,
            angle: 0.0,
            scale: 1.0,
            double: false,
            loops: vec![HatchLoop {
                flags: 1,
                boundary: Boundary::Polyline {
                    vertices: vec![
                        Vertex::at([45.0, 45.0]),
                        Vertex::at([55.0, 45.0]),
                        Vertex::at([55.0, 55.0]),
                    ],
                    closed: true,
                },
                sources: vec![around],
            }],
            pattern_lines: Vec::new(),
            seeds: Vec::new(),
            gradient: None,
        }),
    );
    // The hatch without its circle.
    let clip = copy(&src, &SpaceId::Model, &[reference, hatch], [0.0, 0.0]).unwrap();

    let mut target = Drafting::new();
    let walls_there = layer(&mut target, "WALLS");
    let own_bolt = block(&mut target, "bolt", walls_there, 7.0);
    let blocks_before = target.tables.blocks.len();
    let pasted = paste(&mut target, &SpaceId::Model, &clip, [0.0, 0.0]).unwrap();
    assert_eq!(target.tables.blocks.len(), blocks_before);
    let r = entity(&target, pasted[0]);
    assert_eq!(r.common.layer, walls_there);
    let EntityKind::Insert(i) = &r.kind else {
        panic!("a block reference")
    };
    assert_eq!(i.block, own_bolt, "the target's own block");
    let EntityKind::Hatch(h) = entity(&target, pasted[1]).kind else {
        panic!("a hatch")
    };
    assert!(h.loops[0].sources.is_empty());
    assert!(!h.associative);
}

#[test]
fn a_paste_scales_by_the_units_ratio_unless_one_is_unitless() {
    let mut inches = Drafting::new_in(DrawingUnits::of(Units::Inches), Handle(1));
    let l0 = inches.tables.current_layer;
    let a = add(&mut inches, l0, line([1.0, 1.0], [2.0, 1.0]));
    let c = add(&mut inches, l0, circle([1.0, 1.0], 0.5));
    let clip = copy(&inches, &SpaceId::Model, &[a, c], [1.0, 1.0]).unwrap();
    assert_eq!(clip.mm_per_unit, Some(25.4));

    let mut mm = Drafting::new();
    let pasted = paste(&mut mm, &SpaceId::Model, &clip, [100.0, 0.0]).unwrap();
    let EntityKind::Line(l) = entity(&mm, pasted[0]).kind else {
        panic!("a line")
    };
    assert!((l.start[0] - 100.0).abs() < 1e-9 && l.start[1].abs() < 1e-9);
    assert!((l.end[0] - 125.4).abs() < 1e-9);
    let EntityKind::Circle(k) = entity(&mm, pasted[1]).kind else {
        panic!("a circle")
    };
    assert!((k.radius - 12.7).abs() < 1e-9);

    // Into a unitless drawing: as it is.
    let mut plain = Drafting::new_in(DrawingUnits::of(Units::Unitless), Handle(1));
    let pasted = paste(&mut plain, &SpaceId::Model, &clip, [0.0, 0.0]).unwrap();
    let EntityKind::Line(l) = entity(&plain, pasted[0]).kind else {
        panic!("a line")
    };
    assert_eq!((l.start, l.end), ([0.0, 0.0], [1.0, 0.0]));
}

/// A paste's move and scale are Move's and Scale's transform (mitcad#4741):
/// an arc's angles, a text's height and a polyline's widths as the
/// clipboard's own placing gave them.
#[test]
fn a_paste_places_every_kind_as_move_and_scale_do() {
    let mut inches = Drafting::new_in(DrawingUnits::of(Units::Inches), Handle(1));
    let l0 = inches.tables.current_layer;
    let arc = add(
        &mut inches,
        l0,
        EntityKind::Arc(crate::entity::Arc {
            center: [2.0, 1.0],
            radius: 1.0,
            start_angle: 0.0,
            end_angle: 1.0,
        }),
    );
    let style = inches.tables.current_text_style;
    let text = add(
        &mut inches,
        l0,
        EntityKind::Text(crate::entity::Text {
            at: [1.0, 2.0],
            align_at: None,
            height: 0.25,
            text: "A".to_string(),
            rotation: 0.5,
            width_factor: 1.0,
            oblique: 0.0,
            style,
            halign: 0,
            valign: 0,
            flags: 0,
        }),
    );
    let wide = add(
        &mut inches,
        l0,
        EntityKind::Polyline(Polyline {
            vertices: vec![Vertex::at([1.0, 1.0]), Vertex::at([3.0, 1.0])],
            closed: false,
            width: 0.1,
            linetype_gen: false,
            curve: None,
        }),
    );
    let clip = copy(&inches, &SpaceId::Model, &[arc, text, wide], [1.0, 1.0]).unwrap();
    let mut mm = Drafting::new();
    let pasted = paste(&mut mm, &SpaceId::Model, &clip, [0.0, 0.0]).unwrap();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let EntityKind::Arc(a) = entity(&mm, pasted[0]).kind else {
        panic!("an arc")
    };
    assert!(near(a.center[0], 25.4) && near(a.center[1], 0.0));
    assert!(near(a.radius, 25.4));
    assert!(near(a.start_angle, 0.0) && near(a.end_angle, 1.0));
    let EntityKind::Text(t) = entity(&mm, pasted[1]).kind else {
        panic!("a text")
    };
    assert!(near(t.at[0], 0.0) && near(t.at[1], 25.4));
    assert!(near(t.height, 6.35) && near(t.rotation, 0.5));
    let EntityKind::Polyline(p) = entity(&mm, pasted[2]).kind else {
        panic!("a polyline")
    };
    assert!(near(p.vertices[1].at[0], 50.8) && near(p.width, 2.54));
}

#[test]
fn a_dimensions_anonymous_block_is_copied_under_a_free_name_and_placed() {
    let mut d = Drafting::new();
    let l0 = d.tables.current_layer;
    let anon = d.next_handle();
    let mut def = BlockDef::new(anon, "*D1", [0.0, 0.0]);
    def.anonymous = true;
    let inner = d.next_handle();
    def.entities.push(Entity::new(
        inner,
        Common::on(l0),
        line([0.0, 10.0], [10.0, 10.0]),
    ));
    d.tables_mut().blocks.insert(def);
    let style = d.tables.current_dim_style;
    let dim = add(
        &mut d,
        l0,
        EntityKind::Dimension(Box::new(Dimension {
            kind: DimKind::Linear,
            definition: [0.0, 10.0],
            text_at: [5.0, 10.0],
            p13: Some([0.0, 0.0]),
            p14: Some([10.0, 0.0]),
            p15: None,
            p16: None,
            rotation: 0.0,
            oblique: 0.0,
            text_rotation: 0.0,
            text: String::new(),
            style,
            block: Some(anon),
            measurement: Some(10.0),
            leader_length: 0.0,
            ordinate_x: false,
            text_moved: false,
            extra: Vec::new(),
            links: Vec::new(),
        })),
    );
    let clip = copy(&d, &SpaceId::Model, &[dim], [0.0, 0.0]).unwrap();
    let pasted = paste(&mut d, &SpaceId::Model, &clip, [100.0, 0.0]).unwrap();
    let EntityKind::Dimension(dim2) = entity(&d, pasted[0]).kind else {
        panic!("a dimension")
    };
    assert_eq!(dim2.style, style);
    assert_eq!(dim2.p14, Some([110.0, 0.0]));
    let copy_block = d.tables.blocks.get(dim2.block.unwrap()).unwrap();
    assert_eq!(copy_block.name, "*D2");
    assert!(copy_block.anonymous);
    let EntityKind::Line(l) = &copy_block.entities.iter().next().unwrap().kind else {
        panic!("a line")
    };
    assert_eq!(l.start, [100.0, 10.0], "drawn where the dimension is");
    assert_unique_handles(&d);
}

#[test]
fn regions_are_left_out_and_a_clip_reads_back_from_its_json() {
    let mut d = Drafting::new();
    let l0 = d.tables.current_layer;
    let region = add(&mut d, l0, EntityKind::Region(Region::of_loops(Vec::new())));
    assert!(copy(&d, &SpaceId::Model, &[region], [0.0, 0.0]).is_err());
    assert!(copy(&d, &SpaceId::Model, &[], [0.0, 0.0]).is_err());
    let pl = add(
        &mut d,
        l0,
        EntityKind::Polyline(Polyline {
            vertices: vec![Vertex::at([0.0, 0.0]), Vertex::at([5.0, 0.0])],
            closed: false,
            width: 0.5,
            linetype_gen: false,
            curve: None,
        }),
    );
    let clip = copy(&d, &SpaceId::Model, &[region, pl], [0.0, 0.0]).unwrap();
    assert_eq!(clip.left_out, 1);
    assert_eq!(clip.entities.len(), 1);

    let json = serde_json::to_value(&clip).unwrap();
    assert_eq!(Clip::from_json(json.clone()).unwrap(), clip);
    let mut newer = json.clone();
    newer["version"] = serde_json::json!(CLIP_VERSION + 1);
    assert!(Clip::from_json(newer).unwrap_err().contains("newer"));
    // A sketch's clip holds entities too (mitcad#4754): taken as it is.
    let mut sketch = json;
    sketch["source"] = serde_json::json!("sketch");
    assert_eq!(Clip::from_json(sketch).unwrap().source, ClipSource::Sketch);
    assert!(Clip::from_json(serde_json::json!({"text": 1})).is_err());

    // Into a sheet's paper space, which a new drawing does not have.
    let paper = SpaceId::Paper("S1".to_string());
    assert!(paste(&mut d, &paper, &clip, [0.0, 0.0]).is_err());
    d.papers.insert("S1".to_string(), Store::new());
    let pasted = paste(&mut d, &paper, &clip, [1.0, 1.0]).unwrap();
    assert_eq!(d.papers["S1"].len(), 1);
    assert_eq!(pasted.len(), 1);
}
