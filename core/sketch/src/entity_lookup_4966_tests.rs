// SPDX-License-Identifier: MIT
//! A sketch's entity looked up by its id (mitcad#4966, after mitcad#4885,
//! GitHub mitcad/Mitcad#1285): Insert DXF makes each polyline segment a
//! line of its own, so a detailed drawing is tens of thousands of points
//! and lines, and the `sketch` query looked up an entity for each segment
//! of each region by going through all of them. `SketchDef::entity` halves
//! the entities, which are in the order of their ids as made, and still
//! finds an entity of a sketch whose entities are in another order.

use std::time::{Duration, Instant};

use crate::def::SketchDef;
use crate::ids::EntityUid;
use crate::{Entity, EntityKind};

/// A closed polyline of `n` segments as an inserted drawing makes it:
/// point 1, then each line before the point it ends at, ids in order.
fn polyline(n: u32) -> SketchDef {
    let mut def = SketchDef::default();
    let at = |k: u32| {
        let a = f64::from(k) / f64::from(n) * std::f64::consts::TAU;
        [50.0 * a.cos(), 50.0 * a.sin()]
    };
    def.entities.push(Entity::point(EntityUid(1), at(0)));
    for k in 1..n {
        let point = EntityUid(2 * k + 1);
        def.entities.push(Entity::new(
            EntityUid(2 * k),
            EntityKind::Line {
                start: EntityUid(2 * k - 1),
                end: point,
                centerline: false,
            },
        ));
        def.entities.push(Entity::point(point, at(k)));
    }
    def
}

#[test]
fn every_entity_is_found_by_its_id() {
    let def = polyline(500);
    for e in &def.entities {
        assert_eq!(def.entity(e.id).map(|f| f.id), Some(e.id));
    }
    assert!(def.entity(EntityUid(0)).is_none());
    assert!(def.entity(EntityUid(5_000)).is_none());
}

/// Entities in another order than their ids (moved, or an older design's)
/// are found all the same, each the one with its id.
#[test]
fn entities_out_of_order_are_found() {
    let mut def = polyline(300);
    def.entities.reverse();
    let last = def.entities.remove(17);
    def.entities.insert(250, last);
    for e in def.entities.clone() {
        assert_eq!(def.entity(e.id).map(|f| f.id), Some(e.id));
        assert_eq!(def.entity(e.id).map(|f| f.kind.clone()), Some(e.kind));
    }
    assert!(def.entity(EntityUid(10_000)).is_none());
}

#[test]
fn an_entity_is_changed_through_its_id() {
    let mut def = polyline(200);
    def.entity_mut(EntityUid(201)).unwrap().construction = true;
    assert!(def.entity(EntityUid(201)).unwrap().construction);
    assert_eq!(def.entities.iter().filter(|e| e.construction).count(), 1);
    def.entities.swap(3, 300);
    def.entity_mut(EntityUid(4)).unwrap().reference = true;
    assert!(def.entity(EntityUid(4)).unwrap().reference);
    assert_eq!(def.entities.iter().filter(|e| e.reference).count(), 1);
}

/// A guard against a lookup going through every entity again: one lookup
/// per entity of a drawing of 100 000 segments (about 4 times the reported
/// one) was some 10^10 steps; the limits leave room for a loaded machine.
#[test]
fn a_lookup_per_entity_of_a_dense_drawing_is_fast() {
    let def = polyline(100_000);
    let limit = if cfg!(debug_assertions) {
        Duration::from_secs(10)
    } else {
        Duration::from_secs(2)
    };
    let start = Instant::now();
    let found = def
        .entities
        .iter()
        .filter(|e| def.entity(e.id).is_some_and(|f| f.id == e.id))
        .count();
    let time = start.elapsed();
    assert_eq!(found, def.entities.len());
    mitcad_test_time::assert_within("200 000 lookups", time, limit);
}
