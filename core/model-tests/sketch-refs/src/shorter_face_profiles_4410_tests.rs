// SPDX-License-Identifier: MIT
//! Profiles picked on a face sketch whose face then gets shorter
//! (mitcad#4410), with the mock kernel. As in the reported design, a tube's
//! ring (two concentric circles) is drawn across the long edges of a narrow
//! face near its end; the Extrude takes the ring's pieces those edges cut.
//! With the face shortened, the end edge moves past the ring and the long
//! edges no longer reach it: each old piece's key then traces no outline,
//! and it must be found in the ring, never in the face's leftover, which
//! now holds both long edges and a piece of the ring's rim (that leftover,
//! extruded, was the flat bar of the report).

use std::collections::BTreeMap;
use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::ProfileRef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::internal::features::selected_regions;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, RegionKey, TopoName};
use mitcad_model_api::DocumentApi;

pub(crate) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

pub(crate) fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "sketch", "uid": uid}))
}

/// The block's region in Sketch1 and its top face.
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const FACE: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

/// The face's width (x) and its length (y) before and after the change.
const WIDTH: f64 = 40.0;
const LONG: f64 = 100.0;
const SHORT: f64 = 64.0;
/// The ring: its centre and diameters. Its centre lies 18 below the long
/// face's end and 18 above the short one's, so that each end cuts both
/// circles; the long edges (20 from the centre) cut both circles of the
/// long face and reach neither of the short one's.
const CENTER: [f64; 2] = [20.0, 82.0];
const OUTER: f64 = 50.0;
const INNER: f64 = 44.0;

fn ring_area() -> f64 {
    PI * (OUTER * OUTER - INNER * INNER) / 4.0
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// The top face's edges of the block `length` long (y) at z = 20: c1 the
/// near end, c2 and c4 the long edges, c3 the far end. The face's boundary
/// (its leftover regions), and each edge's line for a projection of it.
fn set_face(kernel: &MockKernel, length: f64) {
    let top: FaceName = FACE.parse().unwrap();
    let region: RegionKey = REGION.parse().unwrap();
    let c = [[0.0, 0.0], [WIDTH, 0.0], [WIDTH, length], [0.0, length]];
    let edges: Vec<(EdgeName, Curve3)> = region
        .segments()
        .enumerate()
        .map(|(i, segment)| {
            let side = FaceName::side(FeatureUid(2), segment.clone());
            let (a, b) = (c[i], c[(i + 1) % 4]);
            (
                EdgeName::new(top.clone(), side),
                Curve3::Line {
                    start: [a[0], a[1], 20.0],
                    end: [b[0], b[1], 20.0],
                },
            )
        })
        .collect();
    kernel
        .face_boundaries
        .borrow_mut()
        .insert(top.to_string(), edges.clone());
    *kernel.curves.borrow_mut() = edges.iter().map(|(_, c)| c.clone()).collect();
    let mut named = kernel.named_curves.borrow_mut();
    for (edge, curve) in edges {
        named.insert(TopoName::Edge(edge).to_string(), curve);
    }
}

/// The far end's edge of the top face, as the kernel names it.
fn far_end() -> String {
    format!("E{{{FACE}|F2:side(c3[c2,c4])}}")
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// A block 40 wide, 100 long and 20 high (Sketch1 F1, Extrude1 F2), and
/// Sketch F3 on its top face (without the automatic outline) with the
/// ring; with `project_end`, the face's far end projected (linked) as the
/// reported sketch has it. The ring's outer and inner circle ids.
fn ring_on_the_face(project_end: bool) -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": WIDTH, "height": LONG}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    set_face(doc.kernel(), LONG);
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": FACE}, "project_face": false}),
    );
    if project_end {
        command(
            &mut doc,
            json!({"cmd": "sketch.project", "sketch": "F3", "source": far_end(),
                   "body": "F2.b0", "linked": true}),
        );
    }
    let mut circles = Vec::new();
    for diameter in [OUTER, INNER] {
        let made = command(
            &mut doc,
            json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": CENTER,
                   "diameter": diameter}),
        );
        let s = sketch(&doc, "F3");
        let id = s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "circle")
            .map(|e| e["id"].as_str().unwrap().to_owned())
            .find(|id| !circles.contains(id))
            .unwrap_or_else(|| panic!("no new circle: {made} {s}"));
        circles.push(id);
    }
    let inner = circles.pop().unwrap();
    let outer = circles.pop().unwrap();
    (doc, outer, inner)
}

/// Whether the key names both circles of the ring.
fn names_ring(key: &RegionKey, outer: &str, inner: &str) -> bool {
    let names = |id: &str| key.segments().any(|s| s.curve.to_string() == id);
    names(outer) && names(inner)
}

