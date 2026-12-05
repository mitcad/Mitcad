// SPDX-License-Identifier: MIT
//! Revolve, Sweep and Loft of a profile of curves of two sketches
//! (mitcad#3447: the definitions their panels send, `profile_curves`
//! unchained, one entry for each sketch in the order its first curve was
//! picked) build the same body as the same profile drawn in one sketch:
//! the kernel is asked for the same revolution, sweep and loft, the bodies
//! have as many faces, and the revolution's cylindrical sides are the same.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|error| panic!("{value}: {error}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// A sketch with these entities on `plane`; its uid.
fn sketch(doc: &mut Document<MockKernel>, plane: &str, entities: Value) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": plane, "entities": entities}}),
    );
    added["uid"].as_str().unwrap().to_owned()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    let status = doc.status(uid).cloned().expect("recomputed");
    assert!(status.is_ok(), "{uid}: {status:?}");
    uid
}

/// The last kernel request starting with `prefix`, the feature's uid
/// written as `F*`.
fn spec(doc: &Document<MockKernel>, prefix: &str, uid: FeatureUid) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with(prefix))
        .unwrap_or_else(|| panic!("no {prefix} request"))
        .replace(&uid.to_string(), "F*")
}

/// The names of a feature's first body's faces.
fn faces(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    doc.body_shape(BodyUid::new(uid, 0))
        .expect("the body")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The cylindrical sides of a feature's body: radius, length and whether
/// they are a hole's wall, in order.
fn cylinders(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<(String, String, bool)> {
    let names = faces(doc, uid);
    let mut found: Vec<(String, String, bool)> = doc
        .kernel()
        .face_cylinders
        .borrow()
        .iter()
        .filter(|(face, _)| names.contains(face))
        .map(|(_, c)| {
            (
                format!("{:.6}", c.radius),
                format!("{:.6}", c.length),
                c.internal,
            )
        })
        .collect();
    found.sort();
    found
}

/// The profiles: a 20 x 10 rectangle from (10, 0) on XY, drawn whole in
/// one sketch (`whole`), and drawn in two (`lower`: its bottom c4 and
/// right side c5; `upper`: its top c4, which runs 5 mm on past the right
/// side's end, and left side c5); a path on XZ (`path`: c3 from the
/// rectangle's bottom at x 15 away from its plane, 40 mm long). The
/// region of the whole one.
struct Profiles {
    whole: String,
    region: String,
    lower: String,
    upper: String,
    path: String,
}

fn profiles() -> (Document<MockKernel>, Profiles) {
    let mut doc = Document::new(MockKernel::default());
    let whole = sketch(
        &mut doc,
        "xy",
        json!([
            {"id": "p1", "type": "point", "at": [10, 0]},
            {"id": "p2", "type": "point", "at": [30, 0]},
            {"id": "p3", "type": "point", "at": [30, 10]},
            {"id": "p4", "type": "point", "at": [10, 10]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]),
    );
    let lower = sketch(
        &mut doc,
        "xy",
        json!([
            {"id": "p1", "type": "point", "at": [10, 0]},
            {"id": "p2", "type": "point", "at": [30, 0]},
            {"id": "p3", "type": "point", "at": [30, 10]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]),
    );
    let upper = sketch(
        &mut doc,
        "xy",
        json!([
            {"id": "p1", "type": "point", "at": [35, 10]},
            {"id": "p2", "type": "point", "at": [10, 10]},
            {"id": "p3", "type": "point", "at": [10, 0]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]),
    );
    let path = sketch(
        &mut doc,
        "xz",
        json!([
            {"id": "p1", "type": "point", "at": [15, 0]},
            {"id": "p2", "type": "point", "at": [15, 40]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]),
    );
    let region = query(&doc, json!({"query": "profiles", "sketch": whole}))[0]["region"]
        .as_str()
        .expect("the rectangle's region")
        .to_owned();
    let profiles = Profiles {
        whole,
        region,
        lower,
        upper,
        path,
    };
    (doc, profiles)
}

impl Profiles {
    fn one_sketch(&self) -> Value {
        json!([{"sketch": self.whole, "region": self.region}])
    }

    /// As the panels send the four lines picked bottom, top, right, left:
    /// each sketch's curves in one entry, the sketch of the first pick
    /// first.
    fn two_sketches(&self) -> Value {
        json!([{"sketch": self.lower, "curves": ["c4", "c5"]},
               {"sketch": self.upper, "curves": ["c4", "c5"]}])
    }
}

/// Revolved a full turn about the y axis: a ring of 10 to 30 mm radius,
/// 10 mm high, its outer and inner walls the same cylinders either way.
#[test]
fn a_revolution_of_two_sketches_curves_is_the_one_sketch_ones() {
    let (mut doc, p) = profiles();
    let one = add(
        &mut doc,
        json!({"type": "revolve", "profiles": p.one_sketch(), "axis": "y",
               "extent": {"type": "full"}, "operation": "new_body"}),
    );
    let one_spec = spec(&doc, "revolve ", one);
    let two = add(
        &mut doc,
        json!({"type": "revolve", "profile_curves": p.two_sketches(), "axis": "y",
               "extent": {"type": "full"}, "operation": "new_body"}),
    );
    assert_eq!(spec(&doc, "revolve ", two), one_spec);
    let (a, b) = (faces(&doc, one), faces(&doc, two));
    assert_eq!(a.len(), 4, "{a:?}");
    assert_eq!(b.len(), a.len(), "{b:?}");
    let walls = cylinders(&doc, one);
    assert_eq!(
        walls,
        [
            ("10.000000".to_owned(), "10.000000".to_owned(), true),
            ("30.000000".to_owned(), "10.000000".to_owned(), false)
        ]
    );
    assert_eq!(cylinders(&doc, two), walls);
    // The sides named after both sketches' curves (mitcad#3212).
    let upper = &p.upper[1..];
    assert!(
        b.iter().any(|f| f.contains(&format!("side(s{upper}.c4["))),
        "{b:?}"
    );
    // By an angle too, and edited back to the one sketch's profile.
    let angle = add(
        &mut doc,
        json!({"type": "revolve", "profile_curves": p.two_sketches(), "axis": "y",
               "extent": {"type": "angle", "angle": "90 deg"}, "operation": "new_body"}),
    );
    assert_eq!(faces(&doc, angle).len(), 6);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": angle.to_string(),
               "def": {"type": "revolve", "profiles": p.one_sketch(), "axis": "y",
                       "extent": {"type": "angle", "angle": "90 deg"}, "operation": "new_body"}}),
    );
    assert_eq!(faces(&doc, angle).len(), 6);
}

/// Swept along the path: the same sweep, caps and four sides.
#[test]
fn a_sweep_of_two_sketches_curves_is_the_one_sketch_ones() {
    let (mut doc, p) = profiles();
    let path = json!({"sketch": p.path, "curves": ["c3"], "chain": true});
    let one = add(
        &mut doc,
        json!({"type": "sweep", "profiles": p.one_sketch(), "path": path,
               "operation": "new_body"}),
    );
    let one_spec = spec(&doc, "sweep ", one);
    let two = add(
        &mut doc,
        json!({"type": "sweep", "profile_curves": p.two_sketches(), "path": path,
               "operation": "new_body"}),
    );
    assert_eq!(spec(&doc, "sweep ", two), one_spec);
    let (a, b) = (faces(&doc, one), faces(&doc, two));
    assert_eq!(a.len(), 6, "{a:?}");
    assert_eq!(b.len(), a.len(), "{b:?}");
    let upper = &p.upper[1..];
    assert!(
        b.iter().any(|f| f.contains(&format!("side(s{upper}.c5["))),
        "{b:?}"
    );
    // Saved and opened again, the same.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert!(reopened.status(two).cloned().expect("recomputed").is_ok());
    assert_eq!(faces(&reopened, two), b);
}

/// Lofted from the profile to a point 30 mm off its plane: the same loft
/// but for the section's region name, and as many faces.
#[test]
fn a_loft_section_of_two_sketches_curves_is_the_one_sketch_ones() {
    let (mut doc, p) = profiles();
    let tip = json!({"type": "point", "point": {"point": [20, 5, 30]}});
    let one = add(
        &mut doc,
        json!({"type": "loft", "sections": [
            {"type": "profile", "sketch": p.whole, "region": p.region}, tip],
            "operation": "new_body"}),
    );
    let one_spec = spec(&doc, "loft ", one);
    let two = add(
        &mut doc,
        json!({"type": "loft", "sections": [
            {"type": "profile_curves", "entries": p.two_sketches()}, tip],
            "operation": "new_body"}),
    );
    let two_spec = spec(&doc, "loft ", two);
    // "loft F* sections region <key>; point [...] ruled ...": the section
    // a region either way, the rest the same.
    let rest = |s: &str| {
        let (head, tail) = s.split_once("; ").expect("two sections");
        assert!(head.starts_with("loft F* sections region r{"), "{s}");
        tail.to_owned()
    };
    assert_eq!(rest(&two_spec), rest(&one_spec));
    let (a, b) = (faces(&doc, one), faces(&doc, two));
    assert!(!a.is_empty());
    assert_eq!(b.len(), a.len(), "{a:?} {b:?}");
}
