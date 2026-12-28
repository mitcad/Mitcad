// SPDX-License-Identifier: MIT
//! The reporter's design of GitHub mitcad/Mitcad#828 (mitcad#2812;
//! `MITCAD_MITCAD_REPORTED`/`github-828`, the report's zip, when it is
//! there): a plunger on a slider with limits of 0 to 40 mm and a rest
//! value of 0 mm, which held where a drag dropped it (an earlier drag left
//! a position for the slide in the design). With Return on Release (the
//! limit's `return_on_release`) the slide follows the drag within its
//! limits and goes back to its rest value when the drag lets go, also to a
//! rest value inside the limits; without it the slide still holds where
//! the drag leaves it.
//!
//! The design is rebuilt with the mock kernel: its slider's two origins are
//! planar faces of extrusions, which the mock resolves. The drag goes along
//! the slide (the joint's frame `b` z axis, in either sense: the one in
//! which the preview's value grows).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model_api::DocumentApi;

/// The first zip of the report's folder, None (and a note) when the private
/// test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("github-828");
    let mut zips: Vec<PathBuf> = std::fs::read_dir(&folder)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .collect();
    zips.sort();
    let zip = zips.into_iter().next();
    if zip.is_none() {
        eprintln!("skipped: no report zip in {}", folder.display());
    }
    zip
}

