// SPDX-License-Identifier: MIT
//! A skeleton's 3D sketches and Curve Through Points curves linked with it
//! (mitcad#5436, cloud report #1981), with the mock kernel: a 3D skeleton
//! of parametric points (Points from Coordinates whose X and Z come from
//! the user parameters `span` and `rise`) joined by a 3D sketch's lines
//! attached to them and by Curve Through Points curves (straight, straight
//! with a corner radius, a spline leaving the XY plane square to it),
//! linked whole into a part design and an assembly design.
//!
//! - The linked component holds the points, the 3D sketch and the curves by
//!   the skeleton's names: the 3D sketch with its point and curve ids where
//!   the skeleton solved them and no relations, the curves through fixed
//!   points, the same curves the skeleton makes.
//! - A 3D sketch line of the part from a linked point to a linked 3D sketch
//!   point with a Pipe along it, and a Projection Link of a linked curve,
//!   follow a parameter change of the skeleton through Update Link and save
//!   and reopen, with the link moved and turned; a joint on a linked point
//!   moves its part along; the linked curves still end on the linked points.
//! - A skeleton of only a 3D sketch links as a skeleton; one with a body
//!   that shows a 3D sketch brings it beside the body; one inserted as a
//!   copy keeps its relations.
//! - A 3D sketch point and line and a curve the skeleton lost stay while
//!   this design uses them, with a line in words; an unused curve goes.
//! - A Pipe along the linked spline itself (mitcad#5438), through the
//!   occurrence it was picked at (`datum_links`), runs along it moved and
//!   turned with the link, and follows a parameter change of the skeleton
//!   through Update Link, opening, a move of the link and save and reopen;
//!   without the link it is refused in words.
//! - A Loft along the linked spline as its centre line, as the Loft panel
//!   writes it (mitcad#5456), follows a parameter change of the skeleton
//!   through opening and Update Link; a Sweep whose auxiliary curve is a
//!   linked curve is written again unchanged, as the Sweep panel keeps its
//!   link; Save Component as Design of a part whose Pipes run along a
//!   linked spline, a linked 3D sketch's lines and another component's
//!   sketch line gives a design whose Pipes build along the same paths,
//!   frozen as fixed curves.
//! - A Surface Sweep and a Surface Loft (its rail) along the linked spline,
//!   as their panels write them (mitcad#5487), follow a parameter change of
//!   the skeleton through opening, Update Link, editing and save and
//!   reopen; an Offset Face of the side face of a Pipe whose path Save
//!   Component as Design froze into fixed curves (named `fixed1`, ...)
//!   still finds that face in the saved design.

use std::f64::consts::FRAC_PI_2;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::assembly::LinkReferences;
use mitcad_model::features::geom_ref::GeomRef;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{
    CutKind, CutReference, Datum, Document, FileFormat, InsertOptions, SaveComponentOptions,
};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"]
        .as_str()
        .unwrap_or_else(|| panic!("no uid: {answer}"))
        .parse()
        .unwrap()
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> FeatureUid {
    uid_of(&command(doc, json!({"cmd": "add_feature", "def": def})))
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-6)
}

fn assert_near(got: [f64; 3], want: [f64; 3], what: &str) {
    assert!(near(got, want), "{what}: {got:?}, wanted {want:?}");
}

/// The skeleton's points for `span` and `rise`: A at the origin, B at
/// (span, 0, rise), C at (span, 30, 0).
fn points(span: f64, rise: f64) -> [[f64; 3]; 3] {
    [[0.0; 3], [span, 0.0, rise], [span, 30.0, 0.0]]
}

/// The features of the skeleton.
struct Skeleton {
    a: FeatureUid,
    b: FeatureUid,
    c: FeatureUid,
    sketch: FeatureUid,
    /// The curves; none in a trimmed skeleton.
    straight: Option<FeatureUid>,
    rounded: Option<FeatureUid>,
    spline: Option<FeatureUid>,
}

/// The skeleton saved at `path`: the user parameters `span` (40) and
/// `rise` (10); the points A, B and C of Points from Coordinates, B's and
/// C's X `span`, B's Z `rise`; a 3D sketch whose lines c4 (p1 to p2) and
/// c5 (p2 to p3) run between its points p1, p2 and p3 attached to A, B and
/// C; Curve Through Points through A, B and C: straight, straight with a
/// corner of radius 5 at B, and a spline leaving the XY plane square to it.
/// Trimmed: the 3D sketch has no p3 and c5, and there are no curves.
fn skeleton(path: &Path, trimmed: bool) -> Skeleton {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "span", "value": "40 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "rise", "value": "10 mm"}),
    );
    let point = |x: Value, y: Value, z: Value| {
        json!({"type": "construction_point",
               "definition": {"type": "coordinates", "frame": "origin", "x": x, "y": y, "z": z}})
    };
    let a = add(&mut doc, point(json!(0), json!(0), json!(0)));
    let b = add(&mut doc, point(json!("span"), json!(0), json!("rise")));
    let c = add(&mut doc, point(json!("span"), json!(30), json!(0)));
    let mut sketch_points = vec![
        json!({"id": "p1", "at": [1, 1, 1]}),
        json!({"id": "p2", "at": [39, 1, 9]}),
    ];
    let mut curves = vec![json!({"id": "c4", "type": "line", "start": "p1", "end": "p2"})];
    let mut constraints = vec![
        json!({"id": "k6", "type": "attach", "point": "p1", "source": {"datum": a.to_string()}}),
        json!({"id": "k7", "type": "attach", "point": "p2", "source": {"datum": b.to_string()}}),
    ];
    if !trimmed {
        sketch_points.push(json!({"id": "p3", "at": [39, 29, 1]}));
        curves.push(json!({"id": "c5", "type": "line", "start": "p2", "end": "p3"}));
        constraints.push(
            json!({"id": "k8", "type": "attach", "point": "p3", "source": {"datum": c.to_string()}}),
        );
    }
    let sketch = add(
        &mut doc,
        json!({"type": "spatial_sketch", "support": "xy", "points": sketch_points,
               "curves": curves, "constraints": constraints}),
    );
    let through = |radius: Option<f64>| {
        let mut middle = json!({"at": b.to_string()});
        if let Some(radius) = radius {
            middle["radius"] = json!(radius);
        }
        json!({"type": "curve_through_points", "form": "straight",
               "points": [{"at": a.to_string()}, middle, {"at": c.to_string()}]})
    };
    let (straight, rounded, spline) = if trimmed {
        (None, None, None)
    } else {
        let straight = add(&mut doc, through(None));
        let rounded = add(&mut doc, through(Some(5.0)));
        let spline = add(
            &mut doc,
            json!({"type": "curve_through_points",
                   "points": [{"at": a.to_string()}, {"at": b.to_string()}, {"at": c.to_string()}],
                   "start": {"condition": "perpendicular", "support": "xy"}}),
        );
        (Some(straight), Some(rounded), Some(spline))
    };
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "skeleton {}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }
    doc.save_file(path, FileFormat::Project).unwrap();
    Skeleton {
        a,
        b,
        c,
        sketch,
        straight,
        rounded,
        spline,
    }
}

/// The skeleton at `path` opened, its `span` and `rise` changed, and saved.
fn retune(path: &Path, span: f64, rise: f64) {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "span", "value": span}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "rise", "value": rise}),
    );
    doc.save_file(path, FileFormat::Project).unwrap();
}

