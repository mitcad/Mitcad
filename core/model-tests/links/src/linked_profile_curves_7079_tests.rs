// SPDX-License-Identifier: MIT
//! Curves of a linked sketch as a profile (mitcad#7079) with the mock
//! kernel: a sweep and a loft of Part take their profile or sections from
//! the sketch of Frame that their path, center line or rail runs along,
//! linked in `datum_links`. Both components are moved and turned; what the
//! kernel is given lies where the design shows the sketch, beside the path,
//! also after Frame's occurrence moves: the `profile_curves` of a sweep and
//! of a loft's sections (one of them a loop above the 3D sketch's plane),
//! their `portions`, a surface sweep's `curves`, a surface loft's sections
//! of curves and a point section with a rail, the preview's connection
//! lines, and the round face a linked sketch's curves lie on.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::sweeps::PathCurve;
use mitcad_model::testing::{GivenProfile, MockKernel};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|error| panic!("{command}: {error}"));
    serde_json::from_str(&answer).unwrap()
}

/// Adds a feature to the active component; it must build.
fn add(doc: &mut Document<MockKernel>, definition: Value) -> FeatureUid {
    let added = command(doc, json!({"cmd": "add_feature", "def": definition}));
    let uid = serde_json::from_value(added["uid"].clone()).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    uid
}

/// Frame turned a quarter about Z and moved by `offset`: its (x, y, z) is
/// (offset.x - y, offset.y + x, offset.z + z) in the design.
fn frame_at(offset: [f64; 3]) -> Transform {
    Transform::translation(offset)
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap())
}

/// Part turned a quarter about X and moved: its (x, y, z) is (x, 50 - z, y)
/// in the design.
fn part_at() -> Transform {
    Transform::translation([0.0, 50.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], FRAC_PI_2).unwrap())
}

/// Where Frame is, and where it is moved to.
const PLACED: [f64; 3] = [100.0, 0.0, 7.0];
const MOVED: [f64; 3] = [-30.0, 12.0, 60.0];

struct Design {
    doc: Document<MockKernel>,
    frame: OccurrenceUid,
    part: OccurrenceUid,
    /// The sketch of Frame.
    sketch: FeatureUid,
}

/// Frame:1 with what `draw` makes in it (its sketch returned), and Part:1,
/// active.
fn design(draw: impl FnOnce(&mut Document<MockKernel>) -> FeatureUid) -> Design {
    let mut doc = Document::new(MockKernel::default());
    let (_, frame) = doc
        .create_component(Some("Frame"), frame_at(PLACED), true)
        .unwrap();
    let sketch = draw(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, part) = doc.create_component(Some("Part"), part_at(), true).unwrap();
    Design {
        doc,
        frame,
        part,
        sketch,
    }
}

impl Design {
    /// `definition` with the sketch linked where the design shows it, a new
    /// body.
    fn linked(&self, mut definition: Value) -> Value {
        let mut links = serde_json::Map::new();
        links.insert(
            self.sketch.to_string(),
            json!({"source": self.frame.to_string(), "target": self.part.to_string()}),
        );
        definition["datum_links"] = Value::Object(links);
        definition["operation"] = json!("new_body");
        definition
    }

    fn move_frame(&mut self) {
        self.doc
            .set_occurrence_transform(self.frame, frame_at(MOVED), false)
            .unwrap();
    }

    /// The profiles or sections the kernel was last given for `feature`, in
    /// the design.
    fn given(&self, feature: FeatureUid) -> Vec<GivenProfile> {
        assert_eq!(self.doc.status(feature), Some(&FeatureStatus::Ok));
        let place = part_at();
        self.doc
            .kernel()
            .given_profiles
            .borrow()
            .iter()
            .rev()
            .find(|(made, _)| *made == feature)
            .unwrap_or_else(|| panic!("{feature} was not made"))
            .1
            .iter()
            .map(|profile| GivenProfile {
                normal: profile.normal.map(|n| place.apply_vector(n)),
                points: profile
                    .points
                    .iter()
                    .map(|p| place.apply_point(*p))
                    .collect(),
            })
            .collect()
    }

