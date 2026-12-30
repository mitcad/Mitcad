// SPDX-License-Identifier: MIT
//! A component that took a body of the design in, by Create Components from
//! Bodies or by a body transfer, loses its history or is replaced by a link
//! (mitcad#7787), with the mock kernel: the body had the same id in the
//! design, so what read it there before goes on reading the old one, the old
//! one leaves the design where it came from, and what reads the component's
//! body later gets the new one. Discard History is refused where a feature
//! outside made or changed a body that was the component's already. A body
//! that did not come in stays where it is, and what stands on a face it had
//! before it came in follows to the new body's (mitcad#7791). So it is with a
//! component inside another that Flatten or the link takes in (mitcad#7796).
//! A sheet metal body that came in stays, and what names its face without the
//! body stays on it, also where a body joined with it has the face too
//! (mitcad#7873).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::{OccurrencePath, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::test_support::{allow_attachments, extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::topo::{EdgeName, FaceName, TopoName};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn add(doc: &mut Doc, def: Value) -> FeatureUid {
    let answer = run(doc, json!({"cmd": "add_feature", "def": def}));
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A 10 mm cube of the active component with its corner at `x`.
fn cube(doc: &mut Doc, x: f64) -> BodyUid {
    let made = add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [x, 0], "length": 10, "width": 10,
               "height": 10, "operation": "new_body"}),
    );
    BodyUid::new(made, 0)
}

fn all_ok(doc: &Doc) {
    for f in doc.features() {
        let status = doc.status(f.uid);
        assert!(status.is_some_and(|s| s.is_ok()), "{}: {status:?}", f.name);
    }
}

fn stored(doc: &Doc, uid: FeatureUid) -> Value {
    let query = json!({"query": "feature", "uid": uid}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    answer["def"].clone()
}

/// The boxes of all bodies as placed in the design, sorted.
fn boxes(doc: &Doc) -> Vec<String> {
    let mut out: Vec<String> = doc
        .instances()
        .into_iter()
        .map(|i| {
            let shape = doc.body_shape(i.body).unwrap();
            let placed = doc.kernel().transform_shape(shape, &i.transform, None);
            let b = placed.unwrap().bounds.unwrap();
            let r = |p: [f64; 3]| p.map(|v| (v * 1000.0).round() / 1000.0 + 0.0);
            format!("{:?} {:?}", r(b.min), r(b.max))
        })
        .collect();
    out.sort();
    out
}

/// With `inside` the component is in another one, which loses its history with
/// Flatten or is replaced by a link (mitcad#7796).
#[test]
fn what_read_a_body_before_the_component_had_it_keeps_the_old_one() {
    let ways = [(false, false), (true, false), (false, true), (true, true)];
    for (inside, (transferred, replace)) in
        [false, true].into_iter().flat_map(|i| ways.map(|w| (i, w)))
    {
        let case = format!("inside: {inside}, transferred: {transferred}, link: {replace}");
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().data_holds_bounds.set(true);
        let outer = inside.then(|| {
            let place = Transform::translation([0.0, 40.0, 0.0]);
            let outer = doc.create_component(Some("Outer"), place, transferred);
            outer.unwrap()
        });
        // With a body of its own, the component's new base feature stands
        // before all that follows.
        let part = transferred.then(|| {
            let place = Transform::translation([100.0, 0.0, 0.0]);
            let (part, _) = doc.create_component(Some("Part"), place, true).unwrap();
            cube(&mut doc, 50.0);
            doc.activate_component(ComponentUid::ROOT).unwrap();
            part
        });
        let tool = cube(&mut doc, 0.0);
        let [first, second] = [5.0, 200.0].map(|x| cube(&mut doc, x));
        let combine = |target: BodyUid, tool: Value| {
            json!({"type": "combine", "target": target, "operation": "join",
                   "keep_tools": true, "one_body": true, "tools": [tool]})
        };
        let before = add(&mut doc, combine(first, json!(tool)));
        let part = match part {
            Some(part) => {
                doc.transfer_bodies(&[tool], None, part, None, None)
                    .unwrap();
                part
            }
            None => {
                let part = doc.components_from_bodies(&[tool]).unwrap()[0].1;
                if let Some((_, outer_at)) = outer {
                    let part_at = doc.assembly().occurrences_of(part).next().unwrap().uid;
                    doc.reparent_occurrence(&[part_at], &[outer_at]).unwrap();
                }
                part
            }
        };
        assert_eq!(doc.body_component(tool), Some(part), "{case}");
        // The component changes the body.
        doc.activate_component(part).unwrap();
        add(
            &mut doc,
            json!({"type": "move", "bodies": [tool],
                   "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 30}}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let part_at = doc.assembly().occurrences_of(part).next().unwrap().uid;
        let path = outer.iter().map(|(_, at)| *at).chain([part_at]).collect();
        let path = OccurrencePath(path).to_string();
        let after = add(
            &mut doc,
            combine(second, json!({"body": tool, "occurrence": path})),
        );
        all_ok(&doc);
        let placed = boxes(&doc);
        let read = stored(&doc, before);
        let joined = doc.body_shape(first).unwrap().history.clone();

        let holder = outer.map_or(part, |(outer, _)| outer);
        take_history(&mut doc, holder, replace);

        all_ok(&doc);
        assert_eq!(doc.assembly().exists(part), !inside, "{case}");
        assert_eq!(boxes(&doc), placed, "{case}");
        assert_eq!(stored(&doc, before), read, "{case}");
        assert_eq!(doc.body_shape(first).unwrap().history, joined, "{case}");
        assert!(doc.body_shape(tool).is_none(), "{case}: the old body stays");
        let new = stored(&doc, after)["tools"][0]["body"].clone();
        let new: BodyUid = new.as_str().unwrap().parse().unwrap();
        assert_ne!(new, tool, "{case}");
        assert_eq!(doc.body_component(new), Some(holder), "{case}");
    }
}

/// A part that an operation of the design made as a new component, moved into
/// another one: the operation goes with it (mitcad#7796).
#[test]
fn an_operation_outside_that_made_a_part_inside_goes_with_it() {
    for replace in [false, true] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().data_holds_bounds.set(true);
        let place = Transform::translation([0.0, 40.0, 0.0]);
        let (outer, outer_at) = doc.create_component(Some("Outer"), place, false).unwrap();
        let made = add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
                   "height": 10, "operation": "new_component"}),
        );
        let part = doc.assembly().created_by(made).unwrap();
        let part_at = doc.assembly().occurrences_of(part).next().unwrap().uid;
        doc.reparent_occurrence(&[part_at], &[outer_at]).unwrap();
        all_ok(&doc);
        let placed = boxes(&doc);
        assert_eq!(placed.len(), 1);

        take_history(&mut doc, outer, replace);

        all_ok(&doc);
        assert_eq!(boxes(&doc), placed, "replaced by a link: {replace}");
        assert!(doc.feature(made).is_none() && !doc.assembly().exists(part));
        assert_eq!(doc.component_bodies(outer).len(), 1);
    }
}