pub(crate) fn names_face_edge(key: &RegionKey) -> bool {
    key.segments().any(|s| s.curves().any(|c| c.is_face_edge()))
}

/// Extrude F4 of the regions `keys` of Sketch F3, ok.
pub(crate) fn extrude(doc: &mut Document<MockKernel>, keys: &[RegionKey]) {
    let profiles: Vec<Value> = keys
        .iter()
        .map(|k| json!({"sketch": "F3", "region": k.to_string()}))
        .collect();
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "profiles": profiles,
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    extrude_ok(doc);
}

pub(crate) fn extrude_ok(doc: &Document<MockKernel>) {
    assert!(
        matches!(
            doc.status(FeatureUid(4)),
            Some(mitcad_model::FeatureStatus::Ok)
        ),
        "{}",
        query(doc, json!({"query": "timeline"}))
    );
}

/// The face gets shorter (as the block's length dimension changes) and
/// the kernel's face edges with it.
pub(crate) fn shorten(doc: &mut Document<MockKernel>) {
    let parameters = query(doc, json!({"query": "parameters"}));
    let length = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "d2")
        .unwrap_or_else(|| panic!("no d2: {parameters}"));
    assert!(
        length["expression"]
            .as_str()
            .unwrap()
            .starts_with(&LONG.to_string()),
        "the block's length is not d2: {parameters}"
    );
    set_face(doc.kernel(), SHORT);
    let changed = command(
        doc,
        json!({"cmd": "set_parameter", "name": "d2", "value": SHORT}),
    );
    assert_eq!(changed["error"], Value::Null, "{changed}");
}

/// The reported case: the face's far end projected across the ring, so the
/// ring is two regions of the user's curves, the cap beyond the end and the
/// rest; the long edges cut the rest into five pieces, which the Extrude
/// takes with the cap. Shortened, the end cuts the ring's other side and
/// the long edges reach neither circle: every reference finds pieces of the
/// ring only, together the whole ring, and the old piece between the long
/// edges finds both pieces the end cuts now, not the face's leftover.
#[test]
fn ring_pieces_cut_by_a_shortened_face_stay_in_the_ring() {
    let (mut doc, outer, inner) = ring_on_the_face(true);
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    // The pieces the long edges cut out of the ring below the end (the cap
    // is there too, as the face's edges bound it, but without the
    // occurrence its own key has beside the rest of the ring's).
    let mut keys: Vec<RegionKey> = output
        .own
        .earlier()
        .iter()
        .filter(|r| names_ring(&r.profile.key, &outer, &inner) && names_face_edge(&r.profile.key))
        .map(|r| r.profile.key.clone())
        .collect();
    assert_eq!(keys.len(), 5, "{keys:?}");
    // The cap beyond the end, a region of the user's curves.
    let caps: Vec<&RegionKey> = output
        .region_info
        .iter()
        .filter(|r| names_ring(&r.profile.key, &outer, &inner) && r.centroid[1] > LONG)
        .map(|r| &r.profile.key)
        .collect();
    assert_eq!(caps.len(), 1, "{caps:?}");
    assert!(!names_face_edge(caps[0]), "{}", caps[0]);
    keys.push(caps[0].clone());
    // The piece between the long edges, which names both.
    let between: Vec<RegionKey> = keys
        .iter()
        .filter(|k| {
            let k = k.to_string();
            k.contains("F2:side(c2[") && k.contains("F2:side(c4[")
        })
        .cloned()
        .collect();
    assert_eq!(between.len(), 1, "{keys:?}");
    let mut total = 0.0;
    for key in &keys {
        let found = output.found(key).unwrap_or_else(|| panic!("{key}"));
        assert!(found.exact, "{key}");
        total += found.regions[0].area;
    }
    assert!(close(total, ring_area()), "{total}");
    extrude(&mut doc, &keys);

    shorten(&mut doc);
    extrude_ok(&doc);
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    // The ring is two regions now: the cap below the end and the rest.
    let pieces: Vec<&RegionKey> = output
        .region_info
        .iter()
        .filter(|r| names_ring(&r.profile.key, &outer, &inner))
        .map(|r| &r.profile.key)
        .collect();
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    // The face's leftover: the shorter face less the ring's rim below its
    // end; it holds both long edges and a piece of the outer circle.
    let leftover = output
        .region_info
        .iter()
        .find(|r| names_face_edge(&r.profile.key) && r.area > 1000.0)
        .unwrap_or_else(|| panic!("no leftover: {:?}", output.region_info));
    let d = CENTER[1] - SHORT;
    let r = OUTER / 2.0;
    let rim = r * r * (d / r).acos() - d * (r * r - d * d).sqrt();
    assert!(
        close(leftover.area, WIDTH * SHORT - rim),
        "{}",
        leftover.area
    );
    let mut taken: BTreeMap<String, f64> = BTreeMap::new();
    for key in &keys {
        let found = output.found(key).unwrap_or_else(|| panic!("{key}"));
        for region in &found.regions {
            assert!(
                pieces.contains(&&region.profile.key),
                "{key} found as {}, not a piece of the ring",
                found.keys()
            );
            taken.insert(region.profile.key.to_string(), region.area);
        }
    }
    let total: f64 = taken.values().sum();
    assert!(close(total, ring_area()), "{taken:?}");
    // The piece between the long edges lay across where the end cuts the
    // ring now: both pieces, the face's leftover not.
    let found = output.found(&between[0]).unwrap();
    assert!(!found.exact);
    assert_eq!(found.regions.len(), 2, "{}", found.keys());
    assert!(
        found
            .regions
            .iter()
            .all(|r| r.profile.key != leftover.profile.key),
        "{}",
        found.keys()
    );
}

