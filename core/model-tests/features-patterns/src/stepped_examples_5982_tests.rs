// SPDX-License-Identifier: MIT
//! Copies placed by their parameter steps alone, the further examples of
//! mitcad#5982 (follow-up of mitcad#5891, GitHub mitcad/Mitcad#1837), with
//! the mock kernel. Each seed is held by its sketch on fixed references,
//! and each copy is compared with the design solved alone at the copy's
//! stepped value and with where its references put its ends; then the
//! references change and both ends are checked again.
//!
//! 1. Parallel slots whose rounded ends each follow an undulating curve of
//!    their own: the upper end's centre on one cubic, the lower end's on
//!    another; both curves cut the slot, all three pieces picked, and
//!    copy by copy the curves leave the slot through its sides or through
//!    its rounded ends (Rectangular Pattern, Spacing 0).
//! 2. Slots fanned round a rounded square between an inner and an outer
//!    rounded square, each end a gap away from its contour's side, the
//!    sketch's angle turning each slot about the centre (Circular Pattern,
//!    Total Angle 0, an angle Parameter Step).
//! 3. Parallel diagonal slots on a square plate that shorten toward
//!    opposite corners: one slot each side of the diagonal, its round ends
//!    a clearance from the two edges it runs between, both slots' offsets
//!    from the centre stepped (Rectangular Pattern, Spacing 0).
//!
//! As in `stepped_placement_5891_tests.rs`, the slots are new bodies, so
//! that each copy's extent shows in its bodies' boxes (the mock kernel's
//! prism of each picked region's box, each region a body of its own).

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::BoundingBox;
use mitcad_model::test_support::extrude;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::{Document, FeatureStatus};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&mitcad_model::test_support::def(value), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    doc.set_parameter_expression(name, expression, None)
        .unwrap_or_else(|e| panic!("{name} = {expression}: {e}"));
}

/// A sketch definition built entity by entity, its ids numbered in one run
/// (points, curves, constraints and dimensions alike).
struct SketchDef {
    next: u32,
    entities: Vec<Value>,
    constraints: Vec<Value>,
    dimensions: Vec<Value>,
}

impl SketchDef {
    fn new() -> Self {
        Self {
            next: 1,
            entities: Vec::new(),
            constraints: Vec::new(),
            dimensions: Vec::new(),
        }
    }

    fn id(&mut self, prefix: char) -> String {
        let id = format!("{prefix}{}", self.next);
        self.next += 1;
        id
    }

    fn entity(&mut self, prefix: char, mut value: Value) -> String {
        let id = self.id(prefix);
        value["id"] = json!(id);
        self.entities.push(value);
        id
    }

    fn point(&mut self, at: [f64; 2]) -> String {
        self.entity('p', json!({"type": "point", "at": at}))
    }

    fn fixed(&mut self, at: [f64; 2]) -> String {
        self.entity('p', json!({"type": "point", "at": at, "fixed": true}))
    }

    fn line(&mut self, start: &str, end: &str) -> String {
        self.entity('c', json!({"type": "line", "start": start, "end": end}))
    }

    fn construction_line(&mut self, start: &str, end: &str) -> String {
        self.entity(
            'c',
            json!({"type": "line", "start": start, "end": end, "construction": true}),
        )
    }

    /// Counter-clockwise from `start` to `end`.
    fn arc(&mut self, center: &str, start: &str, end: &str) -> String {
        self.entity(
            'c',
            json!({"type": "arc", "center": center, "start": start, "end": end}),
        )
    }

    /// A clamped cubic by four control points (a Bézier curve).
    fn cubic(&mut self, control: &[String; 4]) -> String {
        self.entity(
            'c',
            json!({"type": "spline", "degree": 3, "control": control}),
        )
    }

    fn constrain(&mut self, mut value: Value) {
        value["id"] = json!(self.id('k'));
        self.constraints.push(value);
    }

    fn dimension(&mut self, mut value: Value) {
        value["id"] = json!(self.id('k'));
        self.dimensions.push(value);
    }

    fn into_def(self) -> Value {
        json!({"type": "sketch", "plane": "xy",
               "entities": self.entities,
               "constraints": self.constraints,
               "dimensions": self.dimensions})
    }
}