    /// The path or rail (of a loft with a center line, that) the kernel was
    /// last given for `feature`, in the design: its lines' ends.
    fn path(&self, feature: FeatureUid, center_line: bool) -> Vec<[f64; 3]> {
        let kernel = self.doc.kernel();
        let paths = if center_line {
            kernel.guide_paths.borrow()
        } else {
            kernel.swept_paths.borrow()
        };
        let place = part_at();
        let path: &Vec<PathCurve> = &paths
            .iter()
            .rev()
            .find(|(made, _)| *made == feature)
            .unwrap_or_else(|| panic!("{feature} was made along no path"))
            .1;
        path.iter()
            .flat_map(|piece| match &piece.curve {
                Curve3::Line { start, end } => [*start, *end],
                other => panic!("not a line: {other:?}"),
            })
            .map(|p| place.apply_point(p))
            .collect()
    }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// The points are those of Frame's `local`, with Frame at `offset`,
/// whichever way round.
fn assert_points(got: &[[f64; 3]], local: &[[f64; 3]], offset: [f64; 3], what: &str) {
    let place = frame_at(offset);
    let want: Vec<[f64; 3]> = local.iter().map(|p| place.apply_point(*p)).collect();
    assert!(
        got.iter().all(|p| want.iter().any(|q| near(*p, *q)))
            && want.iter().all(|q| got.iter().any(|p| near(*p, *q))),
        "{what}: {got:?} against {want:?}"
    );
}

/// The normal is Frame's Z, which its turn about Z leaves the design's.
fn assert_up(normal: Option<[f64; 3]>, what: &str) {
    assert!(
        normal.is_some_and(|n| near(n, [0.0, 0.0, 1.0])),
        "{what}: {normal:?}"
    );
}

const BASE: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [20.0, 0.0, 0.0],
    [20.0, 10.0, 0.0],
    [0.0, 10.0, 0.0],
];
const TOP: [[f64; 3]; 4] = [
    [5.0, 2.0, 40.0],
    [15.0, 2.0, 40.0],
    [15.0, 8.0, 40.0],
    [5.0, 8.0, 40.0],
];
const UP: [[f64; 3]; 2] = [[10.0, 5.0, 0.0], [10.0, 5.0, 40.0]];

/// A 3D sketch on XY: the rectangle `BASE` (c11 to c14), the line `UP`
/// from its middle (c15) and the rectangle `TOP` at its end (c16 to c19).
fn space(doc: &mut Document<MockKernel>) -> FeatureUid {
    let points: Vec<Value> = BASE
        .iter()
        .chain(&UP)
        .chain(&TOP)
        .enumerate()
        .map(|(i, at)| json!({"id": format!("p{}", i + 1), "at": at}))
        .collect();
    let line = |id: u32, start: u32, end: u32| {
        json!({"id": format!("c{id}"), "type": "line",
               "start": format!("p{start}"), "end": format!("p{end}")})
    };
    add(
        doc,
        json!({"type": "spatial_sketch", "support": "xy", "points": points,
               "curves": [
                   line(11, 1, 2), line(12, 2, 3), line(13, 3, 4), line(14, 4, 1),
                   line(15, 5, 6),
                   line(16, 7, 8), line(17, 8, 9), line(18, 9, 10), line(19, 10, 7)]}),
    )
}

/// A sketch on XY: a line of 10 along y at x = 0 (c5) and one at x = 30
/// (c6), and the line along x from the one's start to the other's (c7).
fn flat(doc: &mut Document<MockKernel>) -> FeatureUid {
    add(
        doc,
        json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [0, 10]},
            {"id": "p3", "type": "point", "at": [30, 0]},
            {"id": "p4", "type": "point", "at": [30, 10]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c7", "type": "line", "start": "p1", "end": "p3"}]}),
    )
}

