// SPDX-License-Identifier: MIT
//! What a component is mounted on and whose its holes are (mitcad#7709):
//!
//! - a mesh body, a surface body and a face of what the component holds are
//!   refused in words;
//! - a component in a subassembly gets the holes itself, or the assembly's
//!   where it was clicked when the subassembly is placed twice; one in a
//!   linked subassembly gets the assembly's;
//! - the component and its holes go along when an earlier edit moves the
//!   face, and when the mount's joint is edited;
//! - only the body clicked is cut, and rivet nuts lift the component;
//! - a face that is gone and a hole that no longer reaches are shown;
//! - a profile machined in the assembly has its own row in the Cut List.

use super::*;

use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::testing::MockShape;

/// The plate placed once and placed twice: its holes its own, then the
/// assembly's.
const PLACED: [bool; 2] = [false, true];

/// How many cuts of the assembly machine the occurrence at `path`.
fn cuts_at(doc: &Document<MockKernel>, path: &[OccurrenceUid]) -> Option<usize> {
    doc.machined_occurrences().at(path).map(|m| m.cuts.len())
}

#[test]
fn a_mesh_a_surface_body_and_what_the_component_holds_are_refused() {
    let mut r = rig(5.5);
    let mut refused = Vec::new();
    for (history, faces, why) in [("mesh", 1, "is a mesh"), ("sheet", 4, "is a surface body")] {
        let imported = r
            .doc
            .add_base_feature(BaseInput::new(vec![ImportBody {
                name: None,
                color: None,
                shape: MockShape::imported(history, faces),
                face_colors: Vec::new(),
            }]))
            .unwrap();
        let body = imported.bodies[0].uid;
        let face = r.doc.body_shape(body).unwrap().faces[0].clone();
        refused.push((
            json!({"occurrence": ""}),
            json!({"body": body, "face": face}),
            why,
        ));
    }
    // A foot in the bracket itself.
    r.doc.activate_component(r.bracket).unwrap();
    let (_, foot) = r
        .doc
        .create_component(Some("Foot"), Transform::IDENTITY, true)
        .unwrap();
    let solid = plate_box(&mut r.doc);
    r.doc.activate_component(ComponentUid::ROOT).unwrap();
    refused.push((
        json!({"occurrence": format!("{}/{foot}", r.bracket_occurrence())}),
        json!({"body": BodyUid::new(solid, 0), "face": format!("{solid}:top")}),
        "not mounted on itself",
    ));
    let count = r.doc.state().features.len();
    for (mut at, geometry, why) in refused {
        at["geometry"] = geometry;
        at["point"] = json!([5, 5, 10]);
        let fields = r.fields(0.0, 0.0, json!({"at": at}));
        let error = command(&mut r.doc, fields).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
    assert_eq!(r.doc.state().features.len(), count, "nothing changed");
}

#[test]
fn a_component_in_a_subassembly_gets_the_holes_or_the_assembly_where_it_was_clicked() {
    for twice in PLACED {
        let mut r = rig(5.5);
        let (_, unit_at) = r
            .doc
            .create_component(
                Some("Unit"),
                Transform::translation([0.0, 200.0, 0.0]),
                true,
            )
            .unwrap();
        let (base, base_at) = r
            .doc
            .create_component(Some("Base"), Transform::IDENTITY, true)
            .unwrap();
        let solid = plate_box(&mut r.doc);
        r.doc.activate_component(ComponentUid::ROOT).unwrap();
        if twice {
            r.doc
                .copy_occurrence(unit_at, Some(Transform::translation([0.0, 400.0, 0.0])))
                .unwrap();
        }
        let answer = r.mount(
            0.0,
            0.0,
            json!({"at": {"occurrence": format!("{unit_at}/{base_at}"), "point": [40, 230, 10],
                          "geometry": {"body": BodyUid::new(solid, 0),
                                       "face": format!("{solid}:top")}}}),
        );
        assert!(r.bracket_at([40.0, 230.0, 10.0]));
        // In the base's coordinates, or in the assembly's.
        let (owner, up) = if twice {
            (ComponentUid::ROOT, 200.0)
        } else {
            (base, 0.0)
        };
        assert!(at_spots(
            &r.doc,
            &answer["points"],
            &Rig::spots(40.0, 30.0 + up, 0.0)
        ));
        let holes = uids(&answer["holes"]);
        assert_eq!(holes.len(), 4, "{answer}");
        for h in holes {
            assert_eq!(r.doc.feature(h).unwrap().component, owner);
        }
        assert_eq!(
            cuts_at(&r.doc, &[unit_at, base_at]),
            twice.then_some(4),
            "twice: {twice}"
        );
        assert_eq!(r.doc.machined_occurrences().is_empty(), !twice);
    }
}

#[test]
fn it_and_its_holes_go_along_when_an_earlier_edit_moves_the_face() {
    for twice in PLACED {
        let mut r = rig(5.5);
        if twice {
            r.place_again();
        }
        let answer = r.mount(40.0, 30.0, json!({}));
        r.set_height(14.0);
        assert!(r.bracket_at([40.0, 30.0, 14.0]), "twice: {twice}");
        assert!(at_spots(
            &r.doc,
            &answer["points"],
            &at_height(Rig::spots(40.0, 30.0, 0.0), 14.0)
        ));
        assert_eq!(cuts_at(&r.doc, &[r.at]), twice.then_some(4));
    }
}

#[test]
fn holes_in_the_assembly_follow_an_edit_of_the_mounts_joint() {
    let mut r = rig(5.5);
    r.place_again();
    let answer = r.mount(40.0, 30.0, json!({}));
    let joint: FeatureUid = answer["joint"].as_str().unwrap().parse().unwrap();
    let mut edited = feature_def(&r.doc, joint);
    edited["place"]["distance2"] = json!(70);
    r.doc.edit_feature(joint, &def(edited)).unwrap();
    all_ok(&r.doc);
    assert!(r.bracket_at([70.0, 30.0, 10.0]));
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(70.0, 30.0, 0.0)
    ));
    let last = last_hole(&r.doc);
    assert!(last.contains("58") || last.contains("82"), "{last}");
    assert_eq!(cuts_at(&r.doc, &[r.at]), Some(4));
}

