// SPDX-License-Identifier: MIT
//! The upgrade steps of formats 64 to 102 (`third_party/solidcraft`,
//! mitcad#7141), each on a design that holds only what it changes.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::*;

/// The steps in the order they run.
pub(crate) const STEPS_64_TO_102: [&str; 47] = [
    "extrude-from-slanted-to-flat",
    "midplane-old-frame",
    "hole-point-face-roles",
    "equation-curve-degrees",
    "plastic-inch-rule-limits",
    "split-pieces-by-their-cut-faces",
    "variable-fillet-tangent-chain",
    "extrude-from-curved-face",
    "grease-pencil-physical-width",
    "plain-face-names",
    "through-all-side-by-direction",
    "extend-to-face-edge-picks",
    "extrude-exact-object-pick",
    "lineage-frame-moves",
    "scale-drops-thread-records",
    "thread-series",
    "hole-keeps-explicit-direction",
    "sheet-edge-names-per-component",
    "fillet-auto-mitres-first",
    "split-face-exact-curves",
    "surface-loft-square-ends",
    "seam-weld-nugget",
    "edge-weld-width",
    "curve-pick-sides-match-loops",
    "construction-refs-by-id",
    "extrude-reference-points-name-no-face",
    "tapped-continuous-flanks",
    "import-made-component",
    "sheet-steel-rule-by-name",
    "align-flip-against-plane-or-frame",
    "anchored-auto-projection-names",
    "hole-tapped-drilled-at-size",
    "join-split-names",
    "box-pick-first-body",
    "mesh-convert-body-name",
    "old-kernel-face-frame",
    "surface-loft-sampled-sections",
    "new-profile-one-body",
    "fold-side-as-before",
    "corner-join-miter",
    "corner-join-rip",
    "loft-rails-leaning",
    "offset-faces-whole-split-face",
    "projected-curves-whole",
    "loft-connector-curve",
    "projected-curves-fitted-turns",
    "split-face-3d-curve-on-its-side",
];

/// A design of format `version` upgraded, as JSON.
fn upgraded(version: u32, design: &Value) -> Value {
    let mut v = design.clone();
    v["format"] = json!(format!("solidcraft/{version}"));
    format::upgrade(&mut v, version, None).unwrap_or_else(|e| panic!("{version}: {e}"));
    v
}

/// A step: the format it belongs to, its name, a design, and what the design
/// holds at a pointer after it (null: nothing).
type Case = (u32, &'static str, Value, &'static str, Value);

/// A design of one feature.
fn one(feature: Value) -> Value {
    json!({"features": [feature]})
}