/// A body that a cut of the design made in the component, and one of the
/// component that was in the design for a while and changed there: what the
/// component does with it later cuts off nothing, so its history stays.
#[test]
fn a_body_that_was_the_components_before_a_change_outside_is_refused() {
    for made_by_cut in [true, false] {
        let mut doc = Document::new(MockKernel::default());
        let (part, part_at) = doc
            .create_component(Some("Part"), Transform::IDENTITY, true)
            .unwrap();
        let own = cube(&mut doc, 0.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let moved = |body: BodyUid| {
            json!({"type": "move", "bodies": [body],
                   "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 30}})
        };
        if made_by_cut {
            let tool = cube(&mut doc, 3.0);
            doc.kernel().split.set(Some(2));
            add(
                &mut doc,
                json!({"type": "combine", "tools": [tool], "operation": "cut",
                       "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                                     "targets": {"type": "explicit", "included": [
                                         {"component": part, "occurrence": part_at}]}}}),
            );
            let pieces = doc.component_bodies(part);
            assert_eq!(pieces.len(), 2, "{pieces:?}");
            let piece = *pieces.iter().find(|b| **b != own).unwrap();
            doc.activate_component(part).unwrap();
            add(&mut doc, json!({"type": "remove_body", "bodies": [own]}));
            add(&mut doc, moved(piece));
        } else {
            doc.transfer_bodies(&[own], None, ComponentUid::ROOT, None, None)
                .unwrap();
            add(&mut doc, moved(own));
            doc.transfer_bodies(&[own], None, part, None, None).unwrap();
        }
        all_ok(&doc);
        let before = doc.to_json();
        let discard = json!({"cmd": "discard_history", "component": "Part"});
        let refused = doc.command(&discard.to_string());
        let refused = refused.expect_err("a change outside").to_string();
        assert!(
            refused.contains("features of other components change bodies"),
            "made by a cut: {made_by_cut}: {refused}"
        );
        assert_eq!(doc.to_json(), before);
    }
}

