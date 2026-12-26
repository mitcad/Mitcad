// SPDX-License-Identifier: MIT
//! Make Unique of an occurrence that analyses, annotations, comments,
//! decals, selection sets, print plates, contact sets, point clouds,
//! explode views, Isolate and drawings lead into (mitcad#6505), with the
//! mock kernel. A sub-assembly of a post and a rail is placed twice, and
//! each store has one item through each placement. With the second
//! placement made unique, the items through it name the copy's parts,
//! bodies, faces and edges and show what they showed; those through the
//! first one are as they were. So do the depth of a drawing's local section
//! and the edges projected into a view's sketch (mitcad#6651).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentCopy, Document};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn add(doc: &mut Doc, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn new_box(corner: [f64; 2], size: [f64; 3]) -> Value {
    json!({"type": "box", "plane": "xy", "corner": corner, "length": size[0], "width": size[1],
           "height": size[2], "operation": "new_body"})
}

fn body(feature: FeatureUid) -> BodyUid {
    BodyUid::new(feature, 0)
}

/// The face `role` of a box, on its own body.
fn face(of: FeatureUid, role: &str) -> Value {
    json!({"body": body(of), "face": format!("{of}:{role}")})
}

/// The edge between two sides of a box, on its own body.
fn edge(of: FeatureUid, a: &str, b: &str) -> Value {
    json!({"body": body(of), "edge": format!("E{{{of}:{a}|{of}:{b}}}")})
}

/// `pick` seen at the occurrence path `at`.
fn at(mut pick: Value, at: &str) -> Value {
    pick["occurrence"] = json!(at);
    pick
}

/// `value` with every feature and occurrence the copy has renamed to its
/// copy.
fn renamed(value: &Value, copy: &ComponentCopy) -> Value {
    let features = copy.features.iter();
    let names: BTreeMap<String, String> = features
        .map(|(of, to)| (of.to_string(), to.to_string()))
        .chain(
            copy.occurrences
                .iter()
                .map(|(of, to)| (of.to_string(), to.to_string())),
        )
        .collect();
    let mut out = String::new();
    let mut word = String::new();
    for c in value.to_string().chars().chain([' ']) {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        out.push_str(names.get(&word).unwrap_or(&word));
        word.clear();
        out.push(c);
    }
    serde_json::from_str(&out).unwrap()
}

/// A post and a rail in `Sub`, with where its placements lead to them.
struct Rig {
    doc: Doc,
    /// The sub-assembly's placements, the second (if any) 1000 along y.
    places: Vec<OccurrenceUid>,
    post: (OccurrenceUid, FeatureUid),
    rail: (OccurrenceUid, FeatureUid),
}

fn rig(placements: usize) -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_face_outlines.set(true);
    kernel.measures_selections.set(true);
    kernel.lists_geometry.set(true);
    let (sub, first) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let mut part = |name: &str, x: f64, made: Value| {
        doc.activate_component(sub).unwrap();
        let placed = Transform::translation([x, 0.0, 0.0]);
        let (_, occurrence) = doc.create_component(Some(name), placed, true).unwrap();
        (occurrence, add(&mut doc, made))
    };
    let post = part("Post", 100.0, new_box([0.0, 0.0], [40.0, 40.0, 500.0]));
    let rail = part("Rail", 140.0, new_box([0.0, 5.0], [420.0, 30.0, 30.0]));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let mut places = vec![first];
    for n in 1..placements {
        let placed = Transform::translation([0.0, 1000.0 * n as f64, 0.0]);
        places.push(doc.copy_occurrence(first, Some(placed)).unwrap());
    }
    Rig {
        doc,
        places,
        post,
        rail,
    }
}

impl Rig {
    /// Where the post and the rail are seen through a placement.
    fn seen(&self, placement: usize) -> [String; 2] {
        let sub = self.places[placement];
        [self.post.0, self.rail.0].map(|part| format!("{sub}/{part}"))
    }

    fn stored(&self) -> Value {
        serde_json::from_str(&self.doc.to_json()).unwrap()
    }
}

/// A 24-bit BMP file of 4 x 2 grey pixels, base64.
fn bmp_data() -> String {
    let (width, height, pixels) = (4u32, 2u32, 24u32);
    let mut bytes = b"BM".to_vec();
    bytes.extend_from_slice(&(54 + pixels).to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 24, 0]);
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&pixels.to_le_bytes());
    bytes.extend_from_slice(&4000u32.to_le_bytes());
    bytes.extend_from_slice(&4000u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 8]);
    bytes.resize(bytes.len() + pixels as usize, 0x80);
    mitcad_model::internal::base64::encode(&bytes)
}