/// A project with `parts/` and `designs/`.
fn project(name: &str) -> (PathBuf, PathBuf) {
    let dir = mitcad_model::testing::unique_temp_path(name);
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    let parts = project.join("parts");
    std::fs::create_dir_all(&designs).unwrap();
    std::fs::create_dir_all(&parts).unwrap();
    (parts, designs)
}

/// The design at `path` linked whole into the active component at `at`.
fn link(
    doc: &mut Document<MockKernel>,
    path: &Path,
    designs: &Path,
    at: Transform,
) -> (ComponentUid, OccurrenceUid) {
    let options = InsertOptions {
        base: Some(designs.to_path_buf()),
        transform: at,
        ..InsertOptions::default()
    };
    doc.insert_component(path.to_str().unwrap(), &options)
        .unwrap()
}

fn references(doc: &Document<MockKernel>, component: ComponentUid) -> LinkReferences {
    doc.assembly()
        .component(component)
        .and_then(|c| c.link.as_ref())
        .and_then(|l| l.references.clone())
        .expect("linked for its sketches and construction geometry")
}

/// The linked component's feature standing for the skeleton's `source`.
fn linked(doc: &Document<MockKernel>, component: ComponentUid, source: FeatureUid) -> FeatureUid {
    references(doc, component)
        .items
        .iter()
        .find(|r| r.source == source)
        .map(|r| r.feature)
        .unwrap_or_else(|| panic!("{source} is not linked"))
}

