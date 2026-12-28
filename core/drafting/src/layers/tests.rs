// SPDX-License-Identifier: MIT
//! Tests of layers and the properties they drive (mitcad#4743): by-layer
//! and by-block resolution, the layer table's edits and their refusals,
//! isolate, unisolate and layer previous, a selection's common properties
//! and Match Properties.

use super::*;
use crate::entity::{EntityKind, Line};
use crate::tables::Linetype;

fn tables() -> (Tables, HandleSeed) {
    let mut seed = HandleSeed::starting_at(Handle(0x10));
    let tables = Tables::new(&mut seed);
    (tables, seed)
}

fn layer(tables: &Tables, name: &str) -> Handle {
    tables.layer_named(name).expect("the layer")
}

fn line(handle: u64, common: Common) -> Entity {
    Entity::new(
        Handle(handle),
        common,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        }),
    )
}

fn edit() -> LayerEdit {
    LayerEdit::default()
}

#[test]
fn an_entity_by_layer_takes_its_layers_properties() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let dashed = t.linetype_named("DASHED").unwrap();
    t.edit_layer(
        walls,
        &LayerEdit {
            color: Some(Color::Index(1)),
            linetype: Some(dashed),
            lineweight: Some(Lineweight::Hundredths(50)),
            alpha: Some(Some(128)),
            ..edit()
        },
    )
    .unwrap();
    let r = resolve(&Common::on(walls), &t, None);
    assert_eq!(r.layer, walls);
    assert_eq!(r.color, Color::Index(1));
    assert_eq!(r.rgb(), [255, 0, 0]);
    assert_eq!(r.linetype, dashed);
    assert_eq!(r.lineweight, Lineweight::Hundredths(50));
    assert_eq!(r.alpha, Some(128));
    assert!(r.shown() && r.plot && !r.locked);
}

#[test]
fn an_entity_s_own_properties_win_over_its_layer_s() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let center = t.linetype_named("CENTER").unwrap();
    let mut common = Common::on(walls);
    common.color = Color::Rgb([1, 2, 3]);
    common.linetype = LinetypeRef::Handle(center);
    common.lineweight = Lineweight::Hundredths(25);
    common.transparency = Transparency::Alpha(10);
    let r = resolve(&common, &t, None);
    assert_eq!(r.color, Color::Rgb([1, 2, 3]));
    assert_eq!(color_hex(r.color), "#010203");
    assert_eq!(r.linetype, center);
    assert_eq!(r.lineweight, Lineweight::Hundredths(25));
    assert_eq!(r.alpha, Some(10));
}

#[test]
fn the_continuous_line_resolves_to_none() {
    let (t, _) = tables();
    let zero = layer(&t, "0");
    assert_eq!(resolve(&Common::on(zero), &t, None).linetype, Handle::NONE);
    let mut common = Common::on(zero);
    common.linetype = LinetypeRef::Handle(continuous(&t));
    assert_eq!(resolve(&common, &t, None).linetype, Handle::NONE);
}

#[test]
fn by_block_alone_is_white_continuous_and_the_default_weight() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    t.edit_layer(
        walls,
        &LayerEdit {
            color: Some(Color::Index(3)),
            ..edit()
        },
    )
    .unwrap();
    let mut common = Common::on(walls);
    common.color = Color::ByBlock;
    common.linetype = LinetypeRef::ByBlock;
    common.lineweight = Lineweight::ByBlock;
    common.transparency = Transparency::ByBlock;
    let r = resolve(&common, &t, None);
    assert_eq!(r.color, Color::Index(WHITE));
    assert_eq!(r.linetype, Handle::NONE);
    assert_eq!(r.lineweight, Lineweight::Default);
    assert_eq!(r.alpha, None);
}

#[test]
fn by_block_takes_the_block_reference_s_properties() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let doors = t.add_layer(&mut seed, "Doors").unwrap();
    let dashed = t.linetype_named("DASHED").unwrap();
    // The reference: on Doors, its own color, its own line type.
    let mut reference = Common::on(doors);
    reference.color = Color::Index(5);
    reference.linetype = LinetypeRef::Handle(dashed);
    reference.lineweight = Lineweight::Hundredths(70);
    let block = resolve(&reference, &t, None);
    // An entity of the block on Walls, every property by block.
    let mut inner = Common::on(walls);
    inner.color = Color::ByBlock;
    inner.linetype = LinetypeRef::ByBlock;
    inner.lineweight = Lineweight::ByBlock;
    let r = resolve(&inner, &t, Some(&block));
    assert_eq!(r.layer, walls, "on a layer of its own it stays there");
    assert_eq!(r.color, Color::Index(5));
    assert_eq!(r.linetype, dashed);
    assert_eq!(r.lineweight, Lineweight::Hundredths(70));
}

#[test]
fn a_block_s_layer_0_entity_takes_the_reference_s_layer() {
    let (mut t, mut seed) = tables();
    let doors = t.add_layer(&mut seed, "Doors").unwrap();
    t.edit_layer(
        doors,
        &LayerEdit {
            color: Some(Color::Index(2)),
            ..edit()
        },
    )
    .unwrap();
    let block = resolve(&Common::on(doors), &t, None);
    let zero = layer(&t, "0");
    let r = resolve(&Common::on(zero), &t, Some(&block));
    assert_eq!(r.layer, doors);
    assert_eq!(r.color, Color::Index(2), "by layer: the reference's layer");
}

#[test]
fn a_frozen_reference_hides_its_block_s_entities() {
    let (mut t, mut seed) = tables();
    let doors = t.add_layer(&mut seed, "Doors").unwrap();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    t.edit_layer(
        doors,
        &LayerEdit {
            frozen: Some(true),
            ..edit()
        },
    )
    .unwrap();
    let block = resolve(&Common::on(doors), &t, None);
    assert!(block.frozen && !block.shown());
    let r = resolve(&Common::on(walls), &t, Some(&block));
    assert!(r.frozen && !r.shown());
}