fn cases() -> Vec<Case> {
    let names = json!(["F1:top", "F2:top"]);
    let anchor = |kind: &str| json!({"target": {"name": "F1:top", "body": "B", "certificate": {"kind": kind}}});
    let sided = json!([{"curve": "l1", "side": "left"}]);
    vec![
        (
            64,
            "extrude-from-slanted-to-flat",
            one(json!({"type": "extrude", "extent": {"from": [0, 0, 1], "to": [0, 0, 5]}})),
            "/features/0/extent/from_level",
            json!(true),
        ),
        (
            64,
            "midplane-old-frame",
            one(json!({"type": "sketch", "plane": {"type": "midplane", "a": {}, "b": {}}})),
            "/features/0/plane/old_frame",
            json!(true),
        ),
        (
            67,
            "hole-point-face-roles",
            one(json!({"type": "hole", "points": {"sketch": 1, "single": false}})),
            "/features/0/points/legacy_face_roles",
            json!(true),
        ),
        (
            69,
            "equation-curve-degrees",
            one(json!({"type": "sketch", "sketch": {"equations": [{"curve": "c1"}]}})),
            "/features/0/sketch/equations/0/radians_trig",
            json!(true),
        ),
        (
            70,
            "plastic-inch-rule-limits",
            json!({"plastic": {"active": "ABS (0.1 in)"}}),
            "/plastic/rules/0/max_thickness",
            json!("3.5 mm"),
        ),
        (
            70,
            "split-pieces-by-their-cut-faces",
            one(json!({"type": "box"})),
            "/features/0/least_face_piece_order",
            json!(true),
        ),
        (
            75,
            "variable-fillet-tangent-chain",
            one(json!({"type": "fillet", "style": {"type": "variable"}})),
            "/features/0/tangent_chain",
            json!(false),
        ),
        (
            76,
            "extrude-from-curved-face",
            one(json!({"type": "extrude", "extent": {"from": [0, 0, 1]}})),
            "/features/0/extent/from_curved_level",
            json!(true),
        ),
        (
            76,
            "grease-pencil-physical-width",
            one(json!({"type": "sketch", "sketch": {"wires": [{"ink_width": 4.0}]}})),
            "/features/0/sketch/wires/0/ink_diameter",
            json!(0.5),
        ),
        (
            76,
            "plain-face-names",
            one(json!({"type": "shell", "face_names": names.clone()})),
            "/features/0/plain_face_names",
            json!(true),
        ),
        (
            77,
            "extend-to-face-edge-picks",
            one(json!({"type": "extrude", "extent": {"to": [0, 0, 5], "extend_to_face": true}})),
            "/features/0/extent/to_snapped_face",
            json!(true),
        ),
        (
            77,
            "extrude-exact-object-pick",
            one(json!({"type": "extrude", "extent": {"to2": [0, 0, 5]}})),
            "/features/0/extent/pick_clamped",
            json!(true),
        ),
        (
            77,
            "scale-drops-thread-records",
            one(json!({"type": "scale"})),
            "/features/0/keeps_thread_records",
            json!(true),
        ),
        (
            77,
            "thread-series",
            one(json!({"type": "hole", "thread": "C10x1.5x90", "modeled": true})),
            "/features/0/thread",
            json!("Custom 10x1.5x90"),
        ),
        (
            77,
            "thread-series",
            one(json!({"type": "thread", "designation": "M8", "modeled": true})),
            "/features/0/face_as_drawn",
            json!(true),
        ),
        (
            78,
            "hole-keeps-explicit-direction",
            one(json!({"type": "hole"})),
            "/features/0/mirror_outward",
            json!(true),
        ),
        (
            80,
            "fillet-auto-mitres-first",
            one(json!({"type": "fillet", "turn": "auto"})),
            "/features/0/turn",
            json!("swept"),
        ),
        (
            81,
            "split-face-exact-curves",
            one(json!({"type": "split_face", "sketch": 1})),
            "/features/0/drawn_polylines",
            json!(true),
        ),
        (
            81,
            "surface-loft-square-ends",
            one(json!({"type": "surface_loft", "continuity": ["g1", "g0"]})),
            "/features/0/sampled_ends",
            json!(true),
        ),
        (
            82,
            "seam-weld-nugget",
            json!({"welds": [{"settings": {"weld_type": "seam", "spot_look": "ball"}}]}),
            "/welds/0/settings/spot_look",
            json!("marks"),
        ),
        (
            83,
            "edge-weld-width",
            json!({"welds": [{"settings": {"weld_type": "edge", "size": {"w": "2"}}}]}),
            "/welds/0/settings/size/w",
            Value::Null,
        ),
        (
            84,
            "curve-pick-sides-match-loops",
            one(json!({"type": "extrude", "profiles":
                {"type": "curves", "loops": [["l1", "l2"]], "sides": [sided.clone()]}})),
            "/features/0/profiles/sides",
            Value::Null,
        ),
        (
            85,
            "construction-refs-by-id",
            json!({"features": [{"type": "revolve", "axis": {"type": "construction", "name": "A"}},
                {"id": 7, "name": "A", "type": "construction_axis"}]}),
            "/features/0/axis/feature",
            json!(7),
        ),
        (
            85,
            "extrude-reference-points-name-no-face",
            one(json!({"type": "extrude", "face_names": names.clone(),
                "extent": {"to": [0, 0, 5], "to_ref": {"type": "origin"}, "from": [0, 0, 1]}})),
            "/features/0/face_names/0",
            json!("F2:top"),
        ),
        (
            85,
            "tapped-continuous-flanks",
            one(json!({"type": "hole", "thread": "M5", "modeled": true})),
            "/features/0/half_turn_flanks",
            json!(true),
        ),
        (
            87,
            "import-made-component",
            one(json!({"type": "import", "component": 4, "inserted": true})),
            "/features/0/made_component",
            json!(4),
        ),
        (
            89,
            "sheet-steel-rule-by-name",
            json!({"sheet": {"rules": [{"name": "Thin"}]},
                "features": [{"type": "sheet_base", "rule": "Steel (mm)"}]}),
            "/features/0/rule",
            json!("Thin"),
        ),
        (
            90,
            "align-flip-against-plane-or-frame",
            one(json!({"type": "align", "flip": true, "to_plane": {"type": "origin"}})),
            "/features/0/flip_moves_only",
            json!(true),
        ),
        (
            91,
            "anchored-auto-projection-names",
            one(
                json!({"type": "sketch", "plane": {"anchor": anchor("face")}, "sketch": {"links":
                [{"auto_face": true, "source": {"type": "face", "body": "B"}, "face_name": "?F1:top"}]}}),
            ),
            "/features/0/sketch/links/0/face_name",
            json!("F1:top"),
        ),
        (
            91,
            "hole-tapped-drilled-at-size",
            one(json!({"type": "hole", "thread": "M5", "modeled": true})),
            "/features/0/drilled_then_sized",
            json!(true),
        ),
        (
            91,
            "join-split-names",
            one(json!({"type": "extrude", "operation": "join", "body_names": ["B"]})),
            "/features/0/split_names",
            json!(["B"]),
        ),
        (
            92,
            "box-pick-first-body",
            one(json!({"id": 3, "type": "shell", "faces": [[0, 0, 1]]})),
            "/first_box_picks",
            json!([3]),
        ),
        (
            92,
            "mesh-convert-body-name",
            one(json!({"type": "mesh_convert", "body": "M", "body_names": ["Old"]})),
            "/features/0/body_names",
            Value::Null,
        ),
        (
            95,
            "surface-loft-sampled-sections",
            one(json!({"type": "surface_loft", "sections": [{"sketch": 1, "curves": ["w1"]}]})),
            "/features/0/sampled_sections",
            json!(true),
        ),
        (
            96,
            "new-profile-one-body",
            one(json!({"type": "extrude", "touching": "one_body"})),
            "/features/0/touching",
            Value::Null,
        ),
        (
            97,
            "fold-side-as-before",
            one(json!({"type": "sheet_fold"})),
            "/features/0/side_as_before",
            json!(true),
        ),
        (
            99,
            "corner-join-miter",
            one(json!({"type": "sheet_corner_join", "covering": 1, "covered": 2})),
            "/features/0/kind",
            json!("butt"),
        ),
        (
            99,
            "corner-join-rip",
            one(json!({"type": "sheet_flange", "corners": [{"kind": "miter"}]})),
            "/features/0/corners/0/kind",
            json!("butt"),
        ),
        (
            99,
            "loft-rails-leaning",
            one(json!({"type": "loft", "rails": [{}, {}, {}]})),
            "/features/0/rails_leaning",
            json!(true),
        ),
        (
            99,
            "offset-faces-whole-split-face",
            one(json!({"type": "offset_face", "face_names": names.clone()})),
            "/features/0/piece_face_names",
            json!(true),
        ),
        (
            99,
            "projected-curves-whole",
            one(
                json!({"type": "sketch", "sketch": {"links": [{"source": {"type": "on_surface"}}]}}),
            ),
            "/features/0/sketch/links/0/source/whole",
            json!(true),
        ),
        (
            102,
            "loft-connector-curve",
            one(json!({"type": "loft", "connectors": [{"points": []}]})),
            "/features/0/connectors/0/nearest",
            json!(true),
        ),
        (
            102,
            "projected-curves-fitted-turns",
            one(
                json!({"type": "sketch", "sketch": {"links": [{"source": {"type": "on_surface"}}]}}),
            ),
            "/features/0/sketch/links/0/source/fitted_turns",
            json!(true),
        ),
        (
            102,
            "split-face-3d-curve-on-its-side",
            one(json!({"type": "split_face", "sketch": 1})),
            "/features/0/swept_through",
            json!(true),
        ),
    ]
}