/// The ids of a slot: the centres of its ends `a` and `b`.
struct Slot {
    a: String,
    b: String,
}

/// Adds a slot from end centre `a` to end centre `b`, `radius` its ends'
/// radius: its left side (seen from `a` toward `b`), the end about `b`, its
/// right side and the end about `a`, the sides tangent to both ends and
/// `width` apart; the sides vertical where `upright`, else parallel.
fn slot(
    sk: &mut SketchDef,
    a: [f64; 2],
    b: [f64; 2],
    radius: f64,
    width: &str,
    upright: bool,
) -> Slot {
    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
    let u = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
    let n = [-u[1] * radius, u[0] * radius];
    let centre_a = sk.point(a);
    let centre_b = sk.point(b);
    let a_left = sk.point([a[0] + n[0], a[1] + n[1]]);
    let b_left = sk.point([b[0] + n[0], b[1] + n[1]]);
    let b_right = sk.point([b[0] - n[0], b[1] - n[1]]);
    let a_right = sk.point([a[0] - n[0], a[1] - n[1]]);
    let left = sk.line(&a_left, &b_left);
    let end_b = sk.arc(&centre_b, &b_right, &b_left);
    let right = sk.line(&b_right, &a_right);
    let end_a = sk.arc(&centre_a, &a_left, &a_right);
    if upright {
        sk.constrain(json!({"type": "vertical", "line": left}));
        sk.constrain(json!({"type": "vertical", "line": right}));
    } else {
        sk.constrain(json!({"type": "parallel", "a": left, "b": right}));
    }
    for (side, end) in [
        (&left, &end_b),
        (&right, &end_b),
        (&left, &end_a),
        (&right, &end_a),
    ] {
        sk.constrain(json!({"type": "tangent", "a": side, "b": end}));
    }
    sk.dimension(json!({"type": "line_distance", "a": left, "b": right, "value": width}));
    Slot {
        a: centre_a,
        b: centre_b,
    }
}

/// The sketch's regions whose boxes `keep` takes.
fn regions_where(
    doc: &Document<MockKernel>,
    sketch: FeatureUid,
    keep: impl Fn([f64; 2], [f64; 2]) -> bool,
) -> Vec<RegionKey> {
    doc.sketch_output(sketch)
        .expect("the sketch")
        .regions
        .iter()
        .filter(|r| {
            let (min, max) = r.bounds();
            keep(min, max)
        })
        .map(|r| r.key.clone())
        .collect()
}