/// The reporter's design unpacked into `dir`, loaded with the mock kernel,
/// and the design file as it is stored.
///
/// The report was made with the joint's edit open (its log's last model
/// action before the report is the edit's `set_marker`): the edit had rolled
/// the timeline back to just before the joint, and the zip of a report made
/// before mitcad#2853 kept that marker, so the joint is rolled back in the
/// file. The marker goes to where the edit restores it, the end of the
/// timeline, as the reporter had the design outside the edit (a report made
/// now keeps that marker itself, `design_package`'s `marker`).
fn reported(dir: &Path, zip: &Path) -> (Document<MockKernel>, Value) {
    let archive = mitcad_zip::Archive::open(zip).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name.ends_with(".mitcad"))
        .unwrap_or_else(|| panic!("no design in {}", zip.display()));
    let bytes = archive.read(entry).unwrap();
    let stored: Value = serde_json::from_slice(&bytes).unwrap();
    let design = dir.join("design.mitcad");
    std::fs::write(&design, &bytes).unwrap();
    let mut doc = Document::load_design(&design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    doc.recompute();
    let features = stored["features"].as_array().map_or(0, Vec::len);
    if doc.marker() < features {
        doc.set_marker(features)
            .unwrap_or_else(|e| panic!("the marker to the end: {e}"));
    }
    assert_eq!(doc.marker(), features, "every feature computed");
    (doc, stored)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn assert_close(what: &str, value: f64, wanted: f64, tolerance: f64) {
    assert!(
        (value - wanted).abs() <= tolerance,
        "{what}: {value} instead of {wanted}"
    );
}

/// The design's slider, the occurrence it moves and where to drag it.
struct Slide {
    doc: Document<MockKernel>,
    joint: String,
    moving: OccurrenceUid,
    /// Along the slide, the sense in which its value grows.
    along: [f64; 3],
}

impl Slide {
    fn joint(&self) -> Value {
        query(&self.doc, json!({"query": "joints"}))["joints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["uid"] == self.joint)
            .unwrap()
            .clone()
    }

    /// The slide's value at the marker.
    fn value(&self) -> f64 {
        let joint = self.joint();
        assert_eq!(joint["solved"], true, "{joint}");
        joint["values"]["tz"].as_f64().unwrap()
    }

    fn def(&self) -> Value {
        query(&self.doc, json!({"query": "feature", "uid": self.joint}))["def"].clone()
    }

    /// The moving occurrence's origin now, and that point moved along the
    /// slide by `value` less the slide's value now.
    fn grab_and_target(&self, value: f64) -> ([f64; 3], [f64; 3]) {
        let grab = self.doc.placement(self.moving).unwrap().translation;
        let by = value - self.value();
        let target = std::array::from_fn(|i| grab[i] + self.along[i] * by);
        (grab, target)
    }

    /// Where a drag that would take the slide to `value` puts it in the
    /// preview (`joint_drag`: changes nothing).
    fn preview(&self, value: f64) -> f64 {
        let (grab, target) = self.grab_and_target(value);
        let answer = query(
            &self.doc,
            json!({"query": "joint_drag", "occurrence": self.moving.to_string(),
                   "point": grab, "target": target}),
        );
        answer["values"][&self.joint]["tz"]
            .as_f64()
            .unwrap_or_else(|| panic!("no slide value in {answer}"))
    }

    /// Drags toward `value` and lets go.
    fn drag(&mut self, value: f64) -> Value {
        let (grab, target) = self.grab_and_target(value);
        run(
            &mut self.doc,
            json!({"cmd": "drag_occurrence", "occurrence": self.moving.to_string(),
                   "point": grab, "target": target}),
        )
    }

    fn edit(&mut self, edit: impl FnOnce(&mut Value)) {
        let mut def = self.def();
        edit(&mut def);
        let result = run(
            &mut self.doc,
            json!({"cmd": "edit_feature", "uid": self.joint, "def": def}),
        );
        assert_eq!(result["error"], Value::Null, "{result}");
    }
}

/// The design's slider: its joint, the side's occurrence that is not
/// grounded, and the sense of the slide.
fn slide(doc: Document<MockKernel>, stored: &Value) -> Slide {
    let feature = stored["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "joint" && f["kind"] == "slider")
        .expect("a slider in the design")
        .clone();
    let grounded = |uid: &str| {
        stored["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["uid"] == uid && o["grounded"] == true)
    };
    let moving = ["a", "b"]
        .into_iter()
        .filter_map(|side| feature[side]["occurrence"].as_str())
        .find(|uid| !grounded(uid))
        .expect("a side that moves")
        .parse()
        .unwrap();
    let mut slide = Slide {
        doc,
        joint: feature["uid"].as_str().unwrap().to_owned(),
        moving,
        along: [0.0; 3],
    };
    let joint = slide.joint();
    assert_eq!(joint["solved"], true, "{joint}");
    let z: Vec<f64> = joint["frames"]["b"]["z_axis"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    slide.along = [z[0], z[1], z[2]];
    if (slide.preview(25.0) - 25.0).abs() > 1e-3 {
        slide.along = [-z[0], -z[1], -z[2]];
    }
    assert_close(
        "the preview follows the drag",
        slide.preview(25.0),
        25.0,
        1e-3,
    );
    slide
}

#[test]
fn the_reported_plunger_returns_to_its_rest_value_when_released() {
    let Some(zip) = report_zip() else {
        return;
    };
    let dir = unique_temp_dir("2812-reported");
    let (doc, stored) = reported(&dir, &zip);
    let mut s = slide(doc, &stored);
    let uid = s.joint.clone();

    // As reported: the slide holds where the last drag left it, and a drag
    // keeps where it leaves it.
    s.drag(20.0);
    assert_close("held without the option", s.value(), 20.0, 1e-3);

    // Return on Release: dropped anywhere within 0 to 40 mm, and at the
    // upper limit, the plunger goes back to 0 mm (the position the drags
    // left is taken away by the first one).
    s.edit(|def| def["limits"]["tz"]["return_on_release"] = json!(true));
    assert_close("still held until a drag", s.value(), 20.0, 1e-3);
    for to in [5.0, 25.0, 39.0, 40.0] {
        assert_close(&format!("preview to {to}"), s.preview(to), to, 1e-3);
        let answer = s.drag(to);
        assert_close(&format!("released at {to}"), s.value(), 0.0, 1e-9);
        let said = answer["values"][&uid]["tz"].as_f64().unwrap();
        assert_close(&format!("answer after {to}"), said, 0.0, 1e-12);
        assert!(s.def().get("position").is_none(), "{}", s.def());
    }

    // A rest value inside the limits: back at 10 mm.
    s.edit(|def| def["limits"]["tz"]["rest"] = json!(10.0));
    assert_close("at the new rest value", s.value(), 10.0, 1e-9);
    for to in [30.0, 2.0] {
        s.drag(to);
        assert_close(&format!("released at {to} to 10"), s.value(), 10.0, 1e-9);
    }

    // The option off: the drag keeps where it leaves the plunger.
    s.edit(|def| def["limits"]["tz"]["return_on_release"] = json!(false));
    s.drag(30.0);
    assert_close("held again", s.value(), 30.0, 1e-3);
    remove_temp(&dir);
}