/// The given fields of each item of a query's list.
fn fields(items: &Value, names: &[&str]) -> Vec<Value> {
    list(items)
        .iter()
        .map(|item| names.iter().map(|name| item[*name].clone()).collect())
        .collect()
}

/// The annotations of the first drawing's sheet.
fn drawn(doc: &Doc) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["annotations"].clone()
}

#[test]
fn what_leads_into_a_placement_made_unique_shows_what_it_showed() {
    let mut rig = rig(2);
    let (post, rail) = (rig.post.1, rig.rail.1);
    // One of each through the second placement, then through the first.
    let order = [1, 0];
    for placement in order {
        let [on_post, on_rail] = rig.seen(placement);
        run(
            &mut rig.doc,
            json!({"cmd": "add_analysis", "def": {"type": "section", "plane": face(post, "top"),
                   "occurrence": on_post, "offset": -5}}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "add_annotation", "kind": "distance",
                   "a": at(face(post, "bottom"), &on_post),
                   "b": at(face(post, "top"), &on_post)}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "insert_decal", "data": bmp_data(), "face": face(post, "top"),
                   "occurrence": on_post, "center": [5, 5], "width": 4}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "add_selection_set", "members": [
                {"body": body(post), "occurrence": on_post},
                {"occurrence": on_rail},
                {"feature": rail, "occurrence": on_rail}]}),
        );
    }
    // The post's width in a top view of the design, dimensioned at each
    // placement.
    run(&mut rig.doc, json!({"cmd": "add_drawing", "size": "A3"}));
    run(
        &mut rig.doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:10"}),
    );
    for placement in order {
        let [on_post, _] = rig.seen(placement);
        run(
            &mut rig.doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
                   "along": "horizontal",
                   "picks": [at(edge(post, "side3", "top"), &on_post),
                             at(edge(post, "side1", "top"), &on_post)]}),
        );
    }

    let shown = |doc: &Doc| {
        let sections = query(doc, json!({"query": "analyses"}));
        let annotations = query(doc, json!({"query": "annotations"}));
        let decals = query(doc, json!({"query": "decals"}));
        let sets = query(doc, json!({"query": "selection_sets"}));
        let members = list(&sets).iter().map(|set| &set["members"]);
        json!({
            "sections": fields(&sections, &["section", "error"]),
            "annotations": fields(&annotations, &["value", "drawing", "error"]),
            "decals": fields(&decals, &["corners", "error"]),
            "members": members.map(|m| fields(m, &["kind", "active"])).collect::<Vec<_>>(),
            "dimensions": fields(&drawn(doc), &["value", "box", "broken"]),
        })
    };
    let before = shown(&rig.doc);
    for i in 0..2 {
        assert!(before["sections"][i][0].is_object(), "{before}");
        assert_eq!(before["annotations"][i][0], 500.0, "{before}");
        assert_eq!(list(&before["decals"][i][0]).len(), 4, "{before}");
        for member in list(&before["members"][i]) {
            assert_eq!(member[1], true, "{before}");
        }
        let width = before["dimensions"][i][0].as_f64().unwrap();
        assert!((width - 40.0).abs() < 1e-6, "{before}");
        assert_eq!(before["dimensions"][i][2], false, "{before}");
    }
    let picks = |doc: &Doc| fields(&drawn(doc), &["picks"]);
    let stored = |rig: &Rig| {
        let mut file = rig.stored();
        // (Annotations of the oldest form are kept under their old name.)
        let annotations = match file["annotations"].take() {
            Value::Null => file["measurements"].take(),
            found => found,
        };
        BTreeMap::from([
            ("analyses", list(&file["analyses"]).to_vec()),
            ("annotations", list(&annotations).to_vec()),
            ("decals", list(&file["decals"]).to_vec()),
            ("selection sets", list(&file["selection_sets"]).to_vec()),
            ("drawing picks", picks(&rig.doc)),
        ])
    };
    let was = stored(&rig);

    let steps = rig.doc.undo_depth();
    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    assert_eq!(rig.doc.undo_depth(), steps + 1);
    assert_eq!(shown(&rig.doc), before);
    let now = stored(&rig);
    for (store, was) in &was {
        assert_eq!(was.len(), 2, "{store}: {was:?}");
        let through = renamed(&was[0], &copy);
        assert_ne!(through, was[0], "{store}: the item names the occurrence");
        assert_eq!(now[store], [through, was[1].clone()], "{store}");
    }

    rig.doc.undo().unwrap();
    assert_eq!(stored(&rig), was);
    assert_eq!(shown(&rig.doc), before);
}

