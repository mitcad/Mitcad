// SPDX-License-Identifier: MIT
//! A mount on a face copied, patterned and taken apart (mitcad#7709):
//!
//! - separating it keeps its features, and the assembly's cuts go on
//!   machining the plate;
//! - Bring the Holes Along moves holes read before the component was moved;
//! - a copy is mounted on the face anew, and a pasted unit's mount follows
//!   and cuts the pasted plate;
//! - a Circular Pattern, a Mirror and a Pattern on Path put their copies on
//!   the face;
//! - the preview of Count names the copy that does not fit.

use super::*;

use std::f64::consts::TAU;

use mitcad_model::features::FeatureDef;

#[test]
fn separated_it_keeps_its_features_and_the_plate_its_cuts() {
    let mut r = rig(5.5);
    r.place_again();
    let answer = r.mount(40.0, 30.0, json!({}));
    let count = r.doc.state().features.len();
    command(
        &mut r.doc,
        json!({"cmd": "build_mount_dissolve", "component": r.bracket.to_string()}),
    )
    .unwrap();
    all_ok(&r.doc);
    let bracket = r.doc.assembly().component(r.bracket).unwrap();
    assert!(bracket.build.is_none(), "the record is gone");
    assert_eq!(r.doc.state().features.len(), count, "every feature stays");
    assert!(r.bracket_at([40.0, 30.0, 10.0]));
    let cuts = |r: &Rig| {
        r.doc
            .machined_occurrences()
            .at(&[r.at])
            .map(|m| m.cuts.clone())
    };
    assert_eq!(cuts(&r), Some(uids(&answer["holes"])));
    // They still follow the component on the face.
    r.set_height(14.0);
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &at_height(Rig::spots(40.0, 30.0, 0.0), 14.0)
    ));
    assert_eq!(cuts(&r), Some(uids(&answer["holes"])));
}

#[test]
fn bring_the_holes_along_moves_holes_read_before_the_component_was_moved() {
    // Holes of the plate, then holes of the assembly.
    for twice in [false, true] {
        let mut r = rig(5.5);
        if twice {
            r.place_again();
        }
        let answer = r.mount(40.0, 30.0, json!({}));
        let joint: FeatureUid = answer["joint"].as_str().unwrap().parse().unwrap();
        let stale = |r: &Rig| {
            query(&r.doc, json!({"query": "build_mounts"}))["mounts"][0]["out_of_date"].clone()
        };
        // A point read before the joint places the component.
        let at = query(
            &r.doc,
            json!({"query": "feature", "uid": joint.to_string()}),
        )["index"]
            .clone();
        command(
            &mut r.doc,
            json!({"cmd": "reorder_feature", "uid": answer["points"][0], "index": at}),
        )
        .unwrap();
        assert_eq!(stale(&r), false, "twice: {twice}");
        let mut moved = feature_def(&r.doc, joint);
        moved["place"]["distance2"] = json!(70);
        r.doc.edit_feature(joint, &def(moved)).unwrap();
        assert_eq!(stale(&r), true, "twice: {twice}");
        command(
            &mut r.doc,
            json!({"cmd": "build_mount_refresh", "component": r.bracket.to_string()}),
        )
        .unwrap();
        all_ok(&r.doc);
        assert_eq!(stale(&r), false, "twice: {twice}");
        assert!(at_spots(
            &r.doc,
            &answer["points"],
            &Rig::spots(70.0, 30.0, 0.0)
        ));
    }
}

