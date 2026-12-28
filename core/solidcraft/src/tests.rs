// SPDX-License-Identifier: MIT
//! The reader: formats and their upgrades, the container, feature inputs.
//! The designs are written for these tests (`tests/designs/README.md`).

use serde_json::{Value, json};

use super::*;

fn design(path: &str) -> SolidcraftFile {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/designs")
        .join(path);
    SolidcraftFile::open(&file).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Format 1: no format string at all is format 1; bare body colours become
/// appearances (2 → 3), joints' flips are inverted (3 → 4), features of a
/// design with components reach every body (4 → 5), the old XZ plane keeps
/// its axes (5 → 6), stored names get the legacy mark (13 → 14), and the
/// inputs are named.
#[test]
fn format_1_is_upgraded_step_by_step() {
    let file = design("format-1.solidcraft.json");
    assert_eq!(file.saved_format, 1);
    for step in [
        "2 to 3",
        "3 to 4",
        "4 to 5",
        "5 to 6",
        "13 to 14",
        "two-sided-extrude-direction",
    ] {
        assert!(
            file.upgrades.iter().any(|u| u == step),
            "{step}: {:?}",
            file.upgrades
        );
    }
    let d = &file.design;
    assert_eq!(
        d.appearances["bodies"]["Body1"]["color"],
        json!([1.0, 0.0, 0.0])
    );
    assert_eq!(d.assembly["joints"][0]["flip"], json!(true));
    let sketch = &d.features[0];
    assert_eq!(sketch.def["plane"]["type"], "custom");
    assert_eq!(sketch.def["plane"]["plane"]["y_dir"], json!([0, 0, 1]));
    let extrude = &d.features[1];
    assert_eq!(extrude.participants, ["*"]);
    assert!(extrude.shell_piece_order);
    let fillet = &d.features[2];
    assert_eq!(fillet.edge_names, ["?F2:top|F2:side:l5"]);
    assert_eq!(extrude.param_names, ["d1"]);
    assert_eq!(fillet.param_names, ["d2"]);
    assert_eq!(
        d.occurrences.len(),
        1,
        "a component without an occurrence gets one"
    );
}

#[test]
fn the_legacy_format_name_reads() {
    let file = SolidcraftFile::from_json(
        r#"{"format": "solvecraft/12", "name": "A", "params": [], "features": []}"#,
    )
    .unwrap();
    assert_eq!(file.saved_format, 12);
    assert!(file.upgrades.iter().any(|u| u == "13 to 14"));
}

/// A design saved while changes were pending: only the steps of the changes
/// it does not have run; one this import does not know refuses the file.
#[test]
fn pending_changes_run_once() {
    let two_sided = json!({"id": 2, "name": "E", "type": "extrude", "sketch": 1, "profiles": {"type": "all"},
        "extent": {"distance": "10", "direction": "negative", "distance2": "5"}});
    let with = |pending: Value| json!({"format": "solidcraft/28", "format_pending": pending, "name": "A", "params": [], "features": [two_sided.clone()]});
    let had = SolidcraftFile::from_value(with(json!(["two-sided-extrude-direction"]))).unwrap();
    assert_eq!(
        had.design.features[0].def["extent"]["direction"],
        "negative"
    );
    let missing = SolidcraftFile::from_value(with(json!(["component-metadata"]))).unwrap();
    assert_eq!(
        missing.design.features[0].def["extent"]["direction"],
        "positive"
    );
    let older = SolidcraftFile::from_value(
        json!({"format": "solidcraft/27", "name": "A", "params": [], "features": [two_sided]}),
    )
    .unwrap();
    assert_eq!(
        older.design.features[0].def["extent"]["direction"],
        "positive"
    );
    // A change nobody here knows: read, with the changes it does know run,
    // and said to be newer (mitcad#1994).
    let newer = SolidcraftFile::from_value(with(json!(["a-change-from-the-future"]))).unwrap();
    assert_eq!(
        newer.design.features[0].def["extent"]["direction"],
        "positive"
    );
    let said = newer.newer.unwrap();
    assert_eq!(said.unknown_changes, ["a-change-from-the-future"]);
    assert_eq!((said.format, said.reads_up_to), (28, PINNED));
    assert!(missing.newer.is_none());
    let next = PINNED + 1;
    let past = SolidcraftFile::from_value(json!({"format": format!("solidcraft/{next}"),
        "name": "A", "params": [], "features": []}))
    .unwrap();
    assert_eq!(past.newer.as_ref().map(|n| n.format), Some(next));
    assert!(past.upgrades.is_empty(), "{:?}", past.upgrades);
    assert!(SolidcraftFile::from_json(r#"{"format": "solidcraft/0"}"#).is_err());
    assert!(SolidcraftFile::from_json(r#"{"format": "other/3"}"#).is_err());
    assert!(SolidcraftFile::from_json("[1, 2]").is_err());
    // A drawing is a file of its own, refused as one.
    let drawing = SolidcraftFile::from_json(
        r#"{"format": "solidcraft-drawing/1", "sheets": [], "sources": []}"#,
    );
    assert!(drawing.unwrap_err().contains("drawing"));
}

/// A released format 28 (no `format_pending`) has all thirteen changes of
/// its format, the two-sided extrude's direction among them: the step of
/// `two-sided-extrude-direction` does not run on it again (mitcad#1331),
/// as SolidCraft's own upgrade runs a format's changes only for a design
/// that lists the ones it has.
#[test]
fn a_released_format_28_is_not_upgraded_to_28_again() {
    let file = design("format-28-released.solidcraft.json");
    assert_eq!(file.saved_format, 28);
    assert!(file.saved_pending.is_empty());
    assert!(
        !file
            .upgrades
            .iter()
            .any(|u| u == "two-sided-extrude-direction"),
        "{:?}",
        file.upgrades
    );
    assert_eq!(
        file.design.features[1].def["extent"]["direction"],
        "negative"
    );
    // Written while the changes were pending, without that one: it runs.
    let mut v: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/designs/format-28-released.solidcraft.json"),
        )
        .unwrap(),
    )
    .unwrap();
    v["format_pending"] = json!(["component-metadata", "joint-relations"]);
    let pending = SolidcraftFile::from_value(v).unwrap();
    assert!(
        pending
            .upgrades
            .iter()
            .any(|u| u == "two-sided-extrude-direction")
    );
    assert_eq!(
        pending.design.features[1].def["extent"]["direction"],
        "positive"
    );
    // The steps of the later formats run on it.
    assert!(file.upgrades.iter().any(|u| u == "face-pieces-by-place"));
    // The four changes format 28 got at its release are known too.
    for name in [
        "joint-origin-point-x",
        "line-circle-distance",
        "loft-guide-rails",
        "surface-blend-seam",
    ] {
        let v = json!({"format": "solidcraft/28", "format_pending": [name], "name": "A", "params": [], "features": []});
        assert!(SolidcraftFile::from_value(v).is_ok(), "{name}");
    }
}

/// Feature inputs are named in timeline order with the next `d<n>` not
/// taken by a parameter or another feature's name, as SolidCraft names
/// them.
#[test]
fn inputs_are_named_as_solidcraft_names_them() {
    let v = json!({"format": "solidcraft/27", "name": "A",
        "params": [{"name": "d1", "expr": "3", "unit": "mm", "model": true}],
        "features": [
            {"id": 1, "name": "Box1", "type": "box", "corner": [0, 0, 0], "length": "10", "width": "10", "height": "10"},
            {"id": 2, "name": "Box2", "type": "box", "corner": [0, 0, 0], "length": "1", "width": "2", "height": "3",
             "param_names": ["", "d2"]}]});
    let d = SolidcraftFile::from_value(v).unwrap().design;
    assert_eq!(d.features[0].param_names, ["d3", "d4", "d5"]);
    assert_eq!(d.features[1].param_names, ["d6", "d2", "d7"]);
}

/// A point cloud's blob put back as the plain JSON's base64 `points` and
/// `colors` (mitcad#2240), an imported body's STEP and mesh theirs.
#[test]
fn a_container_puts_a_point_clouds_points_back() {
    let mut mesh = b"SCMESH01".to_vec();
    mesh.extend(9u64.to_le_bytes());
    mesh.extend(3u64.to_le_bytes());
    for x in [0.0f64, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        mesh.extend(x.to_le_bytes());
    }
    for i in [0u32, 1, 2] {
        mesh.extend(i.to_le_bytes());
    }
    let mut blob = b"SCPNTS01".to_vec();
    blob.extend(2u64.to_le_bytes());
    blob.extend(1u64.to_le_bytes());
    for x in [1.0f32, 2.0, 3.0, -1.0, 0.0, 0.5] {
        blob.extend(x.to_le_bytes());
    }
    blob.extend([255u8, 0, 0, 0, 0, 255]);
    let hash = "b".repeat(64);
    let doc = json!({"format": "solidcraft/45", "name": "A", "params": [], "features": [
        {"id": 1, "name": "Import1", "type": "import", "file": "a.step", "step": "",
         "step_blob": format!("blobs/{hash}.step")},
        {"id": 2, "name": "Mesh1", "type": "mesh_import", "file": "a.stl",
         "meshes": [{"name": "M", "positions": [], "triangles": [],
                     "mesh_blob": format!("blobs/{hash}.mesh")}]}],
        "point_clouds": [{"id": 3, "name": "Scan", "origin": [0.0, 0.0, 0.0], "points": "", "colors": "",
                          "points_blob": format!("blobs/{hash}.points")}]});
    let bytes = mitcad_zip::stored_zip(&[
        ("container.json", br#"{"format":"solidcraft-container/1"}"#),
        ("document.json", doc.to_string().as_bytes()),
        (&format!("blobs/{hash}.points"), &blob),
        (&format!("blobs/{hash}.step"), b"ISO-10303-21;"),
        (&format!("blobs/{hash}.mesh"), &mesh),
    ]);
    let file = SolidcraftFile::from_bytes(&bytes).unwrap();
    let import: kinds::Import = file.design.features[0].typed().unwrap();
    assert_eq!(import.step, "ISO-10303-21;");
    let meshes: kinds::MeshImport = file.design.features[1].typed().unwrap();
    assert_eq!(meshes.meshes[0].triangles, [0, 1, 2]);
    assert_eq!(meshes.meshes[0].positions[3], 1.0);
    let cloud = &file.design.point_clouds[0];
    assert!(cloud.get("points_blob").is_none());
    // 24 bytes of points and 6 of colours, as base64.
    assert_eq!(cloud["points"].as_str().unwrap().len(), 32);
    assert_eq!(cloud["colors"], "/wAAAAD/");
    let (points, colors) = container::decode_points(&blob).unwrap();
    assert_eq!((points.len(), colors.len()), (24, 6));
    // A blob whose counts do not match its bytes is refused.
    assert!(container::decode_points(&blob[..blob.len() - 1]).is_err());
}

/// The steps of formats 58 to 63 (SolidCraft 0.45.0, mitcad#2153), in the
/// order they run.
const STEPS_58_TO_63: [&str; 7] = [
    "extrude-from-slanted-face",
    "sketch-reference-placements",
    "surface-sweep-exact-spline-path",
    "sheet-edge-names",
    "sheet-face-names",
    "sheet-hem-gap",
    "sheet-surface-convert",
];

/// Steps 58 to 63, then those of the later formats (mitcad#7141).
fn steps_from_58() -> Vec<&'static str> {
    let later = step_tests::STEPS_64_TO_102;
    STEPS_58_TO_63.into_iter().chain(later).collect()
}

/// The same design as format 50: the steps of formats 51 to 57 run on it,
/// so its two-sided extrude keeps the older reading and nothing else of it
/// changes.
#[test]
fn a_format_50_design_gets_the_steps_of_51_to_57() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/designs/format-57-holes-threads-revolve.solidcraft.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    v["format"] = json!("solidcraft/50");
    let file = SolidcraftFile::from_value(v).unwrap();
    for step in [
        "two-sided-extrude-fixed-sides",
        "configuration-row-ids",
        "hole-sketch-plane-start",
        "pattern-names-by-source",
        "extrude-to-object-keeps-picked-placements",
        "sweep-walls-named-along-the-path",
    ] {
        assert!(
            file.upgrades.iter().any(|u| u == step),
            "{step}: {:?}",
            file.upgrades
        );
    }
    let slab = file
        .design
        .features
        .iter()
        .find(|f| f.name == "Slab")
        .unwrap();
    assert_eq!(slab.def["extent"]["second_follows_first"], true);
    // A hole at a position is not one at sketch points.
    let tapped = file
        .design
        .features
        .iter()
        .find(|f| f.name == "Tapped")
        .unwrap();
    assert!(tapped.def.get("old_surface_start").is_none());
}

/// A design a newer SolidCraft saved (format 103) is read as far as this
/// reader reads it: a section it does not know and a parameter it cannot
/// read are left out and named, a feature of a kind it does not know keeps
/// its place (mitcad#1994).
#[test]
fn a_newer_design_is_read_around_what_it_cannot_read() {
    let file = design("newer-format.solidcraft.json");
    let newer = file.newer.as_ref().unwrap();
    assert_eq!((newer.format, newer.reads_up_to), (PINNED + 1, PINNED));
    assert!(file.upgrades.is_empty());
    assert_eq!(
        file.left_out,
        [
            "the section `lattice_library`, which this import does not know",
            "the parameter `spin`, which this import cannot read"
        ]
    );
    let kinds: Vec<&str> = file
        .design
        .features
        .iter()
        .map(|f| f.kind.as_str())
        .collect();
    assert_eq!(kinds, ["box", "gyroid_lattice", "box"]);
    let names: Vec<&str> = file.design.params.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["side"]);
    // A feature without an id or a type keeps its place with one of its
    // own; a section that does not read as this reader reads it is left
    // out.
    let v = json!({"format": "solidcraft/103", "name": "A", "params": [], "features": [
        {"id": 4, "name": "Known", "type": "box"},
        {"name": "Nameless kind"}],
        "occurrences": "not a list"});
    let file = SolidcraftFile::from_value(v).unwrap();
    let ids: Vec<(u64, &str)> = file
        .design
        .features
        .iter()
        .map(|f| (f.id, f.kind.as_str()))
        .collect();
    assert_eq!(ids, [(4, "box"), (5, "unknown")]);
    assert!(
        file.left_out
            .iter()
            .any(|l| l == "the section `occurrences`, which this import cannot read"),
        "{:?}",
        file.left_out
    );
    // The same damage in a design of a format this reader reads is refused.
    let v = json!({"format": "solidcraft/57", "name": "A", "params": [], "features": [],
        "occurrences": "not a list"});
    assert!(SolidcraftFile::from_value(v).is_err());
}

/// The same design as format 57: the steps of formats 58 to 63 run on it,
/// then the later ones.
/// The hem's own gap and the rule's `hem_gap` read as SolidCraft 0.43.0
/// read them, the inside radius itself, so both are doubled; a rule
/// without `hem_gap` gets twice the old default; the From Object start
/// keeps the older level (mitcad#2153).
#[test]
fn a_format_57_design_gets_the_steps_of_58_to_63() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/designs/format-63-hem-slanted-fillet-bounding.solidcraft.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    v["format"] = json!("solidcraft/57");
    let file = SolidcraftFile::from_value(v.clone()).unwrap();
    assert_eq!(file.upgrades, steps_from_58());
    let d = &file.design;
    let by_name = |n: &str| d.features.iter().find(|f| f.name == n).unwrap();
    assert_eq!(by_name("Hem1").def["gap"], "2 * (3 mm)");
    assert!(by_name("Hem2").def.get("gap").is_none());
    assert_eq!(d.sheet["rules"][0]["hem_gap"], "2 * (Thickness / 2)");
    assert_eq!(by_name("Peg").def["extent"]["from_level"], true);
    // A rule saved without `hem_gap` gets twice the old default 0.01 mm.
    v["sheet"]["rules"][0]
        .as_object_mut()
        .unwrap()
        .remove("hem_gap");
    let file = SolidcraftFile::from_value(v).unwrap();
    let rule = file.design.sheet_rule(None).unwrap();
    assert_eq!(rule.hem_gap.as_ref().map(|g| g.as_str()), Some("0.02 mm"));
}

