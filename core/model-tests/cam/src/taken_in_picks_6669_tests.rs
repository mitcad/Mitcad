// SPDX-License-Identifier: MIT
//! A CAM setup's work zero and axes, an image and the source of gravity on
//! a part's sketch and construction geometry stay where they were through
//! Save Component as Design with Replace and Discard History with Flatten
//! (mitcad#6669), with the mock kernel. The part is placed in a
//! sub-assembly alone, or beside it too, where its features stay in the
//! design and only the placement goes. The setups machine a blank of the
//! design itself, so that only their picks are the part's.
//! (Picks on bodies and origins: `placed_picks_6507_tests.rs` and
//! `assembly/src/placed_stores_6507_tests.rs`.)

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, name: &str) -> Value {
    let answer = doc.query(&json!({"query": name}).to_string());
    serde_json::from_str(&answer.unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The numbers in a value, in its order.
fn numbers(value: &Value, out: &mut Vec<f64>) {
    match value {
        Value::Number(n) => out.extend(n.as_f64()),
        Value::Array(items) => items.iter().for_each(|v| numbers(v, out)),
        Value::Object(fields) => fields.values().for_each(|v| numbers(v, out)),
        _ => {}
    }
}

fn same_numbers(now: &Value, was: &Value) -> bool {
    let [mut a, mut b] = [Vec::new(), Vec::new()];
    numbers(now, &mut a);
    numbers(was, &mut b);
    !b.is_empty() && a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6)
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

/// The ways a component takes its parts' bodies in.
#[derive(Debug, Clone, Copy)]
enum Way {
    Replace,
    Flatten,
}

/// A rail in `Sub`, every placement turned otherwise.
struct Rig {
    doc: Doc,
    sub: ComponentUid,
    /// The placements of `Sub`.
    places: Vec<OccurrenceUid>,
    /// The rail in `Sub`, and beside it.
    rail: OccurrenceUid,
    beside: Option<OccurrenceUid>,
    /// The body of the design itself that the setups machine.
    blank: Value,
    /// The rail's construction plane, axis and point.
    plane: FeatureUid,
    axis: FeatureUid,
    point: FeatureUid,
    /// A line and a point of the rail's sketch, as references name them.
    line: Value,
    dot: Value,
    /// A construction plane of `Sub` itself.
    own: FeatureUid,
    /// Where the link's design is saved.
    dir: PathBuf,
}

impl Rig {
    /// `Sub` placed once or `twice`, the rail beside it too when `beside`.
    fn new(name: &str, twice: bool, beside: bool) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.box_face_outlines.set(true);
        let turned = |axis: [f64; 3], angle: f64, to: [f64; 3]| {
            Transform::translation(to).after(&Transform::rotation([0.0; 3], axis, angle).unwrap())
        };
        let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let add = |doc: &mut Doc, def: Value| -> FeatureUid {
            let made = run(doc, json!({"cmd": "add_feature", "def": def}));
            made["uid"].as_str().unwrap().parse().unwrap()
        };
        let block = json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 60,
                           "width": 30, "height": 20, "operation": "new_body"});
        let blank = add(&mut doc, block.clone());
        let offset = |from: &str, distance: f64| {
            json!({"type": "construction_plane",
                   "definition": {"type": "offset", "plane": from, "distance": distance}})
        };
        let (sub, first) = doc
            .create_component(Some("Sub"), turned(z, 0.4, [50.0, 0.0, 0.0]), true)
            .unwrap();
        let own = add(&mut doc, offset("xz", 12.0));
        let (_, rail) = doc
            .create_component(Some("Rail"), turned(z, 0.5, [140.0, 0.0, 0.0]), true)
            .unwrap();
        add(&mut doc, block);
        let plane = add(&mut doc, offset("yz", 25.0));
        let axis = add(
            &mut doc,
            json!({"type": "construction_axis", "definition": {
                   "type": "fixed", "origin": [3, 4, 5], "direction": [0, 0, 1]}}),
        );
        let point = add(
            &mut doc,
            json!({"type": "construction_point", "definition": {
                   "type": "fixed", "point": [5, 10, 2]}}),
        );
        let sketch = add(
            &mut doc,
            json!({"type": "sketch", "plane": "xy", "entities": [
                {"id": "p1", "type": "point", "at": [10, 5]},
                {"id": "p2", "type": "point", "at": [20, 45]},
                {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}),
        );
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let mut places = vec![first];
        if twice {
            let second = turned(y, 0.7, [0.0, 1000.0, 0.0]);
            places.push(doc.copy_occurrence(first, Some(second)).unwrap());
        }
        let beside = beside.then(|| {
            let aside = turned(x, 1.1, [0.0, -500.0, 0.0]);
            doc.copy_occurrence(rail, Some(aside)).unwrap()
        });
        Self {
            doc,
            sub,
            places,
            rail,
            beside,
            blank: json!(BodyUid::new(blank, 0)),
            plane,
            axis,
            point,
            line: json!({"sketch": sketch, "curve": "c3"}),
            dot: json!({"sketch": sketch, "point": "p2"}),
            own,
            dir: unique_temp_dir(name),
        }
    }

    /// The rail's place through the last placement of `Sub`.
    fn inside(&self) -> String {
        format!("{}/{}", self.places[self.places.len() - 1], self.rail)
    }

    fn image(&mut self, plane: FeatureUid, occurrence: Option<String>) {
        let mut command = json!({"cmd": "insert_image_reference", "data": bmp_data(),
                                 "plane": plane, "center": [7, 3], "angle": 20, "width": 4});
        if let Some(occurrence) = occurrence {
            command["occurrence"] = json!(occurrence);
        }
        run(&mut self.doc, command);
    }

    fn setup(&mut self, wcs: Value) {
        let stock = json!({"kind": "body", "body": self.blank});
        run(
            &mut self.doc,
            json!({"cmd": "cam_setup_add",
                   "setup": {"bodies": [self.blank], "stock": stock, "wcs": wcs}}),
        );
    }

    /// The setups' wcs on every kind of the rail's geometry at `at`: Z on
    /// the plane, X on the line and the zero on the sketch's point; X on
    /// the line, Y on the axis and the zero on the construction point; Z on
    /// the axis, Y on the line and the zero on the line.
    fn wcs(&self, at: &str) -> [Value; 3] {
        [
            json!({"origin": {"kind": "point", "at": self.dot, "occurrence": at},
                   "z": self.plane, "z_occurrence": at, "x": self.line, "x_occurrence": at}),
            json!({"origin": {"kind": "point", "at": self.point, "occurrence": at},
                   "orientation": "x_and_y", "x": self.line, "x_occurrence": at,
                   "y": self.axis, "y_occurrence": at}),
            json!({"origin": {"kind": "point", "at": self.line, "occurrence": at},
                   "orientation": "z_and_y", "z": self.axis, "z_occurrence": at,
                   "y": self.line, "y_occurrence": at}),
        ]
    }

    /// Three setups and an image on the rail in `Sub`, an image on the
    /// plane of `Sub` itself and gravity from `source` of the rail; beside
    /// `Sub`, when the rail is there, a setup and an image last.
    fn fill(&mut self, source: &Value) {
        let inside = self.inside();
        for wcs in self.wcs(&inside) {
            self.setup(wcs);
        }
        self.image(self.plane, Some(inside.clone()));
        let sub = self.places[self.places.len() - 1];
        self.image(self.own, Some(sub.to_string()));
        run(
            &mut self.doc,
            json!({"cmd": "gravity.set", "geometry": source, "occurrence": inside}),
        );
        if let Some(beside) = self.beside {
            let [wcs, ..] = self.wcs(&beside.to_string());
            self.setup(wcs);
            self.image(self.plane, Some(beside.to_string()));
        }
    }

    /// Where the setups' work zeros and axes, the images' corners and the
    /// direction of gravity's source are, each with its name.
    fn read(&self) -> Vec<(String, Value)> {
        let mut read = Vec::new();
        for (i, setup) in list(&query(&self.doc, "cam_setups")["setups"])
            .iter()
            .enumerate()
        {
            let work = &setup["work"];
            assert!(work["error"].is_null(), "{setup}");
            for part in ["origin", "x", "y", "z"] {
                assert_eq!(list(&work[part]).len(), 3, "{setup}");
                read.push((format!("{part} of setup {i}"), work[part].clone()));
            }
        }
        for (i, image) in list(&query(&self.doc, "image_references"))
            .iter()
            .enumerate()
        {
            assert_eq!(image["error"], Value::Null, "{image}");
            assert_eq!(list(&image["corners"]).len(), 4, "{image}");
            read.push((format!("image {i}"), image["corners"].clone()));
        }
        let gravity = query(&self.doc, "gravity")["source_direction"].clone();
        assert_eq!(list(&gravity).len(), 3, "{gravity}");
        read.push(("gravity".to_owned(), gravity));
        read
    }

    /// The setups, the images and gravity as the design keeps them.
    fn kept(&self) -> [Value; 3] {
        let file: Value = serde_json::from_str(&self.doc.to_json()).unwrap();
        [
            file["cam"]["setups"].clone(),
            file["image_references"].clone(),
            file["gravity"].clone(),
        ]
    }

    fn take_in(&mut self, way: Way) {
        let command = match way {
            Way::Replace => json!({"cmd": "save_component_as_design", "component": "Sub",
                "path": self.dir.join("Sub.mitcad"), "base": self.dir, "replace": true}),
            Way::Flatten => {
                json!({"cmd": "discard_history", "component": "Sub", "flatten": true})
            }
        };
        run(&mut self.doc, command);
        // The rail's features stay for the rail beside `Sub` only.
        let stay = self.doc.feature(self.plane).is_some();
        assert_eq!(stay, self.beside.is_some(), "{way:?}");
        assert!(self.doc.assembly().occurrence(self.rail).is_none());
        assert_eq!(self.doc.assembly().children(self.sub).count(), 0);
    }

    /// Takes the rail in: everything reads as before, and Undo puts back
    /// what was kept.
    fn check(&mut self, way: Way) -> [Value; 3] {
        let (was, before) = (self.kept(), self.read());
        self.take_in(way);
        let (now, after) = (self.kept(), self.read());
        assert_eq!(after.len(), before.len(), "{way:?}: {after:?}");
        for ((name, now), (_, was)) in after.iter().zip(&before) {
            assert!(
                same_numbers(now, was),
                "{way:?}, {name}: {now} is not {was}"
            );
        }
        self.doc.undo().unwrap();
        assert_eq!(self.kept(), was, "{way:?}");
        assert_eq!(self.read(), before, "{way:?}");
        now
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Through both commands, the rail placed in `Sub` alone and beside it too.
#[test]
fn picks_at_a_placement_that_goes_stay_where_they_were() {
    for way in [Way::Replace, Way::Flatten] {
        for beside in [false, true] {
            let mut rig = Rig::new("6669-picks", true, beside);
            // An axis one time, a plane the other.
            let source = if beside {
                json!(rig.plane)
            } else {
                rig.line.clone()
            };
            rig.fill(&source);
            let was = rig.kept();
            let [setups, images, gravity] = rig.check(way);

            // They are read at the placement of `Sub` now.
            let at = json!(rig.places[1]);
            for setup in &list(&setups)[..3] {
                let wcs = &setup["wcs"];
                assert_eq!(wcs["origin"]["occurrence"], at, "{way:?}: {wcs}");
                for axis in ["x", "y", "z"] {
                    if !wcs[axis].is_null() {
                        assert_eq!(wcs[format!("{axis}_occurrence")], at, "{way:?}: {wcs}");
                    }
                }
            }
            for image in &list(&images)[..2] {
                assert_eq!(image["occurrence"], at, "{way:?}: {image}");
            }
            assert_eq!(gravity["source"]["occurrence"], at, "{way:?}: {gravity}");
            // What was picked beside it is on the rail there, as before.
            let count = if beside { [4, 3] } else { [3, 2] };
            assert_eq!([list(&setups).len(), list(&images).len()], count);
            for (now, was) in [(&setups, &was[0]), (&images, &was[1])] {
                if beside {
                    assert_eq!(list(now).last(), list(was).last(), "{way:?}");
                }
            }
        }
    }
}

/// A pick that names no occurrence is at the only placement of its
/// component, and stays there.
#[test]
fn picks_without_an_occurrence_stay_at_the_only_placement() {
    for way in [Way::Replace, Way::Flatten] {
        let mut rig = Rig::new("6669-only", false, false);
        rig.setup(
            json!({"origin": {"kind": "point", "at": rig.dot}, "z": rig.plane, "x": rig.line}),
        );
        rig.image(rig.plane, None);
        let (inside, plane) = (rig.inside(), rig.plane);
        run(
            &mut rig.doc,
            json!({"cmd": "gravity.set", "geometry": plane, "occurrence": inside}),
        );
        let [setups, images, _] = rig.check(way);
        let at = json!(rig.places[0]);
        assert_eq!(setups[0]["wcs"]["origin"]["occurrence"], at, "{setups}");
        assert_eq!(images[0]["occurrence"], at, "{way:?}");
    }
}
