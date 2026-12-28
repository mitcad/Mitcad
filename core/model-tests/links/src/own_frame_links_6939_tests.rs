// SPDX-License-Identifier: MIT
//! A derived part's own mount frame in another component, named with a link
//! (mitcad#6939), with the mock kernel. A library fitting inserted with
//! options is a derived part, and features of other components name its
//! frame `end_b` as the part's own (`{"mount": "F7:mount(end_b)"}`), the
//! part linked in `datum_links`. The fitting is placed away from the origin
//! and turned.
//!
//! - A construction plane, axis and point of the design, and a plane of a
//!   component that is itself placed and turned, are where the design shows
//!   the frame, and follow when the fitting is moved.
//! - A link that leads to another component is refused in words when the
//!   plane is made, and fails in words in a design opened with it.
//! - Without a link the frame is refused, when the plane is made and when it
//!   is edited; the part's own component needs none. A design saved with
//!   such a plane opens, and its other features can be edited.
//! - A Flex item's node and a Curve on Face's end on the frame the same.

use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::datum::{Datum, Vec3};
use mitcad_model::features::FeatureDef;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::notice::{FeatureError, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

/// The frame `end_b` in the fitting: its origin; its z is up, its x along X.
const END_B: Vec3 = [5.0, 0.0, 23.0];

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> FeatureUid {
    let made = run(doc, json!({"cmd": "add_feature", "def": def}));
    made["uid"].as_str().unwrap().parse().unwrap()
}

/// The refusal of a command that changes nothing: its words for a person,
/// which name no id, and its text for agents.
fn refused(doc: &mut Document<MockKernel>, command: Value) -> (String, String) {
    let before = doc.to_json();
    let text = command.to_string();
    let error = match doc.command(&text) {
        Ok(reply) => panic!("{text} was not refused: {reply}"),
        Err(e) => FeatureError::from_text(&e.to_string()),
    };
    assert_eq!(doc.to_json(), before, "{text}");
    assert_eq!(user_text_leaks(&error.message), None, "{}", error.message);
    (error.message.clone(), error.agent_text().to_owned())
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
}

fn assert_near(got: Vec3, want: Vec3, what: &str) {
    assert!(
        (0..3).all(|k| (got[k] - want[k]).abs() < 1e-6),
        "{what}: {got:?}, not {want:?}"
    );
}

/// The library's fitting: a block `Height` high, its option, with `end_b`.
struct Fittings;

impl LinkResolver for Fittings {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let mut doc = Document::new(MockKernel::default());
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": "Height", "expression": "40 mm"}),
        );
        add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [-10, -10], "length": 20,
                   "width": 20, "height": "Height", "operation": "new_body"}),
        );
        add(
            &mut doc,
            json!({"type": "joint_origin",
                   "geometry": {"origin": END_B, "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                   "mount": {"name": "end_b", "kind": "face"}}),
        );
        Ok(LibrarySource {
            text: doc.to_json(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-fittings".to_owned(),
            url: "https://example.org/fittings.git".to_owned(),
            library_name: "Test fittings".to_owned(),
            component: request.component.clone(),
            authors: vec!["Fitting makers".to_owned()],
            path: "parts/fitting.mitcad".to_owned(),
            name: "Fitting".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// A design with a block of its own component and the fitting, inserted with
/// a value of its option.
pub(super) struct Rig {
    pub(super) doc: Document<MockKernel>,
    /// The block's Box, made before what names the frame, and its occurrence.
    block: FeatureUid,
    beside: OccurrenceUid,
    fitting: OccurrenceUid,
    /// The derived part that makes the fitting's component.
    part: FeatureUid,
}

fn block_def(height: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
           "height": height, "operation": "new_body"})
}

/// Turned a quarter about Y and moved: the fitting's (x, y, z) is the
/// design's (100 + z, 20 + y, -x).
fn turned() -> Transform {
    Transform::translation([100.0, 20.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [0.0, 1.0, 0.0], FRAC_PI_2).unwrap())
}

impl Rig {
    pub(super) fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        doc.set_link_resolver(Some(Arc::new(Fittings)));
        let (_, beside) = doc
            .create_component(
                Some("Block"),
                Transform::translation([300.0, 0.0, 0.0]),
                true,
            )
            .unwrap();
        let block = add(&mut doc, block_def(10.0));
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let inserted = run(
            &mut doc,
            json!({"cmd": "insert_component", "name": "Fitting",
                   "library": {"id": "test-fittings", "url": "https://example.org/fittings.git",
                               "rev": V1, "component": "fitting"},
                   "parameters": {"Height": "41 mm"}}),
        );
        let fitting: OccurrenceUid = inserted["occurrence"].as_str().unwrap().parse().unwrap();
        let component = doc.assembly().occurrence(fitting).unwrap().component;
        let part = doc
            .features()
            .find(|f| f.component == component && matches!(f.def, FeatureDef::DerivedPart(_)))
            .expect("a derived part")
            .uid;
        let mut rig = Self {
            doc,
            block,
            beside,
            fitting,
            part,
        };
        rig.place(turned());
        rig
    }

    fn place(&mut self, transform: Transform) {
        self.doc
            .set_occurrence_transform(self.fitting, transform, false)
            .unwrap();
    }

    /// `end_b` as the part's own.
    fn frame(&self) -> Value {
        json!({"mount": format!("{}:mount(end_b)", self.part)})
    }

    /// The part linked from `source`, seen from the design's root.
    fn link(&self, source: OccurrenceUid) -> Value {
        let mut links = json!({});
        links[self.part.to_string()] = json!({"source": source.to_string()});
        links
    }

    /// A plane 10 mm off the frame, along its z.
    fn plane(&self, links: Option<Value>) -> Value {
        let mut def = json!({"type": "construction_plane",
                             "definition": {"type": "offset", "plane": self.frame(),
                                            "distance": 10}});
        if let Some(links) = links {
            def["datum_links"] = links;
        }
        def
    }

    /// The plane's origin and normal are as given.
    fn plane_is(&self, uid: FeatureUid, origin: Vec3, normal: Vec3, what: &str) {
        ok(&self.doc, uid);
        let Some(Datum::Plane(plane)) = self.doc.datum(uid) else {
            panic!("{what}: no plane");
        };
        assert_near(plane.origin, origin, what);
        assert_near(plane.normal(), normal, what);
    }

    /// A feature's definition as the `feature` query writes it.
    fn written(&self, uid: FeatureUid) -> Value {
        let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
        let answer: Value = serde_json::from_str(&self.doc.query(&asked).unwrap()).unwrap();
        answer["def"].clone()
    }

    /// The design opened from its file with the plane's `datum_links`
    /// changed by `change`.
    fn opened(&self, change: impl Fn(&mut serde_json::Map<String, Value>)) -> Self {
        fn visit(value: &mut Value, change: &dyn Fn(&mut serde_json::Map<String, Value>)) -> u32 {
            match value {
                Value::Object(map) if map.contains_key("datum_links") => {
                    change(map);
                    1
                }
                Value::Object(map) => map.values_mut().map(|v| visit(v, change)).sum(),
                Value::Array(items) => items.iter_mut().map(|v| visit(v, change)).sum(),
                _ => 0,
            }
        }
        let mut file: Value = serde_json::from_str(&self.doc.to_json()).unwrap();
        assert_eq!(visit(&mut file, &change), 1, "one feature with links");
        let mut doc = Document::from_json(&file.to_string(), MockKernel::default())
            .unwrap_or_else(|e| panic!("the design does not open: {e}"));
        doc.recompute();
        Self { doc, ..*self }
    }
}

#[test]
fn datums_on_a_turned_parts_own_frame_are_where_it_is_and_follow_it() {
    let mut rig = Rig::new();
    let linked = Some(rig.link(rig.fitting));
    let plane = rig.plane(linked.clone());
    let plane = add(&mut rig.doc, plane);
    let axis = json!({"type": "construction_axis",
                      "definition": {"type": "edge", "edge": rig.frame()},
                      "datum_links": linked});
    let axis = add(&mut rig.doc, axis);
    let point = json!({"type": "construction_point",
                       "definition": {"type": "point", "point": rig.frame()},
                       "datum_links": linked});
    let point = add(&mut rig.doc, point);

    // And a plane in Stand, placed 50 mm along Y and turned a quarter about
    // Z: the design's (x, y, z) is Stand's (y - 50, -x, z).
    let stand_at = Transform::translation([0.0, 50.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap());
    let (_, stand) = rig
        .doc
        .create_component(Some("Stand"), stand_at, true)
        .unwrap();
    let mut links = rig.link(rig.fitting);
    links[rig.part.to_string()]["target"] = json!(stand.to_string());
    let on_stand = rig.plane(Some(links.clone()));
    let on_stand = add(&mut rig.doc, on_stand);
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    assert_eq!(rig.written(on_stand)["datum_links"], links);

    // The frame `at` in the design, its z along `z`.
    let check = |rig: &Rig, at: Vec3, z: Vec3, what: &str| {
        let off: Vec3 = std::array::from_fn(|k| at[k] + 10.0 * z[k]);
        rig.plane_is(plane, off, z, what);
        ok(&rig.doc, axis);
        let Some(Datum::Axis(found)) = rig.doc.datum(axis) else {
            panic!("{what}: no axis");
        };
        assert_near(found.origin, at, what);
        assert_near(found.direction, z, what);
        ok(&rig.doc, point);
        let Some(Datum::Point(found)) = rig.doc.datum(point) else {
            panic!("{what}: no point");
        };
        assert_near(found.point, at, what);
        rig.plane_is(
            on_stand,
            [off[1] - 50.0, -off[0], off[2]],
            [z[1], -z[0], z[2]],
            what,
        );
    };
    check(&rig, [123.0, 20.0, -5.0], [1.0, 0.0, 0.0], "turned");

    // Moved on, then turned back and up.
    rig.place(Transform::translation([0.0, 0.0, 15.0]).after(&turned()));
    check(&rig, [123.0, 20.0, 10.0], [1.0, 0.0, 0.0], "moved");
    rig.place(Transform::translation([0.0, 0.0, 40.0]));
    check(&rig, [5.0, 0.0, 63.0], [0.0, 0.0, 1.0], "turned back");
}

#[test]
fn a_link_to_another_component_than_the_parts_fails_in_words() {
    let mut rig = Rig::new();
    let wrong = rig.link(rig.beside);
    let def = rig.plane(Some(wrong.clone()));
    let (said, agents) = refused(&mut rig.doc, json!({"cmd": "add_feature", "def": def}));
    assert!(said.contains("leads to another component"), "{said}");
    assert!(
        agents.contains("is in Fitting, not in Block, where the link"),
        "{agents}"
    );

    // An edit to such a link, too.
    let right = rig.plane(Some(rig.link(rig.fitting)));
    let plane = add(&mut rig.doc, right);
    let (said, _) = refused(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": plane.to_string(), "def": def}),
    );
    assert!(said.contains("leads to another component"), "{said}");
    rig.plane_is(plane, [133.0, 20.0, -5.0], [1.0, 0.0, 0.0], "kept");

    // A design saved with one opens, and the plane fails.
    let opened = rig.opened(|def| {
        def.insert("datum_links".to_owned(), wrong.clone());
    });
    let Some(FeatureStatus::Failed(error)) = opened.doc.status(plane) else {
        panic!("{:?}", opened.doc.status(plane));
    };
    assert!(
        error.message.contains("leads to another component"),
        "{}",
        error.message
    );
    assert_eq!(user_text_leaks(&error.message), None, "{}", error.message);
}

#[test]
fn a_frame_of_another_component_without_a_link_is_refused() {
    let mut rig = Rig::new();
    let unlinked = rig.plane(None);
    let (said, agents) = refused(&mut rig.doc, json!({"cmd": "add_feature", "def": unlinked}));
    assert!(said.contains("is in another component"), "{said}");
    assert!(agents.contains("is in Fitting; a feature of"), "{agents}");

    // In the part's own component it needs no link: a derived part of the
    // user's own, from the source the fitting left in the design. (The
    // fitting's own component changes only with its file.)
    let source = rig.doc.state().library_sources.iter().next().unwrap().id;
    rig.doc
        .create_component(
            Some("Bracket"),
            Transform::translation([0.0, 0.0, 200.0]),
            true,
        )
        .unwrap();
    let part = add(
        &mut rig.doc,
        json!({"type": "derived_part", "source": source, "parameters": {"Height": "41 mm"}}),
    );
    let mut own = unlinked.clone();
    own["definition"]["plane"] = json!({"mount": format!("{part}:mount(end_b)")});
    let own = add(&mut rig.doc, own);
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    rig.plane_is(own, [5.0, 0.0, 33.0], [0.0, 0.0, 1.0], "the part's own");

    // An edit does not take the link away.
    let def = rig.plane(Some(rig.link(rig.fitting)));
    let plane = add(&mut rig.doc, def);
    let edit = json!({"cmd": "edit_feature", "uid": plane.to_string(), "def": unlinked});
    let (said, _) = refused(&mut rig.doc, edit.clone());
    assert!(said.contains("is in another component"), "{said}");

    // A design saved with such a plane opens, a feature before the plane is
    // edited, and the plane itself is made again only with a link.
    let mut opened = rig.opened(|def| {
        def.remove("datum_links");
    });
    let block = opened.block.to_string();
    run(
        &mut opened.doc,
        json!({"cmd": "edit_feature", "uid": block, "def": block_def(12.0)}),
    );
    ok(&opened.doc, opened.block);
    refused(&mut opened.doc, edit);
    let def = opened.plane(Some(opened.link(opened.fitting)));
    run(
        &mut opened.doc,
        json!({"cmd": "edit_feature", "uid": plane.to_string(), "def": def}),
    );
    opened.plane_is(plane, [133.0, 20.0, -5.0], [1.0, 0.0, 0.0], "linked again");
}

#[test]
fn a_flex_node_on_a_parts_own_frame_follows_the_part() {
    let mut rig = Rig::new();
    let mut on = rig.frame();
    on["occurrence"] = json!(rig.fitting.to_string());
    let hose = json!({"type": "flex",
        "item": {"name": "Hose 10", "section": {"type": "round", "diameter": 10},
                 "wall": 1.5, "bend_radius": 30},
        "nodes": [{"id": "n1", "at": [0, 0, 0]},
                  {"id": "n2", "at": [120, 20, 0], "on": on}]});
    let flex = add(&mut rig.doc, hose);
    // Where it was picked is kept as the part's link.
    assert_eq!(
        rig.written(flex)["datum_links"][rig.part.to_string()]["source"],
        rig.fitting.to_string()
    );
    let node_at = |rig: &Rig, want: Vec3, what: &str| {
        ok(&rig.doc, flex);
        let asked = json!({"query": "flex", "uid": flex.to_string()}).to_string();
        let answer: Value = serde_json::from_str(&rig.doc.query(&asked).unwrap()).unwrap();
        let node = &answer["nodes"][1];
        assert_eq!(node["lost"], false, "{what}: {answer}");
        let at: Vec3 = std::array::from_fn(|k| node["point"][k].as_f64().unwrap());
        assert_near(at, want, what);
    };
    node_at(&rig, [123.0, 20.0, -5.0], "the node");
    // The other node moved: the link stays.
    run(
        &mut rig.doc,
        json!({"cmd": "flex.move_node", "flex": flex.to_string(), "node": "n1",
               "at": [0, 0, 5]}),
    );
    rig.place(Transform::translation([0.0, 0.0, 15.0]).after(&turned()));
    node_at(&rig, [123.0, 20.0, 10.0], "the fitting moved");
    // Set free, the node takes the link with it.
    run(
        &mut rig.doc,
        json!({"cmd": "flex.attach_node", "flex": flex.to_string(), "node": "n2",
               "free": true}),
    );
    let def = rig.written(flex);
    assert!(def.get("datum_links").is_none(), "{def}");
}

/// The first point of the last curve with held ends the kernel was asked
/// for.
fn held_start(doc: &Document<MockKernel>) -> Vec3 {
    let specs = doc.kernel().specs.borrow();
    let spec = specs
        .iter()
        .rev()
        .find(|s| s.starts_with("curve_on_face_with_ends "))
        .expect("a curve with held ends");
    let first = spec
        .split("points: ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("{spec}"));
    let at: Vec<f64> = first.split(',').map(|n| n.parse().unwrap()).collect();
    [at[0], at[1], at[2]]
}

#[test]
fn a_curve_on_a_face_ends_at_a_parts_own_frame_and_follows_it() {
    const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
    let mut rig = Rig::new();
    // A 60 x 40 block of the design, 20 mm high.
    let sketch = run(&mut rig.doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    run(
        &mut rig.doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    let plate = add(
        &mut rig.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}),
    );
    let top = format!("{plate}:end({R})")
        .parse::<TopoName>()
        .unwrap()
        .to_string();
    // The frame on its top at (10, 10): the fitting turned about Z.
    let place = |x: f64| {
        Transform::translation([x, 5.0, -3.0])
            .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap())
    };
    rig.place(place(10.0));
    let mut def = json!({"type": "curve_on_face",
                         "face": {"body": format!("{plate}.b0"), "face": top},
                         "points": [[12, 12, 20], [40, 30, 20]],
                         "start": {"condition": "coincident", "point": rig.frame()}});
    let (said, _) = refused(&mut rig.doc, json!({"cmd": "add_feature", "def": def}));
    assert!(said.contains("is in another component"), "{said}");
    def["datum_links"] = rig.link(rig.fitting);
    let curve = add(&mut rig.doc, def);
    ok(&rig.doc, curve);
    assert_near(held_start(&rig.doc), [10.0, 10.0, 20.0], "at the frame");
    rig.place(place(15.0));
    ok(&rig.doc, curve);
    assert_near(held_start(&rig.doc), [15.0, 10.0, 20.0], "it follows");
}