/// The fields of formats 58 to 63 the import maps or notes read typed: a
/// sweep's path across sketches, a plane at an angle about an origin of
/// expressions, a construction plane's captured placement, a move turned
/// about an edge, Recognize Sheet Metal, a conversion's new fields and an
/// import kept as records (mitcad#2153).
#[test]
fn the_fields_of_formats_58_to_63_read() {
    use crate::kinds::{
        GeoRef, Import, Move, PathEntry, PlaneRef, SheetConvert, SheetRecognize, Sweep,
    };
    let sweep: Sweep = serde_json::from_value(json!({"sketch": 1, "path_sketch": 2,
        "path": ["l1", {"sketch": 3, "curve": "l2"}]}))
    .unwrap();
    assert_eq!(sweep.path[0].split(2), (2, "l1"));
    assert_eq!(sweep.path[1].split(2), (3, "l2"));
    assert_eq!(sweep.path[0], PathEntry::OfPathSketch("l1".to_owned()));
    let turned: PlaneRef = serde_json::from_value(json!({"type": "at_angle",
        "base": {"type": "origin", "name": "XY"}, "axis_origin": ["w / 2", 0, 5], "axis_dir": [1, 0, 0],
        "angle": "30 deg"}))
    .unwrap();
    let PlaneRef::AtAngle { axis_origin, .. } = turned else {
        panic!("{turned:?}")
    };
    assert_eq!(axis_origin[0].as_str(), "w / 2");
    assert_eq!(axis_origin[1].as_str(), "0");
    let construction: PlaneRef = serde_json::from_value(json!({"type": "construction",
        "feature": 4, "placement": crate::document::IDENTITY}))
    .unwrap();
    assert!(matches!(
        construction,
        PlaneRef::Construction {
            feature: 4,
            placement: Some(_)
        }
    ));
    let turn: Move = serde_json::from_value(json!({"bodies": ["B"], "translate": [0, 0, 0],
        "rotate_axis": [0, 0, 1], "angle": "90 deg",
        "rotate_about": {"type": "edge", "at": [1, 2, 3]}}))
    .unwrap();
    assert!(matches!(turn.rotate_about, Some(GeoRef::Edge { .. })));
    let recognized: SheetRecognize =
        serde_json::from_value(json!({"body": "Plate", "face": [1, 2, 3], "rule": "R1"})).unwrap();
    assert_eq!(recognized.face, Some([1.0, 2.0, 3.0]));
    assert!(recognized.skip.is_empty() && recognized.bends.is_empty());
    let convert: SheetConvert = serde_json::from_value(json!({"body": "Box", "face": [0, 0, 0],
        "faces": [[1, 0, 0]], "engrave": [[2, 0, 0]], "direction": "outside"}))
    .unwrap();
    assert_eq!(convert.faces.len(), 1);
    assert_eq!(convert.engrave.len(), 1);
    assert_eq!(convert.direction, "outside");
    let records: Import =
        serde_json::from_value(json!({"file": "part.rec", "step": "", "records": {"bodies": []}}))
            .unwrap();
    assert!(records.has_records());
    let step: Import = serde_json::from_value(json!({"file": "part.step", "step": "ISO"})).unwrap();
    assert!(!step.has_records());
}

