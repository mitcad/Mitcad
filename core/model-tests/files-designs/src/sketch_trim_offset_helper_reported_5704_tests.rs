// SPDX-License-Identifier: MIT
//! The reporter's design of cloud report #2190 (mitcad#5704;
//! `MITCAD_MITCAD_REPORTED`/`cloud-2190`, the report's zip with content id
//! `b7019642`, when it is there): its one sketch has a circle of 10 mm
//! across about the fixed origin, its 5 mm offset outward (a circle of
//! 20 mm across, its helper line level on the right from the inner circle
//! to the outer one) and two level lines mirrored about the x axis, 5 mm
//! apart, from the outer circle to the y axis. Trim of the inner circle's
//! short piece between the helper and the lower line removed most of the
//! circle and turned the helper to the left: the trimmed arc ended at the
//! helper's inner end, and the solve's start put that end across the arc's
//! middle. Now Trim removes only the 30° picked, below and above the
//! helper; the arc keeps the rest, the helper stays on the right, the
//! offset stays live at 10 mm radius about the same centre, the lines stay
//! at y = ±2.5 mm; solving again and reopening keep it, undo brings the
//! circle back and redo cuts it again. Break at the same places keeps both
//! pieces with their ends in place.

use std::f64::consts::{PI, TAU};
use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The design's sketch, its inner and outer circles, the offset's helper
/// line with its ends on them, and the level lines' points.
const SKETCH: &str = "F1";
const INNER: &str = "c2";
const OUTER: &str = "c3";
const HELPER: &str = "c6";
const HELPER_INNER: &str = "p4";
const HELPER_OUTER: &str = "p5";
const UPPER_POINTS: [&str; 2] = ["p8", "p9"];
const LOWER_POINTS: [&str; 2] = ["p13", "p14"];
const RADIUS: f64 = 5.0;
const OUTER_RADIUS: f64 = 10.0;
const HEIGHT: f64 = 2.5;
/// How near (millimetres) a solved place is to where it belongs.
const NEAR: f64 = 1e-6;

/// The report's zip: the one in the report's folder whose note gives its
/// SHA-256 starting with the content id, else the folder's only zip; None,
/// and a note, when the private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-2190");
    let mut zips: Vec<PathBuf> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .collect();
    zips.sort();
    let by_id = zips.iter().find(|zip| {
        let mut note = zip.as_os_str().to_owned();
        note.push(".md");
        std::fs::read_to_string(PathBuf::from(note))
            .is_ok_and(|text| text.contains("SHA-256 b7019642"))
    });
    let zip = by_id
        .cloned()
        .or_else(|| (zips.len() == 1).then(|| zips[0].clone()));
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

