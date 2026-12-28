// SPDX-License-Identifier: MIT
//! A shaded drawing view paints the nearest face at each point
//! (mitcad#5141): a plate with a counterbored hole beside its filleted
//! front edge, seen from an isometric direction, whose fillet's long thin
//! triangles lie in front of the hole's surfaces where they overlap on
//! paper although the middles of those are nearer; and a block hidden
//! under a slab in a view of the two bodies. Painted by the triangles'
//! middles, the hole's surfaces and the block showed over the faces in
//! front of them; now `drawing_shading_check` finds no point where a face
//! behind another shows, the sheet shows none of the hidden block, and a
//! detail of the view is shaded as its parent.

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

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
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

/// Faces of [`counterbored_plate`] by their place (the top is 0).
const FILLET: usize = 1;
const COUNTERBORE: usize = 4;
const FLOOR: usize = 5;
const BORE: usize = 6;

/// A plate 200 x 60 x 20 mm (z from -10 to 10) whose top front edge (along
/// x at y 0) has a 3 mm fillet, meshed as long triangles the plate's
/// length (as the kernel meshes a cylindrical strip), and a counterbored
/// hole through it at (180, 12): 11 mm wide and 6 mm deep, 6.6 mm through.
/// Its faces: the top, the fillet, the front, the right end, the
/// counterbore's wall, its floor and the hole's wall; those turned away
/// from an eye above, in front and to the right are left out.
fn counterbored_plate() -> FaceMeshes {
    let (cx, cy) = (180.0, 12.0);
    let (outer, inner) = (5.5, 3.3);
    let segments = 32;
    let angle = |i: usize| i as f64 * std::f64::consts::TAU / segments as f64;
    let around = |radius: f64, a: f64, z: f64| [cx + radius * a.cos(), cy + radius * a.sin(), z];
    let mut m = Mesher::default();

    // The top: a ring between the counterbore's rim and a square round
    // it, and the rest round the square.
    let up = [0.0, 0.0, 1.0];
    let square = |a: f64| {
        let reach = 8.0 / a.cos().abs().max(a.sin().abs());
        [cx + reach * a.cos(), cy + reach * a.sin(), 10.0]
    };
    for i in 0..segments {
        let (a0, a1) = (angle(i), angle(i + 1));
        m.flat(
            [
                around(outer, a0, 10.0),
                square(a0),
                square(a1),
                around(outer, a1, 10.0),
            ],
            up,
        );
    }
    for [x0, y0, x1, y1] in [
        [0.0, 3.0, 200.0, 4.0],
        [0.0, 20.0, 200.0, 60.0],
        [0.0, 4.0, 172.0, 20.0],
        [188.0, 4.0, 200.0, 20.0],
    ] {
        m.flat(
            [
                [x0, y0, 10.0],
                [x1, y0, 10.0],
                [x1, y1, 10.0],
                [x0, y1, 10.0],
            ],
            up,
        );
    }
    m.face();

    // The fillet: four strips the plate's length, from the top round to
    // the front.
    let at = |x: f64, t: f64| [x, 3.0 - 3.0 * t.sin(), 7.0 + 3.0 * t.cos()];
    let normal = |t: f64| [0.0, -t.sin(), t.cos()];
    let step = std::f64::consts::FRAC_PI_2 / 4.0;
    for k in 0..4 {
        let (t0, t1) = (k as f64 * step, (k + 1) as f64 * step);
        m.quad(
            [at(0.0, t0), at(0.0, t1), at(200.0, t1), at(200.0, t0)],
            [normal(t0), normal(t1), normal(t1), normal(t0)],
        );
    }
    m.face();

    // The front, below the fillet.
    m.flat(
        [
            [0.0, 0.0, -10.0],
            [200.0, 0.0, -10.0],
            [200.0, 0.0, 7.0],
            [0.0, 0.0, 7.0],
        ],
        [0.0, -1.0, 0.0],
    );
    m.face();

    // The right end: its outline with the fillet's arc, as a fan.
    let mut outline: Vec<[f64; 2]> = vec![[0.0, -10.0], [60.0, -10.0], [60.0, 10.0]];
    for k in 0..=4 {
        let t = k as f64 * step;
        outline.push([3.0 - 3.0 * t.sin(), 7.0 + 3.0 * t.cos()]);
    }
    let end = |p: [f64; 2]| [200.0, p[0], p[1]];
    for k in 1..outline.len() - 1 {
        m.triangle(
            [end(outline[0]), end(outline[k]), end(outline[k + 1])],
            [[1.0, 0.0, 0.0]; 3],
        );
    }
    m.face();

    // The counterbore's wall, its floor and the hole's wall, the walls'
    // normals toward the axis.
    let wall = |m: &mut Mesher, radius: f64, z0: f64, z1: f64| {
        for i in 0..segments {
            let (a0, a1) = (angle(i), angle(i + 1));
            let inward = |a: f64| [-a.cos(), -a.sin(), 0.0];
            m.quad(
                [
                    around(radius, a0, z0),
                    around(radius, a0, z1),
                    around(radius, a1, z1),
                    around(radius, a1, z0),
                ],
                [inward(a0), inward(a0), inward(a1), inward(a1)],
            );
        }
        m.face();
    };
    wall(&mut m, outer, 4.0, 10.0);
    for i in 0..segments {
        let (a0, a1) = (angle(i), angle(i + 1));
        m.flat(
            [
                around(inner, a0, 4.0),
                around(outer, a0, 4.0),
                around(outer, a1, 4.0),
                around(inner, a1, 4.0),
            ],
            up,
        );
    }
    m.face();
    wall(&mut m, inner, -10.0, 4.0);
    m.mesh
}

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

