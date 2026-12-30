// SPDX-License-Identifier: MIT
//! Curves of a linked sketch as a profile (mitcad#7079) with the mock
//! kernel: a sweep of Part takes its profile from the sketch of Frame that
//! its path runs along, linked in `datum_links`. Both components are moved
//! and turned; what the kernel is given lies where the design shows the
//! sketch, beside the path, also after Frame's occurrence moves; and a loft
//! finds the round face a linked sketch's curves lie on. The other fields:
//! `swept_curves_7076_tests`.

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
