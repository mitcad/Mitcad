// SPDX-License-Identifier: MIT
//! Curves of another component's sketch swept where the design shows them
//! (mitcad#7076), with the mock kernel. A sweep of the design whose path
//! runs along a sketch of a component placed elsewhere may sweep curves,
//! areas bound by curves or profiles of the same sketch: they lie where the
//! path's link shows the sketch, as the path does. So do the sections of a
//! loft with a rail or a center line on the sketch, and the curves of a
//! surface extrusion beside linked profiles of the same sketch.
//!
//! Each feature is made twice: in the sketch's own component, without a
//! link, and in the design through the component's occurrence. What the
//! kernel is given for the second is what it is given for the first, moved
//! by the occurrence's placement: 200 mm along X, then also turned.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::profile::SketchFrame;
use mitcad_model::sketch::project::transform_curve;
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// Adds a feature that is made without a failure; its uid.
fn add(doc: &mut Document<MockKernel>, def: &Value) -> FeatureUid {
    let reply = run(doc, json!({"cmd": "add_feature", "def": def}));
    let uid = reply["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{def}");
    uid
}

/// A feature of the sketch's own component, and the sketch the same feature
/// of the design links in its `datum_links`; None: its profile has a link of
/// its own.
struct Case {
    what: &'static str,
    def: Value,
    linked: Option<FeatureUid>,
}

struct Rig {
    doc: Document<MockKernel>,
    /// Where the design shows the component of the sketches.
    placed: OccurrenceUid,
    /// Its planar sketch on XY: a line of 40 mm along Y, two lines of 10 mm
    /// along X from its ends, a circle and a line across it.
    flat: FeatureUid,
    run: String,
    across: [String; 2],
    circle: String,
    chord: String,
    /// A square of the planar sketch.
    square: String,
    /// Its 3D sketch: the line c3 of 40 mm up along Z, and in its sketch
    /// plane the line c6 and the square c11 to c14.
    space: FeatureUid,
    space_square: String,
}

const LOOP: [&str; 4] = ["c11", "c12", "c13", "c14"];

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, placed) = doc
        .create_component(
            Some("Frame"),
            Transform::translation([200.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let flat = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let mut line = |start: [i32; 2], end: [i32; 2]| -> String {
        let made = run(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": flat.to_string(),
                   "start": start, "end": end}),
        );
        made["made"][0].as_str().expect("the line").to_owned()
    };
    let along = line([0, 0], [0, 40]);
    let across = [line([0, 0], [10, 0]), line([0, 40], [10, 40])];
    let chord = line([90, 0], [110, 0]);
    let circle = doc.add_circle(flat, [100.0, 0.0], &num(20.0)).unwrap();
    let square = doc
        .add_rectangle(flat, [50.0, 50.0], &num(10.0), &num(10.0))
        .unwrap()
        .region
        .to_string();
    let space = add(
        &mut doc,
        &json!({"type": "spatial_sketch", "support": "xy",
                "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [0, 0, 40]},
                           {"id": "p4", "at": [5, 0, 0]}, {"id": "p5", "at": [5, 10, 0]},
                           {"id": "p7", "at": [20, 0, 0]}, {"id": "p8", "at": [30, 0, 0]},
                           {"id": "p9", "at": [30, 10, 0]}, {"id": "p10", "at": [20, 10, 0]}],
                "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                           {"id": "c6", "type": "line", "start": "p4", "end": "p5"},
                           {"id": "c11", "type": "line", "start": "p7", "end": "p8"},
                           {"id": "c12", "type": "line", "start": "p8", "end": "p9"},
                           {"id": "c13", "type": "line", "start": "p9", "end": "p10"},
                           {"id": "c14", "type": "line", "start": "p10", "end": "p7"}]}),
    );
    let regions = &doc.sketch_output(space).expect("its regions").regions;
    assert_eq!(regions.len(), 1);
    let space_square = regions[0].key.to_string();
    Rig {
        doc,
        placed,
        flat,
        run: along,
        across,
        circle: circle.curves[0].curve_name(),
        chord,
        square,
        space,
        space_square,
    }
}

impl Rig {
    /// A sweep of `fields` along the line of `sketch`.
    fn sweep(&self, sketch: FeatureUid, fields: Value) -> Value {
        let mut def = json!({"type": "sweep", "operation": "new_body"});
        def["path"] = if sketch == self.space {
            json!({"spatial_sketch": sketch.to_string(), "curves": ["c3"]})
        } else {
            json!({"sketch": sketch.to_string(), "curves": [self.run]})
        };
        for (key, value) in fields.as_object().unwrap() {
            def[key] = value.clone();
        }
        def
    }