/// Each step changes what it is for in a design of the format before its
/// own, and leaves a design of its own format as it is.
#[test]
fn each_step_changes_only_older_designs() {
    let mut seen = BTreeSet::new();
    for (format, name, design, pointer, wanted) in cases() {
        let at = |v: &Value| v.pointer(pointer).cloned().unwrap_or(Value::Null);
        assert_eq!(at(&upgraded(format - 1, &design)), wanted, "{name}");
        assert_eq!(at(&upgraded(format, &design)), at(&design), "{name}");
        seen.insert(name);
    }
    // Three steps tell the file's own format apart, and one needs sheets of
    // two components: below.
    seen.extend(["lineage-frame-moves", "through-all-side-by-direction"]);
    seen.extend(["old-kernel-face-frame", "sheet-edge-names-per-component"]);
    let all: BTreeSet<&str> = STEPS_64_TO_102.into_iter().collect();
    assert_eq!(seen, all);
}

/// The steps that read the format the file was saved in, not only the one
/// they belong to.
#[test]
fn steps_by_the_saved_format_mark_its_range() {
    let certified = one(json!({"type": "sketch", "plane": {"type": "face", "anchor":
        {"target": {"certificate": {"kind": "lineage"}}}}}));
    let through = one(json!({"type": "extrude", "extent": {"through_all": true}}));
    let moved = "/features/0/plane/anchor/moved_frame";
    let kernel = "/features/0/plane/anchor/old_kernel_frame";
    let side = "/features/0/extent/through_all_by_direction";
    for (design, pointer, version, marked) in [
        (&certified, moved, 74, false),
        (&certified, moved, 75, true),
        (&certified, moved, 76, true),
        (&certified, moved, 77, false),
        (&certified, kernel, 48, true),
        (&certified, kernel, 49, false),
        (&through, side, 51, true),
        (&through, side, 52, false),
    ] {
        let found = upgraded(version, design).pointer(pointer).cloned();
        assert_eq!(found, marked.then_some(json!(true)), "{pointer} {version}");
    }
}

