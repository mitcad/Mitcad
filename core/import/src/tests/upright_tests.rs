// SPDX-License-Identifier: MIT
//! A design modelled with Y up stands on Z up, and keeps its length unit
//! (mitcad#1937): the block design with the named views and the unit a
//! design file gives (`document.named_views`, `default_length_units`).

use super::*;
use mitcad_import_replay::upright::{
    FRONT_VIEW_OFF_AXES, NO_FRONT_VIEW, STOPPED_BEFORE_TURN, UpDirection, front_view, up_direction,
    upright_turn,
};
use mitcad_model::features::SketchPlane;
use mitcad_model::reorient::{Turn, TurnAxis};

/// The standard views of a design modelled with `up` (`y` or `z`), around a
/// target at (2, 1, 0.5) cm.
fn views(up: &str) -> Value {
    let target = [2.0, 1.0, 0.5];
    let at = |d: [f64; 3]| [target[0] + d[0], target[1] + d[1], target[2] + d[2]];
    let view = |name: &str, eye: [f64; 3], up: [f64; 3]| json!({"name": name, "eye": at(eye), "target": target, "up": up});
    match up {
        // Front looks along -Z with +Y up.
        "y" => json!([
            view("TOP", [0.0, 100.0, 0.0], [0.0, 0.0, -1.0]),
            view("FRONT", [0.0, 0.0, 100.0], [0.0, 1.0, 0.0]),
            view("RIGHT", [100.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            view("HOME", [60.0, 60.0, 60.0], [0.0, 1.0, 0.0]),
        ]),
        // Front looks along +Y with +Z up.
        _ => json!([
            view("TOP", [0.0, 0.0, 100.0], [0.0, 1.0, 0.0]),
            view("FRONT", [0.0, -100.0, 0.0], [0.0, 0.0, 1.0]),
            view("RIGHT", [100.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            view("HOME", [60.0, -60.0, 60.0], [0.0, 0.0, 1.0]),
        ]),
    }
}

/// The block design with its document's views and unit.
fn block_modelled(up: &str, unit: &str) -> Dump {
    let mut value: Value = serde_json::to_value(block_dump()).unwrap();
    value["document"] = json!({"default_length_units": unit, "named_views": views(up)});
    dump(value)
}

fn upright() -> Options {
    Options {
        upright: true,
        ..Options::default()
    }
}

fn sketch_plane(doc: &Document<MockKernel>) -> SketchPlane {
    doc.features()
        .find_map(|f| match &f.def {
            FeatureDef::Sketch(s) => Some(s.plane.clone()),
            _ => None,
        })
        .expect("a sketch")
}

fn length_unit(doc: &Document<MockKernel>) -> String {
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    saved["units"]["length"].as_str().unwrap_or("mm").to_owned()
}

#[test]
fn the_front_view_tells_the_up_direction() {
    let y = block_modelled("y", "mm");
    assert_eq!(front_view(&y), Some(([0.0, 0.0, -1.0], [0.0, 1.0, 0.0])));
    // Y up: a quarter turn about X takes -Z onto +Y and +Y onto +Z.
    let (turn, up) = upright_turn(&y).expect("a turn");
    assert_eq!(turn, Turn::about(TurnAxis::X, 1));
    assert_eq!(up, [0.0, 1.0, 0.0]);
    // Z up: MitCad's own; no turn.
    assert_eq!(upright_turn(&block_modelled("z", "mm")), None);
    // No views, or a Front view off the axes: as modelled.
    assert_eq!(upright_turn(&block_dump()), None);
    let mut skew: Value = serde_json::to_value(&y).unwrap();
    skew["document"]["named_views"][1]["eye"] = json!([3.0, 1.0, 100.5]);
    assert_eq!(upright_turn(&dump(skew)), None);
}

/// The block design modelled with Y up, its Front view looking from
/// (3, 1, 100.5) cm: not along the model axes.
fn block_with_skew_front() -> Dump {
    let mut skew: Value = serde_json::to_value(block_modelled("y", "mm")).unwrap();
    skew["document"]["named_views"][1]["eye"] = json!([3.0, 1.0, 100.5]);
    dump(skew)
}

/// The block design modelled with Y up with its standard views but the
/// Front one.
fn block_without_front() -> Dump {
    let mut value: Value = serde_json::to_value(block_modelled("y", "mm")).unwrap();
    value["document"]["named_views"]
        .as_array_mut()
        .unwrap()
        .retain(|v| v["name"] != "FRONT");
    dump(value)
}

/// The import's warnings that say the design lies as it was modelled.
fn lying_warnings(report: &DesignReport) -> Vec<&String> {
    report
        .warnings
        .iter()
        .filter(|w| w.contains("so it lies as it"))
        .collect()
}

#[test]
fn the_front_view_tells_the_up_direction_or_why_not() {
    // mitcad#2898: which way is up, or why the file does not tell.
    assert_eq!(
        up_direction(&block_modelled("y", "mm")),
        UpDirection::Other(Turn::about(TurnAxis::X, 1), [0.0, 1.0, 0.0])
    );
    assert_eq!(up_direction(&block_modelled("z", "mm")), UpDirection::ZUp);
    assert_eq!(
        up_direction(&block_dump()),
        UpDirection::Unknown(NO_FRONT_VIEW)
    );
    assert_eq!(
        up_direction(&block_without_front()),
        UpDirection::Unknown(NO_FRONT_VIEW)
    );
    assert_eq!(
        up_direction(&block_with_skew_front()),
        UpDirection::Unknown(FRONT_VIEW_OFF_AXES)
    );
}

#[test]
fn a_design_whose_file_does_not_tell_its_up_direction_lies_as_modelled_with_a_warning() {
    // mitcad#2898: a design modelled with Y up left as it is would show
    // its Top-plane sketches in MitCad's Front view; the report says that
    // the file did not tell.
    for (design, why) in [
        (block_dump(), NO_FRONT_VIEW),
        (block_without_front(), NO_FRONT_VIEW),
        (block_with_skew_front(), FRONT_VIEW_OFF_AXES),
    ] {
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design, &mut NoGeometry, &upright());
        assert_eq!(report.items[1].outcome, Outcome::Parametric);
        let upright = report.upright.as_ref().expect("an upright report");
        assert!(!upright.turned, "{upright:?}");
        assert_eq!(upright.error.as_deref(), Some(why));
        assert_eq!(upright.matrix, Turn::IDENTITY.matrix());
        // Without an up direction to name.
        let saved = serde_json::to_value(upright).unwrap();
        assert!(saved.get("up").is_none(), "{saved}");
        let warnings = lying_warnings(&report);
        assert_eq!(warnings.len(), 1, "{:?}", report.warnings);
        assert!(
            warnings[0].contains("does not tell which way is up") && warnings[0].contains(why),
            "{}",
            warnings[0]
        );
        // As modelled: the sketch stays on XY.
        assert_eq!(sketch_plane(&doc), SketchPlane::Xy);
    }
}

#[test]
fn a_stopped_import_says_that_the_design_was_not_turned() {
    // mitcad#2898: a stop leaves a design modelled with Y up as it was
    // modelled (the turn would recompute every feature); the report says
    // so instead of leaving it on its side without a word.
    let stopped = Options {
        stop_at: Some(i64::MAX),
        ..upright()
    };
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &block_modelled("y", "mm"),
        &mut NoGeometry,
        &stopped,
    );
    assert!(report.stopped.is_some(), "{}", report.text());
    let upright = report.upright.as_ref().expect("an upright report");
    assert!(!upright.turned, "{upright:?}");
    assert_eq!(upright.up, "+Y");
    assert_eq!(upright.matrix, Turn::about(TurnAxis::X, 1).matrix());
    assert_eq!(upright.error.as_deref(), Some(STOPPED_BEFORE_TURN));
    let warnings = lying_warnings(&report);
    assert_eq!(warnings.len(), 1, "{:?}", report.warnings);
    assert!(
        warnings[0].contains("+Y up") && warnings[0].contains("Reorient Design"),
        "{}",
        warnings[0]
    );
    assert_eq!(sketch_plane(&doc), SketchPlane::Xy);

    // A design modelled with Z up needs no turn: nothing to say.
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &block_modelled("z", "mm"),
        &mut NoGeometry,
        &stopped,
    );
    assert!(report.stopped.is_some());
    assert!(report.upright.is_none(), "{:?}", report.upright);
    assert!(lying_warnings(&report).is_empty(), "{:?}", report.warnings);
}

#[test]
fn a_design_modelled_with_y_up_stands_on_z_up_in_its_unit() {
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &block_modelled("y", "in"),
        &mut NoGeometry,
        &upright(),
    );
    assert_eq!(report.items[1].outcome, Outcome::Parametric);
    let turned = report.upright.as_ref().expect("turned");
    assert!(turned.turned, "{turned:?}");
    assert_eq!(turned.up, "+Y");
    assert_eq!(turned.matrix, Turn::about(TurnAxis::X, 1).matrix());
    // The sketch on XY now lies on XZ, so the block's front faces Front.
    assert_eq!(sketch_plane(&doc), SketchPlane::Xz);
    assert_eq!(length_unit(&doc), "in");
    // One undo step with the import.
    let mut options = upright();
    options.undo_label = Some("Import block.f3d".into());
    let mut doc = Document::new(MockKernel::default());
    import_design(
        &mut doc,
        &block_modelled("y", "in"),
        &mut NoGeometry,
        &options,
    );
    assert_eq!(doc.undo_depth(), 1);
    assert!(doc.features().count() > 0);
}

#[test]
fn a_design_modelled_with_z_up_is_not_turned() {
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &block_modelled("z", "mm"),
        &mut NoGeometry,
        &upright(),
    );
    assert!(report.upright.is_none());
    assert!(lying_warnings(&report).is_empty(), "{:?}", report.warnings);
    assert_eq!(sketch_plane(&doc), SketchPlane::Xy);
    assert_eq!(length_unit(&doc), "mm");
}

#[test]
fn a_referred_document_keeps_its_coordinates() {
    // Without `upright` (the documents a design refers to) the design
    // stays as modelled, in its unit.
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &block_modelled("y", "cm"));
    assert!(report.upright.is_none());
    assert_eq!(sketch_plane(&doc), SketchPlane::Xy);
    assert_eq!(length_unit(&doc), "cm");
    // Nor is one whose file does not tell its up direction warned about
    // (mitcad#2898): its placements keep its coordinates.
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &block_dump());
    assert!(report.upright.is_none());
    assert!(lying_warnings(&report).is_empty(), "{:?}", report.warnings);
}
