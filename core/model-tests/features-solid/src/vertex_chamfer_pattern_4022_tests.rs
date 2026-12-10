// SPDX-License-Identifier: MIT
//! A vertex chamfer (mitcad#3943) among the features of a pattern or mirror
//! (mitcad#4022), with the mock kernel: repeated at the copies of its
//! corners, found by their names (a boss and its corner patterned) or by
//! their places (the chamfer patterned alone), Equal Distance and Three
//! Distances; where no copy of a corner is found, the pattern says so in
//! words. The geometry is checked with the OCCT kernel by
//! cli.vertex_chamfer_pattern.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{Block, block, def, num, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, RegionKey, VertexName};
use mitcad_model::{Document, FeatureStatus};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn cuts(doc: &Document<MockKernel>, feature: FeatureUid) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(&format!("vertex_chamfer {feature} ")))
        .cloned()
        .collect()
}

fn faces(doc: &Document<MockKernel>, body: BodyUid) -> Vec<String> {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The vertex at the far cap of corner i of the rectangle `feature`
/// extruded (between lines i - 1 and i).
fn cap_corner(feature: FeatureUid, region: &RegionKey, i: usize) -> VertexName {
    VertexName::new([
        side(feature, 1, (i + 3) % 4),
        side(feature, 1, i),
        FaceName::end(feature, region.clone()),
    ])
    .unwrap()
}

/// The three edges at that vertex: the one along the extrusion, then the
/// cap's edges of lines i - 1 and i.
fn cap_corner_edges(feature: FeatureUid, region: &RegionKey, i: usize) -> [EdgeName; 3] {
    let before = side(feature, 1, (i + 3) % 4);
    let after = side(feature, 1, i);
    let end = FaceName::end(feature, region.clone());
    [
        EdgeName::new(before.clone(), after.clone()),
        EdgeName::new(before, end.clone()),
        EdgeName::new(after, end),
    ]
}

/// Sketch2 (F3) with a 10 x 10 rectangle at (10, 10) on the block's
/// bottom plane, extruded 30 mm by Extrude2 (F4) into the block: a boss
/// standing above its top.
fn boss(b: &mut Block) -> (FeatureUid, RegionKey) {
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(sketch, [10.0, 10.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let boss = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": 30},
               "operation": "join", "participants": [b.body]}),
    );
    (boss, region)
}

fn row(objects: Value, quantity: u32, distance: f64) -> Value {
    json!({"type": "rectangular_pattern", "objects": {"type": "features", "features": objects},
           "direction1": {"axis": "x", "quantity": quantity, "distance": distance},
           "distance_type": "spacing"})
}

/// A vertex name's copy at element `k` of `pattern`, every face copied.
fn copied(pattern: FeatureUid, k: u32, vertex: &VertexName) -> VertexName {
    VertexName::new(vertex.faces().iter().map(|f| {
        format!("{pattern}:inst{k}({f})")
            .parse::<FaceName>()
            .unwrap()
    }))
    .unwrap()
}

fn copied_edge(pattern: FeatureUid, k: u32, edge: &EdgeName) -> EdgeName {
    let [a, b] = edge.faces();
    let copy = |f: &FaceName| {
        format!("{pattern}:inst{k}({f})")
            .parse::<FaceName>()
            .unwrap()
    };
    EdgeName::new(copy(a), copy(b))
}