#[test]
fn the_other_stores_beside_the_timeline_follow_too() {
    let mut rig = rig(2);
    let (post, rail) = (rig.post.1, rig.rail.1);
    run(&mut rig.doc, json!({"cmd": "add_print_plate"}));
    let post_component = rig.doc.body_component(body(post)).unwrap();
    for placement in [1, 0] {
        let [on_post, on_rail] = rig.seen(placement);
        for def in [
            json!({"type": "minimum_distance", "first": [at(face(post, "top"), &on_post)],
                   "second": [{"occurrence": on_rail}]}),
            json!({"type": "interference", "bodies": [
                {"body": body(post), "occurrence": on_post},
                {"body": body(rail), "occurrence": on_rail}]}),
            json!({"type": "curvature_comb",
                   "curves": [at(edge(post, "side0", "top"), &on_post)]}),
        ] {
            run(&mut rig.doc, json!({"cmd": "add_analysis", "def": def}));
        }
        run(
            &mut rig.doc,
            json!({"cmd": "add_comment", "text": "Sand this side",
                   "target": at(face(post, "side0"), &on_post)}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "add_contact_set", "occurrences": [on_post, on_rail]}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "insert_point_cloud", "data": "MSAyIDMK", "file_name": "scan.xyz",
                   "occurrence": on_post}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "add_explode_view", "steps": [
                {"occurrences": [on_rail], "distance": 40,
                 "direction": {"occurrence": on_post, "geometry": edge(post, "side0", "top")}}]}),
        );
    }
    // A free point in the post, in its component's coordinates.
    let [on_second_post, _] = rig.seen(1);
    run(
        &mut rig.doc,
        json!({"cmd": "add_comment", "text": "Drill here", "target": {
            "at": [20, 20, 100], "component": post_component, "occurrence": on_second_post}}),
    );
    let places = [rig.seen(1), rig.seen(0)];
    let posts = places
        .each_ref()
        .map(|[post, _]| json!({"occurrence": post}));
    run(
        &mut rig.doc,
        json!({"cmd": "place_on_plate", "plate": "plate1", "items": posts}),
    );
    let isolated = places
        .each_ref()
        .map(|[post_at, _]| json!({"body": body(post), "occurrence": post_at}));
    run(
        &mut rig.doc,
        json!({"cmd": "set_isolation", "items": isolated}),
    );

    let halves = |list_of: &Value| -> [Vec<Value>; 2] {
        let items = list(list_of);
        assert!(
            !items.is_empty() && items.len().is_multiple_of(2),
            "{list_of}"
        );
        let (through, rest) = items.split_at(items.len() / 2);
        [through.to_vec(), rest.to_vec()]
    };
    let was = rig.stored();
    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    let now = rig.stored();
    for store in ["analyses", "contact_sets", "point_clouds", "explode_views"] {
        let [through, rest] = halves(&was[store]);
        let followed = renamed(&json!(through), &copy);
        assert_ne!(
            followed,
            json!(through),
            "{store}: the items name the occurrence"
        );
        let [now_through, now_rest] = halves(&now[store]);
        assert_eq!(json!(now_through), followed, "{store}");
        assert_eq!(now_rest, rest, "{store}");
    }
    let analyses = query(&rig.doc, json!({"query": "analyses"}));
    for analysis in list(&analyses) {
        assert_eq!(analysis["error"], Value::Null, "{analysis}");
    }

    let comments = |file: &Value| fields(&file["comments"], &["target"]);
    let (targets, kept) = (comments(&now), comments(&was));
    assert_eq!(targets.len(), 3);
    assert_eq!(targets[0], renamed(&kept[0], &copy));
    assert_eq!(targets[1], kept[1]);
    // The free point is in the copy's post now.
    let copied = copy.occurrences[&rig.post.0];
    let point = &targets[2][0];
    let its = rig.doc.assembly().occurrence(copied).unwrap().component;
    assert_ne!(its, post_component);
    assert_eq!(point["component"], json!(its), "{point}");
    let through = format!("{}/{copied}", rig.places[1]);
    assert_eq!(point["occurrence"], json!(through), "{point}");

    // A plate and Isolate keep their items in an order of their own.
    let on_first = &rig.seen(0)[0];
    for (items, body_there) in [
        (&now["print_plates"][0]["items"], false),
        (&now["display"]["isolated"], true),
    ] {
        assert_eq!(list(items).len(), 2, "{items}");
        for (path, of) in [(&through, copy.features[&post]), (on_first, post)] {
            // The file has a plate's path as a list, an isolated item's as
            // text.
            let kept = if body_there {
                json!(path)
            } else {
                json!(path.split('/').collect::<Vec<_>>())
            };
            let item = list(items).iter().find(|i| i["occurrence"] == kept);
            let item = item.unwrap_or_else(|| panic!("{path} in {items}"));
            if body_there {
                assert_eq!(item["body"], json!(body(of)), "{items}");
            }
        }
    }
}

