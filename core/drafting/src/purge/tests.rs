// SPDX-License-Identifier: MIT
//! Tests of Purge (mitcad#4757): unused entries and nested blocks go
//! round after round, what is used or never purged stays, names narrow
//! it, and zero-length geometry and empty texts go only when asked.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::*;
use crate::blocks::InsertSpec;
use crate::entity::{Common, Insert, Line, Text};
use crate::raw::Attached;
use crate::styles::Group;
use crate::tables::BlockDef;

fn line(start: [f64; 2], end: [f64; 2]) -> EntityKind {
    EntityKind::Line(Line { start, end })
}

fn add_layer(d: &mut Drafting, name: &str) -> Handle {
    Arc::make_mut(&mut d.tables)
        .add_layer(&mut d.seed, name)
        .unwrap()
}

/// A block of these entities, made straight in the tables.
fn add_block(d: &mut Drafting, name: &str, kinds: Vec<(Handle, EntityKind)>) -> Handle {
    let h = d.next_handle();
    let mut block = BlockDef::new(h, name, [0.0, 0.0]);
    for (layer, kind) in kinds {
        let e = d.next_handle();
        block.entities.push(Entity::new(e, Common::on(layer), kind));
    }
    d.tables_mut().blocks.insert(block);
    h
}

fn reference(block: Handle) -> EntityKind {
    EntityKind::Insert(Insert {
        block,
        at: [0.0, 0.0],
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

fn text(d: &Drafting, t: &str) -> EntityKind {
    EntityKind::Text(Text {
        at: [0.0, 0.0],
        align_at: None,
        height: 2.5,
        text: t.to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: d.tables.current_text_style,
        halign: 0,
        valign: 0,
        flags: 0,
    })
}

fn names(p: &Purged, kind: PurgeKind) -> Vec<String> {
    let mut out: Vec<String> = p
        .removed
        .get(&kind)
        .map(|v| v.iter().map(|e| e.name.clone()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

#[test]
fn wildcards_match_names_in_any_case() {
    assert!(wildcard("*", "Walls"));
    assert!(wildcard("wa*", "Walls"));
    assert!(wildcard("W?LLS", "walls"));
    assert!(wildcard("*l*s", "Walls"));
    assert!(!wildcard("wa?", "Walls"));
    assert!(!wildcard("x*", "Walls"));
    assert!(wildcard("a*b*c", "aXXbYYc"));
    assert!(!wildcard("a*b*c", "aXXbYY"));
    assert_eq!(PurgeOptions::names_of(" Old*, Temp "), vec!["Old*", "Temp"]);
    assert!(PurgeOptions::names_of("*").is_empty());
    assert!(PurgeOptions::names_of("").is_empty());
}

#[test]
fn unused_entries_and_nested_blocks_go_round_after_round() {
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    let walls = add_layer(&mut d, "Walls");
    let unused = add_layer(&mut d, "Unused");
    let inner = add_layer(&mut d, "Inner");
    d.add(
        &SpaceId::Model,
        Common::on(walls),
        line([0.0, 0.0], [10.0, 0.0]),
    );
    // Outer holds Inner's block; nothing holds Outer: both go, Outer
    // in the first round, the inner block and its layer in the next.
    let inner_block = add_block(
        &mut d,
        "InnerBlock",
        vec![(inner, line([0.0, 0.0], [1.0, 1.0]))],
    );
    let outer_block = add_block(&mut d, "Outer", vec![(zero, reference(inner_block))]);
    let used_block = add_block(&mut d, "Used", vec![(zero, line([0.0, 0.0], [2.0, 0.0]))]);
    d.insert_block(
        &SpaceId::Model,
        Common::on(zero),
        &InsertSpec::at(used_block, [5.0, 5.0]),
    )
    .unwrap();
    let linetypes_before: Vec<String> = d
        .tables
        .linetypes
        .iter()
        .map(|l| l.name.clone())
        .filter(|n| !["continuous", "bylayer", "byblock"].contains(&n.to_lowercase().as_str()))
        .collect();

    // The query changes nothing and says the same.
    let before = d.clone();
    let would = purgeable(&d, &BTreeSet::new());
    assert_eq!(d, before);

    let purged = purge(&mut d, &PurgeOptions::default(), &BTreeSet::new());
    assert_eq!(names(&purged, PurgeKind::Layers), vec!["Inner", "Unused"]);
    assert_eq!(
        names(&purged, PurgeKind::Blocks),
        vec!["InnerBlock", "Outer"]
    );
    assert_eq!(purged.count(PurgeKind::Linetypes), linetypes_before.len());
    assert_eq!(would.count(PurgeKind::Layers), 2);
    assert_eq!(would.count(PurgeKind::Blocks), 2);
    assert!(d.tables.layers.contains(walls) && d.tables.layers.contains(zero));
    assert!(!d.tables.layers.contains(unused) && !d.tables.layers.contains(inner));
    assert!(!d.tables.blocks.contains(outer_block) && !d.tables.blocks.contains(inner_block));
    assert!(d.tables.blocks.contains(used_block));
    // The current styles and the line type layers use stay.
    assert!(d.tables.text_styles.contains(d.tables.current_text_style));
    assert!(d.tables.dim_styles.contains(d.tables.current_dim_style));
    assert!(d.tables.linetypes.by_name("Continuous").is_some());

    // The report: the total first, a row per kind asked.
    let report = purged.report(&PurgeOptions::default().kinds);
    assert_eq!(report.kind, "purge");
    assert!(report.rows[0].main);
    assert_eq!(report.number("purged"), Some(purged.total() as f64));
    assert_eq!(report.shown("layers"), Some("2"));
    assert!(report.shown("zero_length").is_none(), "not asked for");
    assert_eq!(
        purged.note(),
        format!("Purged {} unused items.", purged.total())
    );

    // A second purge finds nothing.
    let again = purge(&mut d, &PurgeOptions::default(), &BTreeSet::new());
    assert_eq!(again.total(), 0);
    assert_eq!(again.note(), "Nothing unused to purge.");
}

#[test]
fn names_kinds_current_and_outside_uses_keep_entries() {
    let mut d = Drafting::new();
    let old_a = add_layer(&mut d, "OldA");
    let old_b = add_layer(&mut d, "OldB");
    let keep = add_layer(&mut d, "Keep");
    let current = add_layer(&mut d, "Current");
    let frozen = add_layer(&mut d, "FrozenInAView");
    d.tables_mut().current_layer = current;
    add_layer(&mut d, "Defpoints");
    let outside = BTreeSet::from([frozen]);

    let only_old = PurgeOptions {
        kinds: BTreeSet::from([PurgeKind::Layers]),
        names: PurgeOptions::names_of("old*"),
    };
    let purged = purge(&mut d, &only_old, &outside);
    assert_eq!(names(&purged, PurgeKind::Layers), vec!["OldA", "OldB"]);
    assert!(!d.tables.layers.contains(old_a) && !d.tables.layers.contains(old_b));
    assert_eq!(purged.count(PurgeKind::Linetypes), 0, "only layers asked");

    let purged = purge(&mut d, &PurgeOptions::default(), &outside);
    assert_eq!(names(&purged, PurgeKind::Layers), vec!["Keep"]);
    assert!(!d.tables.layers.contains(keep));
    assert!(d.tables.layers.contains(current), "the current layer");
    assert!(
        d.tables.layers.contains(frozen),
        "used outside the drafting"
    );
    assert!(d.tables.layers.by_name("Defpoints").is_some());
    assert!(d.tables.layers.by_name("0").is_some());
}

#[test]
fn a_variable_or_a_pointer_naming_an_entry_keeps_it() {
    let mut d = Drafting::new();
    let named = add_layer(&mut d, "Named");
    let pointed = add_layer(&mut d, "Pointed");
    let free = add_layer(&mut d, "Free");
    d.header_mut().others.push(crate::header::HeaderVar {
        name: "$SOMELAYER".to_string(),
        groups: vec![RawGroup::new(8, "named")],
    });
    // Another application's data points at a layer by its handle.
    let mut common = d.new_common();
    common.attached = Attached {
        xdata: vec![crate::raw::XData {
            app: "OTHER".to_string(),
            groups: vec![RawGroup::new(1005, pointed.hex())],
        }],
        ..Attached::default()
    };
    d.add(&SpaceId::Model, common, line([0.0, 0.0], [1.0, 0.0]));
    let purged = purge(&mut d, &PurgeOptions::default(), &BTreeSet::new());
    assert_eq!(names(&purged, PurgeKind::Layers), vec!["Free"]);
    assert!(d.tables.layers.contains(named) && d.tables.layers.contains(pointed));
    assert!(!d.tables.layers.contains(free));
}

#[test]
fn zero_length_geometry_and_empty_texts_go_only_when_asked() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let dot = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            line([3.0, 3.0], [3.0, 3.0]),
        )
        .unwrap();
    let real = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            line([0.0, 0.0], [3.0, 3.0]),
        )
        .unwrap();
    let blank = text(&d, "   ");
    let blank = d.add(&SpaceId::Model, Common::on(layer), blank).unwrap();
    let words = text(&d, "Words");
    let words = d.add(&SpaceId::Model, Common::on(layer), words).unwrap();
    // A block's zero-length line stays: blocks are not searched.
    let block = add_block(&mut d, "Dots", vec![(layer, line([1.0, 1.0], [1.0, 1.0]))]);
    d.insert_block(
        &SpaceId::Model,
        Common::on(layer),
        &InsertSpec::at(block, [9.0, 9.0]),
    )
    .unwrap();

    let purged = purge(&mut d, &PurgeOptions::default(), &BTreeSet::new());
    assert_eq!(purged.count(PurgeKind::ZeroLength), 0, "not in All");
    assert!(d.model.contains(dot) && d.model.contains(blank));

    let options = PurgeOptions {
        kinds: BTreeSet::from([PurgeKind::ZeroLength, PurgeKind::EmptyTexts]),
        names: Vec::new(),
    };
    let purged = purge(&mut d, &options, &BTreeSet::new());
    assert_eq!(purged.count(PurgeKind::ZeroLength), 1);
    assert_eq!(purged.count(PurgeKind::EmptyTexts), 1);
    assert!(!d.model.contains(dot) && !d.model.contains(blank));
    assert!(d.model.contains(real) && d.model.contains(words));
    assert_eq!(
        d.tables.blocks.get(block).map(|b| b.entities.len()),
        Some(1)
    );
}

#[test]
fn a_group_goes_when_none_of_its_entities_is_left() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let member = d
        .add(
            &SpaceId::Model,
            Common::on(layer),
            line([0.0, 0.0], [1.0, 0.0]),
        )
        .unwrap();
    let group = |handle: Handle, name: &str, entities: Vec<Handle>| Group {
        handle,
        name: name.to_string(),
        description: String::new(),
        unnamed: false,
        selectable: true,
        entities,
        attached: Attached::default(),
    };
    let kept = d.next_handle();
    let empty = d.next_handle();
    d.tables_mut()
        .groups
        .insert(group(kept, "Kept", vec![member]));
    d.tables_mut()
        .groups
        .insert(group(empty, "Empty", vec![Handle(0xFFFF)]));
    let purged = purge(&mut d, &PurgeOptions::default(), &BTreeSet::new());
    assert_eq!(names(&purged, PurgeKind::Groups), vec!["Empty"]);
    assert!(d.tables.groups.contains(kept) && !d.tables.groups.contains(empty));
}
