// SPDX-License-Identifier: MIT
//! Make Unique of an occurrence that features outside it reach into
//! (mitcad#6485), with the mock kernel. A sub-assembly of a post and a rail
//! is placed twice, and the root refers to the second placement: a sketch
//! on the post's top, a weld of the two parts, a pattern and a mirror of
//! components that repeat a part of it, a combine with a tool from it. Made
//! unique, that placement has parts and features of its own; each of the
//! root's features is then the one it was with the copy's names in it, and
//! builds the same geometry in the same place, while what refers to the
//! first placement stays as it was.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentCopy, Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// The sub-assembly's two placements in the root, and its parts.
struct Rig {
    doc: Document<MockKernel>,
    sub: ComponentUid,
    first: OccurrenceUid,
    second: OccurrenceUid,
    post: (OccurrenceUid, FeatureUid),
    rail: (OccurrenceUid, FeatureUid),
}

/// A post and a rail whose end stands against the post's side in `Sub`,
/// placed at the origin and 1000 along y; the root active.
fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    // A box's sides are planes a sketch can lie on.
    doc.kernel().box_face_outlines.set(true);
    let (sub, first) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let mut part = |name: &str, x: f64, made: Value| {
        doc.activate_component(sub).unwrap();
        let (_, at) = doc
            .create_component(Some(name), shift(x, 0.0, 0.0), true)
            .unwrap();
        (at, add(&mut doc, made))
    };
    let post = part(
        "Post",
        100.0,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 40,
               "height": 500, "symmetric": true, "operation": "new_body"}),
    );
    let rail = part(
        "Rail",
        140.0,
        json!({"type": "box", "plane": "xy", "corner": [0, 5], "length": 420, "width": 30,
               "height": 30, "operation": "new_body"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .copy_occurrence(first, Some(shift(0.0, 1000.0, 0.0)))
        .unwrap();
    Rig {
        doc,
        sub,
        first,
        second,
        post,
        rail,
    }
}

/// Where a part is seen through a placement of the sub-assembly.
fn seen(sub: OccurrenceUid, part: OccurrenceUid) -> String {
    format!("{sub}/{part}")
}

fn body(feature: FeatureUid) -> BodyUid {
    BodyUid::new(feature, 0)
}

/// A sketch of the root on the face `role` of a part's box, seen at `path`.
fn sketch_on(
    doc: &mut Document<MockKernel>,
    path: &str,
    part: FeatureUid,
    role: &str,
) -> FeatureUid {
    let command = json!({"cmd": "sketch.create", "occurrence": path,
        "plane": {"body": body(part), "face": format!("{part}:{role}")}});
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    let answer: Value = serde_json::from_str(&answer).unwrap();
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// Three of the component at `source` along x, `distance` apart.
fn row(source: &str, distance: f64) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "components", "occurrences": [source]},
           "direction1": {"axis": "x", "quantity": 3, "distance": distance},
           "distance_type": "spacing"})
}

fn stored(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let query = json!({"query": "feature", "uid": uid});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["def"].clone()
}

/// `value` with every feature the copy has renamed to its copy, and every
/// occurrence seen through `through`; through the other placement an
/// occurrence is the original's.
fn renamed(value: &Value, copy: &ComponentCopy, through: OccurrenceUid) -> Value {
    let through = through.to_string();
    let names: BTreeMap<String, String> = copy
        .features
        .iter()
        .map(|(of, to)| (of.to_string(), to.to_string()))
        .chain(
            copy.occurrences
                .iter()
                .map(|(of, to)| (of.to_string(), to.to_string())),
        )
        .collect();
    let mut out = String::new();
    let mut word = String::new();
    // The level of an occurrence path before `word`.
    let mut above = String::new();
    for c in value.to_string().chars().chain([' ']) {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        let stays = word.starts_with('O') && above != through;
        let name = names.get(&word).filter(|_| !stays);
        out.push_str(name.unwrap_or(&word));
        above.clear();
        if c == '/' {
            above.push_str(&word);
        }
        word.clear();
        out.push(c);
    }
    serde_json::from_str(&out).unwrap()
}

fn all_ok(doc: &Document<MockKernel>) {
    for f in doc.features() {
        assert_eq!(
            doc.status(f.uid),
            Some(&FeatureStatus::Ok),
            "{} ({})",
            f.name,
            f.def.type_name()
        );
    }
}

/// Where the design shows bodies: the occurrences each is seen through (an
/// original's part as its copy) with its placement, to a hundredth.
fn shown(doc: &Document<MockKernel>, copy: Option<&ComponentCopy>) -> Vec<(String, [i64; 3])> {
    let mut out: Vec<(String, [i64; 3])> = doc
        .instances()
        .into_iter()
        .map(|i| {
            let path: Vec<String> = i
                .path
                .iter()
                .map(|o| {
                    let original = copy
                        .and_then(|c| c.occurrences.iter().find(|(_, to)| *to == o))
                        .map_or(o, |(of, _)| of);
                    original.to_string()
                })
                .collect();
            let at = i.transform.translation.map(|v| (v * 100.0).round() as i64);
            (path.join("/"), at)
        })
        .collect();
    out.sort();
    out
}

