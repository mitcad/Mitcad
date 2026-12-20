// SPDX-License-Identifier: MIT
//! Tests of Audit (mitcad#4757): each defect found and named, the check
//! alone leaving the drawing as it is, the fix making it whole.

use super::*;
use crate::blocks::holds;
use crate::entity::{Common, Insert, Line, Text};
use crate::styles::Group;
use crate::tables::BlockDef;

fn line(start: [f64; 2], end: [f64; 2]) -> EntityKind {
    EntityKind::Line(Line { start, end })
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

fn text(style: Handle) -> EntityKind {
    EntityKind::Text(Text {
        at: [0.0, 0.0],
        align_at: None,
        height: 2.5,
        text: "A".to_string(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style,
        halign: 0,
        valign: 0,
        flags: 0,
    })
}

fn found(a: &Audited, defect: Defect) -> Vec<Handle> {
    a.found.get(&defect).cloned().unwrap_or_default()
}

#[test]
fn a_sound_drawing_has_no_defects() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    d.add(
        &SpaceId::Model,
        Common::on(layer),
        line([0.0, 0.0], [5.0, 5.0]),
    );
    let before = d.clone();
    let audited = audit(&mut d, true);
    assert_eq!(audited.total(), 0, "{audited:?}");
    assert_eq!(d, before, "nothing to fix, nothing changed");
    assert_eq!(audited.note(), "Audit found no defects.");
    assert_eq!(audited.report().number("defects"), Some(0.0));
}

#[test]
fn defects_of_entities_are_found_named_and_fixed() {
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    let on_missing = d
        .add(
            &SpaceId::Model,
            Common::on(Handle(0x7001)),
            line([0.0, 0.0], [1.0, 0.0]),
        )
        .unwrap();
    let mut common = Common::on(zero);
    common.linetype = LinetypeRef::Handle(Handle(0x7002));
    let missing_linetype = d
        .add(&SpaceId::Model, common, line([0.0, 1.0], [1.0, 1.0]))
        .unwrap();
    let missing_style = d
        .add(&SpaceId::Model, Common::on(zero), text(Handle(0x7003)))
        .unwrap();
    let no_block = d
        .add(&SpaceId::Model, Common::on(zero), reference(Handle(0x7004)))
        .unwrap();
    let not_a_number = d
        .add(
            &SpaceId::Model,
            Common::on(zero),
            EntityKind::Polyline(crate::entity::Polyline {
                vertices: Vec::new(),
                closed: false,
                width: 0.0,
                linetype_gen: false,
                curve: None,
            }),
        )
        .unwrap();
    let sound = d
        .add(
            &SpaceId::Model,
            Common::on(zero),
            line([0.0, 2.0], [1.0, 2.0]),
        )
        .unwrap();
    let group = d.next_handle();
    d.tables_mut().groups.insert(Group {
        handle: group,
        name: "Pair".to_string(),
        description: String::new(),
        unnamed: false,
        selectable: true,
        entities: vec![sound, Handle(0x7005)],
        attached: Attached::default(),
    });

    // The check alone changes nothing.
    let before = d.clone();
    let checked = audit(&mut d, false);
    assert_eq!(d, before);
    assert!(!checked.fixed);
    assert_eq!(found(&checked, Defect::MissingLayer), vec![on_missing]);
    assert_eq!(
        found(&checked, Defect::MissingLinetype),
        vec![missing_linetype]
    );
    assert_eq!(
        found(&checked, Defect::MissingTextStyle),
        vec![missing_style]
    );
    assert_eq!(found(&checked, Defect::MissingBlock), vec![no_block]);
    assert_eq!(found(&checked, Defect::InvalidGeometry), vec![not_a_number]);
    assert_eq!(found(&checked, Defect::MissingEntity), vec![group]);
    assert_eq!(checked.total(), 6);
    assert_eq!(
        checked.note(),
        "Audit found 6 defects; nothing was changed."
    );
    let report = checked.report();
    assert_eq!(report.kind, "audit");
    assert_eq!(report.number("defects"), Some(6.0));
    assert_eq!(report.shown("missing_layer"), Some("1 found"));
    // Rows name the defects in words, without handles.
    let row = report
        .rows
        .iter()
        .find(|r| r.key == "missing_layer")
        .unwrap();
    assert_eq!(row.name, "Entities on a missing layer");
    assert!(report.rows.iter().all(|r| !r.name.contains("7001")));
    assert_eq!(check(&d), checked);

    let fixed = audit(&mut d, true);
    assert!(fixed.fixed);
    assert_eq!(fixed.total(), 6);
    assert_eq!(fixed.report().shown("missing_layer"), Some("1 fixed"));
    assert_eq!(fixed.note(), "Audit found 6 defects and fixed them.");
    assert_eq!(d.model.get(on_missing).unwrap().common.layer, zero);
    assert_eq!(
        d.model.get(missing_linetype).unwrap().common.linetype,
        LinetypeRef::ByLayer
    );
    match &d.model.get(missing_style).unwrap().kind {
        EntityKind::Text(t) => assert_eq!(t.style, d.tables.current_text_style),
        other => panic!("{other:?}"),
    }
    assert!(!d.model.contains(no_block) && !d.model.contains(not_a_number));
    assert!(d.model.contains(sound));
    assert_eq!(d.tables.groups.get(group).unwrap().entities, vec![sound]);
    // Fixed once, sound after.
    assert_eq!(audit(&mut d, true).total(), 0);
}

#[test]
fn blocks_holding_themselves_are_broken_where_the_circle_closes() {
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    let a = d.next_handle();
    let b = d.next_handle();
    let mut block_a = BlockDef::new(a, "A", [0.0, 0.0]);
    let mut block_b = BlockDef::new(b, "B", [0.0, 0.0]);
    let in_a = d.next_handle();
    block_a
        .entities
        .push(Entity::new(in_a, Common::on(zero), reference(b)));
    let in_b = d.next_handle();
    block_b
        .entities
        .push(Entity::new(in_b, Common::on(zero), reference(a)));
    let line_in_b = d.next_handle();
    block_b.entities.push(Entity::new(
        line_in_b,
        Common::on(zero),
        line([0.0, 0.0], [1.0, 0.0]),
    ));
    d.tables_mut().blocks.insert(block_a);
    d.tables_mut().blocks.insert(block_b);
    assert!(holds(&d.tables, a, b) && holds(&d.tables, b, a));

    let fixed = audit(&mut d, true);
    assert_eq!(found(&fixed, Defect::SelfHoldingBlock), vec![a]);
    // A's reference of B went; B keeps its reference of A and its line.
    assert!(d.tables.blocks.get(a).unwrap().entities.is_empty());
    assert_eq!(d.tables.blocks.get(b).unwrap().entities.len(), 2);
    assert!(!holds(&d.tables, a, b));
}

#[test]
fn missing_layer_zero_current_entries_and_next_handle_are_made_whole() {
    let mut d = Drafting::new();
    let zero = d.tables.current_layer;
    let walls = Arc::make_mut(&mut d.tables)
        .add_layer(&mut d.seed, "Walls")
        .unwrap();
    let line_h = d
        .add(
            &SpaceId::Model,
            Common::on(walls),
            line([0.0, 0.0], [1.0, 0.0]),
        )
        .unwrap();
    d.tables_mut().layers.remove(zero);
    d.tables_mut().current_layer = Handle(0x9001);
    // The next handle given out is one in use.
    d.seed = crate::handle::HandleSeed::starting_at(line_h);

    let fixed = audit(&mut d, true);
    assert_eq!(fixed.count(Defect::HandleSeed), 1);
    assert_eq!(fixed.count(Defect::MissingLayerZero), 1);
    assert_eq!(fixed.count(Defect::MissingCurrent), 1);
    let zero = d.tables.layers.by_name("0").expect("layer 0 made again");
    assert_eq!(d.tables.current_layer, zero.handle);
    assert!(d.tables.linetypes.contains(zero.linetype));
    assert!(d.handles().iter().all(|h| *h < d.seed.peek()));
    assert_eq!(d.model.get(line_h).unwrap().common.layer, walls);
    assert_eq!(audit(&mut d, true).total(), 0);
}

#[test]
fn invalid_geometry_is_told_from_sound_geometry() {
    assert!(invalid_geometry(&line([f64::INFINITY, 0.0], [0.0, 0.0])));
    assert!(
        !invalid_geometry(&line([0.0, 0.0], [0.0, 0.0])),
        "zero length is Purge's"
    );
    assert!(invalid_geometry(&EntityKind::Circle(
        crate::entity::Circle {
            center: [0.0, 0.0],
            radius: -1.0,
        }
    )));
    assert!(invalid_geometry(&EntityKind::Polyline(
        crate::entity::Polyline {
            vertices: Vec::new(),
            closed: false,
            width: 0.0,
            linetype_gen: false,
            curve: None,
        }
    )));
    let mut flat = reference(Handle(1));
    if let EntityKind::Insert(i) = &mut flat {
        i.scale = [0.0, 1.0];
    }
    assert!(invalid_geometry(&flat));
    assert!(!invalid_geometry(&reference(Handle(1))));
}