fn kinds(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<&str> {
    doc.features()
        .filter(|f| f.component == component)
        .map(|f| f.def.type_name())
        .collect()
}

fn point_of(doc: &Document<MockKernel>, point: FeatureUid) -> [f64; 3] {
    match doc.datum(point) {
        Some(Datum::Point(p)) => p.point,
        other => panic!("not a point: {other:?}"),
    }
}

/// A solved point of a 3D sketch in its component's coordinates.
fn sketch_point(doc: &Document<MockKernel>, sketch: FeatureUid, id: u32) -> [f64; 3] {
    doc.spatial_sketch(sketch)
        .unwrap_or_else(|| panic!("{sketch} not evaluated: {:?}", doc.status(sketch)))
        .point(EntityUid(id))
        .unwrap_or_else(|| panic!("{sketch} has no p{id}"))
}

fn pieces(doc: &Document<MockKernel>, curve: FeatureUid) -> Vec<Curve3> {
    doc.feature_curve(curve)
        .unwrap_or_else(|| panic!("{curve} has no curve: {:?}", doc.status(curve)))
        .iter()
        .map(|p| p.curve.clone())
        .collect()
}

/// The ends of a straight curve's lines.
fn lines(doc: &Document<MockKernel>, curve: FeatureUid) -> Vec<([f64; 3], [f64; 3])> {
    pieces(doc, curve)
        .into_iter()
        .map(|piece| match piece {
            Curve3::Line { start, end } => (start, end),
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

/// Whether two curves are the same in every value, to rounding.
fn same_curve(a: &Curve3, b: &Curve3) -> bool {
    match (a, b) {
        (Curve3::Line { start: s1, end: e1 }, Curve3::Line { start: s2, end: e2 }) => {
            close(s1, s2) && close(e1, e2)
        }
        (
            Curve3::Conic {
                center: c1,
                normal: n1,
                x_axis: x1,
                major: r1,
                minor: m1,
                start: s1,
                end: e1,
                closed: whole1,
            },
            Curve3::Conic {
                center: c2,
                normal: n2,
                x_axis: x2,
                major: r2,
                minor: m2,
                start: s2,
                end: e2,
                closed: whole2,
            },
        ) => {
            close(c1, c2)
                && close(n1, n2)
                && close(x1, x2)
                && close(&[*r1, *m1, *s1, *e1], &[*r2, *m2, *s2, *e2])
                && whole1 == whole2
        }
        (
            Curve3::BSpline {
                degree: d1,
                poles: p1,
                weights: w1,
                knots: k1,
            },
            Curve3::BSpline {
                degree: d2,
                poles: p2,
                weights: w2,
                knots: k2,
            },
        ) => {
            d1 == d2
                && p1.len() == p2.len()
                && p1.iter().zip(p2).all(|(x, y)| close(x, y))
                && close(w1, w2)
                && close(k1, k2)
        }
        _ => false,
    }
}

/// Whether a sketch's solved points hold one at `at` (its coordinates).
fn has_point(doc: &Document<MockKernel>, sketch: FeatureUid, at: [f64; 2]) -> bool {
    doc.sketch_output(sketch).is_some_and(|out| {
        out.solved
            .points
            .values()
            .any(|p| (p[0] - at[0]).abs() < 1e-6 && (p[1] - at[1]).abs() < 1e-6)
    })
}

fn all_built(doc: &Document<MockKernel>) {
    for f in doc.features() {
        assert!(
            doc.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            doc.status(f.uid)
        );
    }
}

/// A design file opened as the application opens it, with its lines.
fn open(path: &Path) -> (Document<MockKernel>, Vec<String>) {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    let messages = doc.update_links(path.parent()).unwrap();
    doc.recompute();
    (doc, messages)
}

/// The skeleton's file opened and evaluated.
fn skeleton_doc(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    doc.recompute();
    doc
}

/// The link turned a quarter about Z and moved to x = 100.
fn turned() -> Transform {
    Transform::translation([100.0, 0.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap())
}

/// In the root of `doc`: a 3D sketch whose line c3 runs from the linked
/// point `point` (p1) to the point p3 of the linked 3D sketch `sketch`
/// (p2), both seen through `occurrence`, and a Pipe along the line.
fn piped_line(
    doc: &mut Document<MockKernel>,
    point: FeatureUid,
    sketch: FeatureUid,
    occurrence: OccurrenceUid,
) -> (FeatureUid, FeatureUid) {
    let link = json!({"source": occurrence.to_string()});
    let line = add(
        doc,
        json!({"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [50, 50, 0]}],
               "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}],
               "constraints": [
                   {"id": "k4", "type": "attach", "point": "p1",
                    "source": {"datum": point.to_string(), "link": link}},
                   {"id": "k5", "type": "attach", "point": "p2",
                    "source": {"sketch": sketch.to_string(), "point": "p3", "link": link}}]}),
    );
    let pipe = add(
        doc,
        json!({"type": "pipe", "path": {"spatial_sketch": line.to_string(), "curves": ["c3"]},
               "size": 4, "operation": "new_body"}),
    );
    (line, pipe)
}

/// In the root of `doc`: a sketch on XY projecting the linked curve
/// `curve` seen through `occurrence`, linked.
fn projected(
    doc: &mut Document<MockKernel>,
    curve: FeatureUid,
    occurrence: OccurrenceUid,
) -> FeatureUid {
    let target = uid_of(&command(
        doc,
        json!({"cmd": "sketch.create", "plane": "xy"}),
    ));
    command(
        doc,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"feature": curve},
               "linked": true, "occurrence": occurrence.to_string()}),
    );
    target
}

#[test]
fn a_3d_skeleton_drives_a_part_through_updates_and_reopening() {
    let (parts, designs) = project("5436-part");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    let source = skeleton_doc(&skeleton_file);
    let [a, b, c] = points(40.0, 10.0);

    let place = turned();
    let mut part = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut part, &skeleton_file, &designs, place);
    // No body: the points, the 3D sketch and the three curves, by the
    // skeleton's names.
    assert!(part.component_bodies(frame).is_empty());
    assert_eq!(
        kinds(&part, frame),
        [
            "base",
            "construction_point",
            "construction_point",
            "construction_point",
            "spatial_sketch",
            "curve_through_points",
            "curve_through_points",
            "curve_through_points"
        ]
    );
    let items = references(&part, frame).items;
    assert_eq!(items.len(), 7);
    for item in &items {
        assert_eq!(
            part.feature(item.feature).unwrap().name,
            source.feature(item.source).unwrap().name,
            "linked by the skeleton's name"
        );
    }
    let listed = query(&part, json!({"query": "feature_curves"})).to_string();
    let straight_name = &source.feature(skel.straight.unwrap()).unwrap().name;
    assert!(listed.contains(straight_name.as_str()), "{listed}");

    // The smart points, fixed where the skeleton puts them.
    let la = linked(&part, frame, skel.a);
    let lb = linked(&part, frame, skel.b);
    let lc = linked(&part, frame, skel.c);
    assert_near(point_of(&part, lb), b, "B");
    // The 3D sketch: its ids, where the skeleton solved it, no relations.
    let sketch = linked(&part, frame, skel.sketch);
    let FeatureDef::SpatialSketch(def) = &part.feature(sketch).unwrap().def else {
        panic!("not a 3D sketch");
    };
    assert!(def.constraints.is_empty() && def.dimensions.is_empty());
    let ids: Vec<u32> = def.curves.iter().map(|c| c.id.0).collect();
    assert_eq!(ids, [4, 5]);
    for (id, at) in [(1, a), (2, b), (3, c)] {
        assert_near(sketch_point(&part, sketch, id), at, "a 3D sketch point");
    }
    // The curves: through fixed points, the same curves the skeleton makes.
    let straight = linked(&part, frame, skel.straight.unwrap());
    let FeatureDef::CurveThroughPoints(def) = &part.feature(straight).unwrap().def else {
        panic!("not a curve");
    };
    assert!(
        def.points
            .iter()
            .all(|p| matches!(p.at, GeomRef::FixedPoint(_)))
    );
    for uid in [skel.straight, skel.rounded, skel.spline].map(Option::unwrap) {
        let here = pieces(&part, linked(&part, frame, uid));
        let there = pieces(&source, uid);
        assert_eq!(here.len(), there.len(), "{uid}");
        assert!(
            here.iter().zip(&there).all(|(x, y)| same_curve(x, y)),
            "{uid}: {here:?} against {there:?}"
        );
    }
    assert_eq!(
        pieces(&part, linked(&part, frame, skel.rounded.unwrap())).len(),
        3
    );
    // Read only, as any linked design.
    let refused = part
        .command(&json!({"cmd": "delete_feature", "uid": straight.to_string()}).to_string())
        .expect_err("a linked feature is read only")
        .to_string();
    assert!(refused.contains("linked from"), "{refused}");

    // A line from linked A to the linked 3D sketch's p3 with a Pipe along
    // it, and the straight curve projected, linked: turned and moved.
    let (line, pipe) = piped_line(&mut part, la, sketch, occurrence);
    assert_near(
        sketch_point(&part, line, 1),
        place.apply_point(a),
        "line start",
    );
    assert_near(
        sketch_point(&part, line, 2),
        place.apply_point(c),
        "line end",
    );
    let target = projected(&mut part, straight, occurrence);
    let seen = place.apply_point(b);
    assert!(has_point(&part, target, [seen[0], seen[1]]), "B projected");
    all_built(&part);
    let part_file = designs.join("part.mitcad");
    part.save_file(&part_file, FileFormat::Project).unwrap();

    // The skeleton's parameters change: span 60, rise 20.
    retune(&skeleton_file, 60.0, 20.0);
    let [a2, b2, c2] = points(60.0, 20.0);

    // The part opened again follows, its picks as they were.
    let (opened, messages) = open(&part_file);
    assert!(
        messages
            .iter()
            .any(|m| m.contains("is updated from ../parts/skeleton.mitcad")),
        "{messages:?}"
    );
    assert_eq!(references(&opened, frame).items, items);
    assert_near(
        sketch_point(&opened, line, 1),
        place.apply_point(a2),
        "line start",
    );
    assert_near(
        sketch_point(&opened, line, 2),
        place.apply_point(c2),
        "line end",
    );
    assert!(opened.status(pipe).is_some_and(|s| s.is_ok()));
    all_built(&opened);

    // Update Link: the linked points, sketch and curves follow in place.
    let pipes = part.kernel().count("pipe");
    let updated = part.update_link(Some(frame), Some(&designs)).unwrap();
    assert_eq!(updated.updated, [frame], "{:?}", updated.messages);
    assert_eq!(references(&part, frame).items, items, "the same features");
    assert_near(point_of(&part, lb), b2, "B moved");
    assert_near(sketch_point(&part, sketch, 2), b2, "p2 on B");
    assert_near(
        sketch_point(&part, line, 2),
        place.apply_point(c2),
        "line end",
    );
    let seen = place.apply_point(b2);
    assert!(has_point(&part, target, [seen[0], seen[1]]), "B projected");
    assert!(
        part.kernel().count("pipe") > pipes,
        "the pipe was made again"
    );
    assert!(part.status(pipe).is_some_and(|s| s.is_ok()));
    // The linked lines still end on the linked points.
    let ends = lines(&part, straight);
    assert_near(ends[0].0, point_of(&part, la), "starts on A");
    assert_near(ends[0].1, point_of(&part, lb), "meets B");
    assert_near(ends[1].1, point_of(&part, lc), "ends on C");
    assert_near(ends[1].1, c2, "C moved");
    all_built(&part);

    // Saved and opened again: the same.
    part.save_file(&part_file, FileFormat::Project).unwrap();
    let (reopened, messages) = open(&part_file);
    assert!(messages.is_empty(), "{messages:?}");
    assert_eq!(references(&reopened, frame).items, items);
    assert_near(
        sketch_point(&reopened, line, 1),
        place.apply_point(a2),
        "line start",
    );
    assert_near(
        sketch_point(&reopened, line, 2),
        place.apply_point(c2),
        "line end",
    );
    assert!(reopened.status(pipe).is_some_and(|s| s.is_ok()));
    all_built(&reopened);
}

#[test]
fn a_joint_on_a_linked_point_follows_the_skeleton_in_an_assembly() {
    let (parts, designs) = project("5436-assembly");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    // An arm with a block, not grounded, and the skeleton turned, grounded.
    let mut assembly = Document::new(MockKernel::default());
    let (arm, arm_occurrence) = assembly
        .create_component(Some("Arm"), Transform::translation([0.0, 200.0, 0.0]), true)
        .unwrap();
    let sketch = assembly.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = assembly
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    assembly
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    assembly.activate_component(ComponentUid::ROOT).unwrap();
    let place = turned();
    let (frame, occurrence) = link(&mut assembly, &skeleton_file, &designs, place);
    assembly.set_occurrence_grounded(occurrence, true).unwrap();
    let lb = linked(&assembly, frame, skel.b);
    // The arm's origin onto linked B.
    let skeleton_name = format!("{}:1", assembly.assembly().name(frame));
    let added = command(
        &mut assembly,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": skeleton_name, "geometry": lb.to_string()}}),
    );
    assert_eq!(added["error"], Value::Null, "{added}");
    let joint = uid_of(&added);
    let [_, b, _] = points(40.0, 10.0);
    let origin = |doc: &Document<MockKernel>| {
        doc.placement(arm_occurrence)
            .expect("placed")
            .apply_point([0.0; 3])
    };
    assert_near(origin(&assembly), place.apply_point(b), "the arm on B");
    assert!(assembly.status(joint).is_some_and(|s| s.is_ok()));
    assert_eq!(assembly.assembly().name(arm), "Arm");
    let assembly_file = designs.join("assembly.mitcad");
    assembly
        .save_file(&assembly_file, FileFormat::Project)
        .unwrap();

    // The skeleton's parameters change; Update Link takes the arm along.
    retune(&skeleton_file, 60.0, 20.0);
    let [_, b2, _] = points(60.0, 20.0);
    let updated = assembly.update_link(Some(frame), Some(&designs)).unwrap();
    assert_eq!(updated.updated, [frame], "{:?}", updated.messages);
    assert_near(
        origin(&assembly),
        place.apply_point(b2),
        "the arm on B moved",
    );
    all_built(&assembly);
    assembly.undo();
    assert_near(origin(&assembly), place.apply_point(b), "undone");
    assembly.redo();

    // Saved and opened again: the same.
    assembly
        .save_file(&assembly_file, FileFormat::Project)
        .unwrap();
    let (reopened, messages) = open(&assembly_file);
    assert!(messages.is_empty(), "{messages:?}");
    assert_near(origin(&reopened), place.apply_point(b2), "reopened");
    all_built(&reopened);
}

#[test]
fn a_skeleton_of_only_a_3d_sketch_links_and_a_copy_keeps_its_relations() {
    let (parts, designs) = project("5436-only");
    // Only a 3D sketch: two points and a line, nothing else.
    let only_file = parts.join("lines.mitcad");
    let mut only = Document::new(MockKernel::default());
    let lines_sketch = add(
        &mut only,
        json!({"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [10, 20, 30]}],
               "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}),
    );
    only.save_file(&only_file, FileFormat::Project).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let (frame, _) = link(&mut doc, &only_file, &designs, Transform::IDENTITY);
    assert_eq!(kinds(&doc, frame), ["base", "spatial_sketch"]);
    assert!(doc.component_bodies(frame).is_empty());
    let sketch = linked(&doc, frame, lines_sketch);
    assert_near(sketch_point(&doc, sketch, 2), [10.0, 20.0, 30.0], "p2");
    assert_eq!(doc.feature_shown(sketch), Some(true));

    // The full skeleton inserted as a copy keeps its history: the 3D
    // sketch's relations to the points, the curves' picks of them.
    let skeleton_file = parts.join("skeleton.mitcad");
    skeleton(&skeleton_file, false);
    let options = InsertOptions {
        base: Some(designs.clone()),
        link: false,
        ..InsertOptions::default()
    };
    let (copy, _) = doc
        .insert_component(skeleton_file.to_str().unwrap(), &options)
        .unwrap();
    assert!(doc.assembly().component(copy).unwrap().link.is_none());
    let copied = |kind: &str| {
        doc.features()
            .find(|f| f.component == copy && f.def.type_name() == kind)
            .map(|f| f.def.clone())
            .unwrap_or_else(|| panic!("no {kind} in the copy"))
    };
    let FeatureDef::SpatialSketch(def) = copied("spatial_sketch") else {
        panic!("not a 3D sketch");
    };
    assert_eq!(def.constraints.len(), 3, "the copy keeps its relations");
    // Each attachment names the copy's own construction point, not the
    // design's feature of the same number.
    for constraint in &def.constraints {
        let mitcad_model::sketch::spatial::SpatialConstraintKind::Attach { source, .. } =
            &constraint.kind
        else {
            panic!("only attachments: {constraint:?}");
        };
        let mitcad_model::sketch::spatial::SpatialSource::Datum { feature, link } = source else {
            panic!("attached to a construction point: {source:?}");
        };
        assert!(link.is_none(), "{source:?}");
        assert_eq!(
            doc.features()
                .find(|f| f.uid == *feature)
                .map(|f| f.component),
            Some(copy),
            "{source:?}"
        );
    }
    let FeatureDef::CurveThroughPoints(def) = copied("curve_through_points") else {
        panic!("not a curve");
    };
    assert!(
        def.points.iter().all(|p| matches!(p.at, GeomRef::Datum(_))),
        "the copy picks its points"
    );
    all_built(&doc);
}

#[test]
fn a_skeleton_with_a_body_brings_the_3d_sketch_it_shows() {
    let (parts, designs) = project("5436-mixed");
    let file = parts.join("surfaces.mitcad");
    let mut source = Document::new(MockKernel::default());
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = source
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    source
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    let route = add(
        &mut source,
        json!({"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [0, 0, 5]}, {"id": "p2", "at": [10, 10, 25]}],
               "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}),
    );
    source.save_file(&file, FileFormat::Project).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let (frame, _) = link(&mut doc, &file, &designs, Transform::IDENTITY);
    // The body in the base feature, the shown 3D sketch after it, the
    // sketch the extrusion uses hidden as in the design.
    assert_eq!(doc.component_bodies(frame).len(), 1);
    let linked_route = linked(&doc, frame, route);
    assert_eq!(doc.feature_shown(linked_route), Some(true));
    assert_eq!(doc.feature_shown(linked(&doc, frame, sketch)), Some(false));
    assert_near(
        sketch_point(&doc, linked_route, 2),
        [10.0, 10.0, 25.0],
        "p2",
    );
    all_built(&doc);
}

#[test]
fn geometry_the_skeleton_lost_stays_while_this_design_uses_it() {
    let (parts, designs) = project("5436-gone");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    let mut doc = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut doc, &skeleton_file, &designs, Transform::IDENTITY);
    let la = linked(&doc, frame, skel.a);
    let sketch = linked(&doc, frame, skel.sketch);
    let straight = linked(&doc, frame, skel.straight.unwrap());
    let spline = linked(&doc, frame, skel.spline.unwrap());
    // The 3D sketch's p3 used by a line, the straight curve projected; the
    // spline unused.
    let (line, _) = piped_line(&mut doc, la, sketch, occurrence);
    projected(&mut doc, straight, occurrence);
    all_built(&doc);
    let file = designs.join("holder.mitcad");
    doc.save_file(&file, FileFormat::Project).unwrap();

    // The skeleton loses p3, c5 and its curves.
    skeleton(&skeleton_file, true);
    let updated = doc.update_link(Some(frame), Some(&designs)).unwrap();
    let said = updated.messages.join("\n");
    assert!(
        said.contains("is not in ../parts/skeleton.mitcad as this design uses it"),
        "{said}"
    );
    assert!(!said.contains('F'), "no ids: {said}");
    // The 3D sketch keeps p3 and c5, marked; the straight curve stays where
    // it was, marked; the unused spline goes.
    let kept = references(&doc, frame);
    assert!(kept.items.iter().any(|r| r.feature == sketch && r.gone));
    assert!(kept.items.iter().any(|r| r.feature == straight && r.gone));
    assert!(doc.feature(spline).is_none());
    let FeatureDef::SpatialSketch(def) = &doc.feature(sketch).unwrap().def else {
        panic!("not a 3D sketch");
    };
    assert!(def.points.iter().any(|p| p.id == EntityUid(3)));
    assert!(def.curves.iter().any(|c| c.id == EntityUid(5)));
    let [a, b, c] = points(40.0, 10.0);
    assert_near(sketch_point(&doc, line, 2), c, "the line still ends on p3");
    let ends = lines(&doc, straight);
    assert_near(ends[0].0, a, "the curve keeps its geometry");
    assert_near(ends[0].1, b, "the curve keeps its geometry");
    all_built(&doc);

    // Said again when the design opens, until it is repaired.
    doc.save_file(&file, FileFormat::Project).unwrap();
    let (_, messages) = open(&file);
    assert!(
        messages
            .iter()
            .any(|m| m.contains("as this design uses it")),
        "{messages:?}"
    );
}

/// `pieces` moved by `place`.
fn moved(pieces: &[Curve3], place: &Transform) -> Vec<Curve3> {
    pieces
        .iter()
        .map(|piece| mitcad_model::sketch::project::transform_curve(place, piece))
        .collect()
}

/// The path the pipe `pipe` was last made along in `doc`.
fn pipe_path(doc: &Document<MockKernel>, pipe: FeatureUid) -> Vec<Curve3> {
    doc.kernel()
        .pipe_paths
        .borrow()
        .iter()
        .rev()
        .find(|(feature, _)| *feature == pipe)
        .map(|(_, path)| path.iter().map(|p| p.curve.clone()).collect())
        .unwrap_or_else(|| panic!("{pipe} was not made"))
}

fn assert_same_path(got: &[Curve3], want: &[Curve3], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: {got:?} against {want:?}");
    assert!(
        got.iter().zip(want).all(|(a, b)| same_curve(a, b)),
        "{what}: {got:?} against {want:?}"
    );
}

/// A Pipe along the linked spline `curve`, its link to it through
/// `occurrence` in `datum_links` when given.
fn pipe_along(curve: FeatureUid, link: Option<(FeatureUid, OccurrenceUid)>) -> Value {
    let mut def = json!({"type": "pipe", "path": {"feature": curve.to_string()},
                         "size": 4, "operation": "new_body"});
    if let Some((linked, occurrence)) = link {
        let mut links = serde_json::Map::new();
        links.insert(
            linked.to_string(),
            json!({"source": occurrence.to_string()}),
        );
        def["datum_links"] = Value::Object(links);
    }
    def
}

#[test]
fn a_pipe_along_a_linked_spline_follows_the_skeleton() {
    let (parts, designs) = project("5438-pipe");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    let place = turned();
    let mut part = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut part, &skeleton_file, &designs, place);
    let spline = linked(&part, frame, skel.spline.unwrap());
    let straight = linked(&part, frame, skel.straight.unwrap());

    // Without the link: refused in words, as before mitcad#5438.
    let refused = part
        .command(&json!({"cmd": "add_feature", "def": pipe_along(spline, None)}).to_string())
        .expect_err("a curve of another component without a link")
        .to_string();
    assert!(refused.contains("cannot use it"), "{refused}");
    // A link of a curve the path does not run along: refused too.
    let refused = part
        .command(
            &json!({"cmd": "add_feature",
                    "def": pipe_along(spline, Some((straight, occurrence)))})
            .to_string(),
        )
        .expect_err("a link the path does not use")
        .to_string();
    assert!(
        refused.contains("that none of its paths runs along"),
        "{refused}"
    );

    // With the link: along the skeleton's spline, moved and turned.
    let pipe = add(&mut part, pipe_along(spline, Some((spline, occurrence))));
    assert!(
        part.status(pipe).is_some_and(|s| s.is_ok()),
        "{:?}",
        part.status(pipe)
    );
    let first = pieces(&skeleton_doc(&skeleton_file), skel.spline.unwrap());
    assert_same_path(&pipe_path(&part, pipe), &moved(&first, &place), "made");
    let def = query(&part, json!({"query": "feature", "uid": pipe.to_string()}));
    assert_eq!(
        def["def"]["datum_links"][spline.to_string()]["source"],
        occurrence.to_string(),
        "{def}"
    );
    all_built(&part);
    let part_file = designs.join("part.mitcad");
    part.save_file(&part_file, FileFormat::Project).unwrap();

    // The skeleton's parameters change: span 60, rise 20.
    retune(&skeleton_file, 60.0, 20.0);
    let second = pieces(&skeleton_doc(&skeleton_file), skel.spline.unwrap());
    assert!(
        !first.iter().zip(&second).all(|(a, b)| same_curve(a, b)),
        "the spline changed"
    );

    // Opened again: the pipe follows.
    let (opened, messages) = open(&part_file);
    assert!(
        messages
            .iter()
            .any(|m| m.contains("is updated from ../parts/skeleton.mitcad")),
        "{messages:?}"
    );
    assert_same_path(&pipe_path(&opened, pipe), &moved(&second, &place), "opened");
    all_built(&opened);

    // Update Link: the same.
    let updated = part.update_link(Some(frame), Some(&designs)).unwrap();
    assert_eq!(updated.updated, [frame], "{:?}", updated.messages);
    assert_eq!(linked(&part, frame, skel.spline.unwrap()), spline);
    assert_same_path(&pipe_path(&part, pipe), &moved(&second, &place), "updated");
    all_built(&part);

    // The link moved and turned again: the pipe goes with it.
    let elsewhere = Transform::translation([0.0, -40.0, 15.0])
        .after(&Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], FRAC_PI_2).unwrap());
    part.set_occurrence_transform(occurrence, elsewhere, false)
        .unwrap();
    part.recompute();
    assert_same_path(
        &pipe_path(&part, pipe),
        &moved(&second, &elsewhere),
        "moved",
    );
    all_built(&part);

    // Saved and opened again: the same, the link kept.
    part.save_file(&part_file, FileFormat::Project).unwrap();
    let (reopened, messages) = open(&part_file);
    assert!(messages.is_empty(), "{messages:?}");
    assert_same_path(
        &pipe_path(&reopened, pipe),
        &moved(&second, &elsewhere),
        "reopened",
    );
    let def = query(
        &reopened,
        json!({"query": "feature", "uid": pipe.to_string()}),
    );
    assert_eq!(
        def["def"]["datum_links"][spline.to_string()]["source"],
        occurrence.to_string(),
        "{def}"
    );
    all_built(&reopened);
}

#[test]
fn a_pipe_of_its_own_path_writes_no_links() {
    let (parts, designs) = project("5438-own");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    let mut part = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut part, &skeleton_file, &designs, turned());
    let la = linked(&part, frame, skel.a);
    let sketch = linked(&part, frame, skel.sketch);
    // A pipe along a 3D sketch of the part's own, as files saved before
    // mitcad#5438 have them: no `datum_links` written, built as before.
    let (_, pipe) = piped_line(&mut part, la, sketch, occurrence);
    let def = query(&part, json!({"query": "feature", "uid": pipe.to_string()}));
    assert!(def["def"].get("datum_links").is_none(), "{def}");
    let file = designs.join("own.mitcad");
    part.save_file(&file, FileFormat::Project).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("datum_links"), "{text}");
    let (opened, messages) = open(&file);
    assert!(messages.is_empty(), "{messages:?}");
    assert!(opened.status(pipe).is_some_and(|s| s.is_ok()));
    all_built(&opened);
}