/// Replaces the component by a link to a design of its own, which holds as
/// many bodies as the component shows, or discards its history, with Flatten
/// when components are placed in it.
fn take_history(doc: &mut Doc, part: ComponentUid, replace: bool) {
    let name = doc.assembly().name(part);
    if !replace {
        let flatten = doc.assembly().children(part).next().is_some();
        run(
            doc,
            json!({"cmd": "discard_history", "component": name, "flatten": flatten}),
        );
        return;
    }
    let dir = unique_temp_dir("7791-replace");
    let path = dir.join("Part.mitcad");
    run(
        doc,
        json!({"cmd": "save_component_as_design", "component": name, "path": path,
               "base": dir, "replace": true}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut file = Document::from_json(&text, MockKernel::default()).unwrap();
    file.recompute();
    assert_eq!(file.instances().len(), doc.component_bodies(part).len());
    remove_temp(&dir);
}

/// A body transfer, or a Create Components from Bodies, that is suppressed or
/// after the timeline marker brought no body in: the body stays where it is,
/// and the component's own design does not get it either (mitcad#7791).
#[test]
fn a_body_that_did_not_come_in_stays_in_the_design() {
    for (transferred, rolled_back, replace) in [
        (true, false, false),
        (true, true, false),
        (true, false, true),
        (false, false, false),
        (false, false, true),
    ] {
        let case = format!("{transferred} {rolled_back} {replace}");
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().data_holds_bounds.set(true);
        let body = cube(&mut doc, 0.0);
        let (part, by) = if transferred {
            let place = Transform::translation([100.0, 0.0, 0.0]);
            let (part, _) = doc.create_component(Some("Part"), place, true).unwrap();
            cube(&mut doc, 50.0);
            let moved = doc.transfer_bodies(&[body], None, part, None, None);
            (part, moved.unwrap().uid)
        } else {
            let (made, part) = doc.components_from_bodies(&[body]).unwrap().remove(0);
            doc.activate_component(part).unwrap();
            cube(&mut doc, 50.0);
            (part, made.uid)
        };
        doc.activate_component(ComponentUid::ROOT).unwrap();
        assert_eq!(doc.body_component(body), Some(part), "{case}");
        if rolled_back {
            let last = doc.features().count() - 1;
            doc.set_marker(last).unwrap();
        } else {
            doc.set_suppressed(by, true).unwrap();
        }
        assert_eq!(doc.body_component(body), Some(ComponentUid::ROOT), "{case}");
        let placed = boxes(&doc);
        assert_eq!(placed.len(), 2, "{case}");

        take_history(&mut doc, part, replace);

        let end = doc.features().count();
        doc.set_marker(end).unwrap();
        all_ok(&doc);
        assert_eq!(boxes(&doc), placed, "{case}");
        assert_eq!(doc.body_component(body), Some(ComponentUid::ROOT), "{case}");
    }
}

/// A joint of the design and a sketch of another component, which names the
/// face without its body, stand on the top that the design's extrusion gave a
/// body, after it came into the component and before the component's first
/// own feature or without one: they are on the new body's top, and so are the
/// face's appearance and the print bed face (mitcad#7791).
#[test]
fn what_is_on_a_face_from_before_follows_to_the_new_body() {
    for (transferred, own_feature, replace) in [
        (false, true, false),
        (false, false, false),
        (true, true, false),
        (false, true, true),
        (false, false, true),
        (true, true, true),
    ] {
        let case = format!("{transferred} {own_feature} {replace}");
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().data_holds_bounds.set(true);
        let part = transferred.then(|| {
            doc.create_component(Some("Part"), Transform::IDENTITY, false)
                .unwrap()
                .0
        });
        let profile = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(profile, [0.0, 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        let block = extrude(profile, &[&region], 10.0, "new_body", &[]);
        let block = doc.add_feature(&block, None).unwrap().uid;
        let (body, top) = (BodyUid::new(block, 0), format!("{block}:end({region})"));
        let part = match part {
            Some(part) => {
                doc.transfer_bodies(&[body], None, part, None, None)
                    .unwrap();
                part
            }
            None => doc.components_from_bodies(&[body]).unwrap()[0].1,
        };
        let part_at = doc.assembly().occurrences_of(part).next().unwrap().uid;
        let (_, other_at) = doc
            .create_component(Some("Other"), Transform::IDENTITY, true)
            .unwrap();
        allow_attachments(&mut doc);
        let sketch = run(
            &mut doc,
            json!({"cmd": "sketch.create", "plane": {"face": top}, "occurrence": part_at}),
        );
        let sketch: FeatureUid = sketch["uid"].as_str().unwrap().parse().unwrap();
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let joint = add(
            &mut doc,
            json!({"type": "joint", "kind": "rigid",
                   "a": {"occurrence": part_at, "geometry": {"body": body, "face": top}},
                   "b": {"occurrence": other_at, "geometry": "xy"}}),
        );
        run(
            &mut doc,
            json!({"cmd": "set_face_appearance", "uid": body, "faces": [top],
                   "appearance": "paint_red"}),
        );
        run(
            &mut doc,
            json!({"cmd": "set_print_bed_face", "uid": body, "face": top}),
        );
        if own_feature {
            doc.activate_component(part).unwrap();
            cube(&mut doc, 50.0);
            doc.activate_component(ComponentUid::ROOT).unwrap();
        }
        all_ok(&doc);
        let placed = boxes(&doc);
        let names = |doc: &Doc, body: BodyUid| -> Vec<String> {
            let faces = doc.kernel().faces(doc.body_shape(body).unwrap()).unwrap();
            faces.into_iter().map(|f| f.names[0].clone()).collect()
        };
        let index = names(&doc, body).iter().position(|n| *n == top).unwrap();
        // The mock knows no plane of a base feature's face: that of the top.
        for face in (1..=40).flat_map(|f| (0..20).map(move |i| format!("F{f}:import({i})"))) {
            let plane = SurfaceGeometry::Plane {
                origin: [5.0, 5.0, 10.0],
                normal: [0.0, 0.0, 1.0],
            };
            doc.kernel().surfaces.borrow_mut().insert(face, plane);
        }

        take_history(&mut doc, part, replace);

        all_ok(&doc);
        assert_eq!(boxes(&doc), placed, "{case}");
        assert!(doc.body_shape(body).is_none(), "{case}: the old body stays");
        let on = stored(&doc, joint)["a"]["geometry"].clone();
        let new: BodyUid = on["body"].as_str().unwrap().parse().unwrap();
        assert_eq!(doc.body_component(new), Some(part), "{case}");
        let face = names(&doc, new)[index].clone();
        assert_eq!(on["face"], json!(face), "{case}");
        assert_eq!(stored(&doc, sketch)["plane"]["face"], json!(face), "{case}");
        if !replace {
            let looks = doc.body_attributes(new);
            let painted: Vec<&String> = looks.face_appearances.keys().collect();
            assert_eq!(painted, [&face], "{case}");
            assert_eq!(looks.print_bed_face.as_ref(), Some(&face), "{case}");
        }
    }
}

/// A 10 mm high block of the active component, and its top.
fn block(doc: &mut Doc) -> (BodyUid, String) {
    let profile = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(profile, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let made = extrude(profile, &[&region], 10.0, "new_body", &[]);
    let made = doc.add_feature(&made, None).unwrap().uid;
    (BodyUid::new(made, 0), format!("{made}:end({region})"))
}

/// A sheet metal body and a plain one of the design, both taken into the
/// component, where a block is joined with the sheet, which is kept
/// (mitcad#7873). Of what the design names without a body, a sketch on the
/// sheet's face stays there, one on the plain body's follows to its new one,
/// and an edge of the joined block, between the sheet's face and its own, is
/// the new block's.
#[test]
fn a_face_of_a_sheet_that_came_in_stays_the_sheets() {
    for transferred in [true, false] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().adopts_bounds.set(true);
        doc.kernel().data_holds_bounds.set(true);
        let rules = add(
            &mut doc,
            json!({"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
                   "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
                   "bend_relief": {"type": "round", "width": 1, "depth": 3},
                   "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}),
        );
        let profile = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(profile, [0.0, 0.0], &num(20.0), &num(20.0))
            .unwrap()
            .region;
        let sheet = add(
            &mut doc,
            json!({"type": "sheet_face", "rules": rules,
                   "profiles": [{"sketch": profile, "region": region}]}),
        );
        let (sheet, sheet_top) = (BodyUid::new(sheet, 0), format!("{sheet}:sheet_back(0)"));
        let (plain, plain_top) = block(&mut doc);
        let part = if transferred {
            let part = doc.create_component(Some("Part"), Transform::IDENTITY, false);
            let part = part.unwrap().0;
            doc.transfer_bodies(&[sheet], None, part, None, None)
                .unwrap();
            part
        } else {
            doc.components_from_bodies(&[sheet]).unwrap()[0].1
        };
        doc.transfer_bodies(&[plain], None, part, None, None)
            .unwrap();
        let part_at = doc.assembly().occurrences_of(part).next().unwrap().uid;
        allow_attachments(&mut doc);
        // The mock knows no plane of a sheet's face, nor of a base feature's.
        let import = (1..=40).flat_map(|f| (0..20).map(move |i| format!("F{f}:import({i})")));
        for face in import.chain([sheet_top.clone()]) {
            let plane = SurfaceGeometry::Plane {
                origin: [5.0, 5.0, 10.0],
                normal: [0.0, 0.0, 1.0],
            };
            doc.kernel().surfaces.borrow_mut().insert(face, plane);
        }
        // Where only one body has the face.
        let [on_sheet, on_plain] = [&sheet_top, &plain_top].map(|face| -> FeatureUid {
            let sketch = run(
                &mut doc,
                json!({"cmd": "sketch.create", "plane": {"face": face}, "occurrence": part_at}),
            );
            sketch["uid"].as_str().unwrap().parse().unwrap()
        });
        doc.activate_component(part).unwrap();
        let (joined, joined_top) = block(&mut doc);
        add(
            &mut doc,
            json!({"type": "combine", "target": joined, "operation": "join",
                   "keep_tools": true, "one_body": true, "tools": [sheet]}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let [low, high] = [&sheet_top, &joined_top].map(|f| f.parse::<FaceName>().unwrap());
        let edge = EdgeName::new(low.clone(), high).to_string();
        doc.kernel().named_curves.borrow_mut().insert(
            edge.clone(),
            Curve3::Line {
                start: [0.0, 0.0, 10.0],
                end: [10.0, 0.0, 10.0],
            },
        );
        let projected = run(&mut doc, json!({"cmd": "sketch.create"}));
        let projected: FeatureUid = projected["uid"].as_str().unwrap().parse().unwrap();
        run(
            &mut doc,
            json!({"cmd": "sketch.project", "sketch": projected, "source": edge,
                   "linked": true, "occurrence": part_at}),
        );
        all_ok(&doc);
        let has = |doc: &Doc, body: BodyUid, face: &FaceName| {
            let shape = doc.body_shape(body).unwrap();
            doc.kernel().count_faces(shape, face).unwrap() == 1
        };
        assert!(has(&doc, joined, &low), "the block has the sheet's face");
        let (placed, stood) = (boxes(&doc), stored(&doc, on_sheet));

        take_history(&mut doc, part, false);

        let case = format!("transferred: {transferred}");
        all_ok(&doc);
        assert_eq!(boxes(&doc), placed, "{case}");
        let state = json!({"query": "sheet_state", "body": sheet}).to_string();
        let state: Value = serde_json::from_str(&doc.query(&state).unwrap()).unwrap();
        assert_eq!(state["status"], "valid", "{case}");
        assert_eq!(doc.body_component(sheet), Some(part), "{case}");
        assert_eq!(stored(&doc, on_sheet), stood, "{case}");
        // The two others are new bodies, and the names are of their faces.
        assert!(doc.body_shape(plain).is_none() && doc.body_shape(joined).is_none());
        let bodies = doc.component_bodies(part);
        let new: Vec<BodyUid> = bodies.into_iter().filter(|b| *b != sheet).collect();
        assert_eq!(new.len(), 2, "{case}");
        let on = stored(&doc, on_plain)["plane"]["face"].clone();
        let on: FaceName = on.as_str().unwrap().parse().unwrap();
        let source = stored(&doc, projected)["projections"][0]["source"].clone();
        let Ok(TopoName::Edge(source)) = source.as_str().unwrap().parse() else {
            panic!("{case}: {source}");
        };
        let holds = |faces: &[FaceName]| {
            let all = |b: &&BodyUid| faces.iter().all(|f| has(&doc, **b, f));
            new.iter().find(all).copied()
        };
        let [plain_now, joined_now] = [holds(&[on]), holds(source.faces())];
        assert!(
            plain_now.is_some() && joined_now.is_some(),
            "{case}: {source}"
        );
        assert_ne!(plain_now, joined_now, "{case}");
    }
}