/// The analyses as the design keeps them.
fn analyses(rig: &Rig) -> Vec<Value> {
    list(&rig.stored()["analyses"]).to_vec()
}

#[test]
fn an_analysed_body_follows_the_placement_it_is_read_at() {
    for unique in [0, 1] {
        let mut rig = rig(2);
        let (post, rail) = (rig.post.1, rig.rail.1);
        let [on_post, on_rail] = rig.seen(unique);
        for def in [
            json!({"type": "draft", "bodies": [body(post)], "pull": face(post, "top"),
                   "occurrence": on_post}),
            json!({"type": "zebra", "bodies": [body(post)], "direction": face(post, "side0"),
                   "occurrence": on_post}),
            json!({"type": "accessibility", "bodies": [body(post)],
                   "direction": face(post, "top"), "occurrence": on_post,
                   "obstacles": [{"body": body(rail), "occurrence": on_rail}]}),
            json!({"type": "symmetry", "bodies": [body(post)], "mode": "faces",
                   "references": [face(post, "side1"), face(post, "side3")],
                   "occurrences": [on_post, on_post]}),
        ] {
            run(&mut rig.doc, json!({"cmd": "add_analysis", "def": def}));
        }
        let shown = |doc: &Doc| {
            let analyses = query(doc, json!({"query": "analyses"}));
            fields(&analyses, &["pull_direction", "plane", "error"])
        };
        let (was, before) = (analyses(&rig), shown(&rig.doc));
        let (_, copy) = rig.doc.make_unique(rig.places[unique]).unwrap();
        let wanted: Vec<Value> = was
            .iter()
            .map(|analysis| {
                let mut wanted = renamed(analysis, &copy);
                // The bodies themselves are read where they stand first.
                if unique == 1 {
                    wanted["bodies"] = analysis["bodies"].clone();
                }
                wanted
            })
            .collect();
        assert_eq!(analyses(&rig), wanted, "placement {unique} made unique");
        assert_eq!(shown(&rig.doc), before, "placement {unique} made unique");
    }
}

#[test]
fn a_body_named_at_every_placement_is_named_with_its_copy() {
    let mut rig = rig(2);
    let (post, rail) = (rig.post.1, rig.rail.1);
    for def in [
        json!({"type": "interference", "bodies": [body(post), body(rail)]}),
        json!({"type": "accessibility", "bodies": [body(post)],
               "obstacles": [{"body": body(rail)}]}),
    ] {
        run(&mut rig.doc, json!({"cmd": "add_analysis", "def": def}));
    }
    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    let [new_post, new_rail] = [post, rail].map(|of| body(copy.features[&of]));
    let now = analyses(&rig);
    assert_eq!(
        now[0]["bodies"],
        json!([body(post), new_post, body(rail), new_rail])
    );
    assert_eq!(now[1]["bodies"], json!([body(post)]));
    assert_eq!(
        now[1]["obstacles"],
        json!([{"body": body(rail)}, {"body": new_rail}])
    );
}

#[test]
fn a_face_of_the_only_placement_is_found_without_a_path() {
    let mut rig = rig(1);
    let post = rig.post.1;
    let section = json!({"type": "section", "plane": face(post, "top")});
    run(&mut rig.doc, json!({"cmd": "add_analysis", "def": section}));
    let before = query(&rig.doc, json!({"query": "analyses"}))[0]["section"].clone();
    assert!(before.is_object(), "{before}");
    let (_, copy) = rig.doc.make_unique(rig.places[0]).unwrap();
    let copied = copy.features[&post];
    assert_eq!(analyses(&rig)[0]["plane"], face(copied, "top"));
    let after = query(&rig.doc, json!({"query": "analyses"}))[0]["section"].clone();
    assert_eq!(after, before);
}

