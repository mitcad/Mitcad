// SPDX-License-Identifier: MIT
//! Follow-ups of the shortened face of mitcad#4410 (mitcad#4490), with the
//! mock kernel:
//!
//! - a joint origin on an arc of a ring's outer circle, whose name ended on
//!   the face's long edge: with the face shortened only the projected end
//!   cuts the circle, and the name is as like both arcs the end leaves.
//!   Both are arcs of one circle, which is all a joint origin reads of a
//!   circular edge (its centre and axis), so geometry settles the tie; arcs
//!   of different circles, or straight pieces, stay a question;
//! - Auto Fix of the Extrude whose old piece was found as the drawn area
//!   it lies in: the fix writes the area's key in the old one's place, the
//!   stored piece found exactly stays listed, and the fixed Extrude computes
//!   without a warning, the piece left out by the same rule as before.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Datum;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::features::{GeomRef, ProfileRef, SketchOutput};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::internal::features::{Cause, Resolver, selected_regions};
use mitcad_model::internal::joints::{frame_parts, origin_frame};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::topo::{EdgeName, FaceName, RegionKey};

use crate::shorter_face_profiles_4410_tests::{
    CENTER_OF_FACE, ROLL, ROLL_CENTER, WRAP, circles_on_the_face, command, extrude, extrude_ok,
    names_face_edge, query, shorten,
};

/// The tube's end face, and its outer circle's side face as the joint's
/// edge named it (the segment between two crossings with the projected
/// long edge c9) and as the shortened face leaves it (two arcs between the
/// crossings with the projected end c8).
const END: &str = "F4:end(r{c5,c6})";
const OLD_ARC: &str = "F4:side(c5[c9,c9])";
const ARC_0: &str = "F4:side(c5[c8,c8]#0)";
const ARC_1: &str = "F4:side(c5[c8,c8]#1)";

fn face(text: &str) -> FaceName {
    text.parse().unwrap()
}

fn edge(a: &str, b: &str) -> EdgeName {
    EdgeName::new(face(a), face(b))
}

fn body() -> BodyUid {
    BodyUid::new(FeatureUid(4), 0)
}

/// The tube's end face with both arcs of its outer circle.
fn tube() -> MockShape {
    MockShape {
        history: String::new(),
        faces: [END, ARC_0, ARC_1].into_iter().map(face).collect(),
        edges: vec![(face(END), face(ARC_0)), (face(END), face(ARC_1))],
        bounds: None,
        parts: Vec::new(),
        prisms: Vec::new(),
    }
}

/// An arc of the circle of `radius` about `center`, in the end's plane
/// (z = 10), counter-clockwise about `normal` from `start` to `end`.
fn arc(center: [f64; 2], radius: f64, normal: f64, start: f64, end: f64) -> CurveGeometry {
    let at = |angle: f64| {
        let a = angle.to_radians();
        [
            center[0] + radius * a.cos(),
            center[1] + radius * a.sin(),
            10.0,
        ]
    };
    CurveGeometry::Circle {
        center: [center[0], center[1], 10.0],
        normal: [0.0, 0.0, normal],
        radius,
        start: at(start),
        end: at(end),
    }
}

/// Resolves references on the one body, as a joint does, and keeps the
/// renames it is told of.
struct OnTube<'a> {
    kernel: &'a MockKernel,
    shape: MockShape,
    renamed: Vec<String>,
}

impl Resolver for OnTube<'_> {
    type Kernel = MockKernel;

    fn kernel(&self) -> &MockKernel {
        self.kernel
    }

    fn name(&self, uid: FeatureUid) -> String {
        uid.to_string()
    }

    fn datum(&mut self, uid: FeatureUid) -> Result<Datum, String> {
        Err(format!("{uid} has no datum here"))
    }

    fn joint_origin(&self, _uid: FeatureUid) -> bool {
        false
    }

    fn shape(&mut self, uid: BodyUid) -> Result<MockShape, String> {
        if uid == body() {
            Ok(self.shape.clone())
        } else {
            Err(format!("no body {uid}"))
        }
    }

    fn sketch(&mut self, uid: FeatureUid) -> Result<Arc<SketchOutput>, String> {
        Err(format!("{uid} has no sketch here"))
    }

    fn renamed(&mut self, what: &str, stored: &str, found: &str, _cause: Cause) {
        self.renamed
            .push(format!("{what} {stored} found as {found}"));
    }
}