#[test]
fn only_the_body_clicked_of_several_is_cut() {
    for twice in PLACED {
        let mut r = rig(5.5);
        r.doc.activate_component(r.plate).unwrap();
        r.doc
            .add_feature(
                &def(json!({"type": "box", "plane": "xy", "corner": [0, 200],
                            "length": 50, "width": 50, "height": 10, "operation": "new_body"})),
                None,
            )
            .unwrap();
        r.doc.activate_component(ComponentUid::ROOT).unwrap();
        if twice {
            r.place_again();
        }
        let clicked = json!(BodyUid::new(r.solid, 0));
        let answer = r.mount(40.0, 30.0, json!({}));
        for h in uids(&answer["holes"]) {
            let d = feature_def(&r.doc, h);
            if twice {
                let bodies = d["cut_scope"]["targets"]["bodies"].as_array().unwrap();
                assert_eq!(bodies.len(), 1, "{d}");
                assert_eq!(bodies[0]["body"], clicked, "{d}");
            } else {
                assert_eq!(d["participants"], json!([clicked]), "{d}");
            }
        }
    }
}

#[test]
fn rivet_nuts_lift_it_off_the_face_by_their_heads() {
    let mut r = rig(5.5);
    r.set_height(2.0);
    let more = json!({"hole": {"kind": "rivet_nut"},
                      "hardware": {"screw": "iso4762", "washer": false}});
    let preview = r.preview(40.0, 30.0, more.clone());
    assert!(close(&preview["lift"], 1.0), "{preview}");
    let answer = r.mount(40.0, 30.0, more);
    // On the heads, 1 mm high; the holes start on the face.
    assert!(r.bracket_at([40.0, 30.0, 3.0]));
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &at_height(Rig::spots(40.0, 30.0, 0.0), 2.0)
    ));
    let holes = uids(&answer["holes"]);
    assert_eq!(holes.len(), 4, "{answer}");
    for h in holes {
        let d = feature_def(&r.doc, h);
        assert_eq!(d["rivet_nut"]["size"], "M5", "{d}");
        assert!(close(&number(&r.doc, &d["diameter"]), 7.0), "{d}");
        assert!(close(&number(&r.doc, &d["extent"]["depth"]), 2.0), "{d}");
    }
    // A rivet nut and a screw in each.
    assert_eq!(
        answer["hardware"].as_array().map(Vec::len),
        Some(8),
        "{answer}"
    );
}