/// Every known change has its number once, and the newest format needs no
/// step and gives no warning.
#[test]
fn a_design_of_the_newest_format_reads_as_it_is() {
    assert_eq!(PINNED, 102);
    let file = SolidcraftFile::from_value(json!({"format": "solidcraft/102", "name": "N",
        "params": [{"name": "Plate.Width", "expr": "40 mm", "unit": "mm"}],
        "features": [{"id": 1, "name": "Block", "type": "box", "corner": ["Plate.Width / 2", 0, 0],
            "length": "Plate.Width", "width": "10", "height": "5",
            "turn": [[0, 1, 0, 0], [-1, 0, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]}]}))
    .unwrap();
    assert_eq!((file.saved_format, file.newer), (102, None));
    assert!(file.upgrades.is_empty(), "{:?}", file.upgrades);
    let block: kinds::BoxPrimitive = file.design.features[0].typed().unwrap();
    assert!(block.turn.is_some());
}

/// Saved while the changes of a format were pending: the ones the design
/// lists do not run on it.
#[test]
fn a_listed_change_of_a_later_format_does_not_run_again() {
    let design = |pending: Value| {
        json!({"format": "solidcraft/78", "format_pending": pending, "name": "P", "params": [],
            "features": [{"id": 1, "name": "H", "type": "hole", "position": [0, 0, 0],
                "direction": [0, 0, -1], "diameter": "3"}]})
    };
    let mirrored = |pending: Value| {
        let file = SolidcraftFile::from_value(design(pending)).unwrap();
        file.design.features[0].def.get("mirror_outward").cloned()
    };
    assert_eq!(mirrored(json!(["hole-keeps-explicit-direction"])), None);
    assert_eq!(mirrored(json!(["loft-shape-control"])), Some(json!(true)));
}

/// The names of a sheet's edges saved by the sheet's own numbers become the
/// model's in every component (format 78).
#[test]
fn sheet_edge_names_are_the_models_in_every_component() {
    let sketch = |id: u64, component: u64, x: f64| {
        let corners = [[x, 0.0], [x + 100.0, 0.0], [x + 100.0, 60.0], [x, 60.0]];
        let mut points = vec![json!({"id": "origin", "pos": [0.0, 0.0], "fixed": true})];
        let mut curves = Vec::new();
        for (i, corner) in corners.iter().enumerate() {
            points.push(json!({"id": format!("p{i}"), "pos": corner, "fixed": false}));
            curves.push(
                json!({"id": format!("l{}", i + 1), "type": "line", "a": i + 1,
                "b": (i + 1) % 4 + 1, "construction": false}),
            );
        }
        json!({"id": id, "name": format!("Sketch{id}"), "type": "sketch", "component": component,
            "plane": {"type": "origin", "name": "XY"},
            "sketch": {"points": points, "curves": curves, "constraints": []}})
    };
    let base = |id: u64, sketch: u64, component: u64, body: &str| {
        json!({"id": id, "name": format!("Base{id}"), "type": "sheet_base", "component": component,
            "sketch": sketch, "profiles": {"type": "all"}, "body_names": [body]})
    };
    let flange = |id: u64, component: u64, x: f64, name: &str| {
        json!({"id": id, "name": format!("Flange{id}"), "type": "sheet_flange",
            "component": component, "edges": [[x, 0.0, 2.0]], "edge_names": [name]})
    };
    let design = json!({"features": [
        sketch(3, 1, 0.0), base(4, 3, 1, "Body1"), flange(5, 1, 50.0, "F4:side:l1|F4:top"),
        sketch(9, 7, 200.0), base(10, 9, 7, "Body2"), flange(11, 7, 250.0, "base:l1:top")]});
    let v = upgraded(77, &design);
    assert_eq!(v["features"][2]["edge_names"][0], "F4:side:l1|F4:top");
    assert_eq!(v["features"][5]["edge_names"][0], "F10:side:l1|F10:top");
}

/// An older thread's form and designation become its series (format 77).
#[test]
fn older_threads_get_their_series() {
    let series = |form: Value, designation: &str| {
        let v = upgraded(
            76,
            &one(json!({"type": "thread", "form": form, "designation": designation})),
        );
        let f = &v["features"][0];
        assert!(f.get("form").is_none());
        (f["series"].clone(), f["designation"].clone())
    };
    for (form, designation, wanted) in [
        (json!("metric"), "M8", Value::Null),
        (Value::Null, "M8", Value::Null),
        (Value::Null, "Tr10x2", json!("trapezoidal")),
        (Value::Null, "G 1/2", json!("bspp_g")),
        (Value::Null, "R 1/2", json!("bspt_r")),
        (Value::Null, "1/2-14 NPT", json!("npt")),
        (json!("unified"), "1/4-20 UNC", json!("unc")),
        (json!("unified"), "1/4-28 UNF", json!("unf")),
        (json!("unified"), "1/4-32 UNEF", json!("unef")),
        (json!("buttress_asme"), "1-8 BUTT", json!("buttress_inch")),
    ] {
        assert_eq!(series(form, designation).0, wanted, "{designation}");
    }
    assert_eq!(
        series(json!("custom"), "C10x1.5x60"),
        (json!("custom"), json!("Custom 10x1.5x60"))
    );
    let strange = json!({"features": [{"type": "thread", "form": "spiral"}]});
    assert!(format::upgrade(&mut strange.clone(), 76, None).is_err());
}

/// A construction axis named by its feature is read by the feature's id
/// (format 85); a name that finds nothing gets an id of no feature.
#[test]
fn construction_names_become_ids() {
    let pattern = |axis: &str| {
        json!({"id": 5, "name": "Ring", "type": "pattern", "features": [1],
            "pattern": {"type": "circular", "axis_feature": axis, "count": "3"}})
    };
    let v = upgraded(
        84,
        &json!({"next_id": 9, "features": [
            {"id": 4, "name": "Spindle", "type": "construction_axis"},
            pattern("Spindle"), pattern("Gone")]}),
    );
    assert_eq!(v["features"][1]["pattern"]["axis_feature"], 4);
    assert_eq!(v["features"][2]["pattern"]["axis_feature"], 9);
    assert_eq!(v["deleted_feature_names"]["9"], "Gone");
}
