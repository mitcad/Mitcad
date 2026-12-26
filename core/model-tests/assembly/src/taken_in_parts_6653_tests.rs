// SPDX-License-Identifier: MIT
//! What names one part of a component, or a sketch in it, through Save
//! Component as Design with Replace and Discard History (mitcad#6653), with
//! the mock kernel. A sub-assembly of a post and a rail, the rail turned in
//! it, is placed twice, the second time turned a quarter. An explode view of
//! the design moves and turns the rail of the second placement alone, and
//! then the whole placement: the bodies are drawn where they were. A study's
//! load on a circle sketched on the post's foot acts on the same circle.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::simulation::LoadSpec;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, MassTarget};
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

fn body(feature: FeatureUid) -> BodyUid {
    BodyUid::new(feature, 0)
}

#[track_caller]
fn same_place(now: &Transform, was: &Transform) {
    let entries = |t: &Transform| -> Vec<f64> {
        let linear = t.linear.iter().flatten();
        linear.chain(&t.translation).copied().collect()
    };
    let (a, b) = (entries(now), entries(was));
    assert!(
        a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6),
        "{now:?} is not {was:?}"
    );
}

/// Where an explode draws a body: its path, the body and its place.
type Drawn = (Vec<OccurrenceUid>, BodyUid, Transform);

/// Where the view `Apart` draws the bodies, by its placements, which its
/// motions agree with.
#[track_caller]
fn drawn(doc: &Doc, time: Option<f64>) -> Vec<Drawn> {
    let explode = doc.explode_state("Apart", time).unwrap();
    assert_eq!(explode.warnings, Vec::<String>::new());
    let placed = doc.explode_placements(&explode);
    let motions = doc.explode_body_motions(&explode);
    let bodies = doc.instances().into_iter().map(|i| {
        let own = placed
            .bodies
            .iter()
            .find(|(path, body, _)| *path == i.path && *body == i.body);
        let whole = placed.occurrences.iter().find(|(path, _)| *path == i.path);
        let whole = whole.map_or(i.transform, |(_, place)| *place);
        let place = own.map_or(whole, |(_, _, place)| *place);
        let motion = doc.explode_motion(&explode, &i.path, Some(i.body));
        same_place(&motion.after(&i.transform), &place);
        // As the animated export has it: moved in its placed component.
        if let Some(motion) = motions.get(&(i.path.clone(), i.body)) {
            same_place(&whole.after(motion), &place);
        }
        (i.path, i.body, place)
    });
    bodies.collect()
}

#[track_caller]
fn at(drawn: &[Drawn], path: &[OccurrenceUid], of: BodyUid) -> Transform {
    let found = drawn.iter().find(|(p, body, _)| p == path && *body == of);
    found
        .unwrap_or_else(|| panic!("{path:?} {of} is not in {drawn:?}"))
        .2
}

struct Rig {
    doc: Doc,
    places: [OccurrenceUid; 2],
    post: (OccurrenceUid, FeatureUid),
    rail: (OccurrenceUid, FeatureUid),
    /// The circle on the post's foot.
    sketch: FeatureUid,
    /// Where the post and the rail are placed in the sub-assembly.
    parts: [Transform; 2],
    /// Where the link's design is saved.
    dir: PathBuf,
}

/// The ways a component takes its parts' bodies in.
#[derive(Debug, Clone, Copy)]
enum Way {
    Replace,
    Flatten,
}