impl Rig {
    /// Makes the second placement unique and checks the root's features:
    /// `following` are the ones they were with the copy's names, the others
    /// unchanged; everything builds, each feature after what it names and
    /// each body where it was.
    fn make_unique(&mut self, following: &[FeatureUid]) -> (ComponentUid, ComponentCopy) {
        all_ok(&self.doc);
        let root: Vec<(FeatureUid, Value)> = self
            .doc
            .features()
            .filter(|f| f.component.is_root())
            .map(|f| (f.uid, stored(&self.doc, f.uid)))
            .collect();
        let before = shown(&self.doc, None);
        let (made, copy) = self.doc.make_unique(self.second).unwrap();
        assert_ne!(made, self.sub);
        for (uid, was) in &root {
            let wanted = if following.contains(uid) {
                let wanted = renamed(was, &copy, self.second);
                assert_ne!(wanted, *was, "{uid} refers to the copy");
                wanted
            } else {
                was.clone()
            };
            assert_eq!(stored(&self.doc, *uid), wanted, "{uid}");
        }
        all_ok(&self.doc);
        assert_eq!(shown(&self.doc, Some(&copy)), before);
        (made, copy)
    }

    /// The part of the copy that `part` was copied to, and its component.
    fn copied(&self, copy: &ComponentCopy, part: OccurrenceUid) -> (OccurrenceUid, ComponentUid) {
        let at = copy.occurrences[&part];
        (at, self.component(at))
    }

    fn component(&self, occurrence: OccurrenceUid) -> ComponentUid {
        self.doc
            .assembly()
            .occurrence(occurrence)
            .unwrap()
            .component
    }

    /// The copies the pattern or mirror `feature` made.
    fn made_by(&self, feature: FeatureUid) -> Vec<OccurrenceUid> {
        self.doc
            .assembly()
            .occurrences
            .iter()
            .filter(|o| o.pattern.as_ref().is_some_and(|p| p.feature == feature))
            .map(|o| o.uid)
            .collect()
    }
}

#[test]
fn a_root_sketch_weld_and_pattern_follow_an_occurrence_made_unique() {
    let mut rig = rig();
    rig.doc.kernel().copies_by_bounds.set(true);
    let (post_at, post) = rig.post;
    let (rail_at, rail) = rig.rail;
    let on_post = seen(rig.second, post_at);
    let on_rail = seen(rig.second, rail_at);
    // On the top of the post of each placement.
    let sketch = sketch_on(&mut rig.doc, &on_post, post, "top");
    let on_first = seen(rig.first, post_at);
    let kept = sketch_on(&mut rig.doc, &on_first, post, "top");
    let weld = add(
        &mut rig.doc,
        json!({"type": "weld", "kind": "fillet", "body": body(rail), "other": body(post),
               "size": 4,
               "links": {body(rail).to_string(): {"source": on_rail},
                         body(post).to_string(): {"source": on_post}}}),
    );
    let pattern = add(&mut rig.doc, row(&on_rail, 600.0));
    let copies = rig.made_by(pattern);
    assert_eq!(copies.len(), 2);
    // And on the first copy of the rail the pattern made.
    let on_copy = sketch_on(&mut rig.doc, &copies[0].to_string(), rail, "top");

    let plane = |rig: &Rig, sketch: FeatureUid| rig.doc.sketch_output(sketch).unwrap().plane;
    let beads = |rig: &Rig| rig.doc.body_shape(body(weld)).unwrap().bounds;
    let planes = [sketch, kept, on_copy].map(|s| format!("{:?}", plane(&rig, s)));
    let bounds = format!("{:?}", beads(&rig));
    let (_, copy) = rig.make_unique(&[sketch, weld, pattern, on_copy]);

    // The same planes and beads as before.
    assert_eq!(
        [sketch, kept, on_copy].map(|s| format!("{:?}", plane(&rig, s))),
        planes
    );
    assert_eq!(format!("{:?}", beads(&rig)), bounds);
    // The pattern kept its copies, which are of the copied rail now, each
    // with a number of its own.
    assert_eq!(rig.made_by(pattern), copies);
    let (rail_copy, rail_component) = rig.copied(&copy, rail_at);
    let mut numbers = BTreeSet::new();
    for o in copies.iter().chain([&rail_copy]) {
        assert_eq!(rig.component(*o), rail_component);
        numbers.insert(rig.doc.assembly().occurrence(*o).unwrap().number);
    }
    assert_eq!(numbers.len(), 3, "{numbers:?}");

    // One undo step takes it back.
    rig.doc.undo().unwrap();
    all_ok(&rig.doc);
    assert_eq!(rig.made_by(pattern), copies);
    for o in &copies {
        assert_eq!(rig.component(*o), rig.component(rail_at));
    }
}

