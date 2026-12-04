// SPDX-License-Identifier: MIT
//! An offset outward around the automatic face outline (mitcad#3184), with
//! the mock kernel: a 60 x 40 block whose top face has four bosses
//! standing on it, a sketch made on the face with its outline (the
//! automatic, linked projection, mitcad#2051) and the outline's four lines
//! offset 3 mm outward. The lines then bound profiles (Profile Boundary,
//! mitcad#2551), so the band between them and the offset is a profile of
//! its own, and an Extrude of it is a wall round the block, open in the
//! middle. The band is saved, read again, and follows the face when the
//! block grows. A circle drawn across a boss's circle stays one disc, an
//! offset inward leaves the outline as it was, and a design saved before,
//! without the choice, keeps its profile and its body.

use std::f64::consts::{PI, TAU};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, RegionKey, TopoName};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "sketch", "uid": "F3"}))
}

/// The block's region in Sketch1 and its top face.
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const FACE: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

/// The bosses' centres on the top face; each is 12 mm across.
const BOSSES: [[f64; 2]; 4] = [[15.0, 10.0], [45.0, 10.0], [15.0, 30.0], [45.0, 30.0]];
const RADIUS: f64 = 6.0;
const TOP: f64 = 20.0;
const DEPTH: f64 = 40.0;
/// The offset's distance.
const WALL: f64 = 3.0;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3 * b.abs().max(1.0)
}

/// The band's area round a block `width` wide.
fn band_area(width: f64) -> f64 {
    (width + 2.0 * WALL) * (DEPTH + 2.0 * WALL) - width * DEPTH
}

/// The top face's edges of a block `width` wide with the bosses: the
/// face's boundary (the face-bounded regions), its outline (the
/// projection of the face) and each edge's curve.
fn set_face(kernel: &MockKernel, width: f64) {
    let top: FaceName = FACE.parse().unwrap();
    let region: RegionKey = REGION.parse().unwrap();
    let c = [[0.0, 0.0], [width, 0.0], [width, DEPTH], [0.0, DEPTH]];
    let mut edges: Vec<(EdgeName, Curve3)> = region
        .segments()
        .enumerate()
        .map(|(i, segment)| {
            let side = FaceName::side(FeatureUid(2), segment.clone());
            let (a, b) = (c[i], c[(i + 1) % 4]);
            (
                EdgeName::new(top.clone(), side),
                Curve3::Line {
                    start: [a[0], a[1], TOP],
                    end: [b[0], b[1], TOP],
                },
            )
        })
        .collect();
    for (i, center) in BOSSES.iter().enumerate() {
        let boss = FaceName::new(FeatureUid(2), "boss", None);
        edges.push((
            EdgeName::new(top.clone(), boss).with_index(i as u32),
            Curve3::Conic {
                center: [center[0], center[1], TOP],
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: RADIUS,
                minor: RADIUS,
                start: 0.0,
                end: TAU,
                closed: true,
            },
        ));
    }
    kernel
        .face_boundaries
        .borrow_mut()
        .insert(top.to_string(), edges.clone());
    *kernel.curves.borrow_mut() = edges.iter().map(|(_, c)| c.clone()).collect();
    let mut named = kernel.named_curves.borrow_mut();
    named.clear();
    for (edge, curve) in edges {
        named.insert(TopoName::Edge(edge).to_string(), curve);
    }
}

fn face_kernel() -> MockKernel {
    let kernel = MockKernel::default();
    set_face(&kernel, 60.0);
    kernel
}

/// A 60 x 40 block 20 high (Sketch1 F1, Extrude1 F2) with the bosses'
/// circles on its top face, and Sketch3 (F3) made on that face with its
/// outline.
fn block_with_sketch() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": DEPTH}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    set_face(doc.kernel(), 60.0);
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": FACE}, "project_face": true}),
    );
    doc
}

fn of_type(s: &Value, kind: &str) -> Vec<String> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == kind)
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

fn regions(s: &Value) -> &Vec<Value> {
    s["regions"].as_array().unwrap()
}