impl Rig {
    fn new(name: &str) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.box_face_outlines.set(true);
        kernel.measures_selections.set(true);
        kernel.lists_geometry.set(true);
        kernel.adopts_bounds.set(true);
        let (sub, first) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let turned = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], 0.5).unwrap();
        let parts = [
            Transform::translation([100.0, 0.0, 0.0]),
            Transform::translation([140.0, 0.0, 0.0]).after(&turned),
        ];
        let mut part = |name: &str, placed: Transform, size: [f64; 3]| {
            doc.activate_component(sub).unwrap();
            let (_, occurrence) = doc.create_component(Some(name), placed, true).unwrap();
            let made = run(
                &mut doc,
                json!({"cmd": "add_feature", "def": {
                    "type": "box", "plane": "xy", "corner": [0, 0], "length": size[0],
                    "width": size[1], "height": size[2], "operation": "new_body"}}),
            );
            (occurrence, made["uid"].as_str().unwrap().parse().unwrap())
        };
        let rail = part("Rail", parts[1], [420.0, 30.0, 30.0]);
        let post = part("Post", parts[0], [40.0, 40.0, 500.0]);
        let sketch = run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
                {"id": "p1", "type": "point", "at": [15, 25]},
                {"id": "c2", "type": "circle", "center": "p1", "radius": 5}]}}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let quarter = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0, 1000.0, 0.0],
        };
        let second = doc.copy_occurrence(first, Some(quarter)).unwrap();
        // What tells the new body of the post from the rail's.
        run(
            &mut doc,
            json!({"cmd": "override_mass_properties", "body": body(post.1), "mass": 9}),
        );
        Self {
            doc,
            places: [first, second],
            post,
            rail,
            sketch: sketch["uid"].as_str().unwrap().parse().unwrap(),
            parts,
            dir: unique_temp_dir(name),
        }
    }

    /// The rig with the explode view `Apart`: the second placement's rail
    /// raised, then turned about its middle and moved, then that placement
    /// whole.
    fn exploded(name: &str) -> Self {
        let mut rig = Self::new(name);
        let on_rail = format!("{}/{}", rig.places[1], rig.rail.0);
        run(
            &mut rig.doc,
            json!({"cmd": "add_explode_view", "name": "Apart", "steps": [
                {"occurrences": [on_rail], "distance": 10, "direction": "z"},
                {"occurrences": [on_rail], "distance": 5, "direction": "x",
                 "angle": 30, "axis": "z"},
                {"occurrences": [rig.places[1]], "distance": 40, "direction": "y"}]}),
        );
        rig
    }

    /// Takes the sub-assembly's parts in; the answer and its new bodies of
    /// the post and the rail.
    fn take_in(&mut self, way: Way) -> (Value, [BodyUid; 2]) {
        let command = match way {
            Way::Replace => json!({"cmd": "save_component_as_design", "component": "Sub",
                "path": self.dir.join("Sub.mitcad"), "base": self.dir, "replace": true}),
            Way::Flatten => {
                json!({"cmd": "discard_history", "component": "Sub", "flatten": true})
            }
        };
        let answer = run(&mut self.doc, command);
        let sub = self.doc.assembly().occurrence(self.places[0]).unwrap();
        let bodies = self.doc.component_bodies(sub.component);
        assert_eq!(bodies.len(), 2, "{bodies:?}");
        let (post, rail): (Vec<_>, Vec<_>) = bodies
            .into_iter()
            .partition(|b| self.doc.mass_override(&MassTarget::Body(*b)).is_some());
        (answer, [post[0], rail[0]])
    }

    fn file(&self) -> Value {
        serde_json::from_str(&self.doc.to_json()).unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Every step done, and in the middle of the turn.
const TIMES: [Option<f64>; 2] = [None, Some(1.5)];

#[test]
fn a_step_that_moved_one_part_of_a_component_moves_its_body() {
    for way in [Way::Replace, Way::Flatten] {
        let mut rig = Rig::exploded("6653-explode");
        let was = rig.file()["explode_views"].clone();
        let before = TIMES.map(|time| drawn(&rig.doc, time));
        let trails = rig.doc.explode_state("Apart", None).unwrap().trails.len();
        // The rail alone moves from its place in the second placement.
        let [first, second] = rig.places;
        let parts = [body(rig.post.1), body(rig.rail.1)];
        let placed = [rig.post.0, rig.rail.0];
        let seen = |sub: OccurrenceUid, part: usize| [sub, placed[part]];
        let apart = |sub: OccurrenceUid| {
            let [post, rail] = [0, 1].map(|p| at(&before[0], &seen(sub, p), parts[p]));
            rail.translation[2] - post.translation[2]
        };
        assert!((apart(second) - 10.0).abs() < 1e-9 && apart(first).abs() < 1e-9);

        let (answer, new) = rig.take_in(way);
        let step = rig.file()["explode_views"][0]["steps"][0].clone();
        assert_eq!(
            step["placed_bodies"],
            json!([{"body": new[1], "occurrence": second}]),
            "{way:?}: {step}"
        );
        assert!(list(&step["occurrences"]).is_empty(), "{way:?}: {step}");
        assert_eq!(step["distance"], was[0]["steps"][0]["distance"]);
        let told = list(&answer["warnings"]).iter();
        let told: Vec<&Value> = told
            .filter(|text| text.as_str().is_some_and(|t| t.contains("explode view")))
            .collect();
        assert!(told.is_empty(), "{way:?}: {told:?}");
        for (time, before) in TIMES.into_iter().zip(&before) {
            let after = drawn(&rig.doc, time);
            assert_eq!(after.len(), 4, "{way:?}: {after:?}");
            for sub in [first, second] {
                for part in 0..2 {
                    // The new body is in the sub-assembly's coordinates.
                    let now = at(&after, &[sub], new[part]).after(&rig.parts[part]);
                    same_place(&now, &at(before, &seen(sub, part), parts[part]));
                }
            }
        }
        let now = rig.doc.explode_state("Apart", None).unwrap();
        assert_eq!(now.trails.len(), trails, "{way:?}");

        rig.doc.undo().unwrap();
        assert_eq!(rig.file()["explode_views"], was, "{way:?}");
        assert_eq!(TIMES.map(|time| drawn(&rig.doc, time)), before, "{way:?}");
    }
}

/// A step that moves one body of a placement follows the placement made
/// unique and moved to another parent, and is read back from the file. The
/// bodies are of features of the sub-assembly itself: the mock reads a
/// stored body, as one taken in is, back in a box of its own, about whose
/// middle its copy would turn.
#[test]
fn a_step_of_one_placed_body_follows_its_occurrence() {
    let mut rig = Rig::new("6653-follow");
    let second = rig.places[1];
    let sub = rig.doc.assembly().occurrence(second).unwrap().component;
    rig.doc.activate_component(sub).unwrap();
    let new = [([0, 0], 20), ([50, 10], 90)].map(|(corner, width)| {
        let made = run(
            &mut rig.doc,
            json!({"cmd": "add_feature", "def": {
                "type": "box", "plane": "xy", "corner": corner, "length": 30,
                "width": width, "height": 10, "operation": "new_body"}}),
        );
        body(made["uid"].as_str().unwrap().parse().unwrap())
    });
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let one = json!([{"body": new[1], "occurrence": second}]);
    run(
        &mut rig.doc,
        json!({"cmd": "add_explode_view", "name": "Apart", "steps": [
            {"placed_bodies": one, "distance": 10, "direction": "z"},
            {"placed_bodies": one, "distance": 5, "direction": "x",
             "angle": 30, "axis": "z"},
            {"occurrences": [second], "distance": 40, "direction": "y"}]}),
    );
    let before = new.map(|body| at(&drawn(&rig.doc, None), &[second], body));
    let views = rig.doc.explode_views().to_vec();
    let read: Doc = Document::from_json(&rig.doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(read.explode_views(), views);

    let (_, copy) = rig.doc.make_unique(second).unwrap();
    let copied = new.map(|body| BodyUid::new(copy.features[&body.feature], body.index));
    let moved = &rig.doc.explode_views()[0].steps[0].placed_bodies;
    assert_eq!(moved.len(), 1, "{moved:?}");
    assert_eq!(moved[0].body, copied[1]);
    let after = drawn(&rig.doc, None);
    for (body, before) in copied.into_iter().zip(&before) {
        same_place(&at(&after, &[second], body), before);
    }
    rig.doc.undo().unwrap();
    assert_eq!(rig.doc.explode_views(), views);

    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (_, cell) = rig
        .doc
        .create_component(Some("Cell"), above, false)
        .unwrap();
    run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": second.to_string(),
               "parent": cell.to_string()}),
    );
    let after = drawn(&rig.doc, None);
    for (body, before) in new.into_iter().zip(&before) {
        same_place(&at(&after, &[cell, second], body), before);
    }
}