#[test]
fn off_frozen_locked_and_plot_come_from_the_layer() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    t.edit_layer(
        walls,
        &LayerEdit {
            on: Some(false),
            locked: Some(true),
            plot: Some(false),
            ..edit()
        },
    )
    .unwrap();
    let r = resolve(&Common::on(walls), &t, None);
    assert!(r.off && r.locked && !r.plot && !r.frozen);
    assert!(!r.shown());
    t.edit_layer(
        walls,
        &LayerEdit {
            on: Some(true),
            ..edit()
        },
    )
    .unwrap();
    let r = resolve(&Common::on(walls), &t, None);
    assert!(r.shown(), "a locked layer is drawn");
    assert!(!r.shown_in(&[walls]), "unless the viewport freezes it");
    assert!(r.shown_in(&[layer(&t, "0")]));
}

#[test]
fn a_linetype_entry_named_bylayer_counts_as_by_layer() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let dashed = t.linetype_named("DASHED").unwrap();
    t.edit_layer(
        walls,
        &LayerEdit {
            linetype: Some(dashed),
            ..edit()
        },
    )
    .unwrap();
    let by_layer = seed.next_handle();
    t.linetypes.insert(Linetype {
        handle: by_layer,
        name: "ByLayer".to_string(),
        description: String::new(),
        pattern: Vec::new(),
        elements: Vec::new(),
        attached: Attached::default(),
    });
    let mut common = Common::on(walls);
    common.linetype = LinetypeRef::Handle(by_layer);
    assert_eq!(resolve(&common, &t, None).linetype, dashed);
}

#[test]
fn a_new_layer_is_white_continuous_and_plotted() {
    let (mut t, mut seed) = tables();
    let h = t.add_layer(&mut seed, "Walls").unwrap();
    let l = t.layers.get(h).unwrap();
    assert_eq!(l.color, Color::Index(WHITE));
    assert_eq!(l.linetype, continuous(&t));
    assert_eq!(l.lineweight, Lineweight::Default);
    assert!(l.plot && !l.off && !l.frozen && !l.locked);
    assert_eq!(t.layer_named("walls"), Some(h), "found without case");
    assert_eq!(t.layer_named(&h.hex()), Some(h), "or by its handle");
}

#[test]
fn a_layer_s_name_is_checked() {
    let (mut t, mut seed) = tables();
    assert!(t.add_layer(&mut seed, "").is_err());
    assert!(t.add_layer(&mut seed, " Walls").is_err());
    assert!(t.add_layer(&mut seed, "A/B").is_err());
    assert!(t.add_layer(&mut seed, "A*").is_err());
    assert!(t.add_layer(&mut seed, &"x".repeat(256)).is_err());
    t.add_layer(&mut seed, "Walls").unwrap();
    let twice = t.add_layer(&mut seed, "WALLS").unwrap_err();
    assert!(twice.contains("Walls"), "{twice}");
    assert_eq!(free_layer_name(&t), "Layer1");
    t.add_layer(&mut seed, "Layer1").unwrap();
    assert_eq!(free_layer_name(&t), "Layer2");
}

#[test]
fn a_layer_is_renamed_but_layer_0_keeps_its_name() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    t.add_layer(&mut seed, "Doors").unwrap();
    let rename = |name: &str| LayerEdit {
        name: Some(name.to_string()),
        ..edit()
    };
    t.edit_layer(walls, &rename("Outer walls")).unwrap();
    assert_eq!(t.layers.get(walls).unwrap().name, "Outer walls");
    assert!(t.edit_layer(walls, &rename("doors")).is_err());
    t.edit_layer(walls, &rename("OUTER WALLS")).unwrap();
    assert_eq!(t.layers.get(walls).unwrap().name, "OUTER WALLS");
    let zero = layer(&t, "0");
    assert!(t.edit_layer(zero, &rename("Base")).is_err());
    t.edit_layer(zero, &rename("0")).unwrap();
    assert_eq!(t.layer_history_len(), 0, "a rename is no state change");
}

#[test]
fn the_current_layer_is_not_frozen_and_a_frozen_one_not_made_current() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let zero = layer(&t, "0");
    assert_eq!(t.current_layer, zero);
    let freeze = LayerEdit {
        frozen: Some(true),
        ..edit()
    };
    assert!(t.edit_layer(zero, &freeze).is_err());
    t.edit_layer(walls, &freeze).unwrap();
    assert!(t.set_current_layer(walls).is_err());
    assert_eq!(t.current_layer, zero);
    // Thawed and made current in one edit.
    t.edit_layer(
        walls,
        &LayerEdit {
            frozen: Some(false),
            current: true,
            ..edit()
        },
    )
    .unwrap();
    assert_eq!(t.current_layer, walls);
}

#[test]
fn a_refused_edit_changes_nothing() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let before = t.clone();
    let bad = [
        LayerEdit {
            color: Some(Color::ByLayer),
            on: Some(false),
            ..edit()
        },
        LayerEdit {
            color: Some(Color::Index(0)),
            ..edit()
        },
        LayerEdit {
            lineweight: Some(Lineweight::ByBlock),
            ..edit()
        },
        LayerEdit {
            linetype: Some(Handle(0xdead)),
            ..edit()
        },
    ];
    for e in &bad {
        assert!(t.edit_layer(walls, e).is_err(), "{e:?}");
    }
    assert!(t.edit_layer(Handle(0xdead), &edit()).is_err());
    assert_eq!(t, before);
}

