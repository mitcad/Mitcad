// SPDX-License-Identifier: MIT
//! A shaded isometric view of an assembly whose bodies touch (mitcad#5377,
//! follow-up of mitcad#5158 and mitcad#5141): a tube (the hub) standing on
//! a plate, a bush inside the tube, flush with its bore and standing on
//! the plate too, rising out of the tube's top, and two ribs on the plate
//! against the tube's side. Each body is meshed on its own, as the kernel
//! meshes it: the tube's bore and the bush's outside are the same cylinder
//! cut into a different number of strips, so the bush's strips pass a few
//! hundredths of a millimetre through the tube's bore and its top ring,
//! and the plate's top runs under the tube, the bush and the ribs. In the
//! base view, and in a detail at each place where the tube, the bush, the
//! ribs and the plate meet, `drawing_shading_check` finds no point where a
//! triangle is painted over a nearer one, and the base view leaves no
//! point unpainted.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::FaceMeshes;
use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

type V3 = [f64; 3];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: V3) -> V3 {
    let length = dot(a, a).sqrt();
    a.map(|v| v / length)
}

/// A body's faces' meshes built face by face, each triangle with its own
/// corners, counter-clockwise seen from outside, with the surface's
/// normals there (as `Kernel::face_meshes` gives them).
#[derive(Default)]
struct Mesher {
    mesh: FaceMeshes,
    count: u32,
}

impl Mesher {
    fn triangle(&mut self, p: [V3; 3], n: [V3; 3]) {
        let first = self.mesh.vertices.len() as u32;
        self.mesh.vertices.extend(p);
        self.mesh.normals.extend(n);
        self.mesh.triangles.push([first, first + 1, first + 2]);
        self.count += 1;
    }

    /// A quadrilateral as the triangles (a, b, c) and (a, c, d).
    fn quad(&mut self, p: [V3; 4], n: [V3; 4]) {
        self.triangle([p[0], p[1], p[2]], [n[0], n[1], n[2]]);
        self.triangle([p[0], p[2], p[3]], [n[0], n[2], n[3]]);
    }

    fn flat(&mut self, p: [V3; 4], n: V3) {
        self.quad(p, [n; 4]);
    }

    /// Ends a face.
    fn face(&mut self) {
        self.mesh.face_triangles.push(self.count);
        self.count = 0;
    }
}

/// The plate's top, on which the tube, the bush and the ribs stand.
const PLATE_TOP: f64 = 0.0;
/// The tube: its outer and inner radius, its height and its strips.
const TUBE_OUTER: f64 = 20.0;
const TUBE_INNER: f64 = 12.0;
const TUBE_TOP: f64 = 40.0;
const TUBE_STRIPS: usize = 48;
/// The bush, flush with the tube's bore, rising out of its top.
const BUSH_OUTER: f64 = TUBE_INNER;
const BUSH_INNER: f64 = 8.0;
const BUSH_TOP: f64 = 46.0;
const BUSH_STRIPS: usize = 40;
/// The ribs: how high at the tube, how far out from the axis, how thick.
const RIB_HEIGHT: f64 = 25.0;
const RIB_END: f64 = 50.0;
const RIB_THICKNESS: f64 = 4.0;

/// The eye of the view: above, in front and to the right (isometric).
const EYE: V3 = [1.0, -1.0, 1.0];