/// The eye of the views: above, in front and to the right.
const EYE: V3 = [1.0, -1.0, 1.0];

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

/// A front-facing triangle seen along `eye`: its corners on paper (any
/// axes square to the eye), their depths toward the eye and its face.
struct Seen {
    paper: [[f64; 2]; 3],
    depths: [f64; 3],
    face: usize,
}

impl Seen {
    fn middle(&self) -> f64 {
        self.depths.iter().sum::<f64>() / 3.0
    }

    /// Its depth at a point on paper inside it by a little, None outside.
    fn depth_at(&self, p: [f64; 2]) -> Option<f64> {
        let [a, b, c] = self.paper;
        let det = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if det.abs() < 1e-12 {
            return None;
        }
        let u = ((p[0] - a[0]) * (c[1] - a[1]) - (p[1] - a[1]) * (c[0] - a[0])) / det;
        let v = ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / det;
        let w = 1.0 - u - v;
        let margin = 1e-6;
        (u > margin && v > margin && w > margin)
            .then(|| w * self.depths[0] + u * self.depths[1] + v * self.depths[2])
    }
}

/// The triangles of a mesh turned to the eye.
fn seen(mesh: &FaceMeshes, eye: V3) -> Vec<Seen> {
    let eye = unit(eye);
    let x = unit(cross([0.0, 0.0, 1.0], eye));
    let y = cross(eye, x);
    let mut face_of = Vec::new();
    for (face, count) in mesh.face_triangles.iter().enumerate() {
        face_of.extend(std::iter::repeat_n(face, *count as usize));
    }
    mesh.triangles
        .iter()
        .zip(face_of)
        .filter_map(|(t, face)| {
            let p = t.map(|i| mesh.vertices[i as usize]);
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            (dot(n, eye) > 1e-9 * dot(n, n).sqrt()).then(|| Seen {
                paper: p.map(|q| [dot(q, x), dot(q, y)]),
                depths: p.map(|q| dot(q, eye)),
                face,
            })
        })
        .collect()
}