/// The centre line the loft `feature` was last made along, or the
/// auxiliary curve the sweep `feature` was last made towards, in `doc`.
fn guide_path(doc: &Document<MockKernel>, feature: FeatureUid) -> Vec<Curve3> {
    doc.kernel()
        .guide_paths
        .borrow()
        .iter()
        .rev()
        .find(|(made, _)| *made == feature)
        .map(|(_, path)| path.iter().map(|p| p.curve.clone()).collect())
        .unwrap_or_else(|| panic!("{feature} was not made along a guide"))
}

/// A sketch on `plane` with a circle of 8 mm at `center`, and its region.
fn circle_on(
    doc: &mut Document<MockKernel>,
    plane: SketchPlane,
    center: [f64; 2],
) -> (FeatureUid, String) {
    let sketch = doc.add_sketch(plane).unwrap().uid;
    let region = doc.add_circle(sketch, center, &num(8.0)).unwrap().region;
    (sketch, region.to_string())
}

/// `datum_links` linking each of `features` from `source`, as the panels
/// write them for picks at that occurrence (to `target` when given).
fn links_of(features: &[FeatureUid], source: &str, target: Option<&str>) -> Value {
    let mut links = serde_json::Map::new();
    for feature in features {
        let mut link = serde_json::Map::new();
        if !source.is_empty() {
            link.insert("source".to_owned(), json!(source));
        }
        if let Some(target) = target {
            link.insert("target".to_owned(), json!(target));
        }
        links.insert(feature.to_string(), Value::Object(link));
    }
    Value::Object(links)
}