/// The reporter's design loaded with the mock kernel.
fn reported() -> Option<Document<MockKernel>> {
    let zip = report_zip()?;
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name.ends_with(".mitcad"))
        .unwrap_or_else(|| panic!("no design in {}", zip.display()));
    let text = String::from_utf8(archive.read(entry).unwrap()).unwrap();
    let mut doc = Document::from_json(&text, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", zip.display()));
    doc.recompute();
    Some(doc)
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": SKETCH}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn xy(v: &Value) -> [f64; 2] {
    [
        v[0].as_f64().unwrap_or_else(|| panic!("not a place: {v}")),
        v[1].as_f64().unwrap_or_else(|| panic!("not a place: {v}")),
    ]
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    xy(&entity(s, id)["at"])
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn solves(s: &Value, what: &str) {
    assert!(s["error"].is_null(), "{what}: {s}");
    assert_eq!(s["solved"], true, "{what}: {s}");
    assert!(
        s["conflicts"].as_array().is_none_or(|c| c.is_empty()),
        "{what}: {s}"
    );
}

/// The inner circle's crossing with the level line `y` above the centre,
/// on its right.
fn crossing(y: f64) -> [f64; 2] {
    [(RADIUS * RADIUS - y * y).sqrt(), y]
}

/// A place on the inner circle at `degrees`.
fn on_circle(degrees: f64) -> [f64; 2] {
    let t = degrees.to_radians();
    [RADIUS * t.cos(), RADIUS * t.sin()]
}

/// The arc `id` as solved: its start, its end, the angle it starts at and
/// how far it turns counter-clockwise; on the inner circle.
fn arc(s: &Value, id: &str, what: &str) -> ([f64; 2], [f64; 2], f64, f64) {
    let e = entity(s, id);
    assert_eq!(e["type"], "arc", "{what}: {e}");
    let g = &e["geometry"];
    assert!(dist(xy(&g["center"]), [0.0, 0.0]) <= NEAR, "{what}: {g}");
    assert!((number(&g["radius"]) - RADIUS).abs() <= NEAR, "{what}: {g}");
    let from = number(&g["start_angle"]);
    let span = (number(&g["end_angle"]) - from).rem_euclid(TAU);
    (xy(&g["start"]), xy(&g["end"]), from, span)
}

/// Whether the arc from the angle `from` turning `span` passes `angle`.
fn passes(from: f64, span: f64, angle: f64) -> bool {
    (angle - from).rem_euclid(TAU) < span
}

/// Everything but the inner circle as the design has it: the offset live,
/// its outer circle 10 mm about the origin, the helper level on the right
/// from the inner circle to the outer one, the level lines at y = ±2.5 mm.
fn check_rest(s: &Value, what: &str) {
    solves(s, what);
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 1, "{what}: {s}");
    assert_eq!(offsets[0]["curves"], json!([INNER]), "{what}: {s}");
    assert_eq!(offsets[0]["results"], json!([OUTER]), "{what}: {s}");
    assert_eq!(offsets[0]["helpers"], json!([HELPER]), "{what}: {s}");
    let outer = entity(s, OUTER);
    assert_eq!(outer["type"], "circle", "{what}: {outer}");
    let g = &outer["geometry"];
    assert!(dist(xy(&g["center"]), [0.0, 0.0]) <= NEAR, "{what}: {g}");
    assert!(
        (number(&g["radius"]) - OUTER_RADIUS).abs() <= NEAR,
        "{what}: {g}"
    );
    let inner_end = at(s, HELPER_INNER);
    let outer_end = at(s, HELPER_OUTER);
    assert!(
        dist(inner_end, [RADIUS, 0.0]) <= NEAR,
        "{what}: the helper's inner end at {inner_end:?}"
    );
    assert!(
        dist(outer_end, [OUTER_RADIUS, 0.0]) <= NEAR,
        "{what}: the helper's outer end at {outer_end:?}"
    );
    for (points, y) in [(UPPER_POINTS, HEIGHT), (LOWER_POINTS, -HEIGHT)] {
        for p in points {
            let place = at(s, p);
            assert!((place[1] - y).abs() <= NEAR, "{what}: {p} at {place:?}");
        }
    }
}

/// The inner circle after a trim of the 30° piece `below` the helper or
/// above it: an arc from the helper round the top and the left to the
/// level line (below), or from the level line round to the helper.
fn check_trimmed(s: &Value, below: bool, what: &str) {
    check_rest(s, what);
    let e = entity(s, INNER);
    let (cut, start, end) = if below {
        (-15.0f64, [RADIUS, 0.0], crossing(-HEIGHT))
    } else {
        (15.0f64, crossing(HEIGHT), [RADIUS, 0.0])
    };
    let joint = if below { &e["start"] } else { &e["end"] };
    assert_eq!(joint, HELPER_INNER, "{what}: {e}");
    let (a, b, from, span) = arc(s, INNER, what);
    assert!(dist(a, start) <= NEAR, "{what}: the arc starts at {a:?}");
    assert!(dist(b, end) <= NEAR, "{what}: the arc ends at {b:?}");
    assert!(
        (span - 11.0 * PI / 6.0).abs() <= 1e-6,
        "{what}: the arc turns {span}"
    );
    for angle in [PI / 2.0, PI, 1.5 * PI] {
        assert!(passes(from, span, angle), "{what}: the arc misses {angle}");
    }
    assert!(
        !passes(from, span, cut.to_radians()),
        "{what}: the picked piece stays"
    );
}