/// Where painting the triangles by their middles' depths, the farthest
/// first (the order before mitcad#5141), shows a triangle behind the
/// nearest one by more than half a millimetre, tried at each triangle's
/// middle: the faces of the triangle painted last there and of the
/// nearest.
fn wrong_by_middles(seen: &[Seen]) -> Vec<(usize, usize)> {
    let mut wrong = Vec::new();
    for s in seen {
        let [a, b, c] = s.paper;
        let p = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
        let covering: Vec<(&Seen, f64)> = seen
            .iter()
            .filter_map(|t| t.depth_at(p).map(|d| (t, d)))
            .collect();
        let Some(nearest) = covering.iter().max_by(|x, y| x.1.total_cmp(&y.1)) else {
            continue;
        };
        let Some(last) = covering
            .iter()
            .max_by(|x, y| x.0.middle().total_cmp(&y.0.middle()))
        else {
            continue;
        };
        if last.1 < nearest.1 - 0.5 {
            wrong.push((last.0.face, nearest.0.face));
        }
    }
    wrong
}

/// The answer of `drawing_shading_check` for one view of D1.
fn checked(doc: &Document<MockKernel>, view: u64) -> Value {
    let answer = query(
        doc,
        json!({"query": "drawing_shading_check", "drawing": "D1", "view": view, "samples": 600}),
    );
    let views = answer["views"].as_array().unwrap();
    assert_eq!(views.len(), 1, "{answer}");
    views[0].clone()
}

/// The items of a view's group on the first sheet of D1.
fn view_items(doc: &Document<MockKernel>, id: u64) -> Vec<Value> {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    let group = sheet["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .unwrap_or_else(|| panic!("no view {id}: {sheet}"))["group"]
        .as_str()
        .unwrap()
        .to_owned();
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == group.as_str())
        .unwrap_or_else(|| panic!("no group {group}: {sheet}"))["items"]
        .as_array()
        .unwrap()
        .clone()
}

fn points(value: &Value) -> Vec<[f64; 2]> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
        .collect()
}

#[test]
fn a_counterbore_beside_a_fillet_shows_no_hidden_surface() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 200, "height": 60},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    let plate = counterbored_plate();
    // The case: painted by their middles, the hole's surfaces show over
    // the fillet that hides them.
    let wrong = wrong_by_middles(&seen(&plate, EYE));
    assert!(
        wrong.iter().any(
            |(shown, nearest)| *nearest == FILLET && [COUNTERBORE, FLOOR, BORE].contains(shown)
        ),
        "{wrong:?}"
    );
    mesh_body(&doc, "F2.b0", plate);
    command(
        &mut doc,
        json!([
            {"cmd": "add_drawing", "name": "Plate"},
            {"cmd": "add_drawing_view", "drawing": "Plate", "type": "base",
             "direction": {"toward_eye": EYE, "up": [0, 0, 1]},
             "at": [200, 150], "scale": "1:2", "style": {"shaded": true}},
        ]),
    );
    let base = checked(&doc, 1);
    assert!(base["triangles"].as_u64().unwrap() > 100, "{base}");
    assert!(base["polygons"].as_u64().unwrap() > 100, "{base}");
    assert!(base["samples"].as_u64().unwrap() > 10_000, "{base}");
    assert_eq!(base["hidden_shown"], 0, "{base}");
    assert_eq!(base["unpainted"], 0, "{base}");
    // The sheet paints those polygons.
    let shades = view_items(&doc, 1)
        .iter()
        .filter(|i| i.get("shade").is_some())
        .count() as u64;
    assert_eq!(shades, base["polygons"].as_u64().unwrap());

    // A detail round the hole beside the fillet is shaded as its parent. Its
    // circle is given on the sheet: from the view's `place`, where the
    // design's origin lies (`at` gave the place of the box's middle), at 1:2.
    // (185, 3, 8) is (188 / sqrt 2, -166 / sqrt 6) = (132.936, -67.769) in
    // the view, so (66.468, -33.885) from there, and 12 mm on the sheet are
    // 24 mm of the plate.
    let eye = unit(EYE);
    let x = unit(cross([0.0, 0.0, 1.0], eye));
    let y = cross(eye, x);
    let near: V3 = [185.0, 3.0, 8.0];
    let views =
        query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"].clone();
    let place = points(&json!([views[0]["place"]]))[0];
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [place[0] + 0.5 * dot(near, x), place[1] + 0.5 * dot(near, y)],
               "radius": 12, "at": [330, 80]}),
    );
    let detail = checked(&doc, 2);
    assert!(detail["samples"].as_u64().unwrap() > 0, "{detail}");
    assert_eq!(detail["hidden_shown"], 0, "{detail}");
    assert!(
        view_items(&doc, 2).iter().any(|i| i.get("shade").is_some()),
        "the detail draws no shaded face"
    );
}