/// Designs before format 52 took Through All's side from Direction alone:
/// as they are read, every Through All extrude (not one to an object, not
/// another kind) gets `through_all_by_direction`, as SolidCraft's format 76
/// gives it them; format 52 and later designs are left as they are, and a
/// newer design's own flag is read (mitcad#4458).
#[test]
fn through_all_extrudes_before_format_52_take_the_side_from_direction() {
    use crate::kinds::Extrude;
    let design = |format: &str, flagged: bool| {
        let mut through =
            json!({"distance": "-44 mm", "direction": "negative", "through_all": true});
        if flagged {
            through["through_all_by_direction"] = json!(true);
        }
        json!({"format": format, "name": "T", "params": [], "features": [
            {"id": 1, "name": "Sketch1", "type": "sketch",
             "plane": {"type": "origin", "name": "XY"},
             "sketch": {"points": [], "curves": [], "constraints": []}},
            {"id": 2, "name": "Cut1", "type": "extrude", "sketch": 1, "operation": "cut",
             "extent": through},
            {"id": 3, "name": "Cut2", "type": "extrude", "sketch": 1, "operation": "cut",
             "extent": {"distance": "-44 mm", "direction": "negative"}},
            {"id": 4, "name": "Cut3", "type": "extrude", "sketch": 1, "operation": "cut",
             "extent": {"distance": "0", "through_all": true, "to": [0.0, 0.0, 30.0]}}]})
    };
    let marked = |file: &SolidcraftFile| -> Vec<bool> {
        file.design.features[1..]
            .iter()
            .map(|f| {
                f.typed::<Extrude>()
                    .unwrap()
                    .extent
                    .through_all_by_direction
            })
            .collect()
    };
    let old = SolidcraftFile::from_value(design("solidcraft/51", false)).unwrap();
    assert_eq!(marked(&old), [true, false, false]);
    assert!(
        old.upgrades
            .iter()
            .any(|u| u == "through-all-side-by-direction"),
        "{:?}",
        old.upgrades
    );
    // The step is format 76's: it runs on a design of formats 52 to 75 too,
    // and leaves its extrudes as they are.
    let new = SolidcraftFile::from_value(design("solidcraft/52", false)).unwrap();
    assert_eq!(marked(&new), [false, false, false]);
    let newer = SolidcraftFile::from_value(design("solidcraft/76", false)).unwrap();
    assert_eq!(marked(&newer), [false, false, false]);
    assert!(
        !newer
            .upgrades
            .iter()
            .any(|u| u == "through-all-side-by-direction")
    );
    let flagged = SolidcraftFile::from_value(design("solidcraft/63", true)).unwrap();
    assert_eq!(marked(&flagged), [true, false, false]);
    // A surface extrude is not marked, as SolidCraft leaves it.
    let mut v = json!({"features": [
        {"type": "surface_extrude", "extent": {"distance": "-5 mm", "through_all": true}},
        {"type": "sketch"}]});
    let before = v.clone();
    steps::through_all_side_by_direction::step(&mut v).unwrap();
    assert_eq!(v, before);
}