#[test]
fn trim_of_the_reported_piece_removes_only_it_through_undo_redo_and_reopen() {
    for below in [true, false] {
        let Some(mut d) = reported() else {
            return;
        };
        let before = sketch(&d);
        check_rest(&before, "before");
        assert_eq!(entity(&before, INNER)["type"], "circle", "{before}");
        let constraints = before["constraints"].as_array().unwrap().len();
        let pick = on_circle(if below { -15.0 } else { 15.0 });

        command(
            &mut d,
            json!({"cmd": "sketch.trim", "sketch": SKETCH, "curve": INNER, "at": pick}),
        );
        let trimmed = sketch(&d);
        check_trimmed(&trimmed, below, "trimmed");

        // Solved again and opened again: the same.
        d.recompute();
        check_trimmed(&sketch(&d), below, "solved again");
        let mut opened = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        check_trimmed(&sketch(&opened), below, "opened again");

        // One undo brings the circle back as it was; redo cuts it again.
        command(&mut d, json!({"cmd": "undo"}));
        let undone = sketch(&d);
        check_rest(&undone, "undone");
        assert_eq!(entity(&undone, INNER)["type"], "circle", "{undone}");
        assert_eq!(
            undone["constraints"].as_array().unwrap().len(),
            constraints,
            "{undone}"
        );
        command(&mut d, json!({"cmd": "redo"}));
        check_trimmed(&sketch(&d), below, "redone");
    }
}

#[test]
fn break_at_the_reported_places_keeps_both_pieces_in_place() {
    for below in [true, false] {
        let Some(mut d) = reported() else {
            return;
        };
        let pick = on_circle(if below { -15.0 } else { 15.0 });
        let result = command(
            &mut d,
            json!({"cmd": "sketch.break", "sketch": SKETCH, "curve": INNER, "at": pick}),
        );
        let made: Vec<String> = result["made"]
            .as_array()
            .unwrap_or_else(|| panic!("{result}"))
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(made.len(), 2, "{result}");
        assert_eq!(made[0], INNER, "{result}");
        let s = sketch(&d);
        check_rest(&s, "broken");
        // The rest from the cut after the pick round to the one before it,
        // the short piece between them; they share both ends, one of them
        // the helper's inner end.
        let (helper_end, line_end) = (
            [RADIUS, 0.0],
            crossing(if below { -HEIGHT } else { HEIGHT }),
        );
        let (rest_start, rest_end) = if below {
            (helper_end, line_end)
        } else {
            (line_end, helper_end)
        };
        let (a, b, _, rest_span) = arc(&s, &made[0], "the rest");
        assert!(
            dist(a, rest_start) <= NEAR && dist(b, rest_end) <= NEAR,
            "the rest runs from {a:?} to {b:?}"
        );
        let (a, b, from, span) = arc(&s, &made[1], "the short piece");
        assert!(
            dist(a, rest_end) <= NEAR && dist(b, rest_start) <= NEAR,
            "the short piece runs from {a:?} to {b:?}"
        );
        assert!((span - PI / 6.0).abs() <= 1e-6, "{span}");
        assert!((rest_span + span - TAU).abs() <= 1e-6, "{rest_span}");
        assert!(passes(
            from,
            span,
            if below { -PI / 12.0 } else { PI / 12.0 }
        ));
        for piece in &made {
            let e = entity(&s, piece);
            assert!(
                e["start"] == HELPER_INNER || e["end"] == HELPER_INNER,
                "{e}"
            );
        }
        d.recompute();
        check_rest(&sketch(&d), "broken, solved again");
    }
}