#[test]
fn a_block_under_a_slab_is_hidden_in_a_view_of_both() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 200, "height": 200},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 2}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [150, 30], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "create_appearance", "id": "red", "name": "Red", "base_color": [0.9, 0.1, 0.1]},
            {"cmd": "create_appearance", "id": "blue", "name": "Blue", "base_color": [0.1, 0.2, 0.9]},
            {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "red"},
            {"cmd": "set_body_appearance", "uid": "F4.b0", "appearance": "blue"},
        ]),
    );
    // A slab 2 mm thick and a block under it, which the slab hides from
    // the eye, the block's middles nearer than the slab's top triangles'.
    let slab = box_mesh([0.0, 0.0, 0.0], [200.0, 200.0, 2.0]);
    let block = box_mesh([150.0, 30.0, -12.0], [170.0, 50.0, -2.0]);
    let mut both: Vec<Seen> = seen(&slab, EYE);
    both.extend(seen(&block, EYE).into_iter().map(|s| Seen {
        face: 6 + s.face,
        ..s
    }));
    assert!(
        wrong_by_middles(&both)
            .iter()
            .any(|(shown, nearest)| *shown >= 6 && *nearest < 6),
        "the block would show over the slab"
    );
    mesh_body(&doc, "F2.b0", slab);
    mesh_body(&doc, "F4.b0", block);
    command(
        &mut doc,
        json!([
            {"cmd": "add_drawing", "name": "Stack"},
            {"cmd": "add_drawing_view", "drawing": "Stack", "type": "base",
             "direction": {"toward_eye": EYE, "up": [0, 0, 1]},
             "at": [200, 150], "scale": "1:2", "style": {"shaded": true}},
        ]),
    );
    let check = checked(&doc, 1);
    assert_eq!(check["hidden_shown"], 0, "{check}");
    assert_eq!(check["unpainted"], 0, "{check}");

    // On the sheet: each of the block's polygons painted over by the
    // slab's at its middle.
    let leans = |c: &Value, k: usize| {
        let c: Vec<f64> = c
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        (0..3).filter(|j| *j != k).all(|j| c[k] > c[j] + 0.3)
    };
    let shades: Vec<(Vec<[f64; 2]>, bool)> = view_items(&doc, 1)
        .iter()
        .filter(|i| i.get("shade").is_some())
        .map(|i| (points(&i["shade"]), leans(&i["colors"][0], 2)))
        .collect();
    let blue = shades.iter().filter(|(_, blue)| *blue).count();
    assert!(blue > 0, "the block is not painted at all");
    assert!(shades.iter().any(|(_, blue)| !blue));
    let inside = |poly: &[[f64; 2]], p: [f64; 2]| {
        let n = poly.len();
        let sides: Vec<f64> = (0..n)
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
            })
            .collect();
        sides.iter().all(|s| *s > 1e-9) || sides.iter().all(|s| *s < -1e-9)
    };
    for (k, (poly, blue)) in shades.iter().enumerate() {
        if !blue {
            continue;
        }
        let n = poly.len() as f64;
        let middle = [
            poly.iter().map(|p| p[0]).sum::<f64>() / n,
            poly.iter().map(|p| p[1]).sum::<f64>() / n,
        ];
        let last = shades
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (other, _))| inside(other, middle))
            .map(|(j, _)| j);
        let painted_over = last.is_some_and(|j| j > k && !shades[j].1);
        assert!(painted_over, "the block's polygon {k} shows at {middle:?}");
    }
}
