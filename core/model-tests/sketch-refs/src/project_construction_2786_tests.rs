// SPDX-License-Identifier: MIT
//! Project with the sketch's Construction mode on (mitcad#2786):
//! `sketch.project` with `construction` makes the new curves construction
//! geometry, guides that bound no profile, with the mock kernel. An
//! earlier sketch's outline and a block's face are projected linked and
//! unlinked: the construction curves bound no profile, follow their source
//! when linked and keep their flag; without `construction` the same
//! projection bounds a profile as before. A point picked alone is still a
//! projected point. Projecting over curves already in the sketch never
//! changes their flag: a construction curve beside a normal one, a second
//! construction projection of it left out; one Undo takes a projection
//! back.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    let query = json!({"query": "sketch", "uid": uid});
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// The sketch's curves (its entities that are no points).
fn curves(s: &Value) -> Vec<Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] != "point")
        .cloned()
        .collect()
}

/// The sketch's points.
fn points(s: &Value) -> Vec<Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point")
        .cloned()
        .collect()
}

fn construction(e: &Value) -> bool {
    e["construction"] == true
}

/// The areas of the sketch's profiles, smallest first.
fn areas(s: &Value) -> Vec<f64> {
    let mut areas: Vec<f64> = s["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["area"].as_f64().unwrap())
        .collect();
    areas.sort_by(f64::total_cmp);
    areas
}

/// The lengths of the sketch's lines, shortest first.
fn line_lengths(s: &Value) -> Vec<f64> {
    let mut lengths: Vec<f64> = curves(s)
        .iter()
        .filter(|e| e["type"] == "line")
        .map(|e| {
            let g = &e["geometry"];
            let d = |i: usize| g["end"][i].as_f64().unwrap() - g["start"][i].as_f64().unwrap();
            d(0).hypot(d(1))
        })
        .collect();
    lengths.sort_by(f64::total_cmp);
    lengths
}

fn uid(result: &Value) -> String {
    result["uid"].as_str().unwrap().to_owned()
}

/// Sketch1 (F1) on XY: a 60 x 40 rectangle (its width the parameter d1)
/// and a loose point at (20, 20); a plane 15 above XY (F2). Returns the
/// rectangle's first line and the point.
fn outline(doc: &mut Document<MockKernel>) -> (String, String) {
    command(doc, json!({"cmd": "sketch.create"}));
    let rectangle = command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    let point = command(
        doc,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [20, 20]}),
    );
    let point = point["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap().to_owned())
        .find(|e| e.starts_with('p'))
        .unwrap();
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 15}}}),
    );
    (rectangle["curves"][0].as_str().unwrap().to_owned(), point)
}

/// A new sketch on the plane F2, parallel to Sketch1.
fn parallel_sketch(doc: &mut Document<MockKernel>) -> String {
    uid(&command(
        doc,
        json!({"cmd": "sketch.create", "plane": "F2"}),
    ))
}

#[test]
fn an_earlier_sketchs_outline_projected_as_construction_bounds_no_profile() {
    let mut doc = Document::new(MockKernel::default());
    outline(&mut doc);
    // Without construction: the outline bounds a profile, as before.
    let normal = parallel_sketch(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": normal, "source": {"sketch": "F1"},
               "linked": false}),
    );
    let s = sketch(&doc, &normal);
    assert_eq!(curves(&s).len(), 4, "{s}");
    assert!(curves(&s).iter().all(|c| !construction(c)), "{s}");
    let found = areas(&s);
    assert!(found.len() == 1 && close(found[0], 2400.0), "{found:?}");

    // With construction, linked and unlinked: guides, no profile.
    let mut targets = Vec::new();
    for linked in [true, false] {
        let target = parallel_sketch(&mut doc);
        targets.push(target.clone());
        command(
            &mut doc,
            json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": "F1"},
                   "linked": linked, "construction": true}),
        );
        let s = sketch(&doc, &target);
        assert_eq!(curves(&s).len(), 4, "{s}");
        assert!(curves(&s).iter().all(construction), "{s}");
        // Their points are no construction geometry.
        assert!(!points(&s).is_empty() && points(&s).iter().all(|p| !construction(p)));
        assert_eq!(areas(&s), Vec::<f64>::new(), "{s}");
        assert_eq!(
            s["projections"].as_array().unwrap().len(),
            if linked { 4 } else { 0 }
        );
    }

    // Sketch1 wider: the linked construction curves follow and stay
    // construction; the unlinked ones keep their size.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d1", "value": 80}),
    );
    let linked = sketch(&doc, &targets[0]);
    let lengths = line_lengths(&linked);
    assert!(
        close(lengths[3], 80.0) && close(lengths[2], 80.0),
        "{lengths:?}"
    );
    assert!(curves(&linked).iter().all(construction), "{linked}");
    assert_eq!(areas(&linked), Vec::<f64>::new());
    assert_eq!(linked["warnings"], json!([]), "{linked}");
    let unlinked = sketch(&doc, &targets[1]);
    assert!(close(line_lengths(&unlinked)[3], 60.0));
    assert!(curves(&unlinked).iter().all(construction), "{unlinked}");
    // The normal projection, unlinked, bounds its profile still.
    let found = areas(&sketch(&doc, &normal));
    assert!(found.len() == 1 && close(found[0], 2400.0), "{found:?}");
}

