// SPDX-License-Identifier: MIT
//! Tests of the feature history reader on streams laid out as the files
//! lay them out (`testdata`), in the older and the newer layout.

use super::archive;
use super::design::{Kind, design};
use super::sketch::{self, Curve};
use super::testdata::{Segment, Stream, TOP};

/// A plate: a 40 × 100 mm rectangle on the top plane extruded 3 mm, then a
/// circle of radius 5 mm and a half-round slot end cut through 3 mm on
/// the front plane.
fn plate(newer: bool) -> Vec<u8> {
    let mut s = Stream::new(newer);
    s.declare("moCommentsFolder_c");
    s.name("Comments", 0x4000_0000);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
        &[
            Segment::Line(0, 3),
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(3, 1),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    s.declare("moExtrusion_c");
    s.name("Boss-Extrude1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.003);
    // Later objects of the sketch and extrusion classes: references.
    s.reference(0x10);
    s.name("Sketch2", 0x4000_0000);
    s.sketch(
        &[
            (0.02, 0.05),
            (0.025, 0.05),
            (0.01, 0.02),
            (0.01, 0.03),
            (0.01, 0.025),
            (0.01, 0.03),
        ],
        &[
            Segment::Arc(1, 1, 1, 0),
            // The same arc in both senses: kept once.
            Segment::Arc(2, 3, 1, 4),
            Segment::Arc(3, 2, -1, 4),
            // An arc whose ends are not at one distance from its centre.
            Segment::Arc(2, 0, 1, 4),
            // A point number past the points.
            Segment::Line(0, 9),
        ],
        // A plane parallel to the front plane 20 mm along its normal: the
        // translation without a rotation is stored the other way round.
        None,
        [0.0, 0.0, -0.02],
    );
    s.reference(0x20);
    s.name("Cut-Extrude1", 0x4000_01ca);
    // Through all, against the sketch's normal.
    s.end_condition(1, true);
    s.reference(0x30);
    s.dimension("D1", 0.003);
    s.bytes
}

#[test]
fn nodes_classes_and_dimensions() {
    for newer in [false, true] {
        let d = plate(newer);
        let nodes = archive::nodes(&d);
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Comments",
                "Sketch1",
                "Boss-Extrude1",
                "D1",
                "Sketch2",
                "Cut-Extrude1",
                "D1"
            ]
        );
        let class = |i: usize| nodes[i].class.as_deref();
        assert_eq!(class(0), Some("moCommentsFolder_c"));
        assert_eq!(class(1), Some("moProfileFeature_c"));
        // The reference takes the class its default name suggests.
        assert_eq!(class(4), Some("moProfileFeature_c"));
        assert_eq!(nodes[4].reference, Some(0x10));
        assert_eq!(nodes[2].extrusion(), Some(false));
        assert_eq!(nodes[5].extrusion(), Some(true));
        assert_eq!(nodes[1].extrusion(), None);
        assert_eq!(archive::dimension_value(&d, &nodes[3]), Some(0.003));
        assert_eq!(archive::dimension_value(&d, &nodes[6]), Some(0.003));
    }
}

#[test]
fn references_follow_the_declaration_order() {
    // Fillet_c declared, then Chamfer_c and an annotation class; a
    // reference is tied by its default name among the classes its index
    // allows, or left open when the name tells nothing and more than one
    // class could be meant.
    let node = |name: &str, class: Option<&str>, reference: Option<u32>| archive::Node {
        name: name.into(),
        class: class.map(Into::into),
        reference,
        start: 0,
        end: 0,
        code: 0,
        id: 0,
    };
    let mut nodes = vec![
        node("Fillet1", Some("Fillet_c"), None),
        node("Chamfer1", Some("Chamfer_c"), None),
        node("DetailItem1", Some("moNoteData_c"), None),
        node("Chamfer2", None, Some(40)),
        node("Fillet2", None, Some(10)),
        node("Chamfer3", None, Some(40)),
        // Renamed: either the annotation's class or none known yet.
        node("My feature", None, Some(60)),
        node("DetailItem2", None, Some(60)),
    ];
    archive::resolve(&mut nodes);
    let classes: Vec<Option<&str>> = nodes.iter().map(|n| n.class.as_deref()).collect();
    assert_eq!(
        classes,
        [
            Some("Fillet_c"),
            Some("Chamfer_c"),
            Some("moNoteData_c"),
            Some("Chamfer_c"),
            Some("Fillet_c"),
            Some("Chamfer_c"),
            Some("moNoteData_c"),
            Some("moNoteData_c"),
        ]
    );
}

/// A sheet metal part's tree with Russian default names (mitcad#4551, the
/// reporter's part of GitHub #1529 laid out so): its planes, its base
/// flange's later bends, sketch, fillet and hole are references whose
/// names no English default name matches. The planes, the sketch and the
/// fillet take their class by their Russian default names, the bends and
/// the hole by an earlier node named alike but for its numbers; the hole's
/// parameter, whose class no node declares, stays open (and is a
/// parameter by its name, not a feature).
#[test]
fn references_by_russian_names_and_by_names_alike() {
    let node = |name: &str, class: Option<&str>, reference: Option<u32>| archive::Node {
        name: name.into(),
        class: class.map(Into::into),
        reference,
        start: 0,
        end: 0,
        code: 0,
        id: 0x10,
    };
    let mut nodes = vec![
        node("Спереди", Some("moRefPlane_c"), None),
        node("Сверху", None, Some(406)),
        node("Справа", None, Some(406)),
        node("Исходная точка", Some("moOriginProfileFeature_c"), None),
        node("Эскиз1", Some("moProfileFeature_c"), None),
        node("Листовой металл", Some("moTemplateSheetMetal_c"), None),
        node("Базовая кромка1", Some("moSMBaseFlange_c"), None),
        node("Основание1", Some("moSketchBend_c"), None),
        node("Основание2", None, Some(571)),
        node("Основание3", None, Some(571)),
        node("Эскиз6", None, Some(428)),
        node("Скругление1", Some("Fillet_c"), None),
        node("Скругление2", None, Some(1020)),
        node("Диаметр отверстия Ø6.1 (6.1)1", Some("moHoleWzd_c"), None),
        archive::Node {
            id: u32::MAX,
            ..node("Диаметр сквозного отверстия", None, Some(264))
        },
        node("Диаметр отверстия Ø3.0 (3)1", None, Some(1763)),
    ];
    archive::resolve(&mut nodes);
    let class = |name: &str| {
        nodes
            .iter()
            .find(|n| n.name == name)
            .and_then(|n| n.class.as_deref())
    };
    assert_eq!(class("Сверху"), Some("moRefPlane_c"));
    assert_eq!(class("Справа"), Some("moRefPlane_c"));
    assert_eq!(class("Основание2"), Some("moSketchBend_c"));
    assert_eq!(class("Основание3"), Some("moSketchBend_c"));
    assert_eq!(class("Эскиз6"), Some("moProfileFeature_c"));
    assert_eq!(class("Скругление2"), Some("Fillet_c"));
    assert_eq!(class("Диаметр отверстия Ø3.0 (3)1"), Some("moHoleWzd_c"));
    assert_eq!(class("Диаметр сквозного отверстия"), None);
    assert!(archive::parameter_name("Диаметр сквозного отверстия"));
    assert!(archive::parameter_name("Глубина сквозного отверстия"));
    assert!(!archive::parameter_name("Диаметр отверстия Ø3.0 (3)1"));
    // Unresolved, the planes and the sheet metal and flat pattern nodes
    // still change no body by their names.
    for name in [
        "Сверху",
        "Плоскость2",
        "Листовой металл3",
        "Развертка2",
        "Плоское состояние-<Основание2>1",
    ] {
        assert!(archive::passive_name(name), "{name}");
    }
    assert!(!archive::passive_name("Основание2"));
}

#[test]
fn a_parameter_reference_leaves_room_for_a_later_feature() {
    // A revolution's angle, a fillet, a cut and a pattern's count declare
    // their classes in that order; the pattern's angle (1313) lies below
    // the later fillet's class (1317), below the cut's (1481): it is the
    // angle's class, not the integer one declared last, and the fillet
    // gets its class (one at a time, the last parameter class left the
    // fillet of an unknown type).
    let node = |name: &str, class: Option<&str>, reference: Option<u32>| archive::Node {
        name: name.into(),
        class: class.map(Into::into),
        reference,
        start: 0,
        end: 0,
        code: 0,
        id: u32::MAX,
    };
    let mut nodes = vec![
        node("D1", Some("moLengthParameter_c"), None),
        node("D1", Some("moAngleParameter_c"), None),
        node("Fillet1", Some("Fillet_c"), None),
        node("Cut-Extrude1", Some("moICE_c"), None),
        node("D1", Some("moIntegerParameter_c"), None),
        node("D2", None, Some(345)),
        node("D2", None, Some(1313)),
        node("Cut-Extrude2", None, Some(1481)),
        node("Fillet2", None, Some(1317)),
    ];
    archive::resolve(&mut nodes);
    let class = |i: usize| nodes[i].class.as_deref();
    assert_eq!(class(5), Some("moLengthParameter_c"));
    assert_eq!(class(6), Some("moAngleParameter_c"));
    assert_eq!(class(7), Some("moICE_c"));
    assert_eq!(class(8), Some("Fillet_c"));
}

/// Default names the class hints did not know (mitcad#2930): a hole
/// wizard's hole named by its type (`CBORE for …`), an older save's
/// extrusion class (`moBoss_c`) and an Italian part's planes. Each
/// reference could take more than one class declared before it, and no
/// node named alike declared one, so they stayed of an unknown type.
#[test]
fn hole_types_older_extrusions_and_italian_planes_take_their_class() {
    let node = |name: &str, class: Option<&str>, reference: Option<u32>| archive::Node {
        name: name.into(),
        class: class.map(Into::into),
        reference,
        start: 0,
        end: 0,
        code: 0,
        id: 7,
    };
    // A counterbore after an extrusion and a countersink: the extrusion's
    // class or the hole's.
    let mut nodes = vec![
        node("Boss-Extrude1", Some("moExtrusion_c"), None),
        node("CSK for M5 SFHCS1", Some("moHoleWzd_c"), None),
        node("CBORE for M8 Hex Socket Head Cap Screw1", None, Some(40)),
        node("CBORE SLOT for M6 Hex Head Bolt1", None, Some(40)),
    ];
    archive::resolve(&mut nodes);
    assert_eq!(nodes[2].class.as_deref(), Some("moHoleWzd_c"));
    assert_eq!(nodes[3].class.as_deref(), Some("moHoleWzd_c"));

    // The second extrusion of a part whose first declares `moBoss_c`: no
    // class at all before.
    let mut nodes = vec![
        node("Boss-Extrude1", Some("moBoss_c"), None),
        node("Fillet1", Some("Fillet_c"), None),
        node("Boss-Extrude2", None, Some(30)),
    ];
    archive::resolve(&mut nodes);
    assert_eq!(nodes[2].class.as_deref(), Some("moBoss_c"));

    // An Italian part's top and right planes and a plane of its own, after
    // the folders and the front plane.
    let mut nodes = vec![
        node("Commenti", Some("moCommentsFolder_c"), None),
        node("Sensori", Some("moSensorFolder_c"), None),
        node("Piano frontale", Some("moRefPlane_c"), None),
        node("Piano superiore", None, Some(60)),
        node("Piano destro", None, Some(60)),
        node("Piano1", None, Some(60)),
    ];
    archive::resolve(&mut nodes);
    for n in &nodes[3..] {
        assert_eq!(n.class.as_deref(), Some("moRefPlane_c"), "{}", n.name);
    }
}

#[test]
fn sketch_points_curves_and_plane() {
    for newer in [false, true] {
        let d = plate(newer);
        let nodes = archive::nodes(&d);
        let s = sketch::read(&d, nodes[1].end, nodes[2].start);
        assert_eq!(s.points.len(), 4);
        assert_eq!(s.points[1], sketch::Point { x: 0.04, y: -0.1 });
        assert_eq!(
            s.curves,
            [
                Curve::Line { start: 0, end: 3 },
                Curve::Line { start: 0, end: 2 },
                Curve::Line { start: 2, end: 1 },
                Curve::Line { start: 3, end: 1 },
            ]
        );
        assert_eq!((s.unread, s.inconsistent), (0, 0));
        let f = s.frame.expect("the plane is read");
        assert_eq!(f.axis(0), [1.0, 0.0, 0.0]);
        assert_eq!(f.axis(1), [0.0, 0.0, -1.0]);
        assert_eq!(f.axis(2), [0.0, 1.0, 0.0]);

        let s = sketch::read(&d, nodes[4].end, nodes[5].start);
        assert_eq!(s.points.len(), 6);
        assert_eq!(
            s.curves,
            [
                Curve::Circle { center: 0, seam: 1 },
                Curve::Arc {
                    start: 2,
                    end: 3,
                    center: 4
                },
            ]
        );
        assert_eq!(s.inconsistent, 2);
        let f = s.frame.expect("the plane is read");
        assert_eq!(f.axis(2), [0.0, 0.0, 1.0]);
        assert_eq!(f.origin, [0.0, 0.0, 0.02]);
    }
}

/// A cut the user named `1` (all digits, as some parameters are named) is
/// a feature, which a parameter is not: it has a feature id (mitcad#2930:
/// bars whose first slot pocket was named so lost it).
#[test]
fn a_cut_named_with_digits_is_a_feature() {
    let utf16 = |s: &str| -> Vec<u8> {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut out = vec![0xff, 0xfe, 0xff, u8::try_from(units.len()).unwrap()];
        out.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        out
    };
    let d = plate(true);
    let (from, to) = (utf16("Cut-Extrude1"), utf16("1"));
    let at = d.windows(from.len()).position(|w| w == from).unwrap();
    let d: Vec<u8> = [&d[..at], &to[..], &d[at + from.len()..]].concat();
    let nodes = archive::nodes(&d);
    let cut = nodes.iter().find(|n| n.name == "1").unwrap();
    assert_eq!(cut.extrusion(), Some(true));
    let design = design(&d, "plate");
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|i| i["name"] == "1" && i["objectType"] == "ExtrudeFeature"),
        "{items:?}"
    );
}

/// A body saved from another part says so: the file keeps that part's
/// path, not its body (mitcad#2930).
#[test]
fn a_body_of_another_part_says_the_file_does_not_keep_it() {
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.declare("moSavedExtBody_c");
    s.named("Other part body", 0xc000_0000, 0x40);
    d.extend_from_slice(&s.bytes[2..]);
    let design = design(&d, "plate");
    let f = design
        .features
        .iter()
        .find(|f| f.name == "Other part body")
        .expect("the node is read");
    assert!(!f.translated);
    assert!(
        f.notes[0].contains("another part") && f.notes[0].contains("does not keep"),
        "{:?}",
        f.notes
    );
}