/// The joint origin's frame on the old arc's edge, with the arcs' curves
/// `curves` (the arc of ARC_0, the arc of ARC_1), and the renames.
fn joint_frame(curves: [CurveGeometry; 2]) -> (Result<[[f64; 3]; 2], String>, Vec<String>) {
    let kernel = MockKernel::default();
    {
        let mut known = kernel.edge_curves.borrow_mut();
        for (arc, curve) in [ARC_0, ARC_1].into_iter().zip(curves) {
            known.insert(edge(END, arc).to_string(), curve);
        }
    }
    let mut on = OnTube {
        kernel: &kernel,
        shape: tube(),
        renamed: Vec::new(),
    };
    let geometry = GeomRef::Edge {
        body: body(),
        edge: edge(END, OLD_ARC),
    };
    let frame = origin_frame(&mut on, &geometry).map(|t| {
        let [origin, _, _, z] = frame_parts(&t);
        [origin, z]
    });
    (frame, on.renamed)
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-9)
}

/// The reported case: the end cuts the outer circle into a short arc and
/// a long one, numbered `#0` and `#1`, and the old name is as like both.
/// They are arcs of one circle (their own directions either way round), so
/// the joint takes its centre and axis without a question. It still means
/// the circle it meant, so it says nothing (mitcad#4547): before, it told
/// the usual notice of a renamed edge, found on the first arc, until Auto
/// Fix wrote that arc in.
#[test]
fn a_joint_on_arcs_of_one_circle_takes_the_circle() {
    let (frame, renamed) = joint_frame([
        arc([0.0, 0.0], 25.0, 1.0, 240.0, 300.0),
        arc([0.0, 0.0], 25.0, -1.0, 240.0, 300.0),
    ]);
    let [origin, z] = frame.unwrap_or_else(|e| panic!("{e}"));
    assert!(close(origin, [0.0, 0.0, 10.0]), "{origin:?}");
    // The circle's axis, either way along it.
    assert!(close([z[0], z[1], z[2].abs()], [0.0, 0.0, 1.0]), "{z:?}");
    assert!(renamed.is_empty(), "{renamed:?}");
}

/// A renamed arc found alone (no tie) keeps the notice of a renamed edge
/// (mitcad#4547): only a tie the circle settles is silent.
#[test]
fn a_joint_on_one_renamed_arc_keeps_the_notice() {
    let kernel = MockKernel::default();
    kernel.edge_curves.borrow_mut().insert(
        edge(END, ARC_0).to_string(),
        arc([0.0, 0.0], 25.0, 1.0, 240.0, 300.0),
    );
    let mut shape = tube();
    shape.faces.retain(|f| f.to_string() != ARC_1);
    shape.edges.retain(|(_, b)| b.to_string() != ARC_1);
    let mut on = OnTube {
        kernel: &kernel,
        shape,
        renamed: Vec::new(),
    };
    let geometry = GeomRef::Edge {
        body: body(),
        edge: edge(END, OLD_ARC),
    };
    origin_frame(&mut on, &geometry).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        on.renamed,
        [format!(
            "edge {} found as {}",
            edge(END, OLD_ARC),
            edge(END, ARC_0)
        )]
    );
}

/// A real tie stays a question: arcs of two circles (another centre or
/// radius) give the joint other frames, and straight pieces other middles;
/// the error lists both candidates.
#[test]
fn a_joint_on_pieces_of_different_curves_stays_ambiguous() {
    let line = |x: f64| CurveGeometry::Line {
        start: [x, 0.0, 10.0],
        end: [x + 5.0, 0.0, 10.0],
    };
    for curves in [
        [
            arc([0.0, 0.0], 25.0, 1.0, 240.0, 300.0),
            arc([3.0, 0.0], 25.0, 1.0, 60.0, 120.0),
        ],
        [
            arc([0.0, 0.0], 25.0, 1.0, 240.0, 300.0),
            arc([0.0, 0.0], 22.0, 1.0, 60.0, 120.0),
        ],
        [line(0.0), line(10.0)],
    ] {
        let (frame, renamed) = joint_frame(curves.clone());
        let error = frame.expect_err("ambiguous");
        assert!(error.contains("ambiguous"), "{curves:?}: {error}");
        assert!(
            error.contains(&edge(END, ARC_0).to_string())
                && error.contains(&edge(END, ARC_1).to_string()),
            "{error}"
        );
        assert!(renamed.is_empty(), "{renamed:?}");
    }
}