#[test]
fn a_point_picked_alone_is_a_projected_point_with_construction_on() {
    let mut doc = Document::new(MockKernel::default());
    let (_, point) = outline(&mut doc);
    let target = parallel_sketch(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": "F1", "point": point},
               "linked": true, "construction": true}),
    );
    let s = sketch(&doc, &target);
    assert_eq!(curves(&s).len(), 0, "{s}");
    let found = points(&s);
    assert_eq!(found.len(), 1, "{s}");
    assert!(!construction(&found[0]), "{s}");
    assert_eq!(found[0]["reference"], true, "{s}");
}

#[test]
fn projecting_over_curves_already_there_keeps_their_flags_and_undoes_in_one_step() {
    let mut doc = Document::new(MockKernel::default());
    let (line, _) = outline(&mut doc);
    let target = parallel_sketch(&mut doc);
    let project = |doc: &mut Document<MockKernel>, construction: bool| {
        command(
            doc,
            json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": "F1", "curve": line},
                   "linked": true, "construction": construction}),
        );
    };
    // A normal projection of the line, then a construction one: the normal
    // line stays normal, a construction line comes beside it.
    project(&mut doc, false);
    let before = sketch(&doc, &target);
    assert_eq!(curves(&before).len(), 1);
    let normal_id = curves(&before)[0]["id"].clone();
    project(&mut doc, true);
    let s = sketch(&doc, &target);
    let all = curves(&s);
    assert_eq!(all.len(), 2, "{s}");
    let normal = all.iter().find(|c| c["id"] == normal_id).unwrap();
    assert!(!construction(normal), "{s}");
    assert!(
        all.iter().any(|c| c["id"] != normal_id && construction(c)),
        "{s}"
    );
    // One Undo takes the construction projection back: only the normal
    // line is left, still normal; Redo brings it again.
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = sketch(&doc, &target);
    assert_eq!(curves(&undone).len(), 1, "{undone}");
    assert_eq!(curves(&undone)[0]["id"], normal_id);
    assert!(!construction(&curves(&undone)[0]));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(curves(&sketch(&doc, &target)).len(), 2);
    // The same construction projection again adds nothing: the line is
    // in the sketch already as construction geometry.
    project(&mut doc, true);
    let again = sketch(&doc, &target);
    let kinds = |list: &[Value]| -> Vec<(Value, bool)> {
        list.iter()
            .map(|c| (c["id"].clone(), construction(c)))
            .collect()
    };
    assert_eq!(kinds(&curves(&again)), kinds(&all), "{again}");

    // A construction projection first, then a normal one: the construction
    // line stays construction and the normal line bounds as usual.
    let other = parallel_sketch(&mut doc);
    for construction in [true, false] {
        command(
            &mut doc,
            json!({"cmd": "sketch.project", "sketch": other, "source": {"sketch": "F1", "curve": line},
                   "linked": true, "construction": construction}),
        );
    }
    let s = sketch(&doc, &other);
    let all = curves(&s);
    assert_eq!(all.len(), 2, "{s}");
    assert_eq!(all.iter().filter(|c| construction(c)).count(), 1, "{s}");
}

/// The top face of the block.
const FACE: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

/// A 60 x 40 block 20 high (F1, F2), its top face's edges what the mock
/// kernel gives for a projection.
fn block() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    *d.kernel().curves.borrow_mut() = square(60.0);
    d
}

/// The top face's edges for a block `width` wide.
fn square(width: f64) -> Vec<Curve3> {
    let c = [[0.0, 0.0], [width, 0.0], [width, 40.0], [0.0, 40.0]];
    (0..4)
        .map(|i| {
            let (a, b) = (c[i], c[(i + 1) % 4]);
            Curve3::Line {
                start: [a[0], a[1], 20.0],
                end: [b[0], b[1], 20.0],
            }
        })
        .collect()
}