#[test]
fn a_pattern_along_an_edge_and_a_mirror_follow_an_occurrence_made_unique() {
    let mut rig = rig();
    let (post_at, post) = rig.post;
    let (rail_at, rail) = rig.rail;
    // A rounded edge and a lug make the rail symmetric about none of its
    // own planes, so that the mirror makes a mirrored rail.
    let rail_component = rig.component(rail_at);
    rig.doc.activate_component(rail_component).unwrap();
    add(
        &mut rig.doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 35], "length": 20, "width": 60,
               "height": 10, "operation": "new_body"}),
    );
    add(
        &mut rig.doc,
        json!({"type": "fillet", "body": body(rail),
               "edges": [format!("E{{{rail}:top|{rail}:side0}}")], "radius": 1}),
    );
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    // The first placement's post along an edge of the second one's.
    let mut along = row(&seen(rig.first, post_at), 700.0);
    along["direction1"]["axis"] =
        json!({"body": body(post), "edge": format!("E{{{post}:side0|{post}:top}}")});
    along["direction1"]["occurrence"] = json!(seen(rig.second, post_at));
    let along = add(&mut rig.doc, along);
    let mirror = add(
        &mut rig.doc,
        json!({"type": "mirror", "plane": "xz",
               "objects": {"type": "components",
                           "occurrences": [seen(rig.second, rail_at)]}}),
    );
    let mirrored = |rig: &Rig| -> Vec<ComponentUid> {
        let FeatureDef::Mirror(def) = &rig.doc.feature(mirror).unwrap().def else {
            panic!("a mirror");
        };
        def.mirrored.iter().map(|m| m.component).collect()
    };
    let made = mirrored(&rig);
    assert_eq!(made.len(), 1, "the mirror makes a mirrored rail");
    let of_edge = rig.made_by(along);
    let image = rig.made_by(mirror);

    let (_, copy) = rig.make_unique(&[along, mirror]);
    // The first placement's post is the original's still; the mirrored rail
    // is the same component, its bodies the copied rail's.
    assert_eq!(rig.made_by(along), of_edge);
    for o in &of_edge {
        assert_eq!(rig.component(*o), rig.component(post_at));
    }
    assert_eq!(rig.made_by(mirror), image);
    assert_eq!(mirrored(&rig), made);
    assert_eq!(rig.component(image[0]), made[0]);
    let (_, rail_copy) = rig.copied(&copy, rail_at);
    let sources: Vec<(Option<ComponentUid>, Vec<BodyUid>)> = rig
        .doc
        .features()
        .filter(|f| f.component == made[0])
        .filter_map(|f| match &f.def {
            FeatureDef::Derive(d) => Some((d.from_component, d.bodies.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].0, Some(rail_copy));
    for body in &sources[0].1 {
        assert_eq!(rig.doc.feature(body.feature).unwrap().component, rail_copy);
    }
}

#[test]
fn the_edges_of_a_tool_from_an_occurrence_made_unique_are_the_copys() {
    let mut rig = rig();
    let (_, post) = rig.post;
    let (rail_at, rail) = rig.rail;
    let on_rail = seen(rig.second, rail_at);
    let beam = add(
        &mut rig.doc,
        json!({"type": "box", "plane": "xy", "corner": [500, 1000], "length": 400, "width": 40,
               "height": 40, "operation": "new_body"}),
    );
    let combine = add(
        &mut rig.doc,
        json!({"type": "combine", "target": body(beam), "tools": [body(rail)],
               "operation": "join", "keep_tools": true,
               "tool_links": {body(rail).to_string(): {"source": on_rail}}}),
    );
    // On an edge the tool brought, and one of the beam's own.
    let fillet = |edge: FeatureUid| {
        json!({"type": "fillet", "body": body(beam),
               "edges": [format!("E{{{edge}:top|{edge}:side0}}")], "radius": 2})
    };
    let brought = add(&mut rig.doc, fillet(rail));
    add(&mut rig.doc, fillet(beam));
    // A later sketch on the first placement's post stays there.
    let on_first = seen(rig.first, rig.post.0);
    sketch_on(&mut rig.doc, &on_first, post, "top");
    rig.make_unique(&[combine, brought]);
}

#[test]
fn a_part_made_after_what_reaches_in_keeps_its_place_in_the_timeline() {
    let mut rig = rig();
    let (post_at, post) = rig.post;
    let on_post = seen(rig.second, post_at);
    let sketch = sketch_on(&mut rig.doc, &on_post, post, "top");
    // A block of the root after that sketch, and a sketch of the rail on
    // it: its copy refers to the block, so it cannot go before the sketch
    // on the post with the post's copy.
    let block = add(
        &mut rig.doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
               "height": 10, "operation": "new_body"}),
    );
    let rail_component = rig.component(rig.rail.0);
    rig.doc.activate_component(rail_component).unwrap();
    let on_block = sketch_on(&mut rig.doc, "", block, "top");
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();

    let marker = rig.doc.marker();
    let (_, copy) = rig.make_unique(&[sketch]);
    assert_eq!(rig.doc.marker(), marker + copy.features.len());
    let place = |uid: FeatureUid| rig.doc.features().position(|f| f.uid == uid).unwrap();
    let timeline = [
        copy.features[&post],
        sketch,
        block,
        copy.features[&on_block],
    ]
    .map(place);
    assert!(timeline.is_sorted(), "{timeline:?}");
}
