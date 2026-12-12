// SPDX-License-Identifier: MIT
//! Sketches on general cones and cylinders, continued (mitcad#4312) through
//! the JSON api with the mock kernel, on the faces of
//! `sketch_general_face_4290_tests`: a loft from a half circle to a point
//! off its axis (a general cone) and an open half ellipse extruded along +Z
//! (a general cylinder), which the mock's `face_rulings` describes.
//!
//! - A tapered Extrude and a tapered Emboss of a rectangle: the regions'
//!   tops the kernel gets (`face_emboss`, kept by the mock) moved along the
//!   faces' normals by the depth put each wall at the taper angle from the
//!   face's normal at the middle of its foot, leaning out of the region,
//!   within 0.01 degrees.
//! - Emboss with Along 5 mm and Rotation 30 degrees on both faces: the
//!   rectangle's corners on the face where the sketch's corners turned 30
//!   degrees about its middle and moved 5 mm along the face's lines lie
//!   (the development keeps lengths and angles), within 0.01 mm; Around 10
//!   degrees on a loft from the half circle to a point on its axis (a cone
//!   of revolution the face's lines make, no cone face to the kernel): the
//!   corners turned 10 degrees about the axis; on the general cylinder, the
//!   corners moved across its lines by the angle times the radius of the
//!   ellipse's bend at the sketch's origin.
//! - A decal on the general cone wraps through the face's development: its
//!   corners where the sketch's points of the same coordinates lie, all its
//!   points on the cone; a twisted face refuses a decal in words.
//!
//! The kernel's own tapered region is the geometry test's
//! (`geometry/tests/test_face_rulings.cpp`).

use serde_json::{Value, json};

use mitcad_model::developed::parametrised;
use mitcad_model::kernel::{Curve3, FaceRegion, FaceRulingKind, FaceRulings};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap()
}