#[test]
fn a_component_in_a_linked_subassembly_is_machined_in_the_assembly() {
    let dir = mitcad_model::testing::unique_temp_dir("7709-linked");
    let mut unit = Document::new(MockKernel::default());
    // Two components: a design of one alone comes in as that component.
    for (name, x) in [("Block", 0.0), ("Foot", 30.0)] {
        let there = Transform {
            translation: [x, 0.0, 0.0],
            ..Transform::IDENTITY
        };
        unit.create_component(Some(name), there, true).unwrap();
        unit.add_feature(
            &def(json!({"type": "box", "plane": "xy", "corner": [0, 0],
                        "length": 10, "width": 10, "height": 10, "operation": "new_body"})),
            None,
        )
        .unwrap();
        unit.activate_component(ComponentUid::ROOT).unwrap();
    }
    std::fs::write(dir.join("unit.mitcad"), unit.to_json()).unwrap();

    let mut doc = design();
    flat_sides(doc.kernel());
    let inserted = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "unit.mitcad", "base": dir}),
    )
    .unwrap();
    let (linked, at) = (component(&inserted), occurrence(&inserted));
    let placed = |name: &str| {
        let assembly = doc.assembly();
        assembly
            .children(linked)
            .find(|o| assembly.component(o.component).unwrap().name == name)
            .map(|o| (o.uid, o.component))
            .unwrap_or_else(|| panic!("{name} is not in the linked component"))
    };
    let ((inner, block), (foot, _)) = (placed("Block"), placed("Foot"));
    let made = bracket(&mut doc, "Clip", 2.0, 1.1);
    let (body, top) = linked_top(&doc, block);
    let mut fields = json!({
        "component": made.to_string(),
        "at": {"occurrence": format!("{at}/{inner}"), "geometry": {"body": body, "face": top},
               "point": [4.0, 5.0, 10.0]},
        "hole": {"kind": "drill", "depth": "through"},
    });
    let mut preview = fields.clone();
    preview["query"] = json!("build_mount_preview");
    let preview = query(&doc, preview);
    assert_eq!(
        preview["holes_note"], "Machined in this assembly; its own design stays as it is.",
        "{preview}"
    );
    fields["cmd"] = json!("build_mount");
    let answer = command(&mut doc, fields).unwrap();
    all_ok(&doc);
    for h in uids(&answer["holes"]) {
        assert_eq!(doc.feature(h).unwrap().component, ComponentUid::ROOT);
    }
    assert_eq!(cuts_at(&doc, &[at, inner]), Some(4));
    assert_eq!(cuts_at(&doc, &[at, foot]), None, "the other is whole");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the timeline says of a feature, and whether it is built.
fn said(doc: &Document<MockKernel>, feature: FeatureUid) -> (bool, String) {
    let timeline = doc.timeline();
    let item = timeline
        .iter()
        .find(|item| item.entry.uid == feature)
        .unwrap();
    (
        item.status.is_some_and(|s| s.is_ok()),
        item.message().unwrap_or_default(),
    )
}

#[test]
fn a_mount_whose_face_is_gone_or_whose_hole_no_longer_reaches_shows_it() {
    // The plate's top is lost by an earlier hole's cut.
    let mut r = rig(5.5);
    r.drill(&[[100.0, 60.0]], 8.0, None);
    let answer = r.mount(40.0, 30.0, json!({}));
    let top: FaceName = format!("{}:top", r.solid).parse().unwrap();
    r.doc.kernel().lose.borrow_mut().push(top);
    command(
        &mut r.doc,
        json!({"cmd": "set_parameter", "name": "PL", "value": 130}),
    )
    .unwrap();
    let joint: FeatureUid = answer["joint"].as_str().unwrap().parse().unwrap();
    let (built, message) = said(&r.doc, joint);
    assert!(!built && !message.is_empty(), "{message}");

    // The assembly's cuts miss the plate they machined.
    let mut r = rig(5.5);
    r.place_again();
    let answer = r.mount(40.0, 30.0, json!({}));
    *r.doc.kernel().touch.borrow_mut() = Some(vec![false]);
    r.set_length(130.0);
    let holes = uids(&answer["holes"]);
    assert_eq!(holes.len(), 4, "{answer}");
    for h in holes {
        let (_, message) = said(&r.doc, h);
        assert!(message.contains("no longer reaches"), "{h}: {message}");
    }
}

#[test]
fn the_cut_list_has_a_row_of_its_own_for_a_profile_machined_in_the_assembly() {
    let mut doc = design();
    flat_sides(doc.kernel());
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    doc.copy_occurrence(
        occurrence(&profile),
        Some(Transform::translation([500.0, 0.0, 0.0])),
    )
    .unwrap();
    let made = bracket(&mut doc, "Bracket", 12.0, 5.5);
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(),
               "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
                      "offset": 100.0, "from": "a"},
               "hole": {"kind": "drill", "depth": "through"}}),
    )
    .unwrap();
    all_ok(&doc);
    assert!(answer["plane"].is_string(), "{answer}");
    let list = query(&doc, json!({"query": "build_cut_list"}));
    let rows = list["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{list}");
    let mut machining: Vec<usize> = Vec::new();
    for row in rows {
        assert_eq!(row["quantity"], 1, "{list}");
        let cuts = row["machining"].as_array().unwrap();
        for cut in cuts {
            assert!(close(&cut["diameter"], 5.5), "{list}");
            assert_eq!(cut["connector"], json!(made), "{list}");
        }
        machining.push(cuts.len());
    }
    machining.sort_unstable();
    assert_eq!(machining, [0, 4], "{list}");
}