#[test]
fn isolate_turns_the_other_layers_off_and_unisolate_gives_them_back() {
    let (mut t, mut seed) = tables();
    let zero = layer(&t, "0");
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let doors = t.add_layer(&mut seed, "Doors").unwrap();
    let grid = t.add_layer(&mut seed, "Grid").unwrap();
    t.edit_layer(
        grid,
        &LayerEdit {
            on: Some(false),
            ..edit()
        },
    )
    .unwrap();
    t.edit_layer(
        doors,
        &LayerEdit {
            frozen: Some(true),
            ..edit()
        },
    )
    .unwrap();
    assert!(!t.is_isolated());
    assert!(t.unisolate_layers().is_err());
    t.isolate_layers(&[walls, doors]).unwrap();
    assert!(t.is_isolated());
    let state = |t: &Tables, h: Handle| {
        let l = t.layers.get(h).unwrap();
        (l.off, l.frozen)
    };
    assert_eq!(state(&t, walls), (false, false));
    assert_eq!(state(&t, doors), (false, false), "isolated: thawed");
    assert_eq!(state(&t, zero), (true, false));
    assert_eq!(state(&t, grid), (true, false));
    assert_eq!(t.current_layer, walls, "the current layer one of them");
    // A second isolation keeps the first one's states to give back.
    t.isolate_layers(&[walls]).unwrap();
    assert_eq!(state(&t, doors), (true, false));
    t.unisolate_layers().unwrap();
    assert!(!t.is_isolated());
    assert_eq!(state(&t, walls), (false, false));
    assert_eq!(state(&t, doors), (false, true));
    assert_eq!(state(&t, zero), (false, false));
    assert_eq!(state(&t, grid), (true, false));
    assert_eq!(t.current_layer, zero);
    assert!(t.isolate_layers(&[]).is_err());
    assert!(t.isolate_layers(&[Handle(0xdead)]).is_err());
}

#[test]
fn layer_previous_gives_back_the_states_before_each_change() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    assert!(t.layer_previous().is_err());
    t.edit_layer(
        walls,
        &LayerEdit {
            color: Some(Color::Index(1)),
            ..edit()
        },
    )
    .unwrap();
    t.edit_layer(
        walls,
        &LayerEdit {
            on: Some(false),
            name: Some("Outer".to_string()),
            ..edit()
        },
    )
    .unwrap();
    assert_eq!(t.layer_history_len(), 2);
    t.layer_previous().unwrap();
    let l = t.layers.get(walls).unwrap();
    assert!(!l.off);
    assert_eq!(l.color, Color::Index(1));
    assert_eq!(l.name, "Outer", "the name stays");
    t.layer_previous().unwrap();
    assert_eq!(t.layers.get(walls).unwrap().color, Color::Index(WHITE));
    assert!(t.layer_previous().is_err());
}

#[test]
fn layer_previous_keeps_at_most_its_history() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    for i in 0..(LAYER_HISTORY + 5) {
        let color = Color::Index(1 + (i % 200) as u8);
        t.edit_layer(
            walls,
            &LayerEdit {
                color: Some(color),
                ..edit()
            },
        )
        .unwrap();
    }
    assert_eq!(t.layer_history_len(), LAYER_HISTORY);
}

#[test]
fn isolation_is_saved_and_the_history_is_not() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    t.isolate_layers(&[walls]).unwrap();
    let json = serde_json::to_value(&t).unwrap();
    assert!(json.get("isolation").is_some());
    assert!(json.get("layer_history").is_none());
    let back: Tables = serde_json::from_value(json).unwrap();
    assert!(back.is_isolated());
    assert_eq!(back.layer_history_len(), 0);
    // Tables saved before mitcad#4743 have neither.
    let (old, _) = tables();
    let mut json = serde_json::to_value(&old).unwrap();
    json.as_object_mut().unwrap().remove("isolation");
    let back: Tables = serde_json::from_value(json).unwrap();
    assert!(!back.is_isolated());
}

#[test]
fn a_selection_s_common_properties_vary_where_they_differ() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let a = line(1, Common::on(walls));
    let mut common = Common::on(walls);
    common.color = Color::Index(1);
    let b = line(2, common);
    let props = common_properties([&a, &b]).unwrap();
    assert_eq!(props.layer, Some(walls));
    assert_eq!(props.color, None, "varies");
    assert_eq!(props.linetype, Some(LinetypeRef::ByLayer));
    assert_eq!(props.linetype_scale, Some(1.0));
    assert!(common_properties(std::iter::empty::<&Entity>()).is_none());
    assert_eq!(layers_of([&a, &b]), vec![walls]);
}

#[test]
fn a_property_change_is_checked_and_applied() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let dashed = t.linetype_named("DASHED").unwrap();
    let change = PropertyChange {
        layer: Some(walls),
        linetype: Some(LinetypeRef::Handle(dashed)),
        linetype_scale: Some(2.0),
        ..PropertyChange::default()
    };
    change.check(&t).unwrap();
    let mut common = Common::on(layer(&t, "0"));
    change.apply(&mut common);
    assert_eq!(common.layer, walls);
    assert_eq!(common.linetype, LinetypeRef::Handle(dashed));
    assert_eq!(common.linetype_scale, 2.0);
    assert_eq!(common.color, Color::ByLayer, "what it does not set stays");
    assert!(PropertyChange::default().is_empty());
    let bad = [
        PropertyChange {
            layer: Some(Handle(0xdead)),
            ..PropertyChange::default()
        },
        PropertyChange {
            linetype: Some(LinetypeRef::Handle(Handle(0xdead))),
            ..PropertyChange::default()
        },
        PropertyChange {
            linetype_scale: Some(0.0),
            ..PropertyChange::default()
        },
        PropertyChange {
            color: Some(Color::Index(0)),
            ..PropertyChange::default()
        },
    ];
    for c in &bad {
        assert!(c.check(&t).is_err(), "{c:?}");
    }
}

#[test]
fn match_properties_copies_what_it_is_told() {
    let (mut t, mut seed) = tables();
    let walls = t.add_layer(&mut seed, "Walls").unwrap();
    let mut source = Common::on(walls);
    source.color = Color::Index(4);
    source.linetype_scale = 3.0;
    let mut target = Common::on(layer(&t, "0"));
    match_properties(&source, &mut target, &[MatchProperty::Color]);
    assert_eq!(target.color, Color::Index(4));
    assert_ne!(target.layer, walls);
    match_properties(&source, &mut target, &MatchProperty::ALL);
    assert_eq!(target.layer, walls);
    assert_eq!(target.linetype_scale, 3.0);
}