const NEAR_LINE: [[f64; 3]; 2] = [[0.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
const FAR_LINE: [[f64; 3]; 2] = [[30.0, 0.0, 0.0], [30.0, 10.0, 0.0]];
const ACROSS: [[f64; 3]; 2] = [[0.0, 0.0, 0.0], [30.0, 0.0, 0.0]];

#[test]
fn a_sweep_of_profile_curves_starts_where_the_design_shows_them() {
    let mut d = design(space);
    let sketch = d.sketch.to_string();
    let sweep = |surface: bool| {
        json!({"type": "sweep", "surface": surface,
               "profile_curves": [{"sketch": sketch, "curves": ["c11", "c12", "c13", "c14"]}],
               "path": {"spatial_sketch": sketch, "curves": ["c15"]}})
    };
    let (solid, surface) = (d.linked(sweep(false)), d.linked(sweep(true)));
    let solid = add(&mut d.doc, solid);
    let surface = add(&mut d.doc, surface);
    for offset in [PLACED, MOVED] {
        for (feature, what) in [(solid, "solid"), (surface, "surface")] {
            let given = d.given(feature);
            assert_eq!(given.len(), 1, "{what}: {given:?}");
            assert_points(&given[0].points, &BASE, offset, what);
            assert_points(&d.path(feature, false), &UP, offset, what);
        }
        assert_up(d.given(solid)[0].normal, "the profile's plane");
        d.move_frame();
    }
}

#[test]
fn a_loft_of_profile_curves_has_its_sections_where_the_design_shows_them() {
    let mut d = design(space);
    let sketch = d.sketch.to_string();
    let section = |curves: [&str; 4]| json!({"type": "profile_curves", "entries": [{"sketch": sketch, "curves": curves}]});
    let loft = d.linked(json!({"type": "loft",
        "sections": [section(["c11", "c12", "c13", "c14"]), section(["c16", "c17", "c18", "c19"])],
        "centerline": {"spatial_sketch": sketch, "curves": ["c15"]}}));
    let loft = add(&mut d.doc, loft);
    for offset in [PLACED, MOVED] {
        let given = d.given(loft);
        assert_eq!(given.len(), 2, "{given:?}");
        for (section, (local, what)) in given
            .iter()
            .zip([(&BASE, "section 1"), (&TOP, "section 2")])
        {
            assert_points(&section.points, local, offset, what);
            assert_up(section.normal, what);
        }
        assert_points(&d.path(loft, true), &UP, offset, "the center line");
        d.move_frame();
    }
}

/// Two lines from (0, 0) and (20, 0) to an apex at (10, 20) and a line
/// across them at half their height: the loop closes below and above it.
/// The portions kept are the lower ones, by points of the sketch where
/// Frame has it, whatever its occurrence's place.
#[test]
fn portions_to_keep_follow_the_linked_curves() {
    let mut d = design(|doc| {
        add(
            doc,
            json!({"type": "spatial_sketch", "support": "xy",
                   "points": [
                       {"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [20, 0, 0]},
                       {"id": "p3", "at": [10, 20, 0]}, {"id": "p4", "at": [5, 10, 0]},
                       {"id": "p5", "at": [15, 10, 0]}, {"id": "p6", "at": [10, 5, 0]},
                       {"id": "p7", "at": [10, 5, 40]}],
                   "curves": [
                       {"id": "c8", "type": "line", "start": "p1", "end": "p2"},
                       {"id": "c9", "type": "line", "start": "p1", "end": "p3"},
                       {"id": "c10", "type": "line", "start": "p2", "end": "p3"},
                       {"id": "c11", "type": "line", "start": "p4", "end": "p5"},
                       {"id": "c12", "type": "line", "start": "p6", "end": "p7"}]}),
        )
    });
    let sketch = d.sketch.to_string();
    let sweep = d.linked(json!({"type": "sweep",
        "profile_curves": [{"sketch": sketch, "curves": ["c8", "c9", "c10", "c11"],
            "portions": [{"curve": "c9", "at": [2.5, 5, 0]},
                         {"curve": "c10", "at": [17.5, 5, 0]}]}],
        "path": {"spatial_sketch": sketch, "curves": ["c12"]}}));
    let sweep = add(&mut d.doc, sweep);
    let lower = [
        [0.0, 0.0, 0.0],
        [20.0, 0.0, 0.0],
        [15.0, 10.0, 0.0],
        [5.0, 10.0, 0.0],
    ];
    for offset in [PLACED, MOVED] {
        assert_points(&d.given(sweep)[0].points, &lower, offset, "the lower loop");
        d.move_frame();
    }
}

#[test]
fn a_surface_sweep_of_curves_starts_where_the_design_shows_them() {
    let mut d = design(flat);
    let sketch = d.sketch.to_string();
    let sweep = d.linked(json!({"type": "sweep", "surface": true,
        "curves": {"sketch": sketch, "curves": ["c5"]},
        "path": {"sketch": sketch, "curves": ["c7"]}}));
    let sweep = add(&mut d.doc, sweep);
    for offset in [PLACED, MOVED] {
        let given = d.given(sweep);
        assert_eq!(given.len(), 1, "{given:?}");
        assert_points(&given[0].points, &NEAR_LINE, offset, "the swept line");
        assert_points(&d.path(sweep, false), &ACROSS, offset, "the path");
        d.move_frame();
    }
}

#[test]
fn a_surface_loft_of_curves_has_its_sections_and_rail_where_the_design_shows_them() {
    let mut d = design(flat);
    let sketch = d.sketch.to_string();
    let near_line = json!({"type": "curves", "sketch": sketch, "curves": ["c5"]});
    let rails = json!([{"sketch": sketch, "curves": ["c7"]}]);
    let lines = d.linked(json!({"type": "loft", "surface": true, "rails": rails,
        "sections": [near_line, {"type": "curves", "sketch": sketch, "curves": ["c6"]}]}));
    let lines = add(&mut d.doc, lines);
    // To a point of the sketch at the rail's end.
    let to_point = d.linked(json!({"type": "loft", "surface": true, "rails": rails,
        "sections": [near_line, {"type": "point", "point": {"sketch": sketch, "point": "p3"}}]}));
    // The preview's connection lines run between the same sections (the
    // mock's: from its own point for a chain to a point section's).
    let report: Value = serde_json::from_str(
        &d.doc
            .preview(&json!({"cmd": "add_feature", "def": to_point}).to_string())
            .unwrap(),
    )
    .unwrap();
    let tip: [f64; 3] = serde_json::from_value(report["preview_lines"][0][1].clone())
        .unwrap_or_else(|error| panic!("{error}: {report}"));
    assert_points(
        &[part_at().apply_point(tip)],
        &ACROSS[1..],
        PLACED,
        "the preview's tip",
    );
    let to_point = add(&mut d.doc, to_point);
    for offset in [PLACED, MOVED] {
        let given = d.given(lines);
        assert_eq!(given.len(), 2, "{given:?}");
        for (section, (local, what)) in given
            .iter()
            .zip([(&NEAR_LINE, "section 1"), (&FAR_LINE, "section 2")])
        {
            assert_points(&section.points, local, offset, what);
            assert_up(section.normal, what);
        }
        assert_points(&d.path(lines, false), &ACROSS, offset, "the rail");
        let given = d.given(to_point);
        assert_eq!(given.len(), 2, "{given:?}");
        assert_points(&given[0].points, &NEAR_LINE, offset, "the line");
        assert_points(&given[1].points, &ACROSS[1..], offset, "the point");
        d.move_frame();
    }
}

/// A rod of radius 10 along Frame's Z with a sketch on its side: two lines
/// across it at heights 5 and 15 and one up between their starts. A surface
/// loft of Part from line to line along that one, at right angles to the
/// rod at its start: the face is the rod's, in Frame.
#[test]
fn a_perpendicular_end_finds_the_round_face_of_a_linked_sketch() {
    let mut rod = None;
    let mut lines: Vec<String> = Vec::new();
    let mut d = design(|doc| {
        let circle = add(
            doc,
            json!({"type": "sketch", "plane": "xy", "entities": [
                {"id": "p1", "type": "point", "at": [0, 0]},
                {"id": "c2", "type": "circle", "center": "p1", "radius": 10}]}),
        );
        let made = add(
            doc,
            json!({"type": "extrude", "profiles": [{"sketch": circle, "region": "r{c2}"}],
                   "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}),
        );
        rod = Some(made);
        let created = command(
            doc,
            json!({"cmd": "sketch.create",
                   "plane": {"face": format!("{made}:side(c2)"), "body": format!("{made}.b0"),
                             "developed": {}}}),
        );
        let sketch: FeatureUid = serde_json::from_value(created["uid"].clone()).unwrap();
        for (start, end) in [([-3, 5], [3, 5]), ([-3, 15], [3, 15]), ([-3, 5], [-3, 15])] {
            let line = command(
                doc,
                json!({"cmd": "sketch.add_line", "sketch": sketch, "start": start, "end": end}),
            );
            lines.push(
                line["entities"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .find(|id| id.starts_with('c'))
                    .unwrap()
                    .to_owned(),
            );
        }
        sketch
    });
    let sketch = d.sketch.to_string();
    let section = |i: usize| json!({"type": "curves", "sketch": sketch, "curves": [lines[i]]});
    let loft = d.linked(json!({"type": "loft", "surface": true,
        "sections": [section(0), section(1)],
        "rails": [{"sketch": sketch, "curves": [lines[2]]}],
        "start_condition": {"type": "perpendicular", "weight": 1}}));
    let loft = add(&mut d.doc, loft);
    let face = format!(" face {}:side(c2)", rod.unwrap());
    assert!(
        d.doc
            .kernel()
            .specs
            .borrow()
            .iter()
            .any(|spec| spec.starts_with("loft ") && spec.contains(&face)),
        "no loft leaves{face}"
    );
    // On the rod where the design shows it: 10 mm from its axis, at the
    // lines' heights.
    for (section, height) in d.given(loft).iter().zip([5.0, 15.0]) {
        assert_eq!(section.points.len(), 2, "{section:?}");
        for p in &section.points {
            let radius = (p[0] - PLACED[0]).hypot(p[1] - PLACED[1]);
            assert!(
                (radius - 10.0).abs() < 1e-6 && (p[2] - PLACED[2] - height).abs() < 1e-6,
                "{p:?} at height {height}"
            );
        }
    }
}