/// Without the end projected the ring is one region of the user's curves
/// and the face's edges cut it into pieces only for older references
/// (mitcad#2197). The Extrude takes the pieces the long edges cut; with
/// the face shortened, each finds the whole ring, one region of the
/// ring's area, and not the face's leftover, whose area follows the
/// shorter face.
#[test]
fn a_ring_piece_of_a_shortened_face_finds_the_ring_alone() {
    let (mut doc, outer, inner) = ring_on_the_face(false);
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    // The ring itself, one region: the outer circle with the inner one as
    // its hole, keyed by its outer loop.
    let ring: Vec<&RegionKey> = output
        .region_info
        .iter()
        .filter(|r| {
            r.profile.loops.len() == 2
                && r.profile
                    .key
                    .segments()
                    .any(|s| s.curve.to_string() == outer)
        })
        .map(|r| &r.profile.key)
        .collect();
    assert_eq!(ring.len(), 1, "{ring:?}");
    let ring = ring[0].clone();
    assert!(!names_face_edge(&ring), "{ring}");
    // The pieces the long edges cut (the cap beyond the end left out).
    let keys: Vec<RegionKey> = output
        .own
        .earlier()
        .iter()
        .filter(|r| {
            names_ring(&r.profile.key, &outer, &inner)
                && names_face_edge(&r.profile.key)
                && r.centroid[1] < LONG
        })
        .map(|r| r.profile.key.clone())
        .collect();
    assert_eq!(keys.len(), 5, "{keys:?}");
    for key in &keys {
        assert!(output.found(key).unwrap().exact, "{key}");
    }
    extrude(&mut doc, &keys);

    shorten(&mut doc);
    extrude_ok(&doc);
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    let now = output
        .region_info
        .iter()
        .find(|r| r.profile.key == ring)
        .expect("the ring keeps its key");
    let leftover = output
        .region_info
        .iter()
        .find(|r| names_face_edge(&r.profile.key) && r.area > 1000.0)
        .unwrap_or_else(|| panic!("no leftover: {:?}", output.region_info));
    let d = CENTER[1] - SHORT;
    let r = OUTER / 2.0;
    let rim = r * r * (d / r).acos() - d * (r * r - d * d).sqrt();
    assert!(
        close(leftover.area, WIDTH * SHORT - rim),
        "{}",
        leftover.area
    );
    for key in &keys {
        let found = output.found(key).unwrap_or_else(|| panic!("{key}"));
        assert!(!found.exact, "{key}");
        assert_eq!(found.regions.len(), 1, "{key}: {}", found.keys());
        assert_eq!(
            found.regions[0].profile.key,
            ring,
            "{key}: {}",
            found.keys()
        );
        assert!(close(found.regions[0].area, ring_area()));
    }
    assert!(close(now.area, ring_area()), "{}", now.area);
    // The Extrude takes the ring once.
    let profiles: Vec<ProfileRef> = keys
        .iter()
        .map(|k| ProfileRef::new(FeatureUid(3), k.clone()))
        .collect();
    let regions = selected_regions(output, &profiles)
        .unwrap_or_else(|p| panic!("no region for {}", p.region));
    assert_eq!(regions.len(), 1, "{regions:?}");
}