#[test]
fn a_loft_along_a_linked_spline_follows_the_skeleton() {
    let (parts, designs) = project("5456-loft");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    let place = turned();
    let mut part = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut part, &skeleton_file, &designs, place);
    let spline = linked(&part, frame, skel.spline.unwrap());
    let (start, first_region) = circle_on(&mut part, SketchPlane::Yz, [0.0, 0.0]);
    let (end, second_region) = circle_on(&mut part, SketchPlane::Xz, [0.0, 0.0]);
    let sections = json!([
        {"type": "profile", "sketch": start.to_string(), "region": first_region},
        {"type": "profile", "sketch": end.to_string(), "region": second_region}]);
    let mut def = json!({"type": "loft", "sections": sections,
                         "centerline": {"feature": spline.to_string()},
                         "operation": "new_body"});
    // Without the link, as the Loft panel wrote it before mitcad#5456:
    // refused in words.
    let refused = part
        .command(&json!({"cmd": "add_feature", "def": def}).to_string())
        .expect_err("a centre line of another component without a link")
        .to_string();
    assert!(refused.contains("cannot use it"), "{refused}");
    // With the link the panel writes for a pick at the skeleton's
    // occurrence in the root: along the skeleton's spline, moved and
    // turned.
    def["datum_links"] = links_of(&[spline], &occurrence.to_string(), None);
    let loft = add(&mut part, def);
    assert!(
        part.status(loft).is_some_and(|s| s.is_ok()),
        "{:?}",
        part.status(loft)
    );
    let first = pieces(&skeleton_doc(&skeleton_file), skel.spline.unwrap());
    assert_same_path(&guide_path(&part, loft), &moved(&first, &place), "made");
    all_built(&part);
    let part_file = designs.join("loft.mitcad");
    part.save_file(&part_file, FileFormat::Project).unwrap();

    // The skeleton's parameters change; opened again the loft follows.
    retune(&skeleton_file, 60.0, 20.0);
    let second = pieces(&skeleton_doc(&skeleton_file), skel.spline.unwrap());
    let (opened, _) = open(&part_file);
    assert_same_path(
        &guide_path(&opened, loft),
        &moved(&second, &place),
        "opened",
    );
    all_built(&opened);
    let def = query(
        &opened,
        json!({"query": "feature", "uid": loft.to_string()}),
    );
    assert_eq!(
        def["def"]["datum_links"][spline.to_string()]["source"],
        occurrence.to_string(),
        "{def}"
    );

    // Update Link in the design still open: the same.
    let updated = part.update_link(Some(frame), Some(&designs)).unwrap();
    assert_eq!(updated.updated, [frame], "{:?}", updated.messages);
    assert_same_path(&guide_path(&part, loft), &moved(&second, &place), "updated");
    all_built(&part);
}

