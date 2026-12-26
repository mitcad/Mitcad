// SPDX-License-Identifier: MIT
//! A parameter that saved Positions set, renamed (mitcad#6737): by
//! `rename_parameter` and by a value slot's `name = expression`. Every
//! Position that sets it keeps its value under the new name in the rename's
//! undo step, so that the projections made in the Positions stay and the
//! Positions can still be shown.

use serde_json::{Value, json};

use super::{Carriage, assert_near, carriage, query, shifted, warnings};
use mitcad_model::FeatureStatus;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::joints::Motion;

/// The carriage 30 mm past a circle's diameter, a dimension's own
/// parameter: 20 mm in the design, 10 mm in the Position Low and 60 mm in
/// High. The chassis's sketch sees the carriage as the design is
/// (projection 0), in Low (1) and in High (2).
struct Renamed {
    rig: Carriage,
    /// `sketch.set_dimension` of the diameter, without its value.
    dimension: Value,
    /// The parameter's automatic name.
    automatic: String,
}

fn renamed() -> Renamed {
    let mut rig = carriage();
    let sketch = rig.doc.add_sketch(SketchPlane::Xy).unwrap().uid.to_string();
    let circle = rig.run(json!({"cmd": "sketch.add_circle", "sketch": sketch,
                                "center": [0, 0], "diameter": 10}));
    let automatic = circle["parameters"][0].as_str().unwrap().to_owned();
    let dimension = json!({"cmd": "sketch.set_dimension", "sketch": sketch,
                           "dimension": circle["dimensions"][0]});
    let Some(FeatureDef::Joint(joint)) = rig.doc.feature(rig.slide).map(|f| &f.def) else {
        panic!("the slide is a joint");
    };
    let travel = rig.doc.parameters().name(joint.position[&Motion::Tx]);
    rig.run(json!({"cmd": "set_parameter", "name": travel,
                   "expression": format!("{automatic} + 30 mm")}));
    for (name, diameter) in [("Low", "10 mm"), ("High", "60 mm")] {
        rig.run(json!({"cmd": "set_parameter", "name": automatic, "expression": diameter}));
        let position = rig.run(json!({"cmd": "capture_assembly_position", "name": name,
                                      "parameters": [automatic]}));
        assert_eq!(position["joints"], json!([]), "the slide follows it");
    }
    rig.run(json!({"cmd": "set_parameter", "name": automatic, "expression": "20 mm"}));
    rig.project(None);
    rig.project(Some("Low"));
    rig.project(Some("High"));
    let made = Renamed {
        rig,
        dimension,
        automatic,
    };
    made.assert_kept(&made.automatic, 50.0);
    made
}

impl Renamed {
    /// Both Positions set the parameter by `name` to the values they took,
    /// the design's carriage is at `design`, and the projections are where
    /// the design and the Positions put it, with no warning of a Position.
    #[track_caller]
    fn assert_kept(&self, name: &str, design: f64) {
        let rig = &self.rig;
        let listed = query(&rig.doc, json!({"query": "assembly_positions"}));
        for (i, value) in [10.0, 60.0].into_iter().enumerate() {
            assert_eq!(
                listed["positions"][i]["parameters"],
                json!([{"name": name, "value": value}])
            );
        }
        assert!(
            (rig.carriage_x() - design).abs() < 1e-9,
            "the design's carriage at {}, not {design}",
            rig.carriage_x()
        );
        assert_eq!(rig.doc.status(rig.sketch), Some(&FeatureStatus::Ok));
        let said = warnings(&rig.doc, rig.sketch);
        assert!(!said.contains("position"), "{said}");
        let at = rig.points(0);
        assert_near(&rig.points(1), &shifted(&at, 40.0 - design), "in Low");
        assert_near(&rig.points(2), &shifted(&at, 90.0 - design), "in High");
    }

    /// Show Position puts the design's carriage where each Position has it;
    /// undone again.
    #[track_caller]
    fn assert_shown(&mut self, name: &str, design: f64) {
        for (position, x) in [("Low", 40.0), ("High", 90.0)] {
            self.rig
                .run(json!({"cmd": "show_assembly_position", "position": position}));
            self.assert_kept(name, x);
            self.rig.doc.undo().unwrap();
        }
        self.assert_kept(name, design);
    }
}

/// `rename_parameter`: one undo step that recomputes nothing, as its undo
/// and redo do; the Positions name the parameter as the design does.
#[test]
fn a_renamed_parameter_stays_in_the_positions() {
    let mut made = renamed();
    let automatic = made.automatic.clone();
    let recomputes = made.rig.doc.recompute_count();
    let versions = made.rig.doc.versions();
    let depth = made.rig.doc.undo_depth();
    made.rig
        .run(json!({"cmd": "rename_parameter", "name": automatic, "new_name": "travel"}));
    assert_eq!(made.rig.doc.undo_depth(), depth + 1);
    made.assert_kept("travel", 50.0);
    let label = format!("Rename {automatic} to travel");
    assert_eq!(made.rig.doc.undo().as_deref(), Some(label.as_str()));
    made.assert_kept(&automatic, 50.0);
    assert_eq!(made.rig.doc.redo().as_deref(), Some(label.as_str()));
    made.assert_kept("travel", 50.0);
    assert_eq!(made.rig.doc.recompute_count(), recomputes);
    assert_eq!(made.rig.doc.versions(), versions);
    made.assert_shown("travel", 50.0);
}

/// A value slot's `name = expression` renames the parameter and gives the
/// design another value: the design's carriage moves, the Positions keep
/// theirs, and undo brings the old name back in them too.
#[test]
fn a_parameter_a_value_slot_renames_stays_in_the_positions() {
    let mut made = renamed();
    let automatic = made.automatic.clone();
    let depth = made.rig.doc.undo_depth();
    let mut set = made.dimension.clone();
    set["value"] = json!("reach = 25 mm");
    made.rig.run(set);
    assert_eq!(made.rig.doc.undo_depth(), depth + 1);
    made.assert_kept("reach", 55.0);
    made.assert_shown("reach", 55.0);
    made.rig.doc.undo().unwrap();
    assert_eq!(made.rig.doc.undo_depth(), depth);
    made.assert_kept(&automatic, 50.0);
    made.assert_shown(&automatic, 50.0);
}