fn status_ok(doc: &Document<MockKernel>, feature: &str) {
    match doc.status(feature.parse().unwrap()) {
        Some(FeatureStatus::Ok) => {}
        other => panic!("{feature}: {other:?}"),
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    scale(a, 1.0 / norm(a))
}

fn xyz(v: &Value) -> [f64; 3] {
    [
        v[0].as_f64().unwrap(),
        v[1].as_f64().unwrap(),
        v[2].as_f64().unwrap(),
    ]
}

/// The face the tests sketch on, as in the mitcad#4290 tests: a side of
/// the block Sketch1's 60 x 40 rectangle extruded 20 makes (F2.b0), which
/// the mock describes as made of straight lines.
const FACE: &str = "F2:side(c1[c4,c2])";

/// The faces: a loft from the half circle of radius 20 about the origin
/// in the XY plane to `apex`, or the open half ellipse 30 by 10 extruded
/// along +Z.
#[derive(Clone, Copy, Debug)]
enum Face {
    Cone { apex: [f64; 3] },
    Cylinder,
}

/// The general cone of the mitcad#4290 tests: its apex off the circle's
/// axis.
const OBLIQUE: Face = Face::Cone {
    apex: [10.0, 0.0, 40.0],
};

/// A loft to a point on the circle's axis: a cone of revolution about +Z,
/// which only the face's lines make.
const UPRIGHT: Face = Face::Cone {
    apex: [0.0, 0.0, 40.0],
};

impl Face {
    fn rulings(self) -> FaceRulings {
        match self {
            Face::Cone { apex } => FaceRulings {
                kind: FaceRulingKind::Cone { apex },
                across: Curve3::Conic {
                    center: [0.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    x_axis: [1.0, 0.0, 0.0],
                    major: 20.0,
                    minor: 20.0,
                    start: 0.0,
                    end: std::f64::consts::PI,
                    closed: false,
                },
                point: [0.0, 20.0, 0.0],
                normal: self.normal([0.0, 20.0, 0.0]),
            },
            Face::Cylinder => FaceRulings {
                kind: FaceRulingKind::Cylinder {
                    direction: [0.0, 0.0, 1.0],
                },
                across: Curve3::Conic {
                    center: [0.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    x_axis: [1.0, 0.0, 0.0],
                    major: 30.0,
                    minor: 10.0,
                    start: 0.0,
                    end: std::f64::consts::PI,
                    closed: false,
                },
                point: [0.0, 10.0, 0.0],
                normal: [0.0, 1.0, 0.0],
            },
        }
    }

    /// The face's unit normal out of the material at its point `p`: a
    /// cone's across its line through `p` and the circle's tangent where
    /// that line meets it (towards +Y at the circle's top), the ellipse's
    /// outward normal.
    fn normal(self, p: [f64; 3]) -> [f64; 3] {
        match self {
            Face::Cone { apex } => {
                let foot = add(apex, scale(sub(p, apex), apex[2] / (apex[2] - p[2])));
                let theta = foot[1].atan2(foot[0]);
                let tangent = [-theta.sin(), theta.cos(), 0.0];
                unit(cross(sub(foot, apex), tangent))
            }
            Face::Cylinder => unit([p[0] / 900.0, p[1] / 100.0, 0.0]),
        }
    }

    /// How far `p` lies off the face.
    fn off(self, p: [f64; 3]) -> f64 {
        match self {
            Face::Cone { apex } => {
                let foot = add(apex, scale(sub(p, apex), apex[2] / (apex[2] - p[2])));
                (foot[0].hypot(foot[1]) - 20.0).abs() * (apex[2] - p[2]) / apex[2]
            }
            Face::Cylinder => ((p[0] / 30.0).powi(2) + (p[1] / 10.0).powi(2)).sqrt() * 10.0 - 10.0,
        }
    }

    /// A rectangle's corner and size in the sketch on the face.
    fn rectangle(self) -> ([f64; 2], [f64; 2]) {
        match self {
            Face::Cone { .. } => ([-4.0, -20.0], [8.0, 6.0]),
            Face::Cylinder => ([-3.0, 8.0], [6.0, 4.0]),
        }
    }
}

/// The block whose side `face` describes, with Sketch F3 on that side and
/// the rectangle in it; its region.
fn sketched(face: Face) -> (Document<MockKernel>, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    status_ok(&d, "F2");
    d.kernel()
        .face_rulings
        .borrow_mut()
        .insert(FACE.to_owned(), face.rulings());
    let created = command(
        &mut d,
        json!({"cmd": "sketch.create",
               "plane": {"face": FACE, "body": "F2.b0", "developed": {}}}),
    );
    assert_eq!(created["uid"], "F3");
    status_ok(&d, "F3");
    let (corner, size) = face.rectangle();
    let rectangle = command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": corner,
               "width": size[0], "height": size[1]}),
    );
    let region = rectangle["region"].as_str().unwrap().to_owned();
    (d, region)
}

/// The regions and the offset `face_emboss` was last given for `feature`.
fn embossed(d: &Document<MockKernel>, feature: &str) -> (Vec<FaceRegion>, f64) {
    let kept = d.kernel().face_embossed.borrow();
    let (_, regions, offset) = kept
        .iter()
        .rev()
        .find(|(f, ..)| f == feature)
        .unwrap_or_else(|| panic!("no face_emboss for {feature}"));
    (regions.clone(), *offset)
}

/// A curve's point at the fraction `f` of its parameters.
fn at(curve: &Curve3, f: f64) -> [f64; 3] {
    let (point, t0, t1) = parametrised(curve).expect("a curve with points");
    point(t0 + (t1 - t0) * f)
}

