// SPDX-License-Identifier: MIT
//! Offset's joins through the sketch's own Coincident constraints
//! (mitcad#3832, GitHub mitcad/Mitcad#1336): an active Coincident between
//! ends of two curves that keep a point each joins them for Offset, with
//! the joins of linked projections; ends at the same place without one, an
//! inactive one, the two ends of one curve and a point that ends no curve
//! stay apart.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::P2;
use crate::ids::{EntityUid, FeatureUid};
use crate::offset_joins::with_coincident_joins;
use crate::parameters::Parameters;
use crate::{ConstraintKind, EntityKind, OffsetPointAliases, Ref};

fn line(edit: &mut SketchEdit, a: P2, b: P2) -> (EntityUid, EntityUid) {
    let (start, end) = (edit.add_point(a), edit.add_point(b));
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    (start, end)
}

fn coincident(a: EntityUid, b: EntityUid) -> ConstraintKind {
    ConstraintKind::Coincident {
        point: Ref::Point(a),
        entity: Ref::Point(b),
    }
}

/// Where Offset takes a point to be.
fn joined(aliases: &OffsetPointAliases, p: EntityUid) -> EntityUid {
    aliases.get(&p).copied().unwrap_or(p)
}

#[test]
fn an_active_coincident_between_two_curves_ends_joins_them() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (_, a) = line(&mut edit, [0.0, 0.0], [20.0, 0.0]);
    let (b, _) = line(&mut edit, [20.0, 0.0], [30.0, 10.0]);
    // Pushed as a constraint, as it stays at a projected end.
    edit.add_constraint(coincident(a, b));
    let aliases = with_coincident_joins(&edit.def, OffsetPointAliases::new());
    assert_eq!(joined(&aliases, a), joined(&aliases, b));
    assert_eq!(aliases.len(), 1, "{aliases:?}");
}

#[test]
fn ends_at_one_place_without_an_active_coincident_stay_apart() {
    for constrained in [false, true] {
        let mut params = Parameters::default();
        let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        let (_, a) = line(&mut edit, [0.0, 0.0], [20.0, 0.0]);
        let (b, _) = line(&mut edit, [20.0, 0.0], [30.0, 10.0]);
        if constrained {
            let k = edit.add_constraint(coincident(a, b));
            let c = edit.def.constraints.iter_mut().find(|c| c.id == k);
            c.unwrap().active = false;
        }
        let aliases = with_coincident_joins(&edit.def, OffsetPointAliases::new());
        assert!(aliases.is_empty(), "{aliases:?}");
    }
}

#[test]
fn a_curve_s_own_ends_and_a_lone_point_are_no_join() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (start, end) = line(&mut edit, [0.0, 0.0], [20.0, 0.0]);
    let lone = edit.add_point([0.0, 0.0]);
    edit.add_constraint(coincident(start, end));
    edit.add_constraint(coincident(lone, start));
    let aliases = with_coincident_joins(&edit.def, OffsetPointAliases::new());
    assert!(aliases.is_empty(), "{aliases:?}");
}

#[test]
fn a_coincident_extends_a_linked_join_and_every_point_names_one_representative() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    // Two linked curves joined through their source (b names a), and a
    // drawn curve held at b.
    let (_, a) = line(&mut edit, [0.0, 0.0], [20.0, 0.0]);
    let (b, _) = line(&mut edit, [20.0, 0.0], [30.0, 10.0]);
    let (_, d) = line(&mut edit, [20.0, -10.0], [20.0, 0.0]);
    let linked = OffsetPointAliases::from([(b, a)]);
    edit.add_constraint(coincident(d, b));
    let aliases = with_coincident_joins(&edit.def, linked);
    let representative = joined(&aliases, a);
    assert_eq!(joined(&aliases, b), representative);
    assert_eq!(joined(&aliases, d), representative);
    assert!(
        aliases.values().all(|r| !aliases.contains_key(r)),
        "{aliases:?}"
    );
}