    /// Sweeps along a line of each sketch, of curves of the same one.
    fn sweeps(&self) -> Vec<Case> {
        let (flat, space) = (self.flat.to_string(), self.space.to_string());
        let case = |what, sketch, fields| Case {
            what,
            def: self.sweep(sketch, fields),
            linked: Some(sketch),
        };
        vec![
            case(
                "a surface sweep of a planar sketch's curve",
                self.flat,
                json!({"surface": true,
                       "curves": {"sketch": flat, "curves": [self.across[0]]}}),
            ),
            case(
                "a surface sweep of a 3D sketch's curve",
                self.space,
                json!({"surface": true, "curves": {"sketch": space, "curves": ["c6"]}}),
            ),
            // The half of the circle above the line across it: the point
            // that chooses it moves with the curves.
            case(
                "a surface sweep of a loop cut at its joins",
                self.flat,
                json!({"surface": true, "profile_curves": [
                    {"sketch": flat, "curves": [self.circle, self.chord],
                     "portions": [{"curve": self.circle, "at": [100, 10, 0]}]}]}),
            ),
            case(
                "a sweep of the area curves bound",
                self.space,
                json!({"profile_curves": [{"sketch": space, "curves": LOOP}]}),
            ),
            case(
                "a sweep of a profile without a link of its own",
                self.space,
                json!({"profiles": [{"sketch": space, "region": self.space_square}]}),
            ),
            case(
                "a surface sweep of such a profile and a curve",
                self.space,
                json!({"surface": true,
                       "profiles": [{"sketch": space, "region": self.space_square}],
                       "curves": {"sketch": space, "curves": ["c6"]}}),
            ),
        ]
    }

    /// Lofts along a line of each sketch through sections of the same one,
    /// and surface extrusions of a profile and a curve of one sketch.
    fn lofts_and_extrusions(&self) -> Vec<Case> {
        let (flat, space) = (self.flat.to_string(), self.space.to_string());
        let section = |curve: &String| json!({"type": "curves", "sketch": flat, "curves": [curve]});
        vec![
            Case {
                what: "a surface loft of curves with a rail",
                def: json!({"type": "loft", "surface": true, "operation": "new_body",
                            "sections": [section(&self.across[0]), section(&self.across[1])],
                            "rails": [{"sketch": flat, "curves": [self.run]}]}),
                linked: Some(self.flat),
            },
            Case {
                what: "a loft of the area curves bound to a point",
                def: json!({"type": "loft", "operation": "new_body", "sections": [
                                {"type": "profile_curves",
                                 "entries": [{"sketch": space, "curves": LOOP}]},
                                {"type": "point", "point": {"sketch": space, "point": "p2"}}],
                            "centerline": {"spatial_sketch": space, "curves": ["c3"]}}),
                linked: Some(self.space),
            },
            Case {
                what: "a surface extrusion of a planar sketch's profile and curve",
                def: json!({"type": "extrude", "surface": true, "operation": "new_body",
                            "profiles": [{"sketch": flat, "region": self.square}],
                            "curves": {"sketch": flat, "curves": [self.across[0]]},
                            "extent": {"type": "distance", "distance": 5}}),
                linked: None,
            },
            // The line c3 stands up from the sketch plane.
            Case {
                what: "a surface extrusion of a 3D sketch's curve in space",
                def: json!({"type": "extrude", "surface": true, "operation": "new_body",
                            "profiles": [{"sketch": space, "region": self.space_square}],
                            "curves": {"sketch": space, "curves": ["c3"]},
                            "direction": [1, 0, 1],
                            "extent": {"type": "distance", "distance": 5}}),
                linked: None,
            },
        ]
    }

    /// Makes each case in the component and in the design and compares them,
    /// also after the component's occurrence is turned.
    fn check(&mut self, cases: Vec<Case>) {
        let frame = self
            .doc
            .assembly()
            .occurrence(self.placed)
            .unwrap()
            .component;
        let link = json!({"source": self.placed.to_string()});
        let mut made = Vec::new();
        for case in cases {
            self.doc.activate_component(frame).unwrap();
            let own = add(&mut self.doc, &case.def);
            self.doc.activate_component(ComponentUid::ROOT).unwrap();
            let mut def = case.def;
            match case.linked {
                Some(sketch) => def["datum_links"] = json!({sketch.to_string(): link}),
                None => def["profiles"][0]["link"] = link.clone(),
            }
            made.push((case.what, own, add(&mut self.doc, &def)));
        }
        let turned = Transform::translation([200.0, 30.0, 5.0])
            .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap());
        for place in [Transform::translation([200.0, 0.0, 0.0]), turned] {
            self.doc
                .set_occurrence_transform(self.placed, place, false)
                .unwrap();
            for (what, own, linked) in &made {
                assert_eq!(self.doc.status(*linked), Some(&FeatureStatus::Ok), "{what}");
                let own = Given::to(&self.doc, *own).moved(&place);
                Given::to(&self.doc, *linked).assert_same(&own, what);
            }
        }
    }
}