#[test]
fn a_patterned_boss_takes_its_vertex_chamfer_to_every_copy() {
    let mut b = block();
    let (boss, region) = boss(&mut b);
    let corner = cap_corner(boss, &region, 0);
    let chamfer = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": b.body, "vertices": [
            {"vertex": corner, "distance": 5}]}),
    );
    assert_eq!(status(&b.doc, chamfer), FeatureStatus::Ok);
    let pattern = add(&mut b.doc, row(json!([boss, chamfer]), 3, 20.0));
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    // Both copies' corners in one operation, named as the copies' faces
    // are; the new faces are the pattern's.
    let (one, two) = (copied(pattern, 1, &corner), copied(pattern, 2, &corner));
    assert_eq!(
        cuts(&b.doc, pattern),
        [format!("vertex_chamfer {pattern} {one}=5; {two}=5")]
    );
    let named = faces(&b.doc, b.body);
    for vertex in [&one, &two] {
        let face = format!("{pattern}:vertex({vertex})");
        assert!(named.contains(&face), "{face}: {named:?}");
    }
    assert!(
        b.doc.warnings(pattern).is_empty(),
        "{:?}",
        b.doc.warnings(pattern)
    );

    // Three Distances: each copy's edges with the original's distances.
    let edges = cap_corner_edges(boss, &region, 0);
    b.doc
        .edit_feature(
            chamfer,
            &def(json!({"type": "chamfer", "body": b.body, "vertices": [
                {"vertex": corner, "distances": [
                    {"edge": edges[0], "distance": 2}, {"edge": edges[1], "distance": 3},
                    {"edge": edges[2], "distance": 4}]}]})),
        )
        .unwrap();
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    let three = |k: u32| {
        let e = edges.each_ref().map(|e| copied_edge(pattern, k, e));
        format!(
            "{}=[{}:2, {}:3, {}:4]",
            copied(pattern, k, &corner),
            e[0],
            e[1],
            e[2]
        )
    };
    assert_eq!(
        cuts(&b.doc, pattern).last().unwrap(),
        &format!("vertex_chamfer {pattern} {}; {}", three(1), three(2))
    );
    assert!(
        b.doc.warnings(pattern).is_empty(),
        "{:?}",
        b.doc.warnings(pattern)
    );

    // A mirror of the boss and its corner: the image's corner.
    b.doc.undo();
    b.doc.undo();
    let mirror = add(
        &mut b.doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": [boss, chamfer]},
               "plane": {"origin": [30, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_eq!(status(&b.doc, mirror), FeatureStatus::Ok);
    let image = copied(mirror, 1, &corner);
    assert_eq!(
        cuts(&b.doc, mirror).last().unwrap(),
        &format!("vertex_chamfer {mirror} {image}=5")
    );
    let named = faces(&b.doc, b.body);
    let face = format!("{mirror}:vertex({image})");
    assert!(named.contains(&face), "{face}: {named:?}");
}

#[test]
fn a_vertex_chamfer_patterned_alone_finds_its_corners_by_their_place() {
    let mut b = block();
    let (start, next) = (
        cap_corner(b.extrude, &b.region, 0),
        cap_corner(b.extrude, &b.region, 1),
    );
    let chamfer = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": b.body, "vertices": [
            {"vertex": start, "distance": 5}]}),
    );
    assert_eq!(status(&b.doc, chamfer), FeatureStatus::Ok);

    // Without the corners' places, no copy finds its corner: the pattern
    // fails in words.
    let pattern = add(&mut b.doc, row(json!([chamfer]), 2, 60.0));
    assert!(
        matches!(status(&b.doc, pattern), FeatureStatus::Failed(m)
            if m.contains("no copy of the corners Chamfer1 cuts off is on a body")),
        "{:?}",
        status(&b.doc, pattern)
    );
    b.doc.undo();

    // The block's corners where they are: the copy moved 60 mm along x
    // is the next corner, the one 120 mm along reaches no corner and is
    // left out with a warning.
    b.doc.kernel().vertex_points.borrow_mut().extend([
        (start.to_string(), [0.0, 0.0, 20.0]),
        (next.to_string(), [60.0, 0.0, 20.0]),
    ]);
    let pattern = add(&mut b.doc, row(json!([chamfer]), 3, 60.0));
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    assert_eq!(
        cuts(&b.doc, pattern),
        [format!("vertex_chamfer {pattern} {next}=5")]
    );
    let named = faces(&b.doc, b.body);
    let face = format!("{pattern}:vertex({next})");
    assert!(named.contains(&face), "{face}: {named:?}");
    let warnings = b.doc.warnings(pattern).join("; ");
    assert!(
        warnings.contains(
            "Chamfer1 is not repeated where the copies lack the corners it cuts off (element 2)"
        ),
        "{warnings}"
    );
}