#[test]
fn a_sweep_with_a_linked_auxiliary_curve_is_written_again_unchanged() {
    let (parts, designs) = project("5456-sweep");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    let place = turned();
    let mut part = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut part, &skeleton_file, &designs, place);
    let spline = linked(&part, frame, skel.spline.unwrap());
    let straight = linked(&part, frame, skel.straight.unwrap());
    let (profile, region) = circle_on(&mut part, SketchPlane::Yz, [0.0, 0.0]);
    let source = occurrence.to_string();
    let sweep_def = |links: &[FeatureUid]| {
        json!({"type": "sweep",
               "profiles": [{"sketch": profile.to_string(), "region": region}],
               "path": {"feature": spline.to_string()},
               "frame": {"type": "auxiliary", "curve": {"feature": straight.to_string()}},
               "operation": "new_body",
               "datum_links": links_of(links, &source, None)})
    };
    // Made through the API, both curves linked.
    let sweep = add(&mut part, sweep_def(&[spline, straight]));
    assert!(
        part.status(sweep).is_some_and(|s| s.is_ok()),
        "{:?}",
        part.status(sweep)
    );
    let towards = pieces(&skeleton_doc(&skeleton_file), skel.straight.unwrap());
    assert_same_path(&guide_path(&part, sweep), &moved(&towards, &place), "made");
    let saved = query(&part, json!({"query": "feature", "uid": sweep.to_string()}))["def"].clone();
    // What the Sweep panel wrote on edit before mitcad#5456, the
    // auxiliary curve's link dropped: refused in words.
    let refused = part
        .command(
            &json!({"cmd": "edit_feature", "uid": sweep.to_string(), "def": sweep_def(&[spline])})
                .to_string(),
        )
        .expect_err("an auxiliary curve of another component without a link")
        .to_string();
    assert!(refused.contains("cannot use it"), "{refused}");
    // Written again as the panel now keeps it: unchanged, built.
    command(
        &mut part,
        json!({"cmd": "edit_feature", "uid": sweep.to_string(), "def": saved}),
    );
    let again = query(&part, json!({"query": "feature", "uid": sweep.to_string()}))["def"].clone();
    assert_eq!(again, saved);
    assert!(part.status(sweep).is_some_and(|s| s.is_ok()));
    // Saved and opened again: the same, along the same curve.
    let file = designs.join("sweep.mitcad");
    part.save_file(&file, FileFormat::Project).unwrap();
    let (reopened, messages) = open(&file);
    assert!(messages.is_empty(), "{messages:?}");
    let reread = query(
        &reopened,
        json!({"query": "feature", "uid": sweep.to_string()}),
    )["def"]
        .clone();
    assert_eq!(reread, saved);
    assert_same_path(
        &guide_path(&reopened, sweep),
        &moved(&towards, &place),
        "reopened",
    );
    all_built(&reopened);
}