/// A box's six sides, outward.
fn box_mesh(lo: V3, hi: V3) -> FaceMeshes {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    let mut m = Mesher::default();
    for (p, n) in [
        (
            [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
            [0.0, 0.0, -1.0],
        ),
        (
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [0.0, 0.0, 1.0],
        ),
        (
            [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            [0.0, -1.0, 0.0],
        ),
        (
            [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
            [0.0, 1.0, 0.0],
        ),
        (
            [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
            [-1.0, 0.0, 0.0],
        ),
        (
            [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            [1.0, 0.0, 0.0],
        ),
    ] {
        m.flat(p, n);
        m.face();
    }
    m.mesh
}

/// A tube about the z axis from `PLATE_TOP` to `top`, cut into `strips`
/// strips each its whole height (as the kernel meshes a cylinder): its
/// outside, its bore, its top ring and its bottom ring.
fn tube_mesh(outer: f64, inner: f64, top: f64, strips: usize) -> FaceMeshes {
    let angle = |i: usize| i as f64 * std::f64::consts::TAU / strips as f64;
    let at = |radius: f64, a: f64, z: f64| [radius * a.cos(), radius * a.sin(), z];
    let radial = |a: f64| [a.cos(), a.sin(), 0.0];
    let inward = |a: f64| [-a.cos(), -a.sin(), 0.0];
    let bottom = PLATE_TOP;
    let mut m = Mesher::default();
    // The outside, its normals away from the axis.
    for i in 0..strips {
        let (a0, a1) = (angle(i), angle(i + 1));
        m.quad(
            [
                at(outer, a0, bottom),
                at(outer, a1, bottom),
                at(outer, a1, top),
                at(outer, a0, top),
            ],
            [radial(a0), radial(a1), radial(a1), radial(a0)],
        );
    }
    m.face();
    // The bore, its normals toward the axis.
    for i in 0..strips {
        let (a0, a1) = (angle(i), angle(i + 1));
        m.quad(
            [
                at(inner, a0, bottom),
                at(inner, a0, top),
                at(inner, a1, top),
                at(inner, a1, bottom),
            ],
            [inward(a0), inward(a0), inward(a1), inward(a1)],
        );
    }
    m.face();
    // The top ring, up.
    for i in 0..strips {
        let (a0, a1) = (angle(i), angle(i + 1));
        m.flat(
            [
                at(inner, a0, top),
                at(outer, a0, top),
                at(outer, a1, top),
                at(inner, a1, top),
            ],
            [0.0, 0.0, 1.0],
        );
    }
    m.face();
    // The bottom ring, down, on the plate.
    for i in 0..strips {
        let (a0, a1) = (angle(i), angle(i + 1));
        m.flat(
            [
                at(inner, a0, bottom),
                at(inner, a1, bottom),
                at(outer, a1, bottom),
                at(outer, a0, bottom),
            ],
            [0.0, 0.0, -1.0],
        );
    }
    m.face();
    m.mesh
}

/// A rib on the plate against the tube's side: a wedge along `along` (a
/// unit direction in the plate's plane) from the tube, where its inner end
/// touches the tube's cylinder at its two edges, out to `RIB_END` from the
/// axis, `RIB_HEIGHT` high at the tube and sloping down to the plate.
fn rib_mesh(along: [f64; 2]) -> FaceMeshes {
    let half = RIB_THICKNESS / 2.0;
    let u0 = (TUBE_OUTER * TUBE_OUTER - half * half).sqrt();
    let u1 = RIB_END;
    let h = RIB_HEIGHT;
    let z0 = PLATE_TOP;
    // Local (u along, v across to its left, z up) to the model.
    let across = [-along[1], along[0]];
    let to = |u: f64, v: f64, z: f64| {
        [
            u * along[0] + v * across[0],
            u * along[1] + v * across[1],
            z,
        ]
    };
    let normal = |nu: f64, nv: f64, nz: f64| {
        unit([
            nu * along[0] + nv * across[0],
            nu * along[1] + nv * across[1],
            nz,
        ])
    };
    let mut m = Mesher::default();
    // Its right side (v = -half) and its left side (v = +half).
    m.triangle(
        [to(u0, -half, z0), to(u1, -half, z0), to(u0, -half, z0 + h)],
        [normal(0.0, -1.0, 0.0); 3],
    );
    m.face();
    m.triangle(
        [to(u0, half, z0), to(u0, half, z0 + h), to(u1, half, z0)],
        [normal(0.0, 1.0, 0.0); 3],
    );
    m.face();
    // Its bottom on the plate.
    m.flat(
        [
            to(u0, -half, z0),
            to(u0, half, z0),
            to(u1, half, z0),
            to(u1, -half, z0),
        ],
        normal(0.0, 0.0, -1.0),
    );
    m.face();
    // Its inner end against the tube.
    m.flat(
        [
            to(u0, -half, z0),
            to(u0, -half, z0 + h),
            to(u0, half, z0 + h),
            to(u0, half, z0),
        ],
        normal(-1.0, 0.0, 0.0),
    );
    m.face();
    // Its slope from the tube down to the plate.
    m.flat(
        [
            to(u1, -half, z0),
            to(u1, half, z0),
            to(u0, half, z0 + h),
            to(u0, -half, z0 + h),
        ],
        normal(h, 0.0, u1 - u0),
    );
    m.face();
    m.mesh
}

/// A body of the mock kernel given the faces' meshes: the shape of the
/// body `uid` meshes as `mesh` from now on.
fn mesh_body(doc: &Document<MockKernel>, uid: &str, mesh: FaceMeshes) {
    let body: BodyUid = serde_json::from_value(json!(uid)).unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    doc.kernel()
        .shape_face_meshes
        .borrow_mut()
        .insert(history, mesh);
}

/// The answer of `drawing_shading_check` for one view of D1.
fn checked(doc: &Document<MockKernel>, view: u64) -> Value {
    let answer = query(
        doc,
        json!({"query": "drawing_shading_check", "drawing": "D1", "view": view, "samples": 800}),
    );
    let views = answer["views"].as_array().unwrap();
    assert_eq!(views.len(), 1, "{answer}");
    views[0].clone()
}

/// The five bodies as boxes of the mock kernel (F2.b0 the plate, F4.b0 the
/// tube, F6.b0 the bush, F8.b0 and F10.b0 the ribs), then meshed as the
/// assembly.
fn assembly() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (k, [x, y, w, d, h]) in [
        [-60.0, -60.0, 120.0, 120.0, 10.0],
        [-20.0, -20.0, 40.0, 40.0, 40.0],
        [-12.0, -12.0, 24.0, 24.0, 46.0],
        [20.0, -2.0, 30.0, 4.0, 25.0],
        [-2.0, -50.0, 4.0, 30.0, 25.0],
    ]
    .into_iter()
    .enumerate()
    {
        let sketch = format!("F{}", 2 * k + 1);
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, y], "width": w, "height": d},
                {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
                  "extent": {"type": "distance", "distance": h}, "operation": "new_body"}},
            ]),
        );
    }
    mesh_body(
        &doc,
        "F2.b0",
        box_mesh([-60.0, -60.0, PLATE_TOP - 10.0], [60.0, 60.0, PLATE_TOP]),
    );
    mesh_body(
        &doc,
        "F4.b0",
        tube_mesh(TUBE_OUTER, TUBE_INNER, TUBE_TOP, TUBE_STRIPS),
    );
    mesh_body(
        &doc,
        "F6.b0",
        tube_mesh(BUSH_OUTER, BUSH_INNER, BUSH_TOP, BUSH_STRIPS),
    );
    mesh_body(&doc, "F8.b0", rib_mesh([1.0, 0.0]));
    mesh_body(&doc, "F10.b0", rib_mesh([0.0, -1.0]));
    doc
}