#[test]
fn properties_are_named_as_the_ui_shows_them() {
    let (t, _) = tables();
    assert_eq!(color_name(Color::ByLayer), "ByLayer");
    assert_eq!(color_name(Color::Index(1)), "Red");
    assert_eq!(color_name(Color::Index(30)), "Color 30");
    assert_eq!(color_name(Color::Rgb([255, 128, 0])), "#ff8000");
    assert_eq!(linetype_name(&t, LinetypeRef::ByBlock), "ByBlock");
    let dashed = t.linetype_named("DASHED").unwrap();
    assert_eq!(linetype_name(&t, LinetypeRef::Handle(dashed)), "DASHED");
    assert_eq!(lineweight_name(Lineweight::Hundredths(35)), "0.35 mm");
    assert_eq!(lineweight_name(Lineweight::Default), "Default");
}

// --- Delete, merge, states and the layer tools (mitcad#5224) -----------------

mod managed {
    use std::collections::BTreeSet;

    use super::super::*;
    use crate::command::{CommandLine, Ending, Input, Registry, Response};
    use crate::dxf::{DxfVersion, WriteOptions, read, write_bytes};
    use crate::entity::{EntityKind, Line};
    use crate::space::{Drafting, SpaceId};
    use crate::store::Store;
    use crate::tables::BlockDef;

    fn sheet() -> SpaceId {
        SpaceId::Paper("S1".to_string())
    }

    /// A drawing with a sheet.
    fn drawing() -> Drafting {
        let mut d = Drafting::new();
        d.papers.insert("S1".to_string(), Store::new());
        d
    }

    fn new_layer(d: &mut Drafting, name: &str) -> Handle {
        let mut seed = d.seed;
        let h = d.tables_mut().add_layer(&mut seed, name).unwrap();
        d.seed = seed;
        h
    }