/// The slots' extrusion (F2), a new body of each picked region.
fn slots_extrusion(
    doc: &mut Document<MockKernel>,
    sketch: FeatureUid,
    picked: &[RegionKey],
) -> FeatureUid {
    let picked: Vec<&RegionKey> = picked.iter().collect();
    let made = doc
        .add_feature(&extrude(sketch, &picked, 5.0, "new_body", &[]), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid;
    assert_eq!(status(doc, made), FeatureStatus::Ok);
    made
}

/// The boxes of the bodies of `feature` ("F2", "F3").
fn boxes(doc: &Document<MockKernel>, feature: &str) -> Vec<BoundingBox> {
    let prefix = format!("{feature}.");
    doc.bodies()
        .iter()
        .map(|b| b.uid.to_string())
        .filter(|name| name.starts_with(&prefix))
        .map(|name| {
            doc.body_shape(name.parse().unwrap())
                .unwrap_or_else(|| panic!("no body {name}"))
                .bounds
                .expect("bounds")
        })
        .collect()
}

/// The box of the bodies of `feature` whose middles lie within `reach`
/// of `centre` along x and along y, together; None where none lies there.
fn near(
    doc: &Document<MockKernel>,
    feature: &str,
    centre: [f64; 2],
    reach: [f64; 2],
) -> Option<BoundingBox> {
    boxes(doc, feature)
        .into_iter()
        .filter(|b| (0..2).all(|i| ((b.min[i] + b.max[i]) / 2.0 - centre[i]).abs() <= reach[i]))
        .reduce(|a, b| a.union(&b))
}

/// Checks `found` against the box (x from, x to, y from, y to) its
/// references give it, within the mock kernel's sampling of its round
/// ends.
fn assert_box(found: &BoundingBox, expected: [f64; 4], what: &str) {
    let got = [found.min[0], found.max[0], found.min[1], found.max[1]];
    assert!(
        got.iter().zip(&expected).all(|(g, e)| (g - e).abs() < 0.05),
        "{what}: x {}..{}, y {}..{}, expected x {}..{}, y {}..{}",
        got[0],
        got[1],
        got[2],
        got[3],
        expected[0],
        expected[1],
        expected[2],
        expected[3]
    );
}

/// Checks that a copy's box is the box of the design solved alone at the
/// copy's values.
fn assert_same(copied: &BoundingBox, own: &BoundingBox, what: &str) {
    assert!(
        (0..3).all(|i| (own.min[i] - copied.min[i]).abs() < 1e-6
            && (own.max[i] - copied.max[i]).abs() < 1e-6),
        "{what}: the copy {copied:?}, solved alone {own:?}"
    );
}

/// The box of a slot of `radius` between the end centres `a` and `b`.
fn slot_box(a: [f64; 2], b: [f64; 2], radius: f64) -> [f64; 4] {
    [
        a[0].min(b[0]) - radius,
        a[0].max(b[0]) + radius,
        a[1].min(b[1]) - radius,
        a[1].max(b[1]) + radius,
    ]
}

// ---------------------------------------------------------------------
// 1. Undulating ends.

/// The curves run from x = 0 to x = 120, their control points 40 mm apart
/// along x, so that x runs evenly along each.
const WAVE_LENGTH: f64 = 120.0;
/// The upper curve's ends lie at y = 80, the lower curve's at y = 20.
const UPPER_LEVEL: f64 = 80.0;
const LOWER_LEVEL: f64 = 20.0;
/// The slot's first centreline and the step: the copies at 18, 32, … 102
/// mm. Neither curve meets a slot where its side meets its round end (the
/// nearest 0.2 mm from it, for both pairs of waves below), and copy by copy
/// each curve leaves the slot through its sides or through its round end.
const FIRST_X: f64 = 18.0;
const PITCH: f64 = 14.0;
const SLOT_R: f64 = 4.0;

/// The undulating curve whose second control point lies `wave` above its
/// ends and its third `wave` below them, at `x`.
fn on_wave(x: f64, level: f64, wave: f64) -> f64 {
    let t = x / WAVE_LENGTH;
    let s = 1.0 - t;
    let ys = [level, level + wave, level - wave, level];
    s * s * s * ys[0] + 3.0 * s * s * t * ys[1] + 3.0 * s * t * t * ys[2] + t * t * t * ys[3]
}

/// The upper end's centre at `x` with UpWave `up`, the lower end's with
/// LowWave `low` (the lower curve dips where the upper one rises).
fn upper_at(x: f64, up: f64) -> f64 {
    on_wave(x, UPPER_LEVEL, up)
}

fn lower_at(x: f64, low: f64) -> f64 {
    on_wave(x, LOWER_LEVEL, -low)
}

/// An undulating curve: its ends fixed at `level`, its inner control
/// points 40 and 80 mm right of the origin, the vertical distance of each
/// from the first `name` (the second above it by `wave`, the third below,
/// or the other way round for a negative `wave`).
fn wave_curve(sk: &mut SketchDef, origin: &str, level: f64, wave: f64, name: &str) -> String {
    let first = sk.fixed([0.0, level]);
    let second = sk.point([40.0, level + wave]);
    let third = sk.point([80.0, level - wave]);
    let last = sk.fixed([WAVE_LENGTH, level]);
    let curve = sk.cubic(&[first.clone(), second.clone(), third.clone(), last]);
    for (point, x) in [(&second, "40 mm"), (&third, "80 mm")] {
        sk.dimension(json!({"type": "horizontal_distance", "a": origin, "b": point, "value": x}));
        sk.dimension(json!({"type": "vertical_distance", "a": first, "b": point, "value": name}));
    }
    curve
}

/// The design: SlotX = 18, SlotW = 8, UpWave = 36 and LowWave = 30 (mm);
/// Sketch1 (F1) with the origin fixed, the two undulating curves, and the
/// slot, its sides vertical and 8 mm apart, its upper end's centre on the
/// upper curve SlotX right of the origin, its lower end's centre on the
/// lower curve.
fn wave_design() -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    for (name, value) in [
        ("SlotX", FIRST_X),
        ("SlotW", 8.0),
        ("UpWave", 36.0),
        ("LowWave", 30.0),
    ] {
        doc.add_parameter(name, value, "").unwrap();
    }
    let mut sk = SketchDef::new();
    let origin = sk.fixed([0.0, 0.0]);
    let upper = wave_curve(&mut sk, &origin, UPPER_LEVEL, 36.0, "UpWave");
    let lower = wave_curve(&mut sk, &origin, LOWER_LEVEL, -30.0, "LowWave");
    let x = FIRST_X;
    let s = slot(
        &mut sk,
        [x, lower_at(x, 30.0)],
        [x, upper_at(x, 36.0)],
        SLOT_R,
        "SlotW",
        true,
    );
    sk.constrain(json!({"type": "coincident", "point": s.b, "entity": upper}));
    sk.constrain(json!({"type": "coincident", "point": s.a, "entity": lower}));
    sk.dimension(json!({"type": "horizontal_distance", "a": origin, "b": s.b, "value": "SlotX"}));
    let sketch = add(&mut doc, sk.into_def());
    assert_eq!(status(&doc, sketch), FeatureStatus::Ok);
    (doc, sketch)
}