#[test]
fn design_of_sketches_and_extrusions() {
    let d = plate(true);
    let design = design(&d, "plate");
    assert!(design.replayable());
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let types: Vec<&str> = items
        .iter()
        .map(|i| i["objectType"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        ["Sketch", "ExtrudeFeature", "Sketch", "ExtrudeFeature"]
    );
    let sketch = &items[0]["detail"];
    // Centimetres.
    assert_eq!(
        sketch["points"][1]["xyz"],
        serde_json::json!([4.0, -10.0, 0.0])
    );
    assert_eq!(sketch["referencePlane"]["origin"], "XZ");
    assert_eq!(
        sketch["model_frame"]["sketch_to_model"][2],
        serde_json::json!([0.0, -1.0, 0.0, 0.0])
    );
    let first = &items[1]["detail"];
    assert_eq!(first["operation"], "NewBodyFeatureOperation");
    assert_eq!(first["extentOne"]["distance"]["value"], 0.3);
    assert_eq!(first["profile"][0]["sketch_timeline_index"], 0);
    assert_eq!(items[3]["detail"]["operation"], "CutFeatureOperation");
    // Through all; a cut goes against its sketch's normal, the reverse
    // flag turns it along the front plane's normal.
    assert_eq!(
        items[3]["detail"]["extentOne"]["_type"],
        "ThroughAllExtentDefinition"
    );
    assert_eq!(items[3]["detail"]["extentOne"]["isPositiveDirection"], true);
    assert_eq!(
        items[3]["_f3d"]["extrude"]["direction_vector"],
        serde_json::json!([0.0, 0.0, 1.0])
    );
    // The first along the top plane's normal.
    assert_eq!(
        items[1]["_f3d"]["extrude"]["direction_vector"],
        serde_json::json!([0.0, 1.0, 0.0])
    );
    assert_eq!(items[3]["detail"]["profile"][0]["sketch"], "Sketch2");
    let circle = &items[2]["detail"]["curves"][0];
    assert_eq!(circle["type"], "SketchCircle");
    assert!((circle["radius"].as_f64().unwrap() - 0.5).abs() < 1e-12);
    let arc = &items[2]["detail"]["curves"][1]["geometry"];
    assert!(arc["endAngle"].as_f64().unwrap() > arc["startAngle"].as_f64().unwrap());
    assert_eq!(design.last_modelling_item, Some(3));
    assert_eq!(design.modelling_items(), 2);
    let counts = design.counts();
    assert_eq!(counts["sketch"], (2, 2));
    assert_eq!(counts["extrude"], (2, 2));
}

/// A 5 mm hole 3 mm deep in the plate's top face: its placement sketch has
/// the centre and another point; the stored body's cylinder tells which.
#[test]
fn a_hole_on_the_stored_bodys_cylinder() {
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.declare("moHoleWzd_c");
    s.name("Ø5.0 (5) Diameter Hole1", 0x4000_0000);
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    // The top face at y = 3 mm: origin -R·t.
    s.sketch(
        &[(0.01, -0.02), (0.0, 0.0)],
        &[],
        Some(TOP),
        [0.0, 0.0, -0.003],
    );
    s.declare("moLengthParameter_c");
    s.dimension("Hole Dia.", 0.005);
    s.reference(0x60);
    s.dimension("Hole Depth", 0.003);
    s.declare("moAngleParameter_c");
    s.dimension("Drill Angle", 2.0);
    d.extend_from_slice(&s.bytes[2..]);
    let mut stored = super::design::StoredFaces {
        cylinders: vec![super::design::Cylinder {
            origin: [0.01, 0.0, 0.02],
            axis: [0.0, 1.0, 0.0],
            radius: 0.0025,
            features: [None; 4],
        }],
        // The top face.
        planes: vec![super::design::Plane {
            origin: [0.0, 0.003, 0.0],
            normal: [0.0, 1.0, 0.0],
        }],
        ..Default::default()
    };
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let hole = items.last().unwrap();
    assert_eq!(hole["objectType"], "HoleFeature");
    // Its placement sketch is the hole's own, no item.
    assert!(items.iter().all(|i| i["name"] != "Sketch3"));
    let h = &hole["detail"];
    assert_eq!(h["holeType"], "SimpleHoleType");
    assert_eq!(h["operation"], "CutFeatureOperation");
    assert!((h["holeDiameter"]["value"].as_f64().unwrap() - 0.5).abs() < 1e-12);
    assert!((h["extentDefinition"]["distance"]["value"].as_f64().unwrap() - 0.3).abs() < 1e-12);
    assert_eq!(h["tipAngle"]["value"], 2.0);
    let positions = h["_f3d_positions"].as_array().unwrap();
    assert_eq!(positions.len(), 1);
    let p: Vec<f64> = positions[0]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!((p[0] - 1.0).abs() < 1e-9 && (p[1] - 0.3).abs() < 1e-9 && (p[2] - 2.0).abs() < 1e-9);
    assert_eq!(h["_ipt_direction"], serde_json::json!([0.0, 1.0, 0.0]));
    assert_eq!(design.counts()["hole"], (1, 1));
    // On the stored top face: no plane of its own.
    assert!(h.get("holePositionDefinition").is_none());
    assert_eq!(design.modelling_items(), 3);
    // Not on a stored planar face (drilled into a cylinder from a tangent
    // plane): it starts on its sketch's plane, a construction plane item
    // before it.
    stored.planes.clear();
    let design = super::design::design_with(&d, "plate", &stored);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let n = items.len();
    assert_eq!(items[n - 2]["objectType"], "ConstructionPlane");
    assert_eq!(
        items[n - 2]["detail"]["geometry"]["normal"],
        serde_json::json!([0.0, 1.0, 0.0])
    );
    assert_eq!(
        items[n - 1]["detail"]["holePositionDefinition"]["planarEntity"]["timeline_index"],
        items[n - 2]["index"]
    );
    // The plane offset 0 from the plane at its place (the face there when
    // the hole comes, a face a later feature took away, mitcad#2929).
    let def = &items[n - 2]["detail"]["definition"];
    assert_eq!(def["_type"], "ConstructionPlaneOffsetDefinition");
    assert_eq!(def["offset"]["value"], 0.0);
    assert_eq!(
        def["planarEntity"]["geometry"]["origin"],
        items[n - 2]["detail"]["geometry"]["origin"]
    );
    assert_eq!(
        def["planarEntity"]["geometry"]["normal"],
        serde_json::json!([0.0, 1.0, 0.0])
    );
    assert_eq!(design.modelling_items(), 3);
    // Without the stored cylinder its size is no stored cylinder's: it
    // changed nothing in the file (it failed there). Its centres are its
    // placement sketch's own points, and it comes in suppressed with its
    // definition, marked failed (mitcad#2929).
    let design = super::design::design_with(&d, "plate", &Default::default());
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let hole = items.last().unwrap();
    assert_eq!(hole["objectType"], "HoleFeature");
    assert_eq!(hole["isSuppressed"], true);
    assert_eq!(hole["healthState"], super::design::FAILED_IN_FILE);
    assert_eq!(
        hole["detail"]["_f3d_positions"].as_array().map(Vec::len),
        Some(2)
    );
    assert!(design.replayable(), "{:?}", design.features);
}

#[test]
fn an_untranslated_feature_stops_the_replay() {
    let mut d = plate(false);
    let mut s = Stream::new(false);
    s.declare("Fillet_c");
    s.name("Fillet1", 0x4000_0000);
    d.extend_from_slice(&s.bytes[2..]);
    let design = design(&d, "plate");
    assert!(!design.replayable());
    let fillet = design.features.last().unwrap();
    assert_eq!(fillet.kind, Kind::Other("fillet"));
    assert!(!fillet.translated);
}

/// The import's report of a history and its warning (mitcad#4551): a part
/// whose history is not read, one whose features are not translated and
/// one without a feature that makes a body each give the reason, and a
/// warning with it; a history kept, or not looked for, gives none.
#[test]
fn a_history_not_kept_gives_its_reason_as_a_warning() {
    use super::{not_read, not_used_warning, read_report};
    use serde_json::{Value, json};
    // Not read.
    let history = not_read("the part keeps no feature tree for its configuration");
    assert_eq!(history["read"], false);
    assert_eq!(
        not_used_warning(&history).as_deref(),
        Some(
            "the feature history is not used: the part keeps no feature tree for its configuration"
        )
    );
    // A plate's sketch and extrusion, then a fillet not translated.
    let mut d = plate(false);
    let mut s = Stream::new(false);
    s.declare("Fillet_c");
    s.name("Fillet1", 0x4000_0000);
    d.extend_from_slice(&s.bytes[2..]);
    let history = read_report(&design(&d, "plate"), "Default");
    assert_eq!(history["read"], true);
    assert_eq!(history["configuration"], "Default");
    assert_eq!(history["replayable"], false);
    assert_eq!(history["replayed"], false);
    assert_eq!(
        history["reason"],
        "features that change the bodies are not translated yet"
    );
    assert_eq!(
        history["counts"]["fillet"],
        json!({"read": 1, "translated": 0})
    );
    let fillet = history["features"]
        .as_array()
        .and_then(|f| f.iter().find(|f| f["name"] == "Fillet1"))
        .expect("the fillet is listed");
    assert_eq!(fillet["kind"], "fillet");
    assert_eq!(fillet["translated"], false);
    assert!(fillet["notes"].as_array().is_some_and(|n| !n.is_empty()));
    assert_eq!(
        not_used_warning(&history).as_deref(),
        Some(
            "the feature history is not used: features that change the bodies are not translated yet"
        )
    );
    // A sketch alone.
    let mut s = Stream::new(false);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    let history = read_report(&design(&s.bytes, "sketch"), "Default");
    assert_eq!(
        history["reason"],
        "the history holds no feature that makes a body"
    );
    assert!(not_used_warning(&history).is_some());
    // The plate alone can be replayed: no reason yet; once kept, no
    // warning; not looked for, none either.
    let mut history = read_report(&design(&plate(true), "plate"), "Default");
    assert_eq!(history["replayable"], true);
    assert!(history.get("reason").is_none());
    history["replayed"] = json!(true);
    assert_eq!(not_used_warning(&history), None);
    assert_eq!(not_used_warning(&Value::Null), None);
}

/// A ring: a rectangle beside a centre line on the sketch's y axis,
/// revolved a full turn about the centre line.
#[test]
fn a_revolution_about_its_centre_line() {
    for newer in [false, true] {
        let mut s = Stream::new(newer);
        s.declare("moProfileFeature_c");
        s.name("Sketch1", 0x4000_0000);
        s.sketch(
            &[
                (0.01, 0.0),
                (0.02, 0.0),
                (0.02, 0.005),
                (0.01, 0.005),
                (0.0, -0.01),
                (0.0, 0.01),
            ],
            &[
                Segment::Line(0, 1),
                Segment::Line(1, 2),
                Segment::Line(2, 3),
                Segment::Line(3, 0),
                Segment::CenterLine(4, 5),
            ],
            Some(TOP),
            [0.0, 0.0, 0.0],
        );
        s.declare("moRevolution_c");
        s.name("Revolve1", 0x4000_0000);
        // A handle of another kind first, then the axis: line 5.
        s.line_handle(9);
        s.line_handle(5);
        s.declare("moAngleParameter_c");
        s.dimension("D1", std::f64::consts::TAU);
        let nodes = archive::nodes(&s.bytes);
        let sk = sketch::read(&s.bytes, nodes[0].end, nodes[1].start);
        assert_eq!(sk.construction, [false, false, false, false, true]);
        assert_eq!(sk.line_ids, [Some(1), Some(2), Some(3), Some(4), Some(5)]);
        let design = design(&s.bytes, "ring");
        assert!(design.replayable());
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        // The centre line is the axis: drawn geometry, as the file closes
        // a profile left open towards the axis along it.
        let curves = &items[0]["detail"]["curves"];
        assert!(curves[4].get("isConstruction").is_none());
        assert!(curves[0].get("isConstruction").is_none());
        let revolve = &items[1]["detail"];
        assert_eq!(revolve["axis"]["kind"], "sketch_entity");
        assert_eq!(revolve["axis"]["id"], "c4");
        assert_eq!(revolve["axis"]["sketch_timeline_index"], 0);
        assert_eq!(
            revolve["extentDefinition"]["angle"]["value"],
            std::f64::consts::TAU
        );
        assert!(design.features[1].notes.is_empty());
    }
}

#[test]
fn a_sketch_without_its_plane_is_not_translated() {
    let mut s = Stream::new(false);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.bytes.extend_from_slice(&[0; 64]);
    s.declare("moExtrusion_c");
    s.name("Boss-Extrude1", 0x4000_0140);
    s.end_condition(0, false);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.01);
    let design = design(&s.bytes, "part");
    assert!(!design.replayable());
    assert!(!design.features[0].translated);
    assert!(!design.features[1].translated);
}

/// The hole's feature id and stamp in the patterns' tests.
const HOLE: (u32, u32) = (70, 0x5470_314f);

/// The plate with a 5 mm hole (id 70) at (10, 3, 20) mm in its top face,
/// and the stored faces that place it; the hole is timeline item 4.
fn holed_plate(newer: bool) -> (Vec<u8>, super::design::StoredFaces) {
    let mut d = plate(newer);
    let mut s = Stream::new(newer);
    s.declare("moHoleWzd_c");
    s.named("Ø5.0 (5) Diameter Hole1", 0x4000_0000, HOLE.0);
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    s.declare("moLengthParameter_c");
    s.dimension("Hole Dia.", 0.005);
    s.reference(0x60);
    s.dimension("Hole Depth", 0.003);
    d.extend_from_slice(&s.bytes[2..]);
    let stored = super::design::StoredFaces {
        cylinders: vec![super::design::Cylinder {
            origin: [0.01, 0.0, 0.02],
            axis: [0.0, 1.0, 0.0],
            radius: 0.0025,
            features: [None; 4],
        }],
        planes: vec![super::design::Plane {
            origin: [0.0, 0.003, 0.0],
            normal: [0.0, 1.0, 0.0],
        }],
        ..Default::default()
    };
    (d, stored)
}