#[test]
fn save_component_freezes_pipes_along_curves_outside() {
    let (parts, designs) = project("5456-save");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    // The root holds the linked skeleton (turned and moved), Support with
    // a sketch line and Part, placed apart.
    let mut doc = Document::new(MockKernel::default());
    let (frame, skeleton_at) = link(&mut doc, &skeleton_file, &designs, turned());
    let spline = linked(&doc, frame, skel.spline.unwrap());
    let sketch3d = linked(&doc, frame, skel.sketch);
    let (_, support_at) = doc
        .create_component(
            Some("Support"),
            Transform::translation([0.0, 0.0, 40.0]),
            true,
        )
        .unwrap();
    let rail = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": rail.to_string(),
               "start": [0, 0], "end": [30, 10]}),
    );
    let line = made["made"][0].as_str().unwrap().to_owned();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (part, part_at) = doc
        .create_component(
            Some("Part"),
            Transform::translation([0.0, 50.0, 0.0])
                .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap()),
            true,
        )
        .unwrap();
    let target = part_at.to_string();
    // Pipes of Part along the skeleton's spline, the skeleton's 3D sketch's
    // lines c4 and c5 and Support's line, each linked from where it was
    // picked to Part's occurrence, as the Pipe panel writes them.
    let pipe = |path: Value, feature: FeatureUid, source: OccurrenceUid| {
        json!({"type": "pipe", "path": path, "size": 4, "operation": "new_body",
               "datum_links": links_of(&[feature], &source.to_string(), Some(&target))})
    };
    let along_spline = add(
        &mut doc,
        pipe(json!({"feature": spline.to_string()}), spline, skeleton_at),
    );
    let along_sketch = add(
        &mut doc,
        pipe(
            json!({"spatial_sketch": sketch3d.to_string(), "curves": ["c4", "c5"]}),
            sketch3d,
            skeleton_at,
        ),
    );
    let along_line = add(
        &mut doc,
        pipe(
            json!({"sketch": rail.to_string(), "curves": [line]}),
            rail,
            support_at,
        ),
    );
    all_built(&doc);
    let pipes = [along_spline, along_sketch, along_line];
    let before: Vec<(String, Vec<Curve3>)> = pipes
        .iter()
        .map(|uid| {
            (
                doc.feature(*uid).unwrap().name.clone(),
                pipe_path(&doc, *uid),
            )
        })
        .collect();

    // Part saved alone: each path frozen as fixed curves where the links
    // show the curves now.
    let file = designs.join("part.mitcad");
    let saved = doc
        .save_component_as_design(part, &file, &SaveComponentOptions::default())
        .unwrap();
    let paths: Vec<&CutReference> = saved
        .references
        .iter()
        .filter(|r| r.kind == CutKind::Path)
        .collect();
    assert_eq!(paths.len(), 3, "{:?}", saved.references);
    for reference in &paths {
        assert!(reference.frozen, "{}", reference.message());
        assert!(
            reference
                .message()
                .contains("frozen at its current geometry"),
            "{}",
            reference.message()
        );
    }
    // This design is unchanged.
    let def = query(
        &doc,
        json!({"query": "feature", "uid": along_sketch.to_string()}),
    );
    assert_eq!(
        def["def"]["datum_links"][sketch3d.to_string()]["source"],
        skeleton_at.to_string(),
        "{def}"
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("datum_links"), "{text}");
    assert!(text.contains("fixed_curves"), "{text}");

    // The saved design opens on its own, its Pipes built along the same
    // paths in its coordinates.
    let (design, messages) = open(&file);
    assert!(messages.is_empty(), "{messages:?}");
    all_built(&design);
    for (name, path) in &before {
        let uid = design
            .features()
            .find(|f| &f.name == name)
            .unwrap_or_else(|| panic!("{name} is not in the saved design"))
            .uid;
        assert_same_path(&pipe_path(&design, uid), path, name);
    }

    // A path that cannot be frozen is listed with its reason.
    let left = CutReference {
        feature: along_spline,
        feature_name: "Pipe1".to_owned(),
        kind: CutKind::Path,
        target: "skeleton:1".to_owned(),
        frozen: false,
        reason: Some("its curves have no result to freeze".to_owned()),
    };
    assert_eq!(
        left.message(),
        "Pipe1: its path along skeleton:1, left out: its curves have no result to freeze"
    );
    // A design with such a path is not saved: the Pipe would name a sketch
    // the new design does not have, here Support's, suppressed. Nothing is
    // written and this design stays.
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": rail.to_string()}),
    );
    let unsaved = doc.to_json();
    let file = designs.join("part_left.mitcad");
    let refused = doc.save_component_as_design(part, &file, &SaveComponentOptions::default());
    assert!(refused.is_err(), "saved with a path of no result");
    assert!(!file.exists(), "a refused design is written");
    assert_eq!(doc.to_json(), unsaved, "this design is changed");
}

/// The path the sweep `feature` (a Surface Sweep too) was last made along,
/// or the last rail the loft `feature` (a Surface Loft too) was last made
/// through, in `doc`.
fn swept_path(doc: &Document<MockKernel>, feature: FeatureUid) -> Vec<Curve3> {
    doc.kernel()
        .swept_paths
        .borrow()
        .iter()
        .rev()
        .find(|(made, _)| *made == feature)
        .map(|(_, path)| path.iter().map(|p| p.curve.clone()).collect())
        .unwrap_or_else(|| panic!("{feature} was not made along a path"))
}

/// `feature`'s definition as the model keeps it.
fn def_of(doc: &Document<MockKernel>, feature: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": feature.to_string()}))["def"].clone()
}

/// Opens the Edit Feature panel of `feature` and writes it again as the
/// Surface Sweep and Surface Loft panels write a feature they show whole
/// (mitcad#5487: its path links kept): the same definition, still built.
fn written_again(doc: &mut Document<MockKernel>, feature: FeatureUid) {
    let saved = def_of(doc, feature);
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": feature.to_string(), "def": saved}),
    );
    assert_eq!(def_of(doc, feature), saved);
    assert!(
        doc.status(feature).is_some_and(|s| s.is_ok()),
        "{:?}",
        doc.status(feature)
    );
}