/// The slot's pieces (all the sketch's regions: the curves cut the slot
/// in three) extruded.
fn wave_slot(doc: &mut Document<MockKernel>, sketch: FeatureUid) -> FeatureUid {
    let picked = regions_where(doc, sketch, |_, _| true);
    assert_eq!(picked.len(), 3, "{picked:?}");
    slots_extrusion(doc, sketch, &picked)
}

/// The pieces of `feature`'s slot about `x`, together (the slots lie 14 mm
/// apart, a piece's middle within 5 mm of its centreline).
fn wave_slot_at(doc: &Document<MockKernel>, feature: &str, x: f64) -> Option<BoundingBox> {
    near(doc, feature, [x, 0.0], [5.0, f64::INFINITY])
}

/// The whole slot about `x`: 8 mm wide, its top 4 mm above the upper curve
/// there, its bottom 4 mm below the lower curve.
fn wave_slot_box(x: f64, up: f64, low: f64) -> [f64; 4] {
    slot_box([x, lower_at(x, low)], [x, upper_at(x, up)], SLOT_R)
}

#[test]
fn slots_keep_each_round_end_on_its_own_undulating_curve() {
    let (mut doc, sketch) = wave_design();
    let seed = wave_slot(&mut doc, sketch);
    let row = json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [seed]},
           "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 7,
                          "distance": 0.0,
                          "param_steps": [{"parameter": "SlotX", "step": PITCH}]},
           "distance_type": "spacing"});
    let pattern = add(&mut doc, row);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let at = |k: usize| FIRST_X + PITCH * k as f64;
    let copy = |doc: &Document<MockKernel>, k: usize| -> BoundingBox {
        let feature = if k == 0 { "F2" } else { "F3" };
        wave_slot_at(doc, feature, at(k)).unwrap_or_else(|| panic!("no copy {k} at x = {}", at(k)))
    };
    // Every copy whole, its upper end on the upper curve and its lower end
    // on the lower one: the seed too.
    for k in 0..7 {
        let what = format!("copy {k}");
        assert_box(&copy(&doc, k), wave_slot_box(at(k), 36.0, 30.0), &what);
    }
    // No copy on the seed, none past the last.
    assert!(
        wave_slot_at(&doc, "F3", at(0)).is_none(),
        "a copy on the seed"
    );
    assert!(
        wave_slot_at(&doc, "F3", at(7)).is_none(),
        "a copy past the last"
    );

    // Each copy as the slot solved alone with SlotX at its value.
    for k in 1..7 {
        let x = at(k);
        let (mut alone, sketch) = wave_design();
        wave_slot(&mut alone, sketch);
        set(&mut alone, "SlotX", &format!("{x} mm"));
        let own = wave_slot_at(&alone, "F2", x).unwrap_or_else(|| panic!("no slot at {x} mm"));
        assert_same(&copy(&doc, k), &own, &format!("copy {k}"));
    }

    // The curves changed, the upper one deeper, the lower one flatter:
    // both ends of every copy follow them.
    set(&mut doc, "UpWave", "48 mm");
    set(&mut doc, "LowWave", "18 mm");
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    for k in 0..7 {
        let what = format!("copy {k} on the changed curves");
        assert_box(&copy(&doc, k), wave_slot_box(at(k), 48.0, 18.0), &what);
    }
    assert!(
        wave_slot_at(&doc, "F3", at(0)).is_none(),
        "a copy on the seed"
    );
}