#[test]
fn a_bodys_face_projected_as_construction_follows_and_stays_construction() {
    let mut d = block();
    let linked = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": {"face": FACE}}),
    ));
    command(
        &mut d,
        json!({"cmd": "sketch.project", "sketch": linked, "source": FACE, "body": "F2.b0",
               "linked": true, "construction": true}),
    );
    let unlinked = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": {"face": FACE}}),
    ));
    command(
        &mut d,
        json!({"cmd": "sketch.project", "sketch": unlinked, "source": FACE, "body": "F2.b0",
               "linked": false, "construction": true}),
    );
    let normal = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": {"face": FACE}}),
    ));
    command(
        &mut d,
        json!({"cmd": "sketch.project", "sketch": normal, "source": FACE, "body": "F2.b0",
               "linked": true}),
    );
    for target in [&linked, &unlinked] {
        let s = sketch(&d, target);
        assert_eq!(curves(&s).len(), 4, "{s}");
        assert!(curves(&s).iter().all(construction), "{s}");
        assert_eq!(areas(&s), Vec::<f64>::new(), "{s}");
    }
    let found = areas(&sketch(&d, &normal));
    assert!(found.len() == 1 && close(found[0], 2400.0), "{found:?}");

    // The block wider: the linked guides follow, still construction.
    *d.kernel().curves.borrow_mut() = square(80.0);
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "d1", "value": 80}),
    );
    let s = sketch(&d, &linked);
    let lengths = line_lengths(&s);
    assert!(
        close(lengths[3], 80.0) && close(lengths[2], 80.0),
        "{lengths:?}"
    );
    assert!(curves(&s).iter().all(construction), "{s}");
    assert_eq!(areas(&s), Vec::<f64>::new(), "{s}");
    assert_eq!(s["warnings"], json!([]), "{s}");
    let found = areas(&sketch(&d, &normal));
    assert!(found.len() == 1 && close(found[0], 3200.0), "{found:?}");
}

/// An arc on the top face, counter-clockwise from `start` to `end`
/// (radians).
fn arc(center: [f64; 2], radius: f64, start: f64, end: f64) -> Curve3 {
    Curve3::Conic {
        center: [center[0], center[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start,
        end,
        closed: false,
    }
}

#[test]
fn a_construction_projection_projected_again_stays_construction() {
    use std::f64::consts::{FRAC_PI_2, TAU};
    // A circle on the face projected as construction geometry; the source
    // becomes a slot, which the circle cannot follow.
    let mut d = block();
    let mut whole = arc([30.0, 20.0], 5.0, 0.0, TAU);
    if let Curve3::Conic { closed, .. } = &mut whole {
        *closed = true;
    }
    *d.kernel().curves.borrow_mut() = vec![whole];
    let target = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": {"face": FACE}}),
    ));
    command(
        &mut d,
        json!({"cmd": "sketch.project", "sketch": target, "source": FACE, "body": "F2.b0",
               "linked": true, "construction": true}),
    );
    let s = sketch(&d, &target);
    let circle = curves(&s)[0]["id"].as_str().unwrap().to_owned();
    assert!(construction(&curves(&s)[0]), "{s}");
    let line = |a: [f64; 2], b: [f64; 2]| Curve3::Line {
        start: [a[0], a[1], 20.0],
        end: [b[0], b[1], 20.0],
    };
    *d.kernel().curves.borrow_mut() = vec![
        line([25.0, 15.0], [35.0, 15.0]),
        arc([35.0, 20.0], 5.0, -FRAC_PI_2, FRAC_PI_2),
        line([35.0, 25.0], [25.0, 25.0]),
        arc([25.0, 20.0], 5.0, FRAC_PI_2, 3.0 * FRAC_PI_2),
    ];
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "d1", "value": 70}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.project_again", "sketch": target, "projection": circle}),
    );
    // The slot's two arcs and two lines come in as construction geometry
    // too: no profile.
    let s = sketch(&d, &target);
    let all = curves(&s);
    assert_eq!(all.iter().filter(|c| c["type"] == "arc").count(), 2, "{s}");
    assert_eq!(all.iter().filter(|c| c["type"] == "line").count(), 2, "{s}");
    assert!(all.iter().all(construction), "{s}");
    assert_eq!(areas(&s), Vec::<f64>::new(), "{s}");
}