/// A linear pattern (id 75) of the hole: three along x at 10 mm, two
/// against z at 20 mm. Its face ids name the hole (and a plane, which is
/// no feature); its second direction's flag is set.
#[test]
fn a_linear_pattern_of_a_hole() {
    for newer in [false, true] {
        let (mut d, stored) = holed_plate(newer);
        let mut s = Stream::new(newer);
        s.declare("moLPattern_c");
        s.named("LPattern1", 0xc000_0000, 75);
        let own = (75, 0x5470_31b1);
        s.face_copy(own, HOLE, 2);
        s.face_copy(own, (2, 0x7d00_0000), 1);
        s.face_copy(own, HOLE, 3);
        s.declare("moIntegerParameter_c");
        s.integer("D1", 3);
        s.reference(0x70);
        s.integer("D2", 2);
        s.declare("ParallelPlaneDistanceDim_c");
        s.dimension("D3", 0.01);
        s.reference(0x72);
        s.dimension("D4", 0.02);
        s.directions(
            [false, true],
            &[
                ([-0.02, 0.003, 0.05], [1.0, 0.0, 0.0]),
                ([-0.02, 0.003, -0.05], [0.0, 0.0, 1.0]),
            ],
        );
        d.extend_from_slice(&s.bytes[2..]);
        let design = super::design::design_with(&d, "plate", &stored);
        assert!(design.replayable(), "{:?}", design.features);
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        assert_eq!(items[4]["objectType"], "HoleFeature");
        let pattern = &items[5];
        assert_eq!(pattern["objectType"], "RectangularPatternFeature");
        assert_eq!(pattern["name"], "LPattern1");
        let p = &pattern["detail"];
        assert_eq!(
            p["inputEntities"],
            serde_json::json!([{"kind": "feature", "objectType": "HoleFeature",
                                "name": "Ø5.0 (5) Diameter Hole1", "timeline_index": 4}])
        );
        assert_eq!(p["patternEntityType"], "FeaturesPatternType");
        assert_eq!(p["quantityOne"]["value"], 3.0);
        assert_eq!(p["quantityOne"]["unit"], "");
        assert!((p["distanceOne"]["value"].as_f64().unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(p["directionOne"], serde_json::json!([1.0, 0.0, 0.0]));
        assert_eq!(p["quantityTwo"]["value"], 2.0);
        assert!((p["distanceTwo"]["value"].as_f64().unwrap() - 2.0).abs() < 1e-12);
        assert_eq!(p["directionTwo"], serde_json::json!([0.0, 0.0, -1.0]));
        // The tool moved first, rebuilt in place where that fails.
        assert_eq!(p["_ipt_compute"], "undecoded");
        assert_eq!(design.counts()["linear pattern"], (1, 1));
        assert_eq!(design.last_modelling_item, Some(5));
    }
}

/// A circular pattern (id 228) of the hole about a vertical line through
/// (20, 0, -50) mm: three at 45°, then a full turn of four.
#[test]
fn a_circular_pattern_of_a_hole() {
    // The last: spaced equally, only the count times the spacing kept.
    for (count, spacing, total, equal) in [
        (
            3,
            std::f64::consts::FRAC_PI_4,
            std::f64::consts::FRAC_PI_2,
            false,
        ),
        (4, std::f64::consts::FRAC_PI_2, std::f64::consts::TAU, false),
        (8, std::f64::consts::FRAC_PI_4, std::f64::consts::TAU, true),
    ] {
        let (mut d, stored) = holed_plate(true);
        let mut s = Stream::new(true);
        s.declare("moCirPattern_c");
        s.named("CirPattern1", 0xc000_0000, 228);
        s.face_copy((228, 0x5470_3cce), HOLE, 2);
        s.declare("moIntegerParameter_c");
        s.integer("D1", count);
        s.declare("moAngleParameter_c");
        if !equal {
            s.dimension("D2", spacing);
            s.reference(0x75);
        }
        s.dimension("D3", f64::from(count) * spacing);
        s.directions([false, false], &[([0.02, 0.0, -0.05], [0.0, 1.0, 0.0])]);
        d.extend_from_slice(&s.bytes[2..]);
        let design = super::design::design_with(&d, "plate", &stored);
        assert!(design.replayable(), "{:?}", design.features);
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        let pattern = &items[5];
        assert_eq!(pattern["objectType"], "CircularPatternFeature");
        let p = &pattern["detail"];
        assert_eq!(p["inputEntities"][0]["timeline_index"], 4);
        assert_eq!(p["quantity"]["value"], f64::from(count));
        assert!((p["totalAngle"]["value"].as_f64().unwrap() - total).abs() < 1e-12);
        assert_eq!(p["totalAngle"]["unit"], "rad");
        assert_eq!(p["patternComputeOption"], "IdenticalPatternCompute");
        let axis = &p["axis"];
        assert_eq!(axis["kind"], "construction_axis");
        let origin: Vec<f64> = axis["geometry"]["origin"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert!((origin[0] - 2.0).abs() < 1e-12 && origin[1].abs() < 1e-12);
        assert!((origin[2] + 5.0).abs() < 1e-12);
        // Its flag unset: the copies turn the negative way about the
        // line the file keeps.
        assert_eq!(
            axis["geometry"]["direction"],
            serde_json::json!([0.0, -1.0, 0.0])
        );
        assert_eq!(design.counts()["circular pattern"], (1, 1));
    }
}

/// A circular pattern whose reverse flags are not where they are looked
/// for: a full turn is translated all the same, a partial one is not.
#[test]
fn a_circular_patterns_sense_matters_only_when_partial() {
    for (count, spacing, translated) in [
        (4, std::f64::consts::FRAC_PI_2, true),
        (3, std::f64::consts::FRAC_PI_4, false),
    ] {
        let (mut d, stored) = holed_plate(true);
        let mut s = Stream::new(true);
        s.declare("moCirPattern_c");
        s.named("CirPattern1", 0xc000_0000, 228);
        s.face_copy((228, 0x5470_3cce), HOLE, 2);
        s.declare("moIntegerParameter_c");
        s.integer("D1", count);
        s.declare("moAngleParameter_c");
        s.dimension("D2", spacing);
        // The flags' bytes are not two flags and four zeros.
        s.directions([false, false], &[([0.02, 0.0, -0.05], [0.0, 1.0, 0.0])]);
        let at = s
            .bytes
            .windows(8)
            .position(|w| w == [0, 0, 0, 0, 0, 0, 0xa1, 0x89])
            .unwrap();
        s.bytes[at] = 7;
        d.extend_from_slice(&s.bytes[2..]);
        let design = super::design::design_with(&d, "plate", &stored);
        let last = design.features.last().unwrap();
        assert_eq!(last.translated, translated, "{:?}", last.notes);
        if !translated {
            assert_eq!(last.notes, ["the sense of its turn was not read"]);
        }
    }
}

/// A pattern whose face ids name no feature read, and one of a feature
/// that is not translated (a fillet whose edges the stored bodies do not
/// show): neither is translated.
#[test]
fn a_pattern_without_its_features_is_not_translated() {
    let pattern = |s: &mut Stream, id: u32, seed: (u32, u32)| {
        s.declare("moLPattern_c");
        s.named("LPattern1", 0xc000_0000, id);
        s.face_copy((id, 0x5470_4000), seed, 1);
        s.declare("moIntegerParameter_c");
        s.integer("D1", 2);
        s.reference(0x70);
        s.integer("D2", 1);
        s.declare("ParallelPlaneDistanceDim_c");
        s.dimension("D3", 0.01);
        s.reference(0x72);
        s.dimension("D4", 0.01);
        s.directions([false, false], &[([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])]);
    };
    let (mut d, stored) = holed_plate(true);
    let mut s = Stream::new(true);
    // A seed no node has.
    pattern(&mut s, 75, (99, 0x5470_3000));
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    let last = design.features.last().unwrap();
    assert_eq!(last.kind, Kind::Other("linear pattern"));
    assert!(!last.translated);
    assert_eq!(last.notes, ["the features it copies were not found"]);
    let (mut d, stored) = holed_plate(true);
    let mut s = Stream::new(true);
    s.declare("Fillet_c");
    s.named("Fillet1", 0x4000_0000, 80);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.001);
    pattern(&mut s, 81, (80, 0x5470_3100));
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    let last = design.features.last().unwrap();
    assert!(!last.translated);
    assert_eq!(last.notes, ["a feature it copies is not translated"]);
}

/// An older save: the pattern's face ids are with a later node, not in
/// its own span; a later feature's id there is no input.
#[test]
fn a_patterns_face_ids_after_its_span() {
    let (mut d, stored) = holed_plate(false);
    let mut s = Stream::new(false);
    s.declare("moLPattern_c");
    s.named("LPattern1", 0xc000_0000, 75);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 2);
    s.reference(0x70);
    s.integer("D2", 1);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D3", 0.01);
    s.reference(0x72);
    s.dimension("D4", 0.01);
    s.directions([false, false], &[([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])]);
    s.declare("moFtrFolder_c");
    s.named("Folder1", 0x4000_0000, 90);
    s.face_copy((90, 0x5470_5000), (75, 0x5470_31b1), 1);
    s.face_copy((75, 0x5470_31b1), HOLE, 2);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let p = &items[5]["detail"];
    assert_eq!(p["inputEntities"].as_array().unwrap().len(), 1);
    assert_eq!(p["inputEntities"][0]["timeline_index"], 4);
    assert_eq!(p["directionOne"], serde_json::json!([1.0, 0.0, 0.0]));
}

/// The stored bodies decide which way a direction goes: a copy of the
/// hole's face at the first place lies 10 mm against the line, whose flag
/// is not set; and a circular pattern's first copy turns the positive way
/// about its line, whose flag is not set either.
#[test]
fn the_stored_first_copies_decide_the_sense() {
    let square = |x: f64, z: f64| {
        vec![
            [x, 0.003, z],
            [x + 0.002, 0.003, z],
            [x + 0.002, 0.003, z + 0.002],
            [x, 0.003, z + 0.002],
        ]
    };
    let face = |id: Vec<i64>, x: f64, z: f64| super::faces::StoredFace {
        ids: vec![id],
        loops: vec![square(x, z)],
        ..Default::default()
    };
    let hole_face = vec![49, i64::from(HOLE.0), i64::from(HOLE.1), 0, 2];
    let copy_of = |pattern: i64, first: Vec<i64>| {
        let mut id = vec![57, pattern, 0x5470_4000, 0];
        id.extend(first);
        id.extend(hole_face.iter().copied());
        id
    };
    // Linear: the copy at x - 10 mm.
    let (mut d, mut stored) = holed_plate(true);
    stored.faces.push(face(hole_face.clone(), 0.01, 0.02));
    stored.faces.push(face(copy_of(75, vec![1, 0]), 0.0, 0.02));
    // The second place along the first direction: not a first copy.
    stored.faces.push(face(copy_of(75, vec![2, 0]), 0.03, 0.02));
    let mut s = Stream::new(true);
    s.declare("moLPattern_c");
    s.named("LPattern1", 0xc000_0000, 75);
    s.face_copy((75, 0x5470_4000), HOLE, 2);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 3);
    s.reference(0x70);
    s.integer("D2", 1);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D3", 0.01);
    s.reference(0x72);
    s.dimension("D4", 0.01);
    s.directions([false, false], &[([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert_eq!(
        items[5]["detail"]["directionOne"],
        serde_json::json!([-1.0, 0.0, 0.0])
    );
    // Circular, 90° about the y axis: the hole's face centred at (11, 21)
    // mm (x, z) turned to (-21, 11) mm is the positive way about -y.
    let (mut d, mut stored) = holed_plate(true);
    stored.faces.push(face(hole_face.clone(), 0.01, 0.02));
    let turned: Vec<[f64; 3]> = square(0.01, 0.02)
        .iter()
        .map(|p| [-p[2], p[1], p[0]])
        .collect();
    stored.faces.push(super::faces::StoredFace {
        ids: vec![copy_of(228, vec![1])],
        loops: vec![turned],
        ..Default::default()
    });
    let mut s = Stream::new(true);
    s.declare("moCirPattern_c");
    s.named("CirPattern1", 0xc000_0000, 228);
    s.face_copy((228, 0x5470_4000), HOLE, 2);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 3);
    s.declare("moAngleParameter_c");
    s.dimension("D2", std::f64::consts::FRAC_PI_2);
    s.directions([true, false], &[([0.0, 0.0, 0.0], [0.0, 1.0, 0.0])]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    // Flagged it would turn about +y; the stored copy turns about -y.
    assert_eq!(
        items[5]["detail"]["axis"]["geometry"]["direction"],
        serde_json::json!([0.0, -1.0, 0.0])
    );
}

/// Line blocks that are not where the stored copies are (a sketch line's,
/// in its sketch's coordinates): a circular pattern's axis is the circle
/// through a face and its first two copies, a linear pattern's direction
/// the way its first copy moves.
#[test]
fn a_patterns_axis_and_direction_from_its_stored_copies() {
    let face = |id: Vec<i64>, c: [f64; 3]| super::faces::StoredFace {
        ids: vec![id],
        loops: vec![vec![
            [c[0] - 0.001, c[1], c[2] - 0.001],
            [c[0] + 0.001, c[1], c[2] - 0.001],
            [c[0] + 0.001, c[1], c[2] + 0.001],
            [c[0] - 0.001, c[1], c[2] + 0.001],
        ]],
        ..Default::default()
    };
    let hole_face = vec![49, i64::from(HOLE.0), i64::from(HOLE.1), 0, 2];
    let copy_of = |pattern: i64, place: Vec<i64>| {
        let mut id = vec![57, pattern, 0x5470_4000, 0];
        id.extend(place);
        id.extend(hole_face.iter().copied());
        id
    };
    // Circular: the hole's face at (10, 3, 20) mm turned 90° at a time
    // the positive way about the vertical line through (10, 0, 0) mm (the
    // file's block names the line through the origin).
    let (mut d, mut stored) = holed_plate(true);
    stored
        .faces
        .push(face(hole_face.clone(), [0.01, 0.003, 0.02]));
    // About +y by 90°: (x, z) relative to the centre → (z, -x).
    stored
        .faces
        .push(face(copy_of(228, vec![1]), [0.03, 0.003, 0.0]));
    stored
        .faces
        .push(face(copy_of(228, vec![2]), [0.01, 0.003, -0.02]));
    let mut s = Stream::new(true);
    s.declare("moCirPattern_c");
    s.named("CirPattern1", 0xc000_0000, 228);
    s.face_copy((228, 0x5470_4000), HOLE, 2);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 3);
    s.declare("moAngleParameter_c");
    s.dimension("D2", std::f64::consts::FRAC_PI_2);
    s.directions([false, false], &[([0.0, 0.0, 0.0], [0.0, 1.0, 0.0])]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let g = &items[5]["detail"]["axis"]["geometry"];
    let origin: Vec<f64> = g["origin"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let direction: Vec<f64> = g["direction"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    // Through (1, *, 0) cm, along +y.
    assert!(
        (origin[0] - 1.0).abs() < 1e-9 && origin[2].abs() < 1e-9,
        "{origin:?}"
    );
    assert!((direction[1] - 1.0).abs() < 1e-9, "{direction:?}");
    // Linear: the copy 10 mm along z; the block's line along x.
    let (mut d, mut stored) = holed_plate(true);
    stored
        .faces
        .push(face(hole_face.clone(), [0.01, 0.003, 0.02]));
    stored
        .faces
        .push(face(copy_of(75, vec![1, 0]), [0.01, 0.003, 0.03]));
    let mut s = Stream::new(true);
    s.declare("moLPattern_c");
    s.named("LPattern1", 0xc000_0000, 75);
    s.face_copy((75, 0x5470_4000), HOLE, 2);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 2);
    s.reference(0x70);
    s.integer("D2", 1);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D3", 0.01);
    s.reference(0x72);
    s.dimension("D4", 0.01);
    s.directions([false, false], &[([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let v: Vec<f64> = items[5]["detail"]["directionOne"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!((v[2] - 1.0).abs() < 1e-9 && v[0].abs() < 1e-9, "{v:?}");
}

/// A partial circular pattern spaced equally (only `D3`, 90° for two
/// copies): its stored first copy turned by 90°, so the spacing is `D3 /
/// (n - 1)`, not `D3 / n`.
#[test]
fn a_partial_circular_pattern_spaced_equally() {
    let face = |id: Vec<i64>, c: [f64; 3]| super::faces::StoredFace {
        ids: vec![id],
        loops: vec![vec![
            [c[0] - 0.001, c[1], c[2] - 0.001],
            [c[0] + 0.001, c[1], c[2] - 0.001],
            [c[0] + 0.001, c[1], c[2] + 0.001],
            [c[0] - 0.001, c[1], c[2] + 0.001],
        ]],
        ..Default::default()
    };
    let hole_face = vec![49, i64::from(HOLE.0), i64::from(HOLE.1), 0, 2];
    let mut copy = vec![57, 228, 0x5470_4000, 0, 1, 0];
    copy.extend(hole_face.iter().copied());
    let (mut d, mut stored) = holed_plate(true);
    stored
        .faces
        .push(face(hole_face.clone(), [0.01, 0.003, 0.02]));
    // 90° the positive way about +y through (10, 0, 0) mm.
    stored.faces.push(face(copy, [0.03, 0.003, 0.0]));
    let mut s = Stream::new(true);
    s.declare("moCirPattern_c");
    s.named("CirPattern1", 0xc000_0000, 228);
    s.face_copy((228, 0x5470_4000), HOLE, 2);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 2);
    s.declare("moAngleParameter_c");
    s.dimension("D3", std::f64::consts::FRAC_PI_2);
    s.directions([false, false], &[([0.01, 0.0, 0.0], [0.0, 1.0, 0.0])]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let p = &items[5]["detail"];
    assert!(
        (p["totalAngle"]["value"].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-12
    );
    assert_eq!(
        p["axis"]["geometry"]["direction"],
        serde_json::json!([0.0, 1.0, 0.0])
    );
}

/// A circular pattern whose class reference stays open (its class is
/// declared nowhere in the stream): translated by its default name.
#[test]
fn a_circular_pattern_by_its_default_name() {
    let (mut d, stored) = holed_plate(true);
    let mut s = Stream::new(true);
    s.reference(0x0123);
    s.named("CirPattern2", 0xc000_0000, 228);
    s.face_copy((228, 0x5470_3cce), HOLE, 2);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 4);
    s.declare("moAngleParameter_c");
    s.dimension("D2", std::f64::consts::FRAC_PI_2);
    s.directions([false, false], &[([0.02, 0.0, -0.05], [0.0, 1.0, 0.0])]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert_eq!(items[5]["objectType"], "CircularPatternFeature");
    assert_eq!(design.counts()["circular pattern"], (1, 1));
}

/// A circular pattern of a tapped hole: its copies' cosmetic threads (each
/// with its length and diameter as `D1`, `D2`) come between it and its own
/// count and total angle.
#[test]
fn a_circular_pattern_after_its_copies_threads() {
    let (mut d, stored) = holed_plate(true);
    let mut s = Stream::new(true);
    s.declare("moCirPattern_c");
    s.named("CirPattern1", 0xc000_0000, 228);
    s.face_copy((228, 0x5470_3cce), HOLE, 2);
    s.declare("moDerivedCosmeticThread_c");
    s.named("Hole Thread3", 0x4000_0000, 229);
    s.declare("moLengthParameter_c");
    s.dimension("D1", 0.012);
    s.reference(0x75);
    s.dimension("D2", 0.006);
    s.reference(0x76);
    s.named("Hole Thread4", 0x4000_0000, 230);
    s.reference(0x75);
    s.dimension("D1", 0.012);
    s.reference(0x75);
    s.dimension("D2", 0.006);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 4);
    s.declare("moAngleParameter_c");
    s.dimension("D3", std::f64::consts::TAU);
    s.directions([false, false], &[([0.02, 0.0, -0.05], [0.0, 1.0, 0.0])]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    let pattern = design
        .features
        .iter()
        .find(|f| f.name == "CirPattern1")
        .unwrap();
    assert!(pattern.translated, "{:?}", pattern.notes);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let p = &items[5]["detail"];
    assert_eq!(p["quantity"]["value"], 4.0);
    assert!((p["totalAngle"]["value"].as_f64().unwrap() - std::f64::consts::TAU).abs() < 1e-12);
}

/// Features suppressed in the configuration (the u16 1 six bytes after an
/// empty entry list after the name): a pattern none of whose copies is
/// stored comes in suppressed without its definition; a translated
/// feature's item is marked suppressed.
#[test]
fn suppressed_features_come_in_suppressed() {
    // The flag in the 20 bytes `named` writes after the id.
    let suppress = |s: &mut Stream| {
        let at = s.bytes.len() - 20 + 16;
        s.bytes[at] = 1;
    };
    let (mut d, stored) = holed_plate(true);
    let mut s = Stream::new(true);
    s.declare("moLPattern_c");
    s.named("LPattern1", 0xc000_0000, 75);
    suppress(&mut s);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 3);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let pattern = design.features.last().unwrap();
    assert!(pattern.translated);
    assert!(pattern.notes[0].starts_with("suppressed in the file"));
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert_eq!(items[5]["objectType"], "RectangularPatternFeature");
    assert_eq!(items[5]["isSuppressed"], true);
    assert!(items[4].get("isSuppressed").is_none());
    // Not suppressed, the same pattern is not translated.
    let (mut d, stored) = holed_plate(true);
    let mut s = Stream::new(true);
    s.declare("moLPattern_c");
    s.named("LPattern1", 0xc000_0000, 75);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 3);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(!design.features.last().unwrap().translated);
    // A suppressed hole: translated, its item suppressed.
    let (_, stored) = holed_plate(true);
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.declare("moHoleWzd_c");
    s.named("Ø5.0 (5) Diameter Hole1", 0x4000_0000, HOLE.0);
    suppress(&mut s);
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    s.declare("moLengthParameter_c");
    s.dimension("Hole Dia.", 0.005);
    s.reference(0x60);
    s.dimension("Hole Depth", 0.003);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert_eq!(items[4]["objectType"], "HoleFeature");
    assert_eq!(items[4]["isSuppressed"], true);
    // A suppressed fillet whose edges no stored body shows: left out, the
    // history still replayed; not suppressed, it keeps it from being.
    for suppressed in [true, false] {
        let mut d = plate(true);
        let mut s = Stream::new(true);
        s.declare("Fillet_c");
        s.named("Fillet1", 0x4000_0000, 80);
        if suppressed {
            suppress(&mut s);
        }
        s.declare("ParallelPlaneDistanceDim_c");
        s.dimension("D1", 0.001);
        d.extend_from_slice(&s.bytes[2..]);
        let design = super::design::design_with(&d, "plate", &stored);
        let fillet = design.features.last().unwrap();
        assert!(!fillet.translated);
        assert_eq!(design.replayable(), suppressed, "{:?}", fillet.notes);
        assert_eq!(design.suppressed.len(), usize::from(suppressed));
    }
}

/// Newer saves keep an empty string before the zero bytes, which moves the
/// suppression flag 4 bytes on; a tapped hole's suppression is read from
/// its cosmetic threads.
#[test]
fn suppression_in_newer_saves_and_by_a_holes_threads() {
    // After `named`: the empty string at the name's end + 16, the flag at
    // + 32 (4 zero bytes more than `named` writes).
    let suppress_newer = |s: &mut Stream| {
        let at = s.bytes.len() - 20;
        s.bytes[at + 4..at + 8].copy_from_slice(&[0xff, 0xfe, 0xff, 0x00]);
        s.bytes.extend_from_slice(&[0; 4]);
        s.bytes[at + 20] = 1;
    };
    let (mut d, stored) = holed_plate(true);
    let mut s = Stream::new(true);
    s.declare("moLPattern_c");
    s.named("LPattern1", 0xc000_0000, 75);
    suppress_newer(&mut s);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 3);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert_eq!(items[5]["isSuppressed"], true);
    // A tapped hole followed by its thread, suppressed (the older layout).
    for suppressed in [true, false] {
        let (mut d, stored) = holed_plate(true);
        let mut s = Stream::new(true);
        s.declare("moCosmeticThread_c");
        s.named("Hole Thread1", 0xc000_0000, 71);
        if suppressed {
            let at = s.bytes.len() - 20 + 16;
            s.bytes[at] = 1;
        }
        d.extend_from_slice(&s.bytes[2..]);
        let design = super::design::design_with(&d, "plate", &stored);
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        assert_eq!(items[4]["objectType"], "HoleFeature");
        assert_eq!(items[4].get("isSuppressed").is_some(), suppressed);
        assert_eq!(
            design
                .suppressed
                .contains(&"Ø5.0 (5) Diameter Hole1".to_owned()),
            suppressed
        );
    }
}

/// A pattern whose face ids are nowhere in the stream: its copies' stored
/// faces name the face each copies after their own name (`57, pattern,
/// stamp, 0, the copy's place, 49, hole, stamp, 0, the face's place`).
#[test]
fn a_patterns_copied_feature_from_the_stored_faces() {
    let (mut d, mut stored) = holed_plate(true);
    let mut s = Stream::new(true);
    s.declare("moLPattern_c");
    s.named("LPattern1", 0xc000_0000, 75);
    s.declare("moIntegerParameter_c");
    s.integer("D1", 2);
    s.reference(0x70);
    s.integer("D2", 1);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D3", 0.01);
    s.reference(0x72);
    s.dimension("D4", 0.01);
    s.directions([false, false], &[([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert_eq!(
        design.features.last().unwrap().notes,
        ["the features it copies were not found"]
    );
    let stamp = |v: u32| i64::from(v);
    // Its copy's names: a later feature's first, then the pattern's.
    stored.faces.push(super::faces::StoredFace {
        ids: vec![
            vec![12, 90, stamp(0x5470_5000), 0, 3],
            vec![
                57,
                75,
                stamp(0x5470_31b1),
                0,
                1,
                49,
                i64::from(HOLE.0),
                stamp(HOLE.1),
                0,
                2,
                0,
            ],
        ],
        ..Default::default()
    });
    // A face of another feature, which names the hole too: no input.
    stored.faces.push(super::faces::StoredFace {
        ids: vec![vec![
            57,
            76,
            stamp(0x5470_3200),
            0,
            1,
            49,
            22,
            stamp(0x5470_3000),
            0,
            1,
        ]],
        ..Default::default()
    });
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let p = &items[5]["detail"];
    assert_eq!(p["inputEntities"].as_array().unwrap().len(), 1);
    assert_eq!(p["inputEntities"][0]["timeline_index"], 4);
}

/// The reverse flags are found back from the first line block over a
/// class declaration as well as over a reference.
#[test]
fn pattern_flags_before_a_declared_reference_object() {
    let mut s = Stream::new(true);
    s.bytes.extend_from_slice(&[0; 8]);
    s.bytes.extend_from_slice(&[0, 1, 0, 0, 0, 0]);
    s.declare("moLineRef_w");
    s.bytes
        .extend_from_slice(&[0xbb, 0x83, 0x2f, 0x80, 0x02, 0x00, 0x00, 0x00]);
    s.bytes.extend_from_slice(&[0; 24]);
    let q = s.bytes.len();
    s.bytes
        .extend_from_slice(&[0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff]);
    s.bytes.extend_from_slice(&[0; 8]);
    for v in [0.0, 0.0, 0.2, 1.0, 2.0, 3.0, 0.0, 0.0, 1.0] {
        s.bytes.extend_from_slice(&f64::to_le_bytes(v));
    }
    // An older file's block: one zero double before the length.
    s.bytes
        .extend_from_slice(&[0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff]);
    s.bytes.extend_from_slice(&[0; 8]);
    for v in [0.0, 0.1, -0.05, 0.04, 0.09, 0.0, -1.0, 0.0, 0.0] {
        s.bytes.extend_from_slice(&f64::to_le_bytes(v));
    }
    // The newest files' block: its version 12000, then a u32 0 more.
    s.bytes
        .extend_from_slice(&[0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff]);
    s.bytes
        .extend_from_slice(&[0, 0, 0, 0, 0xe0, 0x2e, 0, 0, 0, 0, 0, 0]);
    for v in [0.0, 0.0, 0.39, 0.01, 0.003, 0.0, 1.0, 0.0, 0.0] {
        s.bytes.extend_from_slice(&f64::to_le_bytes(v));
    }
    assert_eq!(
        super::pattern::reversed(&s.bytes, 0, q),
        Some([false, true])
    );
    let lines = super::pattern::lines(&s.bytes, 0, s.bytes.len());
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].1.start, [1.0, 2.0, 3.0]);
    assert_eq!(lines[0].1.direction, [0.0, 0.0, 1.0]);
    assert_eq!(lines[1].1.start, [-0.05, 0.04, 0.09]);
    assert_eq!(lines[1].1.direction, [0.0, -1.0, 0.0]);
    assert_eq!(lines[2].1.start, [0.01, 0.003, 0.0]);
    assert_eq!(lines[2].1.direction, [1.0, 0.0, 0.0]);
}

/// A block, a hole cut through it, and mirrors of the cut: about the
/// right plane, about a plane beside it, and one whose copied index lies
/// between two known ones with no feature between them.
fn mirrored(newer: bool) -> Vec<u8> {
    let mut s = Stream::new(newer);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
        &[
            Segment::Line(0, 3),
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(3, 1),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    s.declare("moExtrusion_c");
    s.name("Boss-Extrude1", 0x4000_0140);
    s.end_condition(0, false);
    s.own_index(100);
    s.declare("ParallelPlaneDistanceDim_c");
    s.dimension("D1", 0.003);
    s.reference(0x10);
    s.name("Sketch2", 0x4000_0000);
    s.sketch(
        &[(0.02, 0.05), (0.025, 0.05)],
        &[Segment::Arc(1, 1, 1, 0)],
        None,
        [0.0, 0.0, 0.0],
    );
    s.reference(0x20);
    s.name("Cut-Extrude1", 0x4000_01ca);
    s.end_condition(1, true);
    s.own_index(200);
    s.declare("moMirrorPattern_c");
    s.name("Mirror1", 0x4000_0000);
    s.mirror(&[200], [0.0; 3], [1.0, 0.0, 0.0]);
    s.reference(0x40);
    s.name("Mirror2", 0x4000_0000);
    s.mirror(&[200], [0.01, 0.0, 0.0], [1.0, 0.0, 0.0]);
    s.reference(0x40);
    s.name("Mirror3", 0x4000_0000);
    s.mirror(&[150], [0.0; 3], [1.0, 0.0, 0.0]);
    s.bytes
}

#[test]
fn mirrors_of_features_by_their_own_indices() {
    for newer in [false, true] {
        let design = design(&mirrored(newer), "block");
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        let names: Vec<&str> = items.iter().map(|i| i["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "Sketch1",
                "Boss-Extrude1",
                "Sketch2",
                "Cut-Extrude1",
                "Mirror1",
                "Mirror2"
            ]
        );
        // About the right plane, by name.
        let m = &items[4];
        assert_eq!(m["objectType"], "MirrorFeature");
        let d = &m["detail"];
        assert_eq!(
            d["inputEntities"],
            serde_json::json!([{"kind": "feature", "timeline_index": 3}])
        );
        assert_eq!(d["mirrorPlane"]["origin"], "YZ");
        assert_eq!(d["isCombine"], false);
        // About a plane 10 mm beside it: its geometry (cm).
        let p = &items[5]["detail"]["mirrorPlane"];
        assert!(p["origin"].is_null());
        assert_eq!(p["geometry"]["origin"], serde_json::json!([1.0, 0.0, 0.0]));
        assert_eq!(p["geometry"]["normal"], serde_json::json!([1.0, 0.0, 0.0]));
        // The third copies an index between the extrusion's and the cut's
        // with no feature between them: not told, not translated.
        let third = design.features.last().unwrap();
        assert_eq!(third.name, "Mirror3");
        assert_eq!(third.kind, Kind::Other("mirror"));
        assert!(!third.translated);
        assert!(!design.replayable());
        assert_eq!(design.counts()["mirror"], (3, 2));
    }
}

#[test]
fn an_imported_body_starts_the_history() {
    for newer in [false, true] {
        let mut s = Stream::new(newer);
        s.declare("moBaseBody_c");
        s.name("Imported1", 0x4000_0000);
        s.declare("moProfileFeature_c");
        s.name("Sketch1", 0x4000_0000);
        s.sketch(
            &[(0.0, 0.0), (0.005, 0.0)],
            &[Segment::Arc(1, 1, 1, 0)],
            Some(TOP),
            [0.0, 0.0, -0.003],
        );
        s.declare("moExtrusion_c");
        s.name("Cut-Extrude1", 0x4000_01ca);
        s.end_condition(1, false);
        let design = design(&s.bytes, "part");
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        assert_eq!(items[0]["objectType"], "BaseFeature");
        assert_eq!(design.base_item, Some(0));
        assert_eq!(items[2]["detail"]["operation"], "CutFeatureOperation");
        assert!(design.replayable(), "{:?}", design.features);
        assert_eq!(design.counts()["imported body"], (1, 1));
    }
}

/// An imported body mirrored about one of its own faces: the mirror keeps
/// no plane in its data; it is about the imported body's face the stored
/// bodies hold the image about, referred to as a face by its plane. With
/// no such face it is not translated.
#[test]
fn a_second_imported_body_before_any_modelling_is_in_the_base() {
    // Imported2 refers to the class Imported1 declared; nothing is
    // modelled between them: both bodies are the base feature's.
    let mut s = Stream::new(true);
    s.declare("moBaseBody_c");
    s.name("Imported1", 0x4000_0000);
    s.reference(0x10);
    s.name("Imported2", 0x4000_0000);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[(0.0, 0.0), (0.005, 0.0)],
        &[Segment::Arc(1, 1, 1, 0)],
        Some(TOP),
        [0.0, 0.0, -0.003],
    );
    s.declare("moExtrusion_c");
    s.name("Cut-Extrude1", 0x4000_01ca);
    s.end_condition(1, false);
    let design = design(&s.bytes, "part");
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert_eq!(items[0]["objectType"], "BaseFeature");
    assert_eq!(
        items
            .iter()
            .filter(|i| i["objectType"] == "BaseFeature")
            .count(),
        1
    );
    assert_eq!(
        design.counts()["imported body"],
        (2, 2),
        "{:?}",
        design.features
    );
    assert!(design.replayable(), "{:?}", design.features);
}

#[test]
fn a_mirror_of_bodies_about_a_face_of_the_imported_body() {
    for newer in [false, true] {
        let mut s = Stream::new(newer);
        s.declare("moBaseBody_c");
        s.name("Imported1", 0x4000_0000);
        s.declare("moMirrorSolid_c");
        s.name("Mirror1", 0x4000_0000);
        s.bytes.extend_from_slice(&[0; 32]);
        let face = super::mirror::MirrorFace {
            origin: [0.01, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
            point: [0.01, 0.001, 0.0005],
            share: 1.0,
        };
        let stored = super::design::StoredFaces {
            mirror_faces: vec![face],
            ..Default::default()
        };
        let design = super::design::design_with(&s.bytes, "part", &stored);
        let mirror = design
            .features
            .iter()
            .find(|f| f.name == "Mirror1")
            .unwrap();
        assert!(mirror.translated, "{:?}", mirror.notes);
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        let item = items.iter().find(|i| i["name"] == "Mirror1").unwrap();
        // The face's plane, as a plane (mitcad#2930: the replay's body need
        // not have the face there when it mirrors).
        let plane = &item["detail"]["mirrorPlane"];
        assert_eq!(plane["kind"], "construction_plane");
        assert_eq!(plane["geometry"]["type"], "Plane");
        assert_eq!(
            plane["geometry"]["normal"],
            serde_json::json!([1.0, 0.0, 0.0])
        );
        assert_eq!(
            plane["geometry"]["origin"],
            serde_json::json!([1.0, 0.0, 0.0])
        );
        assert_eq!(item["detail"]["_sldprt_plane_by_symmetry"], true);
        assert_eq!(item["detail"]["inputEntities"][0]["_f3d"]["producer"], 0);
        let design = super::design::design_with(&s.bytes, "part", &Default::default());
        let mirror = design
            .features
            .iter()
            .find(|f| f.name == "Mirror1")
            .unwrap();
        assert!(!mirror.translated);
    }
}

/// A hole whose second sketch keeps no plane read, its sizes after it:
/// the sketch is the hole's by its default name, and the sizes are read.
#[test]
fn a_holes_second_sketch_without_its_plane() {
    // `holed_plate`'s faces; its hole with a second sketch.
    let (_, stored) = holed_plate(true);
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.declare("moHoleWzd_c");
    s.named("Ø5.0 (5) Diameter Hole1", 0x4000_0000, HOLE.0);
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    s.reference(0x11);
    s.name("Sketch4", 0x4000_0000);
    s.bytes.extend_from_slice(&[0; 64]);
    s.declare("moLengthParameter_c");
    s.dimension("Hole Dia.", 0.005);
    s.reference(0x60);
    s.dimension("Hole Depth", 0.003);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    assert_eq!(design.counts()["hole"], (1, 1));
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert!(items.iter().all(|i| i["name"] != "Sketch4"));
}

/// A hole placed on a 3D sketch first, then its plane's sketch; and a
/// tapped hole with its cosmetic threads between its two sketches, or a
/// hole without them, whose second sketch keeps no plane read and is the
/// hole's by its default name: their sizes after the sketches are read.
#[test]
fn a_holes_3d_sketch_and_threads_between_its_sketches() {
    for (first, threads) in [
        ("3DSketch1", 0),
        ("Sketch4", 0),
        ("Sketch4", 1),
        ("Sketch4", 2),
    ] {
        let (_, stored) = holed_plate(true);
        let mut d = plate(true);
        let mut s = Stream::new(true);
        s.declare("moHoleWzd_c");
        s.named("Ø5.0 (5) Diameter Hole1", 0x4000_0000, HOLE.0);
        if first.starts_with("3D") {
            // The 3D sketch first, then the placement sketch.
            s.reference(0x11);
            s.name(first, 0x4000_0000);
            s.bytes.extend_from_slice(&[0; 64]);
            s.reference(0x10);
            s.name("Sketch3", 0x4000_0000);
            s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
        } else {
            // The placement sketch, the threads, the second sketch.
            s.reference(0x10);
            s.name("Sketch3", 0x4000_0000);
            s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
            for t in 0..threads {
                s.reference(0x12);
                s.name(&format!("Hole Thread{}", t + 1), 0x4000_0000);
                s.bytes.extend_from_slice(&[0; 64]);
            }
            s.reference(0x11);
            s.name(first, 0x4000_0000);
            s.bytes.extend_from_slice(&[0; 64]);
        }
        s.declare("moLengthParameter_c");
        s.dimension("Hole Dia.", 0.005);
        s.reference(0x60);
        s.dimension("Hole Depth", 0.003);
        d.extend_from_slice(&s.bytes[2..]);
        let design = super::design::design_with(&d, "plate", &stored);
        assert_eq!(
            design.counts()["hole"],
            (1, 1),
            "{first} {threads}: {:?}",
            design.features
        );
        assert!(
            design.replayable(),
            "{first} {threads}: {:?}",
            design.features
        );
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        assert!(
            items
                .iter()
                .all(|i| i["name"] != first && i["name"] != "Sketch3")
        );
    }
}

/// A sketch after a hole's sizes is the next feature's, not the hole's,
/// though it has a sketch's class and default name.
#[test]
fn a_sketch_after_a_holes_sizes_is_its_own() {
    let (_, stored) = holed_plate(true);
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.declare("moHoleWzd_c");
    s.named("Ø5.0 (5) Diameter Hole1", 0x4000_0000, HOLE.0);
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    s.declare("moLengthParameter_c");
    s.dimension("Thru Hole Dia.", 0.005);
    s.reference(0x60);
    s.dimension("Thru Hole Depth", 0.003);
    s.reference(0x10);
    s.name("Sketch8", 0x4000_0000);
    s.sketch(&[(0.02, -0.01)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert_eq!(design.counts()["hole"], (1, 1));
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert!(items.iter().all(|i| i["name"] != "Sketch3"));
    assert!(items.iter().any(|i| i["name"] == "Sketch8"), "{items:?}");
}

/// A hole's record after its sizes: its type, two numbers, its standard, an
/// empty string, a zero and the depth at each of its points.
fn hole_record(kind: u32, depths: &[(u32, f64)]) -> Vec<u8> {
    let mut out = Vec::new();
    for v in [kind, 0, 3] {
        out.extend_from_slice(&u32::to_le_bytes(v));
    }
    out.extend_from_slice(&[0xff, 0xfe, 0xff, 2, b'I', 0, b'S', 0]);
    out.extend_from_slice(&[0xff, 0xfe, 0xff, 0]);
    out.extend_from_slice(&0u32.to_le_bytes());
    let count = u32::try_from(depths.len()).expect("few points");
    out.extend_from_slice(&count.to_le_bytes());
    for (point, depth) in depths {
        out.extend_from_slice(&point.to_le_bytes());
        out.extend_from_slice(&depth.to_le_bytes());
    }
    out.extend_from_slice(&[0; 24]);
    out
}

/// A through hole has no drill point, and is as deep as its record says it
/// was cut, where that is more than its size (one that leaves by a round
/// face, mitcad#2930); its size stays where the record is missing, says
/// less or gives its points different depths. A blind hole keeps its size
/// and its drill point.
#[test]
fn a_through_hole_is_as_deep_as_it_was_cut_and_has_no_drill_point() {
    let flat = std::f64::consts::PI;
    let deeper = [(0, 0.006), (2, 0.005_999_5)];
    for (thru, record, depth, tip) in [
        (true, hole_record(230, &deeper), 0.6, Some(flat)),
        (true, Vec::new(), 0.3, Some(flat)),
        (true, hole_record(230, &[(0, 0.002)]), 0.3, Some(flat)),
        (
            true,
            hole_record(230, &[(0, 0.006), (2, 0.005)]),
            0.3,
            Some(flat),
        ),
        // (Not a record: its points' numbers do not rise.)
        (
            true,
            hole_record(230, &[(2, 0.006), (0, 0.006)]),
            0.3,
            Some(flat),
        ),
        (false, hole_record(220, &deeper), 0.3, Some(2.0)),
        (false, Vec::new(), 0.3, Some(2.0)),
    ] {
        let (_, stored) = holed_plate(true);
        let mut d = plate(true);
        let mut s = Stream::new(true);
        s.declare("moHoleWzd_c");
        s.named("Ø5.0 (5) Diameter Hole1", 0x4000_0000, HOLE.0);
        s.reference(0x10);
        s.name("Sketch3", 0x4000_0000);
        s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
        s.declare("moLengthParameter_c");
        let prefix = if thru { "Thru " } else { "" };
        s.dimension(&format!("{prefix}Hole Dia."), 0.005);
        s.reference(0x60);
        s.dimension(&format!("{prefix}Hole Depth"), 0.003);
        if !thru {
            s.declare("moAngleParameter_c");
            s.dimension("Drill Angle", 2.0);
        }
        d.extend_from_slice(&s.bytes[2..]);
        d.extend_from_slice(&record);
        let design = super::design::design_with(&d, "plate", &stored);
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        let h = &items.last().unwrap()["detail"];
        let read = h["extentDefinition"]["distance"]["value"].as_f64().unwrap();
        assert!((read - depth).abs() < 1e-9, "{thru} {record:?}: {read}");
        assert_eq!(h["tipAngle"]["value"].as_f64(), tip, "{thru} {record:?}");
    }
}

/// A Russian part's through hole (mitcad#4797): its sizes `Диаметр
/// сквозного отверстия` and `Глубина сквозного отверстия` are read as
/// `Thru Hole Dia.` and `Thru Hole Depth`, and the sketch after them is the
/// next feature's.
#[test]
fn a_russian_holes_sizes_are_read_and_close_its_sketches() {
    let (_, stored) = holed_plate(true);
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.declare("moHoleWzd_c");
    s.named("Диаметр отверстия Ø5.0 (5)1", 0x4000_0000, HOLE.0);
    s.reference(0x10);
    s.name("Эскиз3", 0x4000_0000);
    s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    s.declare("moLengthParameter_c");
    s.dimension("Диаметр сквозного отверстия", 0.005);
    s.reference(0x60);
    s.dimension("Глубина сквозного отверстия", 0.003);
    s.reference(0x10);
    s.name("Эскиз8", 0x4000_0000);
    s.sketch(&[(0.02, -0.01)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    let hole = design
        .features
        .iter()
        .find(|f| f.name.starts_with("Диаметр отверстия"))
        .expect("the hole");
    assert!(hole.translated, "{:?}", hole.notes);
    assert_eq!(design.counts()["hole"], (1, 1));
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let item = items
        .iter()
        .find(|i| i["objectType"] == "HoleFeature")
        .expect("its item");
    let diameter = item["detail"]["holeDiameter"]["value"].as_f64().unwrap();
    assert!((diameter - 0.5).abs() < 1e-9, "{diameter}");
    let depth = item["detail"]["extentDefinition"]["distance"]["value"]
        .as_f64()
        .unwrap();
    assert!((depth - 0.3).abs() < 1e-9, "{depth}");
    assert!(items.iter().all(|i| i["name"] != "Эскиз3"));
    assert!(items.iter().any(|i| i["name"] == "Эскиз8"), "{items:?}");
}

/// A counterbore whose drilled hole is named `Hole Dia.` and a tapped hole
/// with a countersink (`Tap Drill Dia.`): their drilled sizes are read.
#[test]
fn counterbores_and_countersinks_of_plain_and_tapped_holes() {
    for (sizes, kind) in [
        (
            [
                ("C'Bore Dia.", 0.008),
                ("C'Bore Depth", 0.001),
                ("Hole Dia.", 0.005),
                ("Hole Depth", 0.003),
            ],
            "CounterboreHoleType",
        ),
        (
            [
                ("Tap Drill Dia.", 0.005),
                ("Tap Drill Depth", 0.003),
                ("Near C'Sink Dia.", 0.006),
                ("Near C'Sink Angle", std::f64::consts::FRAC_PI_2),
            ],
            "CountersinkHoleType",
        ),
    ] {
        let (_, stored) = holed_plate(true);
        let mut d = plate(true);
        let mut s = Stream::new(true);
        s.declare("moHoleWzd_c");
        s.named(
            "CBORE for M4 Hex Socket Head Cap Screw1",
            0x4000_0000,
            HOLE.0,
        );
        s.reference(0x10);
        s.name("Sketch3", 0x4000_0000);
        s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
        s.declare("moLengthParameter_c");
        for (name, value) in sizes {
            s.dimension(name, value);
            s.reference(0x60);
        }
        d.extend_from_slice(&s.bytes[2..]);
        let design = super::design::design_with(&d, "plate", &stored);
        assert!(design.replayable(), "{:?}", design.features);
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        let h = &items.last().unwrap()["detail"];
        assert_eq!(h["holeType"], kind);
        assert!((h["holeDiameter"]["value"].as_f64().unwrap() - 0.5).abs() < 1e-12);
        assert!((h["extentDefinition"]["distance"]["value"].as_f64().unwrap() - 0.3).abs() < 1e-12);
    }
}

/// A countersink with a head clearance (mitcad#2930): the countersink lies
/// that far below the face under a bore of its diameter, a counterdrill.
#[test]
fn a_countersink_with_a_head_clearance_is_a_counterdrill() {
    let (_, stored) = holed_plate(true);
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.declare("moHoleWzd_c");
    s.named("CSK for M5 Flat Head Machine Screw1", 0x4000_0000, HOLE.0);
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    s.declare("moLengthParameter_c");
    for (name, value) in [
        ("Hole Dia.", 0.005),
        ("Hole Depth", 0.003),
        ("C'Sink Dia.", 0.008),
        ("C'Sink Angle", std::f64::consts::FRAC_PI_2),
        ("Head Clearance", 0.001),
    ] {
        s.dimension(name, value);
        s.reference(0x60);
    }
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let h = &items.last().unwrap()["detail"];
    assert_eq!(h["holeType"], "CounterdrillHoleType");
    let cm = |key: &str| h[key]["value"].as_f64().unwrap();
    assert!((cm("counterboreDiameter") - 0.8).abs() < 1e-12);
    assert!((cm("counterboreDepth") - 0.1).abs() < 1e-12);
    assert!((cm("countersinkDiameter") - 0.8).abs() < 1e-12);
    assert!((cm("holeDiameter") - 0.5).abs() < 1e-12);
}

/// A counterbore whose class reference stays open (its class declared
/// nowhere in the stream): a hole by its default name `CBORE for …`.
#[test]
fn a_counterbore_by_its_default_name() {
    let (_, stored) = holed_plate(true);
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.reference(0x0321);
    s.named(
        "CBORE for M4 Hex Socket Head Cap Screw1",
        0x4000_0000,
        HOLE.0,
    );
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    s.declare("moLengthParameter_c");
    for (name, value) in [
        ("C'Bore Dia.", 0.008),
        ("C'Bore Depth", 0.001),
        ("Thru Hole Dia.", 0.005),
        ("Thru Hole Depth", 0.003),
    ] {
        s.dimension(name, value);
        s.reference(0x60);
    }
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    assert!(design.replayable(), "{:?}", design.features);
    assert_eq!(design.counts()["hole"], (1, 1));
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    assert_eq!(
        items.last().unwrap()["detail"]["holeType"],
        "CounterboreHoleType"
    );
}

/// An extrusion whose end condition and depth follow a node named as an
/// instance of its sketch (`Sketch1<1>`): they are the extrusion's.
#[test]
fn an_extrusions_data_after_an_instance_node() {
    for newer in [false, true] {
        let mut s = Stream::new(newer);
        s.declare("moProfileFeature_c");
        s.name("Sketch1", 0x4000_0000);
        s.sketch(
            &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
            &[
                Segment::Line(0, 3),
                Segment::Line(0, 2),
                Segment::Line(2, 1),
                Segment::Line(3, 1),
            ],
            Some(TOP),
            [0.0, 0.0, 0.0],
        );
        s.declare("moExtrusion_c");
        s.name("Boss-Extrude1", 0x4000_0140);
        s.reference(0x10);
        s.name("Sketch1<1>", 0x4000_0000);
        s.end_condition(0, false);
        s.declare("ParallelPlaneDistanceDim_c");
        s.dimension("D1", 0.003);
        let design = design(&s.bytes, "part");
        assert!(design.replayable(), "{:?}", design.features);
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1]["detail"]["extentOne"]["distance"]["value"], 0.3);
        // A sketch another feature uses too: said in its notes.
        assert_eq!(design.features[1].notes.len(), 1);
    }
}

/// A through-all cut whose end condition keeps `00 00 01 00 00 00` after
/// its type, with an object of another class laid out as a blind end
/// condition before it: the cut reads as through all by the end
/// condition's class tag, which the stream's other extrusions show.
#[test]
fn a_through_all_cut_by_its_end_condition_class() {
    for newer in [false, true] {
        let mut d = plate(newer);
        let mut s = Stream::new(newer);
        s.reference(0x10);
        s.name("Sketch3", 0x4000_0000);
        s.sketch(
            &[(0.02, 0.05), (0.024, 0.05)],
            &[Segment::Arc(1, 1, 1, 0)],
            None,
            [0.0, 0.0, 0.0],
        );
        s.reference(0x20);
        s.name("Cut-Extrude2", 0x4000_01ca);
        // The look-alike: another class's object with the full layout.
        // Sixteen bytes up to its type, the type (blind), six zero bytes.
        s.reference(0x55);
        s.bytes.extend_from_slice(&[0; 16]);
        s.bytes.extend_from_slice(&[0; 2]);
        s.bytes.extend_from_slice(&[0; 6]);
        s.bytes.extend_from_slice(&[0x33, 0x81, 0, 0]);
        // The end condition: through all, then `00 00 01 00 00 00`.
        s.reference(0x7e);
        s.bytes.extend_from_slice(&[0; 16]);
        s.bytes.extend_from_slice(&[1, 0]);
        s.bytes.extend_from_slice(&[0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        d.extend_from_slice(&s.bytes[2..]);
        let design = design(&d, "plate");
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        let cut = items.last().unwrap();
        assert_eq!(cut["name"], "Cut-Extrude2");
        assert_eq!(
            cut["detail"]["extentOne"]["_type"], "ThroughAllExtentDefinition",
            "{:?}",
            design.features
        );
    }
}

/// A circular pattern whose stored copies copy one of a hole's two
/// cylinders at each of its places copies that face, not the hole.
#[test]
fn a_pattern_of_one_of_a_holes_cylinders() {
    use super::faces::{Cone, StoredFace};
    let (hole, stamp, pattern, pattern_stamp) = (49_i64, 0x5470_31b0_i64, 72_u32, 0x5470_5000_i64);
    // A through hole's cylinder of radius 5 mm about x at (y, z), 10 mm
    // long, its two circles as four points each.
    let cylinder = |ids: Vec<Vec<i64>>, y: f64, z: f64| {
        let circle = |x: f64| -> Vec<[f64; 3]> {
            [(0.005, 0.0), (0.0, 0.005), (-0.005, 0.0), (0.0, -0.005)]
                .iter()
                .map(|(a, b)| [x, y + a, z + b])
                .collect()
        };
        StoredFace {
            ids,
            cone: Some(Cone {
                origin: [0.0, y, z],
                axis: [1.0, 0.0, 0.0],
                radius: 0.005,
                half_angle: 0.0,
                material_inside: false,
            }),
            loops: vec![circle(0.0), circle(0.01)],
            ..Default::default()
        }
    };
    let own = |place: i64| vec![57, hole, stamp, 0, place];
    let copy = |at: i64, of: i64| {
        let mut v = vec![57, i64::from(pattern), pattern_stamp, 0, at];
        v.extend(own(of));
        v
    };
    let angle = std::f64::consts::FRAC_PI_2;
    let mut faces = vec![
        cylinder(vec![own(1)], 0.04, 0.0),
        cylinder(vec![own(2)], 0.06, 0.0),
    ];
    // Its three copies of the first cylinder, a quarter turn apart.
    for at in 1..4 {
        let a = angle * at as f64;
        faces.push(cylinder(vec![copy(at, 1)], 0.04 * a.cos(), 0.04 * a.sin()));
    }
    let refs = super::pattern::copied_cylinders(pattern, 49, &faces).expect("a face pattern");
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0]["objectType"], "BRepFace");
    assert_eq!(refs[0]["geometry"]["type"], "Cylinder");
    // A point on the first cylinder, half-way along it (centimetres).
    let p: Vec<f64> = refs[0]["point_on_face"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let off = ((p[1] - 4.0).powi(2) + p[2].powi(2)).sqrt();
    assert!(
        (p[0] - 0.5).abs() < 1e-9 && (off - 0.5).abs() < 1e-9,
        "{p:?}"
    );
    // Copies of both cylinders at every place: the whole hole.
    for at in 1..4 {
        let a = angle * at as f64;
        faces.push(cylinder(vec![copy(at, 2)], 0.06 * a.cos(), 0.06 * a.sin()));
    }
    assert!(super::pattern::copied_cylinders(pattern, 49, &faces).is_none());
}

/// The end condition right after its class's declaration is read whatever
/// follows its type (a through-all cut's `00 00 01 00 00 00`); a
/// referenced look-alike with that tail is not.
#[test]
fn a_declared_end_condition_with_a_through_all_tail() {
    let layout = |d: &mut Vec<u8>| {
        d.extend_from_slice(&[0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
        d.extend_from_slice(&[0, 0, 1, 0, 0, 0]);
        d.extend_from_slice(&[0; 32]);
    };
    let mut d = vec![0x33; 16];
    d.extend_from_slice(&[0xff, 0xff, 1, 0, 11, 0]);
    d.extend_from_slice(b"moEndSpec_c");
    let q = d.len();
    layout(&mut d);
    let found = super::design::end_condition(&d, 0, d.len(), None);
    assert_eq!(found, Some((1, false, q)));
    let mut r = vec![0x33; 16];
    r.extend_from_slice(&[0x55, 0x80]);
    layout(&mut r);
    assert_eq!(super::design::end_condition(&r, 0, r.len(), None), None);
}

/// A picture placed in a sketch is a node between the sketch's name and its
/// geometry: the sketch is read past it.
#[test]
fn a_sketch_with_a_picture_in_it() {
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    s.bytes.extend_from_slice(&[0; 32]);
    s.declare("moSketchBitmap_c");
    s.name("Sketch Picture3", 0x4000_0000);
    s.bytes
        .extend_from_slice(&[0x89, 0x50, 0x4e, 0x47, 0, 0, 0, 0]);
    s.sketch(
        &[(0.0, 0.0), (0.01, 0.0), (0.01, -0.01)],
        &[
            Segment::Line(0, 1),
            Segment::Line(1, 2),
            Segment::Line(2, 0),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    d.extend_from_slice(&s.bytes[2..]);
    let design = design(&d, "plate");
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let sketch = items
        .iter()
        .find(|i| i["name"] == "Sketch3")
        .expect("the sketch");
    assert_eq!(
        sketch["detail"]["points"].as_array().map(Vec::len),
        Some(3),
        "{sketch}"
    );
}

/// The declared end condition comes before an object of the given tag, and
/// a sketch entity header's end (`ff ff 00 00 80 bf`) is no class tag: the
/// first extrusion's through-all cut is read, not a blind look-alike.
#[test]
fn a_declared_end_condition_before_an_entity_header_look_alike() {
    let mut d = vec![0x33; 8];
    // An entity header's end, then zeros: blind by the layout.
    d.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0, 0, 0x80, 0xbf]);
    d.extend_from_slice(&[0; 40]);
    d.extend_from_slice(&[0xff, 0xff, 1, 0, 11, 0]);
    d.extend_from_slice(b"moEndSpec_c");
    let q = d.len();
    d.extend_from_slice(&[0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
    d.extend_from_slice(&[0, 0, 1, 0, 0, 0]);
    d.extend_from_slice(&[0; 32]);
    let found = super::design::end_condition(&d, 0, d.len(), Some(0xbf80));
    assert_eq!(found, Some((1, false, q)));
    // Without the declaration: the header's end is no class tag.
    let b = &d[..q - 17];
    assert_eq!(super::design::end_condition(b, 0, b.len(), None), None);
}

/// An end condition whose class tag's index is past 0x0fff (a large
/// stream): its tag `ef 99` is a class tag; `ff ff` is not.
#[test]
fn an_end_condition_with_a_large_class_tag() {
    let object = |d: &mut Vec<u8>, tag: [u8; 2], kind: u8| {
        d.extend_from_slice(&tag);
        d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, kind, 0]);
        d.extend_from_slice(&[0; 38]);
    };
    let mut d = vec![0x33; 8];
    object(&mut d, [0xef, 0x99], 2);
    let found = super::design::end_condition_not_blind(&d, 0, d.len());
    assert_eq!(found.map(|(k, ..)| k), Some(2));
    let mut n = vec![0x33; 8];
    object(&mut n, [0xff, 0xff], 2);
    assert_eq!(super::design::end_condition_not_blind(&n, 0, n.len()), None);
}

/// A hole wizard slot whose ends are a pair of stored cylinders either
/// side of its placement point: its outline sketch (two lines, two half
/// circles) and a cut extrusion of it by its depth.
#[test]
fn a_slot_as_a_cut_of_its_outline() {
    let (_, mut stored) = holed_plate(true);
    for z in [0.02 - 0.00175, 0.02 + 0.00175] {
        stored.cylinders.push(super::design::Cylinder {
            origin: [0.01, 0.0, z],
            axis: [0.0, 1.0, 0.0],
            radius: 0.00325,
            features: [None; 4],
        });
    }
    let name = "Ø6.5 (6.5) Diameter Slot1";
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.declare("moHoleWzd_c");
    s.named(name, 0x4000_0000, HOLE.0);
    s.reference(0x10);
    s.name("Sketch3", 0x4000_0000);
    s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
    s.declare("moLengthParameter_c");
    s.dimension("Thru Hole Dia.", 0.0065);
    s.reference(0x60);
    s.dimension("Thru Hole Depth", 0.003);
    d.extend_from_slice(&s.bytes[2..]);
    let design = super::design::design_with(&d, "plate", &stored);
    let slot = design.features.iter().find(|f| f.name == name).unwrap();
    assert!(slot.translated, "{:?}", slot.notes);
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let outline = items
        .iter()
        .find(|i| i["name"] == format!("{name} outline"))
        .expect("its outline");
    assert_eq!(outline["objectType"], "Sketch");
    assert_eq!(
        outline["detail"]["points"].as_array().map(Vec::len),
        Some(6)
    );
    let cut = items.last().unwrap();
    assert_eq!(cut["name"], name);
    assert_eq!(cut["objectType"], "ExtrudeFeature");
    assert_eq!(cut["detail"]["operation"], "CutFeatureOperation");
    let depth = cut["detail"]["extentOne"]["distance"]["value"]
        .as_f64()
        .unwrap();
    assert!((depth - 0.3).abs() < 1e-9, "{depth}");
}

/// A hole none of whose sizes is the radius of a stored cylinder changed
/// nothing in the file: it comes in suppressed with its definition (its
/// centres its placement sketch's own points, mitcad#2929) and the history
/// stays replayable; a slot whose ends are not in the stored bodies is not
/// read.
#[test]
fn a_hole_the_stored_bodies_lack_and_a_slot() {
    for (name, slot) in [
        ("Ø9.0 (9) Diameter Hole1", false),
        ("Ø9.0 (9) Diameter Slot1", true),
    ] {
        let (_, stored) = holed_plate(true);
        let mut d = plate(true);
        let mut s = Stream::new(true);
        s.declare("moHoleWzd_c");
        s.named(name, 0x4000_0000, HOLE.0);
        s.reference(0x10);
        s.name("Sketch3", 0x4000_0000);
        s.sketch(&[(0.01, -0.02)], &[], Some(TOP), [0.0, 0.0, -0.003]);
        s.declare("moLengthParameter_c");
        s.dimension("Hole Dia.", 0.009);
        s.reference(0x60);
        s.dimension("Hole Depth", 0.003);
        d.extend_from_slice(&s.bytes[2..]);
        let design = super::design::design_with(&d, "plate", &stored);
        let hole = design.features.iter().find(|f| f.name == name).unwrap();
        assert_eq!(hole.translated, !slot, "{:?}", hole.notes);
        if slot {
            assert!(
                hole.notes[0].starts_with("no slot of its width"),
                "{:?}",
                hole.notes
            );
            assert!(!design.replayable());
        } else {
            assert!(
                hole.notes[0].starts_with("it changed nothing"),
                "{:?}",
                hole.notes
            );
            assert!(design.replayable(), "{:?}", design.features);
            let items = design.dump["timeline"]["items"].as_array().unwrap();
            let item = items.iter().find(|i| i["name"] == name).unwrap();
            assert_eq!(item["objectType"], "HoleFeature");
            assert_eq!(item["isSuppressed"], true);
        }
    }
}

/// A cut through all both ways (end condition type 9): two sides through
/// all.
#[test]
fn a_cut_through_all_both_ways() {
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.reference(0x20);
    s.name("Cut-Extrude2", 0x4000_01ca);
    s.end_condition(9, false);
    s.reference(0x30);
    s.dimension("D1", 0.014);
    d.extend_from_slice(&s.bytes[2..]);
    let design = design(&d, "plate");
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let cut = items.last().unwrap();
    assert_eq!(cut["name"], "Cut-Extrude2", "{:?}", design.features);
    assert_eq!(cut["detail"]["extentType"], "TwoSidesFeatureExtentType");
    for side in ["extentOne", "extentTwo"] {
        assert_eq!(
            cut["detail"][side]["_type"], "ThroughAllExtentDefinition",
            "{side}"
        );
    }
}

/// A square extruded 3 mm to its first side and 5 mm to its second
/// (mitcad#2930): both depths, MitCad's first side along the sketch's
/// normal, so the two change places where the first side is reversed. With
/// one direction by its end condition a `D2` is noted, not taken.
#[test]
fn an_extrusion_blind_on_both_sides_of_its_sketch() {
    let block = |two_sides: bool, reversed: bool| {
        let mut s = Stream::new(true);
        s.declare("moProfileFeature_c");
        s.name("Sketch1", 0x4000_0000);
        s.sketch(
            &[(0.0, 0.0), (0.04, 0.0), (0.04, 0.04), (0.0, 0.04)],
            &[
                Segment::Line(0, 1),
                Segment::Line(1, 2),
                Segment::Line(2, 3),
                Segment::Line(3, 0),
            ],
            Some(TOP),
            [0.0, 0.0, 0.0],
        );
        s.declare("moExtrusion_c");
        s.name("Boss-Extrude1", 0x4000_0140);
        if two_sides {
            s.blind_both_ways(reversed);
        } else {
            s.end_condition(0, reversed);
        }
        s.declare("ParallelPlaneDistanceDim_c");
        s.dimension("D1", 0.003);
        s.reference(0x30);
        s.dimension("D2", 0.005);
        let design = design(&s.bytes, "block");
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        let detail = items.last().unwrap()["detail"].clone();
        (detail, design.features[1].notes.clone())
    };
    let depth = |detail: &serde_json::Value, side: &str| {
        assert_eq!(detail[side]["_type"], "DistanceExtentDefinition");
        detail[side]["distance"]["value"].as_f64().unwrap()
    };
    for (reversed, one, two) in [(false, 0.3, 0.5), (true, 0.5, 0.3)] {
        let (detail, notes) = block(true, reversed);
        assert_eq!(detail["extentType"], "TwoSidesFeatureExtentType");
        assert!((depth(&detail, "extentOne") - one).abs() < 1e-12);
        assert!((depth(&detail, "extentTwo") - two).abs() < 1e-12);
        assert!(notes.is_empty(), "{notes:?}");
    }
    let (detail, notes) = block(false, false);
    assert_eq!(detail["extentType"], "OneSideFeatureExtentType");
    assert!((depth(&detail, "extentOne") - 0.3).abs() < 1e-12);
    assert_eq!(notes.len(), 1, "{notes:?}");
}

/// Without a depth, a blind end condition read is a look-alike: the first
/// object laid out as an end condition that is neither blind nor
/// mid-plane is taken, whatever follows its type.
#[test]
fn an_end_condition_that_is_not_blind_after_a_look_alike() {
    let object = |d: &mut Vec<u8>, tag: u8, kind: u8, tail: &[u8]| {
        d.extend_from_slice(&[tag, 0x82]);
        d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, kind, 0]);
        d.extend_from_slice(tail);
    };
    let mut d = vec![0x33; 8];
    object(&mut d, 0xfa, 1, &[0, 0, 1, 0, 0, 0]);
    d.extend_from_slice(&[0x33; 8]);
    object(&mut d, 0x05, 0, &[0; 6]);
    d.extend_from_slice(&[0; 32]);
    let found = super::design::end_condition_not_blind(&d, 0, d.len());
    assert_eq!(found.map(|(k, r, _)| (k, r)), Some((1, false)));
    // A blind object alone: none.
    let mut b = vec![0x33; 8];
    object(&mut b, 0x05, 0, &[0; 6]);
    b.extend_from_slice(&[0; 32]);
    assert_eq!(super::design::end_condition_not_blind(&b, 0, b.len()), None);
}

/// A cut up to the next face (end condition type 2): MitCad's To Next, its
/// direction as a through-all cut's.
#[test]
fn a_cut_up_to_the_next_face() {
    let mut d = plate(true);
    let mut s = Stream::new(true);
    s.reference(0x20);
    s.name("Cut-Extrude2", 0x4000_01ca);
    s.end_condition(2, true);
    d.extend_from_slice(&s.bytes[2..]);
    let design = design(&d, "plate");
    let items = design.dump["timeline"]["items"].as_array().unwrap();
    let cut = items.last().unwrap();
    assert_eq!(cut["name"], "Cut-Extrude2", "{:?}", design.features);
    assert_eq!(
        cut["detail"]["extentOne"]["_type"],
        "ToNextExtentDefinition"
    );
    assert_eq!(
        cut["detail"]["extentOne"]["isPositiveDirection"],
        items[3]["detail"]["extentOne"]["isPositiveDirection"]
    );
}

/// A sketch-driven pattern's points from its stored copies: each place's
/// move (the one most of its faces share), the anchor the centre of the
/// faces copied to the first place.
#[test]
fn a_sketch_patterns_points_from_its_stored_copies() {
    use super::pattern::{StoredCopy, at_points};
    let copy = |place: i64, from: [f64; 3], by: [f64; 3]| StoredCopy {
        place: vec![place],
        from,
        to: std::array::from_fn(|i| from[i] + by[i]),
    };
    let (a, b) = ([0.01, 0.0, 0.0], [0.03, 0.0, 0.0]);
    let copies = vec![
        copy(2, a, [0.0, 0.05, 0.0]),
        copy(1, a, [0.0, 0.02, 0.0]),
        copy(1, b, [0.0, 0.02, 0.0]),
        copy(2, b, [0.0, 0.05, 0.0]),
        // A copied face a later feature changed.
        copy(2, b, [0.0, 0.05, 0.004]),
    ];
    let detail = at_points(&copies).expect("its points");
    let cm = |v: &serde_json::Value| -> Vec<f64> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| (x.as_f64().unwrap() * 1e6).round() / 1e6)
            .collect()
    };
    assert_eq!(cm(&detail["anchor"]), [2.0, 0.0, 0.0]);
    let points: Vec<Vec<f64>> = detail["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(cm)
        .collect();
    assert_eq!(points, [vec![2.0, 2.0, 0.0], vec![2.0, 5.0, 0.0]]);
    assert!(at_points(&[]).is_err());
}

/// A 3D sketch's points: entity records as a sketch's, the kind word
/// `0e 00`, then x, y and z (model metres); other records are left out.
#[test]
fn a_3d_sketchs_points() {
    let header = [
        0xff, 0xff, 0x1f, 0x00, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00,
        0x80, 0xbf,
    ];
    let mut d = vec![0x33; 8];
    for (kind, p) in [(0x0e_u8, [0.0_f64, 0.004, -0.045]), (0x1e, [0.5, 0.5, 0.5])] {
        d.extend_from_slice(&header);
        d.extend_from_slice(&[2, 0, 0, 0, 0, 0, 4, 0, 2, 0, 1, 0]);
        d.extend_from_slice(&[0; 19]);
        d.extend_from_slice(&1.0f64.to_le_bytes());
        d.extend_from_slice(&[kind, 0]);
        for v in p {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&[1, 0, 0, 0]);
    }
    assert_eq!(
        sketch::points_3d(&d, 0, d.len()),
        vec![[0.0, 0.004, -0.045]]
    );
}

/// A sketch on a face with its axes turned half a turn in the plane: the
/// face's frame, then the turn with an empty translation; the plane is the
/// face's, its axes the face's turned.
#[test]
fn a_sketch_on_a_face_turned_in_its_plane() {
    let doubles = |d: &mut Vec<u8>, v: &[f64]| {
        for x in v {
            d.extend_from_slice(&x.to_le_bytes());
        }
    };
    let mut d = vec![0x33; 16];
    // The face's frame: a plane facing -y at y = -10 mm (rows; its
    // columns are the axes), its translation, its scale.
    d.push(1);
    doubles(&mut d, &[1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0]);
    doubles(&mut d, &[0.0, 0.0, -0.01, 1.0]);
    d.extend_from_slice(&[0, 1, 0, 1]);
    // The turn, an empty translation, the last scale and its trailer.
    doubles(&mut d, &[-1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 1.0]);
    doubles(&mut d, &[0.0, 0.0, 0.0, 1.0]);
    d.extend_from_slice(&[0, 2, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
    d.extend_from_slice(&[0x33; 16]);
    let f = sketch::frame(&d, 0, d.len()).expect("a frame");
    assert_eq!(f.axis(0), [-1.0, 0.0, 0.0]);
    assert_eq!(f.axis(1), [0.0, 0.0, -1.0]);
    assert_eq!(f.axis(2), [0.0, -1.0, 0.0]);
    assert!(
        f.origin
            .iter()
            .zip([0.0, -0.01, 0.0])
            .all(|(a, b)| (a - b).abs() < 1e-12),
        "{:?}",
        f.origin
    );
}

/// A hole's suppression flag after its sizes: 1 suppressed, 0 not; a
/// tapped hole's thread object in its place, or no block: not read.
#[test]
fn a_holes_suppression_flag_after_its_sizes() {
    let data = |after: &[u8]| {
        let mut d = vec![0x3f; 40];
        d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0xf0, 0x3f, 0, 0, 0]);
        d.extend_from_slice(&[
            4, 0, 0, 0, 0xfb, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0xfa, 0, 0, 0,
        ]);
        d.extend_from_slice(&[0; 12]);
        d.extend_from_slice(after);
        d.extend_from_slice(&[0x2d, 1, 0, 0, 0, 0, 0, 0]);
        d
    };
    let flag = |d: &[u8]| archive::hole_suppressed(d, 0, d.len());
    assert_eq!(flag(&data(&[1, 0, 0, 0])), Some(true));
    assert_eq!(flag(&data(&[0, 0, 0, 0])), Some(false));
    // A cosmetic thread's class declaration where the flag would be.
    assert_eq!(flag(&data(&[0xff, 0xff, 1, 0, 0x12, 0])), None);
    assert_eq!(flag(&[0; 64]), None);
}

/// A rectangle whose right side is drawn on the ends of a construction line
/// drawn before it, the other way round: the one curve kept is drawn, so
/// the rectangle bounds a profile (mitcad#2930).
#[test]
fn a_drawn_line_on_a_construction_lines_points() {
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[(0.0, 0.0), (0.02, 0.0), (0.02, 0.01), (0.0, 0.01)],
        &[
            Segment::CenterLine(1, 2),
            Segment::Line(0, 1),
            Segment::Line(2, 1),
            Segment::Line(2, 3),
            Segment::Line(3, 0),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    let nodes = archive::nodes(&s.bytes);
    let sk = sketch::read(
        &s.bytes,
        nodes[0].end,
        nodes.get(1).map_or(s.bytes.len(), |n| n.start),
    );
    assert_eq!(sk.curves.len(), 4);
    assert_eq!(sk.curves[0], Curve::Line { start: 1, end: 2 });
    assert_eq!(sk.construction, [false; 4]);
    // The construction line alone stays construction.
    let mut s = Stream::new(true);
    s.declare("moProfileFeature_c");
    s.name("Sketch1", 0x4000_0000);
    s.sketch(
        &[(0.0, 0.0), (0.02, 0.0)],
        &[Segment::CenterLine(0, 1), Segment::CenterLine(1, 0)],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    let nodes = archive::nodes(&s.bytes);
    let sk = sketch::read(
        &s.bytes,
        nodes[0].end,
        nodes.get(1).map_or(s.bytes.len(), |n| n.start),
    );
    assert_eq!(sk.construction, [true]);
}

/// A feature whose word right after its name is 1 (else 0) is suppressed
/// in every configuration: it comes in suppressed, as with the flag after
/// its id; another value there (4) is not read (mitcad#2930: an old bar's
/// extrusion at the end of a part's tree, which refilled its cuts).
#[test]
fn a_one_after_the_name_suppresses_a_feature() {
    for (lead, suppressed) in [(1u8, true), (4, false), (0, false)] {
        let mut d = plate(true);
        let (_, stored) = holed_plate(true);
        let mut s = Stream::new(true);
        s.declare("Fillet_c");
        s.named("Fillet1", 0x4000_0000, 80);
        // `named` writes the word, the code, the id and 20 bytes.
        let at = s.bytes.len() - 32;
        s.bytes[at] = lead;
        s.declare("ParallelPlaneDistanceDim_c");
        s.dimension("D1", 0.001);
        d.extend_from_slice(&s.bytes[2..]);
        let nodes = archive::nodes(&d);
        let fillet = nodes.iter().find(|n| n.name == "Fillet1").unwrap();
        assert_eq!(archive::suppressed(&d, fillet), suppressed, "{lead}");
        let design = super::design::design_with(&d, "plate", &stored);
        assert_eq!(design.replayable(), suppressed, "{lead}");
        assert_eq!(design.suppressed.len(), usize::from(suppressed), "{lead}");
    }
}

/// The replay's outcomes by kind (mitcad#2930): each feature is its item
/// of the same name; a hole's slot, which comes in as a sketch and a cut
/// of the hole's name, is its cut; a feature the replay has no item of is
/// counted apart.
#[test]
fn a_replays_outcomes_are_counted_by_kind() {
    use super::design::{Design, Feature};
    use super::{ReplayedItem, outcomes_by_kind};
    use serde_json::json;
    let feature = |name: &str, kind: Kind| Feature {
        name: name.to_owned(),
        kind,
        translated: true,
        notes: Vec::new(),
    };
    let design = Design {
        dump: json!({}),
        features: vec![
            feature("Sketch1", Kind::Sketch),
            feature("Boss-Extrude1", Kind::Extrude),
            feature("Sketch2", Kind::Sketch),
            feature("Cut-Extrude1", Kind::Extrude),
            feature("Slot1", Kind::Hole),
            feature("Fillet1", Kind::Other("fillet")),
            feature("Chamfer1", Kind::Other("chamfer")),
        ],
        last_modelling_item: None,
        base_item: None,
        suppressed: Vec::new(),
        pictures: 0,
    };
    let item = |name, object_type, outcome| ReplayedItem {
        name,
        object_type,
        outcome,
    };
    let items = [
        item("Sketch1", "Sketch", "parametric"),
        item("Boss-Extrude1", "ExtrudeFeature", "parametric"),
        item("Sketch2", "Sketch", "parametric"),
        item("Cut-Extrude1", "ExtrudeFeature", "fallback"),
        item("Slot1", "Sketch", "parametric"),
        item("Slot1", "ExtrudeFeature", "skipped"),
        item("Fillet1", "FilletFeature", "skipped"),
    ];
    assert_eq!(
        outcomes_by_kind(&design, &items),
        json!({
            "sketch": {"parametric": 2},
            "extrude": {"parametric": 1, "fallback": 1},
            "hole": {"skipped": 1},
            "fillet": {"skipped": 1},
            "chamfer": {"no item": 1},
        })
    );
}

/// A dimension's value record: `ff ff ff ff`, the value, the u32s 8, 16, 1
/// and 1, the value again.
fn dimension_record(d: &mut Vec<u8>, shown: f64, value: f64) {
    d.extend_from_slice(&[0xff; 4]);
    d.extend_from_slice(&shown.to_le_bytes());
    for v in [8u32, 16, 1, 1] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    d.extend_from_slice(&value.to_le_bytes());
    d.extend_from_slice(&[0xff, 0xfe, 0xff, 0x00]);
}

/// A sheet metal cut's end condition as the reporter's part of mitcad#5234
/// keeps it (ten zero bytes, its class tag, the u32 after the u16 0 set,
/// type 0, blind), then its first side's dimension record holding the
/// sheet's thickness, 1.2 mm (shown as 1.2000000000000066 mm), and no
/// depth dimension: blind, its depth linked to the thickness.
#[test]
fn a_blind_cut_s_depth_linked_to_the_sheet_thickness() {
    let mut d = vec![0x33; 16];
    d.extend_from_slice(&[0; 10]);
    d.extend_from_slice(&[0xee, 0x83]);
    let q = d.len();
    d.extend_from_slice(&[0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    d.extend_from_slice(&[0; 6]);
    // The next object (its display), then the record.
    d.extend_from_slice(&[0x00, 0x82]);
    d.extend_from_slice(&[0; 40]);
    d.extend_from_slice(&[2, 0, 2, 0, 0x67, 0x04, 0x00, 0x82]);
    d.extend_from_slice(&[0; 8]);
    d.extend_from_slice(&[0xff, 0xfe, 0xff, 0x00, 0, 0, 0, 0]);
    let record = d.len();
    dimension_record(&mut d, 0.0012000000000000066, 0.0012);
    d.extend_from_slice(&[0; 32]);
    let found = super::design::end_condition(&d, 0, d.len(), None);
    assert_eq!(found, Some((0, false, q)));
    assert_eq!(
        super::design::dimension_record(&d, q, d.len()),
        Some((0.0012, record))
    );
    assert_eq!(
        super::design::linked_depth(&d, q, d.len(), 0.0012),
        Some(0.0012)
    );
    // Within 0.01 mm of the thickness the sheet's faces show.
    assert_eq!(
        super::design::linked_depth(&d, q, d.len(), 0.001205),
        Some(0.0012)
    );
    // Another thickness: no link.
    assert_eq!(super::design::linked_depth(&d, q, d.len(), 0.0015), None);
    // A scan that starts past the record finds none.
    assert_eq!(
        super::design::linked_depth(&d, record + 1, d.len(), 0.0012),
        None
    );
}

/// A record whose two values disagree, or of other counts, is no
/// dimension's value record.
#[test]
fn a_dimension_record_s_two_values_agree() {
    let mut d = vec![0x33; 8];
    dimension_record(&mut d, 0.0012, 0.0013);
    assert_eq!(super::design::dimension_record(&d, 0, d.len()), None);
    let mut d = vec![0x33; 8];
    dimension_record(&mut d, 0.01, 0.01);
    d[8 + 12] = 9;
    assert_eq!(super::design::dimension_record(&d, 0, d.len()), None);
    let mut d = vec![0x33; 8];
    dimension_record(&mut d, 0.01, 0.01);
    assert_eq!(
        super::design::dimension_record(&d, 0, d.len()),
        Some((0.01, 8))
    );
}

/// Where a part keeps no feature stream (saved in 2006 or before), its
/// tree is read from its model stream; one whose model stream holds no
/// tree read says that its tree is not read yet, not that it keeps none;
/// a part of feature streams that keeps none for the configuration keeps
/// no tree for it (mitcad#5441).
#[test]
fn a_tree_in_the_model_stream_or_not_read_yet() {
    use super::{TREE_NOT_READ_YET, design_of, tree_not_read_reason, tree_stream};
    use crate::container::ContainerKind;
    use crate::write::container;
    let declare = |d: &mut Vec<u8>, class: &str| {
        d.extend_from_slice(&[0xff, 0xff, 0x01, 0x00]);
        d.extend_from_slice(&u16::try_from(class.len()).expect("short").to_le_bytes());
        d.extend_from_slice(class.as_bytes());
    };
    // The part's header, then (with a tree) a folder and the relations.
    let model = |tree: bool| {
        let mut d = Vec::new();
        declare(&mut d, "moPart_c");
        d.extend_from_slice(&[0; 16]);
        if tree {
            declare(&mut d, "moCommentsFolder_c");
            d.extend_from_slice(&[0x41, 0x80, 0xff, 0xfe, 0xff, 0x01, b'C', 0]);
            d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0x0e, 0, 0, 0]);
            d.extend_from_slice(&[0; 16]);
        }
        declare(&mut d, "moRelMgr_c");
        d.extend_from_slice(&[0; 16]);
        d
    };
    let part = |streams: &[(&str, Vec<u8>)]| {
        crate::PartFile::parse(container(ContainerKind::Compound, streams)).expect("a part")
    };
    // A tree in the model stream: read, the relations left out.
    let with_tree = part(&[("Contents/Config-0", model(true))]);
    let tree = tree_stream(&with_tree, 0).expect("the model stream's tree");
    assert!(!tree.windows(10).any(|w| w == b"moRelMgr_c"));
    let design = design_of(&with_tree, 0, "part").expect("a design");
    assert!(design.features.is_empty());
    // No tree read in it: not read yet.
    let without = part(&[("Contents/Config-0", model(false))]);
    assert!(design_of(&without, 0, "part").is_none());
    assert_eq!(tree_not_read_reason(&without, 0), TREE_NOT_READ_YET);
    // A part of feature streams without one for the configuration: its
    // model stream is not looked into.
    let other = part(&[
        ("Contents/Config-0", model(true)),
        ("Contents/Config-1-ResolvedFeatures", plate(false)),
    ]);
    assert!(tree_stream(&other, 0).is_none());
    assert_eq!(
        tree_not_read_reason(&other, 0),
        "the part keeps no feature tree for its configuration"
    );
    assert!(tree_stream(&other, 1).is_some());
}

/// Coordinate systems named after their datums (`DEF`) beside a chamfer, a
/// split line and a fillet declared earlier (mitcad#2930, NIST's CTC 2,
/// CTC 4 and FTC 8): the code's lowest bit leaves out the chamfer's and the
/// split line's classes, and what is left (a point, a coordinate system)
/// changes no body whichever it is. A code that may be a feature's, or
/// none, leaves them of an unknown type.
#[test]
fn a_datum_s_name_is_reference_geometry() {
    let node = |name: &str, class: Option<&str>, reference: Option<u32>, code: u32| archive::Node {
        name: name.into(),
        class: class.map(Into::into),
        reference,
        start: 0,
        end: 0,
        code,
        id: 7,
    };
    let resolved = |code: u32| {
        let mut nodes = vec![
            node("Point1", Some("moRefPoint_c"), None, 0xc000_0000),
            node("ABC", Some("moCoordSys_c"), None, 0xc000_0000),
            node("Chamfer1", Some("Chamfer_c"), None, 0xc000_0001),
            node("Split Line1", Some("moPLine_c"), None, 0xc000_0001),
            node("DEF", None, Some(40), code),
        ];
        archive::resolve(&mut nodes);
        nodes[4].class.clone()
    };
    assert_eq!(
        resolved(0xc000_0000).as_deref(),
        Some(archive::REFERENCE_GEOMETRY)
    );
    // The bit set: a chamfer or a split line, not told apart.
    assert_eq!(resolved(0xc000_0001), None);
    assert_eq!(resolved(0), None);
    // One class left is that class.
    let mut nodes = vec![
        node("Fillet1", Some("Fillet_c"), None, 0xc000_0000),
        node("Chamfer1", Some("Chamfer_c"), None, 0xc000_0001),
        node("Bore edge", None, Some(40), 0xc000_0001),
    ];
    archive::resolve(&mut nodes);
    assert_eq!(nodes[2].class.as_deref(), Some("Chamfer_c"));
}

/// A sketched bend of sheet metal (`moSM3dBend_c`, mitcad#5923: the
/// reporter's sheet metal part of 2006 in GitHub #1840) is listed as a
/// sketched bend rather than as another feature; its bend (`moOneBend_c`
/// right after it) is part of it, not a feature of its own. On a body no
/// base flange made it is not translated and the history not replayed
/// (mitcad#6212: one of a base flange's plate is a fold,
/// `sheet::tests::a_sketched_bend_of_a_plate`).
#[test]
fn a_sketched_bend_is_listed_as_not_translated_with_its_bend() {
    let mut d = plate(false);
    let mut s = Stream::new(false);
    s.declare("moSM3dBend_c");
    s.name("Sketched Bend1", 0x4000_0000);
    s.declare("moOneBend_c");
    s.name("SketchBend1", 0x4000_0000);
    d.extend_from_slice(&s.bytes[2..]);
    let design = design(&d, "plate");
    assert!(!design.replayable());
    let bend = design
        .features
        .iter()
        .find(|f| f.name == "Sketched Bend1")
        .expect("the sketched bend is listed");
    assert_eq!(bend.kind, Kind::Other("sketched bend"));
    assert!(!bend.translated);
    assert_eq!(
        bend.notes,
        ["a sketched bend on a sheet no flat base flange read made is not translated yet"]
    );
    assert!(
        design.features.iter().all(|f| f.name != "SketchBend1"),
        "{:?}",
        design.features
    );
}

/// The layout part the import's tests read (`write::layout_part`,
/// mitcad#6674) keeps no body, and its history is one sketch read whole.
#[test]
fn the_layout_part_written_for_tests_holds_a_sketch_only() {
    use crate::container::ContainerKind;
    for kind in [ContainerKind::Compound, ContainerKind::Records] {
        let part = crate::PartFile::parse(crate::write::layout_part(kind)).expect("a part");
        let id = part.active().expect("its configuration").id;
        let read = part.bodies(id, &mitcad_xt::Options::default());
        assert!(read.bodies.is_empty() && read.errors.is_empty());
        let design = super::design_of(&part, id, "outline").expect("its history");
        assert!(design.sketches_only(), "{:?}", design.features);
        assert_eq!(design.features.len(), 1);
    }
}