/// Each wall's lean from the face's normal at the middle of its foot
/// (degrees): the top's point in the plane square to the foot's curve
/// there, the top being the tops' curves moved `offset` along the normals;
/// with whether it leans out of the region.
fn leans(face: Face, region: &FaceRegion, offset: f64) -> Vec<(String, f64, bool)> {
    assert_eq!(region.tops.len(), region.loops.len(), "{region:?}");
    let feet = &region.loops[0];
    let tops = &region.tops[0];
    assert_eq!(feet.len(), tops.len());
    // The region's middle on the face.
    let mut centre = [0.0; 3];
    for foot in feet {
        centre = add(centre, scale(at(&foot.curve, 0.0), 1.0 / feet.len() as f64));
    }
    feet.iter()
        .zip(tops)
        .map(|(foot, top)| {
            assert_eq!(foot.name, top.name);
            let b = at(&foot.curve, 0.5);
            let along = unit(sub(
                at(&foot.curve, 0.5 + 1e-6),
                at(&foot.curve, 0.5 - 1e-6),
            ));
            let n = face.normal(b);
            let lifted = |f: f64| {
                let q = at(&top.curve, f);
                add(q, scale(face.normal(q), offset))
            };
            let side = |f: f64| dot(sub(lifted(f), b), along);
            // Where the top crosses the plane square to the foot.
            let steps = 400;
            let k = (0..steps)
                .find(|k| {
                    let (a, c) = (
                        side(*k as f64 / steps as f64),
                        side((*k + 1) as f64 / steps as f64),
                    );
                    a == 0.0 || (a < 0.0) != (c < 0.0)
                })
                .unwrap_or_else(|| {
                    panic!("the top of {} does not cross its foot's plane", top.name)
                });
            let (mut lo, mut hi) = (k as f64 / steps as f64, (k + 1) as f64 / steps as f64);
            let low_side = side(lo) < 0.0;
            for _ in 0..80 {
                let m = (lo + hi) / 2.0;
                if (side(m) < 0.0) == low_side {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            let wall = sub(lifted((lo + hi) / 2.0), b);
            let up = offset.signum() * dot(wall, n);
            let lean = (up / norm(wall)).clamp(-1.0, 1.0).acos().to_degrees();
            let lateral = sub(wall, scale(n, dot(wall, n)));
            (foot.name.clone(), lean, dot(lateral, sub(b, centre)) > 0.0)
        })
        .collect()
}

#[test]
fn tapered_extrude_and_emboss_lean_by_the_angle_on_general_faces() {
    let taper = 5.0f64.to_radians();
    for face in [OBLIQUE, Face::Cylinder] {
        let (mut d, region) = sketched(face);
        // Extrude (F4) 1 mm out of the face, tapered 5 degrees.
        command(
            &mut d,
            json!({"cmd": "add_feature", "def": {"type": "extrude",
                   "profiles": [{"sketch": "F3", "region": region}],
                   "extent": {"type": "distance", "distance": 1, "taper": taper},
                   "operation": "join"}}),
        );
        status_ok(&d, "F4");
        let spec = d
            .kernel()
            .specs
            .borrow()
            .iter()
            .rev()
            .find(|s| s.starts_with("face_emboss F4 "))
            .cloned()
            .unwrap();
        assert!(spec.ends_with(" tapered"), "{spec}");
        // Emboss (F5) sinks it 1 mm, tapered 5 degrees too.
        command(
            &mut d,
            json!({"cmd": "add_feature", "def": {"type": "emboss",
                   "profiles": [{"sketch": "F3", "region": region}],
                   "depth": 1, "mode": "sink", "taper_angle": taper}}),
        );
        status_ok(&d, "F5");
        for (feature, want_offset) in [("F4", 1.0), ("F5", -1.0)] {
            let (regions, offset) = embossed(&d, feature);
            assert_eq!(offset, want_offset);
            assert_eq!(regions.len(), 1);
            let walls = leans(face, &regions[0], offset);
            assert_eq!(walls.len(), 4, "{walls:?}");
            for (name, lean, out) in walls {
                assert!(
                    (lean - 5.0).abs() < 0.01,
                    "{face:?} {feature} wall {name}: {lean} degrees"
                );
                assert!(out, "{face:?} {feature} wall {name} leans into the region");
            }
            // The tops lie on the face (under the moved face).
            for top in &regions[0].tops[0] {
                for f in [0.0, 0.3, 1.0] {
                    let p = at(&top.curve, f);
                    assert!(face.off(p).abs() < 1e-5, "{face:?} {}: {p:?}", top.name);
                }
            }
        }
    }
}

/// The face's points of the sketch points `points`.
fn on_face(d: &Document<MockKernel>, points: &[[f64; 2]]) -> Vec<[f64; 3]> {
    let answer = query(
        d,
        json!({"query": "sketch_surface", "sketch": "F3", "points": points}),
    );
    answer["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| xyz(&p["at"]))
        .collect()
}

/// The ends of the region's outer loop's curves, where the kernel was to
/// raise it.
fn corners_raised(d: &Document<MockKernel>, feature: &str) -> Vec<[f64; 3]> {
    let (regions, _) = embossed(d, feature);
    regions[0].loops[0]
        .iter()
        .map(|c| at(&c.curve, 0.0))
        .collect()
}

/// Every point of `got` within `tolerance` of one of `want`, and the other
/// way round.
fn same_points(got: &[[f64; 3]], want: &[[f64; 3]], tolerance: f64) {
    for (a, b) in [(got, want), (want, got)] {
        for p in a {
            let nearest = b
                .iter()
                .map(|q| norm(sub(*p, *q)))
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < tolerance, "{p:?} is {nearest} from {b:?}");
        }
    }
}

/// The rectangle's corners in the sketch.
fn rectangle_corners(face: Face) -> Vec<[f64; 2]> {
    let ([x, y], [w, h]) = face.rectangle();
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

#[test]
fn emboss_offsets_move_the_profiles_on_general_faces() {
    for face in [OBLIQUE, Face::Cylinder] {
        let (mut d, region) = sketched(face);
        // Along 5 mm and Rotation 30 degrees.
        command(
            &mut d,
            json!({"cmd": "add_feature", "def": {"type": "emboss",
                   "profiles": [{"sketch": "F3", "region": region}],
                   "depth": 0.5, "along_axis": 5, "rotation_angle": 30.0f64.to_radians()}}),
        );
        status_ok(&d, "F4");
        let corners = rectangle_corners(face);
        let middle = [
            (corners[0][0] + corners[2][0]) / 2.0,
            (corners[0][1] + corners[2][1]) / 2.0,
        ];
        let (sin, cos) = 30.0f64.to_radians().sin_cos();
        let moved: Vec<[f64; 2]> = corners
            .iter()
            .map(|p| {
                let (x, y) = (p[0] - middle[0], p[1] - middle[1]);
                [
                    middle[0] + x * cos - y * sin,
                    middle[1] + x * sin + y * cos + 5.0,
                ]
            })
            .collect();
        same_points(&corners_raised(&d, "F4"), &on_face(&d, &moved), 0.01);
    }

    // Around 10 degrees on a cone of revolution only the lines make: the
    // corners turned 10 degrees about +Z.
    let (mut d, region) = sketched(UPRIGHT);
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "emboss",
               "profiles": [{"sketch": "F3", "region": region}],
               "depth": 0.5, "around_angle": 10.0f64.to_radians()}}),
    );
    status_ok(&d, "F4");
    let (sin, cos) = 10.0f64.to_radians().sin_cos();
    let turned: Vec<[f64; 3]> = on_face(&d, &rectangle_corners(UPRIGHT))
        .iter()
        .map(|p| [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos, p[2]])
        .collect();
    let raised = corners_raised(&d, "F4");
    same_points(&raised, &turned, 0.01);
    // The turn about the axis, angle by angle.
    for p in &raised {
        let nearest = turned
            .iter()
            .min_by(|a, b| norm(sub(**a, *p)).total_cmp(&norm(sub(**b, *p))))
            .unwrap();
        let (a, b) = (p[1].atan2(p[0]), nearest[1].atan2(nearest[0]));
        assert!((a - b).to_degrees().abs() < 0.01, "{p:?} {nearest:?}");
    }

    // Around 10 degrees on the general cylinder: across its lines by the
    // angle times the ellipse's radius of bend at (0, 10), 30^2 / 10.
    let (mut d, region) = sketched(Face::Cylinder);
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "emboss",
               "profiles": [{"sketch": "F3", "region": region}],
               "depth": 0.5, "around_angle": 10.0f64.to_radians()}}),
    );
    status_ok(&d, "F4");
    let across = 10.0f64.to_radians() * 90.0;
    let moved: Vec<[f64; 2]> = rectangle_corners(Face::Cylinder)
        .iter()
        .map(|p| [p[0] + across, p[1]])
        .collect();
    same_points(&corners_raised(&d, "F4"), &on_face(&d, &moved), 0.01);
}