/// What the kernel was last given for a feature.
#[derive(Debug)]
struct Given {
    path: Vec<Curve3>,
    chains: Vec<Vec<Curve3>>,
    frame: Option<SketchFrame>,
}

impl Given {
    fn to(doc: &Document<MockKernel>, feature: FeatureUid) -> Self {
        fn last<T: Clone>(all: &[(FeatureUid, T)], feature: FeatureUid) -> Option<T> {
            let of = all.iter().rev().find(|(made, _)| *made == feature)?;
            Some(of.1.clone())
        }
        let kernel = doc.kernel();
        let path = last(&kernel.swept_paths.borrow(), feature).unwrap_or_default();
        let chains = last(&kernel.swept_chains.borrow(), feature).unwrap_or_default();
        let frame = last(&kernel.swept_frames.borrow(), feature);
        assert!(
            !chains.is_empty() || frame.is_some(),
            "{feature} swept nothing"
        );
        Self {
            path: path.into_iter().map(|p| p.curve).collect(),
            chains: chains
                .into_iter()
                .map(|chain| chain.into_iter().map(|p| p.curve).collect())
                .collect(),
            frame,
        }
    }

    fn moved(&self, place: &Transform) -> Self {
        let moved = |curves: &Vec<Curve3>| -> Vec<Curve3> {
            curves.iter().map(|c| transform_curve(place, c)).collect()
        };
        Self {
            path: moved(&self.path),
            chains: self.chains.iter().map(moved).collect(),
            frame: self.frame.as_ref().map(|f| place.apply_frame(f)),
        }
    }

    fn assert_same(&self, other: &Self, what: &str) {
        let said = || format!("{what}: {self:?}, expected {other:?}");
        let same = |a: &[Curve3], b: &[Curve3]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_curve(a, b))
        };
        assert!(same(&self.path, &other.path), "{}", said());
        assert_eq!(self.chains.len(), other.chains.len(), "{}", said());
        for (a, b) in self.chains.iter().zip(&other.chains) {
            assert!(same(a, b), "{}", said());
        }
        match (&self.frame, &other.frame) {
            (None, None) => {}
            (Some(a), Some(b)) => assert!(
                close(&a.origin, &b.origin)
                    && close(&a.x_axis, &b.x_axis)
                    && close(&a.y_axis, &b.y_axis),
                "{}",
                said()
            ),
            _ => panic!("{}", said()),
        }
    }
}

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// Whether two lines, circles or arcs are the same.
fn same_curve(a: &Curve3, b: &Curve3) -> bool {
    match (a, b) {
        (Curve3::Line { start: a1, end: a2 }, Curve3::Line { start: b1, end: b2 }) => {
            close(a1, b1) && close(a2, b2)
        }
        (
            Curve3::Conic {
                center: c1,
                normal: n1,
                x_axis: x1,
                major: r1,
                start: s1,
                end: e1,
                ..
            },
            Curve3::Conic {
                center: c2,
                normal: n2,
                x_axis: x2,
                major: r2,
                start: s2,
                end: e2,
                ..
            },
        ) => {
            close(c1, c2)
                && close(n1, n2)
                && close(x1, x2)
                && close(&[*r1, *s1, *e1], &[*r2, *s2, *e2])
        }
        _ => false,
    }
}

#[test]
fn a_sweep_s_curves_of_a_linked_sketch_are_swept_where_the_design_shows_them() {
    let mut rig = rig();
    let cases = rig.sweeps();
    // The reported case in numbers: the component 200 mm along X, its line
    // from the origin swept from there.
    let mut def = cases[0].def.clone();
    def["datum_links"] = json!({rig.flat.to_string(): {"source": rig.placed.to_string()}});
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let sweep = add(&mut rig.doc, &def);
    let given = Given::to(&rig.doc, sweep);
    let line = |start, end| Curve3::Line { start, end };
    let expected = Given {
        path: vec![line([200.0, 0.0, 0.0], [200.0, 40.0, 0.0])],
        chains: vec![vec![line([200.0, 0.0, 0.0], [210.0, 0.0, 0.0])]],
        frame: None,
    };
    given.assert_same(&expected, "200 mm along X");
    rig.check(cases);
}

#[test]
fn a_loft_s_sections_and_an_extrusion_s_curves_of_a_linked_sketch_lie_there_too() {
    let mut rig = rig();
    let cases = rig.lofts_and_extrusions();
    // The point section, which the kernel is given by its coordinates.
    let mut def = cases[1].def.clone();
    def["datum_links"] = json!({rig.space.to_string(): {"source": rig.placed.to_string()}});
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let loft = add(&mut rig.doc, &def);
    let specs = rig.doc.kernel().specs.borrow().clone();
    let asked = specs
        .iter()
        .rfind(|s| s.starts_with(&format!("loft {loft} ")))
        .expect("the loft");
    assert!(asked.contains("point [200.0, 0.0, 40.0]"), "{asked}");
    rig.check(cases);
}