#[test]
fn a_surface_sweep_and_a_surface_loft_along_a_linked_spline_follow_the_skeleton() {
    let (parts, designs) = project("5487-surfaces");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    let place = turned();
    let mut part = Document::new(MockKernel::default());
    let (frame, occurrence) = link(&mut part, &skeleton_file, &designs, place);
    let spline = linked(&part, frame, skel.spline.unwrap());
    let (start, first_region) = circle_on(&mut part, SketchPlane::Yz, [0.0, 0.0]);
    let (end, second_region) = circle_on(&mut part, SketchPlane::Xz, [0.0, 0.0]);
    let links = links_of(&[spline], &occurrence.to_string(), None);

    // A Surface Sweep of the first circle along the spline, as its panel
    // writes it: without the link, as before mitcad#5487, refused in
    // words; with it, along the skeleton's spline moved and turned.
    let mut sweep_def = json!({"type": "sweep",
        "profiles": [{"sketch": start.to_string(), "region": first_region}],
        "path": {"feature": spline.to_string()},
        "surface": true, "operation": "new_body"});
    let refused = part
        .command(&json!({"cmd": "add_feature", "def": sweep_def}).to_string())
        .expect_err("a surface sweep's path of another component without a link")
        .to_string();
    assert!(refused.contains("cannot use it"), "{refused}");
    sweep_def["datum_links"] = links.clone();
    let sweep = add(&mut part, sweep_def);
    // A Surface Loft through both circles with the spline as its rail, as
    // its panel writes it: the same.
    let mut loft_def = json!({"type": "loft",
        "sections": [
            {"type": "profile", "sketch": start.to_string(), "region": first_region},
            {"type": "profile", "sketch": end.to_string(), "region": second_region}],
        "rails": [{"feature": spline.to_string()}],
        "surface": true, "operation": "new_body"});
    let refused = part
        .command(&json!({"cmd": "add_feature", "def": loft_def}).to_string())
        .expect_err("a surface loft's rail of another component without a link")
        .to_string();
    assert!(refused.contains("cannot use it"), "{refused}");
    loft_def["datum_links"] = links;
    let loft = add(&mut part, loft_def);
    all_built(&part);
    let first = pieces(&skeleton_doc(&skeleton_file), skel.spline.unwrap());
    assert_same_path(&swept_path(&part, sweep), &moved(&first, &place), "swept");
    assert_same_path(&swept_path(&part, loft), &moved(&first, &place), "lofted");
    // Edited in their panels: written again unchanged, links and all.
    written_again(&mut part, sweep);
    written_again(&mut part, loft);
    let part_file = designs.join("surfaces.mitcad");
    part.save_file(&part_file, FileFormat::Project).unwrap();

    // The skeleton's parameters change; opened again both follow.
    retune(&skeleton_file, 60.0, 20.0);
    let second = pieces(&skeleton_doc(&skeleton_file), skel.spline.unwrap());
    assert!(
        !first.iter().zip(&second).all(|(a, b)| same_curve(a, b)),
        "the spline changed"
    );
    let (opened, messages) = open(&part_file);
    assert!(
        messages
            .iter()
            .any(|m| m.contains("is updated from ../parts/skeleton.mitcad")),
        "{messages:?}"
    );
    for (feature, what) in [(sweep, "swept, opened"), (loft, "lofted, opened")] {
        assert_same_path(&swept_path(&opened, feature), &moved(&second, &place), what);
        assert_eq!(
            def_of(&opened, feature)["datum_links"][spline.to_string()]["source"],
            occurrence.to_string(),
            "{what}: the link kept"
        );
    }
    all_built(&opened);

    // Update Link in the design still open: the same.
    let updated = part.update_link(Some(frame), Some(&designs)).unwrap();
    assert_eq!(updated.updated, [frame], "{:?}", updated.messages);
    for (feature, what) in [(sweep, "swept, updated"), (loft, "lofted, updated")] {
        assert_same_path(&swept_path(&part, feature), &moved(&second, &place), what);
    }
    all_built(&part);

    // Edited, saved and opened again: the same, the links kept.
    written_again(&mut part, sweep);
    written_again(&mut part, loft);
    part.save_file(&part_file, FileFormat::Project).unwrap();
    let (reopened, messages) = open(&part_file);
    assert!(messages.is_empty(), "{messages:?}");
    for (feature, what) in [(sweep, "swept, reopened"), (loft, "lofted, reopened")] {
        assert_same_path(
            &swept_path(&reopened, feature),
            &moved(&second, &place),
            what,
        );
        assert_eq!(
            def_of(&reopened, feature)["datum_links"][spline.to_string()]["source"],
            occurrence.to_string(),
            "{what}"
        );
    }
    all_built(&reopened);
}

#[test]
fn a_face_of_a_pipe_on_a_frozen_path_is_found_after_save_component() {
    // The fixed curves Save Component as Design freezes a path outside the
    // saved component into are named fixed1, fixed2, ... (mitcad#548,
    // mitcad#5456) instead of the names of the curves they stand for. The
    // pipe's and sweep's faces and edges are named after their section or
    // profile and its sides (`side0`, `start`, `end`), not after the path's
    // pieces (the geometry test path_piece_names shows it with the real
    // kernel), so a later feature that picked a side face of a Pipe along
    // such a path still finds it in the saved design (mitcad#5487).
    let (parts, designs) = project("5487-faces");
    let skeleton_file = parts.join("skeleton.mitcad");
    let skel = skeleton(&skeleton_file, false);
    let mut doc = Document::new(MockKernel::default());
    let (frame, skeleton_at) = link(&mut doc, &skeleton_file, &designs, turned());
    let spline = linked(&doc, frame, skel.spline.unwrap());
    let (part, part_at) = doc
        .create_component(Some("Part"), Transform::translation([0.0, 50.0, 0.0]), true)
        .unwrap();
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": spline.to_string()},
               "size": 4, "operation": "new_body",
               "datum_links": links_of(&[spline], &skeleton_at.to_string(),
                                       Some(&part_at.to_string()))}),
    );
    // An Offset Face of the pipe's side face, picked by its name.
    let side = format!("{pipe}:side0");
    let offset = add(
        &mut doc,
        json!({"type": "offset_face", "body": format!("{pipe}.b0"), "faces": [side],
               "distance": 1.0}),
    );
    all_built(&doc);
    let before = pipe_path(&doc, pipe);
    let pipe_name = doc.feature(pipe).unwrap().name.clone();
    let offset_name = doc.feature(offset).unwrap().name.clone();

    // Part saved alone: the path frozen.
    let file = designs.join("faces.mitcad");
    let saved = doc
        .save_component_as_design(part, &file, &SaveComponentOptions::default())
        .unwrap();
    assert!(
        saved
            .references
            .iter()
            .filter(|r| r.kind == CutKind::Path)
            .all(|r| r.frozen),
        "{:?}",
        saved.references
    );

    // Opened on its own: the pipe runs along the same curves, now fixed
    // curves named by their place, and the Offset Face finds the same side
    // face by the same name.
    let (design, messages) = open(&file);
    assert!(messages.is_empty(), "{messages:?}");
    all_built(&design);
    let uid_of_name = |name: &str| {
        design
            .features()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("{name} is not in the saved design"))
            .uid
    };
    let saved_pipe = uid_of_name(&pipe_name);
    let saved_offset = uid_of_name(&offset_name);
    assert_same_path(&pipe_path(&design, saved_pipe), &before, "frozen");
    let names: Vec<String> = design
        .kernel()
        .pipe_paths
        .borrow()
        .iter()
        .rev()
        .find(|(made, _)| *made == saved_pipe)
        .map(|(_, path)| path.iter().map(|p| p.name.clone()).collect())
        .unwrap();
    assert!(
        !names.is_empty() && names.iter().all(|n| n.starts_with("fixed")),
        "{names:?}"
    );
    let def = def_of(&design, saved_offset);
    assert_eq!(
        def["faces"],
        json!([format!("{saved_pipe}:side0")]),
        "{def}"
    );
    assert!(
        design.status(saved_offset).is_some_and(|s| s.is_ok()),
        "{:?}",
        design.status(saved_offset)
    );
}