/// The region keys of an Extrude's profiles, as its definition lists them.
fn profile_keys(doc: &mitcad_model::Document<MockKernel>, uid: &str) -> Vec<String> {
    let def = query(doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["profiles"]
        .as_array()
        .unwrap_or_else(|| panic!("no profiles: {def}"))
        .iter()
        .map(|p| p["region"].as_str().unwrap().to_owned())
        .collect()
}

/// Auto Fix's region repair (mitcad#4490, Wanted 2): the Extrude of the
/// piece around the face and the face's piece below the small circle
/// (mitcad#4410's `a_face_inside_a_drawn_area_finds_the_area_when_shortened`)
/// warns, with the face shortened, that the piece around it was found as the
/// drawn area. Auto Fix writes the area's key in its place; the piece found
/// exactly has no warning and stays listed. Auto Fix checks its fix by
/// computing it, and the fixed Extrude takes the area alone, the piece left
/// out by the rule Extrude has (`extrude::without_pieces_within`), so it
/// needs no rule of its own.
#[test]
fn auto_fix_of_a_piece_found_as_the_drawn_area_keeps_the_area_alone() {
    let (mut doc, ids) = circles_on_the_face(&[(CENTER_OF_FACE, WRAP), (ROLL_CENTER, ROLL)]);
    let (wrap, roll) = (ids[0].clone(), ids[1].clone());
    let names = |key: &RegionKey, id: &str| key.segments().any(|s| s.curve.to_string() == id);
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    let outside: Vec<RegionKey> = output
        .own
        .earlier()
        .iter()
        .filter(|r| names(&r.profile.key, &wrap))
        .map(|r| r.profile.key.clone())
        .collect();
    assert_eq!(outside.len(), 1, "{outside:?}");
    assert!(names_face_edge(&outside[0]), "{}", outside[0]);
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
    let (outside, below) = (outside[0].clone(), below[0].clone());
    extrude(&mut doc, &[outside.clone(), below.clone()]);

    shorten(&mut doc);
    extrude_ok(&doc);
    let warnings = doc.warnings(FeatureUid(4)).to_vec();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].starts_with(&format!("region {outside} found as ")),
        "{warnings:?}"
    );
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    let area = output
        .region_info
        .iter()
        .find(|r| r.profile.loops.len() == 2 && names(&r.profile.key, &wrap))
        .unwrap_or_else(|| panic!("no area: {:?}", output.region_info))
        .profile
        .clone();

    let report: Value = command(&mut doc, json!({"cmd": "auto_fix", "features": ["F4"]}));
    extrude_ok(&doc);
    assert!(
        doc.warnings(FeatureUid(4)).is_empty(),
        "{:?} {report}",
        doc.warnings(FeatureUid(4))
    );
    assert_eq!(
        profile_keys(&doc, "F4"),
        [area.key.to_string(), below.to_string()],
        "{report}"
    );
    // Both keys are found exactly now; the Extrude takes the area alone.
    let output = doc.sketch_output(FeatureUid(3)).unwrap();
    let profiles: Vec<ProfileRef> = [area.key.clone(), below]
        .into_iter()
        .map(|k| ProfileRef::new(FeatureUid(3), k))
        .collect();
    for p in &profiles {
        assert!(output.found(&p.region).unwrap().exact, "{}", p.region);
    }
    let regions = selected_regions(output, &profiles)
        .unwrap_or_else(|p| panic!("no region for {}", p.region));
    assert_eq!(regions.len(), 1, "{regions:?}");
    assert_eq!(regions[0].loops, area.loops);
}