// ---------------------------------------------------------------------
// 2. Fanned slots.

const FAN_R: f64 = 2.0;
/// The seed's angle from the downward vertical (66°: 24° below the x
/// axis) and the step; the copies at −16°, −8°, … 24° about the x axis.
const FAN_FIRST: f64 = 66.0;
const FAN_STEP: f64 = 8.0;

/// A rounded square about the origin, `half` (the parameter `name`) from
/// the origin to each side, its corners rounded `corner`; its right side.
fn rounded_square(sk: &mut SketchDef, origin: &str, half: f64, name: &str, corner: f64) -> String {
    let h = half;
    let a = half - corner;
    let right_0 = sk.point([h, -a]);
    let right_1 = sk.point([h, a]);
    let top_0 = sk.point([a, h]);
    let top_1 = sk.point([-a, h]);
    let left_0 = sk.point([-h, a]);
    let left_1 = sk.point([-h, -a]);
    let bottom_0 = sk.point([-a, -h]);
    let bottom_1 = sk.point([a, -h]);
    let centres: Vec<String> = [[a, a], [-a, a], [-a, -a], [a, -a]]
        .into_iter()
        .map(|c| sk.point(c))
        .collect();
    let right = sk.line(&right_0, &right_1);
    let top = sk.line(&top_0, &top_1);
    let left = sk.line(&left_0, &left_1);
    let bottom = sk.line(&bottom_0, &bottom_1);
    let corners = [
        sk.arc(&centres[0], &right_1, &top_0),
        sk.arc(&centres[1], &top_1, &left_0),
        sk.arc(&centres[2], &left_1, &bottom_0),
        sk.arc(&centres[3], &bottom_1, &right_0),
    ];
    sk.constrain(json!({"type": "vertical", "line": right}));
    sk.constrain(json!({"type": "vertical", "line": left}));
    sk.constrain(json!({"type": "horizontal", "line": top}));
    sk.constrain(json!({"type": "horizontal", "line": bottom}));
    let sides = [&right, &top, &left, &bottom];
    for (i, arc) in corners.iter().enumerate() {
        sk.constrain(json!({"type": "tangent", "a": sides[i], "b": arc}));
        sk.constrain(json!({"type": "tangent", "a": sides[(i + 1) % 4], "b": arc}));
    }
    for arc in &corners[1..] {
        sk.constrain(json!({"type": "equal", "a": corners[0], "b": arc}));
    }
    sk.dimension(json!({"type": "radius", "curve": corners[0], "value": format!("{corner} mm")}));
    for side in sides {
        sk.dimension(
            json!({"type": "point_line_distance", "point": origin, "line": side,
                            "value": name}),
        );
    }
    right
}

/// The design: SlotAngle = 66°, SlotW = 4, Gap = 6, InnerHalf = 30 and
/// OuterHalf = 70 (mm); Sketch1 (F1) with the origin fixed, a fixed
/// construction line from it straight down, the inner rounded square
/// (corners 8 mm) and the outer one (corners 14 mm) about the origin, and
/// a slot on a construction line from the origin to its outer end's
/// centre, SlotAngle from the downward line, its inner end's centre on it
/// Gap right of the inner square's right side and its outer end's centre
/// Gap left of the outer square's.
fn fan_design() -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter_expression("SlotAngle", &format!("{FAN_FIRST} deg"), None, "")
        .unwrap();
    for (name, value) in [
        ("SlotW", 4.0),
        ("Gap", 6.0),
        ("InnerHalf", 30.0),
        ("OuterHalf", 70.0),
    ] {
        doc.add_parameter(name, value, "").unwrap();
    }
    let mut sk = SketchDef::new();
    let origin = sk.fixed([0.0, 0.0]);
    let below = sk.fixed([0.0, -10.0]);
    let down = sk.construction_line(&origin, &below);
    let inner = rounded_square(&mut sk, &origin, 30.0, "InnerHalf", 8.0);
    let outer = rounded_square(&mut sk, &origin, 70.0, "OuterHalf", 14.0);
    let [a, b] = fan_centres(FAN_FIRST - 90.0, 30.0, 70.0);
    let s = slot(&mut sk, a, b, FAN_R, "SlotW", false);
    let axis = sk.construction_line(&origin, &s.b);
    sk.constrain(json!({"type": "coincident", "point": s.a, "entity": axis}));
    sk.dimension(
        json!({"type": "angle", "a": down, "b": axis, "value": "SlotAngle",
                        "reverse_a": false, "reverse_b": false}),
    );
    sk.dimension(
        json!({"type": "point_line_distance", "point": s.a, "line": inner,
                        "value": "Gap"}),
    );
    sk.dimension(
        json!({"type": "point_line_distance", "point": s.b, "line": outer,
                        "value": "Gap"}),
    );
    let sketch = add(&mut doc, sk.into_def());
    assert_eq!(status(&doc, sketch), FeatureStatus::Ok);
    (doc, sketch)
}

