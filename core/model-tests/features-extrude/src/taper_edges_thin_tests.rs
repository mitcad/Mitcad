// SPDX-License-Identifier: MIT
//! Taper Edges of Thin Extrude of body geometry and along sketch curves,
//! and with a profile offset (mitcad#4001, follow-up of mitcad#3910;
//! GitHub mitcad/Mitcad#1349), with the mock kernel: what reaches the
//! kernel when the picks are edges of a body face whose boundary the thin
//! walls go around (the face's `c<k>`, the k-th boundary edge), edges the
//! thin walls follow (`c<k>`, the k-th edge listed), sketch curves the thin
//! walls follow (the curve itself), and sketch curves of an offset profile
//! (the offset pieces keep their curve's names); in preview and commit
//! alike, saved and opened again; a pick that is not among the edges fails
//! in words.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{Block, block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, RegionKey, RoleKey};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn preview(doc: &mut Document<MockKernel>, value: &Value) -> Value {
    let command = json!({"cmd": "add_feature", "def": value});
    let report: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    doc.clear_preview();
    report
}

/// The block's top face, `F2:end(<region>)`.
fn top(b: &Block) -> String {
    format!("F2:end({})", b.region)
}

/// The edge between the block's top and its side along `segment`.
fn top_edge(b: &Block, segment: &str) -> EdgeName {
    format!("E{{{}|F2:side({segment})}}", top(b))
        .parse()
        .expect("an edge name")
}

/// The block's top edges (60 x 40 at z 20) in order around the top (y 0,
/// x 60, y 40, x 0), each with its line in the mock's `named_curves`, and
/// the top face's boundary for the mock's `face_boundary` in that order.
fn top_edges(b: &Block) -> Vec<EdgeName> {
    let corners = [
        [0.0, 0.0, 20.0],
        [60.0, 0.0, 20.0],
        [60.0, 40.0, 20.0],
        [0.0, 40.0, 20.0],
    ];
    let segments = ["c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"];
    let mut edges = Vec::new();
    let mut boundary = Vec::new();
    for (i, segment) in segments.iter().enumerate() {
        let edge = top_edge(b, segment);
        let line = Curve3::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        };
        b.doc
            .kernel()
            .named_curves
            .borrow_mut()
            .insert(edge.to_string(), line.clone());
        boundary.push((edge.clone(), line));
        edges.push(edge);
    }
    b.doc
        .kernel()
        .face_boundaries
        .borrow_mut()
        .insert(top(b), boundary);
    edges
}

/// Walls of 1 mm on side 1, 2 mm up with a Taper Angle of 0.1, from the
/// block's top face or along `edges` of the block, joined to it.
fn thin_walls(b: &Block, edges: Option<&[EdgeName]>, taper_edges: Value) -> Value {
    let mut walls = json!({"location": "side1", "thickness": 1});
    let mut value = json!({"type": "extrude",
                           "extent": {"type": "distance", "distance": 2, "taper": 0.1},
                           "taper_edges": taper_edges, "operation": "join"});
    match edges {
        Some(edges) => {
            let names: Vec<String> = edges.iter().map(ToString::to_string).collect();
            walls["edges"] = json!({"body": b.body, "edges": names});
        }
        None => value["profile_face"] = json!({"body": b.body, "face": top(b)}),
    }
    value["thin"] = walls;
    value
}

/// The walls a spec's first side leans, `<face> <taper>` each: what
/// follows ` walls [` up to the `]` that closes it.
fn leaned(spec: &str) -> Vec<String> {
    let Some(start) = spec.find(" walls [") else {
        return Vec::new();
    };
    let rest = &spec[start + " walls [".len()..];
    let mut depth = 0usize;
    let mut end = rest.len();
    for (i, c) in rest.char_indices() {
        match c {
            '[' => depth += 1,
            ']' if depth == 0 => {
                end = i;
                break;
            }
            ']' => depth -= 1,
            _ => {}
        }
    }
    rest[..end].split(", ").map(str::to_owned).collect()
}