/// Placed bodies in the commands and the query: by names, kept by an edit of
/// something else, refused in words.
#[test]
fn a_step_takes_single_placed_bodies() {
    let mut rig = Rig::exploded("6653-commands");
    let (_, new) = rig.take_in(Way::Flatten);
    let name = rig.doc.body_name(new[1]);
    let step = |body: &str| {
        json!({"cmd": "edit_explode_view", "name": "Apart", "steps": [
            {"placed_bodies": [{"body": body, "occurrence": "Sub:2"}],
             "distance": 7, "direction": "z"}]})
    };
    run(&mut rig.doc, step(&name));
    run(
        &mut rig.doc,
        json!({"cmd": "edit_explode_view", "name": "Apart", "step": 0, "set": {"distance": 8}}),
    );
    let views = query(&rig.doc, json!({"query": "explode_views"}));
    let kept = &views[0]["steps"][0];
    assert_eq!(kept["distance"], "8 mm", "{kept}");
    assert_eq!(
        kept["placed_bodies"],
        json!([{"body": new[1], "occurrence": rig.places[1], "name": name,
                "occurrence_name": "Sub:2"}])
    );
    let shown = query(
        &rig.doc,
        json!({"query": "explode_view", "name": "Apart", "placements": true}),
    );
    assert!(list(&shown["placements"]).is_empty(), "{shown}");
    let bodies = list(&shown["body_placements"]);
    assert_eq!(bodies.len(), 1, "{shown}");
    assert_eq!(bodies[0]["body"], json!(new[1]));
    assert_eq!(bodies[0]["path"], json!(rig.places[1]));
    let refused = rig.doc.command(&step("Nothing").to_string()).unwrap_err();
    assert!(
        refused.to_string().contains("Nothing is not a body of Sub"),
        "{refused}"
    );
}

