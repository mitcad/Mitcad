// SPDX-License-Identifier: MIT
//! Sketch contents: texts, polygons, sketch patterns, offsets and curve flags.

use super::*;
use mitcad_model_api::DocumentApi;

#[test]
fn sketch_texts_keep_style_frame_and_path() {
    // A text in a frame of four construction lines turned 90 degrees, and a
    // text fitted on an arc below it (cm in the IR).
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let line = |id: &str, a: &str, b: &str| {
        json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b,
               "isConstruction": true})
    };
    let sketch = json!({
        "index": 0, "name": "Sketch1", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", 0.0, 0.0), p("p1", 0.0, 4.0), p("p2", -2.0, 4.0), p("p3", -2.0, 0.0),
                       p("p4", 5.0, 0.0), p("p5", 7.0, 0.0), p("p6", 3.0, 0.0)],
            "curves": [line("c0", "p0", "p1"), line("c1", "p1", "p2"),
                       line("c2", "p2", "p3"), line("c3", "p3", "p0"),
                       {"id": "c4", "type": "SketchArc", "centerSketchPoint": "p4",
                        "startSketchPoint": "p5", "endSketchPoint": "p6"}],
            "texts": [
                {"id": "t0", "text": "AB", "height": 0.5, "position": [0.0, 0.0, 0.0],
                 "angle": std::f64::consts::FRAC_PI_2, "fontName": "Arial", "textStyle": 3,
                 "isHorizontalFlip": true,
                 "definition": {"_type": "MultiLineTextDefinition",
                                "rectangleLines": [{"kind": "sketch_entity", "id": "c0"},
                                                   {"kind": "sketch_entity", "id": "c1"},
                                                   {"kind": "sketch_entity", "id": "c2"},
                                                   {"kind": "sketch_entity", "id": "c3"}],
                                "horizontalAlignment": 1, "verticalAlignment": "MiddleVerticalAlignment",
                                "characterSpacing": 10.0}},
                {"id": "t1", "text": "C", "height": 0.4, "position": [5.0, 2.0, 0.0],
                 "definition": {"_type": "FitOnPathTextDefinition",
                                "path": {"kind": "sketch_entity", "id": "c4"}, "isAbovePath": false}}
            ]
        }
    });
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &timeline_dump(vec![sketch]));
    let s: Value =
        serde_json::from_str(&doc.query(r#"{"query": "sketch", "uid": "F1"}"#).unwrap()).unwrap();
    let t = &s["texts"][0];
    assert_eq!(
        (t["bold"].clone(), t["italic"].clone()),
        (json!(true), json!(true))
    );
    assert_eq!(t["flip_x"], true);
    assert_eq!(t["height"], 5.0);
    assert_eq!(
        (t["align"].clone(), t["valign"].clone()),
        (json!("center"), json!("middle"))
    );
    assert_eq!(t["spacing"], 10.0);
    // Turned a quarter: the baseline runs up from (0, 0) along x = 0, and
    // the text's up is -x.
    let id = |stored: &str| {
        s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| {
                let at = &e["at"];
                e["type"] == "point"
                    && match stored {
                        "p0" => at == &json!([0.0, 0.0]),
                        "p1" => at == &json!([0.0, 40.0]),
                        _ => at == &json!([-20.0, 0.0]),
                    }
            })
            .unwrap()["id"]
            .clone()
    };
    assert_eq!(t["frame"], json!([id("p0"), id("p1"), id("p3")]));
    let path = &s["texts"][1]["path"];
    assert_eq!(
        (path["above"].clone(), path["fit"].clone()),
        (json!(false), json!(true))
    );
    assert!(path["curve"].as_str().unwrap().starts_with('c'));
    assert!(
        s["regions"].as_array().unwrap().len() > 2,
        "the letters bound regions"
    );
}

#[test]
fn a_text_below_a_circle_starts_where_the_files_circle_starts() {
    // mitcad#1177: a left-aligned text below a construction circle (the
    // file's text above the circle turned round) ends where the file's
    // circle starts as a path: Mitcad's text hangs below the circle, right
    // aligned, the circle starting there.
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let start = -84f64.to_radians();
    let sketch = json!({
        "index": 0, "name": "Sketch1", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", 0.0, 0.0)],
            "curves": [{"id": "c0", "type": "SketchCircle", "centerSketchPoint": "p0",
                        "radius": 4.25, "isConstruction": true,
                        "geometry": {"type": "Circle3D", "center": [0.0, 0.0, 0.0],
                                     "normal": [0.0, 0.0, 1.0], "radius": 4.25}}],
            "texts": [
                {"id": "t0", "text": "1/16", "height": 0.5, "fontName": "Arial",
                 "definition": {"_type": "AlongPathTextDefinition",
                                "path": {"kind": "sketch_entity", "id": "c0"},
                                "isAbovePath": false,
                                "horizontalAlignment": "LeftHorizontalAlignment"},
                 "_f3d": {"kind": 1, "pathStart": start}}
            ]
        }
    });
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &timeline_dump(vec![sketch]));
    let s: Value =
        serde_json::from_str(&doc.query(r#"{"query": "sketch", "uid": "F1"}"#).unwrap()).unwrap();
    let t = &s["texts"][0];
    assert_eq!(t["align"], "right", "{t}");
    assert_eq!(t["path"]["above"], false, "{t}");
    assert_eq!(t["no_kerning"], true, "{t}");
    let circle = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "circle")
        .unwrap();
    assert_eq!(t["path"]["curve"], circle["id"]);
    let at = circle["start_angle"].as_f64().unwrap();
    assert!((at - start).abs() < 1e-12, "{circle}");
}

