// SPDX-License-Identifier: MIT
//! Projection Link (mitcad#3836, `projection_link.rs`): a projected line
//! of an earlier sketch's curve, its record moved between the linked
//! projections and those with Projection Link off, its entities and ids
//! kept; refusals in words for geometry without a recorded source, a link
//! already as asked and section curves; a deleted entity leaves the
//! remembered record, which goes with its last entity. And
//! [`crate::project::join_existing`]'s `reused`: the curve a projection left
//! out as the same and the points its new curves end on.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::ids::{EntityUid, FeatureUid};
use crate::modify::Item;
use crate::parameters::Parameters;
use crate::{EntityKind, Projection, Ref};

/// A projected line from (0, 0) to (`x`, 0): reference geometry, fixed,
/// listed by a record of `{"sketch": "F1", "curve": "c<curve>"}`, linked
/// or (with `linked` false) with Projection Link off; its line and
/// points.
fn projected_line(
    edit: &mut SketchEdit,
    x: f64,
    curve: u32,
    linked: bool,
    section: bool,
) -> (EntityUid, EntityUid, EntityUid) {
    let start = edit.add_point([0.0, 0.0]);
    let end = edit.add_point([x, 0.0]);
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    for id in [start, end, line] {
        let e = edit.def.entity_mut(id).unwrap();
        e.reference = true;
        e.fixed = true;
    }
    let mut p: Projection = serde_json::from_value(serde_json::json!({
        "source": {"sketch": "F1", "curve": format!("c{curve}")},
        "entities": [],
        "by_geometry": true,
    }))
    .unwrap();
    p.section = section;
    p.entities = vec![Ref::Curve(line), Ref::Point(start), Ref::Point(end)];
    if linked {
        edit.def.projections.push(p);
    } else {
        edit.def.unlinked_projections.push(p);
    }
    (line, start, end)
}

#[test]
fn projection_link_moves_the_record_and_keeps_the_entities() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    let (line, start, end) = projected_line(&mut edit, 60.0, 4, true, false);

    // Off: the record is remembered, the entities stay as they are.
    let off = edit
        .set_projection_link(&[Ref::Curve(line)], false)
        .unwrap();
    assert_eq!(off.projections, 1);
    assert_eq!(
        off.entities,
        vec![Ref::Curve(line), Ref::Point(start), Ref::Point(end)]
    );
    assert!(off.relinked.is_empty());
    assert!(edit.def.projections.is_empty());
    assert_eq!(edit.def.unlinked_projections.len(), 1);
    for id in [line, start, end] {
        let e = edit.def.entity(id).unwrap();
        assert!(e.reference && e.fixed, "{e:?}");
    }
    assert_eq!(edit.def.check_definition(), Ok(()));

    // Off again: refused in words.
    let again = edit
        .set_projection_link(&[Ref::Point(end)], false)
        .unwrap_err();
    assert!(
        again.contains("does not follow its source already"),
        "{again}"
    );

    // On: back among the linked projections, the last one.
    let (other, _, _) = projected_line(&mut edit, 10.0, 7, true, false);
    let on = edit
        .set_projection_link(&[Ref::Point(start)], true)
        .unwrap();
    assert_eq!(on.projections, 1);
    assert_eq!(on.relinked, vec![1]);
    assert_eq!(edit.def.projections.len(), 2);
    assert!(edit.def.projections[1].entities.contains(&Ref::Curve(line)));
    assert!(
        edit.def.projections[0]
            .entities
            .contains(&Ref::Curve(other))
    );
    assert!(edit.def.unlinked_projections.is_empty());
    let already = edit
        .set_projection_link(&[Ref::Curve(line)], true)
        .unwrap_err();
    assert!(already.contains("follows its source already"), "{already}");
}

#[test]
fn projection_link_refuses_without_a_switchable_record() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    // An unlinked projection made without its source remembered.
    let (plain, _, _) = projected_line(&mut edit, 60.0, 4, true, false);
    edit.def.projections.clear();
    let none = edit
        .set_projection_link(&[Ref::Curve(plain)], true)
        .unwrap_err();
    assert!(none.contains("no recorded source"), "{none}");
    let none = edit
        .set_projection_link(&[Ref::Curve(plain)], false)
        .unwrap_err();
    assert!(none.contains("no recorded source"), "{none}");
    // Section curves keep their link.
    let (section, _, _) = projected_line(&mut edit, 30.0, 5, true, true);
    let kept = edit
        .set_projection_link(&[Ref::Curve(section)], false)
        .unwrap_err();
    assert!(kept.contains("not switched here"), "{kept}");
    assert_eq!(edit.def.projections.len(), 1);
    // A missing entity.
    let missing = edit
        .set_projection_link(&[Ref::Curve(EntityUid(999))], false)
        .unwrap_err();
    assert!(missing.contains("does not exist"), "{missing}");
}

