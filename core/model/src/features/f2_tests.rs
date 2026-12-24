// SPDX-License-Identifier: MIT
//! The face features (F2) in a document with the mock kernel: references,
//! checks, unsupported options, bodies a split creates, and names that
//! later features refer to.

use serde_json::{Value, json};

use crate::FeatureStatus;
use crate::features::SketchPlane;
use crate::ids::{BodyUid, FeatureUid};
use crate::test_support::{Block, block, corner, def, extrude, num, side, top_edge};
use crate::topo::{EdgeName, FaceName};

/// Adds a feature; the definition is built before the document is borrowed.
macro_rules! add {
    ($b:ident, $value:expr $(,)?) => {{
        let value: Value = $value;
        $b.doc.add_feature(&def(value), None).map(|added| added.uid)
    }};
}

fn status(b: &Block, uid: FeatureUid) -> FeatureStatus {
    b.doc.status(uid).cloned().expect("recomputed")
}

fn history(b: &Block, body: BodyUid) -> String {
    b.doc
        .body_shape(body)
        .map_or_else(|| "none".to_owned(), |s| s.history.clone())
}

fn top(b: &Block) -> FaceName {
    FaceName::end(b.extrude, b.region.clone())
}

#[test]
fn fillet_sets_and_unsupported_options() {
    let mut b = block();
    let set = |edge: &EdgeName, size: Value| json!({"edges": [edge], "size": size});
    let fillet = add!(
        b,
        json!({"type": "fillet", "body": b.body, "sets": [
            set(&corner(b.extrude, 1, 0), json!({"type": "constant", "radius": 5.0})),
            set(&corner(b.extrude, 1, 2), json!({"type": "chord_length", "length": 2.0})),
            {"faces": [top(&b)], "size": {"type": "variable", "start": 1.0, "end": 2.0}}]}),
    )
    .unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    assert!(history(&b, b.body).starts_with("fillet(prism(F2:0..20),5;ChordLength"));
    // The parameters are the set's slots.
    let names: Vec<String> = b
        .doc
        .parameters()
        .iter()
        .map(|p| p.comment().to_owned())
        .collect();
    assert!(names.contains(&"Fillet1 radius".to_owned()), "{names:?}");
    assert!(
        names.contains(&"Fillet1 chord_length".to_owned()),
        "{names:?}"
    );
    assert!(
        names.contains(&"Fillet1 end_radius".to_owned()),
        "{names:?}"
    );

    // G2 with its weight, asymmetric distances on a reference face and mid
    // radii reach the kernel (P6).
    for (set, expected) in [
        (
            json!({"size": {"type": "constant", "radius": 1.0}, "continuity": "curvature",
                   "tangency_weight": 1.5}),
            "1,G2 weight 1.5",
        ),
        // The cross-section of two quartic spans (mitcad#3878).
        (
            json!({"size": {"type": "constant", "radius": 1.0}, "continuity": "curvature",
                   "tangency_weight": 2.0, "section": "two_span"}),
            "1,G2 weight 2 two-span",
        ),
        // A tangent set's weight, its conic's (mitcad#4862).
        (
            json!({"size": {"type": "constant", "radius": 1.0}, "tangency_weight": 2.0}),
            "1,weight 2",
        ),
        (
            json!({"size": {"type": "asymmetric", "distance1": 1.0, "distance2": 2.0, "flip": true},
                   "reference_face": side(b.extrude, 1, 1)}),
            "Asymmetric { distance1: 1.0, distance2: 2.0, reference: Some(",
        ),
        (
            json!({"size": {"type": "variable", "start": 1.0, "end": 2.0,
                   "mid": [{"position": 0.5, "radius": 3.0}]}}),
            "mid: [(0.5, 3.0)]",
        ),
        // A spline radius (mitcad#464).
        (
            json!({"size": {"type": "spline", "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                   "radii": [1.0, 3.0, 2.0]}}),
            "Spline { start_vertex: None, knots: [0.0, 0.0, 0.0, 1.0, 1.0, 1.0], radii: [1.0, 3.0, 2.0] }",
        ),
    ] {
        let mut set = set;
        set["edges"] = json!([corner(b.extrude, 1, 1)]);
        let uid = add!(b, json!({"type": "fillet", "body": b.body, "sets": [set]}),).unwrap();
        assert_eq!(status(&b, uid), FeatureStatus::Ok);
        let made = history(&b, b.body);
        assert!(made.contains(expected), "{made}");
        b.doc.delete_feature(uid, false).unwrap();
    }
    // The weight's range and the reference face's use are checked.
    for (set, error) in [
        (
            json!({"size": {"type": "constant", "radius": 1.0}, "continuity": "curvature",
                   "tangency_weight": 3.0}),
            "tangency weight must be between 0.1 and 2",
        ),
        (
            json!({"size": {"type": "constant", "radius": 1.0}, "section": "two_span"}),
            "cross-section shape is taken only with curvature continuity",
        ),
        (
            json!({"size": {"type": "constant", "radius": 1.0},
                   "reference_face": side(b.extrude, 1, 1)}),
            "only for asymmetric fillets",
        ),
    ] {
        let mut set = set;
        set["edges"] = json!([corner(b.extrude, 1, 1)]);
        let message = add!(b, json!({"type": "fillet", "body": b.body, "sets": [set]}))
            .unwrap_err()
            .to_string();
        assert!(message.contains(error), "{message}");
    }
    assert!(history(&b, b.body).starts_with("fillet(prism"));
}

#[test]
fn fillet_and_chamfer_checks() {
    let mut b = block();
    let edge = corner(b.extrude, 1, 0);
    for (value, expected) in [
        (
            json!({"type": "fillet", "body": b.body, "sets": [
                {"edges": [edge], "size": {"type": "constant", "radius": 1.0}},
                {"edges": [edge], "size": {"type": "constant", "radius": 2.0}}]}),
            "sets[1]: edge",
        ),
        (
            json!({"type": "fillet", "body": b.body, "sets": [
                {"size": {"type": "constant", "radius": 1.0}}]}),
            "no edges selected",
        ),
        (
            json!({"type": "fillet", "body": b.body, "sets": [
                {"edges": [edge], "size": {"type": "variable", "start": 1.0, "end": 2.0,
                 "mid": [{"position": 1.5, "radius": 3.0}]}}]}),
            "between 0 and 1",
        ),
        (
            json!({"type": "fillet", "body": b.body, "sets": [
                {"edges": [edge], "size": {"type": "spline", "knots": [0.0, 0.0, 1.0],
                 "radii": [1.0, 2.0]}}]}),
            "degree 1 to 3",
        ),
        (
            json!({"type": "fillet", "body": b.body, "sets": [
                {"edges": [edge], "size": {"type": "spline", "knots": [0.0, 0.0, 1.0, 1.0],
                 "radii": [1.0, 0.0]}}]}),
            "fillet control radius must be greater than zero",
        ),
        (
            json!({"type": "fillet", "body": b.body, "sets": [
                {"edges": [edge], "size": {"type": "spline", "knots": [0.0, 0.0, 1.0, 1.0],
                 "radii": [1.0, 2.0]}, "continuity": "curvature"}]}),
            "not taken with curvature continuity",
        ),
        (
            json!({"type": "fillet", "body": b.body, "sets": [
                {"faces": ["F9:side(c1)"], "size": {"type": "constant", "radius": 1.0}}]}),
            "face F9:side(c1): feature F9 does not exist",
        ),
        (
            json!({"type": "chamfer", "body": b.body, "sets": [
                {"edges": [edge], "size": {"type": "two_distances", "distance1": 1.0, "distance2": 0.0},
                 "reference_face": side(b.extrude, 1, 0)}]}),
            "chamfer distance must be greater than zero",
        ),
    ] {
        // The agents' text, with the names (mitcad#1612).
        let error =
            crate::notice::FeatureError::from_text(&add!(b, value).unwrap_err().to_string())
                .agent_text()
                .to_owned();
        assert!(error.contains(expected), "{error}");
    }

    // A chamfer set with a reference face reaches the kernel with it, and so
    // does the corner type.
    let chamfer = add!(
        b,
        json!({"type": "chamfer", "body": b.body, "sets": [
            {"edges": [edge], "size": {"type": "two_distances", "distance1": 1.0, "distance2": 3.0},
             "reference_face": side(b.extrude, 1, 0)}]}),
    )
    .unwrap();
    assert_eq!(status(&b, chamfer), FeatureStatus::Ok);
    assert!(history(&b, b.body).contains(&format!(",on {}", side(b.extrude, 1, 0))));
    let miter = add!(
        b,
        json!({"type": "chamfer", "body": b.body, "edges": [corner(b.extrude, 1, 2)],
               "size": {"type": "equal_distance", "distance": 1.0}, "corner": "miter"}),
    )
    .unwrap();
    assert_eq!(status(&b, miter), FeatureStatus::Ok);
    assert!(history(&b, b.body).contains(",Miter corners"));
}

#[test]
fn shell_faces_are_references_for_later_features() {
    let mut b = block();
    let shell = add!(
        b,
        json!({"type": "shell", "body": b.body, "faces": [top(&b)], "inside": 2.0}),
    )
    .unwrap();
    assert_eq!(status(&b, shell), FeatureStatus::Ok);
    assert_eq!(history(&b, b.body), "shell(prism(F2:0..20),2,0)");
    // The inner wall of side 0 meets the inner bottom.
    let inner = |face: FaceName| {
        FaceName::new(
            shell,
            "offset",
            Some(crate::topo::RoleKey::Face(Box::new(face))),
        )
    };
    let wall = inner(side(b.extrude, 1, 0));
    let fillet = add!(
        b,
        json!({"type": "fillet", "body": b.body, "sets": [
            {"faces": [wall], "size": {"type": "constant", "radius": 0.5}}]}),
    )
    .unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    // The shell cannot be deleted while the fillet refers to its face.
    let error = b.doc.delete_feature(shell, false).unwrap_err().to_string();
    assert!(error.contains("is used by"), "{error}");

    // The end of the wall at the removed top.
    let cap = FaceName::new(
        shell,
        "offset_cap",
        Some(crate::topo::RoleKey::Face(Box::new(top(&b)))),
    );
    let chamfer = add!(
        b,
        json!({"type": "chamfer", "body": b.body, "sets": [
            {"faces": [cap], "size": {"type": "equal_distance", "distance": 0.2}}]}),
    )
    .unwrap();
    assert_eq!(status(&b, chamfer), FeatureStatus::Ok);

    // Neither thickness, or a negative one, is rejected.
    for value in [
        json!({"type": "shell", "body": b.body}),
        json!({"type": "shell", "body": b.body, "inside": 0.0}),
        json!({"type": "shell", "body": b.body, "inside": -1.0, "outside": 2.0}),
    ] {
        let error = add!(b, value).unwrap_err().to_string();
        assert!(error.contains("thickness"), "{error}");
    }
}

/// A shell whose wall does not fit under some faces (parts no thicker than
/// the wall, left solid, mitcad#1233) succeeds with the kernel's note as its
/// warning; the outside keeps its names.
#[test]
fn shell_warns_where_the_wall_does_not_fit() {
    let mut b = block();
    const NOTE: &str = "the wall does not fit under face F2:side(c1); it is left solid there";
    b.doc
        .kernel()
        .notes
        .borrow_mut()
        .insert("shell", NOTE.to_owned());
    let shell = add!(
        b,
        json!({"type": "shell", "body": b.body, "faces": [top(&b)], "inside": 3.0}),
    )
    .unwrap();
    assert_eq!(status(&b, shell), FeatureStatus::Ok);
    assert_eq!(b.doc.warnings(shell), [NOTE.to_owned()]);
    // The outside face the note names is a reference as before.
    let fillet = add!(
        b,
        json!({"type": "fillet", "body": b.body, "sets": [
            {"faces": [side(b.extrude, 1, 0)], "size": {"type": "constant", "radius": 0.5}}]}),
    )
    .unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    assert!(b.doc.warnings(fillet).is_empty());
}

#[test]
fn missing_faces_are_explained() {
    let mut b = block();
    let gone = FaceName::end(FeatureUid(1), b.region.clone());
    let delete = add!(
        b,
        json!({"type": "delete_face", "body": b.body, "faces": [gone]}),
    )
    .unwrap();
    let FeatureStatus::Failed(message) = status(&b, delete) else {
        panic!("expected a failure");
    };
    assert_eq!(message, format!("the body has no face {gone}"));
    // The person reads a whole message without the name (mitcad#1626).
    assert_eq!(message.message, "the body has no such face");

    // A face the kernel lost after a feature.
    let mut b = block();
    let offset = add!(
        b,
        json!({"type": "delete_face", "body": b.body, "faces": [side(b.extrude, 1, 0)]}),
    )
    .unwrap();
    assert_eq!(status(&b, offset), FeatureStatus::Ok);
    let after = add!(
        b,
        json!({"type": "offset_face", "body": b.body, "faces": [side(b.extrude, 1, 0)],
               "distance": 1.0}),
    )
    .unwrap();
    let FeatureStatus::Failed(message) = status(&b, after) else {
        panic!("expected a failure");
    };
    assert!(
        message.contains("no longer exists after DeleteFace1"),
        "{message}"
    );
    // One template for the person: "a face" is no value of another
    // (mitcad#1626).
    assert_eq!(message.message, "a face no longer exists after DeleteFace1");

    // Replace face is not in the mock kernel: unsupported, with the mark.
    let replace = add!(
        b,
        json!({"type": "replace_face", "body": b.body, "faces": [top(&b)],
               "target": {"type": "plane", "origin": [0.0, 0.0, 25.0], "normal": [0.0, 0.0, 2.0]}}),
    )
    .unwrap();
    assert!(matches!(status(&b, replace),
        FeatureStatus::Failed(m) if m == "unsupported: the geometry kernel does not support replace face"));
}

/// A face of a feature that is suppressed: the person reads one whole
/// message with the feature's name as its only value, agents the face's
/// name too (mitcad#1626).
#[test]
fn a_face_of_a_suppressed_feature_is_one_whole_message() {
    let mut b = block();
    let (_, region, join) = b.join_boss();
    let gone = FaceName::end(join, region);
    let delete = add!(
        b,
        json!({"type": "delete_face", "body": b.body, "faces": [gone]}),
    )
    .unwrap();
    b.doc.set_suppressed(join, true).unwrap();
    let name = b.doc.feature(join).expect("the join").name.clone();
    let FeatureStatus::Failed(message) = status(&b, delete) else {
        panic!("expected a failure");
    };
    assert_eq!(
        message.message,
        format!("a face does not exist because {name} is suppressed")
    );
    assert_eq!(
        message,
        format!("face {gone} does not exist because {name} is suppressed")
    );
}

#[test]
fn replace_face_targets_any_surface_of_another_body() {
    let mut b = block();
    // A second body: Extrude2 (F3) of the same rectangle.
    let other = add!(
        b,
        json!({"type": "extrude", "profiles": [{"sketch": b.sketch, "region": b.region}],
               "extent": {"type": "distance", "distance": 30.0}, "operation": "new_body"}),
    )
    .unwrap();
    let other_body = BodyUid::new(other, 0);
    let other_side = side(other, 1, 0);
    // A face (of any surface type) or a body passes the check; the mock
    // kernel has no replace face.
    for target in [
        json!({"body": other_body, "face": other_side}),
        json!({"body": other_body}),
        json!({"body": b.body, "face": side(b.extrude, 1, 0)}),
    ] {
        let uid = add!(
            b,
            json!({"type": "replace_face", "body": b.body, "faces": [top(&b)], "target": target}),
        )
        .unwrap();
        assert!(
            matches!(status(&b, uid), FeatureStatus::Failed(m) if m.starts_with("unsupported:"))
        );
    }
    let saved = serde_json::to_value(def(json!({"type": "replace_face", "body": b.body,
        "faces": [top(&b)], "target": {"body": other_body}})))
    .unwrap();
    assert_eq!(saved["target"], json!({"body": other_body.to_string()}));
    for (target, offset, expected) in [
        (
            json!({"body": b.body}),
            None,
            "the target: body F2.b0 cannot replace its own faces",
        ),
        (
            json!({"body": other_body, "face": other_side}),
            Some(2.0),
            "only a plane can be offset",
        ),
        (
            json!({"sketch": b.sketch, "curve": "c1"}),
            None,
            "is not a plane, a face or a body",
        ),
    ] {
        let mut value =
            json!({"type": "replace_face", "body": b.body, "faces": [top(&b)], "target": target});
        if let Some(offset) = offset {
            value["offset"] = json!(offset);
        }
        // The agents' text, with the names (mitcad#1612).
        let error =
            crate::notice::FeatureError::from_text(&add!(b, value).unwrap_err().to_string())
                .agent_text()
                .to_owned();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn split_body_creates_bodies_named_like_new_bodies() {
    let mut b = block();
    let split = add!(
        b,
        json!({"type": "split_body", "bodies": [b.body],
               "tool": {"type": "origin_plane", "plane": "yz", "offset": 20.0}}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    let bodies: Vec<(BodyUid, String)> = b
        .doc
        .bodies()
        .iter()
        .map(|v| (v.uid, v.name.clone()))
        .collect();
    assert_eq!(
        bodies,
        vec![
            (b.body, "Body1".to_owned()),
            (BodyUid::new(split, 0), "Body2".to_owned())
        ]
    );
    assert_eq!(history(&b, b.body), "split(prism(F2:0..20))#0");
    // The offset is the split's parameter; a later feature works on the new body.
    let parameters = b.doc.parameters();
    let offset = parameters
        .iter()
        .find(|p| parameters.owner(p.id()) == Some(split))
        .unwrap();
    assert_eq!(offset.comment(), "SplitBody1 offset");
    let piece = BodyUid::new(split, 0);
    let fillet = add!(
        b,
        json!({"type": "fillet", "body": piece, "edges": [top_edge(b.extrude, 1, &b.region, 0)],
               "radius": 1.0}),
    )
    .unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    assert!(history(&b, piece).starts_with("fillet(split(prism(F2:0..20))#1"));

    for (value, expected) in [
        (
            json!({"type": "split_body", "bodies": [b.body], "tool": {"type": "body", "body": b.body}}),
            "cannot split itself",
        ),
        (
            json!({"type": "split_body", "bodies": [],
                   "tool": {"type": "plane", "origin": [0.0, 0.0, 0.0], "normal": [1.0, 0.0, 0.0]}}),
            "no bodies",
        ),
        (
            json!({"type": "split_body", "bodies": [b.body],
                   "tool": {"type": "plane", "origin": [0.0, 0.0, 0.0], "normal": [0.0, 0.0, 0.0]}}),
            "normal is zero",
        ),
        (
            json!({"type": "draft", "body": b.body, "faces": [side(b.extrude, 1, 0)],
                   "plane": {"type": "body", "body": b.body}, "angle": 0.1}),
            "the fixed plane: body F2.b0 is not a plane or a planar face",
        ),
        (
            json!({"type": "split_face", "body": b.body, "faces": [top(&b)],
                   "tool": {"type": "sketch", "sketch": b.sketch, "curves": ["c9"]}}),
            "has no curve c9",
        ),
        (
            json!({"type": "split_body", "bodies": [b.body], "tool": {"body": b.body,
                   "face": top(&b)}, "offset": 2.0}),
            "only a plane can be offset",
        ),
    ] {
        // The agents' text, with the names (mitcad#1612).
        let error =
            crate::notice::FeatureError::from_text(&add!(b, value).unwrap_err().to_string())
                .agent_text()
                .to_owned();
        assert!(error.contains(expected), "{error}");
    }
    // A splitting face names its body: the earlier form without one is not
    // read (the other face features take their own body).
    let error = serde_json::from_value::<crate::features::FeatureDef<crate::ValueInput>>(
        json!({"type": "split_body", "bodies": [b.body], "tool": {"type": "face", "face": top(&b)}}),
    )
    .unwrap_err();
    assert!(error.to_string().contains("needs its body"), "{error}");
}

#[test]
fn earlier_tool_forms_are_read_and_written_unified() {
    let b = block();
    let read = |value: Value| serde_json::to_value(def(value)).unwrap();
    // The origin plane's offset moves to the feature.
    let split = read(json!({"type": "split_body", "bodies": [b.body],
                            "tool": {"type": "origin_plane", "plane": "yz", "offset": 20.0}}));
    assert_eq!(split["tool"], json!("yz"));
    assert_eq!(split["offset"], json!(20.0));
    // A face without a body is on the feature's own body.
    let draft = read(
        json!({"type": "draft", "body": b.body, "faces": [side(b.extrude, 1, 0)],
                            "plane": {"type": "face", "face": top(&b)}, "angle": 0.1}),
    );
    assert_eq!(
        draft["plane"],
        json!({"body": b.body.to_string(), "face": top(&b).to_string()})
    );
    // Sketch curves' direction moves to the feature.
    let face = read(
        json!({"type": "split_face", "body": b.body, "faces": [top(&b)],
                           "tool": {"type": "sketch", "sketch": b.sketch, "curves": ["c1"],
                                    "direction": [0.0, 0.0, 1.0]}}),
    );
    assert_eq!(
        face["tool"],
        json!({"sketch": b.sketch.to_string(), "curve": "c1"})
    );
    assert_eq!(face["direction"], json!([0.0, 0.0, 1.0]));
    let fixed = read(
        json!({"type": "replace_face", "body": b.body, "faces": [top(&b)],
                            "target": {"type": "plane", "origin": [0.0, 0.0, 25.0],
                                       "normal": [0.0, 0.0, 1.0]}}),
    );
    assert_eq!(
        fixed["target"],
        json!({"origin": [0.0, 0.0, 25.0], "normal": [0.0, 0.0, 1.0]})
    );
}

#[test]
fn split_face_pieces_keep_the_name() {
    let mut b = block();
    let split = add!(
        b,
        json!({"type": "split_face", "body": b.body, "faces": [top(&b)],
               "tool": {"type": "sketch", "sketch": b.sketch}}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    let shape = b.doc.body_shape(b.body).unwrap();
    assert!(shape.faces.contains(&top(&b).piece(0)));
    assert!(shape.faces.contains(&top(&b).piece(1)));
    // A reference to the face means every piece.
    let offset = add!(
        b,
        json!({"type": "offset_face", "body": b.body, "faces": [top(&b).piece(1)], "distance": 2.0}),
    )
    .unwrap();
    assert_eq!(status(&b, offset), FeatureStatus::Ok);
    let draft = add!(
        b,
        json!({"type": "draft", "body": b.body, "faces": [side(b.extrude, 1, 0)],
               "plane": {"type": "face", "face": FaceName::start(b.extrude, b.region.clone())},
               "angle": 0.1, "symmetric": true}),
    )
    .unwrap();
    assert_eq!(status(&b, draft), FeatureStatus::Ok);
    // Files keep the definitions.
    let json = b.doc.to_json();
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
}

#[test]
fn split_body_by_several_tools_divides_the_pieces_each_reaches() {
    let mut b = block();
    let split = add!(
        b,
        json!({"type": "split_body", "bodies": [b.body],
               "tool": {"type": "origin_plane", "plane": "yz"},
               "more_tools": [{"type": "origin_plane", "plane": "xz"}]}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    // Two pieces by the first tool, each in two by the second.
    let uids: Vec<BodyUid> = b.doc.bodies().iter().map(|v| v.uid).collect();
    assert_eq!(
        uids,
        vec![
            b.body,
            BodyUid::new(split, 0),
            BodyUid::new(split, 1),
            BodyUid::new(split, 2)
        ]
    );
    // The further tools are read back with the definition.
    let def = b.doc.feature(split).unwrap().def.clone();
    let crate::features::FeatureDef::SplitBody(def) = def else {
        panic!("not a split");
    };
    assert_eq!(def.more_tools.len(), 1);
}

#[test]
fn a_split_previews_its_extended_tool_past_the_bodies() {
    // The block is 60 x 40 x 20 mm from the origin: its box's diagonal is
    // about 74.8 mm, so the preview reaches 5 % of that past every side.
    let mut b = block();
    let margin = 5600f64.sqrt() * 0.05;
    let reaches = |b: &Block| {
        let tool = b.doc.preview_tool().expect("an extended tool");
        let bounds = tool.bounds.expect("bounds");
        for (i, (low, high)) in [(0.0, 60.0), (0.0, 40.0), (0.0, 20.0)]
            .into_iter()
            .enumerate()
        {
            assert!((bounds.min[i] - (low - margin)).abs() < 1e-6, "{bounds:?}");
            assert!((bounds.max[i] - (high + margin)).abs() < 1e-6, "{bounds:?}");
        }
        tool.history.clone()
    };
    let face = json!({"body": b.body, "face": top(&b)});
    // Split Body by a face, extended (the default): the face grown through
    // the body, clipped a little past it.
    let split = def(json!({"type": "split_body", "bodies": [b.body], "tool": face}));
    b.doc.preview_add(&split, None).unwrap();
    assert_eq!(reaches(&b), format!("extended_tool(face {},true)", top(&b)));
    // The same preview again takes the split from the cache and still
    // shows the tool: it is made for every preview, never cached.
    let made = b.doc.kernel().count("extended_tool");
    let splits = b.doc.kernel().count("split_body");
    let report = b.doc.preview_add(&split, None).unwrap();
    assert!(report.tool);
    assert_eq!(b.doc.kernel().count("split_body"), splits);
    assert_eq!(b.doc.kernel().count("extended_tool"), made + 1);
    reaches(&b);
    // Committing reuses the preview's result and makes no tool; nor does
    // a split that is evaluated outside a preview (a recompute, an import).
    let made = b.doc.kernel().count("extended_tool");
    let committed = b.doc.add_feature(&split, None).unwrap().uid;
    assert_eq!(b.doc.kernel().count("split_body"), splits);
    let again = def(
        json!({"type": "split_body", "bodies": [b.body], "tool": face,
                           "more_tools": ["xz"]}),
    );
    b.doc.add_feature(&again, None).unwrap();
    assert!(b.doc.kernel().count("split_body") > splits);
    assert_eq!(b.doc.kernel().count("extended_tool"), made);
    assert!(b.doc.preview_tool().is_none());
    b.doc.undo();
    b.doc.undo();
    assert!(b.doc.feature(committed).is_none());
    // Not extended: the preview shows the tool as picked, nothing more.
    let plain = def(
        json!({"type": "split_body", "bodies": [b.body], "tool": face,
                           "extend": false}),
    );
    b.doc.preview_add(&plain, None).unwrap();
    assert!(b.doc.preview_tool().is_none());
    // Split Face by a plane.
    let split = def(
        json!({"type": "split_face", "body": b.body, "faces": [top(&b)],
                           "tool": "yz", "offset": 20.0}),
    );
    b.doc.preview_add(&split, None).unwrap();
    assert_eq!(reaches(&b), "extended_tool(plane,true)");
    // A body tool is not extended.
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(sketch, [10.0, 10.0], &num(5.0), &num(5.0))
        .unwrap()
        .region;
    let other = b
        .doc
        .add_feature(&extrude(sketch, &[&region], 50.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let by_body = def(json!({"type": "split_body", "bodies": [b.body],
                             "tool": {"type": "body", "body": BodyUid::new(other, 0)}}));
    b.doc.preview_add(&by_body, None).unwrap();
    assert!(b.doc.preview_tool().is_none());
    // Open sketch curves (mitcad#4509): swept through the body as Extend
    // Splitting Tool lengthens them, clipped as a face's.
    let (lines, ids) = line_sketch(&mut b, &[([-5.0, 20.0], [65.0, 20.0])], false);
    let by_line = def(json!({"type": "split_body", "bodies": [b.body],
                             "tool": {"sketch": lines, "curves": [ids[0].curve_name()]}}));
    b.doc.preview_add(&by_line, None).unwrap();
    assert_eq!(reaches(&b), "extended_tool(body,true)");
    // A kernel that cannot extend a tool still splits.
    b.doc.kernel().fail.borrow_mut().insert("extended_tool");
    let split = def(json!({"type": "split_body", "bodies": [b.body], "tool": face}));
    let report = b.doc.preview_add(&split, None).unwrap();
    assert_eq!(report.status, FeatureStatus::Ok);
    assert!(b.doc.preview_tool().is_none());
}

#[test]
fn move_face_moves_faces_by_a_rigid_motion() {
    let mut b = block();
    let moved = add!(
        b,
        json!({"type": "move_face", "body": b.body, "faces": [side(b.extrude, 1, 1)],
               "transform": {"type": "translate_xyz", "x": 3.0, "y": 0.0, "z": 0.0}}),
    )
    .unwrap();
    assert_eq!(status(&b, moved), FeatureStatus::Ok);
    assert_eq!(
        history(&b, b.body),
        "move_faces(prism(F2:0..20),1 faces,3,0,0)"
    );
    // A free move's matrix (rows of a rotation and a translation).
    let free = add!(
        b,
        json!({"type": "move_face", "body": b.body, "faces": [top(&b)],
               "transform": {"type": "free", "matrix": [[1.0, 0.0, 0.0, 0.0],
                                                        [0.0, 1.0, 0.0, -2.0],
                                                        [0.0, 0.0, 1.0, 1.5]]}}),
    )
    .unwrap();
    assert_eq!(status(&b, free), FeatureStatus::Ok);
    assert!(history(&b, b.body).ends_with("1 faces,0,-2,1.5)"));
    // A motion that moves nothing, a face the body lacks.
    let still = add!(
        b,
        json!({"type": "move_face", "body": b.body, "faces": [top(&b)],
               "transform": {"type": "translate_xyz", "x": 0.0, "y": 0.0, "z": 0.0}}),
    )
    .unwrap();
    assert!(matches!(status(&b, still),
        FeatureStatus::Failed(m) if m == "the faces' motion moves nothing"));
    let scaled = add!(
        b,
        json!({"type": "move_face", "body": b.body, "faces": [top(&b)],
               "transform": {"type": "free", "matrix": [[2.0, 0.0, 0.0, 0.0],
                                                        [0.0, 1.0, 0.0, 0.0],
                                                        [0.0, 0.0, 1.0, 0.0]]}}),
    );
    assert!(scaled.is_err() || matches!(status(&b, scaled.unwrap()), FeatureStatus::Failed(_)));
}

/// Move Face up to an object (mitcad#2548): the top moved along its normal
/// to the level of a plane, a point, a face or a body's first flat face in
/// front of it, found again when the object changes; an object that gives
/// no stop says why.
#[test]
fn move_face_moves_flat_faces_up_to_an_object() {
    let mut b = block();
    b.doc.kernel().lists_geometry.set(true);
    let up_to = |b: &Block, object: Value| json!({"type": "move_face", "body": b.body, "faces": [top(b)], "to_object": object});
    // A fixed plane 15 above the top (the top at z = 20).
    let plane = add!(
        b,
        up_to(
            &b,
            json!({"type": "plane", "plane":
            {"origin": [5.0, 5.0, 35.0], "normal": [0.0, 0.0, -1.0]}})
        ),
    )
    .unwrap();
    assert_eq!(status(&b, plane), FeatureStatus::Ok);
    assert!(history(&b, b.body).ends_with("1 faces,0,0,15)"));
    // A point: the plane through it parallel to the top.
    let point = add!(
        b,
        up_to(
            &b,
            json!({"type": "point", "point": {"point": [100.0, -3.0, 12.5]}})
        ),
    )
    .unwrap();
    assert_eq!(status(&b, point), FeatureStatus::Ok);
    assert!(history(&b, b.body).ends_with("1 faces,0,0,-7.5)"));
    // A plate apart from the block, 40 to 45 above the sketch plane: its
    // underside, and the plate as a body (its nearest flat face in front).
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap()
        .region;
    let plate = add!(
        b,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "start": {"type": "offset", "offset": 40},
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
    )
    .unwrap();
    let plate_body = BodyUid::new(plate, 0);
    let underside = FaceName::start(plate, region.clone());
    let face = add!(
        b,
        up_to(
            &b,
            json!({"type": "face", "body": plate_body, "face": underside})
        ),
    )
    .unwrap();
    assert_eq!(status(&b, face), FeatureStatus::Ok);
    assert!(history(&b, b.body).ends_with("1 faces,0,0,20)"));
    let body = add!(b, up_to(&b, json!({"type": "body", "body": plate_body}))).unwrap();
    assert_eq!(status(&b, body), FeatureStatus::Ok);
    assert!(history(&b, b.body).ends_with("1 faces,0,0,20)"));
    // The plate moved down 10: the stop follows it.
    let lower = def(
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "start": {"type": "offset", "offset": 30},
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
    );
    b.doc.edit_feature(plate, &lower).unwrap();
    assert_eq!(status(&b, body), FeatureStatus::Ok);
    assert!(history(&b, b.body).ends_with("1 faces,0,0,10)"));
    // Objects that give no stop: a plane across the top, the block itself
    // (no flat face in front of its top), a motion besides the object, a
    // body to go through.
    let failed = |b: &mut Block, value: Value| -> String {
        match add!(b, value) {
            Ok(uid) => match status(b, uid) {
                FeatureStatus::Failed(message) => message.to_string(),
                other => panic!("expected a failure, got {other:?}"),
            },
            Err(error) => error.to_string(),
        }
    };
    let across = up_to(&b, json!({"type": "plane", "plane": "xz"}));
    assert!(failed(&mut b, across).contains("not parallel"));
    let itself = up_to(&b, json!({"type": "body", "body": b.body}));
    assert!(failed(&mut b, itself).contains("no flat face parallel to the faces to move in front"));
    let mut both = up_to(&b, json!({"type": "plane", "plane": "xy"}));
    both["transform"] = json!({"type": "translate_xyz", "x": 1.0, "y": 0.0, "z": 0.0});
    assert!(failed(&mut b, both).contains("takes no other motion"));
    let through = up_to(
        &b,
        json!({"type": "body", "body": plate_body, "through": true}),
    );
    assert!(failed(&mut b, through).contains("not through it"));
    // A side of the block is not flat for the mock kernel: refused as such.
    let side_face = json!({"type": "move_face", "body": b.body, "faces": [side(b.extrude, 1, 1)],
                           "to_object": {"type": "plane", "plane": "yz"}});
    assert!(failed(&mut b, side_face).contains("only flat faces move up to an object"));
}

/// The faces a fillet or chamfer made on the body.
fn dressed_faces(b: &Block, role: &str) -> usize {
    b.doc.body_shape(b.body).map_or(0, |s| {
        s.faces
            .iter()
            .filter(|f| f.to_string().contains(&format!(":{role}(")))
            .count()
    })
}

#[test]
fn a_set_of_every_edge_follows_the_body() {
    // mitcad#793: a set of every edge (the FreeCAD import's "use all
    // edges") lists none; it rounds the edges the body has when the fillet
    // is computed, also after an edit upstream takes some away.
    let mut b = block();
    let (_, _, boss) = b.join_boss();
    let with_boss = b.doc.body_shape(b.body).unwrap().edges.len();
    assert!(with_boss > 12, "{with_boss}");
    let fillet = add!(
        b,
        json!({"type": "fillet", "body": b.body, "sets": [
            {"all_edges": true, "size": {"type": "constant", "radius": 1.0}}]}),
    )
    .unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    assert!(dressed_faces(&b, "fillet") >= with_boss);
    // The definition keeps the whole-body set, not a list of edges.
    let crate::features::FeatureDef::Fillet(def) = &b.doc.feature(fillet).unwrap().def else {
        panic!("a fillet");
    };
    assert!(def.sets[0].all_edges && def.sets[0].edges.is_empty());
    let named = def
        .map_params(&mut |slot, _| Ok::<_, ()>(slot.to_owned()))
        .unwrap();
    let written = serde_json::to_value(&named).unwrap();
    assert_eq!(written["sets"][0]["all_edges"], true, "{written}");
    assert!(written.get("edges").is_none(), "{written}");
    // Without the boss the block's twelve edges are rounded, with no error
    // about edges that are gone.
    b.doc.set_suppressed(boss, true).unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    assert_eq!(dressed_faces(&b, "fillet"), 12);
    b.doc.set_suppressed(boss, false).unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    assert!(dressed_faces(&b, "fillet") >= with_boss);

    // Chamfers take the same set; a whole-body set lists nothing else and
    // is the only set.
    let mut c = block();
    let chamfer = add!(
        c,
        json!({"type": "chamfer", "body": c.body, "sets": [
            {"all_edges": true, "size": {"type": "equal_distance", "distance": 1.0}}]}),
    )
    .unwrap();
    assert_eq!(status(&c, chamfer), FeatureStatus::Ok);
    assert_eq!(dressed_faces(&c, "chamfer"), 12);
    let edge = corner(c.extrude, 1, 0);
    for (value, expected) in [
        (
            json!({"type": "fillet", "body": c.body, "sets": [
                {"all_edges": true, "edges": [edge], "size": {"type": "constant", "radius": 1.0}}]}),
            "lists no edges or faces",
        ),
        (
            json!({"type": "chamfer", "body": c.body, "sets": [
                {"all_edges": true, "size": {"type": "equal_distance", "distance": 1.0}},
                {"edges": [edge], "size": {"type": "equal_distance", "distance": 2.0}}]}),
            "the only set",
        ),
        (
            json!({"type": "fillet", "body": c.body, "sets": [
                {"all_edges": true, "size": {"type": "variable", "start": 1.0, "end": 2.0,
                 "start_vertex": "V{F2:a|F2:b|F2:c}"}}]}),
            "no start vertex",
        ),
    ] {
        let error = add!(c, value).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}

/// Fillet's Full Round (mitcad#2279): a set of the top's two opposite
/// edges with `{"type": "full_round"}` and no values reads, reaches the
/// kernel as a full round, writes back as it was read and rebuilds after an
/// edit upstream; it names no parameter. A face, one edge alone, every edge
/// or curvature continuity is refused in words.
#[test]
fn fillet_full_round_reads_writes_and_rebuilds() {
    let mut b = block();
    let near = top_edge(b.extrude, 1, &b.region, 0);
    let far = top_edge(b.extrude, 1, &b.region, 2);
    let parameters = b.doc.parameters().len();
    let fillet = add!(
        b,
        json!({"type": "fillet", "body": b.body, "sets": [
            {"edges": [near, far], "size": {"type": "full_round"}}]}),
    )
    .unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    let made = history(&b, b.body);
    assert!(
        made.starts_with("fillet(prism(F2:0..20),FullRound"),
        "{made}"
    );
    // No values: no parameter of its own.
    assert_eq!(b.doc.parameters().len(), parameters);
    // Written as it was read, and read back the same.
    let json = b.doc.to_json();
    let design: Value = serde_json::from_str(&json).unwrap();
    let written = design["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(fillet))
        .cloned()
        .unwrap();
    assert_eq!(written["sets"][0]["size"], json!({"type": "full_round"}));
    assert_eq!(written["sets"][0]["edges"], json!([near, far]));
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
    // An edit upstream: the block 30 high, the full round built again on it.
    b.doc.set_parameter("d3", 30.0).unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    let made = history(&b, b.body);
    assert!(
        made.starts_with("fillet(prism(F2:0..30),FullRound"),
        "{made}"
    );

    // Refused in words: what a person reads, then the agents' text.
    for (set, said, named) in [
        (
            json!({"faces": [top(&b)], "size": {"type": "full_round"}}),
            "a full round takes the two edges of the face it rounds away, not the face: pick the \
             face's two edges",
            format!("not face {}", top(&b)),
        ),
        (
            json!({"edges": [near], "size": {"type": "full_round"}}),
            "a full round takes the two edges of the face it rounds away: pick the face's edge on \
             its other side too",
            format!("only edge {near} is picked"),
        ),
        (
            json!({"edges": [near, far], "size": {"type": "full_round"},
                   "continuity": "curvature"}),
            "a full round is tangent continuous (G1)",
            "the circle that touches the three faces".to_owned(),
        ),
    ] {
        let error = add!(b, json!({"type": "fillet", "body": b.body, "sets": [set]}))
            .unwrap_err()
            .to_string();
        let error = crate::notice::FeatureError::from_text(&error);
        assert!(error.message.contains(said), "{}", error.message);
        assert!(
            !error.message.contains(&top(&b).to_string()),
            "{}",
            error.message
        );
        assert!(
            error.agent_text().contains(&named),
            "{}",
            error.agent_text()
        );
    }
    let error = add!(
        b,
        json!({"type": "fillet", "body": b.body, "sets": [
            {"all_edges": true, "size": {"type": "full_round"}}]}),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("not every edge of the body"), "{error}");
}

#[test]
fn offset_face_tangent_chain_reaches_the_kernel_and_stays_out_of_old_files() {
    // mitcad#2438: Offset Face (and Press Pull on faces) with Tangent Chain
    // passes it to the kernel; a definition without it, as every stored
    // offset before, offsets the listed faces alone and is written back
    // without it.
    let mut b = block();
    let chained = add!(
        b,
        json!({"type": "offset_face", "body": b.body, "faces": [top(&b)], "distance": 2.0,
               "tangent_chain": true}),
    )
    .unwrap();
    assert_eq!(status(&b, chained), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",2,tangent_chain)"),
        "{}",
        history(&b, b.body)
    );
    let alone = add!(
        b,
        json!({"type": "offset_face", "body": b.body, "faces": [top(&b)], "distance": 1.0}),
    )
    .unwrap();
    assert_eq!(status(&b, alone), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",2,tangent_chain),1)"),
        "{}",
        history(&b, b.body)
    );
    let chain_of = |uid| {
        let crate::features::FeatureDef::OffsetFace(def) = &b.doc.feature(uid).unwrap().def else {
            panic!("an offset face");
        };
        def.tangent_chain
    };
    assert!(chain_of(chained));
    assert!(!chain_of(alone));
    // Files keep both; the offset without the chain is written without it.
    let json = b.doc.to_json();
    assert_eq!(json.to_string().matches("tangent_chain").count(), 1);
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
}

/// A draft about fixed edges (mitcad#2834): each face turns about its own
/// edge, at the top for one and at the bottom for the other; the kernel
/// gets them in the faces' order, and the definition keeps them. One edge
/// per face, one angle.
#[test]
fn drafts_about_fixed_edges_take_one_edge_per_face() {
    let mut b = block();
    let bottom = EdgeName::new(
        side(b.extrude, 1, 1),
        FaceName::start(b.extrude, b.region.clone()),
    );
    let edges = json!([top_edge(b.extrude, 1, &b.region, 0), bottom]);
    let faces = json!([side(b.extrude, 1, 0), side(b.extrude, 1, 1)]);
    let plane = json!({"body": b.body, "face": top(&b)});
    for (extra, expected) in [
        (
            json!({"fixed_edges": [top_edge(b.extrude, 1, &b.region, 0)]}),
            "one fixed edge for each drafted face",
        ),
        (
            json!({"fixed_edges": edges, "symmetric": true}),
            "has one angle",
        ),
        (
            json!({"fixed_edges": edges, "angle2": 0.2}),
            "has one angle",
        ),
    ] {
        let mut value = json!({"type": "draft", "body": b.body, "faces": faces,
                               "plane": plane, "angle": 0.1});
        for (k, v) in extra.as_object().unwrap() {
            value[k] = v.clone();
        }
        let error = add!(b, value).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
    let draft = add!(
        b,
        json!({"type": "draft", "body": b.body, "faces": faces, "plane": plane,
               "angle": 0.1, "fixed_edges": edges}),
    )
    .unwrap();
    assert_eq!(status(&b, draft), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",0.1,fixed 2)"),
        "{}",
        history(&b, b.body)
    );
    let json = b.doc.to_json();
    assert_eq!(json.to_string().matches("fixed_edges").count(), 1);
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
}

/// What the mock kernel was asked to draft for `feature` (mitcad#4619).
fn drafts_of(b: &Block, feature: FeatureUid) -> Vec<String> {
    b.doc
        .kernel()
        .drafts
        .borrow()
        .iter()
        .filter(|d| d.starts_with(&format!("{feature}: ")))
        .cloned()
        .collect()
}

/// A pull direction apart from the plane (mitcad#4619): a straight edge's
/// direction, a cylinder's axis, a planar face's normal into its material
/// and an origin plane's normal reach the kernel with the plane as the
/// hinge; with fixed edges the plane may be left out, the pull direction
/// then giving the direction. A draft without `pull` asks the kernel as
/// before.
#[test]
fn drafts_pull_along_an_edge_an_axis_or_a_plane_apart_from_the_hinge() {
    use crate::datum::{CurveGeometry, SurfaceGeometry};
    let mut b = block();
    let bottom = FaceName::start(b.extrude, b.region.clone());
    let plane = json!({"body": b.body, "face": bottom});
    // A corner of the block runs along +Z; the top's outward normal is +Z;
    // side 2 stands in for a cylinder about +Z.
    let edge = corner(b.extrude, 1, 0);
    b.doc.kernel().edge_curves.borrow_mut().insert(
        edge.to_string(),
        CurveGeometry::Line {
            start: [0.0, 0.0, 0.0],
            end: [0.0, 0.0, 20.0],
        },
    );
    b.doc.kernel().surfaces.borrow_mut().insert(
        top(&b).to_string(),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 20.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    let round = side(b.extrude, 1, 2);
    b.doc.kernel().surfaces.borrow_mut().insert(
        round.to_string(),
        SurfaceGeometry::Cylinder {
            origin: [30.0, 20.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 5.0,
        },
    );
    let face = side(b.extrude, 1, 0);
    for (pull, expected) in [
        (json!(null), String::new()),
        (
            json!({"body": b.body, "edge": edge}),
            ", pull (0, 0, 1)".to_owned(),
        ),
        (
            json!({"body": b.body, "face": round}),
            ", pull (0, 0, 1)".to_owned(),
        ),
        (
            json!({"body": b.body, "face": top(&b)}),
            ", pull (0, 0, -1)".to_owned(),
        ),
        (json!("yz"), ", pull (1, 0, 0)".to_owned()),
    ] {
        let mut value = json!({"type": "draft", "body": b.body, "faces": [face],
                               "plane": plane, "angle": 0.1});
        if !pull.is_null() {
            value["pull"] = pull.clone();
        }
        let draft = add!(b, value).unwrap();
        assert_eq!(status(&b, draft), FeatureStatus::Ok, "{pull}");
        assert_eq!(
            drafts_of(&b, draft),
            [format!("{draft}: {face} about face {bottom}{expected}")],
            "{pull}"
        );
        b.doc.delete_feature(draft, false).unwrap();
    }

    // About fixed edges without a plane: the pull direction gives the
    // direction, and the kernel gets the plane square to it. On a block of
    // its own, so that the file read back numbers its parameters as the
    // document does (the drafts deleted above used up parameter ids).
    let mut b = block();
    b.doc.kernel().edge_curves.borrow_mut().insert(
        edge.to_string(),
        CurveGeometry::Line {
            start: [0.0, 0.0, 0.0],
            end: [0.0, 0.0, 20.0],
        },
    );
    let fixed = json!([top_edge(b.extrude, 1, &b.region, 0)]);
    let draft = add!(
        b,
        json!({"type": "draft", "body": b.body, "faces": [face], "angle": 0.1,
               "fixed_edges": fixed, "pull": {"body": b.body, "edge": edge}}),
    )
    .unwrap();
    assert_eq!(status(&b, draft), FeatureStatus::Ok);
    assert_eq!(
        drafts_of(&b, draft),
        [format!(
            "{draft}: {face} about (0, 0, 0) (0, 0, 1), pull (0, 0, 1)"
        )]
    );
    assert!(
        history(&b, b.body).ends_with(",0.1,fixed 1)"),
        "{}",
        history(&b, b.body)
    );
    // Written without a plane, read back the same.
    let json = b.doc.to_json();
    let text = json.to_string();
    assert!(text.contains("\"pull\""), "{text}");
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
    b.doc.delete_feature(draft, false).unwrap();

    // One of the plane and the pull direction is needed; the pull direction
    // is a plane or a line.
    for (value, expected) in [
        (
            json!({"type": "draft", "body": b.body, "faces": [face], "angle": 0.1}),
            "needs the fixed plane its faces turn about",
        ),
        (
            json!({"type": "draft", "body": b.body, "faces": [face], "angle": 0.1,
                   "fixed_edges": fixed}),
            "needs a fixed plane or a pull direction",
        ),
        (
            json!({"type": "draft", "body": b.body, "faces": [face], "angle": 0.1,
                   "plane": plane, "pull": {"type": "body", "body": b.body}}),
            "the pull direction: ",
        ),
    ] {
        let error = add!(b, value).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn variable_fillet_tapers_to_zero_at_its_ends() {
    // mitcad#3798: 0 at the start and the end, 1 half way, reaches the
    // kernel; it is written and read back, and an edit of the end radius
    // recomputes it.
    let mut b = block();
    let fillet = add!(
        b,
        json!({"type": "fillet", "body": b.body, "sets": [
            {"edges": [corner(b.extrude, 1, 1)], "size": {"type": "variable", "start": 0.0,
             "end": 0.0, "mid": [{"position": 0.5, "radius": 1.0}]}}]}),
    )
    .unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    let made = history(&b, b.body);
    assert!(
        made.contains("Variable { start: 0.0, end: 0.0, start_vertex: None, mid: [(0.5, 1.0)]"),
        "{made}"
    );
    let json = b.doc.to_json();
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
    let end = b
        .doc
        .parameters()
        .iter()
        .find(|p| p.comment().ends_with(" end_radius"))
        .map(|p| p.name().to_owned())
        .expect("the end radius's parameter");
    b.doc.set_parameter(&end, 0.5).unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    let made = history(&b, b.body);
    assert!(made.contains("start: 0.0, end: 0.5,"), "{made}");
    // Back to zero, and a zero at one end only.
    b.doc.set_parameter(&end, 0.0).unwrap();
    assert_eq!(status(&b, fillet), FeatureStatus::Ok);
    b.doc.delete_feature(fillet, false).unwrap();
    let one_end = add!(
        b,
        json!({"type": "fillet", "body": b.body, "sets": [
            {"edges": [corner(b.extrude, 1, 1)], "size": {"type": "variable", "start": 0.0,
             "end": 2.0}}]}),
    )
    .unwrap();
    assert_eq!(status(&b, one_end), FeatureStatus::Ok);
    b.doc.delete_feature(one_end, false).unwrap();

    // Refused in words: a negative end, nothing above zero, a mid radius of
    // zero.
    for (size, expected) in [
        (
            json!({"type": "variable", "start": -1.0, "end": 1.0}),
            "a variable fillet's start radius must not be negative",
        ),
        (
            json!({"type": "variable", "start": 1.0, "end": -0.5,
                   "mid": [{"position": 0.5, "radius": 1.0}]}),
            "a variable fillet's end radius must not be negative",
        ),
        (
            json!({"type": "variable", "start": 0.0, "end": 0.0}),
            "a variable fillet with a start and end radius of zero needs a mid radius above zero",
        ),
        (
            json!({"type": "variable", "start": 0.0, "end": 0.0,
                   "mid": [{"position": 0.5, "radius": 0.0}]}),
            "fillet mid radius must be greater than zero",
        ),
    ] {
        let message = add!(
            b,
            json!({"type": "fillet", "body": b.body, "sets": [
                {"edges": [corner(b.extrude, 1, 1)], "size": size}]})
        )
        .unwrap_err()
        .to_string();
        assert!(message.contains(expected), "{message}");
    }
}

/// A sketch on the xy plane of the lines `(a, b)`, each starting where the
/// one before ended when they meet there; `construction` lines are
/// construction geometry. Returns the sketch and the lines.
fn line_sketch(
    b: &mut Block,
    lines: &[([f64; 2], [f64; 2])],
    construction: bool,
) -> (FeatureUid, Vec<crate::ids::EntityUid>) {
    use crate::sketch::EntityKind;
    use crate::sketch::edit::PointInput;
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let lines = lines.to_vec();
    let (ids, _) = b
        .doc
        .edit_sketch(sketch, "Add Line", |e| {
            let mut ids = Vec::new();
            let mut last: Option<([f64; 2], crate::ids::EntityUid)> = None;
            for (start, end) in &lines {
                let from = match last {
                    Some((at, point)) if at == *start => PointInput::Existing(point),
                    _ => PointInput::At(*start),
                };
                let id = e.add_line(from, PointInput::At(*end), construction, false)?;
                let point = match e.def.entity(id).map(|x| &x.kind) {
                    Some(EntityKind::Line { end, .. }) => *end,
                    _ => return Err("a line".to_owned()),
                };
                last = Some((*end, point));
                ids.push(id);
            }
            Ok(ids)
        })
        .unwrap();
    (sketch, ids)
}

/// The last surface extrusion the mock kernel made for `feature`.
fn sheet_spec(b: &Block, feature: FeatureUid) -> Option<String> {
    let start = format!("extrude_sheet({feature}: ");
    b.doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with(&start))
        .cloned()
}

#[test]
fn an_open_line_splits_the_body_and_its_face_swept_through_them() {
    // GitHub mitcad/Mitcad#1450: a line across the 60 x 40 x 20 block bounds
    // no region, and once failed with "has none of the curves".
    let mut b = block();
    let (sketch, lines) = line_sketch(&mut b, &[([-5.0, 20.0], [65.0, 20.0])], false);
    let line = lines[0].curve_name();
    let split = add!(
        b,
        json!({"type": "split_body", "bodies": [b.body],
               "tool": {"sketch": sketch, "curves": [line]}}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    assert_eq!(b.doc.bodies().len(), 2);
    // The line swept along the sketch normal both ways, past the block's
    // top 20 mm up by a quarter and a millimetre.
    assert_eq!(
        sheet_spec(&b, split).as_deref(),
        Some(format!("extrude_sheet({split}: {line} along [0, 0, 1] 26 back 26)").as_str())
    );
    assert!(
        b.doc
            .body_shape(b.body)
            .unwrap()
            .faces
            .contains(&FaceName::new(split, "split", None))
    );
    b.doc.undo();

    // With no curves listed: every curve of the sketch, which has no region.
    b.doc.kernel().specs.borrow_mut().clear();
    let split = add!(
        b,
        json!({"type": "split_body", "bodies": [b.body], "tool": {"sketch": sketch}}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    assert!(sheet_spec(&b, split).is_some());
    b.doc.undo();

    // Split Face: the top in two along the line; a direction of its own
    // sweeps it that way.
    b.doc.kernel().specs.borrow_mut().clear();
    let split = add!(
        b,
        json!({"type": "split_face", "body": b.body, "faces": [top(&b)],
               "tool": {"sketch": sketch, "curves": [line]}, "direction": [0.0, 0.0, -2.0]}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    let shape = b.doc.body_shape(b.body).unwrap();
    assert!(shape.faces.contains(&top(&b).piece(0)));
    assert!(shape.faces.contains(&top(&b).piece(1)));
    assert_eq!(
        sheet_spec(&b, split).as_deref(),
        Some(format!("extrude_sheet({split}: {line} along [0, 0, -1] 26 back 26)").as_str())
    );
}

#[test]
fn an_open_chain_splits_the_body_as_one_sheet() {
    // Two lines cutting a corner off the block.
    let mut b = block();
    let (sketch, lines) = line_sketch(
        &mut b,
        &[([50.0, -5.0], [50.0, 10.0]), ([50.0, 10.0], [65.0, 10.0])],
        false,
    );
    let names: Vec<String> = lines.iter().map(|l| l.curve_name()).collect();
    let split = add!(
        b,
        json!({"type": "split_body", "bodies": [b.body],
               "tool": {"sketch": sketch, "curves": names}}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    assert_eq!(b.doc.bodies().len(), 2);
    let spec = sheet_spec(&b, split).expect("a sheet of the chain");
    // One chain of both lines.
    assert!(
        spec.contains(&format!("{}>{}", names[0], names[1]))
            || spec.contains(&format!("{}>{}", names[1], names[0])),
        "{spec}"
    );
}

#[test]
fn closed_curves_split_by_their_regions_and_missing_curves_fail_in_words() {
    let mut b = block();
    // A closed rectangle inside the block: its region, no sheet.
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    b.doc
        .add_rectangle(sketch, [10.0, 10.0], &num(20.0), &num(10.0))
        .unwrap();
    for tool in [
        json!({"sketch": sketch}),
        json!({"sketch": sketch, "curves": ["c1", "c2", "c3", "c4"]}),
    ] {
        let split = add!(
            b,
            json!({"type": "split_body", "bodies": [b.body], "tool": tool}),
        )
        .unwrap();
        assert_eq!(status(&b, split), FeatureStatus::Ok);
        assert_eq!(sheet_spec(&b, split), None);
        b.doc.undo();
    }
    // An open line beside the rectangle: the whole sketch still splits by
    // its region; the line chosen with the rectangle sweeps them all.
    let (line, _) = b
        .doc
        .edit_sketch(sketch, "Add Line", |e| {
            e.add_line(
                crate::sketch::edit::PointInput::At([-5.0, 30.0]),
                crate::sketch::edit::PointInput::At([65.0, 30.0]),
                false,
                false,
            )
        })
        .unwrap();
    let split = add!(
        b,
        json!({"type": "split_body", "bodies": [b.body], "tool": {"sketch": sketch}}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    assert_eq!(sheet_spec(&b, split), None);
    b.doc.undo();
    let split = add!(
        b,
        json!({"type": "split_body", "bodies": [b.body],
               "tool": {"sketch": sketch, "curves": ["c1", "c2", "c3", "c4", line.curve_name()]}}),
    )
    .unwrap();
    assert_eq!(status(&b, split), FeatureStatus::Ok);
    let spec = sheet_spec(&b, split).expect("a sheet of the curves");
    assert!(spec.contains(&line.curve_name()), "{spec}");
    b.doc.undo();

    // A sketch of construction lines only has none of the curves.
    let (construction, lines) = line_sketch(&mut b, &[([-5.0, 20.0], [65.0, 20.0])], true);
    let split = add!(
        b,
        json!({"type": "split_body", "bodies": [b.body], "tool": {"sketch": construction}}),
    )
    .unwrap();
    let FeatureStatus::Failed(error) = status(&b, split) else {
        panic!("the split builds");
    };
    let error = crate::notice::FeatureError::from_text(&error)
        .agent_text()
        .to_owned();
    assert!(error.contains("has none of the curves"), "{error}");
    b.doc.undo();
    // A construction line chosen, or a curve the sketch lacks: no such curve.
    for curve in [lines[0].curve_name(), "c99".to_owned()] {
        let error = crate::notice::FeatureError::from_text(
            &add!(
                b,
                json!({"type": "split_face", "body": b.body, "faces": [top(&b)],
                       "tool": {"sketch": construction, "curves": [curve]}}),
            )
            .unwrap_err()
            .to_string(),
        )
        .agent_text()
        .to_owned();
        assert!(error.contains(&format!("has no curve {curve}")), "{error}");
    }
}

#[test]
fn offset_face_carrying_its_tangent_chain_reaches_the_kernel_and_stays_out_of_old_files() {
    // mitcad#4531: Offset Face with `carry_tangent` (the `.f3d` import's
    // reading) goes to the kernel's offset that carries the chain, before
    // `tangent_chain`; a definition without it is written back without it.
    let mut b = block();
    let carried = add!(
        b,
        json!({"type": "offset_face", "body": b.body, "faces": [top(&b)], "distance": -0.1,
               "carry_tangent": true, "tangent_chain": true}),
    )
    .unwrap();
    assert_eq!(status(&b, carried), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",-0.1,carry_tangent)"),
        "{}",
        history(&b, b.body)
    );
    let alone = add!(
        b,
        json!({"type": "offset_face", "body": b.body, "faces": [top(&b)], "distance": 1.0}),
    )
    .unwrap();
    assert_eq!(status(&b, alone), FeatureStatus::Ok);
    let carries = |uid| {
        let crate::features::FeatureDef::OffsetFace(def) = &b.doc.feature(uid).unwrap().def else {
            panic!("an offset face");
        };
        def.carry_tangent
    };
    assert!(carries(carried));
    assert!(!carries(alone));
    let json = b.doc.to_json();
    assert_eq!(json.to_string().matches("carry_tangent").count(), 1);
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
}

/// A draft from a parting line (mitcad#4618): no faces needed (the kernel
/// takes those beside the line on the drafted side), the pull direction a
/// plane, an axis or `pull` without a plane, Other Side passed on; no
/// offset, no fixed edges beside it; Other Side only with a parting line
/// and one side of it (mitcad#4819). The definition keeps the edges and
/// the side, and reads back as it was.
#[test]
fn drafts_from_a_parting_line_take_edges_and_a_pull_direction() {
    let mut b = block();
    let parting = json!([top_edge(b.extrude, 1, &b.region, 0)]);
    for (extra, expected) in [
        (
            json!({"fixed_edges": parting.clone()}),
            "about fixed edges or drafts them from a parting line",
        ),
        (json!({"offset": 1.0}), "takes no offset"),
        (
            json!({"symmetric": true, "angle2": 0.2}),
            "a symmetric draft has one angle",
        ),
        (
            json!({"angle2": 0.2, "other_side": true}),
            "on both sides of it has no other side",
        ),
        (
            json!({"parting_edges": [], "other_side": true, "faces": [side(b.extrude, 1, 0)]}),
            "faces on the other side",
        ),
        (json!({"parting_edges": []}), "no faces to draft selected"),
    ] {
        let mut value = json!({"type": "draft", "body": b.body, "plane": "xy", "angle": 0.1,
                               "parting_edges": parting.clone()});
        for (k, v) in extra.as_object().unwrap() {
            value[k] = v.clone();
        }
        let error = add!(b, value).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
    let draft = add!(
        b,
        json!({"type": "draft", "body": b.body, "plane": "xy", "angle": 0.1,
               "parting_edges": parting.clone(), "other_side": true}),
    )
    .unwrap();
    assert_eq!(status(&b, draft), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",0.1,parting 1,other_side)"),
        "{}",
        history(&b, b.body)
    );
    // An axis gives the pull direction too.
    let along_axis = add!(
        b,
        json!({"type": "draft", "body": b.body, "plane": "z", "angle": 0.05,
               "parting_edges": parting, "faces": [side(b.extrude, 1, 0)]}),
    )
    .unwrap();
    assert_eq!(status(&b, along_axis), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",0.05,parting 1)"),
        "{}",
        history(&b, b.body)
    );
    // A pull direction of its own (mitcad#4619) in place of the plane, as
    // the Draft command writes it; neither is refused.
    let no_direction = add!(
        b,
        json!({"type": "draft", "body": b.body, "angle": 0.05, "parting_edges": parting.clone()}),
    )
    .unwrap_err()
    .to_string();
    assert!(
        no_direction.contains("a draft from a parting line needs a pull direction"),
        "{no_direction}"
    );
    let along_pull = add!(
        b,
        json!({"type": "draft", "body": b.body, "pull": "z", "angle": 0.04,
               "parting_edges": parting, "faces": [side(b.extrude, 1, 0)]}),
    )
    .unwrap();
    assert_eq!(status(&b, along_pull), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",0.04,parting 1)"),
        "{}",
        history(&b, b.body)
    );
    let json = b.doc.to_json();
    assert_eq!(json.to_string().matches("parting_edges").count(), 3);
    assert_eq!(json.to_string().matches("other_side").count(), 1);
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
}

/// A two-sided draft from a parting line (mitcad#4819): a second angle, or
/// the same one on both sides (`symmetric`), reaches the kernel as the
/// other side's angle; the definition keeps it and reads back as it was.
#[test]
fn drafts_from_a_parting_line_take_both_sides() {
    let mut b = block();
    let parting = json!([top_edge(b.extrude, 1, &b.region, 0)]);
    let two = add!(
        b,
        json!({"type": "draft", "body": b.body, "pull": "z", "angle": 0.1, "angle2": 0.05,
               "parting_edges": parting.clone()}),
    )
    .unwrap();
    assert_eq!(status(&b, two), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",0.1,parting 1,both sides 0.05)"),
        "{}",
        history(&b, b.body)
    );
    let symmetric = add!(
        b,
        json!({"type": "draft", "body": b.body, "pull": "z", "angle": 0.04, "symmetric": true,
               "parting_edges": parting, "faces": [side(b.extrude, 1, 0)]}),
    )
    .unwrap();
    assert_eq!(status(&b, symmetric), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",0.04,parting 1,both sides 0.04)"),
        "{}",
        history(&b, b.body)
    );
    // The definitions keep the sides: the second angle, or `symmetric`.
    let sides = |uid| {
        let crate::features::FeatureDef::Draft(def) = &b.doc.feature(uid).unwrap().def else {
            panic!("a draft");
        };
        (def.angle2.is_some(), def.symmetric)
    };
    assert_eq!(sides(two), (true, false));
    assert_eq!(sides(symmetric), (false, true));
    let json = b.doc.to_json();
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
}

/// Move Parting Line (mitcad#5972): about a plane, symmetric, on two sides
/// and on one side, the option reaches the kernel with the plane and the
/// angles as they were; with a parting line or fixed edges it is refused
/// in words. The definition writes it only where it is on, and reads back
/// as it was; a draft without it is asked of the kernel as before.
#[test]
fn drafts_move_the_parting_line_about_a_plane_only() {
    let mut b = block();
    let faces = json!([side(b.extrude, 1, 1), side(b.extrude, 1, 3)]);
    let parting = json!([top_edge(b.extrude, 1, &b.region, 0)]);
    for (value, expected) in [
        (
            json!({"type": "draft", "body": b.body, "pull": "z", "angle": 0.05,
                   "parting_edges": parting, "move_parting_line": true}),
            "a draft from a parting line cannot move the parting line",
        ),
        (
            json!({"type": "draft", "body": b.body, "faces": [side(b.extrude, 1, 1)],
                   "plane": "xz", "angle": 0.05, "move_parting_line": true,
                   "fixed_edges": [top_edge(b.extrude, 1, &b.region, 1)]}),
            "a draft about fixed edges turns its faces about those edges and cannot move",
        ),
    ] {
        let error = add!(b, value).unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
    }
    let plain = add!(
        b,
        json!({"type": "draft", "body": b.body, "faces": faces, "plane": "xz", "angle": 0.05,
               "symmetric": true}),
    )
    .unwrap();
    assert_eq!(status(&b, plain), FeatureStatus::Ok);
    assert!(
        history(&b, b.body).ends_with(",0.05)"),
        "{}",
        history(&b, b.body)
    );
    assert!(
        !drafts_of(&b, plain)[0].contains("move parting line"),
        "{:?}",
        drafts_of(&b, plain)
    );
    for (extra, ends) in [
        (
            json!({"symmetric": true}),
            ",0.05,move parting line both sides 0.05)",
        ),
        (
            json!({"angle2": 0.08}),
            ",0.05,move parting line both sides 0.08)",
        ),
        (json!({}), ",0.05,move parting line)"),
    ] {
        let mut value = json!({"type": "draft", "body": b.body, "faces": faces, "plane": "xz",
                               "angle": 0.05, "move_parting_line": true});
        for (k, v) in extra.as_object().unwrap() {
            value[k] = v.clone();
        }
        let draft = add!(b, value).unwrap();
        assert_eq!(status(&b, draft), FeatureStatus::Ok);
        assert!(
            history(&b, b.body).ends_with(ends),
            "{}",
            history(&b, b.body)
        );
        let asked = drafts_of(&b, draft);
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(asked[0].ends_with(", move parting line"), "{asked:?}");
    }
    let json = b.doc.to_json();
    assert_eq!(json.to_string().matches("move_parting_line").count(), 3);
    let loaded = crate::Document::from_json(&json, crate::testing::MockKernel::default()).unwrap();
    assert_eq!(loaded.state(), b.doc.state());
    assert_eq!(loaded.to_json(), json);
}