    fn kind() -> EntityKind {
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        })
    }

    fn add_line(d: &mut Drafting, space: &SpaceId, layer: Handle) -> Handle {
        d.add(space, Common::on(layer), kind()).unwrap()
    }

    /// A block holding a line on `layer`.
    fn add_block(d: &mut Drafting, name: &str, layer: Handle) -> Handle {
        let h = d.next_handle();
        let mut block = BlockDef::new(h, name, [0.0, 0.0]);
        let e = d.next_handle();
        block
            .entities
            .push(Entity::new(e, Common::on(layer), kind()));
        d.tables_mut().blocks.insert(block);
        h
    }

    fn layer_of(d: &Drafting, space: &SpaceId, h: Handle) -> Handle {
        d.space(space).unwrap().get(h).unwrap().common.layer
    }

    fn named(d: &Drafting, name: &str) -> Option<Handle> {
        d.tables.layers.by_name(name).map(|l| l.handle)
    }

    #[test]
    fn an_unused_layer_is_deleted_at_once() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let removed = delete_layers(&mut d, &[a], None).unwrap();
        assert_eq!(removed.layers, ["A"]);
        assert_eq!(removed.entities, 0);
        assert!(named(&d, "A").is_none());
        assert_eq!(removed.deleted_note(None, &d.tables), "Deleted layer “A”.");
    }

    #[test]
    fn a_used_layer_is_deleted_with_its_entities_moved_or_erased() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let walls = new_layer(&mut d, "Walls");
        let l1 = add_line(&mut d, &SpaceId::Model, a);
        let l2 = add_line(&mut d, &sheet(), a);
        let kept = add_line(&mut d, &SpaceId::Model, walls);
        let before = d.clone();
        let refused = delete_layers(&mut d, &[a], None).unwrap_err();
        assert_eq!(
            refused,
            "The layer has 2 entities: move them to another layer or erase them with it."
        );
        assert_eq!(d, before, "a refusal changes nothing");
        // Moved to layer 0.
        let zero = named(&d, "0").unwrap();
        let removed = delete_layers(&mut d, &[a], Some(LayerEntities::MoveTo(zero))).unwrap();
        assert_eq!(removed.entities, 2);
        assert_eq!(layer_of(&d, &SpaceId::Model, l1), zero);
        assert_eq!(layer_of(&d, &sheet(), l2), zero);
        assert_eq!(layer_of(&d, &SpaceId::Model, kept), walls);
        assert_eq!(
            removed.deleted_note(Some(LayerEntities::MoveTo(zero)), &d.tables),
            "Deleted layer “A” and moved 2 entities to layer “0”."
        );
        // Erased with it.
        let mut d = before;
        let removed = delete_layers(&mut d, &[a], Some(LayerEntities::Erase)).unwrap();
        assert_eq!(removed.entities, 2);
        assert!(d.model.get(l1).is_none());
        assert!(d.space(&sheet()).unwrap().get(l2).is_none());
        assert!(d.model.get(kept).is_some());
        assert_eq!(
            removed.deleted_note(Some(LayerEntities::Erase), &d.tables),
            "Deleted layer “A” and erased 2 entities."
        );
        // Not onto a layer being deleted.
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        add_line(&mut d, &SpaceId::Model, a);
        assert!(delete_layers(&mut d, &[a], Some(LayerEntities::MoveTo(a))).is_err());
    }

    #[test]
    fn layer_0_defpoints_the_current_and_a_reference_s_layers_are_not_deleted() {
        let mut d = drawing();
        let zero = named(&d, "0").unwrap();
        let def = new_layer(&mut d, "Defpoints");
        let current = new_layer(&mut d, "Current");
        d.tables_mut().set_current_layer(current).unwrap();
        let dep = new_layer(&mut d, "Dep");
        d.tables_mut().layers.get_mut(dep).unwrap().name = "Site|Walls".to_string();
        let xref = d.next_handle();
        let mut block = BlockDef::new(xref, "Site", [0.0, 0.0]);
        block.xref_path = "site.dxf".to_string();
        d.tables_mut().blocks.insert(block);
        let before = d.clone();
        for (h, said) in [
            (zero, "Layer 0 cannot be deleted."),
            (def, "Layer Defpoints cannot be deleted."),
            (
                current,
                "Layer “Current” is the current layer: make another layer current first.",
            ),
            (
                dep,
                "Layer “Site|Walls” comes from an external reference: detach or bind the reference instead.",
            ),
        ] {
            assert_eq!(delete_layers(&mut d, &[h], None).unwrap_err(), said);
        }
        assert_eq!(d, before);
        // The current layer merges into another, which becomes current.
        let other = new_layer(&mut d, "Other");
        let removed = merge_layers(&mut d, &[current], other).unwrap();
        assert!(removed.current_moved);
        assert_eq!(d.tables.current_layer, other);
    }

    #[test]
    fn a_merge_moves_the_entities_of_every_space_and_block() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let b = new_layer(&mut d, "B");
        let into = new_layer(&mut d, "Into");
        let m = add_line(&mut d, &SpaceId::Model, a);
        let p = add_line(&mut d, &sheet(), b);
        let block = add_block(&mut d, "Door", b);
        // Forgotten by Layer Previous and Unisolate.
        d.tables_mut().isolate_layers(&[a]).unwrap();
        let removed = merge_layers(&mut d, &[a, b], into).unwrap();
        assert_eq!(removed.entities, 3);
        assert_eq!(removed.layers, ["A", "B"]);
        assert_eq!(layer_of(&d, &SpaceId::Model, m), into);
        assert_eq!(layer_of(&d, &sheet(), p), into);
        let def = d.tables.blocks.get(block).unwrap();
        assert!(def.entities.iter().all(|e| e.common.layer == into));
        assert!(named(&d, "A").is_none() && named(&d, "B").is_none());
        let isolation = d.tables.isolation.as_ref().unwrap();
        assert!(
            isolation
                .layers
                .iter()
                .all(|s| s.handle != a && s.handle != b)
        );
        assert!(
            d.tables
                .layer_history
                .iter()
                .all(|s| s.layers.iter().all(|l| l.handle != a && l.handle != b))
        );
        // A, isolated, was the current layer: Into is now.
        assert_eq!(d.tables.current_layer, into);
        assert_eq!(
            removed.merged_note(into, &d.tables),
            "Merged layers “A” and “B” into layer “Into”: 3 entities moved. \
             It is the current layer now."
        );
        // Not into itself.
        let c = new_layer(&mut d, "C");
        assert!(merge_layers(&mut d, &[c], c).is_err());
        assert_eq!(entities_on(&d, &BTreeSet::from([into])), 3);
    }

    #[test]
    fn the_all_layers_tools_are_one_change_layer_previous_gives_back() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let b = new_layer(&mut d, "B");
        let t = d.tables_mut();
        t.edit_layer(
            a,
            &LayerEdit {
                frozen: Some(true),
                locked: Some(true),
                ..LayerEdit::default()
            },
        )
        .unwrap();
        t.edit_layer(
            b,
            &LayerEdit {
                on: Some(false),
                ..LayerEdit::default()
            },
        )
        .unwrap();
        let depth = t.layer_history_len();
        assert_eq!(t.all_layers(AllLayers::Thaw).changed, [a]);
        assert!(!t.layers.get(a).unwrap().frozen);
        assert_eq!(t.all_layers(AllLayers::On).changed, [b]);
        assert!(!t.layers.get(b).unwrap().off);
        assert_eq!(t.all_layers(AllLayers::Unlock).changed, [a]);
        assert!(!t.layers.get(a).unwrap().locked);
        assert_eq!(t.layer_history_len(), depth + 3);
        // Nothing to change: no step.
        assert!(t.all_layers(AllLayers::Thaw).changed.is_empty());
        assert_eq!(t.layer_history_len(), depth + 3);
        t.layer_previous().unwrap();
        assert!(t.layers.get(a).unwrap().locked);
        t.layer_previous().unwrap();
        assert!(t.layers.get(b).unwrap().off);
        t.layer_previous().unwrap();
        assert!(t.layers.get(a).unwrap().frozen);
    }

    #[test]
    fn the_picked_layer_tools_leave_the_current_layer_thawed() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let current = d.tables.current_layer;
        let t = d.tables_mut();
        let changed = t
            .picked_layers(&[a, current], PickedLayers::Freeze)
            .unwrap();
        assert_eq!(changed.changed, [a]);
        assert!(changed.current_kept);
        assert!(t.layers.get(a).unwrap().frozen);
        assert!(!t.layers.get(current).unwrap().frozen);
        assert_eq!(
            changed.note("frozen", t),
            "Layer “A” frozen. The current layer is not frozen."
        );
        assert!(t.picked_layers(&[current], PickedLayers::Freeze).is_err());
        for (tool, check) in [
            (PickedLayers::Off, (|l: &Layer| l.off) as fn(&Layer) -> bool),
            (PickedLayers::Lock, |l: &Layer| l.locked),
        ] {
            t.picked_layers(&[a], tool).unwrap();
            assert!(check(t.layers.get(a).unwrap()));
        }
        t.picked_layers(&[a], PickedLayers::Unlock).unwrap();
        assert!(!t.layers.get(a).unwrap().locked);
        t.layer_previous().unwrap();
        assert!(t.layers.get(a).unwrap().locked);
    }

    #[test]
    fn a_layer_state_is_saved_restored_renamed_and_deleted() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let b = new_layer(&mut d, "B");
        d.tables_mut()
            .edit_layer(
                a,
                &LayerEdit {
                    color: Some(Color::Index(1)),
                    alpha: Some(alpha_of_percent(50)),
                    ..LayerEdit::default()
                },
            )
            .unwrap();
        save_layer_state(&mut d, "Plan", "For the plan", &[b]).unwrap();
        assert!(
            save_layer_state(&mut d, "plan", "", &[]).is_err(),
            "a name taken"
        );
        let state = layer_state(&d, "PLAN").unwrap();
        assert_eq!(state.description, "For the plan");
        assert_eq!(state.current, "0");
        assert_eq!(state.properties(), StateProperty::ALL.to_vec());
        let sa = state.layers.iter().find(|l| l.layer == a).unwrap();
        assert_eq!(sa.color, Color::Index(1));
        assert_eq!(percent_of_alpha(sa.alpha), 50);
        assert!(state.layers.iter().any(|l| l.layer == b && l.vp_frozen));
        // Layers changed, then the state restored with chosen properties.
        let t = d.tables_mut();
        for (h, color) in [(a, 3), (b, 5)] {
            t.edit_layer(
                h,
                &LayerEdit {
                    color: Some(Color::Index(color)),
                    on: Some(false),
                    ..LayerEdit::default()
                },
            )
            .unwrap();
        }
        let depth = d.tables.layer_history_len();
        let mask = StateProperty::mask(&[StateProperty::On]);
        let restored = restore_layer_state(&mut d, "Plan", Some(mask), false).unwrap();
        assert_eq!(restored.layers, 3);
        assert!(restored.vp_frozen.is_empty(), "VP Freeze not chosen");
        let la = d.tables.layers.get(a).unwrap();
        assert!(!la.off, "On restored");
        assert_eq!(la.color, Color::Index(3), "Color not chosen");
        assert_eq!(d.tables.layer_history_len(), depth + 1);
        // Every property.
        let restored = restore_layer_state(&mut d, "Plan", None, false).unwrap();
        assert_eq!(d.tables.layers.get(a).unwrap().color, Color::Index(1));
        assert_eq!(d.tables.layers.get(b).unwrap().color, Color::Index(7));
        assert_eq!(restored.vp_frozen, [b]);
        assert_eq!(
            restored.note("Plan"),
            "Restored layer state “Plan” on 3 layers."
        );
        // A layer not in it turned off when asked.
        let c = new_layer(&mut d, "C");
        let restored = restore_layer_state(&mut d, "Plan", None, true).unwrap();
        assert_eq!(restored.turned_off, 1);
        assert!(d.tables.layers.get(c).unwrap().off);
        // Renamed, described, deleted.
        rename_layer_state(&mut d, "Plan", "Ground").unwrap();
        assert!(layer_state(&d, "Plan").is_none());
        describe_layer_state(&mut d, "Ground", "Floor").unwrap();
        assert_eq!(layer_state(&d, "Ground").unwrap().description, "Floor");
        save_layer_state(&mut d, "Other", "", &[]).unwrap();
        assert!(rename_layer_state(&mut d, "Other", "ground").is_err());
        delete_layer_state(&mut d, "Ground").unwrap();
        let names: Vec<String> = layer_states(&d).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Other"]);
        // A deleted layer leaves the states.
        delete_layers(&mut d, &[c], None).unwrap();
        assert!(
            layer_state(&d, "Other")
                .unwrap()
                .layers
                .iter()
                .all(|l| l.layer != c)
        );
    }

    /// Keeps a file written for a strict reader's probe when
    /// `MITCAD_DXF_PROBE_DIR` is set (mitcad#5193): `5224/<version>/`
    /// with its line in `5224/manifest-layer-states.tsv`.
    fn probe(bytes: &[u8], version: DxfVersion) {
        let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") else {
            return;
        };
        let root = std::path::PathBuf::from(dir).join("5224");
        let dir = root.join(version.name());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("layer-states.dxf"), bytes).unwrap();
        let mut text = String::from("file\tversion\tholds\n");
        for v in DxfVersion::ALL {
            let name = v.name();
            text.push_str(&format!(
                "{name}/layer-states.dxf\t{name}\ttwo saved layer states, two layers merged, a used layer deleted\n"
            ));
        }
        std::fs::write(root.join("manifest-layer-states.tsv"), text).unwrap();
    }

    #[test]
    fn layer_states_are_written_to_dxf_and_read_back() {
        let mut d = drawing();
        let a = new_layer(&mut d, "A");
        let b = new_layer(&mut d, "B");
        add_line(&mut d, &SpaceId::Model, a);
        add_line(&mut d, &SpaceId::Model, b);
        d.tables_mut()
            .edit_layer(
                a,
                &LayerEdit {
                    color: Some(Color::Rgb([10, 20, 30])),
                    frozen: Some(true),
                    alpha: Some(alpha_of_percent(30)),
                    ..LayerEdit::default()
                },
            )
            .unwrap();
        save_layer_state(&mut d, "Plan", "For the plan", &[]).unwrap();
        // A layer merged and a used one deleted after the first state:
        // their entries leave it.
        let m1 = new_layer(&mut d, "M1");
        let m2 = new_layer(&mut d, "M2");
        let gone = new_layer(&mut d, "Gone");
        add_line(&mut d, &SpaceId::Model, m1);
        add_line(&mut d, &sheet(), m2);
        add_line(&mut d, &SpaceId::Model, gone);
        save_layer_state(&mut d, "Other", "", &[]).unwrap();
        merge_layers(&mut d, &[m1, m2], b).unwrap();
        delete_layers(&mut d, &[gone], Some(LayerEntities::MoveTo(a))).unwrap();
        let ours: Vec<SavedState> = layer_states(&d);
        assert_eq!(ours[1].layers.len(), 3, "0, A and B");
        for version in DxfVersion::ALL {
            let options = WriteOptions {
                version: Some(version),
                ..WriteOptions::default()
            };
            let bytes = write_bytes(&d, &options);
            probe(&bytes, version);
            let text = String::from_utf8_lossy(&bytes);
            assert!(text.contains("ACAD_LAYERSTATES"), "{}", version.name());
            let back = read(&bytes).unwrap().drafting;
            let theirs = layer_states(&back);
            assert_eq!(theirs.len(), 2, "{}", version.name());
            for (o, t) in ours.iter().zip(&theirs) {
                assert_eq!(o.name, t.name);
                assert_eq!(o.description, t.description);
                assert_eq!(o.current, t.current);
                assert_eq!(o.mask, t.mask);
                assert_eq!(o.layers, t.layers, "{}", version.name());
            }
            // Written again as read.
            let again = write_bytes(&back, &options);
            let back2 = read(&again).unwrap().drafting;
            assert_eq!(layer_states(&back2).len(), 2);
        }
    }

    #[test]
    fn layer_states_are_imported_from_another_drawing_by_layer_name() {
        let mut source = drawing();
        let sa = new_layer(&mut source, "A");
        new_layer(&mut source, "Only");
        let their_dashed = source.tables.linetype_named("DASHED").expect("DASHED");
        source
            .tables_mut()
            .edit_layer(
                sa,
                &LayerEdit {
                    color: Some(Color::Rgb([10, 20, 30])),
                    linetype: Some(their_dashed),
                    lineweight: Some(Lineweight::Hundredths(50)),
                    alpha: Some(alpha_of_percent(40)),
                    locked: Some(true),
                    ..LayerEdit::default()
                },
            )
            .unwrap();
        source.tables_mut().current_layer = sa;
        save_layer_state(&mut source, "Theirs", "Ground floor", &[sa]).unwrap();
        let mut d = drawing();
        // Another handle for A here, and for DASHED.
        new_layer(&mut d, "Spare");
        let a = new_layer(&mut d, "A");
        let dashed = d.next_handle();
        let old = d.tables.linetype_named("DASHED").expect("DASHED");
        let mut linetype = d.tables_mut().linetypes.remove(old).unwrap();
        linetype.handle = dashed;
        d.tables_mut().linetypes.insert(linetype);
        assert!(a != sa && dashed != their_dashed);
        save_layer_state(&mut d, "Theirs", "old", &[]).unwrap();
        let imported = import_layer_states(&mut d, &source, &[]).unwrap();
        assert_eq!(imported.states, ["Theirs"]);
        assert_eq!(imported.replaced, 1);
        assert_eq!(imported.layers_left_out, 1);
        assert_eq!(
            imported.note(),
            "Imported 1 layer state. 1 state of the same name replaced. 1 layer this drawing does not have left out."
        );
        // The state as theirs, A and DASHED by this drawing's handles.
        let state = layer_state(&d, "Theirs").unwrap();
        assert_eq!(state.description, "Ground floor");
        assert_eq!(state.current, "A");
        assert_eq!(state.mask, states::ALL_PROPERTIES);
        assert_eq!(state.layers.len(), 2, "0 and A");
        assert_eq!(
            state.layers.iter().find(|l| l.layer == a),
            Some(&StateLayer {
                layer: a,
                off: false,
                frozen: false,
                locked: true,
                plot: true,
                vp_frozen: true,
                color: Color::Rgb([10, 20, 30]),
                lineweight: Lineweight::Hundredths(50),
                linetype: Some(dashed),
                plot_style: None,
                alpha: alpha_of_percent(40),
            })
        );
        restore_layer_state(&mut d, "Theirs", None, false).unwrap();
        let layer = d.tables.layers.get(a).unwrap();
        assert!(layer.locked && layer.linetype == dashed);
        // One state of the drawing alone, by its name without case.
        save_layer_state(&mut source, "Walls off", "", &[]).unwrap();
        let one = import_layer_states(&mut d, &source, &["walls off".to_string()]).unwrap();
        assert_eq!(one.states, ["Walls off"]);
        assert_eq!(one.replaced, 0);
        assert_eq!(layer_states(&d).len(), 2);
        assert!(import_layer_states(&mut d, &source, &["Missing".to_string()]).is_err());
    }

    // --- The command line ------------------------------------------------------

    struct Bench {
        d: Drafting,
        cl: CommandLine,
    }

    impl Bench {
        fn new() -> Bench {
            Bench {
                d: drawing(),
                cl: CommandLine::new(Registry::standard()),
            }
        }

        fn give(&mut self, input: Input) -> Response {
            self.cl.input(&mut self.d, &SpaceId::Model, input)
        }

        fn typed(&mut self, text: &str) -> Response {
            self.give(Input::Text {
                text: text.to_string(),
                cursor: None,
            })
        }

        fn all(&mut self, texts: &[&str]) -> Response {
            let mut last = None;
            for t in texts {
                let r = if t.is_empty() {
                    self.give(Input::Enter)
                } else {
                    self.typed(t)
                };
                assert!(
                    r.message.as_deref().is_none_or(|m| !m.contains("Choose")
                        && !m.contains("no layer")
                        && !m.contains("Type")),
                    "{t}: {:?}",
                    r.message
                );
                last = Some(r);
            }
            last.unwrap()
        }

        fn layer(&self, name: &str) -> &Layer {
            let h = named(&self.d, name).expect("the layer");
            self.d.tables.layers.get(h).unwrap()
        }
    }

    #[test]
    fn the_layer_command_is_layer_and_la_with_the_established_options() {
        let mut b = Bench::new();
        let r = b.typed("la");
        assert_eq!(r.command.as_deref(), Some("layer"));
        let ids: Vec<String> = r
            .prompt
            .unwrap()
            .options
            .iter()
            .map(|o| o.id.clone())
            .collect();
        assert_eq!(
            ids,
            [
                "?",
                "make",
                "set",
                "new",
                "rename",
                "on",
                "off",
                "color",
                "ltype",
                "lweight",
                "transparency",
                "plot",
                "freeze",
                "thaw",
                "lock",
                "unlock",
                "state",
                "description"
            ]
        );
        let r = b.give(Input::Enter);
        assert_eq!(r.ended, Some(Ending::Finished));
    }

    #[test]
    fn the_layer_command_s_options_change_the_layers_they_name() {
        let mut b = Bench::new();
        b.all(&["layer", "new", "Walls,Doors,Win1"]);
        assert!(named(&b.d, "Doors").is_some());
        b.all(&["color", "red", "Walls"]);
        assert_eq!(b.layer("Walls").color, Color::Index(1));
        b.all(&["ltype", "DASHED", "Walls"]);
        let dashed = b.d.tables.linetype_named("DASHED").unwrap();
        assert_eq!(b.layer("Walls").linetype, dashed);
        b.all(&["lweight", "0.35", "Walls"]);
        assert_eq!(b.layer("Walls").lineweight, Lineweight::Hundredths(35));
        b.all(&["transparency", "40", "Walls"]);
        assert_eq!(percent_of_alpha(b.layer("Walls").alpha), 40);
        b.all(&["plot", "No", "Doors"]);
        assert!(!b.layer("Doors").plot);
        b.all(&["description", "Outer walls", "Walls"]);
        assert_eq!(b.layer("Walls").description, "Outer walls");
        // Wildcards.
        b.all(&["off", "W*"]);
        assert!(b.layer("Walls").off && b.layer("Win1").off && !b.layer("Doors").off);
        b.all(&["on", "*"]);
        assert!(!b.layer("Walls").off);
        b.all(&["freeze", "Win?"]);
        assert!(b.layer("Win1").frozen);
        b.all(&["thaw", "*"]);
        assert!(!b.layer("Win1").frozen);
        b.all(&["lock", "*"]);
        assert!(b.layer("Doors").locked && b.layer("0").locked);
        b.all(&["unlock", "*"]);
        assert!(!b.layer("Doors").locked);
        b.all(&["make", "Site"]);
        assert_eq!(b.d.tables.current_layer, named(&b.d, "Site").unwrap());
        b.all(&["set", "Walls"]);
        assert_eq!(b.d.tables.current_layer, named(&b.d, "Walls").unwrap());
        b.all(&["rename", "Doors", "Openings"]);
        assert!(named(&b.d, "Openings").is_some() && named(&b.d, "Doors").is_none());
        let r = b.all(&["?", "*"]);
        let listed = r.message.unwrap();
        assert!(listed.starts_with("5 layers: 0 ("), "{listed}");
        assert!(listed.contains("Walls (current, Red, DASHED, 0.35 mm, 40% transparent)"));
        let r = b.typed("color");
        assert!(r.message.is_none());
        let r = b.typed("red");
        assert!(r.message.is_none());
        let r = b.typed("Nothing");
        assert_eq!(
            r.message.as_deref(),
            Some("The drawing has no layer “Nothing”.")
        );
        b.give(Input::Cancel);
    }

    #[test]
    fn the_layer_command_saves_restores_and_lists_layer_states() {
        let mut b = Bench::new();
        b.all(&["layer", "new", "A,B"]);
        b.all(&["state", "save", "Plan", "", "off", "A"]);
        assert!(b.layer("A").off);
        let r = b.all(&["state", "list"]);
        assert_eq!(r.message.as_deref(), Some("1 layer state: Plan."));
        b.all(&["state", "restore", "Plan"]);
        assert!(!b.layer("A").off);
        b.all(&["state", "rename", "Plan", "Ground"]);
        assert!(layer_state(&b.d, "Ground").is_some());
        b.all(&["state", "delete", "Ground"]);
        assert!(layer_states(&b.d).is_empty());
        let r = b.give(Input::Enter);
        assert_eq!(r.ended, Some(Ending::Finished));
        // Layer Previous gives back the restore's change.
        b.all(&["layer", "state", "save", "Off", "", "off", "B", ""]);
        b.all(&["layer", "state", "restore", "Off", ""]);
        assert!(!b.layer("B").off);
        b.d.tables_mut().layer_previous().unwrap();
        assert!(b.layer("B").off);
    }

    #[test]
    fn thaw_all_and_turn_all_on_run_as_they_start() {
        let mut b = Bench::new();
        b.all(&["layer", "new", "A,B", "freeze", "A", "off", "B", ""]);
        let r = b.typed("laythw");
        assert_eq!(r.ended, Some(Ending::Finished));
        assert_eq!(r.message.as_deref(), Some("Thawed 1 layer."));
        assert!(!b.layer("A").frozen);
        let r = b.typed("layon");
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(!b.layer("B").off);
        let r = b.typed("layon");
        assert_eq!(r.message.as_deref(), Some("Every layer is on already."));
    }

    #[test]
    fn the_picked_layer_commands_act_on_the_selected_entities_layers() {
        let mut b = Bench::new();
        let a = new_layer(&mut b.d, "A");
        let c = new_layer(&mut b.d, "C");
        let into = new_layer(&mut b.d, "Into");
        let la = add_line(&mut b.d, &SpaceId::Model, a);
        let lc = add_line(&mut b.d, &SpaceId::Model, c);
        let li = add_line(&mut b.d, &SpaceId::Model, into);
        for (command, check) in [
            ("layoff", (|l: &Layer| l.off) as fn(&Layer) -> bool),
            ("layfrz", |l: &Layer| l.frozen),
            ("laylck", |l: &Layer| l.locked),
        ] {
            b.typed(command);
            let r = b.give(Input::Selection { handles: vec![la] });
            assert_eq!(r.ended, Some(Ending::Finished), "{command}");
            assert!(check(b.layer("A")), "{command}");
            // Shown again for the next tool's selection.
            b.d.tables_mut().all_layers(AllLayers::On);
            b.d.tables_mut().all_layers(AllLayers::Thaw);
        }
        b.typed("layulk");
        let r = b.give(Input::Pick {
            handle: la,
            at: [0.0, 0.0],
        });
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(!b.layer("A").locked);
        // Layer Freeze in a model space viewport: that viewport's own.
        b.d.tables_mut().all_layers(AllLayers::Thaw);
        b.cl.set_viewport(Some(1));
        b.typed("layfrz");
        let r = b.give(Input::Selection { handles: vec![lc] });
        assert!(!b.layer("C").frozen);
        let vp = r.viewport_layers.expect("the viewport's freeze");
        assert_eq!(vp.freeze, [c]);
        b.cl.set_viewport(None);
        // Change to Current Layer.
        b.typed("laycur");
        b.give(Input::Selection { handles: vec![lc] });
        assert_eq!(
            layer_of(&b.d, &SpaceId::Model, lc),
            b.d.tables.current_layer
        );
        // Layer Merge: into the layer of an entity picked, after Yes.
        let lc2 = add_line(&mut b.d, &SpaceId::Model, c);
        b.typed("laymrg");
        b.give(Input::Selection { handles: vec![lc2] });
        b.give(Input::Pick {
            handle: li,
            at: [0.0, 0.0],
        });
        let r = b.typed("Yes");
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(named(&b.d, "C").is_none());
        assert_eq!(layer_of(&b.d, &SpaceId::Model, lc2), into);
        // Layer Delete: its entities erased after Yes; No keeps it.
        b.typed("laydel");
        b.give(Input::Selection { handles: vec![la] });
        let r = b.typed("No");
        assert_eq!(r.message.as_deref(), Some("No layer deleted."));
        assert!(named(&b.d, "A").is_some());
        b.typed("laydel");
        b.give(Input::Selection { handles: vec![la] });
        let r = b.typed("Yes");
        assert_eq!(r.ended, Some(Ending::Finished));
        assert!(named(&b.d, "A").is_none());
        assert!(b.d.model.get(la).is_none());
        assert!(r.before.is_some(), "one undo step");
    }
}