#[test]
fn a_hub_bush_and_plate_that_touch_show_no_specks() {
    let mut doc = assembly();
    // The case: the bush's strips at its outside's radius, between two of
    // the tube's corners, lie outside the tube's bore, which is cut into
    // more strips: the two bodies pass through each other there by the
    // strips' sag, and through the tube's top ring.
    let sag =
        |radius: f64, strips: usize| radius * (1.0 - (std::f64::consts::PI / strips as f64).cos());
    assert!(
        sag(TUBE_INNER, TUBE_STRIPS) > 0.02
            && sag(BUSH_OUTER, BUSH_STRIPS) > sag(TUBE_INNER, TUBE_STRIPS)
    );
    command(
        &mut doc,
        json!([
            {"cmd": "add_drawing", "name": "Hub"},
            {"cmd": "add_drawing_view", "drawing": "Hub", "type": "base",
             "direction": {"toward_eye": EYE, "up": [0, 0, 1]},
             "at": [200, 150], "scale": "1:2", "style": {"shaded": true}},
        ]),
    );
    let base = checked(&doc, 1);
    // The plate's top, the tube's and the bush's outsides, bores and top
    // rings, the ribs' sides and slopes turned to the eye.
    assert!(base["triangles"].as_u64().unwrap() > 200, "{base}");
    assert!(base["samples"].as_u64().unwrap() > 50_000, "{base}");
    assert_eq!(base["hidden_shown"], 0, "{base}");
    assert_eq!(base["unpainted"], 0, "{base}");

    // Where they meet, each in a detail of the view, sampled closer: the
    // bush rising out of the tube's top at the front, the tube standing on
    // the plate at the front, and a rib meeting the tube on the plate.
    let eye = unit(EYE);
    let x = unit(cross([0.0, 0.0, 1.0], eye));
    let y = cross(eye, x);
    let front = std::f64::consts::FRAC_1_SQRT_2;
    let places: [(V3, [f64; 2]); 3] = [
        (
            [TUBE_INNER * front, -TUBE_INNER * front, TUBE_TOP],
            [60.0, 60.0],
        ),
        (
            [TUBE_OUTER * front, -TUBE_OUTER * front, PLATE_TOP],
            [340.0, 60.0],
        ),
        (
            [
                (TUBE_OUTER * TUBE_OUTER - RIB_THICKNESS * RIB_THICKNESS / 4.0).sqrt(),
                -RIB_THICKNESS / 2.0,
                PLATE_TOP,
            ],
            [340.0, 230.0],
        ),
    ];
    for (k, (near, at)) in places.into_iter().enumerate() {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
                   "center": [dot(near, x), dot(near, y)], "radius": 8, "at": at}),
        );
        let detail = checked(&doc, 2 + k as u64);
        assert!(
            detail["samples"].as_u64().unwrap() > 10_000,
            "{near:?}: {detail}"
        );
        assert_eq!(detail["hidden_shown"], 0, "{near:?}: {detail}");
    }

    // Without the edges drawn over the faces: the same faces.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"shaded": true, "edges": false}}),
    );
    let bare = checked(&doc, 1);
    assert_eq!(bare["hidden_shown"], 0, "{bare}");
    assert_eq!(bare["unpainted"], 0, "{bare}");
}