/// Where the study's load acts in the design: its area's triangles and its
/// force.
fn loaded(doc: &Doc) -> (Vec<f64>, [f64; 3]) {
    let glyphs = query(doc, json!({"query": "simulation_glyphs", "study": "Foot"}));
    let glyph = list(&glyphs["glyphs"])
        .iter()
        .find(|glyph| glyph["name"] == "Push")
        .unwrap_or_else(|| panic!("{glyphs}"));
    let triangles = serde_json::from_value(glyph["triangles"].clone()).unwrap();
    let study = doc.simulation_study("Foot").unwrap();
    let placed = doc.simulation_study_in_design(study);
    match placed.loads[0].kind {
        LoadSpec::Force { force } => (triangles, force),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_load_on_a_sketch_area_keeps_the_area_without_the_sketch() {
    let ways = [Some(Way::Replace), Some(Way::Flatten), None];
    for way in ways {
        let mut rig = Rig::new("6653-area");
        let second = rig.places[1];
        let on_post = format!("{second}/{}", rig.post.0);
        run(
            &mut rig.doc,
            json!({"cmd": "add_simulation_study", "name": "Foot", "auto_contacts": false,
                   "bodies": [{"body": body(rig.post.1), "occurrence": on_post}],
                   "supports": [{"name": "Head", "faces": [format!("{}:top", rig.post.1)],
                                 "type": "fixed"}],
                   "loads": [{"name": "Push", "type": "force", "force": [30, 0, 90],
                              "frame": {"occurrence": on_post},
                              "area": {"sketch": rig.sketch, "regions": ["r{c2}"],
                                       "occurrence": on_post}}]}),
        );
        let was = json!(rig.doc.simulation_studies()[0]);
        let (triangles, force) = loaded(&rig.doc);
        // The circle, 15 along and 25 across the post, which stands 100
        // along the sub-assembly that is turned a quarter there.
        let corners = || triangles.as_chunks::<3>().0.iter();
        assert!(corners().count() > 100, "{}", triangles.len());
        assert!(corners().all(|p| {
            let from = (p[0] + 25.0).hypot(p[1] - 1115.0);
            from < 5.0 + 1e-9 && p[2].abs() < 1e-9
        }));
        assert!((0..3).all(|i| (force[i] - [0.0, 30.0, 90.0][i]).abs() < 1e-9));

        let occurrence = match way {
            Some(way) => {
                rig.take_in(way);
                json!(second)
            }
            // The post alone, which stays where it is placed.
            None => {
                run(
                    &mut rig.doc,
                    json!({"cmd": "discard_history", "component": "Post"}),
                );
                json!(on_post)
            }
        };
        let area = json!(rig.doc.simulation_studies()[0])["loads"][0]["area"].clone();
        assert_eq!(area["occurrence"], occurrence, "{way:?}: {area}");
        assert!(area.get("sketch").is_none(), "{way:?}: {area}");
        assert!(area.get("regions").is_none(), "{way:?}: {area}");
        // The curve itself, not the corners it is solved with.
        let loops = &area["outline"]["loops"];
        assert_eq!(list(loops).len(), 1, "{way:?}: {area}");
        assert_eq!(list(&loops[0]).len(), 1, "{way:?}: {area}");
        assert_eq!(loops[0][0]["type"], "circle", "{way:?}: {area}");
        let (now, pushes) = loaded(&rig.doc);
        assert_eq!(now.len(), triangles.len(), "{way:?}");
        let near = |a: &f64, b: &f64| (a - b).abs() < 1e-9;
        assert!(
            now.iter().zip(&triangles).all(|(a, b)| near(a, b)),
            "{way:?}"
        );
        assert!(
            pushes.iter().zip(&force).all(|(a, b)| near(a, b)),
            "{way:?}: {pushes:?}"
        );

        rig.doc.undo().unwrap();
        assert_eq!(json!(rig.doc.simulation_studies()[0]), was, "{way:?}");
        assert_eq!(loaded(&rig.doc), (triangles, force), "{way:?}");
    }
}