/// The end centres of the slot turned `degrees` about the x axis, between
/// the rounded squares `inner` and `outer` from the origin to each side
/// (Gap = 6 mm off each).
fn fan_centres(degrees: f64, inner: f64, outer: f64) -> [[f64; 2]; 2] {
    let tan = degrees.to_radians().tan();
    let (near, far) = (inner + 6.0, outer - 6.0);
    [[near, near * tan], [far, far * tan]]
}

/// The slot's region (between the rounded squares) extruded.
fn fan_slot(doc: &mut Document<MockKernel>, sketch: FeatureUid) -> FeatureUid {
    let picked = regions_where(doc, sketch, |min, max| min[0] > 31.0 && max[0] < 69.0);
    assert_eq!(picked.len(), 1, "{picked:?}");
    slots_extrusion(doc, sketch, &picked)
}

/// The slot of `feature` turned `degrees` between the squares, by the
/// middle of its centres.
fn fan_slot_at(
    doc: &Document<MockKernel>,
    feature: &str,
    degrees: f64,
    inner: f64,
    outer: f64,
) -> Option<BoundingBox> {
    let [a, b] = fan_centres(degrees, inner, outer);
    near(
        doc,
        feature,
        [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        [3.0, 3.0],
    )
}

#[test]
fn fanned_slots_turn_by_their_stepped_angle_between_the_rounded_squares() {
    let (mut doc, sketch) = fan_design();
    let seed = fan_slot(&mut doc, sketch);
    let fan = json!({"type": "circular_pattern",
           "objects": {"type": "features", "features": [seed]},
           "axis": {"type": "origin", "axis": "z"}, "quantity": 7, "angle": 0.0,
           "param_steps": [{"parameter": "SlotAngle", "step": FAN_STEP.to_radians()}]});
    let pattern = add(&mut doc, fan);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let turned = |k: usize| FAN_FIRST - 90.0 + FAN_STEP * k as f64;
    let copy = |doc: &Document<MockKernel>, k: usize, inner: f64, outer: f64| -> BoundingBox {
        let feature = if k == 0 { "F2" } else { "F3" };
        fan_slot_at(doc, feature, turned(k), inner, outer)
            .unwrap_or_else(|| panic!("no copy {k} at {}°", turned(k)))
    };
    // Each copy along its own angle, its inner end Gap off the inner
    // square, its outer end Gap off the outer one, as wide as the seed and
    // turned no further; one body each, none on the seed.
    let check = |doc: &Document<MockKernel>, inner: f64, outer: f64, what: &str| {
        for k in 0..7 {
            let [a, b] = fan_centres(turned(k), inner, outer);
            assert_box(
                &copy(doc, k, inner, outer),
                slot_box(a, b, FAN_R),
                &format!("copy {k} {what}"),
            );
        }
        assert_eq!(boxes(doc, "F3").len(), 6, "{what}");
        assert!(
            fan_slot_at(doc, "F3", turned(0), inner, outer).is_none(),
            "a copy on the seed {what}"
        );
    };
    check(&doc, 30.0, 70.0, "between the squares");

    // Each copy as the slot solved alone at its angle.
    for k in 1..7 {
        let degrees = FAN_FIRST + FAN_STEP * k as f64;
        let (mut alone, sketch) = fan_design();
        fan_slot(&mut alone, sketch);
        set(&mut alone, "SlotAngle", &format!("{degrees} deg"));
        let own = fan_slot_at(&alone, "F2", turned(k), 30.0, 70.0)
            .unwrap_or_else(|| panic!("no slot at {degrees}°"));
        assert_same(&copy(&doc, k, 30.0, 70.0), &own, &format!("copy {k}"));
    }

    // The squares changed, the inner one larger and the outer one smaller:
    // both ends of every copy follow them.
    set(&mut doc, "InnerHalf", "34 mm");
    set(&mut doc, "OuterHalf", "66 mm");
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    check(&doc, 34.0, 66.0, "between the changed squares");
}

// ---------------------------------------------------------------------
// 3. Diagonal slots that shorten toward opposite corners.

const DIAGONAL_R: f64 = 3.0;
/// Clearance + SlotW / 2: from each end's centre to its edge.
const TO_EDGE: f64 = 5.0 + DIAGONAL_R;
/// The seeds' distance from the centre and the step: the copies at 18, 28,
/// 38 and 48 mm from it, each side of the diagonal.
const OFF_FIRST: f64 = 8.0;
const OFF_STEP: f64 = 10.0;

/// The end centres (upper left, lower right) of the slot running down
/// across the plate `off` from its centre, below the diagonal from its
/// upper left corner to its lower right one where `lower`, else above it:
/// the ends `TO_EDGE` off the left and bottom edges (below) or the top and
/// right edges (above), `half` from the centre to each edge.
fn diagonal_centres(off: f64, lower: bool, half: f64) -> [[f64; 2]; 2] {
    // The centreline x + y = s.
    let s = off * std::f64::consts::SQRT_2;
    let edge = half - TO_EDGE;
    if lower {
        [[-edge, edge - s], [edge - s, -edge]]
    } else {
        [[s - edge, edge], [edge, s - edge]]
    }
}

/// The design: Half = 50, SlotW = 6, Clear = 5 and OffA = OffB = 8 (mm);
/// Sketch1 (F1) with the origin fixed, a fixed construction line from it
/// down to the right at 45°, the plate's square Half from the origin to
/// each edge, and two slots parallel to the construction line, each on a
/// construction line between its end centres: slot A OffA below the
/// centre, its ends Clear + SlotW / 2 from the left and bottom edges, slot
/// B OffB above it, its ends as far from the top and right edges.
fn diagonal_design() -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    for (name, value) in [
        ("Half", 50.0),
        ("SlotW", 6.0),
        ("Clear", 5.0),
        ("OffA", OFF_FIRST),
        ("OffB", OFF_FIRST),
    ] {
        doc.add_parameter(name, value, "").unwrap();
    }
    let mut sk = SketchDef::new();
    let origin = sk.fixed([0.0, 0.0]);
    let along = sk.fixed([10.0, -10.0]);
    let diagonal = sk.construction_line(&origin, &along);
    let corners: Vec<String> = [[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0], [-50.0, 50.0]]
        .into_iter()
        .map(|c| sk.point(c))
        .collect();
    let bottom = sk.line(&corners[0], &corners[1]);
    let right = sk.line(&corners[1], &corners[2]);
    let top = sk.line(&corners[2], &corners[3]);
    let left = sk.line(&corners[3], &corners[0]);
    sk.constrain(json!({"type": "horizontal", "line": bottom}));
    sk.constrain(json!({"type": "horizontal", "line": top}));
    sk.constrain(json!({"type": "vertical", "line": left}));
    sk.constrain(json!({"type": "vertical", "line": right}));
    for edge in [&bottom, &right, &top, &left] {
        sk.dimension(
            json!({"type": "point_line_distance", "point": origin, "line": edge,
                            "value": "Half"}),
        );
    }
    for (lower, off, edges) in [
        (true, "OffA", [&left, &bottom]),
        (false, "OffB", [&top, &right]),
    ] {
        let [a, b] = diagonal_centres(OFF_FIRST, lower, 50.0);
        let s = slot(&mut sk, a, b, DIAGONAL_R, "SlotW", false);
        let centreline = sk.construction_line(&s.a, &s.b);
        sk.constrain(json!({"type": "parallel", "a": centreline, "b": diagonal}));
        sk.dimension(
            json!({"type": "point_line_distance", "point": origin, "line": centreline,
                            "value": off}),
        );
        for (centre, edge) in [(&s.a, edges[0]), (&s.b, edges[1])] {
            sk.dimension(
                json!({"type": "point_line_distance", "point": centre, "line": edge,
                                "value": "Clear + SlotW / 2"}),
            );
        }
    }
    let sketch = add(&mut doc, sk.into_def());
    assert_eq!(status(&doc, sketch), FeatureStatus::Ok);
    (doc, sketch)
}