fn bmp_data() -> String {
    // A 24-bit BMP of 200 x 100 grey pixels.
    let (width, height) = (200u32, 100u32);
    let row = (width * 3).div_ceil(4) * 4;
    let pixels = row * height;
    let mut bytes = b"BM".to_vec();
    bytes.extend_from_slice(&(54 + pixels).to_le_bytes());
    bytes.extend_from_slice(&[0, 0, 0, 0]);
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

#[test]
fn a_decal_wraps_onto_a_general_cone_through_its_development() {
    let (mut d, _) = sketched(OBLIQUE);
    // At the face's middle: the decal's centre is the sketch's origin.
    command(
        &mut d,
        json!({"cmd": "insert_decal", "data": bmp_data(), "file_name": "label.bmp",
               "face": {"body": "F2.b0", "face": FACE}, "at": [0, 20, 0], "width": 12}),
    );
    let decals = query(&d, json!({"query": "decals"}));
    let decal = &decals[0];
    assert_eq!(decal["surface"], "general_cone", "{decal}");
    let center = [
        decal["center"][0].as_f64().unwrap(),
        decal["center"][1].as_f64().unwrap(),
    ];
    assert!(
        center[0].abs() < 1e-6 && center[1].abs() < 1e-6,
        "{center:?}"
    );
    // Its corners where the sketch's points of the same coordinates lie
    // (12 by 6 about the centre), every point of its grid on the cone.
    let want = on_face(&d, &[[-6.0, 3.0], [6.0, 3.0], [6.0, -3.0], [-6.0, -3.0]]);
    for (k, corner) in decal["corners"].as_array().unwrap().iter().enumerate() {
        let got = xyz(corner);
        assert!(norm(sub(got, want[k])) < 1e-6, "{k}: {got:?} {:?}", want[k]);
    }
    let points = decal["mesh"]["points"].as_array().unwrap();
    assert!(points.len() >= 4);
    for p in points {
        assert!(OBLIQUE.off(xyz(p)).abs() < 1e-6, "{p}");
    }
    // The grid follows the bend: more than one column across the lines.
    assert!(decal["mesh"]["columns"].as_u64().unwrap() > 1, "{decal}");

    // A face whose straight lines twist along them takes no decal.
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    let at = [30.0, 0.0, 10.0];
    d.kernel().face_rulings.borrow_mut().insert(
        FACE.to_owned(),
        FaceRulings {
            kind: FaceRulingKind::Twisted,
            across: Curve3::Point(at),
            point: at,
            normal: [0.0, -1.0, 0.0],
        },
    );
    let refused = d
        .command(
            &json!({"cmd": "insert_decal", "data": bmp_data(), "file_name": "label.bmp",
                    "face": {"body": "F2.b0", "face": FACE}, "at": at, "width": 12})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("twists along its straight lines"),
        "{refused}"
    );
}