#[test]
fn a_text_above_a_circle_reads_clockwise_from_its_start() {
    // mitcad#5104: a left-aligned text above a circle of the profile that
    // turns counter-clockwise about the sketch normal lies outside the
    // circle and reads clockwise from where the circle starts (its left
    // point here): the file runs a whole circle against its turning.
    // Mitcad's circle turns counter-clockwise from that start: the text is
    // turned half round on it (both flips) and right aligned, which puts
    // each character where the file's is.
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let start = std::f64::consts::PI;
    let sketch_on = |flip: bool, align: &str, clockwise: bool, above: bool| {
        json!({
            "index": 0, "name": "Sketch1", "objectType": "Sketch",
            "detail": {
                "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
                "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                    [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
                "points": [p("p0", 0.0, 0.0)],
                "curves": [{"id": "c0", "type": "SketchCircle", "centerSketchPoint": "p0",
                            "radius": 0.4,
                            "geometry": {"type": "Circle3D", "center": [0.0, 0.0, 0.0],
                                         "normal": [0.0, 0.0, 1.0], "radius": 0.4}}],
                "texts": [
                    {"id": "t0", "text": "625ZZ", "height": 0.08, "fontName": "Arial",
                     "isHorizontalFlip": flip,
                     "definition": {"_type": "AlongPathTextDefinition",
                                    "path": {"kind": "sketch_entity", "id": "c0"},
                                    "isAbovePath": above,
                                    "horizontalAlignment": align},
                     "_f3d": {"kind": 1, "pathStart": start, "pathClockwise": clockwise}}
                ]
            }
        })
    };
    let on = |flip: bool, align: &str, clockwise: bool, above: bool| {
        let mut doc = Document::new(MockKernel::default());
        import(
            &mut doc,
            &timeline_dump(vec![sketch_on(flip, align, clockwise, above)]),
        );
        let s: Value =
            serde_json::from_str(&doc.query(r#"{"query": "sketch", "uid": "F1"}"#).unwrap())
                .unwrap();
        let circle = s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["type"] == "circle")
            .unwrap()
            .clone();
        (s["texts"][0].clone(), circle)
    };
    let text_and_circle = |flip: bool, align: &str| on(flip, align, false, true);
    let (t, circle) = text_and_circle(false, "LeftHorizontalAlignment");
    assert_eq!(t["align"], "right", "{t}");
    assert_eq!(
        (t["flip_x"].clone(), t["flip_y"].clone()),
        (json!(true), json!(true)),
        "{t}"
    );
    assert!(t["path"].get("above").is_none(), "{t}");
    assert_eq!(t["path"]["curve"], circle["id"]);
    // The circle is no construction circle and has no seam of its own:
    // it starts where the file's circle starts as a path.
    let at = circle["start_angle"].as_f64().unwrap();
    assert!((at - start).abs() < 1e-12, "{circle}");
    // A right-aligned text is left aligned on Mitcad's circle, a centred
    // one stays centred, and the file's own flip turns back.
    let (t, _) = text_and_circle(true, "RightHorizontalAlignment");
    assert!(t.get("align").is_none(), "{t}");
    assert!(t.get("flip_x").is_none(), "{t}");
    assert_eq!(t["flip_y"], true, "{t}");
    let (t, _) = text_and_circle(false, "CenterHorizontalAlignment");
    assert_eq!(t["align"], "center", "{t}");
    // A circle turning clockwise is run counter-clockwise: a text above it
    // is Mitcad's own (inside, reading counter-clockwise from the start),
    // and one below hangs on Mitcad's right turned half round (inside,
    // reading clockwise, ending at the start), its alignment kept.
    let (t, _) = on(false, "LeftHorizontalAlignment", true, true);
    assert!(t.get("align").is_none(), "{t}");
    assert!(
        t.get("flip_x").is_none() && t.get("flip_y").is_none(),
        "{t}"
    );
    assert!(t["path"].get("above").is_none(), "{t}");
    let (t, _) = on(false, "LeftHorizontalAlignment", true, false);
    assert!(t.get("align").is_none(), "{t}");
    assert_eq!(
        (t["flip_x"].clone(), t["flip_y"].clone()),
        (json!(true), json!(true)),
        "{t}"
    );
    assert_eq!(t["path"]["above"], false, "{t}");
    // Below a counter-clockwise circle: the drill index of mitcad#1177,
    // hanging on Mitcad's right with its ends swapped, not turned.
    let (t, _) = on(false, "LeftHorizontalAlignment", false, false);
    assert_eq!(t["align"], "right", "{t}");
    assert!(
        t.get("flip_x").is_none() && t.get("flip_y").is_none(),
        "{t}"
    );
    assert_eq!(t["path"]["above"], false, "{t}");
}

#[test]
fn a_text_in_a_box_needs_no_position_of_its_own() {
    // The file's box: its first line runs along the text's baseline (here
    // towards -x, a half turn) from the text's corner; the API gives the
    // text no position and angle. A text without a box has no place.
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let line = |id: &str, a: &str, b: &str| {
        json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b,
               "isConstruction": true})
    };
    let sketch = json!({
        "index": 0, "name": "Sketch1", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", 4.0, 2.0), p("p1", 3.0, 2.0), p("p2", 3.0, 1.0), p("p3", 4.0, 1.0)],
            "curves": [line("c0", "p0", "p1"), line("c1", "p1", "p2"),
                       line("c2", "p2", "p3"), line("c3", "p3", "p0")],
            "texts": [
                {"id": "t0", "text": "A B", "height": 0.3, "fontName": "Arial",
                 "lineSpacing": 0.25, "penAligned": true, "inkTop": true,
                 "glyphs": [
                     {"advance": 0.2, "contours": [[[[0.0, 0.0], [0.15, 0.0]],
                                                    [[0.15, 0.0], [0.075, 0.21]],
                                                    [[0.075, 0.21], [0.0, 0.0]]]]},
                     {"advance": 0.0},
                     {"advance": 0.2, "contours": [[[[0.0, 0.0], [0.15, 0.0]],
                                                    [[0.15, 0.0], [0.15, 0.21]],
                                                    [[0.15, 0.21], [0.0, 0.0]]]]}
                 ],
                 "definition": {"_type": "MultiLineTextDefinition",
                                "rectangleLines": [{"kind": "sketch_entity", "id": "c0"},
                                                   {"kind": "sketch_entity", "id": "c1"},
                                                   {"kind": "sketch_entity", "id": "c2"},
                                                   {"kind": "sketch_entity", "id": "c3"}],
                                "horizontalAlignment": "LeftHorizontalAlignment",
                                "verticalAlignment": "TopVerticalAlignment"}},
                {"id": "t1", "text": "X", "height": 0.3,
                 "definition": {"_type": "MultiLineTextDefinition"}}
            ]
        }
    });
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &timeline_dump(vec![sketch]));
    let s: Value =
        serde_json::from_str(&doc.query(r#"{"query": "sketch", "uid": "F1"}"#).unwrap()).unwrap();
    let texts = s["texts"].as_array().unwrap();
    assert_eq!(texts.len(), 1, "{s}");
    let t = &texts[0];
    assert_eq!(
        (t["cap_height"].clone(), t["wrap"].clone()),
        (json!(true), json!(true))
    );
    // The `.ipt` decoder's measures (mitcad#414).
    assert_eq!(
        (
            t["line_spacing"].clone(),
            t["pen_align"].clone(),
            t["ink_top"].clone()
        ),
        (json!(2.5), json!(true), json!(true))
    );
    // The glyphs the file stores (mitcad#416) are the shapes while the font
    // is missing (the mock kernel has no Arial): the A a triangle 1.5 mm
    // wide and 2.1 mm high.
    assert_eq!(
        (
            t["has_glyphs"].clone(),
            t["stored_outlines"].clone(),
            t["family"].clone()
        ),
        (json!(true), json!(true), json!("Arial"))
    );
    let id = t["id"].as_str().unwrap();
    let area = s["regions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == format!("r{{{id}.g0.c0}}"))
        .unwrap_or_else(|| panic!("{}", s["regions"]))["area"]
        .as_f64()
        .unwrap();
    assert!((area - 1.575).abs() < 1e-9, "{area}");
    assert!((t["angle"].as_f64().unwrap() - std::f64::consts::PI).abs() < 1e-9);
    let at = |x: f64, y: f64| {
        s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["type"] == "point" && e["at"] == json!([x, y]))
            .unwrap()["id"]
            .clone()
    };
    // The corner, the corner along the baseline and the one up (-y).
    assert_eq!(
        t["frame"],
        json!([at(40.0, 20.0), at(30.0, 20.0), at(40.0, 10.0)])
    );
}

/// mitcad#6: the file's light bulbs are kept where they differ from Mitcad's
/// default (a sketch hidden while a feature uses it, construction geometry
/// shown), and only there; unknown ones follow the default.
#[test]
fn light_bulbs_are_kept_where_they_differ_from_the_default() {
    let sketch = |index: i64, bulb: Option<bool>| {
        let mut s = rectangle_sketch(index);
        s["detail"]["dimensions"] = json!([]);
        if let Some(on) = bulb {
            s["props"] = json!({"isLightBulbOn": on});
        }
        s
    };
    let plane = |index: i64, on: bool| {
        json!({"index": index, "name": format!("Plane{index}"), "objectType": "ConstructionPlane",
               "detail": {"geometry": {"type": "Plane", "origin": [0.0, 0.0, 1.0],
                                       "normal": [0.0, 0.0, 1.0]}},
               "props": {"isLightBulbOn": on}})
    };
    let items = vec![
        sketch(0, Some(true)), // Sketch1: used and shown: kept
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        sketch(2, Some(false)), // Sketch3: unused and hidden: kept
        sketch(3, Some(false)), // Sketch4: used and hidden: the default
        extrude(4, 3, "NewBodyFeatureOperation", "d2"),
        sketch(5, Some(true)), // Sketch6: unused and shown: the default
        sketch(6, None),       // Sketch7: unknown and unused: shown
        plane(7, false),       // hidden: kept
        plane(8, true),        // shown: the default
        sketch(9, None),       // Sketch10: unknown and used: hidden
        extrude(10, 9, "NewBodyFeatureOperation", "d2"),
    ];
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &timeline_dump(items));
    let kept: Vec<(String, bool)> = doc
        .features()
        .filter_map(|f| Some((f.name.clone(), doc.feature_visible(f.uid)?)))
        .collect();
    assert_eq!(
        kept,
        [
            ("Sketch1".to_owned(), true),
            ("Sketch3".to_owned(), false),
            ("Plane7".to_owned(), false)
        ],
        "{}",
        report.text()
    );
    assert_eq!(
        report.light_bulbs,
        LightBulbReport {
            sketch_bulbs: 6,
            sketch_bulbs_unknown: 2,
            construction_bulbs: 2,
            construction_bulbs_unknown: 0,
            hidden_by_file: 3,
            hidden_by_default: 1,
            bulbs_set: 3,
            copied: 0,
            copies_differ: 0,
            carrier_planes: 0,
            // Sketch1 and Sketch6 shown, as in the file (Sketch7 and
            // Sketch10 not known), and Plane8.
            sketches_shown: 2,
            sketches_shown_in_file: 2,
            construction_shown: 1,
            construction_shown_in_file: 1,
            differ_from_file: 0,
            sketch_folders_hidden: 0,
            body_folders_hidden: 0,
            construction_folders_hidden: 0,
        }
    );
    assert!(
        report
            .text()
            .contains("light bulbs: 6 sketches (2 unknown)")
    );
    assert!(
        report
            .text()
            .contains("3 hidden by the file, 1 hidden by default")
    );
    let uid = |name: &str| doc.features().find(|f| f.name == name).unwrap().uid;
    let shown = |doc: &Document<MockKernel>, name: &str| {
        doc.feature_shown(doc.features().find(|f| f.name == name).unwrap().uid)
    };
    assert_eq!(shown(&doc, "Sketch4"), Some(false));
    assert_eq!(shown(&doc, "Sketch6"), Some(true));
    assert_eq!(shown(&doc, "Sketch7"), Some(true));
    assert_eq!(shown(&doc, "Plane8"), Some(true));
    assert_eq!(shown(&doc, "Sketch10"), Some(false));
    // A sketch that follows the default shows when its consumer goes.
    let extrude4 = uid("Extrude4");
    doc.delete_feature(extrude4, false).unwrap();
    assert_eq!(shown(&doc, "Sketch4"), Some(true));
}

/// mitcad#2704: the fixed plane the import makes to carry a sketch whose
/// face or plane it does not find is hidden, as the file has no such plane
/// (the copies of a reported package's gear sketches put dozens of them in
/// the view); the sketch keeps its own light bulb.
#[test]
fn a_plane_made_to_carry_a_sketch_is_hidden() {
    let mut s = rectangle_sketch(0);
    // No plane the import knows, 5 mm above XY: no face of the mock's
    // components lies there.
    s["detail"]
        .as_object_mut()
        .unwrap()
        .remove("referencePlane");
    s["detail"]["dimensions"] = json!([]);
    s["detail"]["model_frame"]["sketch_to_model"] = json!([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.5],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    s["props"] = json!({"isLightBulbOn": true});
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &timeline_dump(vec![s]));
    let shown = |name: &str| {
        let feature = doc
            .features()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("{name}: {}", report.text()));
        doc.feature_shown(feature.uid)
    };
    assert_eq!(shown("Sketch1 plane"), Some(false), "{}", report.text());
    assert_eq!(shown("Sketch1"), Some(true));
    assert_eq!(report.light_bulbs.carrier_planes, 1);
    assert_eq!(report.light_bulbs.hidden_by_file, 0);
    assert_eq!(report.light_bulbs.hidden_by_default, 0);
    assert!(
        report
            .text()
            .contains("planes made to carry sketches: 1, hidden"),
        "{}",
        report.text()
    );
}