/// The two slots' regions (not the plate's) extruded.
fn diagonal_slots(doc: &mut Document<MockKernel>, sketch: FeatureUid) -> FeatureUid {
    let picked = regions_where(doc, sketch, |min, max| max[0] - min[0] < 90.0);
    assert_eq!(picked.len(), 2, "{picked:?}");
    slots_extrusion(doc, sketch, &picked)
}

/// The slot of `feature` `off` from the centre on the side `lower`, by the
/// middle of its centres (on the other diagonal, x = y = s / 2).
fn diagonal_slot_at(
    doc: &Document<MockKernel>,
    feature: &str,
    off: f64,
    lower: bool,
) -> Option<BoundingBox> {
    let s = off * std::f64::consts::SQRT_2 / 2.0;
    let middle = if lower { -s } else { s };
    near(doc, feature, [middle, middle], [3.0, 3.0])
}

#[test]
fn diagonal_slots_shorten_toward_opposite_corners_keeping_their_clearance() {
    let (mut doc, sketch) = diagonal_design();
    let seed = diagonal_slots(&mut doc, sketch);
    let row = json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [seed]},
           "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 5,
                          "distance": 0.0,
                          "param_steps": [{"parameter": "OffA", "step": OFF_STEP},
                                          {"parameter": "OffB", "step": OFF_STEP}]},
           "distance_type": "spacing"});
    let pattern = add(&mut doc, row);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let off = |k: usize| OFF_FIRST + OFF_STEP * k as f64;
    let copy = |doc: &Document<MockKernel>, k: usize, lower: bool| -> BoundingBox {
        let feature = if k == 0 { "F2" } else { "F3" };
        diagonal_slot_at(doc, feature, off(k), lower).unwrap_or_else(|| {
            panic!(
                "no copy {k} {} the diagonal",
                if lower { "below" } else { "above" }
            )
        })
    };
    // Each copy's two slots whole, shorter the nearer their corners, their
    // round ends Clear off the edges they run between; two bodies a copy,
    // none on the seeds.
    let check = |doc: &Document<MockKernel>, half: f64, what: &str| {
        for k in 0..5 {
            for lower in [true, false] {
                let [a, b] = diagonal_centres(off(k), lower, half);
                let side = if lower { "below" } else { "above" };
                assert_box(
                    &copy(doc, k, lower),
                    slot_box(a, b, DIAGONAL_R),
                    &format!("copy {k} {side} the diagonal {what}"),
                );
            }
        }
        assert_eq!(boxes(doc, "F3").len(), 8, "{what}");
        for lower in [true, false] {
            assert!(
                diagonal_slot_at(doc, "F3", off(0), lower).is_none(),
                "a copy on a seed {what}"
            );
        }
    };
    check(&doc, 50.0, "on the plate");

    // Each copy as the slots solved alone with OffA and OffB at its value.
    for k in 1..5 {
        let (mut alone, sketch) = diagonal_design();
        diagonal_slots(&mut alone, sketch);
        set(&mut alone, "OffA", &format!("{} mm", off(k)));
        set(&mut alone, "OffB", &format!("{} mm", off(k)));
        for lower in [true, false] {
            let own = diagonal_slot_at(&alone, "F2", off(k), lower)
                .unwrap_or_else(|| panic!("no slot {} mm from the centre", off(k)));
            assert_same(&copy(&doc, k, lower), &own, &format!("copy {k}"));
        }
    }

    // The plate larger: the ends of every copy keep their clearance from
    // the moved edges.
    set(&mut doc, "Half", "56 mm");
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    check(&doc, 56.0, "on the larger plate");
}