/// The roll of the reported design's second sketch: a circle around the
/// whole face and a smaller one across the face's far end and long edges,
/// its centre 23 below the long face's end and 13 above the short one's.
pub(crate) const ROLL_CENTER: [f64; 2] = [20.0, 77.0];
pub(crate) const ROLL: f64 = 50.0;
pub(crate) const WRAP: f64 = 300.0;
/// The long face's middle, the big circle's centre.
pub(crate) const CENTER_OF_FACE: [f64; 2] = [20.0, 50.0];

/// The block and Sketch F3 on its top face (as [`ring_on_the_face`],
/// without a projection) with the `circles` (centre, diameter); their ids.
pub(crate) fn circles_on_the_face(
    circles: &[([f64; 2], f64)],
) -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": WIDTH, "height": LONG}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    set_face(doc.kernel(), LONG);
    command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": FACE}, "project_face": false}),
    );
    let mut ids: Vec<String> = Vec::new();
    for (center, diameter) in circles {
        let made = command(
            &mut doc,
            json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": center,
                   "diameter": diameter}),
        );
        let s = sketch(&doc, "F3");
        let id = s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "circle")
            .map(|e| e["id"].as_str().unwrap().to_owned())
            .find(|id| !ids.contains(id))
            .unwrap_or_else(|| panic!("no new circle: {made} {s}"));
        ids.push(id);
    }
    (doc, ids)
}

/// The reported design's second sketch: a circle drawn around the whole
/// face is an area of the user's curves with the smaller circle as its
/// hole, and the face's edges cut it into pieces only for older references
/// (mitcad#2197). The Extrude takes two of them: the piece outside the
/// face and the face's piece below the small circle. Shortened, the far end
/// lies inside the small circle and the corners between them are gone:
/// the outside piece's key traces no outline, and with every face edge
/// inside the area no region is bounded by one. The face is still there,
/// so the key finds the area, not "no profile"; the face's piece below the
/// small circle, found exactly, lies in that area and is left out, so that
/// the Extrude takes the area once and not with the piece taken out of it.
#[test]
fn a_face_inside_a_drawn_area_finds_the_area_when_shortened() {
    let (mut doc, ids) = circles_on_the_face(&[(CENTER_OF_FACE, WRAP), (ROLL_CENTER, ROLL)]);
    let (wrap, roll) = (ids[0].clone(), ids[1].clone());
    let names = |key: &RegionKey, id: &str| key.segments().any(|s| s.curve.to_string() == id);
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    // The piece around the face, the only one on the big circle.
    let outside: Vec<RegionKey> = output
        .own
        .earlier()
        .iter()
        .filter(|r| names(&r.profile.key, &wrap))
        .map(|r| r.profile.key.clone())
        .collect();
    assert_eq!(outside.len(), 1, "{outside:?}");
    assert!(names_face_edge(&outside[0]), "{}", outside[0]);
    // The face's piece below the small circle, on the face's near end.
    let below: Vec<RegionKey> = output
        .own
        .earlier()
        .iter()
        .filter(|r| {
            names(&r.profile.key, &roll)
                && !names(&r.profile.key, &wrap)
                && r.profile.key.to_string().contains("F2:side(c1[")
        })
        .map(|r| r.profile.key.clone())
        .collect();
    assert_eq!(below.len(), 1, "{below:?}");
    let keys = vec![outside[0].clone(), below[0].clone()];
    for key in &keys {
        assert!(output.found(key).unwrap().exact, "{key}");
    }
    extrude(&mut doc, &keys);

    shorten(&mut doc);
    extrude_ok(&doc);
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    // The area: the big circle with the small one as its hole.
    let area = output
        .region_info
        .iter()
        .find(|r| r.profile.loops.len() == 2 && names(&r.profile.key, &wrap))
        .unwrap_or_else(|| panic!("no area: {:?}", output.region_info));
    assert!(
        output
            .region_info
            .iter()
            .all(|r| !names_face_edge(&r.profile.key)),
        "a region bounded by the face's edges: {:?}",
        output.region_info
    );
    let found = output
        .found(&outside[0])
        .expect("the outside piece finds the area");
    assert!(!found.exact);
    assert_eq!(found.regions.len(), 1, "{}", found.keys());
    assert_eq!(found.regions[0].profile.key, area.profile.key);
    assert!(output.found(&below[0]).unwrap().exact, "{}", below[0]);
    let profiles: Vec<ProfileRef> = keys
        .iter()
        .map(|k| ProfileRef::new(FeatureUid(3), k.clone()))
        .collect();
    let regions = selected_regions(output, &profiles)
        .unwrap_or_else(|p| panic!("no region for {}", p.region));
    assert_eq!(regions.len(), 1, "{regions:?}");
    assert_eq!(regions[0].loops, area.profile.loops);
}