#[test]
fn a_thin_extrude_of_a_body_face_leans_the_walls_of_its_picked_edges() {
    let mut b = block();
    let edges = top_edges(&b);
    // The top's edge along y = 0 is its boundary's first: the walls of
    // `c1` on both sides of it lean, by the Taper Angle.
    let value = thin_walls(&b, None, json!({"side1": [{"edges": [edges[0]]}]}));
    let report = preview(&mut b.doc, &value);
    assert_eq!(report["status"], "ok", "{report}");
    let previewed = last_spec(&b.doc);
    assert!(
        previewed.starts_with(
            "extrude F3 along [0.0, 0.0, 1.0] from offset 0: distance 2 taper 0.1 thin Side1 1 walls ["
        ),
        "{previewed}"
    );
    let walls = leaned(&previewed);
    for role in ["outer", "inner"] {
        assert!(
            walls
                .iter()
                .any(|w| w.starts_with(&format!("F3:{role}(c1")) && w.ends_with(" 0.1")),
            "{role}: {walls:?}"
        );
    }
    for wall in &walls {
        assert!(
            ["F3:side(c1", "F3:outer(c1", "F3:inner(c1"]
                .iter()
                .any(|p| wall.starts_with(p) && !wall.starts_with(&format!("{p}0"))),
            "only c1's walls lean: {walls:?}"
        );
        assert!(wall.ends_with(" 0.1"), "{walls:?}");
    }
    let uid = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(
        last_spec(&b.doc),
        previewed,
        "the commit builds what the preview showed"
    );

    // Two edges by different signed angles: the third edge its own.
    let value = thin_walls(
        &b,
        None,
        json!({"side1": [{"edges": [edges[0]]}, {"edges": [edges[2]], "taper": -0.05}]}),
    );
    b.doc.edit_feature(uid, &def(value)).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let walls = leaned(&last_spec(&b.doc));
    assert!(
        walls
            .iter()
            .any(|w| w.starts_with("F3:outer(c1") && w.ends_with(" 0.1")),
        "{walls:?}"
    );
    assert!(
        walls
            .iter()
            .any(|w| w.starts_with("F3:inner(c3") && w.ends_with(" -0.05")),
        "{walls:?}"
    );
    assert!(
        !walls
            .iter()
            .any(|w| w.contains(":outer(c2") || w.contains(":outer(c4")),
        "{walls:?}"
    );

    // Saved and opened again: the same picks lean the same walls.
    let built = last_spec(&b.doc);
    let saved = b.doc.to_json();
    let kernel = MockKernel::default();
    *kernel.named_curves.borrow_mut() = b.doc.kernel().named_curves.borrow().clone();
    *kernel.face_boundaries.borrow_mut() = b.doc.kernel().face_boundaries.borrow().clone();
    let mut loaded = Document::from_json(&saved, kernel).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, uid), FeatureStatus::Ok);
    assert_eq!(last_spec(&loaded), built);

    // An edge of the block that does not bound the face (one of its
    // bottom's) fails in words; the picks stay stored.
    let bottom: EdgeName = format!("E{{F2:start({})|F2:side(c1[c4,c2])}}", b.region)
        .parse()
        .expect("an edge name");
    let value = thin_walls(&b, None, json!({"side1": [{"edges": [bottom]}]}));
    b.doc.edit_feature(uid, &def(value)).unwrap();
    let message = error(&b.doc, uid);
    assert!(message.contains("does not bound face"), "{message}");
    assert!(b.doc.to_json().contains("F2:start("));
}

#[test]
fn thin_walls_along_body_edges_lean_the_walls_of_the_picked_edges() {
    let mut b = block();
    let edges = top_edges(&b);
    // Walls along the top's first two edges (c1, c2 in their order); the
    // second picked: its walls on both sides by its own angle.
    let value = thin_walls(
        &b,
        Some(&edges[..2]),
        json!({"side1": [{"edges": [edges[1]], "taper": -0.05}]}),
    );
    let report = preview(&mut b.doc, &value);
    assert_eq!(report["status"], "ok", "{report}");
    let expected = "extrude F3 along [0.0, 0.0, 1.0] from offset 0: distance 2 taper 0.1 thin Side1 1 walls [F3:outer(c2) -0.05, F3:inner(c2) -0.05]; chains c1>c2 open from [0, 0, 20]";
    assert_eq!(last_spec(&b.doc), expected);
    let uid = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(last_spec(&b.doc), expected);

    // Both edges by the Taper Angle, in one set.
    let value = thin_walls(
        &b,
        Some(&edges[..2]),
        json!({"side1": [{"edges": [edges[0], edges[1]]}]}),
    );
    b.doc.edit_feature(uid, &def(value)).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).contains(
            "walls [F3:outer(c1) 0.1, F3:inner(c1) 0.1, F3:outer(c2) 0.1, F3:inner(c2) 0.1]"
        ),
        "{}",
        last_spec(&b.doc)
    );

    // An edge the walls do not follow fails in words.
    let value = thin_walls(
        &b,
        Some(&edges[..2]),
        json!({"side1": [{"edges": [edges[2]]}]}),
    );
    b.doc.edit_feature(uid, &def(value)).unwrap();
    let message = error(&b.doc, uid);
    assert!(
        message.contains("is not one of the edges the thin walls follow"),
        "{message}"
    );
    // One edge in two sets: refused when the definition is checked, as
    // one curve in two sets is.
    let value = thin_walls(
        &b,
        Some(&edges[..2]),
        json!({"side1": [{"edges": [edges[0]]}, {"edges": [edges[0]], "taper": 0.2}]}),
    );
    let message = b
        .doc
        .edit_feature(uid, &def(value))
        .expect_err("refused")
        .to_string();
    assert!(message.contains("selected twice"), "{message}");
}