#[test]
fn a_face_brought_into_an_outer_body_is_named_as_the_body_has_it() {
    let mut rig = rig(2);
    rig.doc.kernel().copies_by_bounds.set(true);
    let rail = rig.rail.1;
    // A beam of the root joined with the rail of each placement.
    let beams = [1, 0].map(|placement| {
        let [_, on_rail] = rig.seen(placement);
        let beam = add(&mut rig.doc, new_box([500.0, 0.0], [400.0, 40.0, 40.0]));
        let tool = body(rail);
        add(
            &mut rig.doc,
            json!({"type": "combine", "target": body(beam), "tools": [tool], "operation": "join",
                   "keep_tools": true,
                   "tool_links": {tool.to_string(): {"source": on_rail}}}),
        );
        beam
    });
    let brought = |beam: FeatureUid, rail: FeatureUid| json!({"body": body(beam), "face": format!("{rail}:top")});
    for beam in beams {
        let section = json!({"type": "section", "plane": brought(beam, rail)});
        run(&mut rig.doc, json!({"cmd": "add_analysis", "def": section}));
    }
    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    let now = analyses(&rig);
    assert_eq!(now[0]["plane"], brought(beams[0], copy.features[&rail]));
    assert_eq!(now[1]["plane"], brought(beams[1], rail));
    let shown = query(&rig.doc, json!({"query": "analyses"}));
    for section in list(&shown) {
        assert_eq!(section["error"], Value::Null, "{section}");
    }
}

/// What a local section's depth is measured to and the edges projected into
/// a view's parametric sketch (mitcad#6651), one of each on each placement's
/// post.
#[test]
fn section_depths_and_projected_curves_show_what_they_showed() {
    let mut rig = rig(2);
    let post = rig.post.1;
    // The front view, the one to its right, across which the depths are
    // picked, and a top view with a sketch.
    for command in [
        json!({"cmd": "add_drawing", "size": "A3"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [80, 80], "scale": "1:10"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "right"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [340, 200], "scale": "1:10"}),
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 3}),
    ] {
        run(&mut rig.doc, command);
    }
    for (placement, x) in [(1, 65), (0, 85)] {
        let [on_post, _] = rig.seen(placement);
        // The post's upright edge at the back, 40 behind its front.
        run(
            &mut rig.doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
                   "add_local_section": {
                       "boundary": [[x, 75], [x + 10, 75], [x + 10, 85], [x, 85]], "depth": 5,
                       "depth_from": {"view": 2,
                                      "pick": at(edge(post, "side1", "side2"), &on_post)}}}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 3, "sketch": 1,
                   "edits": [{"op": "project",
                              "pick": at(edge(post, "side0", "top"), &on_post)}]}),
        );
    }

    let shown = |doc: &Doc| {
        let drawing = query(doc, json!({"query": "drawing", "drawing": "D1"}));
        let front = &drawing["sheets"][0]["views"][0];
        let sketch = json!({"query": "drawing_sketch", "drawing": "D1", "view": 3, "sketch": 1});
        let sketch = query(doc, sketch);
        json!({
            "warnings": front["warnings"],
            "sketch warnings": sketch["warnings"],
            "projected": fields(&sketch["curves"], &["line"]),
        })
    };
    // Where the front view cuts: along its direction, mm.
    let depths = |doc: &Doc| -> Vec<Option<f64>> {
        let projected = doc.kernel().projected_locals.borrow();
        let last = projected.iter().rev().find(|cuts| !cuts.is_empty());
        last.map_or_else(Vec::new, |cuts| cuts.iter().map(|cut| cut.level).collect())
    };
    let before = shown(&rig.doc);
    assert_eq!(before["warnings"], Value::Null, "{before}");
    assert_eq!(before["sketch warnings"], json!([]), "{before}");
    let projected = list(&before["projected"]);
    assert_eq!(projected.len(), 2, "{before}");
    assert_ne!(projected[0], projected[1], "{before}");
    let cuts = depths(&rig.doc);
    assert_eq!(cuts.len(), 2, "{cuts:?}");
    for (cut, wanted) in cuts.iter().zip([-1040.0, -40.0]) {
        assert!(
            cut.is_some_and(|cut| (cut - wanted).abs() < 1e-6),
            "{cuts:?}"
        );
    }
    let stored = |rig: &Rig| {
        let views = rig.stored()["drawings"][0]["sheets"][0]["views"].clone();
        [
            list(&views[0]["local_sections"]).to_vec(),
            list(&views[2]["sketches"][0]["links"]).to_vec(),
        ]
    };
    let was = stored(&rig);

    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    assert_eq!(shown(&rig.doc), before);
    assert_eq!(depths(&rig.doc), cuts);
    for (now, was) in stored(&rig).iter().zip(&was) {
        assert_eq!(was.len(), 2, "{was:?}");
        let through = renamed(&was[0], &copy);
        assert_ne!(through, was[0], "the reference names the occurrence");
        assert_eq!(*now, [through, was[1].clone()]);
    }

    rig.doc.undo().unwrap();
    assert_eq!(stored(&rig), was);
    assert_eq!(shown(&rig.doc), before);
}