fn area(region: &Value) -> f64 {
    region["area"].as_f64().unwrap()
}

fn loops(region: &Value) -> usize {
    region["loops"].as_array().unwrap().len()
}

/// The region whose key has every curve of `lines` in it, with `count`
/// loops.
fn region_of<'a>(s: &'a Value, lines: &[String], count: usize) -> &'a Value {
    regions(s)
        .iter()
        .find(|r| {
            let key = r["key"].as_str().unwrap();
            loops(r) == count && lines.iter().all(|l| key.contains(&format!("{l}[")))
        })
        .unwrap_or_else(|| panic!("no region of {lines:?} with {count} loops: {s}"))
}

/// The outline's curves the sketch lists as bounding profiles.
fn boundaries(s: &Value) -> Vec<String> {
    let mut chosen: Vec<String> = s["projections"][0]["boundaries"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default();
    chosen.sort();
    chosen
}

/// The outline's four lines offset by `WALL` outward (`out`) or inward:
/// the outline's lines and the offset's results. The outward side is
/// found by the offset's area: the band's with the choice, the whole
/// rectangle's without it.
fn offset(doc: &mut Document<MockKernel>, out: bool) -> (Vec<String>, Vec<String>) {
    let mut lines = of_type(&sketch(doc), "line");
    assert_eq!(lines.len(), 4, "{}", sketch(doc));
    lines.sort();
    let inner = (60.0 - 2.0 * WALL) * (DEPTH - 2.0 * WALL);
    for distance in [WALL, -WALL] {
        command(
            doc,
            json!({"cmd": "sketch.offset", "sketch": "F3", "curves": lines, "distance": distance}),
        );
        let s = sketch(doc);
        let wanted = |r: &Value| {
            if out {
                close(area(r), band_area(60.0))
            } else {
                close(area(r), inner)
            }
        };
        let whole = |r: &Value| close(area(r), (60.0 + 2.0 * WALL) * (DEPTH + 2.0 * WALL));
        if regions(&s).iter().any(wanted) {
            let o = s["offsets"].as_array().unwrap().last().unwrap();
            let results = o["results"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .collect();
            return (lines, results);
        }
        // Outward but no band: the outline did not become a boundary.
        assert!(
            !(out && regions(&s).iter().any(whole)),
            "the outward offset made no band: {s}"
        );
        command(doc, json!({"cmd": "undo"}));
    }
    panic!(
        "no offset {}: {}",
        if out { "out" } else { "in" },
        sketch(doc)
    );
}

/// Extrude4 (F4) of the region as a new body; the side faces of its body.
fn extrude_sides(doc: &mut Document<MockKernel>, key: &Value) -> usize {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F3", "region": key}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    sides(doc)
}

/// The side faces of Extrude4's body, which must be evaluated.
fn sides(doc: &Document<MockKernel>) -> usize {
    assert!(
        matches!(
            doc.status(FeatureUid(4)),
            Some(mitcad_model::FeatureStatus::Ok)
        ),
        "{}",
        query(doc, json!({"query": "timeline"}))
    );
    doc.body_shape(BodyUid::new(FeatureUid(4), 0))
        .unwrap()
        .faces
        .iter()
        .filter(|f| f.role == "side")
        .count()
}

#[test]
fn the_band_round_the_outline_is_a_profile_and_its_extrude_a_wall() {
    let mut doc = block_with_sketch();
    let (lines, results) = offset(&mut doc, true);
    let s = sketch(&doc);
    // The outline's lines bound profiles and stay its linked curves.
    assert_eq!(boundaries(&s), lines, "{s}");
    assert_eq!(s["projections"].as_array().unwrap().len(), 1, "{s}");
    assert_eq!(s["projections"][0]["automatic"], true, "{s}");
    // The band: the offset round the outline.
    let band = region_of(&s, &results, 2).clone();
    assert!(close(area(&band), band_area(60.0)), "{s}");
    // The face inside the outline is a profile of its own; the bosses'
    // circles do not split it.
    let inside = region_of(&s, &lines, 1);
    assert!(close(area(inside), 60.0 * DEPTH), "{s}");
    // The wall: four sides outside and four round the open middle.
    assert_eq!(extrude_sides(&mut doc, &band["key"]), 8);
}

#[test]
fn the_band_is_saved_and_follows_the_face() {
    let mut doc = block_with_sketch();
    let (_, results) = offset(&mut doc, true);
    let key = region_of(&sketch(&doc), &results, 2)["key"].clone();
    assert_eq!(extrude_sides(&mut doc, &key), 8);
    let saved = doc.to_json();
    assert!(saved.contains("\"boundaries\""), "{saved}");
    let mut loaded = Document::from_json(&saved, face_kernel()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    // A design read is evaluated by its first recompute.
    loaded.recompute();
    let s = sketch(&loaded);
    let band = region_of(&s, &results, 2);
    assert_eq!(band["key"], key, "{s}");
    assert!(close(area(band), band_area(60.0)), "{s}");
    assert_eq!(sides(&loaded), 8);
    // The block grows 1 mm wider: the outline, its offset and the band
    // follow.
    set_face(loaded.kernel(), 61.0);
    let changed = command(
        &mut loaded,
        json!({"cmd": "set_parameter", "name": "d1", "value": 61}),
    );
    assert_eq!(changed["error"], Value::Null, "{changed}");
    let s = sketch(&loaded);
    let band = region_of(&s, &results, 2);
    assert_eq!(band["key"], key, "{s}");
    assert!(close(area(band), band_area(61.0)), "{s}");
    assert_eq!(sides(&loaded), 8);
}

#[test]
fn a_circle_drawn_across_a_boss_stays_one_disc() {
    let mut doc = block_with_sketch();
    offset(&mut doc, true);
    let before = of_type(&sketch(&doc), "circle");
    // Across the first boss's circle (6 mm from its centre, 4 in radius).
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": [21, 10], "diameter": 8}),
    );
    let s = sketch(&doc);
    let drawn = of_type(&s, "circle")
        .into_iter()
        .find(|c| !before.contains(c))
        .unwrap_or_else(|| panic!("no drawn circle: {s}"));
    let key = format!("r{{{drawn}}}");
    let disc = regions(&s)
        .iter()
        .find(|r| r["key"] == key.as_str())
        .unwrap_or_else(|| panic!("no {key}: {s}"));
    assert!(close(area(disc), PI * 16.0), "{s}");
}

#[test]
fn an_offset_inward_leaves_the_outline_as_it_was() {
    let mut doc = block_with_sketch();
    offset(&mut doc, false);
    let s = sketch(&doc);
    assert!(boundaries(&s).is_empty(), "{s}");
}

#[test]
fn a_design_saved_without_the_choice_keeps_its_profile() {
    let mut doc = block_with_sketch();
    let (lines, results) = offset(&mut doc, true);
    // As a design saved before the offset made the choice: the outline
    // does not bound profiles, and the offset's rectangle is one profile.
    command(
        &mut doc,
        json!({"cmd": "sketch.set_profile_boundary", "sketch": "F3", "curves": lines,
               "boundary": false}),
    );
    let s = sketch(&doc);
    assert!(boundaries(&s).is_empty(), "{s}");
    let whole = (60.0 + 2.0 * WALL) * (DEPTH + 2.0 * WALL);
    let key = region_of(&s, &results, 1)["key"].clone();
    assert!(close(area(region_of(&s, &results, 1)), whole), "{s}");
    assert_eq!(extrude_sides(&mut doc, &key), 4);
    let saved = doc.to_json();
    assert!(!saved.contains("\"boundaries\""), "{saved}");
    let mut loaded = Document::from_json(&saved, face_kernel()).unwrap();
    loaded.recompute();
    let s = sketch(&loaded);
    let region = region_of(&s, &results, 1);
    assert_eq!(region["key"], key, "{s}");
    assert!(close(area(region), whole), "{s}");
    assert_eq!(sides(&loaded), 4);
}