#[test]
fn a_copy_is_mounted_beside_it_and_a_pasted_unit_machines_its_own_plate() {
    let mut r = rig(5.5);
    r.mount(40.0, 30.0, json!({}));
    let answer = r.mount(80.0, 50.0, json!({"copy": true}));
    let copy = component(&answer);
    assert_ne!(copy, r.bracket, "{answer}");
    assert!(r.bracket_at([40.0, 30.0, 10.0]), "the first stays");
    for (mounted, x, y) in [(r.bracket, 40.0, 30.0), (copy, 80.0, 50.0)] {
        assert!(at_spots(
            &r.doc,
            &points_of(&r.doc, mounted),
            &Rig::spots(x, y, 0.0)
        ));
    }

    // A unit with a plate placed twice and a clip on the first, pasted as a
    // component of its own.
    let mut r = rig(5.5);
    let (unit, base_at) = unit(&mut r.doc);
    let unit_at = r.doc.assembly().occurrences_of(unit).next().unwrap().uid;
    let pasted = command(
        &mut r.doc,
        json!({"cmd": "paste_new", "occurrence": unit_at.to_string()}),
    )
    .unwrap();
    all_ok(&r.doc);
    let (made, made_at) = (component(&pasted), occurrence(&pasted));
    // Of all that is placed in the copy one plate is machined, by the
    // copy's own four cuts.
    let machined = |r: &Rig| -> Vec<(OccurrenceUid, Vec<FeatureUid>)> {
        r.doc
            .assembly()
            .children(made)
            .filter_map(|o| {
                let there = r.doc.machined_occurrences().at(&[made_at, o.uid])?;
                Some((o.uid, there.cuts.clone()))
            })
            .collect()
    };
    let found = machined(&r);
    assert_eq!(found.len(), 1, "{found:?}");
    let (plate_at, cuts) = found[0].clone();
    assert_eq!(cuts.len(), 4);
    for cut in &cuts {
        assert_eq!(r.doc.feature(*cut).unwrap().component, made);
    }
    let first = |r: &Rig| {
        r.doc
            .machined_occurrences()
            .at(&[unit_at, base_at])
            .map(|m| m.cuts.len())
    };
    assert_eq!(first(&r), Some(4), "the unit copied keeps its own");
    // Its plate made higher takes the copy's clip and cuts along, and
    // leaves the unit copied as it is.
    let plate = r.doc.assembly().occurrence(plate_at).unwrap().component;
    let solid = r
        .doc
        .features()
        .find(|e| e.component == plate && matches!(e.def, FeatureDef::Box(_)))
        .unwrap()
        .uid;
    let mut higher = feature_def(&r.doc, solid);
    higher["height"] = json!(14);
    r.doc.edit_feature(solid, &def(higher)).unwrap();
    all_ok(&r.doc);
    let points = |r: &Rig, owner: ComponentUid| -> Value {
        r.doc
            .features()
            .filter(|e| e.component == owner)
            .filter(|e| matches!(e.def, FeatureDef::ConstructionPoint(_)))
            .map(|e| json!(e.uid))
            .collect()
    };
    let spots = Rig::spots(40.0, 30.0, 0.0);
    assert!(at_spots(&r.doc, &points(&r, unit), &spots));
    assert!(at_spots(&r.doc, &points(&r, made), &at_height(spots, 14.0)));
    assert_eq!(machined(&r), found);
    assert_eq!(first(&r), Some(4));
}

#[test]
fn a_circular_pattern_a_mirror_and_a_pattern_on_path_land_on_the_face() {
    let patterns = [
        // Half a turn about the plate's middle.
        (
            json!({"type": "circular_pattern",
                   "axis": {"origin": [60, 40, 0], "direction": [0, 0, 1]},
                   "quantity": 2, "angle": TAU}),
            vec![[40.0, 30.0], [80.0, 50.0]],
        ),
        // Across the plane at x = 60.
        (
            json!({"type": "mirror", "plane": {"origin": [60, 0, 0], "normal": [1, 0, 0]}}),
            vec![[40.0, 30.0], [80.0, 30.0]],
        ),
        // Three over 60 mm along x.
        (
            json!({"type": "path_pattern",
                   "path": {"type": "line", "start": [40.0, 30.0, 10.0],
                            "end": [100.0, 30.0, 10.0]},
                   "quantity": 3, "distance": 60, "distance_type": "extent"}),
            vec![[40.0, 30.0], [70.0, 30.0], [100.0, 30.0]],
        ),
    ];
    for (mut pattern, places) in patterns {
        let mut r = rig(5.5);
        r.mount(40.0, 30.0, json!({}));
        pattern["objects"] = json!({"type": "components",
                                    "occurrences": [r.bracket_occurrence().to_string()]});
        let answer = r.edit(json!({"pattern": pattern})).unwrap();
        all_ok(&r.doc);
        let copies = texts(&answer["copies"]);
        assert_eq!(copies.len(), places.len(), "{answer}");
        for (copy, [x, y]) in copies.iter().zip(places) {
            assert!(
                at_spots(
                    &r.doc,
                    &points_of(&r.doc, copy.parse().unwrap()),
                    &Rig::spots(x, y, 0.0)
                ),
                "{copy} at {x}, {y}: {answer}"
            );
        }
    }
}

#[test]
fn the_preview_of_count_names_the_copy_that_does_not_fit() {
    let mut r = rig(5.5);
    r.set_length(300.0);
    let preview = r.preview(40.0, 30.0, json!({"repeat": {"count": 6, "distance": 50}}));
    // The first and four copies are on the plate, the sixth past its end.
    assert!(preview["blocked"].is_null(), "{preview}");
    let copies = preview["copies"].as_array().unwrap();
    assert_eq!(copies.len(), 5, "{preview}");
    for copy in &copies[..4] {
        assert!(copy["blocked"].is_null(), "{preview}");
    }
    assert!(
        copies[4]["blocked"]
            .as_str()
            .unwrap()
            .contains("past the edge of the face"),
        "{preview}"
    );
}