#[test]
fn thin_walls_along_sketch_curves_lean_the_walls_of_the_picked_curves() {
    let mut b = block();
    // Walls along the rectangle's c1 and c2 of Sketch1, c2's leaned.
    let value = json!({"type": "extrude",
                       "extent": {"type": "distance", "distance": 10, "taper": 0.1},
                       "thin": {"location": "center", "thickness": 2,
                                "curves": {"sketch": b.sketch, "curves": ["c1", "c2"]}},
                       "taper_edges": {"side1": [{"curves": ["c2"]}]},
                       "operation": "new_body"});
    let uid = add(&mut b.doc, value.clone());
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(
        spec.contains("thin Center 2 walls [F3:outer(c2) 0.1, F3:inner(c2) 0.1]; chains "),
        "{spec}"
    );
    // A curve the walls do not follow fails in words.
    let mut other = value;
    other["taper_edges"] = json!({"side1": [{"curves": ["c3"]}]});
    b.doc.edit_feature(uid, &def(other)).unwrap();
    let message = error(&b.doc, uid);
    assert!(
        message.contains("bounds none of the extrusion's profiles"),
        "{message}"
    );
}

/// The walls of `feature` swept from curve `curve` of `region`, each with
/// `taper` as the mock writes it: `side`, `outer` and `inner`.
fn region_walls(feature: FeatureUid, region: &RegionKey, curve: &str, taper: &str) -> String {
    region
        .segments()
        .filter(|s| s.curve.to_string() == curve)
        .flat_map(|s| {
            ["side", "outer", "inner"].map(|role| {
                let face = FaceName::new(feature, role, Some(RoleKey::Segment(s.clone())));
                format!("{face} {taper}")
            })
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[test]
fn a_profile_offset_carries_the_picks_to_the_offset_pieces_of_their_curves() {
    let mut b = block();
    let value = json!({"type": "extrude",
                       "profiles": [{"sketch": b.sketch, "region": b.region}],
                       "profile_offset": {"distance": 2},
                       "extent": {"type": "distance", "distance": 10, "taper": 0.1},
                       "taper_edges": {"side1": [{"curves": ["c1"]},
                                                 {"curves": ["c3"], "taper": -0.05}]},
                       "operation": "new_body"});
    let report = preview(&mut b.doc, &value);
    assert_eq!(report["status"], "ok", "{report}");
    let uid = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(b.doc.kernel().count("offset_regions") > 0);
    // The offset rectangle's sides keep their curves' names: c1's and c3's
    // walls lean, each by its set's angle.
    let spec = last_spec(&b.doc);
    assert!(
        spec.ends_with(&format!(
            "distance 10 taper 0.1 walls [{}, {}]",
            region_walls(uid, &b.region, "c1", "0.1"),
            region_walls(uid, &b.region, "c3", "-0.05")
        )),
        "{spec}"
    );

    // Inward, the same picks.
    let inward = json!({"type": "extrude",
                        "profiles": [{"sketch": b.sketch, "region": b.region}],
                        "profile_offset": {"distance": 2, "inward": true},
                        "extent": {"type": "distance", "distance": 10, "taper": 0.1},
                        "taper_edges": {"side1": [{"curves": ["c2"]}]},
                        "operation": "new_body"});
    b.doc.edit_feature(uid, &def(inward)).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert!(
        last_spec(&b.doc).ends_with(&format!(
            "walls [{}]",
            region_walls(uid, &b.region, "c2", "0.1")
        )),
        "{}",
        last_spec(&b.doc)
    );
}