#[test]
fn deleting_forgets_the_remembered_record() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    let (line, start, _) = projected_line(&mut edit, 60.0, 4, false, false);
    // The line goes, its points with it: nothing is left to remember.
    edit.remove(&[Item::Entity(Ref::Curve(line))]).unwrap();
    assert!(edit.def.entity(start).is_none());
    assert!(edit.def.unlinked_projections.is_empty());
    assert_eq!(edit.def.check_definition(), Ok(()));
}

#[test]
fn a_projection_reports_what_it_reused() {
    use crate::project::{FRESH, join_existing};
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    let (line, start, end) = projected_line(&mut edit, 60.0, 4, true, false);
    let joinable = crate::project::joinable(&edit.def, Some((None, None)), Some(FeatureUid(1)));
    // The same line again, and a line on from its end: the first is left
    // out as the same, the second ends on the line's end point.
    let fresh_point = |id: u32, at: [f64; 2]| {
        let mut e = crate::Entity::point(EntityUid(FRESH + id), at);
        e.reference = true;
        e.fixed = true;
        e
    };
    let fresh_line = |id: u32, a: u32, b: u32| {
        let mut e = crate::Entity::new(
            EntityUid(FRESH + id),
            EntityKind::Line {
                start: EntityUid(FRESH + a),
                end: EntityUid(FRESH + b),
                centerline: false,
            },
        );
        e.reference = true;
        e.fixed = true;
        e
    };
    let fresh = vec![
        fresh_point(1, [0.0, 0.0]),
        fresh_point(2, [60.0, 0.0]),
        fresh_line(3, 1, 2),
        fresh_point(4, [60.0, 30.0]),
        fresh_line(5, 2, 4),
    ];
    let joined = join_existing(&edit.def, &joinable, fresh, true);
    assert!(joined.reused.contains(&line), "{:?}", joined.reused);
    assert!(joined.reused.contains(&end), "{:?}", joined.reused);
    assert!(joined.reused.contains(&start), "{:?}", joined.reused);
    // What it adds: the second line and its free end only.
    assert_eq!(joined.entities.len(), 2, "{:?}", joined.entities);
}

#[test]
fn a_removed_projection_hands_its_shared_corner_to_the_other() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(3), "Sketch2");
    // A first pick's line, then a second pick's line joined to its end, as
    // Project lists them: the corner only in the first one's record.
    let (first, start, corner) = projected_line(&mut edit, 60.0, 4, true, false);
    let far = edit.add_point([60.0, 40.0]);
    let second = edit.add_curve(EntityKind::Line {
        start: corner,
        end: far,
        centerline: false,
    });
    for id in [far, second] {
        let e = edit.def.entity_mut(id).unwrap();
        e.reference = true;
        e.fixed = true;
    }
    let mut record = edit.def.projections[0].clone();
    record.source =
        serde_json::from_value(serde_json::json!({"sketch": "F1", "curve": "c5"})).unwrap();
    record.entities = vec![Ref::Curve(second), Ref::Point(far)];
    edit.def.projections.push(record);

    // The first pick taken back: its line and free end go, the corner the
    // second line ends on stays and follows with the second pick's record;
    // the first one's record goes.
    edit.remove(&[Item::Entity(Ref::Curve(first))]).unwrap();
    assert!(edit.def.entity(start).is_none());
    assert!(edit.def.entity(corner).is_some());
    assert_eq!(edit.def.projections.len(), 1, "{:?}", edit.def.projections);
    assert_eq!(
        edit.def.projections[0].entities,
        vec![Ref::Curve(second), Ref::Point(far), Ref::Point(corner)]
    );
    assert_eq!(edit.def.check_definition(), Ok(()));

    // A lone projected point whose curve went elsewhere keeps its record:
    // nothing else's curve uses it.
    let (lone, _, lone_end) = projected_line(&mut edit, 10.0, 8, true, false);
    let keeper = edit.add_point([10.0, 5.0]);
    edit.add_curve(EntityKind::Line {
        start: lone_end,
        end: keeper,
        centerline: false,
    });
    edit.remove(&[Item::Entity(Ref::Curve(lone))]).unwrap();
    assert_eq!(edit.def.projections.len(), 2, "{:?}", edit.def.projections);
    assert_eq!(edit.def.projections[1].entities, vec![Ref::Point(lone_end)]);
}