/// The circle whose centre is the point at `center` and whose radius is
/// `radius` (sketch mm).
fn circle_id(s: &Value, center: [f64; 2], radius: f64) -> String {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["type"] == "circle"
                && e["center"]
                    .as_str()
                    .is_some_and(|c| (at(s, c)[0] - center[0]).abs() < 1e-6)
                && (e["geometry"]["radius"].as_f64().unwrap() - radius).abs() < 1e-6
        })
        .unwrap_or_else(|| panic!("a circle of {radius} at {center:?}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_polygon_stays_regular() {
    // A hexagon of radius 10 mm about the fixed origin, dimensioned centre
    // to corner.
    let corner = |i: usize| {
        let a = std::f64::consts::FRAC_PI_3 * i as f64;
        gpoint(&format!("p{i}"), a.cos(), a.sin())
    };
    let mut points: Vec<Value> = (0..6).map(corner).collect();
    points.push(gfixed("p6", 0.0, 0.0));
    let curves = (0..6)
        .map(|i| {
            gline(
                &format!("c{i}"),
                &format!("p{i}"),
                &format!("p{}", (i + 1) % 6),
            )
        })
        .collect();
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "10 mm", "value": 1.0, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "PolygonConstraint",
                "refs": {"entities": ["p0", "p1", "p2", "p3", "p4", "p5", "p6"]}}]),
        json!([{"id": "d0", "type": "SketchLinearDimension",
                "parameter": param("d1", "10 mm", 1.0, "mm"),
                "refs": {"entities": ["p6", "p0"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let corners: Vec<String> = (0..6)
        .map(|i| {
            let a = std::f64::consts::FRAC_PI_3 * i as f64;
            point_at(&s, [10.0 * a.cos(), 10.0 * a.sin()])
        })
        .collect();
    let center = point_at(&s, [0.0, 0.0]);
    // A construction circle through the corners and equal sides.
    let circles = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "circle" && e["construction"] == true)
        .count();
    assert_eq!(circles, 1);
    let kinds = |t: &str| {
        s["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["type"] == t)
            .count()
    };
    assert_eq!((kinds("coincident"), kinds("equal")), (6, 5));
    doc.set_parameter_expression("d1", "15 mm", None).unwrap();
    let s = sketch_query(&doc);
    let c = at(&s, &center);
    for i in 0..6 {
        let (a, b) = (at(&s, &corners[i]), at(&s, &corners[(i + 1) % 6]));
        assert!(((a[0] - c[0]).hypot(a[1] - c[1]) - 15.0).abs() < 1e-6);
        assert!(((a[0] - b[0]).hypot(a[1] - b[1]) - 15.0).abs() < 1e-6);
    }
}

#[test]
fn circular_pattern_copies_follow_their_original() {
    // A circle 20 mm from the fixed centre, and its copies at 120 and 240
    // degrees.
    let s3 = 3f64.sqrt();
    let points = vec![
        gfixed("p0", 0.0, 0.0),
        gpoint("p1", 2.0, 0.0),
        gpoint("p2", -1.0, s3),
        gpoint("p3", -1.0, -s3),
    ];
    let curves = vec![
        gcircle("c0", "p1", 0.3),
        gcircle("c1", "p2", 0.3),
        gcircle("c2", "p3", 0.3),
    ];
    let tau = std::f64::consts::TAU;
    let dump = group_sketch_dump(
        vec![
            json!({"name": "d1", "expression": "20 mm", "value": 2.0, "unit": "mm"}),
            json!({"name": "d6", "expression": "3", "value": 3.0, "unit": ""}),
            json!({"name": "d7", "expression": "360 deg", "value": tau, "unit": "deg"}),
        ],
        points,
        curves,
        json!([{"id": "k0", "type": "CircularPatternConstraint",
                "refs": {"entities": ["c0", "c1", "c2", "p0"]},
                "props": {"centerPoint": "p0", "createdEntities": ["c1", "c2"],
                          "quantity": param("d6", "3", 3.0, ""),
                          "totalAngle": param("d7", "360 deg", tau, "deg")}}]),
        json!([{"id": "d0", "type": "SketchLinearDimension",
                "parameter": param("d1", "20 mm", 2.0, "mm"),
                "refs": {"entities": ["p0", "p1"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let pattern = &s["patterns"][0];
    assert_eq!(
        (pattern["type"].clone(), pattern["count"].clone()),
        (json!("circular"), json!(3))
    );
    assert_eq!(pattern["copies"].as_array().unwrap().len(), 2);
    let copy = point_at(&s, [-10.0, 10.0 * s3]);
    doc.set_parameter_expression("d1", "30 mm", None).unwrap();
    let s = sketch_query(&doc);
    let p = at(&s, &copy);
    assert!(
        (p[0] + 15.0).abs() < 1e-6 && (p[1] - 15.0 * s3).abs() < 1e-6,
        "{p:?}"
    );
}

#[test]
fn circular_pattern_with_suppressed_instances_skips_them() {
    // mitcad#3768: six instances over a full turn of a circle 20 mm above
    // the fixed centre (90 degrees), instances 2 to 4 suppressed: the copies
    // of instances 1 and 5 alone, at 150 and 30 degrees. MitCad's pattern
    // skips the suppressed instances, and the copies follow the original.
    let s3 = 3f64.sqrt();
    let tau = std::f64::consts::TAU;
    let points = vec![
        gfixed("p0", 0.0, 0.0),
        gpoint("p1", 0.0, 2.0),
        gpoint("p2", -s3, 1.0),
        gpoint("p3", s3, 1.0),
    ];
    let curves = vec![
        gcircle("c0", "p1", 0.3),
        gcircle("c1", "p2", 0.3),
        gcircle("c2", "p3", 0.3),
    ];
    let dump = group_sketch_dump(
        vec![
            json!({"name": "d1", "expression": "20 mm", "value": 2.0, "unit": "mm"}),
            json!({"name": "d6", "expression": "6", "value": 6.0, "unit": ""}),
            json!({"name": "d7", "expression": "360 deg", "value": tau, "unit": "deg"}),
        ],
        points,
        curves,
        json!([{"id": "k0", "type": "CircularPatternConstraint",
                "refs": {"entities": ["c0", "c1", "c2", "p0"]},
                "props": {"centerPoint": "p0", "createdEntities": ["c1", "c2"],
                          "quantity": param("d6", "6", 6.0, ""),
                          "totalAngle": param("d7", "360 deg", tau, "deg"),
                          "suppressedInstances": [2, 3, 4]}}]),
        json!([{"id": "d0", "type": "SketchLinearDimension",
                "parameter": param("d1", "20 mm", 2.0, "mm"),
                "refs": {"entities": ["p0", "p1"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let pattern = &s["patterns"][0];
    assert_eq!(
        (pattern["type"].clone(), pattern["count"].clone()),
        (json!("circular"), json!(6)),
        "{pattern}"
    );
    assert_eq!(
        pattern["skipped"],
        json!([[2, 0], [3, 0], [4, 0]]),
        "{pattern}"
    );
    assert_eq!(pattern["copies"].as_array().unwrap().len(), 2, "{pattern}");
    let left = point_at(&s, [-10.0 * s3, 10.0]);
    let right = point_at(&s, [10.0 * s3, 10.0]);
    doc.set_parameter_expression("d1", "30 mm", None).unwrap();
    let s = sketch_query(&doc);
    for (copy, x) in [(&left, -15.0 * s3), (&right, 15.0 * s3)] {
        let p = at(&s, copy);
        assert!(
            (p[0] - x).abs() < 1e-6 && (p[1] - 15.0).abs() < 1e-6,
            "{p:?}"
        );
    }
}

#[test]
fn rectangular_pattern_with_a_negative_distance() {
    // A circle at the fixed origin and its copies 20 and 40 mm to the left
    // (direction +x, distance -20 mm).
    let curves = vec![
        gcircle("c0", "p0", 0.5),
        gcircle("c1", "p1", 0.5),
        gcircle("c2", "p2", 0.5),
    ];
    let params = vec![
        json!({"name": "d6", "expression": "3", "value": 3.0, "unit": ""}),
        json!({"name": "d7", "expression": "1", "value": 1.0, "unit": ""}),
        json!({"name": "d8", "expression": "-20 mm", "value": -2.0, "unit": "mm"}),
        json!({"name": "d9", "expression": "0 mm", "value": 0.0, "unit": "mm"}),
    ];
    let constraints = json!([{"id": "k0", "type": "RectangularPatternConstraint",
        "refs": {"entities": ["c0", "c1", "c2"]},
        "props": {"createdEntities": ["c1", "c2"],
                  "quantityOne": param("d6", "3", 3.0, ""),
                  "quantityTwo": param("d7", "1", 1.0, ""),
                  "distanceOne": param("d8", "-20 mm", -2.0, "mm"),
                  "distanceTwo": param("d9", "0 mm", 0.0, "mm"),
                  "directionOne": [1.0, 0.0, 0.0], "directionTwo": [0.0, 1.0, 0.0],
                  "flags": [0, 0, 0]}}]);
    let points = vec![
        gfixed("p0", 0.0, 0.0),
        gpoint("p1", -2.0, 0.0),
        gpoint("p2", -4.0, 0.0),
    ];
    let dump = group_sketch_dump(
        params.clone(),
        points,
        curves.clone(),
        constraints.clone(),
        json!([]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let pattern = &s["patterns"][0];
    assert_eq!(pattern["direction"], json!([-1.0, 0.0]));
    assert_eq!(pattern["count"], json!([3, 1]));
    let far = point_at(&s, [-40.0, 0.0]);
    doc.set_parameter_expression("d8", "-30 mm", None).unwrap();
    let s = sketch_query(&doc);
    let p = at(&s, &far);
    assert!((p[0] + 60.0).abs() < 1e-6 && p[1].abs() < 1e-6, "{p:?}");

    // Copies on both sides of the original: not what Mitcad's pattern
    // makes, so it is left out.
    let points = vec![
        gfixed("p0", 0.0, 0.0),
        gpoint("p1", -2.0, 0.0),
        gpoint("p2", 2.0, 0.0),
    ];
    let dump = group_sketch_dump(params, points, curves, constraints, json!([]));
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_eq!(report.items[0].outcome, Outcome::Partial);
    assert!(
        report.items[0]
            .note
            .as_deref()
            .unwrap()
            .contains("not where the pattern puts them")
    );
}

#[test]
fn a_symmetric_rectangular_pattern_keeps_the_originals_in_the_middle() {
    // A circle at the fixed origin and its copies 20 mm on both sides
    // (the stream's flags say symmetric in direction one).
    let curves = vec![
        gcircle("c0", "p0", 0.5),
        gcircle("c1", "p1", 0.5),
        gcircle("c2", "p2", 0.5),
    ];
    let params = vec![
        json!({"name": "d6", "expression": "3", "value": 3.0, "unit": ""}),
        json!({"name": "d7", "expression": "1", "value": 1.0, "unit": ""}),
        json!({"name": "d8", "expression": "20 mm", "value": 2.0, "unit": "mm"}),
        json!({"name": "d9", "expression": "0 mm", "value": 0.0, "unit": "mm"}),
    ];
    let constraints = json!([{"id": "k0", "type": "RectangularPatternConstraint",
        "refs": {"entities": ["c0", "c1", "c2"]},
        "props": {"createdEntities": ["c1", "c2"],
                  "quantityOne": param("d6", "3", 3.0, ""),
                  "quantityTwo": param("d7", "1", 1.0, ""),
                  "distanceOne": param("d8", "20 mm", 2.0, "mm"),
                  "distanceTwo": param("d9", "0 mm", 0.0, "mm"),
                  "directionOne": [1.0, 0.0, 0.0], "directionTwo": [0.0, 1.0, 0.0],
                  "flags": [0, 1, 0]}}]);
    let points = vec![
        gfixed("p0", 0.0, 0.0),
        gpoint("p1", -2.0, 0.0),
        gpoint("p2", 2.0, 0.0),
    ];
    let dump = group_sketch_dump(params, points, curves, constraints, json!([]));
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let pattern = &s["patterns"][0];
    assert_eq!(pattern["count"], json!([3, 1]), "{s}");
    assert_eq!(pattern["symmetric"], json!([true, false]), "{s}");
    let right = point_at(&s, [20.0, 0.0]);
    let left = point_at(&s, [-20.0, 0.0]);
    // A new spacing moves both copies, the originals stay.
    doc.set_parameter_expression("d8", "30 mm", None).unwrap();
    let s = sketch_query(&doc);
    let (r, l) = (at(&s, &right), at(&s, &left));
    assert!((r[0] - 30.0).abs() < 1e-6 && r[1].abs() < 1e-6, "{r:?}");
    assert!((l[0] + 30.0).abs() < 1e-6 && l[1].abs() < 1e-6, "{l:?}");
    assert_eq!(at(&s, "p1"), [0.0, 0.0]);
}

/// A honeycomb's pattern (mitcad#3359): rows 60° apart, symmetric in both
/// directions, the second of an even count, and most instances suppressed
/// in the file, so that the decoder could not tell the originals from the
/// copies (no `createdEntities`). The originals come first in the
/// entities; the copies present are matched to their instances, the
/// others are MitCad's skipped instances, and the second direction is
/// MitCad's `direction2`.
#[test]
fn a_rectangular_pattern_with_suppressed_instances_at_sixty_degrees() {
    let s3 = 3f64.sqrt();
    let curves = vec![
        gcircle("c0", "p0", 0.5),
        gcircle("c1", "p1", 0.5),
        gcircle("c2", "p2", 0.5),
        gcircle("c3", "p3", 0.5),
    ];
    let params = vec![
        json!({"name": "d6", "expression": "3", "value": 3.0, "unit": ""}),
        json!({"name": "d7", "expression": "2", "value": 2.0, "unit": ""}),
        json!({"name": "d8", "expression": "20 mm", "value": 2.0, "unit": "mm"}),
        json!({"name": "d9", "expression": "20 mm", "value": 2.0, "unit": "mm"}),
    ];
    // The instances (one, two) present besides the originals: (1, 0),
    // (-1, 1) and (0, 1), 20 mm apart along x and along 60°.
    let constraints = json!([{"id": "k0", "type": "RectangularPatternConstraint",
        "refs": {"entities": ["c0", "c1", "c2", "c3"]},
        "props": {"quantityOne": param("d6", "3", 3.0, ""),
                  "quantityTwo": param("d7", "2", 2.0, ""),
                  "distanceOne": param("d8", "20 mm", 2.0, "mm"),
                  "distanceTwo": param("d9", "20 mm", 2.0, "mm"),
                  "directionOne": [1.0, 0.0, 0.0], "directionTwo": [0.5, s3 / 2.0, 0.0],
                  "flags": [0, 1, 1]}}]);
    let points = vec![
        gfixed("p0", 0.0, 0.0),
        gpoint("p1", 2.0, 0.0),
        gpoint("p2", -1.0, s3),
        gpoint("p3", 1.0, s3),
    ];
    let dump = group_sketch_dump(params, points, curves, constraints, json!([]));
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let pattern = &s["patterns"][0];
    assert_eq!(pattern["type"], json!("rectangular"), "{s}");
    // The originals: the first of the entities, the circle at the origin.
    assert_eq!(pattern["entities"].as_array().map(Vec::len), Some(1), "{s}");
    // The second direction's two instances: MitCad's three, symmetric,
    // with the one the file does not have left out.
    assert_eq!(pattern["count"], json!([3, 3]), "{s}");
    assert_eq!(pattern["symmetric"], json!([true, true]), "{s}");
    let d2 = pattern["direction2"]
        .as_array()
        .expect("a second direction");
    assert!((d2[0].as_f64().unwrap() - 0.5).abs() < 1e-12, "{s}");
    assert!((d2[1].as_f64().unwrap() - s3 / 2.0).abs() < 1e-12, "{s}");
    assert_eq!(pattern["copies"].as_array().unwrap().len(), 3, "{s}");
    assert_eq!(
        pattern["skipped"],
        json!([[0, 0], [0, 1], [1, 0], [2, 0], [2, 2]]),
        "{s}"
    );
    // A new second spacing moves the copies along 60°.
    let up = point_at(&s, [10.0, 10.0 * s3]);
    let right = point_at(&s, [20.0, 0.0]);
    doc.set_parameter_expression("d9", "30 mm", None).unwrap();
    let s = sketch_query(&doc);
    let (u, r) = (at(&s, &up), at(&s, &right));
    assert!(
        (u[0] - 15.0).abs() < 1e-6 && (u[1] - 15.0 * s3).abs() < 1e-6,
        "{u:?}"
    );
    assert!((r[0] - 20.0).abs() < 1e-6 && r[1].abs() < 1e-6, "{r:?}");
}

#[test]
fn offsets_keep_their_distance() {
    // A fixed 40 x 20 mm rectangle and its offset 5 mm inside (distance
    // parameter -5 mm); a circle of radius 10 mm and its offset 5 mm out,
    // and a third circle 5 mm outside that (a concentric circle dimension).
    let points = vec![
        gfixed("p0", 0.0, 0.0),
        gfixed("p1", 4.0, 0.0),
        gfixed("p2", 4.0, 2.0),
        gfixed("p3", 0.0, 2.0),
        gpoint("p4", 0.5, 0.5),
        gpoint("p5", 3.5, 0.5),
        gpoint("p6", 3.5, 1.5),
        gpoint("p7", 0.5, 1.5),
        gfixed("p8", 10.0, 0.0),
        gpoint("p9", 10.0, 0.0),
    ];
    let curves = vec![
        gline("c0", "p0", "p1"),
        gline("c1", "p1", "p2"),
        gline("c2", "p2", "p3"),
        gline("c3", "p3", "p0"),
        gline("c4", "p4", "p5"),
        gline("c5", "p5", "p6"),
        gline("c6", "p6", "p7"),
        gline("c7", "p7", "p4"),
        gcircle("c8", "p8", 1.0),
        gcircle("c9", "p9", 1.5),
        gcircle("c10", "p8", 2.0),
    ];
    let dump = group_sketch_dump(
        vec![
            json!({"name": "d1", "expression": "-5 mm", "value": -0.5, "unit": "mm"}),
            json!({"name": "d2", "expression": "5 mm", "value": 0.5, "unit": "mm"}),
            json!({"name": "d3", "expression": "5 mm", "value": 0.5, "unit": "mm"}),
            json!({"name": "d4", "expression": "20 mm", "value": 2.0, "unit": "mm"}),
        ],
        points,
        curves,
        json!([
            {"id": "k0", "type": "OffsetConstraint",
             "refs": {"entities": ["c0", "c4", "c1", "c5", "c2", "c6", "c3", "c7"]},
             "props": {"distance": -0.5, "dimension": "d0",
                       "parentCurves": ["c0", "c1", "c2", "c3"],
                       "childCurves": ["c4", "c5", "c6", "c7"]}},
            {"id": "k1", "type": "OffsetConstraint", "refs": {"entities": ["c8", "c9"]},
             "props": {"distance": 0.5, "dimension": "d1",
                       "parentCurves": ["c8"], "childCurves": ["c9"]}}
        ]),
        json!([
            {"id": "d0", "type": "SketchOffsetCurvesDimension",
             "parameter": param("d1", "-5 mm", -0.5, "mm"), "refs": {"entities": ["c0"]}},
            {"id": "d1", "type": "SketchOffsetCurvesDimension",
             "parameter": param("d2", "5 mm", 0.5, "mm"), "refs": {"entities": ["c8"]}},
            {"id": "d2", "type": "SketchConcentricCircleDimension",
             "parameter": param("d3", "5 mm", 0.5, "mm"), "refs": {"entities": ["c9", "c10"]},
             "textPosition": [10.0, 2.2, 0.0]},
            {"id": "d3", "type": "SketchDiameterDimension",
             "parameter": param("d4", "20 mm", 2.0, "mm"), "refs": {"entities": ["c8"]}}
        ]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 2);
    // Inside the rectangle, which runs counter-clockwise: its left; the
    // distance is the magnitude of d1.
    assert_eq!(offsets[0]["left"], true);
    assert_eq!(offsets[0]["distance"], "d1_offset");
    assert_eq!(offsets[1].get("left"), None);
    assert_eq!(offsets[1]["distance"], "d2");
    let p = doc.parameters();
    let magnitude = p.get(p.find("d1_offset").unwrap()).unwrap();
    assert_eq!((magnitude.expression(), magnitude.value()), ("-(d1)", 5.0));
    let corner = point_at(&s, [5.0, 5.0]);
    let (c9, c10) = (
        circle_id(&s, [100.0, 0.0], 15.0),
        circle_id(&s, [100.0, 0.0], 20.0),
    );
    doc.set_parameter_expression("d1", "-8 mm", None).unwrap();
    doc.set_parameter_expression("d2", "7 mm", None).unwrap();
    let s = sketch_query(&doc);
    let p = at(&s, &corner);
    assert!(
        (p[0] - 8.0).abs() < 1e-6 && (p[1] - 8.0).abs() < 1e-6,
        "{p:?}"
    );
    assert!((radius(&s, &c9) - 17.0).abs() < 1e-6);
    assert!((radius(&s, &c10) - 22.0).abs() < 1e-6);
}

/// An offset whose curves the file lists out of the order of their chain,
/// one of them running against it (mitcad#2899: an enclosure's stepped
/// outline and its offset 1 mm outside): the offset's sources go to the
/// model in chain order, so each result stays on the file's side. In the
/// file's order one source ran the wrong way, its result was solved 2 mm
/// away on the other side, and the sketch came in with everything
/// inactive.
#[test]
fn an_offset_listed_out_of_chain_order_keeps_its_side() {
    // The source outline (fixed), a stepped one, mm: A (22, 10.35),
    // B (22, 0), C (20.7, 19.85), D (20.7, 10.35), E (9.5, 10.35),
    // F (9.5, 19.85), G (8.2, 10.35), H (8.2, 0); its offset 1 mm outside.
    let points = vec![
        gfixed("p0", 2.2, 1.035),
        gfixed("p1", 2.2, 0.0),
        gfixed("p2", 2.07, 1.985),
        gfixed("p3", 2.07, 1.035),
        gfixed("p4", 0.95, 1.035),
        gfixed("p5", 0.95, 1.985),
        gfixed("p6", 0.82, 1.035),
        gfixed("p7", 0.82, 0.0),
        gpoint("p10", 2.3, 1.135),
        gpoint("p11", 2.3, -0.1),
        gpoint("p12", 2.17, 2.085),
        gpoint("p13", 2.17, 1.135),
        gpoint("p14", 0.85, 1.135),
        gpoint("p15", 0.85, 2.085),
        gpoint("p16", 0.72, 1.135),
        gpoint("p17", 0.72, -0.1),
    ];
    let curves = vec![
        gline("c0", "p0", "p1"),
        gline("c1", "p2", "p3"),
        gline("c2", "p0", "p3"),
        gline("c3", "p4", "p5"),
        gline("c4", "p6", "p4"),
        gline("c5", "p7", "p6"),
        gline("c6", "p1", "p7"),
        gline("c7", "p5", "p2"),
        gline("c10", "p10", "p11"),
        gline("c11", "p12", "p13"),
        gline("c12", "p10", "p13"),
        gline("c13", "p14", "p15"),
        gline("c14", "p16", "p14"),
        gline("c15", "p17", "p16"),
        gline("c16", "p11", "p17"),
        gline("c17", "p15", "p12"),
    ];
    let sources = ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7"];
    let results = ["c10", "c11", "c12", "c13", "c14", "c15", "c16", "c17"];
    let entities: Vec<&str> = sources.iter().chain(&results).copied().collect();
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "1 mm", "value": 0.1, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "OffsetConstraint", "refs": {"entities": entities},
                "props": {"distance": 0.1, "dimension": "d0",
                          "parentCurves": sources, "childCurves": results}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "1 mm", 0.1, "mm"), "refs": {"entities": ["c0"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    // The step's outer corner, where the file has it; at 2 mm it moves
    // out with the offset, the side kept.
    let corner = point_at(&s, [21.7, 11.35]);
    doc.set_parameter_expression("d1", "2 mm", None).unwrap();
    let s = sketch_query(&doc);
    let p = at(&s, &corner);
    assert!(
        (p[0] - 22.7).abs() < 1e-6 && (p[1] - 12.35).abs() < 1e-6,
        "{p:?}"
    );
}

/// An offset whose sources include curves that vanish at its distance
/// (mitcad#4004: a rounded outline offset inward by more than its corner
/// radius; the file lists every source, but only the lines have a curve of
/// their own, meeting at sharp corners). The offset keeps the whole chain,
/// the corner arcs as dropped: given the lines alone, MitCad's offset took
/// lines that do not meet for neighbours and seeded the results' corners
/// and sides wrongly, and the sketch came in with its constraints inactive.
#[test]
fn an_offset_keeps_the_sources_that_vanish_at_its_distance() {
    // A fixed 20 mm square with 1 mm corner arcs (cm in the IR), counter-
    // clockwise; its offset 2 mm inside: a 16 mm square.
    let points = vec![
        gfixed("p0", 0.1, 0.0),
        gfixed("p1", 1.9, 0.0),
        gfixed("p2", 1.9, 0.1),
        gfixed("p3", 2.0, 0.1),
        gfixed("p4", 2.0, 1.9),
        gfixed("p5", 1.9, 1.9),
        gfixed("p6", 1.9, 2.0),
        gfixed("p7", 0.1, 2.0),
        gfixed("p8", 0.1, 1.9),
        gfixed("p9", 0.0, 1.9),
        gfixed("p10", 0.0, 0.1),
        gfixed("p11", 0.1, 0.1),
        gpoint("p20", 0.2, 0.2),
        gpoint("p21", 1.8, 0.2),
        gpoint("p22", 1.8, 1.8),
        gpoint("p23", 0.2, 1.8),
    ];
    let arc = |id: &str, center: &str, start: &str, end: &str| {
        json!({"id": id, "type": "SketchArc", "centerSketchPoint": center,
               "startSketchPoint": start, "endSketchPoint": end})
    };
    let curves = vec![
        gline("c0", "p0", "p1"),
        arc("c1", "p2", "p1", "p3"),
        gline("c2", "p3", "p4"),
        arc("c3", "p5", "p4", "p6"),
        gline("c4", "p6", "p7"),
        arc("c5", "p8", "p7", "p9"),
        gline("c6", "p9", "p10"),
        arc("c7", "p11", "p10", "p0"),
        gline("c10", "p20", "p21"),
        gline("c11", "p21", "p22"),
        gline("c12", "p22", "p23"),
        gline("c13", "p23", "p20"),
    ];
    let sources = ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7"];
    let results = ["c10", "c11", "c12", "c13"];
    let entities: Vec<&str> = sources.iter().chain(&results).copied().collect();
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "-2 mm", "value": -0.2, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "OffsetConstraint", "refs": {"entities": entities},
                "props": {"distance": -0.2, "dimension": "d0",
                          "parentCurves": sources, "childCurves": results}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "-2 mm", -0.2, "mm"), "refs": {"entities": ["c0"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let note = report.items[0].note.as_deref().unwrap_or("");
    assert!(
        !note.contains("inactive") && !note.contains("left out"),
        "{}",
        report.text()
    );
    let s = sketch_query(&doc);
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 1, "{s}");
    let count = |k: &str| offsets[0][k].as_array().map_or(0, Vec::len);
    assert_eq!(
        (count("curves"), count("results"), count("dropped")),
        (8, 4, 4),
        "{s}"
    );
    // Inside the counter-clockwise outline: its left.
    assert_eq!(offsets[0]["left"], true, "{s}");
    // The distance drives the offset: the inner square's corner moves in.
    let corner = point_at(&s, [2.0, 2.0]);
    doc.set_parameter_expression("d1", "-3 mm", None).unwrap();
    let s = sketch_query(&doc);
    let p = at(&s, &corner);
    assert!(
        (p[0] - 3.0).abs() < 1e-6 && (p[1] - 3.0).abs() < 1e-6,
        "{p:?}"
    );
}

/// An offset of lines and arcs with one round corner arc whose other outer
/// corner runs on (mitcad#4016: where a line's offset passes a small arc's
/// offset circle the file closes the gap with an arc about the corner, and
/// where the small arc's offset and the next line's cross it runs them on
/// to there). The record of round corners only left the sketch partial
/// ("the corner at join 1 changed"); the offset now comes in as MitCad's
/// derived offset with sharp corners, which keeps the round corner where
/// the offsets do not cross.
#[test]
fn an_offset_with_a_round_corner_and_one_that_runs_on_is_derived_sharp() {
    // (cm in the IR) A line along +x from (0, 0) to (10, 0) mm, an arc
    // about (11, -1) of radius √2 on to (10, -2) (counter-clockwise), and a
    // line down to (10, -8); offset 1 mm to the left.
    let h = 0.1 * std::f64::consts::FRAC_1_SQRT_2;
    let points = vec![
        gfixed("p0", 0.0, 0.0),
        gfixed("p1", 1.0, 0.0),
        gfixed("p2", 1.1, -0.1),
        gfixed("p3", 1.0, -0.2),
        gfixed("p4", 1.0, -0.8),
        gpoint("p10", 0.0, 0.1),
        gpoint("p11", 1.0, 0.1),
        gpoint("p12", 1.0, 0.0),
        gpoint("p13", 1.0 + h, -h),
        gpoint("p14", 1.1, -0.1),
        gpoint("p15", 1.1, -0.1 * std::f64::consts::SQRT_2),
        gpoint("p16", 1.1, -0.8),
    ];
    let arc = |id: &str, center: &str, start: &str, end: &str| {
        json!({"id": id, "type": "SketchArc", "centerSketchPoint": center,
               "startSketchPoint": start, "endSketchPoint": end})
    };
    let curves = vec![
        gline("c0", "p0", "p1"),
        arc("c1", "p2", "p1", "p3"),
        gline("c2", "p3", "p4"),
        // The line's offset, the round corner about (10, 0), the arc's
        // offset run on round its circle to (11, -√2), the last line's
        // offset from there.
        gline("c10", "p10", "p11"),
        arc("c11", "p12", "p13", "p11"),
        arc("c12", "p14", "p13", "p15"),
        gline("c13", "p15", "p16"),
    ];
    let sources = ["c0", "c1", "c2"];
    let results = ["c10", "c11", "c12", "c13"];
    let entities: Vec<&str> = sources.iter().chain(&results).copied().collect();
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "-1 mm", "value": -0.1, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "OffsetConstraint", "refs": {"entities": entities},
                "props": {"distance": -0.1, "dimension": "d0",
                          "parentCurves": sources, "childCurves": results}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "-1 mm", -0.1, "mm"), "refs": {"entities": ["c0"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let note = report.items[0].note.as_deref().unwrap_or("");
    assert!(
        !note.contains("inactive") && !note.contains("left out"),
        "{}",
        report.text()
    );
    let s = sketch_query(&doc);
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 1, "{s}");
    let o = &offsets[0];
    assert_eq!(o["derived"], true, "{s}");
    assert_eq!(o["sharp"], true, "{s}");
    let count = |k: &str| o[k].as_array().map_or(0, Vec::len);
    assert_eq!(
        (count("curves"), count("results"), count("corners")),
        (3, 3, 1),
        "{s}"
    );
    // The run-on corner is where the arc's offset meets the last line's.
    point_at(&s, [11.0, -std::f64::consts::SQRT_2]);
}

/// The flags the decoder reads from the sketch curves (mitcad#186): a
/// linked curve is a fixed reference entity, a fixed one is fixed, and
/// the three spline kinds come in with their stored NURBS data.
#[test]
fn curve_flags_and_spline_kinds_come_into_the_sketch() {
    let points = vec![
        gpoint("p0", 0.0, 0.0),
        gpoint("p1", 4.0, 0.0),
        gpoint("p2", 4.0, 2.0),
        gpoint("p3", 0.0, 5.0),
        gpoint("p4", 1.0, 5.0),
        gpoint("p5", 2.0, 5.0),
    ];
    let spline = |id: &str, kind: &str, y: f64, flags: Value| {
        let mut c = json!({
            "id": id, "type": kind,
            "geometry": {"type": "NurbsCurve3D", "nurbs": {
                "degree": 2, "isRational": false, "isPeriodic": false, "controlPointCount": 3,
                "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                "controlPoints": [[0.0, y, 0.0], [1.0, y + 1.0, 0.0], [2.0, y, 0.0]],
                "weights": []}}});
        for (k, v) in flags.as_object().unwrap() {
            c[k] = v.clone();
        }
        c
    };
    let mut linked = gline("c0", "p0", "p1");
    linked["isLinked"] = json!(true);
    linked["isReference"] = json!(true);
    let mut fixed = gline("c1", "p1", "p2");
    fixed["isFixed"] = json!(true);
    let curves = vec![
        linked,
        fixed,
        spline("c2", "SketchFixedSpline", 10.0, json!({})),
        spline(
            "c3",
            "SketchFittedSpline",
            20.0,
            json!({"fitPoints": ["p3", "p4", "p5"]}),
        ),
        spline(
            "c4",
            "SketchControlPointSpline",
            30.0,
            json!({"isFixed": true}),
        ),
    ];
    let dump = group_sketch_dump(Vec::new(), points, curves, json!([]), json!([]));
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let of = |kind: &str| -> Vec<&Value> {
        s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == kind)
            .collect()
    };
    let lines = of("line");
    assert_eq!(lines.len(), 2);
    let flag = |e: &Value, k: &str| e.get(k) == Some(&json!(true));
    // The line from (0, 0) is the linked one.
    let linked = lines
        .iter()
        .find(|l| flag(l, "reference"))
        .expect("a reference line");
    assert!(flag(linked, "fixed"));
    assert_eq!(lines.iter().filter(|l| flag(l, "fixed")).count(), 2);
    assert_eq!(lines.iter().filter(|l| flag(l, "reference")).count(), 1);
    // Three splines, the control-point one fixed as its flag says.
    let splines = of("spline");
    assert_eq!(splines.len(), 3);
    assert_eq!(splines.iter().filter(|e| flag(e, "fixed")).count(), 3);
}

#[test]
fn a_sketch_whose_points_lie_off_its_frame_is_placed_where_they_are() {
    // mitcad#169: a sketch on a face keeps its points 1.6 mm along its
    // normal from its stored frame; the sketch goes where they are.
    let mut sketch = rectangle_sketch(0);
    sketch["detail"]["referencePlane"] = json!({"kind": "face"});
    for p in sketch["detail"]["points"].as_array_mut().unwrap() {
        p["xyz"][2] = json!(0.16);
    }
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &timeline_dump(vec![sketch]));
    assert_ne!(
        report.items[0].outcome,
        Outcome::Skipped,
        "{}",
        report.text()
    );
    let uid = report.items[0]
        .features
        .iter()
        .filter_map(|f| f.parse::<mitcad_model::FeatureUid>().ok())
        .find(|uid| doc.sketch_output(*uid).is_some())
        .expect("the sketch");
    let origin = doc.sketch_output(uid).unwrap().frame.origin;
    assert!((origin[2] - 1.6).abs() < 1e-9, "{origin:?}");
}

#[test]
fn an_offset_without_curves_binds_nothing() {
    // The offset's curves are gone: its stored list is empty. The circle
    // keeps its other constraints and the sketch is whole.
    let points = vec![gfixed("p0", 0.0, 0.0)];
    let curves = vec![gcircle("c0", "p0", 2.0)];
    let constraints = json!([
        {"id": "k0", "type": "OffsetConstraint", "refs": {"entities": ["c0"]},
         "props": {"parentCurves": ["c0"], "childCurves": [], "distance": 0.5}},
    ]);
    let dump = group_sketch_dump(Vec::new(), points, curves, constraints, json!([]));
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    assert!(report.items[0].note.is_none(), "{}", report.text());
    let s = sketch_query(&doc);
    assert!(s["offsets"].as_array().unwrap().is_empty(), "{s}");
}

/// An offset with a round corner: the chain of two lines turns left, its
/// offset to the right goes round the corner by an arc of the distance
/// about it. The offset is Mitcad's derived one, computed from the chain,
/// and follows its distance.
#[test]
fn an_offset_with_a_round_corner_is_a_derived_offset() {
    let points = vec![
        gpoint("p0", 0.0, 0.0),
        gpoint("p1", 1.0, 0.0),
        gpoint("p2", 1.0, 1.0),
        gpoint("p3", 0.0, -0.1),
        gpoint("p4", 1.0, -0.1),
        gpoint("p5", 1.0, 0.0),
        gpoint("p6", 1.1, 0.0),
        gpoint("p7", 1.1, 1.0),
    ];
    let curves = vec![
        gline("c0", "p0", "p1"),
        gline("c1", "p1", "p2"),
        gline("c2", "p3", "p4"),
        json!({"id": "c3", "type": "SketchArc", "centerSketchPoint": "p5",
               "startSketchPoint": "p4", "endSketchPoint": "p6"}),
        gline("c4", "p6", "p7"),
    ];
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "1 mm", "value": 0.1, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "OffsetConstraint",
                "refs": {"entities": ["c0", "c2", "c1", "c4", "c3"]},
                "props": {"distance": 0.1, "dimension": "d0",
                          "parentCurves": ["c0", "c1"],
                          "childCurves": ["c2", "c3", "c4"]}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "1 mm", 0.1, "mm"), "refs": {"entities": ["c0"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 1, "{s}");
    assert_eq!(offsets[0]["derived"], true);
    assert_eq!(offsets[0]["corners"].as_array().map(Vec::len), Some(1));
    assert_eq!(offsets[0]["distance"], "d1");
    // The distance drives the offset: the corner arc grows with it.
    let arc = offsets[0]["corners"][0]["arc"].as_str().unwrap().to_owned();
    doc.set_parameter_expression("d1", "2 mm", None).unwrap();
    let s = sketch_query(&doc);
    assert!((radius(&s, &arc) - 2.0).abs() < 1e-6, "{s}");
}

#[test]
fn text_parameters_are_imported_and_sketch_texts_follow_them() {
    // mitcad#664, a synthetic design: a user text parameter, one kept as
    // older files keep a text (without quotes), and the text parameters the
    // sketch made for its two texts (roles `Text1-Text`, `Text2-Text`), the
    // second's expression naming the user one.
    let sketch = json!({
        "index": 0, "name": "Sketch1", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [], "curves": [],
            "texts": [
                {"id": "t0", "text": "Other", "height": 0.5, "position": [0.0, 2.0, 0.0]},
                {"id": "t1", "text": "6qt lid", "height": 0.5, "position": [0.0, 0.0, 0.0]}
            ]
        }
    });
    let sketch_ref = json!({"kind": "feature", "objectType": "Sketch", "name": "Sketch1",
                            "timeline_index": 0});
    let source = dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "texts.f3d"},
        "parameters": {
            "user": [
                {"name": "Label", "expression": "'6qt'", "unit": "Text", "comment": "Lid label"},
                {"name": "Note", "expression": "plain words", "unit": "Text"}
            ],
            "model": [
                {"name": "d1", "expression": "'Other'", "unit": "Text", "role": "Text1-Text",
                 "createdBy": sketch_ref},
                {"name": "d2", "expression": "Label & ' lid'", "unit": "Text",
                 "role": "Text2-Text", "createdBy": sketch_ref}
            ]
        },
        "timeline": {"items": [sketch]}
    }));
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &source);
    let params = doc.parameters();
    let text = |name: &str| {
        params
            .text(params.find(name).unwrap_or_else(|| panic!("no {name}")))
            .map(str::to_owned)
    };
    assert_eq!(text("Label").as_deref(), Some("6qt"));
    assert_eq!(text("d1").as_deref(), Some("Other"));
    assert_eq!(text("d2").as_deref(), Some("6qt lid"));
    // A text without quotes is taken as it is.
    assert_eq!(text("Note").as_deref(), Some("plain words"));
    assert_eq!(
        report.parameters.literal,
        ["Note"],
        "{:?}",
        report.parameters
    );
    assert!(
        report.parameters.skipped.is_empty() && report.parameters.mismatched.is_empty(),
        "{:?}",
        report.parameters
    );
    let label = params.get(params.find("Label").unwrap()).unwrap();
    assert_eq!(label.unit().to_string(), "Text");
    assert_eq!(label.comment(), "Lid label");
    // The texts follow their parameters, which the sketch owns.
    assert_eq!(
        params.owner(params.find("d2").unwrap()),
        Some(FeatureUid(1))
    );
    let s = sketch_query(&doc);
    let texts = s["texts"].as_array().unwrap();
    assert_eq!(texts.len(), 2, "{s}");
    let lid = texts.iter().find(|t| t["text"] == "6qt lid").unwrap();
    assert_eq!(lid["value"]["parameter"], "d2", "{s}");
    assert_eq!(lid["value"]["own"], true, "{s}");
    let other = texts.iter().find(|t| t["text"] == "Other").unwrap();
    assert_eq!(other["value"]["parameter"], "d1", "{s}");
    // A change of the user parameter changes the text.
    doc.command(r#"{"cmd": "set_parameter", "name": "Label", "expression": "'8qt'"}"#)
        .unwrap();
    let s = sketch_query(&doc);
    assert!(
        s["texts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["text"] == "8qt lid"),
        "{s}"
    );
}

/// Constraints on an ellipse's direction hold its major axis
/// (mitcad#2831): a horizontal ellipse keeps its centre and the end of its
/// major axis level, and a line parallel to it runs along a construction
/// line from the centre to that end; its radius dimensions drive it.
#[test]
fn an_ellipse_held_horizontal_and_a_line_parallel_to_it() {
    let points = vec![
        gfixed("p0", 2.0, 1.0),
        gpoint("p1", -1.0, 3.0),
        gpoint("p2", 5.0, 3.0),
    ];
    let curves = vec![
        json!({"id": "c0", "type": "SketchEllipse", "centerSketchPoint": "p0",
               "geometry": {"type": "Ellipse3D", "center": [2.0, 1.0, 0.0],
                            "normal": [0.0, 0.0, 1.0], "majorAxis": [1.0, 0.0, 0.0],
                            "majorRadius": 3.0, "minorRadius": 2.0}}),
        gline("c1", "p1", "p2"),
    ];
    let dump = group_sketch_dump(
        vec![
            json!({"name": "d1", "expression": "30 mm", "value": 3.0, "unit": "mm"}),
            json!({"name": "d2", "expression": "20 mm", "value": 2.0, "unit": "mm"}),
        ],
        points,
        curves,
        json!([
            {"id": "k0", "type": "HorizontalConstraint", "refs": {"line": "c0"}},
            {"id": "k1", "type": "ParallelConstraint",
             "refs": {"lineOne": "c1", "lineTwo": "c0"}}
        ]),
        json!([
            {"id": "d0", "type": "SketchEllipseMajorRadiusDimension", "isDriving": true,
             "parameter": param("d1", "30 mm", 3.0, "mm"), "refs": {"ellipse": "c0"}},
            {"id": "d1", "type": "SketchEllipseMinorRadiusDimension", "isDriving": true,
             "parameter": param("d2", "20 mm", 2.0, "mm"), "refs": {"ellipse": "c0"}}
        ]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let ellipse = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "ellipse")
        .unwrap_or_else(|| panic!("{s}"))
        .clone();
    let (center, major) = (
        ellipse["center"].as_str().unwrap().to_owned(),
        ellipse["major"].as_str().unwrap().to_owned(),
    );
    let constraints = s["constraints"].as_array().unwrap();
    assert!(
        constraints.iter().any(|c| c["type"] == "horizontal_points"
            && c["a"] == center.as_str()
            && c["b"] == major.as_str()),
        "{s}"
    );
    // The parallel names the line and a construction line along the axis.
    let parallel = constraints
        .iter()
        .find(|c| c["type"] == "parallel")
        .unwrap_or_else(|| panic!("{s}"));
    let axis = ["a", "b"]
        .iter()
        .map(|k| entity(&s, parallel[*k].as_str().unwrap()))
        .find(|e| e["construction"] == true)
        .unwrap_or_else(|| panic!("{s}"));
    assert_eq!(
        (axis["start"].as_str(), axis["end"].as_str()),
        (Some(center.as_str()), Some(major.as_str())),
        "{s}"
    );
    doc.set_parameter_expression("d1", "40 mm", None).unwrap();
    let s = sketch_query(&doc);
    let (c, m) = (at(&s, &center), at(&s, &major));
    assert!(
        (m[0] - c[0] - 40.0).abs() < 1e-6 && (m[1] - c[1]).abs() < 1e-6,
        "{c:?} {m:?}"
    );
}

/// mitcad#3768: a linked line of a second sketch, before any body, lies on
/// a line of the first sketch (the same plane): it comes in as the
/// projection of that line and follows the first sketch's dimension, and
/// the second sketch's own line drawn from its end goes with it.
#[test]
fn a_linked_curve_on_an_earlier_sketchs_curve_follows_it() {
    let plane = json!({"kind": "construction_plane", "name": "XY", "origin": "XY"});
    let identity = json!({"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                              [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]});
    let mut linked = gline("c0", "p0", "p1");
    linked["isLinked"] = json!(true);
    linked["isReference"] = json!(true);
    linked["isFixed"] = json!(true);
    let dump = dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "f3d_stream", "file": "linked.f3d"},
        "parameters": {"model": [
            {"name": "d1", "expression": "40 mm", "value": 4.0, "unit": "mm"},
            {"name": "d2", "expression": "20 mm", "value": 2.0, "unit": "mm"}]},
        "timeline": {"items": [
            {"index": 0, "name": "Sketch1", "objectType": "Sketch", "detail": {
                "referencePlane": plane, "model_frame": identity,
                "points": [gfixed("p0", 0.0, 0.0), gpoint("p1", 4.0, 0.0)],
                "curves": [gline("c0", "p0", "p1")],
                "constraints": [
                    {"id": "k0", "type": "HorizontalConstraint", "refs": {"entities": ["c0"]}}],
                "dimensions": [{"id": "d0", "type": "SketchLinearDimension",
                                "parameter": param("d1", "40 mm", 4.0, "mm"),
                                "refs": {"entities": ["p0", "p1"]}}]}},
            {"index": 1, "name": "Sketch2", "objectType": "Sketch", "detail": {
                "referencePlane": plane, "model_frame": identity,
                "points": [gpoint("p0", 0.0, 0.0), gpoint("p1", 4.0, 0.0),
                           gpoint("p2", 4.0, 2.0)],
                "curves": [linked, gline("c1", "p1", "p2")],
                "constraints": [
                    {"id": "k0", "type": "VerticalConstraint", "refs": {"entities": ["c1"]}}],
                "dimensions": [{"id": "d0", "type": "SketchLinearDimension",
                                "parameter": param("d2", "20 mm", 2.0, "mm"),
                                "refs": {"entities": ["p1", "p2"]}}]}}]}
    }));
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    for item in &report.items {
        assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    }
    assert!(
        report.items[1]
            .note
            .as_deref()
            .is_some_and(|n| n.contains("1 linked curves as projections")),
        "{}",
        report.text()
    );
    let second = |doc: &Document<MockKernel>| -> Value {
        serde_json::from_str(&doc.query(r#"{"query": "sketch", "uid": "F2"}"#).unwrap()).unwrap()
    };
    let s = second(&doc);
    let projections = s["projections"].as_array().expect("projections");
    assert_eq!(projections.len(), 1, "{s}");
    assert_eq!(projections[0]["source"]["sketch"], "F1", "{s}");
    let end = point_at(&s, [40.0, 20.0]);
    doc.set_parameter_expression("d1", "60 mm", None).unwrap();
    let s = second(&doc);
    let p = at(&s, &end);
    assert!(
        (p[0] - 60.0).abs() < 1e-6 && (p[1] - 20.0).abs() < 1e-6,
        "{p:?}"
    );
}

/// An offset of a chain with a spline (mitcad#3977): a line up x = 7.5 mm
/// and, from its end, a fitted spline that is a quarter circle of 10 mm
/// leaving at 45 degrees (a rational quadratic), offset 3 mm to the left
/// by a negative offset dimension. The file's offset curves: the line's
/// offset up x = 4.5 mm, and a spline that runs on straight from where that
/// line ends, along the circle's tangent, to the offset circle of 13 mm and
/// round it (the outer corner sharp). The offset is MitCad's derived one
/// with sharp corners: the curves are the file's, the spline made anew by
/// the offset, the corner shared, and the distance drives it.
#[test]
fn an_offset_of_a_chain_with_a_spline_is_a_sharp_derived_offset() {
    use std::f64::consts::{FRAC_1_SQRT_2 as H, SQRT_2};
    // The circle's centre and points on circles about it (mm).
    let c = [7.5 + 10.0 * H, 20.0 - 10.0 * H];
    let on = |r: f64, x: f64, y: f64| [c[0] + r * x, c[1] + r * y];
    let apex = |r: f64| [c[0], c[1] + r * SQRT_2];
    let corner = [4.5, 17.0 + 3.0 * SQRT_2];
    let start = on(13.0, -H, H);
    let middle = [(corner[0] + start[0]) / 2.0, (corner[1] + start[1]) / 2.0];
    let end = on(13.0, H, H);
    // The file's centimetres.
    let cm = |p: [f64; 2]| json!([p[0] / 10.0, p[1] / 10.0, 0.0]);
    let point = |id: &str, p: [f64; 2]| gpoint(id, p[0] / 10.0, p[1] / 10.0);
    let points = vec![
        point("p0", [7.5, 5.0]),
        point("p1", [7.5, 20.0]),
        point("p2", on(10.0, H, H)),
        point("p3", [4.5, 5.0]),
        point("p4", corner),
        point("p5", end),
    ];
    let curves = vec![
        gline("c0", "p0", "p1"),
        json!({"id": "c1", "type": "SketchFittedSpline", "fitPoints": ["p1", "p2"],
               "startSketchPoint": "p1", "endSketchPoint": "p2",
               "geometry": {"type": "NurbsCurve3D", "nurbs": {
                   "degree": 2, "isRational": true, "isPeriodic": false,
                   "controlPointCount": 3, "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                   "weights": [1.0, H, 1.0],
                   "controlPoints": [cm([7.5, 20.0]), cm(apex(10.0)), cm(on(10.0, H, H))]}}}),
        gline("c2", "p3", "p4"),
        json!({"id": "c3", "type": "SketchControlPointSpline",
               "startSketchPoint": "p4", "endSketchPoint": "p5",
               "geometry": {"type": "NurbsCurve3D", "nurbs": {
                   "degree": 2, "isRational": true, "isPeriodic": false,
                   "controlPointCount": 5,
                   "knots": [0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
                   "weights": [1.0, 1.0, 1.0, H, 1.0],
                   "controlPoints": [cm(corner), cm(middle), cm(start), cm(apex(13.0)),
                                     cm(end)]}}}),
    ];
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "-3 mm", "value": -0.3, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "OffsetConstraint",
                "refs": {"entities": ["c1", "c3", "c0", "c2"]},
                "props": {"distance": -0.3, "dimension": "d0",
                          "parentCurves": ["c0", "c1"],
                          "childCurves": ["c2", "c3"]}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "-3 mm", -0.3, "mm"), "refs": {"entities": ["c1"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    assert_eq!(report.items[0].note, None, "{}", report.text());
    let s = sketch_query(&doc);
    assert!(s["error"].is_null(), "{s}");
    let offsets = s["offsets"].as_array().unwrap();
    assert_eq!(offsets.len(), 1, "{s}");
    let o = &offsets[0];
    assert_eq!(o["derived"], true, "{s}");
    assert_eq!(o["sharp"], true, "{s}");
    assert_eq!(o["left"], true, "{s}");
    assert!(o["corners"].as_array().is_none_or(Vec::is_empty), "{s}");
    let results = o["results"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{s}");
    let line = entity(&s, results[0].as_str().unwrap());
    let spline = entity(&s, results[1].as_str().unwrap());
    assert_eq!(line["type"], "line", "{s}");
    assert_eq!(spline["type"], "spline", "{s}");
    // The corner, the file's point, ends the line and starts the spline;
    // the spline ends at the file's point at the end of the offset circle.
    let shared = point_at(&s, corner);
    assert_eq!(line["end"], shared, "{s}");
    assert_eq!(spline["control"][0], shared, "{s}");
    let last = spline["control"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(last, point_at(&s, end), "{s}");
    // The source spline starts at the line's end, which the file's curves
    // share.
    let source = entity(&s, o["curves"][1].as_str().unwrap());
    assert_eq!(source["control"][0], point_at(&s, [7.5, 20.0]), "{s}");
    // The distance drives the offset: at 4 mm the corner is 4 from the
    // line, on the run on from the offset circle's start.
    doc.set_parameter_expression("d1", "-4 mm", None).unwrap();
    let s = sketch_query(&doc);
    point_at(&s, [3.5, 16.0 + 4.0 * SQRT_2]);
}

/// An open chain's offset whose free ends the file has off their sources'
/// ends (mitcad#4085: a stand's zig-zag outline offset 0.5 mm, its first
/// result run on 2.5 mm past its source's end and its last cut back 3 mm).
/// The offset keeps them there as shifts along the source lines, and they
/// follow the offset when its distance changes. Before, the solve put them
/// back on their sources' ends, 3 mm off the file's, and the sketch came in
/// partial with everything inactive.
#[test]
fn an_open_offset_keeps_its_free_ends_where_the_file_has_them() {
    // The source (fixed), mm: (20, 0) -> (0, 0) -> (0, -20) -> (20, -20);
    // its offset 0.5 mm inside, from (22.5, -0.5) to (17, -19.5).
    let points = vec![
        gfixed("p0", 2.0, 0.0),
        gfixed("p1", 0.0, 0.0),
        gfixed("p2", 0.0, -2.0),
        gfixed("p3", 2.0, -2.0),
        gpoint("p4", 2.25, -0.05),
        gpoint("p5", 0.05, -0.05),
        gpoint("p6", 0.05, -1.95),
        gpoint("p7", 1.7, -1.95),
    ];
    let curves = vec![
        gline("c0", "p0", "p1"),
        gline("c1", "p1", "p2"),
        gline("c2", "p2", "p3"),
        gline("c3", "p4", "p5"),
        gline("c4", "p5", "p6"),
        gline("c5", "p6", "p7"),
    ];
    let sources = ["c0", "c1", "c2"];
    let results = ["c3", "c4", "c5"];
    let entities: Vec<&str> = sources.iter().chain(&results).copied().collect();
    let dump = group_sketch_dump(
        vec![json!({"name": "d1", "expression": "0.5 mm", "value": 0.05, "unit": "mm"})],
        points,
        curves,
        json!([{"id": "k0", "type": "OffsetConstraint", "refs": {"entities": entities},
                "props": {"distance": 0.05, "dimension": "d0",
                          "parentCurves": sources, "childCurves": results}}]),
        json!([{"id": "d0", "type": "SketchOffsetCurvesDimension",
                "parameter": param("d1", "0.5 mm", 0.05, "mm"), "refs": {"entities": ["c0"]}}]),
    );
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    assert_parametric(&report);
    let s = sketch_query(&doc);
    let (first, last) = (point_at(&s, [22.5, -0.5]), point_at(&s, [17.0, -19.5]));
    // Along the sources' directions: the first runs from (20, 0) toward
    // -x, the last toward +x.
    let shifts = s["offsets"][0]["shifts"].as_array().expect("shifts");
    let by = |p: &str| {
        shifts
            .iter()
            .find(|v| v["point"] == p)
            .and_then(|v| v["by"].as_f64())
            .unwrap_or_else(|| panic!("no shift of {p}: {s}"))
    };
    assert_eq!(shifts.len(), 2, "{s}");
    assert!((by(&first) + 2.5).abs() < 1e-9, "{s}");
    assert!((by(&last) + 3.0).abs() < 1e-9, "{s}");
    // At 1 mm the ends keep their shifts from the moved offsets of the
    // sources' ends.
    doc.set_parameter_expression("d1", "1 mm", None).unwrap();
    let s = sketch_query(&doc);
    let (f, l) = (at(&s, &first), at(&s, &last));
    assert!(
        (f[0] - 22.5).abs() < 1e-6 && (f[1] + 1.0).abs() < 1e-6,
        "{f:?}"
    );
    assert!(
        (l[0] - 17.0).abs() < 1e-6 && (l[1] + 19.0).abs() < 1e-6,
        "{l:?}"
    );
}

/// mitcad#5379 (GitHub mitcad/Mitcad#1731): a text along a path whose tie
/// to its path did not read comes from the `.f3d` decoder as a text of kind
/// 1 without a box or a position, and one along a path whose path curve
/// did not come in has nothing to place it either. Each is named among the
/// sketch's items left out, never gone without a word; the text with its
/// path comes in.
#[test]
fn a_text_whose_path_is_not_decoded_is_named_in_the_report() {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let sketch = json!({
        "index": 0, "name": "Sketch1", "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", -0.3, -14.457), p("p1", -0.3, -7.843)],
            "curves": [{"id": "c0", "type": "SketchLine", "startSketchPoint": "p0",
                        "endSketchPoint": "p1", "isConstruction": true}],
            "texts": [
                {"id": "t0", "text": "TOP 35°", "height": 0.7, "fontName": "Arial",
                 "definition": {"_type": "AlongPathTextDefinition",
                                "path": {"kind": "sketch_entity", "id": "c0"},
                                "isAbovePath": true},
                 "_f3d": {"kind": 1}},
                {"id": "t1", "text": "BOTTOM 25°", "height": 0.7, "fontName": "Arial",
                 "definition": {"_type": "MultiLineTextDefinition",
                                "horizontalAlignment": "LeftHorizontalAlignment",
                                "verticalAlignment": "TopVerticalAlignment"},
                 "_f3d": {"kind": 1}},
                {"id": "t2", "text": "SIDE", "height": 0.7, "fontName": "Arial",
                 "definition": {"_type": "AlongPathTextDefinition",
                                "path": {"kind": "sketch_entity", "id": "c9"}},
                 "_f3d": {"kind": 1}}
            ]
        }
    });
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &timeline_dump(vec![sketch]));
    let s: Value =
        serde_json::from_str(&doc.query(r#"{"query": "sketch", "uid": "F1"}"#).unwrap()).unwrap();
    let texts = s["texts"].as_array().unwrap();
    assert_eq!(texts.len(), 1, "{s}");
    assert_eq!(texts[0]["text"], "TOP 35°");
    assert!(texts[0]["path"]["curve"].as_str().unwrap().starts_with('c'));
    let item = &report.items[0];
    assert_eq!(item.outcome, Outcome::Partial, "{}", report.text());
    let note = item.note.as_deref().unwrap_or("");
    assert!(
        note.contains("2 × a text along a path whose path is not decoded"),
        "{note}"
    );
}

/// mitcad#5628: a centred text standing on an open arc from outside, its
/// characters' up away from the arc's centre (`_f3d.pathUpOutward`), as a
/// reported turned body's text on its construction arc of 50 mm: it reads
/// against Mitcad's arc (counter-clockwise), so it is Mitcad's text turned
/// half round on it (both flips), and its letters lie outside the arc,
/// between 50 and 56 mm from the centre. Before, it was laid on the arc's
/// left, inside it, reaching toward the centre. Without the flag, the
/// text stands inside (mitcad#5404's ring); a left-aligned one turned
/// round starts from the arc's end (right aligned on Mitcad's arc).
#[test]
fn a_text_facing_out_from_an_open_arc_stands_outside_it() {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let square = || {
        json!([[
            [[0.0, 0.0], [0.4, 0.0]],
            [[0.4, 0.0], [0.4, 0.6]],
            [[0.4, 0.6], [0.0, 0.6]],
            [[0.0, 0.6], [0.0, 0.0]]
        ]])
    };
    let sketch_with = |outward: bool, align: &str| {
        let mut f3d = json!({"kind": 1});
        if outward {
            f3d["pathUpOutward"] = json!(true);
        }
        json!({
            "index": 0, "name": "Sketch1", "objectType": "Sketch",
            "detail": {
                "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
                "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                    [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
                "points": [p("p0", 0.0, 0.0), p("p1", 5.0, 0.0), p("p2", -5.0, 0.0)],
                "curves": [{"id": "c0", "type": "SketchArc", "isConstruction": true,
                            "centerSketchPoint": "p0", "startSketchPoint": "p1",
                            "endSketchPoint": "p2", "radius": 5.0,
                            "geometry": {"type": "Arc3D", "center": [0.0, 0.0, 0.0],
                                         "normal": [0.0, 0.0, 1.0],
                                         "referenceVector": [1.0, 0.0, 0.0], "radius": 5.0,
                                         "startAngle": 0.0,
                                         "endAngle": std::f64::consts::PI}}],
                "texts": [
                    {"id": "t0", "text": "HI", "height": 0.6, "fontName": "Arial",
                     "glyphs": [{"advance": 0.5, "contours": square()},
                                {"advance": 0.5, "contours": square()}],
                     "definition": {"_type": "AlongPathTextDefinition",
                                    "path": {"kind": "sketch_entity", "id": "c0"},
                                    "isAbovePath": true,
                                    "horizontalAlignment": align},
                     "_f3d": f3d}
                ]
            }
        })
    };
    let sketch_of = |outward: bool, align: &str| {
        let mut doc = Document::new(MockKernel::default());
        import(&mut doc, &timeline_dump(vec![sketch_with(outward, align)]));
        let s: Value =
            serde_json::from_str(&doc.query(r#"{"query": "sketch", "uid": "F1"}"#).unwrap())
                .unwrap();
        s
    };
    // The distances of the letters' regions' centroids from the arc's
    // centre (mm).
    let letters_at = |s: &Value| -> Vec<f64> {
        s["regions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r.get("text").is_some())
            .filter_map(|r| {
                let c = r["centroid"].as_array()?;
                Some(c[0].as_f64()?.hypot(c[1].as_f64()?))
            })
            .collect()
    };
    let s = sketch_of(true, "CenterHorizontalAlignment");
    let t = &s["texts"][0];
    assert_eq!(
        (t["flip_x"].clone(), t["flip_y"].clone()),
        (json!(true), json!(true)),
        "{t}"
    );
    assert!(t["path"].get("above").is_none(), "{t}");
    assert_eq!(t["align"], "center", "{t}");
    let at = letters_at(&s);
    assert_eq!(at.len(), 2, "{s}");
    assert!(at.iter().all(|r| (*r - 53.0).abs() < 0.5), "{at:?}");
    // Without the flag: Mitcad's own text above its arc, inside it.
    let s = sketch_of(false, "CenterHorizontalAlignment");
    let t = &s["texts"][0];
    assert!(
        t.get("flip_x").is_none() && t.get("flip_y").is_none(),
        "{t}"
    );
    let at = letters_at(&s);
    assert_eq!(at.len(), 2, "{s}");
    assert!(at.iter().all(|r| (*r - 47.0).abs() < 0.5), "{at:?}");
    // Left aligned and turned round: it begins reading at the arc's end.
    let s = sketch_of(true, "LeftHorizontalAlignment");
    assert_eq!(s["texts"][0]["align"], "right", "{}", s["texts"][0]);
}
