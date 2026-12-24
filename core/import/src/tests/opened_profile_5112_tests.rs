// SPDX-License-Identifier: MIT
//! An item whose profile no longer closes though its sketch has every curve
//! of it (mitcad#5112): a later change of the model notched the edge a curve
//! of the profile follows, and the file keeps the item's result from before
//! that change. No definition gives that result; the item comes in as the
//! stored bodies, and its note says it is broken in the design itself.

use super::*;

/// The small rectangle's extrusion against a history whose state after it
/// is a body no region of the sketch gives; `notched`: the rectangle's right
/// side, which the profile names, ends half way now, where a notch the
/// profile does not name begins.
fn run(notched: bool) -> DesignReport {
    let mut items = decoded_small_rectangle();
    if notched {
        let sketch = &mut items[0]["detail"];
        for (id, x, y) in [("p8", 6.0, 1.0), ("p9", 5.5, 1.0), ("p10", 5.5, 2.0)] {
            sketch["points"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id": id, "xyz": [x, y, 0.0]}));
        }
        let line = |id: &str, (a, p): (&str, [f64; 2]), (b, q): (&str, [f64; 2])| {
            json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b,
                   "geometry": {"type": "Line3D", "startPoint": [p[0], p[1], 0.0],
                                "endPoint": [q[0], q[1], 0.0]}})
        };
        let (low, inner, top) = (("p8", [6.0, 1.0]), ("p9", [5.5, 1.0]), ("p10", [5.5, 2.0]));
        let curves = sketch["curves"].as_array_mut().unwrap();
        curves[5] = line("c5", ("p5", [6.0, 0.0]), low);
        curves[6] = line("c6", top, ("p7", [5.0, 2.0]));
        curves.push(line("c8", low, inner));
        curves.push(line("c9", inner, top));
    }
    let mut stored = shapes(&reference(vec![extrusion_of(LARGE)]));
    for body in &mut stored {
        body.history = "stored(before the notch)".to_owned();
    }
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), stored],
        items: HashMap::from([(1, 1)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(TestKernel::default());
    import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    )
}

#[test]
fn an_item_whose_profile_no_longer_closes_is_named_broken_in_the_design() {
    let report = run(true);
    let text = report.text();
    assert_eq!(report.items[1].outcome, Outcome::Fallback, "{text}");
    assert_eq!(
        report.items[1].note.as_deref(),
        Some(
            "the item is broken in the design itself: its profile no longer closes, because its \
             sketch or the model changed after the item was made, and the result the file stores \
             is from before that change"
        ),
        "{text}"
    );
}

/// The same miss with a profile that closes is the import's own.
#[test]
fn an_item_whose_profile_closes_is_not_named_broken_in_the_design() {
    let report = run(false);
    let text = report.text();
    assert_eq!(report.items[1].outcome, Outcome::Fallback, "{text}");
    let note = report.items[1].note.as_deref().unwrap_or_default();
    assert!(note.starts_with(crate::NOT_IN_HISTORY), "{text}");
}
