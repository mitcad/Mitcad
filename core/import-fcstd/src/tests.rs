// SPDX-License-Identifier: MIT
//! The FreeCAD import on small hand-made documents with the model's mock
//! kernel: a shape file `"<faces> <name>"` is a mock body with that many
//! faces in a 10 mm box from the origin.

use std::path::Path;

use mitcad_freecad::FcstdFile;
use mitcad_model::testing::MockKernel;
use mitcad_model::{BoundingBox, Document, FeatureDef, FeatureUid, Kernel};
use mitcad_zip::{Method, Writer};
use serde_json::json;

use super::*;

/// `<Property>` elements.
fn prop(name: &str, kind: &str, value: &str) -> String {
    format!("<Property name=\"{name}\" type=\"{kind}\">{value}</Property>")
}

fn placement(p: [f64; 3], axis: [f64; 3], degrees: f64) -> String {
    let q = Placement::from_axis_angle(p, axis, degrees.to_radians()).rotation;
    prop(
        "Placement",
        "App::PropertyPlacement",
        &format!(
            "<PropertyPlacement Px=\"{}\" Py=\"{}\" Pz=\"{}\" Q0=\"{}\" Q1=\"{}\" Q2=\"{}\" Q3=\"{}\" A=\"0\" Ox=\"0\" Oy=\"0\" Oz=\"1\"/>",
            p[0], p[1], p[2], q[0], q[1], q[2], q[3]
        ),
    )
}

fn shape(file: &str) -> String {
    prop(
        "Shape",
        "Part::PropertyPartShape",
        &format!("<Part file=\"{file}\"/>"),
    )
}

fn label(text: &str) -> String {
    prop(
        "Label",
        "App::PropertyString",
        &format!("<String value=\"{text}\"/>"),
    )
}

fn links(name: &str, kind: &str, targets: &[&str]) -> String {
    let items: String = targets
        .iter()
        .map(|t| format!("<Link value=\"{t}\"/>"))
        .collect();
    prop(
        name,
        kind,
        &format!("<LinkList count=\"{}\">{items}</LinkList>", targets.len()),
    )
}

fn link(name: &str, target: &str) -> String {
    prop(
        name,
        "App::PropertyLink",
        &format!("<Link value=\"{target}\"/>"),
    )
}

fn xlink(file: &str, target: &str) -> String {
    prop(
        "LinkedObject",
        "App::PropertyXLink",
        &format!("<XLink file=\"{file}\" stamp=\"\" name=\"{target}\"/>"),
    )
}

fn flag(name: &str, value: bool) -> String {
    prop(
        name,
        "App::PropertyBool",
        &format!("<Bool value=\"{value}\"/>"),
    )
}

/// A Document.xml of objects: (type, name, properties).
fn document(objects: &[(&str, &str, String)]) -> String {
    let list: String = objects
        .iter()
        .map(|(t, n, _)| format!("<Object type=\"{t}\" name=\"{n}\"/>"))
        .collect();
    let data: String = objects
        .iter()
        .map(|(t, n, p)| {
            let extension = if *t == "App::Link" {
                "<Extensions Count=\"1\"><Extension type=\"App::LinkExtension\" name=\"LinkExtension\"/></Extensions>"
            } else {
                ""
            };
            format!("<Object name=\"{n}\">{extension}<Properties>{p}</Properties></Object>")
        })
        .collect();
    format!(
        "<Document SchemaVersion=\"4\" ProgramVersion=\"1.0R39319 (Git)\" FileVersion=\"1\">\
         <Properties>{}</Properties><Objects>{list}</Objects><ObjectData>{data}</ObjectData></Document>",
        label("test")
    )
}

fn fcstd(xml: &str, gui: Option<&str>, files: &[(&str, &[u8])]) -> FcstdFile {
    let mut writer = Writer::new();
    writer
        .add("Document.xml", xml.as_bytes(), Method::Deflate)
        .unwrap();
    if let Some(gui) = gui {
        writer
            .add("GuiDocument.xml", gui.as_bytes(), Method::Deflate)
            .unwrap();
    }
    for (name, data) in files {
        writer.add(name, data, Method::Stored).unwrap();
    }
    FcstdFile::from_bytes(writer.finish().unwrap()).unwrap()
}

fn import(
    file: FcstdFile,
    others: Vec<(&'static str, FcstdFile)>,
) -> (Document<MockKernel>, FcstdReport) {
    import_with(file, others, MockKernel::default(), true)
}

fn import_with(
    file: FcstdFile,
    others: Vec<(&'static str, FcstdFile)>,
    kernel: MockKernel,
    bodies_only: bool,
) -> (Document<MockKernel>, FcstdReport) {
    let mut doc = Document::new(kernel);
    let mut others: Vec<(&str, Option<FcstdFile>)> =
        others.into_iter().map(|(n, f)| (n, Some(f))).collect();
    let mut loader = |p: &Path| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        others
            .iter_mut()
            .find(|(n, _)| *n == name)
            .and_then(|(_, f)| f.take())
            .ok_or_else(|| format!("{name}: not found"))
    };
    let options = FcstdOptions {
        bodies_only,
        undo_label: Some("Import test.FCStd".to_owned()),
        ..FcstdOptions::default()
    };
    let report = import_fcstd_file(
        &mut doc,
        file,
        Path::new("/models/test.FCStd"),
        &mut loader,
        &options,
    )
    .unwrap();
    (doc, report)
}

fn item<'a>(report: &'a FcstdReport, name: &str) -> &'a ObjectReport {
    report
        .items
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no item {name}"))
}

/// The world box centres of a body's instances.
fn centres(doc: &Document<MockKernel>, name: &str) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = doc
        .instances()
        .iter()
        .filter(|i| i.name == name)
        .map(|i| {
            let BoundingBox { min, max } = doc
                .kernel()
                .bounding_box(doc.body_shape(i.body).unwrap())
                .unwrap()
                .unwrap();
            let c = std::array::from_fn(|k| (min[k] + max[k]) / 2.0);
            i.transform.apply_point(c).map(|v| (v * 1e6).round() / 1e6)
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

#[test]
fn bodies_parts_and_what_is_left_out() {
    let xml = document(&[
        (
            "Part::Box",
            "Box",
            format!("{}{}", label("Red box"), shape("Box.brp")),
        ),
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}{}",
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad"]),
                link("Tip", "Pad"),
                flag("Visibility", false)
            ),
        ),
        ("Sketcher::SketchObject", "Sketch", shape("Sketch.brp")),
        ("PartDesign::Pad", "Pad", shape("Pad.brp")),
        ("Sketcher::SketchObject", "Loose", shape("Sketch.brp")),
        (
            "App::Part",
            "Part",
            format!(
                "{}{}",
                links("Group", "App::PropertyLinkList", &["Cylinder"]),
                placement([0.0, 100.0, 0.0], [0.0, 0.0, 1.0], 90.0)
            ),
        ),
        ("Part::Cylinder", "Cylinder", shape("Cylinder.brp")),
        ("Part::Box", "A", shape("Box.brp")),
        ("Part::Box", "B", shape("Box.brp")),
        (
            "Part::Cut",
            "Cut",
            format!(
                "{}{}{}",
                shape("Cut.brp"),
                link("Base", "A"),
                link("Tool", "B")
            ),
        ),
        ("Part::Line", "Line", shape("Line.brp")),
        ("Spreadsheet::Sheet", "Sheet", String::new()),
        ("Part::Feature", "Broken", shape("Missing.brp")),
    ]);
    let gui = r#"<Document SchemaVersion="1"><ViewProviderData Count="2">
        <ViewProvider name="Box"><Properties><Property name="ShapeColor" type="App::PropertyColor"><PropertyColor value="4278190080"/></Property></Properties></ViewProvider>
        <ViewProvider name="Cut"><Properties><Property name="ShapeColor" type="App::PropertyColor"><PropertyColor value="3435973632"/></Property></Properties></ViewProvider>
        </ViewProviderData></Document>"#;
    let file = fcstd(
        &xml,
        Some(gui),
        &[
            ("Box.brp", b"6 box"),
            ("Body.brp", b"7 body"),
            ("Sketch.brp", b"0 wire"),
            ("Pad.brp", b"7 pad"),
            ("Cylinder.brp", b"3 cylinder"),
            ("Cut.brp", b"9 cut"),
            ("Line.brp", b"0 line"),
        ],
    );
    let (doc, report) = import(file, Vec::new());
    let outcome = |name: &str| item(&report, name).outcome;
    assert_eq!(outcome("Box"), ObjectOutcome::Body);
    assert_eq!(outcome("Body"), ObjectOutcome::Body);
    assert_eq!(outcome("Pad"), ObjectOutcome::Included);
    assert_eq!(outcome("Sketch"), ObjectOutcome::Included);
    assert_eq!(outcome("Loose"), ObjectOutcome::Skipped);
    assert_eq!(outcome("Part"), ObjectOutcome::Component);
    assert_eq!(outcome("Cylinder"), ObjectOutcome::Body);
    assert_eq!(outcome("A"), ObjectOutcome::Included);
    assert!(
        item(&report, "A")
            .note
            .as_deref()
            .unwrap()
            .contains("used by Cut")
    );
    assert_eq!(outcome("Cut"), ObjectOutcome::Body);
    assert_eq!(outcome("Line"), ObjectOutcome::Skipped);
    assert!(
        item(&report, "Line")
            .note
            .as_deref()
            .unwrap()
            .starts_with("no faces")
    );
    assert_eq!(outcome("Sheet"), ObjectOutcome::Skipped);
    assert!(
        item(&report, "Broken")
            .note
            .as_deref()
            .unwrap()
            .contains("could not be read")
    );
    assert_eq!(item(&report, "Cylinder").component.as_deref(), Some("Part"));

    // One base feature per component, bodies named after the labels.
    let names: Vec<String> = doc.bodies().into_iter().map(|b| b.name).collect();
    assert_eq!(names, ["Red box", "Body", "Cut", "Cylinder"]);
    let bases = doc
        .features()
        .filter(|f| matches!(f.def, mitcad_model::FeatureDef::Base(_)))
        .count();
    assert_eq!(bases, 2);
    assert_eq!(report.components, 1);
    // The part's placement moves its cylinder: (5, 5, 5) turned about Z.
    assert_eq!(centres(&doc, "Cylinder"), [[-5.0, 105.0, 5.0]]);
    // The hidden body, the colours (FreeCAD's default grey is not taken).
    let body = item(&report, "Body").bodies[0].parse().unwrap();
    assert!(!doc.body_attributes(body).visible);
    let colors: Vec<Option<[f64; 3]>> = report.bodies.iter().map(|b| b.color).collect();
    assert_eq!(colors, [Some([1.0, 0.0, 0.0]), None, None, None]);
    // One undo step.
    assert_eq!(doc.undo_depth(), 1);
    // The bodies' places and the part's.
    let placed: Vec<&str> = report.placed.iter().map(|p| p.object.as_str()).collect();
    assert_eq!(placed, ["Box", "Body", "Cylinder", "Part", "Cut"]);
}

#[test]
fn placed_bodies_and_links_get_components() {
    let xml = document(&[
        (
            "PartDesign::Body",
            "Bracket",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                placement([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 0.0),
                flag("Visibility", false)
            ),
        ),
        (
            "App::Link",
            "Plain",
            format!(
                "{}{}{}",
                xlink("", "Bracket"),
                placement([100.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0),
                flag("LinkTransform", false)
            ),
        ),
        (
            "App::Link",
            "OnTop",
            format!(
                "{}{}{}",
                xlink("", "Bracket"),
                placement([0.0, 100.0, 0.0], [0.0, 0.0, 1.0], 0.0),
                flag("LinkTransform", true)
            ),
        ),
        (
            "App::Link",
            "Relay",
            format!(
                "{}{}",
                xlink("", "Plain"),
                placement([0.0, 0.0, 50.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "App::Link",
            "Bolt",
            format!(
                "{}{}",
                xlink("bolt.FCStd", "Screw"),
                placement([-100.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        ("App::Link", "Lost", xlink("lost.FCStd", "Screw")),
    ]);
    let bolt = fcstd(
        &document(&[(
            "Part::Cylinder",
            "Screw",
            format!("{}{}", label("Screw"), shape("Screw.brp")),
        )]),
        None,
        &[("Screw.brp", b"3 screw")],
    );
    let file = fcstd(&xml, None, &[("Body.brp", b"7 body")]);
    let (doc, report) = import(file, vec![("bolt.FCStd", bolt)]);
    // The body: a component of its own with its origin; hidden there
    // (its occurrence), shown through the links: in place of the body's
    // placement, on top of it, and a link's link in place of the link's.
    // (The mock's bodies are a 10 mm box from their component's origin.)
    assert_eq!(report.components, 2);
    assert_eq!(
        item(&report, "Bracket").component.as_deref(),
        Some("Bracket")
    );
    assert_eq!(
        centres(&doc, "Bracket"),
        [
            [5.0, 5.0, 15.0],
            [5.0, 5.0, 55.0],
            [5.0, 105.0, 15.0],
            [105.0, 5.0, 5.0]
        ]
    );
    let hidden: Vec<bool> = doc.instances().iter().map(|i| i.visible).collect();
    assert_eq!(hidden.iter().filter(|v| !**v).count(), 1);
    // The other file's object.
    assert_eq!(centres(&doc, "Screw"), [[-95.0, 5.0, 5.0]]);
    assert_eq!(report.files, ["bolt.FCStd"]);
    assert_eq!(report.missing_files, ["lost.FCStd"]);
    assert_eq!(item(&report, "Lost").outcome, ObjectOutcome::Skipped);
    assert_eq!(item(&report, "Bolt").outcome, ObjectOutcome::Occurrence);
    assert_eq!(
        report
            .bodies
            .iter()
            .find(|b| b.object == "Screw")
            .unwrap()
            .file
            .as_deref(),
        Some("bolt.FCStd")
    );
}

// Sketches (stage 2).

/// A `Geometry` property of the geometries' XML.
fn geometry(items: &[String]) -> String {
    prop(
        "Geometry",
        "Part::PropertyGeometryList",
        &format!(
            "<GeometryList count=\"{}\">{}</GeometryList>",
            items.len(),
            items.concat()
        ),
    )
}

fn segment(a: [f64; 2], b: [f64; 2], construction: bool) -> String {
    format!(
        "<Geometry type=\"Part::GeomLineSegment\"><LineSegment StartX=\"{}\" StartY=\"{}\" StartZ=\"0\" EndX=\"{}\" EndY=\"{}\" EndZ=\"0\"/><Construction value=\"{}\"/></Geometry>",
        a[0],
        a[1],
        b[0],
        b[1],
        u8::from(construction)
    )
}

fn round(center: [f64; 2], radius: f64) -> String {
    format!(
        "<Geometry type=\"Part::GeomCircle\"><Circle CenterX=\"{}\" CenterY=\"{}\" CenterZ=\"0\" NormalX=\"0\" NormalY=\"0\" NormalZ=\"1\" AngleXU=\"0\" Radius=\"{radius}\"/><Construction value=\"0\"/></Geometry>",
        center[0], center[1]
    )
}

/// A constraint: type, value, references (geo, pos), name and whether it
/// drives.
fn constrain(kind: u8, value: f64, refs: &[(i32, u8)], name: &str, driving: bool) -> String {
    let r = |i: usize| refs.get(i).copied().unwrap_or((-2000, 0));
    format!(
        "<Constrain Name=\"{name}\" Type=\"{kind}\" Value=\"{value}\" First=\"{}\" FirstPos=\"{}\" Second=\"{}\" SecondPos=\"{}\" Third=\"{}\" ThirdPos=\"{}\" IsDriving=\"{}\" IsActive=\"1\"/>",
        r(0).0,
        r(0).1,
        r(1).0,
        r(1).1,
        r(2).0,
        r(2).1,
        u8::from(driving)
    )
}

fn constraints(items: &[String]) -> String {
    prop(
        "Constraints",
        "Sketcher::PropertyConstraintList",
        &format!(
            "<ConstraintList count=\"{}\">{}</ConstraintList>",
            items.len(),
            items.concat()
        ),
    )
}

/// The Mitcad sketch made of a FreeCAD object.
fn sketch_def(doc: &Document<MockKernel>, report: &FcstdReport, object: &str) -> serde_json::Value {
    let s = report
        .sketches
        .iter()
        .find(|s| s.object == object)
        .unwrap_or_else(|| panic!("no sketch {object}"));
    let uid = s
        .feature
        .as_deref()
        .unwrap_or_else(|| panic!("{object} not imported: {:?}", s.notes));
    def_json(doc, uid)
}

/// A feature id of the report.
fn feature_uid(uid: &str) -> FeatureUid {
    uid.parse()
        .unwrap_or_else(|_| panic!("not a feature id: {uid}"))
}

/// A feature's definition as JSON with its values by their parameters'
/// names: what the api's `feature` query answers as `def`, from the model
/// itself, so that these tests do without the api (mitcad#831).
fn def_json(doc: &Document<MockKernel>, uid: &str) -> serde_json::Value {
    let entry = doc
        .feature(feature_uid(uid))
        .unwrap_or_else(|| panic!("feature {uid} does not exist"));
    let params = doc.parameters();
    let def = entry
        .def
        .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
        .expect("names never fail");
    serde_json::to_value(&def).unwrap()
}

#[test]
fn sketches_come_after_the_bodies_editable() {
    let profile = format!(
        "{}{}{}",
        geometry(&[
            segment([0.0, 0.0], [40.0, 0.0], false),
            segment([40.0, 0.0], [40.0, 20.0], false),
            round([10.0, 10.0], 3.0),
            segment([0.0, 0.0], [40.0, 20.0], true),
        ]),
        constraints(&[
            constrain(1, 0.0, &[(0, 1), (-1, 1)], "", true),
            constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
            constrain(1, 0.0, &[(3, 1), (0, 1)], "", true),
            constrain(1, 0.0, &[(3, 2), (1, 2)], "", true),
            constrain(2, 0.0, &[(0, 0)], "", true),
            constrain(3, 0.0, &[(1, 0)], "", true),
            constrain(6, 40.0, &[(0, 0)], "width", true),
            constrain(8, 20.0, &[(1, 0)], "", false),
            constrain(7, -10.0, &[(2, 3), (0, 1)], "", true),
            constrain(11, 3.0, &[(2, 0)], "", true),
        ]),
        flag("Visibility", false)
    );
    // At the document's top, turned a quarter about X: on Mitcad's XZ
    // plane with a frame of its own (FreeCAD's y is +Z, Mitcad's −Z).
    let side = format!(
        "{}{}{}",
        placement([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0),
        geometry(&[segment([0.0, 0.0], [5.0, 5.0], false)]),
        constraints(&[constrain(16, 1.0, &[(0, 2), (0, 1), (0, 0)], "", true)])
    );
    let xml = document(&[
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}",
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &["Profile"])
            ),
        ),
        ("Sketcher::SketchObject", "Profile", profile),
        ("Sketcher::SketchObject", "Side", side),
    ]);
    let file = || fcstd(&xml, None, &[("Body.brp", b"6 body")]);
    let (doc, report) = import_with(file(), Vec::new(), MockKernel::default(), false);
    assert!(!report.bodies_only);
    // The base feature first, then the sketches.
    let types: Vec<&str> = doc
        .features()
        .map(|f| match f.def {
            mitcad_model::FeatureDef::Base(_) => "base",
            mitcad_model::FeatureDef::Sketch(_) => "sketch",
            _ => "other",
        })
        .collect();
    assert_eq!(types, ["base", "sketch", "sketch"]);
    let s = &report.sketches[0];
    assert_eq!(s.outcome, ObjectOutcome::Parametric, "{s:?}");
    assert_eq!(item(&report, "Profile").outcome, ObjectOutcome::Parametric);
    assert!(s.error < 1e-9);
    let def = sketch_def(&doc, &report, "Profile");
    assert_eq!(def["plane"], "xy");
    assert!(def.get("frame").is_none());
    // Points joined by the coincidences (the root point fixed), the
    // construction line kept as one.
    let entities = def["entities"].as_array().unwrap();
    let points = entities.iter().filter(|e| e["type"] == "point").count();
    assert_eq!(points, 4);
    assert!(
        entities
            .iter()
            .any(|e| e["type"] == "point" && e["fixed"] == true && e["at"] == json!([0.0, 0.0]))
    );
    assert_eq!(
        entities
            .iter()
            .filter(|e| e["construction"] == true)
            .count(),
        1
    );
    let kinds: Vec<&str> = def["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["horizontal", "vertical"]);
    // The dimensions: the named length; the reference distance driven;
    // the negative horizontal distance turned round.
    let dims = def["dimensions"].as_array().unwrap();
    assert_eq!(dims.len(), 4);
    assert_eq!(dims[0]["type"], "length");
    assert_eq!(dims[1]["type"], "vertical_distance");
    assert_eq!(dims[1]["driven"], true);
    assert_eq!(dims[2]["type"], "horizontal_distance");
    assert_eq!(s.dimension_sources[0].name, "width");
    assert_eq!(s.dimension_sources[1].mitcad, 10.0);
    // FreeCAD's visibility.
    let uid = s.feature.as_deref().unwrap().parse().unwrap();
    assert_eq!(doc.feature_visible(uid), Some(false));

    // Snell's law left out: partial; on XZ with a frame.
    let side = &report.sketches[1];
    assert_eq!(side.outcome, ObjectOutcome::Partial);
    assert!(side.dropped[0].contains("SnellsLaw"), "{:?}", side.dropped);
    let def = sketch_def(&doc, &report, "Side");
    assert_eq!(def["plane"], "xz");
    let y: Vec<f64> = def["frame"]["y_axis"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v.as_f64().unwrap() * 1e9).round() / 1e9)
        .collect();
    assert_eq!(y, [0.0, -1.0, 0.0]);
    // The whole import is one undo step.
    assert_eq!(doc.undo_depth(), 1);

    // The bodies only.
    let (doc, report) = import_with(file(), Vec::new(), MockKernel::default(), true);
    assert!(report.sketches.is_empty());
    assert_eq!(doc.features().count(), 1);
}

#[test]
fn external_geometry_links_to_the_imported_bodies() {
    use mitcad_model::Curve3;
    let kernel = MockKernel::default();
    // Every edge of the mock's bodies is this line.
    kernel.curves.borrow_mut().push(Curve3::Line {
        start: [0.0, 0.0, 10.0],
        end: [40.0, 0.0, 10.0],
    });
    let external = prop(
        "ExternalGeometry",
        "App::PropertyLinkSubList",
        "<LinkSubList count=\"1\"><Link obj=\"Pad\" sub=\"Edge1\"/></LinkSubList>",
    );
    let axis = |x: f64, y: f64| {
        format!(
            "<Geometry type=\"Part::GeomLineSegment\"><LineSegment StartX=\"0\" StartY=\"0\" StartZ=\"0\" EndX=\"{x}\" EndY=\"{y}\" EndZ=\"0\"/><Construction value=\"1\"/></Geometry>"
        )
    };
    let copy = prop(
        "ExternalGeo",
        "Part::PropertyGeometryList",
        &format!(
            "<GeometryList count=\"3\">{}{}{}</GeometryList>",
            axis(1.0, 0.0),
            axis(0.0, 1.0),
            segment([0.0, 0.0], [40.0, 0.0], true)
        ),
    );
    let on_top = format!(
        "{}{}{}{}{}",
        placement([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 0.0),
        external,
        copy,
        geometry(&[segment([0.0, 0.0], [20.0, 0.0], false)]),
        constraints(&[
            constrain(1, 0.0, &[(0, 1), (-3, 1)], "", true),
            constrain(13, 0.0, &[(0, 2), (-3, 0)], "", true),
        ])
    );
    let xml = document(&[
        (
            "PartDesign::Body",
            "Block",
            format!(
                "{}{}{}",
                shape("Block.brp"),
                links("Group", "App::PropertyLinkList", &["Pad", "OnTop"]),
                link("Tip", "Pad")
            ),
        ),
        ("PartDesign::Pad", "Pad", shape("Pad.brp")),
        ("Sketcher::SketchObject", "OnTop", on_top),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[("Block.brp", b"6 block"), ("Pad.brp", b"6 pad")],
    );
    let (doc, report) = import_with(file, Vec::new(), kernel, false);
    let s = &report.sketches[0];
    assert_eq!(s.outcome, ObjectOutcome::Parametric, "{s:?}");
    let def = sketch_def(&doc, &report, "OnTop");
    // On XY, 10 mm up; the pad's edge projected, linked to the body's
    // edge by its name, as construction geometry; the line's start on its
    // start point.
    assert_eq!(def["plane"], "xy");
    assert_eq!(def["frame"]["origin"], json!([0.0, 0.0, 10.0]));
    let projection = &def["projections"][0];
    assert_eq!(projection["body"], "F1.b0");
    assert_eq!(projection["source"], "E{F1:import(0)|F1:import(1)}");
    let entities = def["entities"].as_array().unwrap();
    let projected = entities
        .iter()
        .find(|e| e["type"] == "line" && e["reference"] == true)
        .unwrap();
    assert_eq!(projected["construction"], true);
    let line = entities
        .iter()
        .find(|e| e["type"] == "line" && e["reference"].is_null())
        .unwrap();
    assert_eq!(line["start"], projected["start"]);
    assert_eq!(
        def["constraints"][0],
        json!({"id": "k1", "type": "coincident", "point": line["end"], "entity": projected["id"]})
    );
}

// The history (stage 3). The mock kernel does not measure shapes, so each
// feature's first definition that builds is taken unchecked.

fn float(name: &str, value: f64) -> String {
    prop(
        name,
        "App::PropertyLength",
        &format!("<Float value=\"{value}\"/>"),
    )
}

fn enumeration(name: &str, index: i64) -> String {
    prop(
        name,
        "App::PropertyEnumeration",
        &format!("<Integer value=\"{index}\"/>"),
    )
}

fn link_sub(name: &str, target: &str, subs: &[&str]) -> String {
    let items: String = subs
        .iter()
        .map(|s| format!("<Sub value=\"{s}\"/>"))
        .collect();
    prop(
        name,
        "App::PropertyLinkSub",
        &format!(
            "<LinkSub value=\"{target}\" count=\"{}\">{items}</LinkSub>",
            subs.len()
        ),
    )
}

/// A closed rectangle sketch from (x, y), its corners joined.
fn rectangle_sketch(x: f64, y: f64, w: f64, h: f64) -> String {
    let p = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    format!(
        "{}{}",
        geometry(&[
            segment(p[0], p[1], false),
            segment(p[1], p[2], false),
            segment(p[2], p[3], false),
            segment(p[3], p[0], false),
        ]),
        constraints(&[
            constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
            constrain(1, 0.0, &[(1, 2), (2, 1)], "", true),
            constrain(1, 0.0, &[(2, 2), (3, 1)], "", true),
            constrain(1, 0.0, &[(3, 2), (0, 1)], "", true),
        ])
    )
}

#[test]
fn references_are_read_by_their_index_names() {
    use mitcad_freecad::SubName;
    let sub = |name: &str, mapped: Option<&str>| SubName {
        name: name.to_owned(),
        mapped: mapped.map(str::to_owned),
    };
    // 1.0 writes a sketch's construction line as "Axis" shadowing "Axis0";
    // a topological name stays a hint.
    assert_eq!(elements::sub_name(&sub("Axis", Some("Axis0"))), "Axis0");
    assert_eq!(
        elements::sub_name(&sub("Edge4", Some(";g4;SKT.Edge4"))),
        "Edge4"
    );
    assert_eq!(elements::sub_name(&sub("V_Axis", None)), "V_Axis");
    assert_eq!(
        elements::parse_element("Face12"),
        Some((mitcad_model::ElementKind::Face, 11))
    );
    assert_eq!(elements::parse_element("Edge0"), None);
    assert_eq!(elements::parse_element("Axis1"), None);
}

#[test]
fn a_hole_s_circles_and_wall_are_found_wherever_their_seams_are() {
    // (mitcad#835) FreeCAD's hole starts its circles on the sketch's x
    // axis, Mitcad's revolved hole on another side: the fillet on the
    // hole's edges (or its wall) must find them all the same.
    use mitcad_model::Curve3;
    use std::f64::consts::TAU;
    let circle = |z: f64, normal: [f64; 3], x_axis: [f64; 3], r: f64, end: f64| Curve3::Conic {
        center: [15.0, 10.0, z],
        normal,
        x_axis,
        major: r,
        minor: r,
        start: 0.0,
        end,
        closed: end >= TAU,
    };
    let line = |start: [f64; 3], end: [f64; 3]| Curve3::Line { start, end };
    let theirs = circle(0.0, [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], 4.5, TAU);
    let ours = circle(0.0, [0.0, 0.0, 1.0], [0.0, -1.0, 0.0], 4.5, TAU);
    assert!(elements::same_curves(
        std::slice::from_ref(&theirs),
        std::slice::from_ref(&ours)
    ));
    // Not another radius, height or a half circle.
    for other in [
        circle(0.0, [0.0, 0.0, 1.0], [0.0, -1.0, 0.0], 4.6, TAU),
        circle(1.0, [0.0, 0.0, 1.0], [0.0, -1.0, 0.0], 4.5, TAU),
        circle(0.0, [0.0, 0.0, 1.0], [0.0, -1.0, 0.0], 4.5, TAU / 2.0),
        circle(0.0, [1.0, 0.0, 0.0], [0.0, -1.0, 0.0], 4.5, TAU),
    ] {
        assert!(!elements::same_curves(
            std::slice::from_ref(&theirs),
            std::slice::from_ref(&other)
        ));
    }
    // The wall: two circles and a seam, at +x in FreeCAD's, at -y in
    // Mitcad's (in another order and the other way along).
    let wall_theirs = [
        circle(15.0, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 4.5, TAU),
        line([19.5, 10.0, 0.0], [19.5, 10.0, 15.0]),
        theirs.clone(),
    ];
    let wall_ours = [
        ours.clone(),
        circle(15.0, [0.0, 0.0, -1.0], [0.0, -1.0, 0.0], 4.5, TAU),
        line([15.0, 5.5, 15.0], [15.0, 5.5, 0.0]),
    ];
    assert!(elements::same_curves(&wall_theirs, &wall_ours));
    // Not a line across the wall, nor one off the circles.
    let mut across = wall_ours.clone();
    across[2] = line([15.0, 5.5, 15.0], [10.5, 10.0, 0.0]);
    assert!(!elements::same_curves(&wall_theirs, &across));
    let mut outside = wall_ours.clone();
    outside[2] = line([15.0, 5.0, 15.0], [15.0, 5.0, 0.0]);
    assert!(!elements::same_curves(&wall_theirs, &outside));
}

fn feature<'a>(report: &'a FcstdReport, name: &str) -> &'a FeatureReport {
    report
        .features
        .iter()
        .find(|f| f.object == name)
        .unwrap_or_else(|| panic!("no feature {name}: {:?}", report.features))
}

fn def_of(doc: &Document<MockKernel>, uid: &str) -> serde_json::Value {
    def_json(doc, uid)
}

#[test]
fn a_body_s_features_are_replayed_in_dependency_order() {
    // The pad comes before its sketch in the file; a feature Mitcad does
    // not translate (a Python feature) falls back to its stored shape, replacing
    // the Body's body, and the second pad joins that; the tip is the
    // second pad, so nothing is rolled back.
    let xml = document(&[
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}{}",
                label("Plate"),
                shape("Body.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &["Pad", "Sketch", "Gear", "Sketch2", "Pad2"]
                ),
                link("Tip", "Pad2")
            ),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                enumeration("Type", 0),
                shape("Pad.brp")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            rectangle_sketch(0.0, 0.0, 40.0, 30.0),
        ),
        (
            "PartDesign::FeaturePython",
            "Gear",
            format!("{}{}", link("BaseFeature", "Pad"), shape("Gear.brp")),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch2",
            rectangle_sketch(5.0, 5.0, 10.0, 10.0),
        ),
        (
            "PartDesign::Pad",
            "Pad2",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch2", &[]),
                link("BaseFeature", "Gear"),
                float("Length", 5.0),
                shape("Pad2.brp")
            ),
        ),
    ]);
    let shapes: [(&str, &[u8]); 4] = [
        ("Body.brp", b"6 body"),
        ("Pad.brp", b"6 pad"),
        ("Gear.brp", b"8 gear"),
        ("Pad2.brp", b"10 pad2"),
    ];
    let file = fcstd(&xml, None, &shapes);
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let order: Vec<&str> = report.features.iter().map(|f| f.object.as_str()).collect();
    assert_eq!(order, ["Pad", "Gear", "Pad2"]);
    let pad = feature(&report, "Pad");
    assert_eq!(pad.outcome, ObjectOutcome::Parametric, "{pad:?}");
    assert_eq!(pad.mitcad, "extrude");
    assert!(
        pad.notes.iter().any(|n| n.contains("does not measure")),
        "{pad:?}"
    );
    // The sketch (F1) before the pad (F2), a new body.
    let def = def_of(&doc, &pad.features[0]);
    assert_eq!(def["type"], "extrude");
    assert_eq!(def["profiles"][0]["sketch"], "F1");
    assert_eq!(def["operation"], "new_body");
    assert_eq!(def["extent"]["type"], "distance", "{def}");
    let length = def["extent"]["distance"].as_str().unwrap();
    let parameters = doc.parameters();
    assert_eq!(
        parameters.find(length).and_then(|id| parameters.value(id)),
        Some(10.0)
    );
    let gear = feature(&report, "Gear");
    assert_eq!(gear.outcome, ObjectOutcome::Fallback, "{gear:?}");
    // A scripted feature: no parametric counterpart (mitcad#539), its
    // type named.
    assert_eq!(gear.fallback_group, Some(FallbackGroup::NoCounterpart));
    assert!(
        gear.notes[0].contains("no parametric counterpart: a scripted object")
            && gear.notes[0].contains("PartDesign::FeaturePython"),
        "{gear:?}"
    );
    let base = def_of(&doc, &gear.features[0]);
    assert_eq!(base["replaces"], json!(["F2.b0"]));
    // The timeline says what the report says (mitcad#170).
    let note = doc
        .import_note(gear.features[0].parse().unwrap())
        .unwrap_or_default();
    assert_eq!(
        note,
        format!("Stands in for {} ({})", gear.label, gear.notes.join("; ")),
        "{gear:?}"
    );
    let pad2 = feature(&report, "Pad2");
    let def = def_of(&doc, &pad2.features[0]);
    assert_eq!(def["operation"], "join");
    assert_eq!(def["participants"], json!(["F2.b0"]));
    // One body, the Body's, named after it; the report's items.
    assert_eq!(doc.bodies().len(), 1);
    assert_eq!(item(&report, "Body").outcome, ObjectOutcome::Body);
    assert_eq!(item(&report, "Body").bodies, ["F2.b0"]);
    assert_eq!(doc.body_name("F2.b0".parse().unwrap()), "Plate");
    assert_eq!(item(&report, "Gear").outcome, ObjectOutcome::Fallback);
    assert_eq!(item(&report, "Pad2").outcome, ObjectOutcome::Parametric);
    // Two sketches and two pads.
    assert!(
        report
            .text()
            .contains("4 parametric, 0 partial, 1 fallback"),
        "{}",
        report.text()
    );

    // The Python feature suppressed in the file (mitcad#170): a suppressed
    // placeholder stands for it, and the second pad joins the first's body.
    let base = link("BaseFeature", "Pad");
    let off = xml.replace(&base, &format!("{base}{}", flag("Suppressed", true)));
    let file = fcstd(&off, None, &shapes);
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    assert_eq!(feature(&report, "Gear").outcome, ObjectOutcome::Skipped);
    let gear = doc.features().find(|f| f.name == "Gear").unwrap();
    assert_eq!(gear.def.type_name(), "placeholder");
    assert!(gear.suppressed);
    let def = def_of(&doc, &feature(&report, "Pad2").features[0]);
    assert_eq!(def["operation"], "join", "{def}");
    assert_eq!(doc.bodies().len(), 1);
}

#[test]
fn features_after_the_tip_are_suppressed_and_part_trees_replayed() {
    let xml = document(&[
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad", "Pad2"]),
                link("Tip", "Pad")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            rectangle_sketch(0.0, 0.0, 40.0, 30.0),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::Pad",
            "Pad2",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                link("BaseFeature", "Pad"),
                float("Length", 20.0),
                shape("Pad2.brp")
            ),
        ),
        // A box cut by a cylinder, and by it again: the first cut works on
        // a copy of the cylinder.
        (
            "Part::Box",
            "Box",
            format!(
                "{}{}{}{}",
                float("Length", 10.0),
                float("Width", 10.0),
                float("Height", 10.0),
                shape("Box.brp")
            ),
        ),
        (
            "Part::Cylinder",
            "Tool",
            format!(
                "{}{}{}",
                float("Radius", 2.0),
                float("Height", 20.0),
                shape("Tool.brp")
            ),
        ),
        (
            "Part::Cut",
            "Cut",
            format!(
                "{}{}{}{}",
                label("Holed"),
                link("Base", "Box"),
                link("Tool", "Tool"),
                shape("Cut.brp")
            ),
        ),
        (
            "Part::Cut",
            "Cut2",
            format!(
                "{}{}{}",
                link("Base", "Cut"),
                link("Tool", "Tool"),
                shape("Cut2.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Body.brp", b"6 body"),
            ("Pad.brp", b"6 pad"),
            ("Pad2.brp", b"6 pad2"),
            ("Box.brp", b"6 box"),
            ("Tool.brp", b"3 tool"),
            ("Cut.brp", b"7 cut"),
            ("Cut2.brp", b"7 cut2"),
        ],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let pad2 = feature(&report, "Pad2");
    assert!(
        pad2.notes
            .iter()
            .any(|n| n.contains("after its Body's tip")),
        "{pad2:?}"
    );
    let uid: FeatureUid = pad2.features[0].parse().unwrap();
    assert!(doc.feature(uid).unwrap().suppressed);
    // The Part tree: the box, the cylinder, a copy of it for the first
    // cut, the cuts; the second cut is the body, the box's.
    for name in ["Box", "Tool", "Cut", "Cut2"] {
        assert_eq!(
            feature(&report, name).outcome,
            ObjectOutcome::Parametric,
            "{name}: {:?}",
            feature(&report, name)
        );
    }
    let cut = def_of(&doc, &feature(&report, "Cut").features[0]);
    assert_eq!(cut["type"], "combine");
    assert_eq!(cut["operation"], "cut");
    let copy = cut["tools"][0].as_str().unwrap().to_owned();
    let tool = feature(&report, "Tool").features[0].clone();
    assert_ne!(copy, format!("{tool}.b0"), "the first cut uses a copy");
    let cut2 = def_of(&doc, &feature(&report, "Cut2").features[0]);
    assert_eq!(cut2["target"], cut["target"]);
    assert_eq!(cut2["tools"], json!([format!("{tool}.b0")]));
    assert_eq!(item(&report, "Cut2").outcome, ObjectOutcome::Body);
    assert_eq!(item(&report, "Cut").outcome, ObjectOutcome::Parametric);
    let names: Vec<String> = doc.bodies().iter().map(|b| b.name.clone()).collect();
    assert!(names.contains(&"Cut2".to_owned()), "{names:?}");
    assert_eq!(doc.bodies().len(), 2, "{names:?}");
}

fn integer(name: &str, value: i64) -> String {
    prop(
        name,
        "App::PropertyInteger",
        &format!("<Integer value=\"{value}\"/>"),
    )
}

/// The definitions of the Mitcad features made of an object, by type.
fn defs_of(doc: &Document<MockKernel>, report: &FcstdReport, name: &str) -> Vec<serde_json::Value> {
    feature(report, name)
        .features
        .iter()
        .map(|uid| def_of(doc, uid))
        .collect()
}

// Parameters and expressions (stage 4).

/// Text in an XML attribute.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// An `ExpressionEngine` of (path, expression).
fn expressions(items: &[(&str, &str)]) -> String {
    let list: String = items
        .iter()
        .map(|(p, e)| {
            format!(
                "<Expression path=\"{}\" expression=\"{}\"/>",
                escape(p),
                escape(e)
            )
        })
        .collect();
    prop(
        "ExpressionEngine",
        "App::PropertyExpressionEngine",
        &format!(
            "<ExpressionEngine count=\"{}\">{list}</ExpressionEngine>",
            items.len()
        ),
    )
}

/// A spreadsheet's cells: (address, content, alias).
fn cells(items: &[(&str, &str, &str)]) -> String {
    let list: String = items
        .iter()
        .map(|(a, c, alias)| {
            let alias = if alias.is_empty() {
                String::new()
            } else {
                format!(" alias=\"{alias}\"")
            };
            format!("<Cell address=\"{a}\" content=\"{}\"{alias}/>", escape(c))
        })
        .collect();
    prop(
        "cells",
        "Spreadsheet::PropertySheet",
        &format!("<Cells Count=\"{}\">{list}</Cells>", items.len()),
    )
}

/// A VarSet's property (a dynamic one: it has a group).
fn variable(name: &str, kind: &str, value: &str) -> String {
    format!(
        "<Property name=\"{name}\" type=\"App::Property{kind}\" group=\"Base\" doc=\"\" attr=\"0\" ro=\"0\" hide=\"0\">{value}</Property>"
    )
}

fn parameter<'a>(report: &'a FcstdReport, name: &str) -> &'a ParameterReport {
    report
        .parameters
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no parameter {name}: {:?}", report.parameters))
}

fn expression_row<'a>(report: &'a FcstdReport, object: &str, path: &str) -> &'a ExpressionReport {
    report
        .expressions
        .iter()
        .find(|e| e.object == object && e.path == path)
        .unwrap_or_else(|| panic!("no expression {object}.{path}: {:?}", report.expressions))
}

/// A document of a spreadsheet, a VarSet, a sketch with a named and a
/// bound dimension, and two pads: one bound to a cell, one to the first's
/// length.
fn expression_document() -> FcstdFile {
    let sketch = {
        let p = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]];
        format!(
            "{}{}{}",
            geometry(&[
                segment(p[0], p[1], false),
                segment(p[1], p[2], false),
                segment(p[2], p[3], false),
                segment(p[3], p[0], false),
            ]),
            constraints(&[
                constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
                constrain(1, 0.0, &[(1, 2), (2, 1)], "", true),
                constrain(1, 0.0, &[(2, 2), (3, 1)], "", true),
                constrain(1, 0.0, &[(3, 2), (0, 1)], "", true),
                constrain(1, 0.0, &[(0, 1), (-1, 1)], "", true),
                constrain(2, 0.0, &[(0, 0)], "", true),
                constrain(2, 0.0, &[(2, 0)], "", true),
                constrain(3, 0.0, &[(1, 0)], "", true),
                constrain(3, 0.0, &[(3, 0)], "", true),
                constrain(7, 40.0, &[(0, 1), (0, 2)], "width", true),
                constrain(8, 20.0, &[(1, 1), (1, 2)], "", true),
            ]),
            expressions(&[
                (".Constraints.width", "Spreadsheet.Width"),
                ("Constraints[10]", "<<Sheet>>.Half"),
            ])
        )
    };
    let xml = document(&[
        (
            "Spreadsheet::Sheet",
            "Spreadsheet",
            format!(
                "{}{}",
                label("Sheet"),
                cells(&[
                    ("A1", "'Width", ""),
                    ("B1", "=40 mm", "Width"),
                    ("B2", "=Width / 2", "Half"),
                    ("B3", "=12", ""),
                    ("B4", "=hypot(3 mm; 4 mm) * 2", "Diag"),
                    ("B5", "=10 kg", "Mass"),
                ])
            ),
        ),
        (
            "App::VarSet",
            "VarSet",
            format!(
                "{}{}{}",
                variable("Depth", "Length", "<Float value=\"7\"/>"),
                variable("Twice", "Length", "<Float value=\"14\"/>"),
                expressions(&[("Twice", "Depth * 2")])
            ),
        ),
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad", "Pad2"]),
                link("Tip", "Pad2")
            ),
        ),
        ("Sketcher::SketchObject", "Sketch", sketch),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 12.0),
                expressions(&[("Length", "Spreadsheet.B3")]),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::Pad",
            "Pad2",
            format!(
                "{}{}{}{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                link("BaseFeature", "Pad"),
                float("Length", 6.0),
                float("Offset", 0.0),
                float("Length2", 15.0),
                expressions(&[
                    ("Length", "Pad.Length / 2"),
                    ("Offset", "create(<<vector>>; 1; 2; 3).x"),
                    ("Length2", "VarSet.Twice + 1 mm"),
                ]),
                shape("Pad2.brp")
            ),
        ),
    ]);
    fcstd(
        &xml,
        None,
        &[
            ("Body.brp", b"6 body"),
            ("Pad.brp", b"6 pad"),
            ("Pad2.brp", b"6 pad2"),
        ],
    )
}

#[test]
fn spreadsheets_varsets_and_constraints_become_parameters() {
    let (doc, report) = import_with(
        expression_document(),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    let expression = |name: &str| parameter(&report, name).expression.clone();
    // Aliases, a cell named by its address (after the sheet's label), a
    // VarSet's properties.
    assert_eq!(expression("Width"), "40 mm");
    assert_eq!(expression("Half"), "Width / 2");
    assert_eq!(expression("Sheet_B3"), "12");
    assert_eq!(expression("Diag"), "sqrt((3 mm)^2 + (4 mm)^2) * 2");
    assert_eq!(parameter(&report, "Diag").value, Some(10.0));
    assert_eq!(expression("Depth"), "7 mm");
    assert_eq!(expression("Twice"), "Depth * 2");
    assert_eq!(
        parameter(&report, "Twice").outcome,
        ExpressionOutcome::Parameter
    );
    // A cell of another kind of quantity: none.
    assert_eq!(
        parameter(&report, "Mass").outcome,
        ExpressionOutcome::Skipped
    );
    // The named constraint is a parameter of its own, the sketch's.
    assert_eq!(expression("width"), "Width");
    let width = doc.parameters().find("width").unwrap();
    let sketch_uid: FeatureUid = report.sketches[0]
        .feature
        .as_deref()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(doc.parameters().owner(width), Some(sketch_uid));
    let def = sketch_def(&doc, &report, "Sketch");
    let dims = def["dimensions"].as_array().unwrap();
    assert_eq!(dims[0]["value"], "width");
    // The unnamed bound constraint: its expression (a parameter by name is
    // that parameter).
    assert_eq!(dims[1]["value"], "Half");
    assert_eq!(
        expression_row(&report, "Sketch", "Constraints[10]").outcome,
        ExpressionOutcome::Expression
    );
    // The pad's length (a cell without a unit gets FreeCAD's millimetres)
    // is a parameter, since the second pad refers to it.
    assert_eq!(expression("Pad_Length"), "Sheet_B3 * 1 mm");
    let pad = def_of(&doc, &feature(&report, "Pad").features[0]);
    assert_eq!(pad["extent"]["distance"], "Pad_Length");
    let pad_uid: FeatureUid = feature(&report, "Pad").features[0].parse().unwrap();
    let id = doc.parameters().find("Pad_Length").unwrap();
    assert_eq!(doc.parameters().owner(id), Some(pad_uid));
    let pad2 = def_of(&doc, &feature(&report, "Pad2").features[0]);
    let length = pad2["extent"]["distance"].as_str().unwrap();
    let id = doc.parameters().find(length).unwrap();
    assert_eq!(
        doc.parameters().get(id).unwrap().expression(),
        "Pad_Length / 2"
    );
    // What could not be translated keeps FreeCAD's value and says why;
    // what the import does not carry over is unused.
    let offset = expression_row(&report, "Pad2", "Offset");
    assert_eq!(offset.outcome, ExpressionOutcome::Value, "{offset:?}");
    assert!(
        offset.note.as_deref().unwrap().contains("not read"),
        "{offset:?}"
    );
    assert_eq!(
        expression_row(&report, "Pad2", "Length2").outcome,
        ExpressionOutcome::Unused
    );
    let text = report.text();
    assert!(
        text.contains("parameter width (Sketch constraint width): parameter Width"),
        "{text}"
    );
    // One undo step still.
    assert_eq!(doc.undo_depth(), 1);
}

#[test]
fn functions_units_and_precedence_translate() {
    // (alias, FreeCAD's formula, Mitcad's text, value in mm, rad or as is)
    let pi = std::f64::consts::PI;
    let cases: &[(&str, &str, &str, f64)] = &[
        ("A", "=2", "2", 2.0),
        ("B", "=3", "3", 3.0),
        ("SignFirst", "=-2 ^ 2", "(-2) ^ 2", 4.0),
        ("LeftPowers", "=2 ^ 3 ^ 2", "(2 ^ 3) ^ 2", 64.0),
        ("Modulo", "=mod(7; 3)", "7 % 3", 1.0),
        (
            "Truncated",
            "=trunc(-2.5)",
            "if(-2.5 < 0; ceil(-2.5); floor(-2.5))",
            -2.0,
        ),
        ("Logs", "=log(e) + log10(100)", "ln(E) + log(100)", 3.0),
        ("Sum", "=sum(A:B)", "", 0.0),
        ("Range", "=sum(A1:A2) * 1 mm", "(A + B) * 1 mm", 5.0),
        ("Mean", "=average(A1:A2)", "(A + B) / 2", 2.5),
        (
            "Chosen",
            "=A > 1 ? 10 mm : 20 mm",
            "if(A > 1; 10 mm; 20 mm)",
            10.0,
        ),
        ("Imperial", "=1 in + 2 ft", "1 in + 2 ft", 25.4 + 609.6),
        ("Decimetre", "=0.5 dm", "5 cm", 50.0),
        ("Turn", "=100 gon", "100 grad", pi / 2.0),
        ("Minutes", "=90 ′", "1.5 deg", 1.5f64.to_radians()),
        (
            "Cath",
            "=cath(5 mm; 3 mm)",
            "sqrt((5 mm)^2 - (3 mm)^2)",
            4.0,
        ),
        (
            "Cube",
            "=cbrt(-8)",
            "if(-8 < 0; -abs(-8)^(1 / 3); abs(-8)^(1 / 3))",
            -2.0,
        ),
        (
            "Biggest",
            "=max(1 mm; 3 mm; 2 mm)",
            "max(1 mm; 3 mm; 2 mm)",
            3.0,
        ),
    ];
    let mut items: Vec<(String, String, String)> = Vec::new();
    for (i, (alias, formula, _, _)) in cases.iter().enumerate() {
        items.push((
            format!("A{}", i + 1),
            (*formula).to_owned(),
            (*alias).to_owned(),
        ));
    }
    let refs: Vec<(&str, &str, &str)> = items
        .iter()
        .map(|(a, f, n)| (a.as_str(), f.as_str(), n.as_str()))
        .collect();
    let xml = document(&[("Spreadsheet::Sheet", "Sheet", cells(&refs))]);
    let (_, report) = import_with(
        fcstd(&xml, None, &[]),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    for (alias, _, text, value) in cases {
        // `Sum` is a function name in any case (mitcad#663): the alias gets
        // its sheet's name before it, as a taken name does.
        let p = if *alias == "Sum" {
            let p = parameter(&report, "Sheet_Sum");
            assert!(report.parameters.iter().all(|p| p.name != "Sum"));
            assert!(p.describe.ends_with("(Sum)"), "{p:?}");
            p
        } else {
            parameter(&report, alias)
        };
        if text.is_empty() {
            // Not FreeCAD's syntax: no parameter, and why.
            assert_eq!(p.outcome, ExpressionOutcome::Skipped, "{p:?}");
            assert!(p.note.as_deref().unwrap().contains("not read"), "{p:?}");
            continue;
        }
        assert_eq!(p.expression, *text, "{alias}");
        let got = p.value.unwrap();
        assert!(
            (got - value).abs() <= 1e-12 * value.abs().max(1.0),
            "{alias}: {got} against {value}"
        );
    }
}

/// A named reference constraint's parameter (`height`) becomes its driven
/// dimension's reference (mitcad#250), owned by the sketch with the value
/// the sketch measures, instead of a user parameter beside a reference of
/// the dimension's own; the named driving length keeps its parameter.
#[test]
fn a_reference_constraints_parameter_is_its_dimensions_reference() {
    use mitcad_model::expr::ParamKind;
    let profile = format!(
        "{}{}",
        geometry(&[
            segment([0.0, 0.0], [40.0, 0.0], false),
            segment([40.0, 0.0], [40.0, 20.0], false),
        ]),
        constraints(&[
            constrain(1, 0.0, &[(0, 1), (-1, 1)], "", true),
            constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
            constrain(2, 0.0, &[(0, 0)], "", true),
            constrain(3, 0.0, &[(1, 0)], "", true),
            constrain(6, 40.0, &[(0, 0)], "width", true),
            constrain(8, 20.0, &[(1, 0)], "height", false),
        ])
    );
    let xml = document(&[("Sketcher::SketchObject", "Profile", profile)]);
    let (doc, report) = import_with(
        fcstd(&xml, None, &[]),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    let s = &report.sketches[0];
    assert!(s.feature.is_some(), "{s:?}");
    assert!(s.dropped.is_empty(), "{s:?}");
    let def = sketch_def(&doc, &report, "Profile");
    let dims = def["dimensions"].as_array().unwrap();
    let driven = dims.iter().find(|d| d["driven"] == true).unwrap();
    assert_eq!(driven["reference"], "height", "{def}");
    let params = doc.parameters();
    let height = params.find("height").unwrap();
    assert_eq!(params.get(height).unwrap().kind(), ParamKind::Reference);
    assert_eq!(params.owner(height).map(|o| o.to_string()), s.feature);
    assert!((params.value(height).unwrap() - 20.0).abs() < 1e-9);
    let references = params
        .iter()
        .filter(|p| p.kind() == ParamKind::Reference)
        .count();
    assert_eq!(references, 1);
    let width = params.find("width").unwrap();
    assert_eq!(params.get(width).unwrap().kind(), ParamKind::Model);
}

// Part extrusions of faces and into faces, and the fallbacks' groups
// (mitcad#539).

fn vector(name: &str, v: [f64; 3]) -> String {
    prop(
        name,
        "App::PropertyVector",
        &format!(
            "<PropertyVector valueX=\"{}\" valueY=\"{}\" valueZ=\"{}\"/>",
            v[0], v[1], v[2]
        ),
    )
}

/// A definition's value: a number, or its parameter's value.
fn number(doc: &Document<MockKernel>, v: &serde_json::Value) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        let name = v.as_str().unwrap_or_else(|| panic!("no value: {v}"));
        let parameters = doc.parameters();
        parameters
            .find(name)
            .and_then(|id| parameters.value(id))
            .unwrap_or_else(|| panic!("no parameter {name}"))
    })
}

/// A Part::Extrusion of `base` (DirMode by index: 0 Custom, 2 Normal).
fn part_extrusion(base: &str, solid: bool, mode: i64, dir: [f64; 3], extra: &str) -> String {
    format!(
        "{}{}{}{}{}{}",
        link("Base", base),
        flag("Solid", solid),
        enumeration("DirMode", mode),
        vector("Dir", dir),
        extra,
        shape(&format!("{base}Extrusion.brp"))
    )
}

/// mitcad#547: FreeCAD's simple face maker makes the faces Mitcad's
/// patches do where no wire lies in another; of nested wires (mitcad#548)
/// its overlapping faces, one filling each wire.
#[test]
fn simple_face_maker_faces_of_wires_apart() {
    let simple = prop(
        "FaceMakerClass",
        "App::PropertyString",
        "<String value=\"Part::FaceMakerSimple\"/>",
    );
    // Two squares apart; a square with a circle inside it.
    let square = |x: f64| {
        let p = [[x, 0.0], [x + 8.0, 0.0], [x + 8.0, 8.0], [x, 8.0]];
        (0..4)
            .map(|i| segment(p[i], p[(i + 1) % 4], false))
            .collect::<Vec<_>>()
    };
    let corners = |first: i32| -> Vec<String> {
        (0..4)
            .map(|i| {
                constrain(
                    1,
                    0.0,
                    &[(first + i, 2), (first + (i + 1) % 4, 1)],
                    "",
                    true,
                )
            })
            .collect()
    };
    let apart = format!(
        "{}{}",
        geometry(&[square(0.0), square(20.0)].concat()),
        constraints(&[corners(0), corners(4)].concat())
    );
    let mut nested_geometry = square(0.0);
    nested_geometry.push(round([4.0, 4.0], 2.0));
    let nested = format!("{}{}", geometry(&nested_geometry), constraints(&corners(0)));
    let xml = document(&[
        ("Sketcher::SketchObject", "Apart", apart),
        ("Sketcher::SketchObject", "Nested", nested),
        (
            "Part::Face",
            "TwoFaces",
            format!(
                "{}{}{}",
                links("Sources", "App::PropertyLinkList", &["Apart"]),
                simple,
                shape("TwoFaces.brp")
            ),
        ),
        (
            "Part::Face",
            "Overlapping",
            format!(
                "{}{}{}",
                links("Sources", "App::PropertyLinkList", &["Nested"]),
                prop(
                    "FaceMakerClass",
                    "App::PropertyString",
                    "<String value=\"Part::FaceMakerSimple\"/>",
                ),
                shape("Overlapping.brp")
            ),
        ),
        // A scripted object's face (no counterpart), extruded (mitcad#539).
        ("Part::Part2DObjectPython", "Bolt", shape("Bolt.brp")),
        (
            "Part::Extrusion",
            "Bore",
            part_extrusion("Bolt", true, 2, [0.0, 0.0, 1.0], &float("LengthFwd", 5.0)),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("TwoFaces.brp", b"2 two,sheet"),
            ("Overlapping.brp", b"2 overlapping,sheet"),
            ("Bolt.brp", b"1 bolt,sheet"),
            ("BoltExtrusion.brp", b"3 bore"),
        ],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let two = feature(&report, "TwoFaces");
    assert_eq!(two.outcome, ObjectOutcome::Parametric, "{two:?}");
    let defs = defs_of(&doc, &report, "TwoFaces");
    assert_eq!(defs[0]["type"], "patch", "{defs:?}");
    assert_eq!(
        defs[0]["profiles"].as_array().map(Vec::len),
        Some(2),
        "{defs:?}"
    );
    // Nested (mitcad#548): the circle's region is its wire's face; the
    // square's region (a ring) is patched, its outer opening patched (the
    // square's face, over the circle's) and the ring's patch removed.
    let overlapping = feature(&report, "Overlapping");
    assert_eq!(
        overlapping.outcome,
        ObjectOutcome::Parametric,
        "{overlapping:?}"
    );
    let defs = defs_of(&doc, &report, "Overlapping");
    let types: Vec<&str> = defs.iter().filter_map(|d| d["type"].as_str()).collect();
    assert_eq!(
        types.iter().filter(|t| **t == "patch").count(),
        3,
        "{defs:?}"
    );
    assert_eq!(
        types.iter().filter(|t| **t == "base").count(),
        1,
        "{defs:?}"
    );
    assert!(
        defs.iter().any(|d| d.get("boundary").is_some()),
        "the outer wire's opening patched: {defs:?}"
    );
    let ring = defs
        .iter()
        .position(|d| d.get("boundary").is_some())
        .and_then(|i| i.checked_sub(1))
        .map(|i| report_feature_uid(&report, "Overlapping", i))
        .expect("the ring's patch");
    let removed = defs.iter().find(|d| d["type"] == "base").expect("removed");
    assert_eq!(
        removed["replaces"],
        json!([format!("{ring}.b0")]),
        "{defs:?}"
    );
    // The scripted object's stored face is extruded, its body gone with it.
    let bore = feature(&report, "Bore");
    assert_eq!(bore.outcome, ObjectOutcome::Parametric, "{bore:?}");
    let bolt = report_feature_uid(&report, "Bolt", 0);
    let defs = defs_of(&doc, &report, "Bore");
    assert_eq!(defs[0]["profile_face"]["body"], format!("{bolt}.b0"));
    assert!(doc.bodies().iter().all(|b| b.name != "Bolt"));
}

/// The uid of the `i`-th Mitcad feature made of an object.
fn report_feature_uid(report: &FcstdReport, name: &str, i: usize) -> String {
    feature(report, name).features[i].clone()
}

#[test]
fn a_definition_that_does_not_build_falls_back_as_other() {
    let xml = document(&[
        (
            "Sketcher::SketchObject",
            "Square",
            rectangle_sketch(0.0, 0.0, 10.0, 10.0),
        ),
        (
            "Part::Extrusion",
            "Post",
            part_extrusion("Square", true, 2, [0.0, 0.0, 1.0], &float("LengthFwd", 5.0)),
        ),
    ]);
    let file = fcstd(&xml, None, &[("SquareExtrusion.brp", b"6 post")]);
    let kernel = MockKernel::default();
    kernel.fail.borrow_mut().insert("extrude");
    let (_, report) = import_with(file, Vec::new(), kernel, false);
    let post = feature(&report, "Post");
    assert_eq!(post.outcome, ObjectOutcome::Fallback, "{post:?}");
    assert_eq!(post.fallback_group, Some(FallbackGroup::Other));
    assert_eq!(report.fallback_groups(), [0, 0, 1]);
}

/// Preserve Parametric History (mitcad#7372): extrusions that do not build
/// and the cut of one by the other stay with their definitions, no stored
/// shape in their places, and build once the extrusions do.
#[test]
fn definitions_that_do_not_build_stay_with_those_that_use_them() {
    let extrusion =
        |sketch: &str| part_extrusion(sketch, true, 2, [0.0, 0.0, 1.0], &float("LengthFwd", 5.0));
    let xml = document(&[
        (
            "Sketcher::SketchObject",
            "Square",
            rectangle_sketch(0.0, 0.0, 10.0, 10.0),
        ),
        ("Part::Extrusion", "Post", extrusion("Square")),
        (
            "Sketcher::SketchObject",
            "Slot",
            rectangle_sketch(5.0, 0.0, 10.0, 2.0),
        ),
        ("Part::Extrusion", "Tool", extrusion("Slot")),
        (
            "Part::Cut",
            "Notched",
            format!(
                "{}{}{}",
                link("Base", "Post"),
                link("Tool", "Tool"),
                shape("Notched.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("SquareExtrusion.brp", b"6 post"),
            ("SlotExtrusion.brp", b"6 tool"),
            ("Notched.brp", b"8 notched"),
        ],
    );
    let kernel = MockKernel::default();
    kernel.fail.borrow_mut().insert("extrude");
    let mut doc = Document::new(kernel);
    let report = import_fcstd_file(
        &mut doc,
        file,
        Path::new("/models/test.FCStd"),
        &mut |p: &Path| Err(format!("{}: not found", p.display())),
        &FcstdOptions {
            preserve_history: true,
            ..FcstdOptions::default()
        },
    )
    .unwrap();
    for name in ["Post", "Tool", "Notched"] {
        let kept = feature(&report, name);
        assert_eq!(kept.outcome, ObjectOutcome::Failed, "{kept:?}");
        assert!(!kept.features.is_empty(), "{kept:?}");
    }
    let failing = |doc: &Document<MockKernel>| -> Vec<String> {
        doc.features()
            .filter(|f| doc.status(f.uid).and_then(|s| s.error()).is_some())
            .map(|f| f.name.clone())
            .collect()
    };
    assert_eq!(failing(&doc), ["Post", "Tool", "Notched"]);
    assert!(doc.features().all(|f| f.def.type_name() != "base"));
    doc.kernel().fail.borrow_mut().clear();
    doc.try_recompute_all().unwrap();
    assert_eq!(failing(&doc), Vec::<String>::new());
    assert_eq!(doc.bodies().len(), 1);
}

// Part fillets of two radii, face profiles and chosen sketch edges
// (mitcad#539).

/// A parameter's value by the name a definition gives it.
fn value_of(doc: &Document<MockKernel>, name: &serde_json::Value) -> Option<f64> {
    let parameters = doc.parameters();
    parameters
        .find(name.as_str()?)
        .and_then(|id| parameters.value(id))
}

#[test]
fn a_part_helix_extrusion_s_helix_curve_follows_the_helix_s_expressions() {
    // (mitcad#2896) A Part helix whose Pitch and Height VarSet values
    // drive (5 and 20), at radius 10, extruded 2 up: its Helix Curve's
    // pitch is the pitch parameter, its turns Height / Pitch, its radius
    // FreeCAD's number; a change of the pitch parameter changes the
    // helix the extrusion is made of.
    let xml = document(&[
        (
            "App::VarSet",
            "VarSet",
            format!(
                "{}{}",
                variable("P", "Length", "<Float value=\"5\"/>"),
                variable("H", "Length", "<Float value=\"20\"/>")
            ),
        ),
        (
            "Part::Helix",
            "Coil",
            format!(
                "{}{}{}{}{}{}",
                float("Pitch", 5.0),
                float("Height", 20.0),
                float("Radius", 10.0),
                placement([0.0; 3], [0.0, 0.0, 1.0], 0.0),
                expressions(&[(".Pitch", "VarSet.P"), (".Height", "VarSet.H")]),
                shape("Coil.brp")
            ),
        ),
        (
            "Part::Extrusion",
            "Ribbon",
            part_extrusion("Coil", false, 0, [0.0, 0.0, 1.0], &float("LengthFwd", 2.0)),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Coil.brp", b"0 coil"),
            ("CoilExtrusion.brp", b"1 ribbon,sheet"),
        ],
    );
    let (mut doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let ribbon = feature(&report, "Ribbon");
    assert_eq!(ribbon.outcome, ObjectOutcome::Parametric, "{ribbon:?}");
    for (path, name) in [(".Pitch", "P"), (".Height", "H")] {
        let row = expression_row(&report, "Coil", path);
        assert_eq!(row.outcome, ExpressionOutcome::Expression, "{row:?}");
        assert_eq!(row.mitcad.as_deref(), Some(name), "{row:?}");
    }
    let defs = defs_of(&doc, &report, "Ribbon");
    let helix = &defs[0];
    assert_eq!(helix["type"], "helix_curve", "{helix}");
    // The parameter itself, or a value whose expression is it.
    let follows = |v: &serde_json::Value, want: &str| {
        v.as_str() == Some(want) || expression_of(&doc, v) == want
    };
    assert!(follows(&helix["pitch"], "P"), "{helix}");
    assert!(follows(&helix["revolutions"], "H / P"), "{helix}");
    assert_eq!(number(&doc, &helix["pitch"]), 5.0, "{helix}");
    assert_eq!(number(&doc, &helix["revolutions"]), 4.0, "{helix}");
    assert_eq!(number(&doc, &helix["radius"]), 10.0, "{helix}");
    // The pitch parameter changed: 5 turns of 4 at radius 10.
    doc.set_parameter_expression("P", "4 mm", None).unwrap();
    let helix_uid = feature_uid(&ribbon.features[0]);
    let made = doc.feature_curve(helix_uid).expect("a curve");
    let [piece] = made.as_slice() else {
        panic!("one piece: {made:?}");
    };
    let mitcad_model::Curve3::Helix {
        radius,
        pitch,
        start,
        end,
        ..
    } = &piece.curve
    else {
        panic!("an exact helix: {:?}", piece.curve);
    };
    assert!((radius - 10.0).abs() < 1e-12, "{piece:?}");
    assert!((pitch.abs() - 4.0).abs() < 1e-12, "{piece:?}");
    assert!(
        ((end - start).abs() - 5.0 * std::f64::consts::TAU).abs() < 1e-9,
        "{piece:?}"
    );
    for uid in &ribbon.features {
        let status = doc.status(feature_uid(uid));
        assert!(
            status.and_then(|s| s.error()).is_none(),
            "{uid}: {status:?}"
        );
    }
    // A left-handed helix keeps its hand, its turns and the way it rises.
    let left = mitcad_model::Curve3::Helix {
        center: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        radius: 10.0,
        pitch: -5.0,
        start: 0.0,
        end: 4.0 * std::f64::consts::TAU,
    };
    let def = part::helix_curve(&left).unwrap();
    assert_eq!(def["left_handed"], true, "{def}");
    assert_eq!(def["axis"]["direction"][2], -1.0, "{def}");
    assert_eq!(def["pitch"], 5.0, "{def}");
    assert_eq!(def["revolutions"], 4.0, "{def}");
    // A spline in no plane (mitcad#2829) is a 3D sketch's with its poles,
    // its degree and its knots.
    let poles = vec![
        [60.0, 0.0, 0.0],
        [67.0, -3.5, 3.5],
        [71.5, -1.5, 4.0],
        [68.5, 11.5, -1.0],
        [72.5, 14.0, -0.5],
        [80.0, 10.0, 4.0],
    ];
    let knots = vec![0.0, 0.0, 0.0, 0.0, 10.5, 21.0, 31.5, 31.5, 31.5, 31.5];
    let spline = mitcad_model::Curve3::BSpline {
        degree: 3,
        poles: poles.clone(),
        weights: Vec::new(),
        knots: knots.clone(),
    };
    let (sketch, _) = part::spatial_splines(&[spline]).unwrap();
    let curve = &sketch["curves"][0];
    assert_eq!(curve["degree"], 3, "{curve}");
    assert_eq!(curve["knots"], json!(knots), "{curve}");
    for (k, pole) in poles.iter().enumerate() {
        let point = &sketch["points"][k];
        assert_eq!(curve["control"][k], point["id"], "{curve}");
        assert_eq!(point["at"], json!(pole), "{point}");
    }
}

// Inactive constraints and dimensions (mitcad#721).

/// A 40 x 20 mm rectangle from the root point, held by horizontal and
/// vertical constraints and its two lengths, with its bottom also parallel
/// to its side: a constraint FreeCAD's solution does not meet. It comes in
/// inactive and the report names it; the other constraints stay and the
/// lengths keep driving.
#[test]
fn a_constraint_freecad_s_solution_does_not_meet_comes_in_inactive() {
    let p = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]];
    let profile = format!(
        "{}{}",
        geometry(&[
            segment(p[0], p[1], false),
            segment(p[1], p[2], false),
            segment(p[2], p[3], false),
            segment(p[3], p[0], false),
        ]),
        constraints(&[
            constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
            constrain(1, 0.0, &[(1, 2), (2, 1)], "", true),
            constrain(1, 0.0, &[(2, 2), (3, 1)], "", true),
            constrain(1, 0.0, &[(3, 2), (0, 1)], "", true),
            constrain(1, 0.0, &[(0, 1), (-1, 1)], "", true),
            constrain(2, 0.0, &[(0, 0)], "", true),
            constrain(3, 0.0, &[(1, 0)], "", true),
            constrain(2, 0.0, &[(2, 0)], "", true),
            constrain(3, 0.0, &[(3, 0)], "", true),
            constrain(6, 40.0, &[(0, 0)], "width", true),
            constrain(6, 20.0, &[(1, 0)], "height", true),
            // The bottom parallel to the side.
            constrain(4, 0.0, &[(0, 0), (1, 0)], "", true),
        ])
    );
    let xml = document(&[("Sketcher::SketchObject", "Profile", profile)]);
    let (doc, report) = import_with(
        fcstd(&xml, None, &[]),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    let s = &report.sketches[0];
    assert_eq!(s.outcome, ObjectOutcome::Partial, "{s:?}");
    assert!(s.error < 1e-9, "{s:?}");
    assert!(
        s.notes
            .iter()
            .any(|n| n.starts_with("1 constraint inactive, not met in the file: parallel k")),
        "{:?}",
        s.notes
    );
    let def = sketch_def(&doc, &report, "Profile");
    let constraints = def["constraints"].as_array().unwrap();
    let inactive: Vec<&serde_json::Value> = constraints
        .iter()
        .filter(|c| c["active"] == false)
        .collect();
    assert_eq!(inactive.len(), 1, "{def}");
    assert_eq!(inactive[0]["type"], "parallel", "{def}");
    assert_eq!(constraints.len(), 5, "{def}");
    // The lengths are active and driving.
    let dims = def["dimensions"].as_array().unwrap();
    assert_eq!(dims.len(), 2, "{def}");
    for d in dims {
        assert!(
            d.get("active").is_none() && d.get("driven").is_none(),
            "{d}"
        );
    }
    // It solves without an error and fully constrained: the sketch's own
    // solve with the document's values, which the api's `sketch` query
    // reports as its `error` and `dof`.
    let uid = s.feature.as_deref().unwrap();
    let FeatureDef::Sketch(sketch) = &doc.feature(feature_uid(uid)).unwrap().def else {
        panic!("{uid} is not a sketch");
    };
    let params = doc.parameters();
    let solved = sketch
        .solve_with(
            &mut |id| {
                params
                    .value(id)
                    .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
            },
            &|id| params.name(id),
        )
        .unwrap_or_else(|e| panic!("{uid} does not solve: {}", e.message));
    assert_eq!(solved.status.dof, 0, "{uid}");
}

// Colours and fillet edges that follow sketch edits (mitcad#793).

/// A view provider of `GuiDocument.xml` with these properties.
fn view(name: &str, properties: &[String]) -> String {
    format!(
        "<ViewProvider name=\"{name}\"><Properties>{}</Properties></ViewProvider>",
        properties.concat()
    )
}

fn gui_document(views: &[String]) -> String {
    format!(
        "<Document SchemaVersion=\"1\"><ViewProviderData Count=\"{}\">{}</ViewProviderData></Document>",
        views.len(),
        views.concat()
    )
}

fn shape_color(packed: u32) -> String {
    prop(
        "ShapeColor",
        "App::PropertyColor",
        &format!("<PropertyColor value=\"{packed}\"/>"),
    )
}

/// 0.21's colours per face (packed `r << 24 | g << 16 | b << 8 | a`), as
/// FreeCAD writes them to a file of the archive.
fn color_file(colors: &[u32]) -> Vec<u8> {
    let mut data = (colors.len() as u32).to_le_bytes().to_vec();
    for c in colors {
        data.extend(c.to_le_bytes());
    }
    data
}

/// 1.0's shape appearance: one opaque material per diffuse colour.
fn material_file(colors: &[u32]) -> Vec<u8> {
    let mut data = (colors.len() as u32).to_le_bytes().to_vec();
    for c in colors {
        for packed in [0x3333_3300u32, *c, 0, 0] {
            data.extend(packed.to_le_bytes());
        }
        data.extend(0.9f32.to_le_bytes());
        data.extend(0.0f32.to_le_bytes());
    }
    data
}

const RED: u32 = 0xFF00_0000;
const GREEN: u32 = 0x00FF_0000;
const BLUE: u32 = 0x0000_FF00;
/// FreeCAD 0.21's default grey.
const GREY: u32 = 0xCCCC_CC00;

/// The name of a body's face at an index of its shape.
fn face_at(doc: &Document<MockKernel>, body: mitcad_model::BodyUid, index: usize) -> String {
    doc.kernel()
        .indexed_element(
            doc.body_shape(body).unwrap(),
            mitcad_model::ElementKind::Face,
            index,
        )
        .unwrap()
        .unwrap()
        .name
        .unwrap()
}

#[test]
fn body_and_face_colours_become_appearances() {
    // A stored red box, a stored box of FreeCAD's grey, a Body rebuilt by
    // the history with 1.0's appearance per face (blue, one face red) and
    // a Body whose last feature falls back with 0.21's colours (green, one
    // face blue). The same colour is one appearance.
    let xml = document(&[
        (
            "Part::Box",
            "Box",
            format!("{}{}", label("Red box"), shape("Box.brp")),
        ),
        ("Part::Box", "Plain", shape("Box.brp")),
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}{}",
                label("Plate"),
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad"]),
                link("Tip", "Pad")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            rectangle_sketch(0.0, 0.0, 40.0, 30.0),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                enumeration("Type", 0),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::Body",
            "Body2",
            format!(
                "{}{}{}{}",
                label("Gearbox"),
                shape("Body2.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &["Sketch2", "Pad2", "Gear"]
                ),
                link("Tip", "Gear")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch2",
            rectangle_sketch(100.0, 0.0, 20.0, 20.0),
        ),
        (
            "PartDesign::Pad",
            "Pad2",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch2", &[]),
                float("Length", 10.0),
                enumeration("Type", 0),
                shape("Pad2.brp")
            ),
        ),
        (
            "PartDesign::FeaturePython",
            "Gear",
            format!("{}{}", link("BaseFeature", "Pad2"), shape("Gear.brp")),
        ),
    ]);
    let gui = gui_document(&[
        view("Box", &[shape_color(RED)]),
        view("Plain", &[shape_color(GREY)]),
        view(
            "Body",
            &[prop(
                "ShapeAppearance",
                "App::PropertyMaterialList",
                "<MaterialList file=\"BodyLook.bin\"/>",
            )],
        ),
        view(
            "Body2",
            &[
                shape_color(GREEN),
                prop(
                    "DiffuseColor",
                    "App::PropertyColorList",
                    "<ColorList file=\"Body2Colors.bin\"/>",
                ),
            ],
        ),
    ]);
    let look = material_file(&[BLUE, RED, BLUE, BLUE, BLUE, BLUE]);
    let mut faces2 = vec![GREEN; 8];
    faces2[5] = BLUE;
    let colors2 = color_file(&faces2);
    let file = || {
        fcstd(
            &xml,
            Some(&gui),
            &[
                ("Box.brp", b"6 box"),
                ("Body.brp", b"6 body"),
                ("Pad.brp", b"6 pad"),
                ("Body2.brp", b"8 body2"),
                ("Pad2.brp", b"6 pad2"),
                ("Gear.brp", b"8 gear"),
                ("BodyLook.bin", look.as_slice()),
                ("Body2Colors.bin", colors2.as_slice()),
            ],
        )
    };
    for bodies_only in [false, true] {
        let (doc, report) = import_with(file(), Vec::new(), MockKernel::default(), bodies_only);
        let id = |name: &str| {
            doc.custom_appearances()
                .iter()
                .find(|a| a.name == name)
                .map(|a| a.id.clone())
                .unwrap_or_else(|| panic!("no appearance {name}: {:?}", doc.custom_appearances()))
        };
        let (red, green, blue) = (
            id("FreeCAD color 255 0 0"),
            id("FreeCAD color 0 255 0"),
            id("FreeCAD color 0 0 255"),
        );
        // One appearance per colour, none of FreeCAD's grey.
        assert_eq!(report.appearances, 3, "{:?}", doc.custom_appearances());
        assert_eq!(doc.custom_appearances().len(), 3);
        let red_look = doc.appearance(&red).unwrap();
        assert_eq!(red_look.base_color, [1.0, 0.0, 0.0]);
        assert!(
            !report.warnings.iter().any(|w| w.contains("color")),
            "{:?}",
            report.warnings
        );
        let body_of = |object: &str| -> mitcad_model::BodyUid {
            item(&report, object).bodies[0].parse().unwrap()
        };
        let attributes = |object: &str| doc.body_attributes(body_of(object));
        assert_eq!(attributes("Box").appearance.as_deref(), Some(red.as_str()));
        assert!(attributes("Box").face_appearances.is_empty());
        assert_eq!(attributes("Plain").appearance, None);
        // The Body: rebuilt by the history (or stored, bodies only), blue,
        // its second face red.
        if !bodies_only {
            assert_eq!(
                feature(&report, "Pad").outcome,
                ObjectOutcome::Parametric,
                "{:?}",
                report.features
            );
            assert_eq!(feature(&report, "Gear").outcome, ObjectOutcome::Fallback);
        }
        let plate = attributes("Body");
        assert_eq!(plate.appearance.as_deref(), Some(blue.as_str()));
        let face = face_at(&doc, body_of("Body"), 1);
        assert_eq!(
            plate.face_appearances,
            [(face, red.clone())].into_iter().collect(),
            "bodies only: {bodies_only}"
        );
        // The Body ending in a fallback: green, its sixth face blue.
        let gearbox = attributes("Body2");
        assert_eq!(gearbox.appearance.as_deref(), Some(green.as_str()));
        let face = face_at(&doc, body_of("Body2"), 5);
        assert_eq!(
            gearbox.face_appearances,
            [(face, blue.clone())].into_iter().collect(),
            "bodies only: {bodies_only}"
        );
        // The report says what each body got.
        let row = report.bodies.iter().find(|b| b.object == "Body").unwrap();
        assert_eq!(row.color, Some([0.0, 0.0, 1.0]));
        assert_eq!(row.appearance.as_deref(), Some(blue.as_str()));
        assert_eq!(row.face_appearances, 1);
        let row = report.bodies.iter().find(|b| b.object == "Plain").unwrap();
        assert_eq!((row.color, row.appearance.as_deref()), (None, None));
        assert!(report.text().contains("1 faces of their own color"));
        // Still one undo step.
        assert_eq!(doc.undo_depth(), 1);
    }
}

#[test]
fn fillets_of_all_edges_and_merged_edges_follow_a_sketch_edit() {
    use mitcad_model::{Curve3, EdgeName};
    // A Body: a sketch whose bottom side is two lines along one line (FreeCAD
    // refines the pad's faces into one; Mitcad keeps two), with a named
    // DistanceX on the second; a pad; a fillet of the pad's merged top
    // edge along that side (its Edge3); a fillet of every edge.
    let sketch = format!(
        "{}{}",
        geometry(&[
            segment([0.0, 0.0], [20.0, 0.0], false),
            segment([20.0, 0.0], [40.0, 0.0], false),
            segment([40.0, 0.0], [40.0, 30.0], false),
            segment([40.0, 30.0], [0.0, 30.0], false),
            segment([0.0, 30.0], [0.0, 0.0], false),
        ]),
        constraints(&[
            constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
            constrain(1, 0.0, &[(1, 2), (2, 1)], "", true),
            constrain(1, 0.0, &[(2, 2), (3, 1)], "", true),
            constrain(1, 0.0, &[(3, 2), (4, 1)], "", true),
            constrain(1, 0.0, &[(4, 2), (0, 1)], "", true),
            constrain(7, 20.0, &[(1, 0)], "Width", true),
        ])
    );
    let xml = document(&[
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &["Sketch", "Pad", "Round", "RoundAll"]
                ),
                link("Tip", "RoundAll")
            ),
        ),
        ("Sketcher::SketchObject", "Sketch", sketch),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                enumeration("Type", 0),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::Fillet",
            "Round",
            format!(
                "{}{}{}",
                link_sub("Base", "Pad", &["Edge3"]),
                float("Radius", 2.0),
                shape("Round.brp")
            ),
        ),
        (
            "PartDesign::Fillet",
            "RoundAll",
            format!(
                "{}{}{}{}",
                link_sub("Base", "Round", &["Edge1"]),
                flag("UseAllEdges", true),
                float("Radius", 1.0),
                shape("RoundAll.brp")
            ),
        ),
    ]);
    let file = || {
        fcstd(
            &xml,
            None,
            &[
                ("Body.brp", b"30 body"),
                ("Pad.brp", b"7 pad"),
                ("Round.brp", b"9 round"),
                ("RoundAll.brp", b"30 all"),
            ],
        )
    };

    // A first import gives Mitcad's names: the pad's top face and the side
    // faces of the two bottom lines.
    let (doc, report) = import_with(file(), Vec::new(), MockKernel::default(), false);
    let pad = feature(&report, "Pad").features[0].clone();
    let def = sketch_def(&doc, &report, "Sketch");
    let entities = def["entities"].as_array().unwrap();
    let at = |id: &serde_json::Value| -> [f64; 2] {
        let e = entities.iter().find(|e| e["id"] == *id).unwrap();
        [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
    };
    let mut bottom: Vec<(f64, String)> = entities
        .iter()
        .filter(|e| e["type"] == "line")
        .filter(|e| at(&e["start"])[1].abs() < 1e-6 && at(&e["end"])[1].abs() < 1e-6)
        .map(|e| {
            (
                at(&e["start"])[0] + at(&e["end"])[0],
                e["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    bottom.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert_eq!(bottom.len(), 2, "{def}");
    let body: mitcad_model::BodyUid = item(&report, "Body").bodies[0].parse().unwrap();
    let faces: Vec<String> = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    let top = faces
        .iter()
        .find(|f| f.starts_with(&format!("{pad}:end(")))
        .cloned()
        .unwrap_or_else(|| panic!("no top face in {faces:?}"));
    let edge = |curve: &str| {
        let prefix = format!("{pad}:side({curve}");
        let side = faces
            .iter()
            .find(|f| f.starts_with(&format!("{prefix}[")) || **f == format!("{prefix})"))
            .unwrap_or_else(|| panic!("no side face {prefix} in {faces:?}"));
        EdgeName::new(side.parse().unwrap(), top.parse().unwrap()).to_string()
    };
    let (edge_a, edge_b) = (edge(&bottom[0].1), edge(&bottom[1].1));
    // FreeCAD's Edge3 of the pad's stored shape.
    let (stored, _) = MockKernel::default()
        .import_brep(FeatureUid(0), b"7 pad", 0)
        .unwrap();
    let (x, y) = &stored.edges[2];
    let stored_edge = EdgeName::new(x.clone(), y.clone()).to_string();

    // Geometry: FreeCAD's edge runs along the whole side, Mitcad's two
    // edges each along a half; every other edge is elsewhere.
    let kernel = MockKernel::default();
    kernel.curves.borrow_mut().push(Curve3::Line {
        start: [500.0, 500.0, 500.0],
        end: [501.0, 500.0, 500.0],
    });
    let line = |from: f64, to: f64| Curve3::Line {
        start: [from, 0.0, 10.0],
        end: [to, 0.0, 10.0],
    };
    kernel.named_curves.borrow_mut().extend([
        (stored_edge, line(0.0, 40.0)),
        (edge_a.clone(), line(0.0, 20.0)),
        (edge_b.clone(), line(20.0, 40.0)),
    ]);
    let (mut doc, report) = import_with(file(), Vec::new(), kernel, false);

    // The merged edge: both of Mitcad's edges, by the faces they lie
    // between.
    let round = feature(&report, "Round");
    assert_eq!(round.outcome, ObjectOutcome::Parametric, "{round:?}");
    let def = def_of(&doc, &round.features[0]);
    let mut edges: Vec<&str> = def["edges"]
        .as_array()
        .unwrap_or_else(|| panic!("{def}"))
        .iter()
        .map(|e| e.as_str().unwrap())
        .collect();
    edges.sort_unstable();
    let mut expected = [edge_a.as_str(), edge_b.as_str()];
    expected.sort_unstable();
    assert_eq!(edges, expected, "{def}");
    // Every edge: a whole-body set, not a list.
    let all = feature(&report, "RoundAll");
    assert_eq!(all.outcome, ObjectOutcome::Parametric, "{all:?}");
    let def = def_of(&doc, &all.features[0]);
    assert_eq!(def["sets"][0]["all_edges"], true, "{def}");
    assert!(def["sets"][0].get("edges").is_none(), "{def}");
    assert!(def.get("edges").is_none(), "{def}");

    // A sketch dimension changed afterwards: both fillets recompute on
    // the same edges with no error.
    assert!(
        report.parameters.iter().any(|p| p.name == "Width"),
        "{:?}",
        report.parameters
    );
    doc.set_parameter_expression("Width", "25 mm", None)
        .unwrap();
    let width = doc.parameters().find("Width").unwrap();
    assert_eq!(doc.parameters().value(width), Some(25.0));
    let round_uid: FeatureUid = round.features[0].parse().unwrap();
    for f in [round, all] {
        let uid: FeatureUid = f.features[0].parse().unwrap();
        assert!(
            doc.status(uid).and_then(|s| s.error()).is_none(),
            "{}: {:?}",
            f.label,
            doc.status(uid)
        );
    }
    let body: mitcad_model::BodyUid = item(&report, "Body").bodies[0].parse().unwrap();
    let shape = doc.body_shape(body).unwrap();
    let rounded: Vec<String> = shape
        .faces
        .iter()
        .map(ToString::to_string)
        .filter(|f| f.starts_with(&format!("{round_uid}:fillet(")))
        .collect();
    assert_eq!(rounded.len(), 2, "{rounded:?}");
    for edge in [&edge_a, &edge_b] {
        assert!(
            rounded.contains(&format!("{round_uid}:fillet({edge})")),
            "{edge}: {rounded:?}"
        );
    }
    assert!(
        shape.history.starts_with("fillet(fillet("),
        "{}",
        shape.history
    );
}

/// A sketch point (`Part::GeomPoint`).
fn sketch_point(at: [f64; 2], construction: bool) -> String {
    format!(
        "<Geometry type=\"Part::GeomPoint\"><GeomPoint X=\"{}\" Y=\"{}\" Z=\"0\"/><Construction value=\"{}\"/></Geometry>",
        at[0],
        at[1],
        u8::from(construction)
    )
}

// Binders and external geometry on sketches (mitcad#952).

/// An `App::PropertyXLink` with a sub-element path.
fn xlink_sub(name: &str, target: &str, sub: &str) -> String {
    prop(
        name,
        "App::PropertyXLink",
        &format!("<XLink file=\"\" stamp=\"\" name=\"{target}\" sub=\"{sub}\"/>"),
    )
}

/// An `App::PropertyXLinkSubList` of (object, sub-element path).
fn xlink_list(name: &str, targets: &[(&str, &str)]) -> String {
    let items: String = targets
        .iter()
        .map(|(t, sub)| format!("<XLink file=\"\" stamp=\"\" name=\"{t}\" sub=\"{sub}\"/>"))
        .collect();
    prop(
        name,
        "App::PropertyXLinkSubList",
        &format!(
            "<XLinkSubList count=\"{}\">{items}</XLinkSubList>",
            targets.len()
        ),
    )
}

/// A sketch's `ExternalGeometry`: (object, element) each.
fn external_links(links: &[(&str, &str)]) -> String {
    let items: String = links
        .iter()
        .map(|(o, sub)| format!("<Link obj=\"{o}\" sub=\"{sub}\"/>"))
        .collect();
    prop(
        "ExternalGeometry",
        "App::PropertyLinkSubList",
        &format!(
            "<LinkSubList count=\"{}\">{items}</LinkSubList>",
            links.len()
        ),
    )
}

/// A sketch's copy of its external geometry (1.0): the H and V axes, then
/// one geometry per link.
fn external_copy(items: &[String]) -> String {
    let axis = |x: f64, y: f64| {
        format!(
            "<Geometry type=\"Part::GeomLineSegment\"><LineSegment StartX=\"0\" StartY=\"0\" StartZ=\"0\" EndX=\"{x}\" EndY=\"{y}\" EndZ=\"0\"/><Construction value=\"1\"/></Geometry>"
        )
    };
    prop(
        "ExternalGeo",
        "Part::PropertyGeometryList",
        &format!(
            "<GeometryList count=\"{}\">{}{}{}</GeometryList>",
            items.len() + 2,
            axis(1.0, 0.0),
            axis(0.0, 1.0),
            items.concat()
        ),
    )
}

/// The name of a mock stored shape's edge (`"<faces> <name>"` data).
fn stored_edge_name(data: &[u8], index: usize) -> String {
    let (stored, _) = MockKernel::default()
        .import_brep(FeatureUid(0), data, 0)
        .unwrap();
    let (a, b) = &stored.edges[index];
    mitcad_model::EdgeName::new(a.clone(), b.clone()).to_string()
}

/// A Body: a 40 × 30 rectangle sketch on XY (with its stored shape), a
/// pad, a binder of the sketch whose `Context` names the Body (as FreeCAD
/// writes it), and a sketch 10 mm up whose external geometry is the
/// binder's first edge (the rectangle's bottom line), the sketch's second
/// edge (its right side) and the sketch's first vertex (its far corner);
/// a line of its own starts on the binder's edge and ends on it.
fn binder_document() -> FcstdFile {
    binder_document_with("Sketch")
}

fn binder_document_with(second: &str) -> FcstdFile {
    binder_document_variant(second, 0)
}

// Modes: complete, unused, failed consumer, complete plus failed consumer,
// complete plus an unrecognised geometric use.
fn binder_document_variant(second: &str, mode: u8) -> FcstdFile {
    let side = format!(
        "{}{}{}{}{}",
        placement([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 0.0),
        external_links(&[
            ("Binder", "Edge1"),
            (second, "Edge2"),
            ("Sketch", "Vertex1")
        ]),
        external_copy(&[
            segment([0.0, 0.0], [40.0, 0.0], true),
            segment([40.0, 0.0], [40.0, 30.0], true),
            sketch_point([40.0, 30.0], true),
        ]),
        if mode == 2 {
            String::new()
        } else {
            geometry(&[segment([0.0, 0.0], [20.0, 0.0], false)])
        },
        constraints(&[
            constrain(1, 0.0, &[(0, 1), (-3, 1)], "", true),
            constrain(13, 0.0, &[(0, 2), (-3, 0)], "", true),
        ])
    );
    let mut objects = vec![
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &["Sketch", "Pad", "Binder", "Side"]
                ),
                link("Tip", "Pad")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            format!(
                "{}{}",
                rectangle_sketch(0.0, 0.0, 40.0, 30.0),
                shape("Sketch.brp")
            ),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                enumeration("Type", 0),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::SubShapeBinder",
            "Binder",
            format!(
                "{}{}{}",
                xlink_sub("Context", "Body", "Binder."),
                xlink_list("Support", &[("Sketch", "")]),
                shape("Binder.brp")
            ),
        ),
    ];
    if mode != 1 {
        objects.push(("Sketcher::SketchObject", "Side", side));
    }
    if mode == 3 {
        objects.push((
            "Sketcher::SketchObject",
            "Lost",
            external_links(&[("Binder", "Edge1")]),
        ));
    }
    if mode == 4 {
        objects.push((
            "PartDesign::Boolean",
            "LostGroup",
            links("Group", "App::PropertyLinkList", &["Binder"]),
        ));
    }
    let xml = document(&objects);
    fcstd(
        &xml,
        None,
        &[
            ("Body.brp", b"6 body"),
            ("Pad.brp", b"6 pad"),
            ("Sketch.brp", b"4 sketch"),
            ("Binder.brp", b"4 binder"),
        ],
    )
}

/// The mock kernel of [`binder_document`]: the stored shapes' first edge
/// is the rectangle's bottom line, the second its right side (the sketch's
/// and the binder's alike), the first vertex its far corner.
fn binder_kernel() -> MockKernel {
    use mitcad_model::Curve3;
    let kernel = MockKernel::default();
    kernel.named_curves.borrow_mut().extend([
        (
            stored_edge_name(b"4 binder", 0),
            Curve3::Line {
                start: [0.0, 0.0, 0.0],
                end: [40.0, 0.0, 0.0],
            },
        ),
        (
            stored_edge_name(b"4 binder", 1),
            Curve3::Line {
                start: [40.0, 0.0, 0.0],
                end: [40.0, 30.0, 0.0],
            },
        ),
    ]);
    kernel
        .vertices
        .borrow_mut()
        .push(("corner".to_owned(), [40.0, 30.0, 0.0]));
    kernel
}

fn carried_binder_info(report: &FcstdReport, name: &str) {
    use mitcad_model::notice::NoticeLevel;
    let binder = item(report, name);
    assert_eq!(binder.outcome, ObjectOutcome::Included, "{binder:?}");
    assert_eq!(feature(report, name).outcome, ObjectOutcome::Included);
    assert!(
        report.notices().iter().any(|notice| {
            notice.level == NoticeLevel::Info
                && notice.message.starts_with(&format!("{}: ", binder.label))
                && notice.message.contains("sketch")
                && notice.message.contains("carried")
        }),
        "{:?}",
        report.notices()
    );
}

fn lost_binder_warning(report: &FcstdReport, name: &str) {
    use mitcad_model::notice::NoticeLevel;
    let binder = item(report, name);
    assert_eq!(binder.outcome, ObjectOutcome::Skipped, "{binder:?}");
    assert_eq!(feature(report, name).outcome, ObjectOutcome::Skipped);
    assert!(
        report.notices().iter().any(|notice| {
            notice.level == NoticeLevel::Warning && notice.message.contains("skipped")
        }),
        "{:?}",
        report.notices()
    );
    assert!(!report.notices().iter().any(|notice| {
        notice.level == NoticeLevel::Info
            && notice.message.starts_with(&format!("{}: ", binder.label))
    }));
}

#[test]
fn a_carried_binder_is_named_information_without_a_skip_warning() {
    use mitcad_model::notice::NoticeLevel;
    for kind in ["PartDesign::ShapeBinder", "PartDesign::SubShapeBinder"] {
        let mut file = binder_document();
        file.document
            .objects
            .iter_mut()
            .find(|o| o.name == "Binder")
            .unwrap()
            .type_name = kind.to_owned();
        // This positive fixture compares all four stored source edges.
        // Other binder fixtures deliberately supply only the used edges.
        let kernel = binder_kernel();
        kernel.named_curves.borrow_mut().extend([
            (
                stored_edge_name(b"4 sketch", 2),
                mitcad_model::Curve3::Line {
                    start: [40.0, 30.0, 0.0],
                    end: [0.0, 30.0, 0.0],
                },
            ),
            (
                stored_edge_name(b"4 sketch", 3),
                mitcad_model::Curve3::Line {
                    start: [0.0, 30.0, 0.0],
                    end: [0.0, 0.0, 0.0],
                },
            ),
        ]);
        let (doc, report) = import_with(file, Vec::new(), kernel, false);
        let source = report
            .sketches
            .iter()
            .find(|s| s.object == "Sketch")
            .unwrap();
        assert_eq!(source.outcome, ObjectOutcome::Parametric, "{source:?}");
        assert!(
            source.shape.as_ref().is_some_and(|shape| shape.pass),
            "{source:?}"
        );
        carried_binder_info(&report, "Binder");
        assert_eq!(report.items.len(), 5);
        assert_eq!(
            report
                .features
                .iter()
                .filter(|f| f.object == "Binder")
                .count(),
            1
        );
        assert_eq!(report.counts().get(&ObjectOutcome::Skipped), None);
        assert!(
            report
                .notices()
                .iter()
                .all(|notice| notice.level == NoticeLevel::Info),
            "{:?}",
            report.notices()
        );
        let side = sketch_def(&doc, &report, "Side");
        assert_eq!(side["projections"].as_array().unwrap().len(), 3);
    }
}

#[test]
fn an_unused_binder_or_one_with_a_failed_consumer_keeps_its_warning() {
    for mode in 1..5 {
        let file = binder_document_variant("Sketch", mode);
        let (doc, report) = import_with(file, Vec::new(), binder_kernel(), false);
        if mode == 3 {
            // The second consumer is not imported, even though the first
            // one keeps all its actual linked projections.
            assert_eq!(
                sketch_def(&doc, &report, "Side")["projections"]
                    .as_array()
                    .unwrap()
                    .len(),
                3
            );
        }
        lost_binder_warning(&report, "Binder");
    }
}

#[test]
fn external_geometry_of_a_binder_and_a_sketch_projects_the_sketch_s_entities() {
    // (mitcad#952, mitcad#904) The binder's edge is the rectangle's bottom
    // line: a linked projection of the sketch's curve; the sketch's own
    // edge and vertex likewise of its curve and point; none fixed in place.
    let (doc, report) = import_with(binder_document(), Vec::new(), binder_kernel(), false);
    let side = report.sketches.iter().find(|s| s.object == "Side").unwrap();
    assert_eq!(side.outcome, ObjectOutcome::Parametric, "{side:?}");
    assert!(side.dropped.is_empty(), "{side:?}");
    let sketch = report
        .sketches
        .iter()
        .find(|s| s.object == "Sketch")
        .unwrap();
    let sketch_uid = sketch.feature.clone().unwrap();
    let source = sketch_def(&doc, &report, "Sketch");
    let entities = source["entities"].as_array().unwrap();
    let at = |id: &serde_json::Value| -> [f64; 2] {
        let e = entities.iter().find(|e| e["id"] == *id).unwrap();
        [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
    };
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) <= 1e-6;
    let line = |a: [f64; 2], b: [f64; 2]| {
        entities
            .iter()
            .find(|e| {
                e["type"] == "line"
                    && (near(at(&e["start"]), a) && near(at(&e["end"]), b)
                        || near(at(&e["start"]), b) && near(at(&e["end"]), a))
            })
            .unwrap_or_else(|| panic!("no line {a:?}-{b:?} in {source}"))["id"]
            .clone()
    };
    let bottom = line([0.0, 0.0], [40.0, 0.0]);
    let right = line([40.0, 0.0], [40.0, 30.0]);
    let corner = entities
        .iter()
        .find(|e| e["type"] == "point" && near(at(&e["id"]), [40.0, 30.0]))
        .unwrap_or_else(|| panic!("no corner in {source}"))["id"]
        .clone();
    let def = sketch_def(&doc, &report, "Side");
    let projections = def["projections"].as_array().unwrap();
    assert_eq!(projections.len(), 3, "{def}");
    assert_eq!(
        projections[0]["source"],
        json!({"sketch": sketch_uid, "curve": bottom}),
        "{def}"
    );
    assert_eq!(
        projections[1]["source"],
        json!({"sketch": sketch_uid, "curve": right}),
        "{def}"
    );
    assert_eq!(
        projections[2]["source"],
        json!({"sketch": sketch_uid, "point": corner}),
        "{def}"
    );
    assert!(projections.iter().all(|p| p.get("body").is_none()), "{def}");
    // The constraints on the binder's edge are on the projected line.
    let own = def["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "line" && e["reference"].is_null())
        .unwrap();
    let first = projections[0]["entities"].as_array().unwrap();
    assert!(first.contains(&own["start"]), "{def}");
    // The sketch evaluates with them.
    let uid = feature_uid(side.feature.as_deref().unwrap());
    assert!(
        doc.status(uid).and_then(|s| s.error()).is_none(),
        "{:?}",
        doc.status(uid)
    );
}

#[test]
fn external_geometry_on_a_pad_s_edge_follows_the_pad_s_length() {
    use mitcad_model::{Curve3, EdgeName};
    // (mitcad#952) A sketch on XZ (FreeCAD's sketch y is +Z) projects the
    // pad's top edge above the profile's bottom line (FreeCAD's Edge3 of
    // the pad): linked to Mitcad's edge, it moves up when the pad gets
    // longer.
    let side = format!(
        "{}{}{}{}{}",
        placement([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0),
        external_links(&[("Pad", "Edge3")]),
        external_copy(&[segment([0.0, 10.0], [40.0, 10.0], true)]),
        geometry(&[segment([0.0, 10.0], [20.0, 10.0], false)]),
        constraints(&[
            constrain(1, 0.0, &[(0, 1), (-3, 1)], "", true),
            constrain(13, 0.0, &[(0, 2), (-3, 0)], "", true),
        ])
    );
    let xml = document(&[
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad", "Side"]),
                link("Tip", "Pad")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            rectangle_sketch(0.0, 0.0, 40.0, 30.0),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                enumeration("Type", 0),
                shape("Pad.brp")
            ),
        ),
        ("Sketcher::SketchObject", "Side", side),
    ]);
    let file = || {
        fcstd(
            &xml,
            None,
            &[("Body.brp", b"6 body"), ("Pad.brp", b"6 pad")],
        )
    };

    // A first import gives Mitcad's names: the pad's top face and the side
    // face of the profile's bottom line, the edge between them.
    let (doc, report) = import_with(file(), Vec::new(), MockKernel::default(), false);
    let pad = feature(&report, "Pad").features[0].clone();
    let def = sketch_def(&doc, &report, "Sketch");
    let entities = def["entities"].as_array().unwrap();
    let at = |id: &serde_json::Value| -> [f64; 2] {
        let e = entities.iter().find(|e| e["id"] == *id).unwrap();
        [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
    };
    let bottom = entities
        .iter()
        .find(|e| {
            e["type"] == "line" && at(&e["start"])[1].abs() < 1e-6 && at(&e["end"])[1].abs() < 1e-6
        })
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let body: mitcad_model::BodyUid = item(&report, "Body").bodies[0].parse().unwrap();
    let faces: Vec<String> = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    let top = faces
        .iter()
        .find(|f| f.starts_with(&format!("{pad}:end(")))
        .unwrap_or_else(|| panic!("no top face in {faces:?}"));
    let prefix = format!("{pad}:side({bottom}");
    let side_face = faces
        .iter()
        .find(|f| f.starts_with(&format!("{prefix}[")) || **f == format!("{prefix})"))
        .unwrap_or_else(|| panic!("no side face {prefix} in {faces:?}"));
    let edge = EdgeName::new(side_face.parse().unwrap(), top.parse().unwrap()).to_string();

    // Geometry: FreeCAD's Edge3 and Mitcad's edge are the top edge above
    // the bottom line; every other edge is elsewhere.
    let kernel = MockKernel::default();
    kernel.curves.borrow_mut().push(Curve3::Line {
        start: [500.0, 500.0, 500.0],
        end: [501.0, 500.0, 500.0],
    });
    let top_edge = |z: f64| Curve3::Line {
        start: [0.0, 0.0, z],
        end: [40.0, 0.0, z],
    };
    kernel.named_curves.borrow_mut().extend([
        (stored_edge_name(b"6 pad", 2), top_edge(10.0)),
        (edge.clone(), top_edge(10.0)),
    ]);
    let (mut doc, report) = import_with(file(), Vec::new(), kernel, false);
    let s = report.sketches.iter().find(|s| s.object == "Side").unwrap();
    assert_eq!(s.outcome, ObjectOutcome::Parametric, "{s:?}");
    assert!(s.dropped.is_empty(), "{s:?}");
    let def = sketch_def(&doc, &report, "Side");
    let projection = def["projections"][0].clone();
    assert_eq!(projection["source"], edge, "{def}");
    assert_eq!(projection["body"], body.to_string(), "{def}");

    // The pad 15 mm long: its top edge (as the kernel then gives it) and
    // the projection with it.
    let pad_def = def_of(&doc, &feature(&report, "Pad").features[0]);
    let length = pad_def["extent"]["distance"].as_str().unwrap().to_owned();
    doc.kernel()
        .named_curves
        .borrow_mut()
        .insert(edge.clone(), top_edge(15.0));
    doc.set_parameter_expression(&length, "15 mm", None)
        .unwrap();
    let uid = feature_uid(s.feature.as_deref().unwrap());
    assert!(
        doc.status(uid).and_then(|st| st.error()).is_none(),
        "{:?}",
        doc.status(uid)
    );
    let output = doc.sketch_output(uid).unwrap();
    let projected: u32 = projection["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|e| e.as_str()?.strip_prefix('c')?.parse().ok())
        .unwrap();
    let Some(mitcad_model::sketch::geometry::Curve2::Line { a, b }) = output
        .solved
        .curves
        .get(&mitcad_model::EntityUid(projected))
    else {
        panic!("no projected line c{projected}: {def}");
    };
    for p in [a, b] {
        let z = output.frame.point(*p)[2];
        assert!((z - 15.0).abs() < 1e-9, "{z}: {def}");
    }
}

#[test]
fn external_geometry_on_another_body_s_sketch_is_linked_through_its_occurrence() {
    use mitcad_model::Curve3;
    use std::f64::consts::TAU;
    // (mitcad#952) A Body 50 mm up (a component of its own) has a sketch
    // whose external geometry is the outer of two concentric circles of a
    // sketch in another Body (at the document's top): a linked projection
    // of that circle (not of the inner one), seen through the occurrence.
    let upper = format!(
        "{}{}{}",
        external_links(&[("Sketch", "Edge2")]),
        external_copy(&[round([0.0, 0.0], 20.0)]),
        geometry(&[segment([20.0, 0.0], [30.0, 0.0], false)])
    );
    let xml = document(&[
        (
            "PartDesign::Body",
            "Base",
            format!(
                "{}{}{}",
                shape("Base.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad"]),
                link("Tip", "Pad")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            format!(
                "{}{}",
                geometry(&[round([0.0, 0.0], 10.0), round([0.0, 0.0], 20.0)]),
                shape("Sketch.brp")
            ),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                enumeration("Type", 0),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::Body",
            "Top",
            format!(
                "{}{}{}",
                shape("Top.brp"),
                links("Group", "App::PropertyLinkList", &["Upper"]),
                placement([0.0, 0.0, 50.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        ("Sketcher::SketchObject", "Upper", upper),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Base.brp", b"6 base"),
            ("Pad.brp", b"6 pad"),
            ("Top.brp", b"6 top"),
            ("Sketch.brp", b"3 sketch"),
        ],
    );
    // The sketch's stored edges: its inner circle, then its outer one.
    let circle = |radius: f64| Curve3::Conic {
        center: [0.0, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start: 0.0,
        end: TAU,
        closed: true,
    };
    let kernel = MockKernel::default();
    kernel.named_curves.borrow_mut().extend([
        (stored_edge_name(b"3 sketch", 0), circle(10.0)),
        (stored_edge_name(b"3 sketch", 1), circle(20.0)),
    ]);
    let (doc, report) = import_with(file, Vec::new(), kernel, false);
    let s = report
        .sketches
        .iter()
        .find(|s| s.object == "Upper")
        .unwrap();
    assert_eq!(s.outcome, ObjectOutcome::Parametric, "{s:?}");
    assert!(s.dropped.is_empty(), "{s:?}");
    assert!(s.component.is_some(), "{s:?}");
    let source = report
        .sketches
        .iter()
        .find(|s| s.object == "Sketch")
        .unwrap();
    let source_uid = source.feature.clone().unwrap();
    let solved = doc.sketch_output(feature_uid(&source_uid)).unwrap();
    let outer = solved
        .solved
        .radii
        .iter()
        .find(|(_, r)| (**r - 20.0).abs() < 1e-9)
        .map(|(id, _)| id.0)
        .unwrap();
    let def = sketch_def(&doc, &report, "Upper");
    let projection = &def["projections"][0];
    assert_eq!(
        projection["source"],
        json!({"sketch": source_uid, "curve": format!("c{outer}")}),
        "{def}"
    );
    // Seen from the root's sketch through the Body's occurrence.
    assert!(projection["link"]["target"].is_string(), "{def}");
    assert!(projection["link"].get("source").is_none(), "{def}");
    let uid = feature_uid(s.feature.as_deref().unwrap());
    assert!(
        doc.status(uid).and_then(|st| st.error()).is_none(),
        "{:?}",
        doc.status(uid)
    );
}

// A reported assembly's leftovers (mitcad#955).

/// An arc of a circle from `start` to `end` (radians, counter-clockwise).
fn arc(center: [f64; 2], radius: f64, start: f64, end: f64) -> String {
    format!(
        "<Geometry type=\"Part::GeomArcOfCircle\"><ArcOfCircle CenterX=\"{}\" CenterY=\"{}\" CenterZ=\"0\" NormalX=\"0\" NormalY=\"0\" NormalZ=\"1\" AngleXU=\"0\" Radius=\"{radius}\" StartAngle=\"{start}\" EndAngle=\"{end}\"/><Construction value=\"0\"/></Geometry>",
        center[0], center[1]
    )
}

#[test]
fn distances_between_circles_arcs_lines_and_points_are_dimensions() {
    use std::f64::consts::PI;
    // A circle of radius 5 at the origin; a circle of radius 3 outside it
    // (a gap of 12); an arc of radius 2 inside it (a gap of 2 to the
    // outer circle); a line 5 below it; a point 3 above it; a line across
    // it 4 from its centre (1 inside); a point inside it (2 from it).
    let profile = format!(
        "{}{}",
        geometry(&[
            round([0.0, 0.0], 5.0),
            round([20.0, 0.0], 3.0),
            arc([1.0, 0.0], 2.0, 0.0, PI),
            segment([-10.0, -10.0], [10.0, -10.0], false),
            sketch_point([0.0, 8.0], false),
            segment([-10.0, 4.0], [10.0, 4.0], false),
            sketch_point([3.0, 0.0], false),
        ]),
        constraints(&[
            constrain(6, 12.0, &[(0, 0), (1, 0)], "gap", true),
            constrain(6, 2.0, &[(0, 0), (2, 0)], "", true),
            constrain(6, 5.0, &[(3, 0), (0, 0)], "", true),
            constrain(6, 3.0, &[(4, 1), (0, 0)], "", true),
            constrain(6, 1.0, &[(0, 0), (5, 0)], "", true),
            constrain(6, 2.0, &[(0, 0), (6, 1)], "", false),
        ])
    );
    let xml = document(&[("Sketcher::SketchObject", "Profile", profile)]);
    let (doc, report) = import_with(
        fcstd(&xml, None, &[]),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    let s = &report.sketches[0];
    assert_eq!(s.outcome, ObjectOutcome::Parametric, "{s:?}");
    assert!(s.dropped.is_empty(), "{s:?}");
    assert!(s.error < 1e-9, "{s:?}");
    let def = sketch_def(&doc, &report, "Profile");
    let dims: Vec<&str> = def["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        dims,
        [
            "concentric_distance",
            "concentric_distance",
            "tangent_distance",
            "concentric_distance",
            "concentric_distance",
            "concentric_distance",
        ],
        "{def}"
    );
    // The reference distance stays driven, the named one keeps its name.
    assert_eq!(def["dimensions"][5]["driven"], true, "{def}");
    assert_eq!(s.dimension_sources[0].name, "gap");
    // Each helper is a construction circle: one about the first circle
    // touching the second, one about the arc touching the circle from
    // inside, one through each point, one touching the line across.
    let entities = def["entities"].as_array().unwrap();
    let helpers = entities
        .iter()
        .filter(|e| e["type"] == "circle" && e["construction"] == true)
        .count();
    assert_eq!(helpers, 5, "{def}");
    let kinds: Vec<&str> = def["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds.iter().filter(|k| **k == "tangent").count(),
        3,
        "{def}"
    );
    assert_eq!(
        kinds.iter().filter(|k| **k == "coincident").count(),
        2,
        "{def}"
    );
    // It solves where FreeCAD left it.
    let uid = s.feature.as_deref().unwrap();
    let FeatureDef::Sketch(sketch) = &doc.feature(feature_uid(uid)).unwrap().def else {
        panic!("{uid} is not a sketch");
    };
    let params = doc.parameters();
    sketch
        .solve_with(
            &mut |id| {
                params
                    .value(id)
                    .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
            },
            &|id| params.name(id),
        )
        .unwrap_or_else(|e| panic!("{uid} does not solve: {}", e.message));

    // A distance the geometry does not hold either way is left out with
    // both readings.
    let profile = format!(
        "{}{}",
        geometry(&[round([0.0, 0.0], 5.0), round([20.0, 0.0], 3.0)]),
        constraints(&[constrain(6, 7.0, &[(0, 0), (1, 0)], "", true)])
    );
    let xml = document(&[("Sketcher::SketchObject", "Profile", profile)]);
    let (_, report) = import_with(
        fcstd(&xml, None, &[]),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    let s = &report.sketches[0];
    assert_eq!(s.outcome, ObjectOutcome::Partial, "{s:?}");
    assert!(
        s.dropped[0].contains("12.000000 outside the circle"),
        "{:?}",
        s.dropped
    );
}

#[test]
fn a_revolution_over_a_full_turn_and_a_symmetric_pocket_up_to_a_face() {
    // A block; a revolution of 100° and 280° (FreeCAD turns the profile
    // back by 280° and revolves by 380°, which OCCT takes as 20°: from
    // 80° to 100°); a pocket of a slot at z = 5 up to a sketch's plane at
    // z = 8, symmetric (FreeCAD mirrors that side: 3 mm down too).
    let xml = document(&[
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &[
                        "Block",
                        "BlockPad",
                        "RingSketch",
                        "Ring",
                        "Slot",
                        "Level",
                        "Cut"
                    ]
                ),
                link("Tip", "Cut")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Block",
            rectangle_sketch(0.0, 0.0, 20.0, 10.0),
        ),
        (
            "PartDesign::Pad",
            "BlockPad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Block", &[]),
                float("Length", 10.0),
                shape("BlockPad.brp")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "RingSketch",
            rectangle_sketch(12.0, 0.0, 2.0, 2.0),
        ),
        (
            "PartDesign::Revolution",
            "Ring",
            format!(
                "{}{}{}{}{}{}{}",
                link_sub("Profile", "RingSketch", &[]),
                link_sub("ReferenceAxis", "RingSketch", &["V_Axis"]),
                link("BaseFeature", "BlockPad"),
                prop("Angle", "App::PropertyAngle", "<Float value=\"100\"/>"),
                prop("Angle2", "App::PropertyAngle", "<Float value=\"280\"/>"),
                enumeration("Type", 4),
                shape("Ring.brp")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Slot",
            format!(
                "{}{}",
                placement([0.0, 0.0, 5.0], [0.0, 0.0, 1.0], 0.0),
                rectangle_sketch(5.0, 2.0, 4.0, 4.0)
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Level",
            format!(
                "{}{}",
                placement([0.0, 0.0, 8.0], [0.0, 0.0, 1.0], 0.0),
                geometry(&[segment([0.0, 0.0], [5.0, 0.0], false)])
            ),
        ),
        (
            "PartDesign::Pocket",
            "Cut",
            format!(
                "{}{}{}{}{}{}",
                link_sub("Profile", "Slot", &[]),
                link("BaseFeature", "Ring"),
                flag("Midplane", true),
                enumeration("Type", 3),
                link_sub("UpToFace", "Level", &[]),
                shape("Cut.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Body.brp", b"14 body"),
            ("BlockPad.brp", b"6 block"),
            ("Ring.brp", b"10 ring"),
            ("Cut.brp", b"14 cut"),
        ],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    for name in ["Ring", "Cut"] {
        assert_eq!(
            feature(&report, name).outcome,
            ObjectOutcome::Parametric,
            "{name}: {:?}",
            feature(&report, name)
        );
    }
    // The revolution from 80° to 100°: side two ends 80° past the profile.
    let def = &defs_of(&doc, &report, "Ring")[0];
    assert_eq!(def["extent"]["type"], "two_sides", "{def}");
    let angle = |key: &str| {
        let v = &def["extent"][key];
        v.as_f64().or_else(|| value_of(&doc, v)).unwrap()
    };
    assert!(
        (angle("angle1") - 100f64.to_radians()).abs() < 1e-12,
        "{def}"
    );
    assert!(
        (angle("angle2") + 80f64.to_radians()).abs() < 1e-12,
        "{def}"
    );
    // The symmetric pocket: up to the plane, and as far the other way.
    let def = &defs_of(&doc, &report, "Cut")[0];
    let extent = &def["extent"];
    assert_eq!(extent["type"], "two_sides", "{def}");
    assert_eq!(extent["side1"]["type"], "to_object", "{def}");
    assert_eq!(extent["side1"]["object"]["type"], "plane", "{def}");
    assert_eq!(extent["side2"]["type"], "distance", "{def}");
    let side2 = &extent["side2"]["distance"];
    assert!(
        (side2.as_f64().or_else(|| value_of(&doc, side2)).unwrap() - 3.0).abs() < 1e-9,
        "{def}"
    );
}

#[test]
fn an_extent_up_to_another_component_s_face_is_read_through_its_occurrence() {
    // A Body 50 mm up (a component of its own) pads its sketch down to the
    // top of another Body's pad (at the document's top): the face is read
    // in its component through the two occurrences.
    let xml = document(&[
        (
            "PartDesign::Body",
            "Base",
            format!(
                "{}{}{}",
                shape("Base.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad"]),
                link("Tip", "Pad")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            rectangle_sketch(0.0, 0.0, 40.0, 30.0),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::Body",
            "Top",
            format!(
                "{}{}{}{}",
                shape("Top.brp"),
                links("Group", "App::PropertyLinkList", &["Upper", "Reach"]),
                link("Tip", "Reach"),
                placement([0.0, 0.0, 50.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Upper",
            rectangle_sketch(5.0, 5.0, 10.0, 10.0),
        ),
        (
            "PartDesign::Pad",
            "Reach",
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Upper", &[]),
                enumeration("Type", 3),
                link_sub("UpToFace", "Pad", &["Face2"]),
                shape("Reach.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Base.brp", b"6 base"),
            ("Pad.brp", b"6 pad"),
            ("Top.brp", b"6 top"),
            ("Reach.brp", b"6 reach"),
        ],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let reach = feature(&report, "Reach");
    assert_eq!(reach.outcome, ObjectOutcome::Parametric, "{reach:?}");
    let def = &defs_of(&doc, &report, "Reach")[0];
    let object = &def["extent"]["object"];
    assert_eq!(object["type"], "face", "{def}");
    let body = object["body"].as_str().unwrap();
    // The pad's body, of the other component, linked.
    let link = &def["object_links"][body];
    assert!(link.is_object(), "{def}");
    assert!(link["target"].is_string(), "{def}");
    assert!(link.get("source").is_none(), "{def}");
}

#[test]
fn external_geometry_whose_link_is_missing_is_fixed_from_its_copy() {
    // FreeCAD keeps a copy of external geometry whose source is gone (no
    // link in `ExternalGeometry`): fixed in place from the copy, and the
    // constraint on it kept.
    let profile = format!(
        "{}{}{}",
        external_copy(&[segment([0.0, 0.0], [40.0, 0.0], true)]),
        geometry(&[segment([10.0, 0.0], [10.0, 20.0], false)]),
        constraints(&[constrain(13, 0.0, &[(0, 1), (-3, 0)], "", true)])
    );
    let xml = document(&[("Sketcher::SketchObject", "Profile", profile)]);
    let (doc, report) = import_with(
        fcstd(&xml, None, &[]),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    let s = &report.sketches[0];
    assert_eq!(s.outcome, ObjectOutcome::Partial, "{s:?}");
    assert_eq!(
        s.dropped,
        ["external geometry 0: fixed in place (its link is missing in the file)"],
        "{s:?}"
    );
    let def = sketch_def(&doc, &report, "Profile");
    let kinds: Vec<&str> = def["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["coincident"], "{def}");
}

#[test]
fn a_join_to_a_stale_external_copy_freecad_does_not_meet_is_left_out() {
    // (mitcad#1194) The copy of external geometry whose link is gone lies
    // 500 mm from where the sketch's own line is, though a Coincident joins
    // the line's start to the copy's end: FreeCAD's solver kept its
    // geometry. Joining the points moved the sketch, which was then not
    // imported; the join is left out and the line stays where FreeCAD has
    // it.
    let profile = format!(
        "{}{}{}",
        external_copy(&[segment([0.0, 0.0], [40.0, 0.0], true)]),
        geometry(&[segment([540.0, 0.0], [540.0, 20.0], false)]),
        constraints(&[constrain(1, 0.0, &[(0, 1), (-3, 2)], "", true)])
    );
    let xml = document(&[("Sketcher::SketchObject", "Profile", profile)]);
    let (doc, report) = import_with(
        fcstd(&xml, None, &[]),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    let s = &report.sketches[0];
    assert_eq!(s.outcome, ObjectOutcome::Partial, "{s:?}");
    assert!(s.feature.is_some(), "{s:?}");
    assert!(
        s.dropped.iter().any(
            |d| d.contains("FreeCAD's geometry does not meet it (its points 500.000 mm apart)")
        ),
        "{s:?}"
    );
    let def = sketch_def(&doc, &report, "Profile");
    let line = def["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "point" && e["at"] == json!([540.0, 0.0]));
    assert!(line.is_some(), "{def}");
}

// Binders of another Body's sketch (mitcad#963).

#[test]
fn a_pad_on_a_binder_of_another_body_s_sketch_pads_a_linked_projecting_sketch() {
    // Two Bodies, each shown by a link (so each has a component of its
    // own). The Slider's pad profiles a binder of the Frame's outline (a
    // 40 × 30 rectangle whose bottom line's DistanceX is the named
    // constraint Width), a sketch is attached to the binder's face, and a
    // hole drills a binder of the Frame's sketch of one circle.
    let corners = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]];
    let outline = format!(
        "{}{}",
        geometry(&[
            segment(corners[0], corners[1], false),
            segment(corners[1], corners[2], false),
            segment(corners[2], corners[3], false),
            segment(corners[3], corners[0], false),
        ]),
        constraints(&[
            constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
            constrain(1, 0.0, &[(1, 2), (2, 1)], "", true),
            constrain(1, 0.0, &[(2, 2), (3, 1)], "", true),
            constrain(1, 0.0, &[(3, 2), (0, 1)], "", true),
            constrain(7, 40.0, &[(0, 0)], "Width", true),
        ])
    );
    let binder = |body: &str, name: &str, bound: &str| {
        let path = format!("{bound}.");
        format!(
            "{}{}{}",
            xlink_sub("Context", body, &format!("{name}.")),
            xlink_list("Support", &[("Frame", path.as_str())]),
            shape(&format!("{name}.brp"))
        )
    };
    let mark = format!(
        "{}{}{}",
        geometry(&[segment([105.0, -95.0], [115.0, -95.0], false)]),
        enumeration("MapMode", 5),
        prop(
            "AttachmentSupport",
            "App::PropertyLinkSubList",
            "<LinkSubList count=\"1\"><Link obj=\"Bound\" sub=\"Face1\"/></LinkSubList>",
        )
    );
    let objects = [
        (
            "PartDesign::Body",
            "Frame".to_owned(),
            format!(
                "{}{}{}",
                shape("Frame.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &["Outline", "FramePad", "Holes"]
                ),
                link("Tip", "FramePad")
            ),
        ),
        ("Sketcher::SketchObject", "Outline".to_owned(), outline),
        (
            "PartDesign::Pad",
            "FramePad".to_owned(),
            format!(
                "{}{}{}",
                link_sub("Profile", "Outline", &[]),
                float("Length", 10.0),
                shape("FramePad.brp")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Holes".to_owned(),
            geometry(&[round([10.0, 10.0], 3.0)]),
        ),
        (
            "PartDesign::Body",
            "Slider".to_owned(),
            format!(
                "{}{}{}",
                shape("Slider.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &["Bound", "SliderPad", "Mark", "Drill", "Hole"]
                ),
                link("Tip", "Hole")
            ),
        ),
        (
            "PartDesign::SubShapeBinder",
            "Bound".to_owned(),
            binder("Slider", "Bound", "Outline"),
        ),
        (
            "PartDesign::Pad",
            "SliderPad".to_owned(),
            format!(
                "{}{}{}{}",
                link_sub("Profile", "Bound", &[""]),
                float("Length", 5.0),
                enumeration("Type", 0),
                shape("SliderPad.brp")
            ),
        ),
        ("Sketcher::SketchObject", "Mark".to_owned(), mark),
        (
            "PartDesign::SubShapeBinder",
            "Drill".to_owned(),
            binder("Slider", "Drill", "Holes"),
        ),
        (
            "PartDesign::Hole",
            "Hole".to_owned(),
            format!(
                "{}{}{}{}{}{}{}",
                link_sub("Profile", "Drill", &[""]),
                link("BaseFeature", "SliderPad"),
                float("Diameter", 6.0),
                enumeration("DepthType", 1),
                enumeration("DrillPoint", 1),
                enumeration("HoleCutType", 0),
                shape("Hole.brp")
            ),
        ),
        (
            "App::Link",
            "FrameLink".to_owned(),
            format!(
                "{}{}",
                xlink("", "Frame"),
                placement([100.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "App::Link",
            "SliderLink".to_owned(),
            format!(
                "{}{}",
                xlink("", "Slider"),
                placement([0.0, 100.0, 0.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
    ];
    let objects: Vec<(&str, &str, String)> = objects
        .iter()
        .map(|(t, n, p)| (*t, n.as_str(), p.clone()))
        .collect();
    let xml = document(&objects);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Frame.brp", b"6 frame"),
            ("FramePad.brp", b"6 frame pad"),
            ("Slider.brp", b"7 slider"),
            ("Bound.brp", b"1 bound"),
            ("SliderPad.brp", b"6 slider pad"),
            ("Drill.brp", b"1 drill"),
            ("Hole.brp", b"7 hole"),
        ],
    );
    let (mut doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    assert_eq!(item(&report, "Frame").component.as_deref(), Some("Frame"));
    assert_eq!(item(&report, "Slider").component.as_deref(), Some("Slider"));
    let outline_uid = report
        .sketches
        .iter()
        .find(|s| s.object == "Outline")
        .and_then(|s| s.feature.clone())
        .unwrap();

    carried_binder_info(&report, "Bound");
    carried_binder_info(&report, "Drill");
    // The pad profiles a sketch of the binder's in the Slider's component.
    let pad = feature(&report, "SliderPad");
    assert_eq!(pad.outcome, ObjectOutcome::Parametric, "{pad:?}");
    let pad_def = &defs_of(&doc, &report, "SliderPad")[0];
    let sketch_uid = pad_def["profiles"][0]["sketch"]
        .as_str()
        .unwrap_or_else(|| panic!("{pad_def}"))
        .to_owned();
    assert_ne!(sketch_uid, outline_uid, "{pad_def}");
    let sketch = feature_uid(&sketch_uid);
    let slider_component = doc.feature(sketch).unwrap().component;
    assert_eq!(doc.assembly().name(slider_component), "Slider");
    // On the Frame's XY plane itself (not the Slider's plane parallel to
    // it), seen through the two occurrences.
    let def = def_json(&doc, &sketch_uid);
    assert_eq!(def["plane"], "xy", "{def}");
    let plane_link = def["plane_link"].clone();
    let (source, target) = (
        plane_link["source"].as_str().unwrap_or_default(),
        plane_link["target"].as_str().unwrap_or_default(),
    );
    assert!(
        !source.is_empty() && !target.is_empty() && source != target,
        "{def}"
    );
    // Each of the outline's four lines a linked projection, not
    // construction.
    let projections = def["projections"].as_array().unwrap();
    assert_eq!(projections.len(), 4, "{def}");
    for p in projections {
        assert_eq!(p["source"]["sketch"], outline_uid, "{def}");
        assert!(p["source"]["curve"].is_string(), "{def}");
        assert_eq!(p["link"], plane_link, "{def}");
    }
    let lines: Vec<&serde_json::Value> = def["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "line")
        .collect();
    assert_eq!(lines.len(), 4, "{def}");
    assert!(lines.iter().all(|e| e["construction"] != true), "{def}");

    // The sketch on the binder's face lies on the same plane.
    let s = report.sketches.iter().find(|s| s.object == "Mark").unwrap();
    assert_eq!(s.plane, "on Outline's plane", "{s:?}");
    assert!(
        s.notes.iter().any(|n| n.contains("which Bound binds")),
        "{s:?}"
    );
    let mark = sketch_def(&doc, &report, "Mark");
    assert_eq!(mark["plane"], "xy", "{mark}");
    assert_eq!(mark["plane_link"], plane_link, "{mark}");

    // The hole drills the projected circle's centre of the sketch made for
    // the other binder, which also lies on the Frame's XY plane.
    let hole = feature(&report, "Hole");
    assert_eq!(hole.outcome, ObjectOutcome::Parametric, "{hole:?}");
    let hole_def = &defs_of(&doc, &report, "Hole")[0];
    let drill_uid = hole_def["placement"]["sketch"]
        .as_str()
        .unwrap_or_else(|| panic!("{hole_def}"))
        .to_owned();
    assert_ne!(drill_uid, sketch_uid, "{hole_def}");
    let drilled = hole_def["placement"]["points"].as_array().unwrap();
    assert_eq!(drilled.len(), 1, "{hole_def}");
    let drill_def = def_json(&doc, &drill_uid);
    assert_eq!(drill_def["plane"], "xy", "{drill_def}");
    assert_eq!(drill_def["plane_link"], plane_link, "{drill_def}");
    assert!(
        drill_def["entities"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == drilled[0] && e["type"] == "circle"),
        "{drill_def}"
    );

    // The outline 50 mm wide: the binder's sketch follows it, and the pad
    // with it.
    let width = |doc: &Document<MockKernel>| -> f64 {
        let output = doc.sketch_output(sketch).unwrap();
        let xs: Vec<f64> = output
            .solved
            .curves
            .values()
            .flat_map(|c| match c {
                mitcad_model::sketch::geometry::Curve2::Line { a, b } => vec![a[0], b[0]],
                _ => Vec::new(),
            })
            .collect();
        xs.iter().copied().fold(f64::MIN, f64::max) - xs.iter().copied().fold(f64::MAX, f64::min)
    };
    assert!((width(&doc) - 40.0).abs() < 1e-6, "{}", width(&doc));
    doc.set_parameter_expression("Width", "50 mm", None)
        .unwrap();
    for uid in [sketch, feature_uid(&pad.features[0])] {
        assert!(
            doc.status(uid).and_then(|st| st.error()).is_none(),
            "{:?}",
            doc.status(uid)
        );
    }
    assert!((width(&doc) - 50.0).abs() < 1e-6, "{}", width(&doc));
}

// A reported assembly's last two fallbacks (mitcad#964).

/// An enumeration with the file's own list of values.
fn custom_enum(name: &str, index: usize, values: &[&str]) -> String {
    let items: String = values
        .iter()
        .map(|v| format!("<Enum value=\"{v}\"/>"))
        .collect();
    prop(
        name,
        "App::PropertyEnumeration",
        &format!(
            "<Integer value=\"{index}\" CustomEnum=\"true\"/><CustomEnumList count=\"{}\">{items}</CustomEnumList>",
            values.len()
        ),
    )
}

#[test]
fn a_modelled_thread_is_cut_at_every_centre_the_hole_drills() {
    use mitcad_model::Curve3;
    use std::f64::consts::TAU;
    // A FreeCAD 1.1 hole with a modelled M3 thread drills its sketch's own
    // circle and the circle of its defining external geometry (another
    // sketch's circle, part of the sketch's shape): the thread's groove
    // is cut about both centres, as FreeCAD threads both holes (before,
    // only about the sketch's own circle).
    let holes = format!(
        "{}{}{}{}",
        placement([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 0.0),
        external_links(&[("Marks", "Edge1")]),
        external_copy(&[round([40.0, 15.0], 1.5).replace(
            "</Geometry>",
            "<GeoExtensions count=\"1\"><GeoExtension type=\"Sketcher::ExternalGeometryExtension\" \
             Ref=\"Marks.Edge1\" Flags=\"1\"/></GeoExtensions></Geometry>",
        )]),
        geometry(&[round([10.0, 15.0], 1.5)])
    );
    let xml = document(&[
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &["Sketch", "Pad", "Marks", "Holes", "Hole"]
                ),
                link("Tip", "Hole")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            rectangle_sketch(0.0, 0.0, 50.0, 30.0),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Sketch", &[""]),
                float("Length", 10.0),
                shape("Pad.brp")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Marks",
            format!(
                "{}{}{}",
                placement([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], 0.0),
                geometry(&[round([40.0, 15.0], 1.5)]),
                shape("Marks.brp")
            ),
        ),
        ("Sketcher::SketchObject", "Holes", holes),
        (
            "PartDesign::Hole",
            "Hole",
            format!(
                "{}{}{}{}{}{}{}{}{}{}{}{}{}{}",
                link_sub("Profile", "Holes", &[""]),
                link("BaseFeature", "Pad"),
                float("Diameter", 2.5),
                float("Depth", 5.0),
                float("ThreadDepth", 5.0),
                enumeration("DepthType", 0),
                enumeration("DrillPoint", 0),
                enumeration("HoleCutType", 0),
                flag("Threaded", true),
                flag("ModelThread", true),
                custom_enum("ThreadType", 1, &["None", "ISOMetricProfile"]),
                custom_enum("ThreadSize", 1, &["M2.5", "M3x0.5", "M4"]),
                custom_enum("ThreadClass", 0, &["6H"]),
                shape("Hole.brp")
            ),
        ),
    ])
    .replace("1.0R39319", "1.1R1");
    let file = fcstd(
        &xml,
        None,
        &[
            ("Body.brp", b"9 body"),
            ("Pad.brp", b"6 pad"),
            ("Marks.brp", b"1 marks"),
            ("Hole.brp", b"9 hole"),
        ],
    );
    let kernel = MockKernel::default();
    kernel.named_curves.borrow_mut().insert(
        stored_edge_name(b"1 marks", 0),
        Curve3::Conic {
            center: [40.0, 15.0, 10.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 1.5,
            minor: 1.5,
            start: 0.0,
            end: TAU,
            closed: true,
        },
    );
    let (doc, report) = import_with(file, Vec::new(), kernel, false);
    let hole = feature(&report, "Hole");
    assert_eq!(hole.outcome, ObjectOutcome::Parametric, "{hole:?}");
    let defs = defs_of(&doc, &report, "Hole");
    // The hole drills both circles.
    let drill = defs.iter().find(|d| d["type"] == "hole").unwrap();
    assert_eq!(
        drill["placement"]["points"].as_array().unwrap().len(),
        2,
        "{drill}"
    );
    // A groove about each of the two centres.
    let mut centres: Vec<[f64; 2]> = defs
        .iter()
        .filter(|d| d["type"] == "helix")
        .map(|d| {
            let o = &d["axis"]["origin"];
            [o[0].as_f64().unwrap(), o[1].as_f64().unwrap()]
        })
        .collect();
    centres.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(centres.len(), 2, "{defs:?}");
    for (got, want) in centres.iter().zip([[10.0, 15.0], [40.0, 15.0]]) {
        assert!(
            (got[0] - want[0]).abs() < 1e-6 && (got[1] - want[1]).abs() < 1e-6,
            "{centres:?}"
        );
    }
}

#[test]
fn a_chain_of_groups_listing_the_next_many_times_is_walked_once() {
    // Twenty folders, each listing the next ten times, a body in the last:
    // walked as listed, 10^20 placements.
    let count = 20;
    let mut objects: Vec<(&str, String, String)> = (0..count)
        .map(|i| {
            let next = if i + 1 < count {
                format!("Folder{}", i + 1)
            } else {
                "Box".to_owned()
            };
            let targets = [next.as_str(); 10];
            (
                "App::DocumentObjectGroup",
                format!("Folder{i}"),
                links("Group", "App::PropertyLinkList", &targets),
            )
        })
        .collect();
    objects.push(("Part::Box", "Box".to_owned(), shape("Box.brp")));
    let list: Vec<(&str, &str, String)> = objects
        .iter()
        .map(|(t, n, p)| (*t, n.as_str(), p.clone()))
        .collect();
    let file = fcstd(&document(&list), None, &[("Box.brp", b"6 box")]);
    let (doc, report) = import(file, Vec::new());
    assert_eq!(centres(&doc, "Box").len(), 1);
    assert_eq!(report.occurrences, 0);
    assert_eq!(item(&report, "Folder19").outcome, ObjectOutcome::Included);
}

#[test]
fn a_hole_s_walls_are_threaded_in_the_bodies_its_drilled_length_meets() {
    // (mitcad#997) Of several bodies, a hole's thread goes on the walls of
    // those its drilled length (with the hole's radius) meets: from z = 10
    // down 5 mm at (5, 5), radius 1.25.
    let below = BoundingBox {
        min: [0.0, 0.0, 0.0],
        max: [10.0, 10.0, 10.0],
    };
    let beside = BoundingBox {
        min: [20.0, 0.0, 0.0],
        max: [30.0, 10.0, 10.0],
    };
    let deeper = BoundingBox {
        min: [0.0, 0.0, -20.0],
        max: [10.0, 10.0, -6.0],
    };
    let down = [0.0, 0.0, -1.0];
    let at = [5.0, 5.0, 10.0];
    assert!(features::meets_box(at, down, 5.0, 1.25, &below));
    assert!(!features::meets_box(at, down, 5.0, 1.25, &beside));
    assert!(!features::meets_box(at, down, 5.0, 1.25, &deeper));
    // Through all it reaches the deeper one, but never the one above.
    assert!(features::meets_box(at, down, f64::INFINITY, 1.25, &deeper));
    assert!(!features::meets_box(
        at,
        [0.0, 0.0, 1.0],
        5.0,
        1.25,
        &deeper
    ));
    // Its radius reaches a body just beside the axis.
    let near = BoundingBox {
        min: [6.0, 0.0, 0.0],
        max: [10.0, 10.0, 10.0],
    };
    assert!(features::meets_box(at, down, 5.0, 1.25, &near));
    // A modelled thread on the walls runs its grooves out, as FreeCAD's do
    // through a countersink (mitcad#1302).
    let faces = vec![json!({"body": "F2.b0", "face": "$0:hole0.wall"})];
    let thread = json!({"designation": "M6", "right_handed": true});
    let modelled = features::wall_thread(faces, &thread, true);
    assert_eq!(modelled["ends"], "run_out", "{modelled}");
}

/// (mitcad#1004) A document whose Body's Pad is two solids apart (a sketch
/// of two 10 mm squares, x 0 to 10 and 20 to 30, padded 10 mm), each a
/// MitCad body; `features` follow the Pad in the Body (the last its tip),
/// `others` are more objects of the document.
fn several_solids(
    features: &[(&'static str, &'static str, String)],
    others: &[(&'static str, &'static str, String)],
) -> String {
    two_solids_at(0.0, 20.0, features, others)
}

/// [`several_solids`] with the two squares from x = `left` and `right`.
fn two_solids_at(
    left: f64,
    right: f64,
    features: &[(&'static str, &'static str, String)],
    others: &[(&'static str, &'static str, String)],
) -> String {
    let square = |x: f64| [[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 10.0], [x, 10.0]];
    let (left, right) = (square(left), square(right));
    let mut segments = Vec::new();
    let mut joins = Vec::new();
    for (k, p) in [left, right].iter().enumerate() {
        let first = (4 * k) as i32;
        for (i, corner) in p.iter().enumerate() {
            segments.push(segment(*corner, p[(i + 1) % 4], false));
            let next = first + (i as i32 + 1) % 4;
            joins.push(constrain(
                1,
                0.0,
                &[(first + i as i32, 2), (next, 1)],
                "",
                true,
            ));
        }
    }
    let sketch = format!("{}{}", geometry(&segments), constraints(&joins));
    let mut group: Vec<&str> = vec!["Sketch", "Pad"];
    group.extend(features.iter().map(|(_, name, _)| *name));
    let tip = group.last().copied().unwrap_or("Pad");
    let mut objects: Vec<(&str, &str, String)> = vec![
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &group),
                link("Tip", tip)
            ),
        ),
        ("Sketcher::SketchObject", "Sketch", sketch),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Sketch", &[""]),
                float("Length", 10.0),
                shape("Pad.brp")
            ),
        ),
    ];
    objects.extend(features.iter().cloned());
    objects.extend(others.iter().cloned());
    document(&objects)
}

/// The Pad's bodies at the end of the import, by id.
fn pad_solids(doc: &Document<MockKernel>, report: &FcstdReport) -> Vec<String> {
    let pad = feature_uid(&report_feature_uid(report, "Pad", 0));
    let mut solids: Vec<String> = doc
        .bodies()
        .iter()
        .filter(|b| b.uid.feature == pad)
        .map(|b| b.uid.to_string())
        .collect();
    solids.sort();
    solids
}

/// A JSON list of ids, sorted.
fn sorted_ids(v: &serde_json::Value) -> Vec<String> {
    let mut all: Vec<String> = v
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {v}"))
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect();
    all.sort();
    all
}

/// A Body of its own (`name`) whose pad of a 10 mm high rectangle from
/// (x, 0), `width` by 10, is a tool of a Boolean.
fn tool_body(name: &'static str, x: f64, width: f64) -> Vec<(&'static str, &'static str, String)> {
    let (sketch, pad, brep, pad_brep): (&'static str, &'static str, &'static str, &'static str) =
        match name {
            "Tool" => ("ToolSketch", "ToolPad", "Tool.brp", "ToolPad.brp"),
            _ => ("CutterSketch", "CutterPad", "Cutter.brp", "CutterPad.brp"),
        };
    vec![
        (
            "PartDesign::Body",
            name,
            format!(
                "{}{}{}",
                shape(brep),
                links("Group", "App::PropertyLinkList", &[sketch, pad]),
                link("Tip", pad)
            ),
        ),
        (
            "Sketcher::SketchObject",
            sketch,
            rectangle_sketch(x, 0.0, width, 10.0),
        ),
        (
            "PartDesign::Pad",
            pad,
            format!(
                "{}{}{}",
                link_sub("Profile", sketch, &[""]),
                float("Length", 10.0),
                shape(pad_brep)
            ),
        ),
    ]
}

#[test]
fn a_whole_body_mirror_and_pattern_on_a_body_of_several_solids_copy_every_body() {
    // (mitcad#1004) A Mirrored and a LinearPattern of the whole shape
    // (no originals) of a Body of two solids: FreeCAD transforms the
    // Body's whole shape, so both copy both bodies, each copy joined to its
    // own; before, they fell back with "the Body is several bodies here".
    let xml = several_solids(
        &[
            (
                "PartDesign::Mirrored",
                "Mirror",
                format!(
                    "{}{}",
                    link_sub("MirrorPlane", "Sketch", &["V_Axis"]),
                    link("BaseFeature", "Pad")
                ),
            ),
            (
                "PartDesign::LinearPattern",
                "Row",
                format!(
                    "{}{}{}{}",
                    link_sub("Direction", "Sketch", &["H_Axis"]),
                    float("Length", 80.0),
                    integer("Occurrences", 2),
                    link("BaseFeature", "Mirror")
                ),
            ),
        ],
        &[],
    );
    let file = fcstd(
        &xml,
        None,
        &[("Body.brp", b"48 body"), ("Pad.brp", b"12 pad")],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let solids = pad_solids(&doc, &report);
    assert_eq!(solids.len(), 2, "{:?}", report.features);
    // The Mirror in x = 0: the left solid's image (x -10 to 0) touches the
    // left solid and joins it; the right one's (x -30 to -20) touches
    // nothing and stays a solid of its own, as in FreeCAD's fuse of the
    // whole shape (mitcad#1006: it joins every body it touches, and none
    // here). The Row then copies the Body's three bodies.
    let mirror = report_feature_uid(&report, "Mirror", 0);
    let image = format!("{mirror}.b1");
    let mut after_mirror = solids.clone();
    after_mirror.push(image.clone());
    after_mirror.sort();
    for (name, kind, objects) in [
        ("Mirror", "mirror", &solids),
        ("Row", "rectangular_pattern", &after_mirror),
    ] {
        let made = feature(&report, name);
        assert_eq!(made.outcome, ObjectOutcome::Parametric, "{made:?}");
        let defs = defs_of(&doc, &report, name);
        assert_eq!(defs.len(), 1, "{defs:?}");
        let def = &defs[0];
        assert_eq!(def["type"], kind, "{def}");
        assert_eq!(def["objects"]["type"], "bodies", "{def}");
        assert_eq!(&sorted_ids(&def["objects"]["bodies"]), objects, "{def}");
        assert_eq!(def["combine"], true, "{def}");
        assert_eq!(def["combine_any"], true, "{def}");
    }
}

#[test]
fn a_boolean_on_a_body_of_several_solids_combines_the_bodies_its_tools_reach() {
    // (mitcad#1004) A Body of two solids: a Boolean fuses another Body
    // that touches only the second (x 25 to 35), then one cuts a third
    // that reaches into both (x 5 to 25). FreeCAD combines the Body's whole
    // shape: the fuse joins the tool with the one body it touches (the
    // other stays apart), the cut cuts both (the tool kept for the second
    // cut); before, both fell back with "the Body is several bodies here".
    let mut others = tool_body("Tool", 25.0, 10.0);
    others.extend(tool_body("Cutter", 5.0, 20.0));
    let xml = several_solids(
        &[
            (
                "PartDesign::Boolean",
                "Fuse",
                format!(
                    "{}{}",
                    links("Group", "App::PropertyLinkList", &["Tool"]),
                    link("BaseFeature", "Pad")
                ),
            ),
            (
                "PartDesign::Boolean",
                "Cut",
                format!(
                    "{}{}{}",
                    links("Group", "App::PropertyLinkList", &["Cutter"]),
                    link("BaseFeature", "Fuse"),
                    custom_enum("Type", 1, &["Fuse", "Cut", "Common"])
                ),
            ),
            // An ellipsoid 14 mm along x between the two.
            (
                "PartDesign::SubtractiveEllipsoid",
                "Dent",
                format!(
                    "{}{}{}{}",
                    float("Radius1", 3.0),
                    float("Radius2", 7.0),
                    placement([15.0, 5.0, 5.0], [0.0, 0.0, 1.0], 0.0),
                    link("BaseFeature", "Cut")
                ),
            ),
        ],
        &others,
    );
    let file = fcstd(
        &xml,
        None,
        &[
            ("Body.brp", b"30 body"),
            ("Pad.brp", b"12 pad"),
            ("Tool.brp", b"6 tool"),
            ("ToolPad.brp", b"6 tool"),
            ("Cutter.brp", b"6 cutter"),
            ("CutterPad.brp", b"6 cutter"),
        ],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let solids = pad_solids(&doc, &report);
    assert_eq!(solids.len(), 2, "{:?}", report.features);
    // The fuse: one of the bodies, joined with the tool's body alone.
    let fuse = feature(&report, "Fuse");
    assert_eq!(fuse.outcome, ObjectOutcome::Parametric, "{fuse:?}");
    let defs = defs_of(&doc, &report, "Fuse");
    assert_eq!(defs.len(), 1, "{defs:?}");
    let def = &defs[0];
    assert_eq!(def["type"], "combine", "{def}");
    assert_eq!(def["operation"], "join", "{def}");
    let target = def["target"].as_str().unwrap().to_owned();
    assert!(solids.contains(&target), "{def}");
    let tools = sorted_ids(&def["tools"]);
    assert_eq!(tools.len(), 1, "{def}");
    assert!(!solids.contains(&tools[0]), "{def}");
    // The cut: each body cut, the tool consumed by the last.
    let cut = feature(&report, "Cut");
    assert_eq!(cut.outcome, ObjectOutcome::Parametric, "{cut:?}");
    let defs = defs_of(&doc, &report, "Cut");
    assert_eq!(defs.len(), 2, "{defs:?}");
    let mut targets: Vec<String> = defs
        .iter()
        .map(|d| {
            assert_eq!(d["type"], "combine", "{d}");
            assert_eq!(d["operation"], "cut", "{d}");
            d["target"].as_str().unwrap().to_owned()
        })
        .collect();
    targets.sort();
    assert_eq!(targets, solids, "{defs:?}");
    assert_eq!(defs[0]["keep_tools"], true, "{}", defs[0]);
    // (`keep_tools` false is left out of the definition.)
    assert_ne!(defs[1]["keep_tools"], true, "{}", defs[1]);
    assert_eq!(defs[0]["tools"], defs[1]["tools"], "{defs:?}");
    // The ellipsoid cuts both bodies too.
    let dent = feature(&report, "Dent");
    assert_eq!(dent.outcome, ObjectOutcome::Parametric, "{dent:?}");
    let defs = defs_of(&doc, &report, "Dent");
    let mut targets: Vec<String> = defs
        .iter()
        .filter(|d| d["type"] == "combine")
        .map(|d| d["target"].as_str().unwrap().to_owned())
        .collect();
    targets.sort();
    assert_eq!(targets, solids, "{defs:?}");
}

/// (mitcad#1004) A Draft of a face of a Body of two solids: one draft, on
/// the body the face is on.
#[test]
fn a_draft_on_a_body_of_several_solids_drafts_the_body_its_faces_are_on() {
    let xml = several_solids(
        &[(
            "PartDesign::Draft",
            "Draft",
            format!(
                "{}{}{}{}",
                link_sub("Base", "Pad", &["Face1"]),
                link_sub("NeutralPlane", "Sketch", &[""]),
                float("Angle", 5.0),
                link("BaseFeature", "Pad")
            ),
        )],
        &[],
    );
    let file = fcstd(
        &xml,
        None,
        &[("Body.brp", b"12 body"), ("Pad.brp", b"12 pad")],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let solids = pad_solids(&doc, &report);
    assert_eq!(solids.len(), 2, "{:?}", report.features);
    let draft = feature(&report, "Draft");
    assert_eq!(draft.outcome, ObjectOutcome::Parametric, "{draft:?}");
    let defs = defs_of(&doc, &report, "Draft");
    assert_eq!(defs.len(), 1, "{defs:?}");
    let def = &defs[0];
    assert_eq!(def["type"], "draft", "{def}");
    assert!(
        solids.contains(&def["body"].as_str().unwrap().to_owned()),
        "{def}"
    );
    assert_eq!(def["faces"].as_array().map(Vec::len), Some(1), "{def}");
}

// External geometry that is an intersection with the sketch's plane
// (1.1's `ExternalTypes`, mitcad#998).

/// A defining external point of 1.1's `ExternalGeo`, made from the
/// element `reference` names.
fn defining_point(at: [f64; 2], reference: &str) -> String {
    format!(
        "<Geometry type=\"Part::GeomPoint\" ref=\"{reference}\"><GeoExtensions count=\"1\"><GeoExtension type=\"Sketcher::ExternalGeometryExtension\" Ref=\"{reference}\" Flags=\"1\"/></GeoExtensions><GeomPoint X=\"{}\" Y=\"{}\" Z=\"0\"/><Construction value=\"1\"/></Geometry>",
        at[0], at[1]
    )
}

#[test]
fn an_intersection_with_another_sketch_s_circle_is_the_section_points() {
    use mitcad_model::Curve3;
    // A circle of radius 10 round the origin on XY, and a sketch on XZ
    // whose external geometry is the circle's intersection with its plane
    // (ExternalTypes 1): FreeCAD's two defining points at x = ±10, two
    // lines of the sketch's own from them to (0, 5). It is a linked
    // section of the circle, points only: no projected line across the
    // circle, which would be a curve of the sketch's profile.
    let ring = format!(
        "{}{}",
        geometry(&[round([0.0, 0.0], 10.0)]),
        shape("Ring.brp")
    );
    let reference = "Ring.;g1;SKT";
    let cut = format!(
        "{}{}{}{}{}{}",
        placement([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0),
        prop(
            "ExternalGeometry",
            "App::PropertyLinkSubList",
            "<LinkSubList count=\"1\"><Link obj=\"Ring\" sub=\"Edge1\" shadow=\";g1;SKT.Edge1\"/></LinkSubList>",
        ),
        prop(
            "ExternalTypes",
            "App::PropertyIntegerList",
            "<IntegerList count=\"1\"><I v=\"1\"/></IntegerList>",
        ),
        external_copy(&[
            defining_point([10.0, 0.0], reference),
            defining_point([-10.0, 0.0], reference),
        ]),
        geometry(&[
            segment([10.0, 0.0], [0.0, 5.0], false),
            segment([0.0, 5.0], [-10.0, 0.0], false),
        ]),
        constraints(&[
            constrain(1, 0.0, &[(0, 1), (-3, 1)], "", true),
            constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
            constrain(1, 0.0, &[(1, 2), (-4, 1)], "", true),
        ])
    );
    let xml = document(&[
        ("Sketcher::SketchObject", "Ring", ring),
        ("Sketcher::SketchObject", "Cut", cut),
    ]);
    let kernel = MockKernel::default();
    kernel.named_curves.borrow_mut().insert(
        stored_edge_name(b"4 ring", 0),
        Curve3::Conic {
            center: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 10.0,
            minor: 10.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        },
    );
    let file = fcstd(&xml, None, &[("Ring.brp", b"4 ring")]);
    let (doc, report) = import_with(file, Vec::new(), kernel, false);
    let s = report.sketches.iter().find(|s| s.object == "Cut").unwrap();
    assert_eq!(s.outcome, ObjectOutcome::Parametric, "{s:?}");
    assert!(s.dropped.is_empty(), "{s:?}");
    let ring = report.sketches.iter().find(|s| s.object == "Ring").unwrap();
    let ring_uid = ring.feature.clone().unwrap();
    let def = sketch_def(&doc, &report, "Cut");
    let projections = def["projections"].as_array().unwrap();
    assert_eq!(projections.len(), 1, "{def}");
    assert_eq!(projections[0]["section"], true, "{def}");
    assert_eq!(projections[0]["source"]["sketch"], ring_uid, "{def}");
    let linked = projections[0]["entities"].as_array().unwrap();
    assert_eq!(linked.len(), 2, "{def}");
    assert!(
        linked.iter().all(|e| e.as_str().unwrap().starts_with('p')),
        "{def}"
    );
    // The sketch's curves are its own two lines.
    let lines: Vec<&serde_json::Value> = def["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] != "point")
        .collect();
    assert_eq!(lines.len(), 2, "{def}");
    assert!(lines.iter().all(|e| e["reference"].is_null()), "{def}");
    let uid = feature_uid(s.feature.as_deref().unwrap());
    assert!(
        doc.status(uid).and_then(|s| s.error()).is_none(),
        "{:?}",
        doc.status(uid)
    );
    assert_eq!(doc.warnings(uid), Vec::<String>::new());
}

#[test]
fn a_whole_body_mirror_joins_each_image_with_the_other_solid_it_reaches() {
    // (mitcad#1006) A Body of two solids, x -12 to -2 and 5 to 15,
    // mirrored as a whole in its sketch's V axis (x = 0): each image
    // reaches the other solid and not its own (the left one's image is at
    // x 2 to 12, the right one's at -15 to -5). FreeCAD fuses each image
    // with the solid it reaches; before, an image joined only the body it
    // is a copy of, stayed apart and the Mirrored fell back on the solid
    // count.
    let xml = two_solids_at(
        -12.0,
        5.0,
        &[(
            "PartDesign::Mirrored",
            "Mirror",
            format!(
                "{}{}",
                link_sub("MirrorPlane", "Sketch", &["V_Axis"]),
                link("BaseFeature", "Pad")
            ),
        )],
        &[],
    );
    let file = fcstd(
        &xml,
        None,
        &[("Body.brp", b"24 body"), ("Pad.brp", b"12 pad")],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let solids = pad_solids(&doc, &report);
    assert_eq!(solids.len(), 2, "{:?}", report.features);
    let made = feature(&report, "Mirror");
    assert_eq!(made.outcome, ObjectOutcome::Parametric, "{made:?}");
    let defs = defs_of(&doc, &report, "Mirror");
    assert_eq!(defs.len(), 1, "{defs:?}");
    let def = &defs[0];
    assert_eq!(def["type"], "mirror", "{def}");
    assert_eq!(sorted_ids(&def["objects"]["bodies"]), solids, "{def}");
    assert_eq!(def["combine"], true, "{def}");
    assert_eq!(def["combine_any"], true, "{def}");
    // Each image joined the other solid: two bodies, the Pad's, each with
    // an image in it, and no body of the mirror's own.
    let all: Vec<String> = doc.bodies().iter().map(|b| b.uid.to_string()).collect();
    let mut sorted_all = all.clone();
    sorted_all.sort();
    assert_eq!(sorted_all, solids, "{all:?}");
    for body in doc.bodies() {
        let shape = doc.body_shape(body.uid).expect("shape");
        assert!(shape.history.starts_with("join("), "{}", shape.history);
        assert!(shape.history.contains("inst1"), "{}", shape.history);
        let reach = shape.bounds.expect("bounds");
        // One on each side of the plane: the image joined the other solid.
        assert!(reach.max[0] < 0.0 || reach.min[0] > 0.0, "{reach:?}");
    }
}

#[test]
fn a_pipe_along_edges_of_its_body_s_earlier_result_is_a_sweep_along_them() {
    // (mitcad#1087) FreeCAD 1.x's AdditivePipe takes its spine as edges of
    // the Body's earlier result (`Pad.Edge2`): a sweep along the body's
    // edges by name, found in the body as it is before the pipe.
    let xml = document(&[
        (
            "PartDesign::Body",
            "Block",
            format!(
                "{}{}{}",
                shape("Block.brp"),
                links(
                    "Group",
                    "App::PropertyLinkList",
                    &["Sketch", "Pad", "Ring", "Tube"]
                ),
                link("Tip", "Tube")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            rectangle_sketch(0.0, 0.0, 40.0, 30.0),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                shape("Pad.brp")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Ring",
            geometry(&[round([0.0, 0.0], 1.0)]),
        ),
        (
            "PartDesign::AdditivePipe",
            "Tube",
            format!(
                "{}{}{}{}{}",
                link_sub("Profile", "Ring", &[]),
                link_sub("Spine", "Pad", &["Edge2"]),
                enumeration("Mode", 0),
                link("BaseFeature", "Pad"),
                shape("Tube.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Block.brp", b"10 block"),
            ("Pad.brp", b"6 pad"),
            ("Tube.brp", b"10 tube"),
        ],
    );
    // Every edge of the mock shapes runs along this line, so FreeCAD's
    // edge is found at its own index.
    let kernel = MockKernel::default();
    kernel.curves.borrow_mut().push(mitcad_model::Curve3::Line {
        start: [0.0, 0.0, 0.0],
        end: [0.0, 0.0, 30.0],
    });
    let (doc, report) = import_with(file, Vec::new(), kernel, false);
    let tube = feature(&report, "Tube");
    assert_eq!(tube.outcome, ObjectOutcome::Parametric, "{tube:?}");
    let def = def_of(&doc, &tube.features[0]);
    assert_eq!(def["type"], "sweep", "{def}");
    let pad = feature(&report, "Pad");
    // The path: the pad's body's edge, by its MitCad name.
    let path = &def["path"];
    assert!(path["sketch"].is_null(), "{def}");
    let edges = path["edges"].as_array().unwrap_or_else(|| panic!("{def}"));
    assert_eq!(edges.len(), 1, "{def}");
    let name = edges[0].as_str().unwrap();
    assert!(name.starts_with("E{"), "{def}");
    assert!(name.contains(&pad.features[0]), "{def}");
    assert_eq!(
        path["body"].as_str().unwrap(),
        format!("{}.b0", pad.features[0]),
        "{def}"
    );
}

#[test]
fn a_hole_at_circular_edges_of_a_feature_drills_at_its_sketch_s_circles() {
    // (mitcad#1087) FreeCAD 1.x's hole takes its profile as circular edges
    // of a feature (`Pad.Edge2`, `Pad.Edge1`): the circles of the pad's
    // sketch they came from, so the hole follows the sketch.
    let corners = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]];
    let xml = document(&[
        (
            "PartDesign::Body",
            "Plate",
            format!(
                "{}{}{}",
                shape("Plate.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad", "Hole"]),
                link("Tip", "Hole")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            geometry(&[
                segment(corners[0], corners[1], false),
                segment(corners[1], corners[2], false),
                segment(corners[2], corners[3], false),
                segment(corners[3], corners[0], false),
                round([10.0, 15.0], 0.5),
                round([30.0, 15.0], 0.5),
            ]),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::Hole",
            "Hole",
            format!(
                "{}{}{}{}{}{}{}{}",
                link_sub("Profile", "Pad", &["Edge2", "Edge1"]),
                link("BaseFeature", "Pad"),
                float("Diameter", 6.6),
                float("Depth", 5.0),
                enumeration("DepthType", 0),
                enumeration("DrillPoint", 1),
                enumeration("HoleCutType", 0),
                shape("Hole.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Plate.brp", b"10 plate"),
            ("Pad.brp", b"6 pad"),
            ("Hole.brp", b"10 hole"),
        ],
    );
    // FreeCAD's Edge1 and Edge2 of the pad's stored shape: the circles
    // about (30, 15) and (10, 15).
    let (stored, _) = MockKernel::default()
        .import_brep(FeatureUid(0), b"6 pad", 0)
        .unwrap();
    let circle = |x: f64| mitcad_model::Curve3::Conic {
        center: [x, 15.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 0.5,
        minor: 0.5,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    };
    let kernel = MockKernel::default();
    for (k, x) in [(0, 30.0), (1, 10.0)] {
        let (a, b) = &stored.edges[k];
        let name = mitcad_model::EdgeName::new(a.clone(), b.clone()).to_string();
        kernel.named_curves.borrow_mut().insert(name, circle(x));
    }
    let (doc, report) = import_with(file, Vec::new(), kernel, false);
    let hole = feature(&report, "Hole");
    assert_eq!(hole.outcome, ObjectOutcome::Parametric, "{hole:?}");
    let def = def_of(&doc, &hole.features[0]);
    assert_eq!(def["type"], "hole", "{def}");
    let placement = &def["placement"];
    assert_eq!(placement["type"], "sketch_points", "{def}");
    let sketch = report
        .sketches
        .iter()
        .find(|s| s.object == "Sketch")
        .unwrap();
    assert_eq!(
        placement["sketch"].as_str(),
        sketch.feature.as_deref(),
        "{def}"
    );
    // The two circles, in the order of the edges: (10, 15), then (30, 15).
    let sketch_json = sketch_def(&doc, &report, "Sketch");
    let centre = |id: &serde_json::Value| -> [f64; 2] {
        let id = id.as_str().unwrap_or_else(|| panic!("{def}"));
        let entities = sketch_json["entities"].as_array().unwrap();
        let entity = entities
            .iter()
            .find(|e| e["id"] == id)
            .unwrap_or_else(|| panic!("no {id} in {sketch_json}"));
        assert_eq!(entity["type"], "circle", "{entity}");
        let at = entities
            .iter()
            .find(|e| e["id"] == entity["center"])
            .unwrap_or_else(|| panic!("no centre of {entity}"));
        [number(&doc, &at["at"][0]), number(&doc, &at["at"][1])]
    };
    let points = placement["points"].as_array().unwrap();
    assert_eq!(points.len(), 2, "{def}");
    assert_eq!(centre(&points[0]), [10.0, 15.0], "{def}");
    assert_eq!(centre(&points[1]), [30.0, 15.0], "{def}");
}

// A reported assembly's remaining fallbacks (mitcad#1557).

/// A placement property of another name (`Placement1`, `Placement2`).
fn named_placement(name: &str, p: [f64; 3], axis: [f64; 3], degrees: f64) -> String {
    placement(p, axis, degrees).replacen("name=\"Placement\"", &format!("name=\"{name}\""), 1)
}

/// A 40 × 20 rectangle sketch whose width (constraint 9) an expression
/// may drive.
fn sized_rectangle(width_expression: Option<&str>) -> String {
    let p = [[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]];
    let mut out = format!(
        "{}{}",
        geometry(&[
            segment(p[0], p[1], false),
            segment(p[1], p[2], false),
            segment(p[2], p[3], false),
            segment(p[3], p[0], false),
        ]),
        constraints(&[
            constrain(1, 0.0, &[(0, 2), (1, 1)], "", true),
            constrain(1, 0.0, &[(1, 2), (2, 1)], "", true),
            constrain(1, 0.0, &[(2, 2), (3, 1)], "", true),
            constrain(1, 0.0, &[(3, 2), (0, 1)], "", true),
            constrain(1, 0.0, &[(0, 1), (-1, 1)], "", true),
            constrain(2, 0.0, &[(0, 0)], "", true),
            constrain(2, 0.0, &[(2, 0)], "", true),
            constrain(3, 0.0, &[(1, 0)], "", true),
            constrain(3, 0.0, &[(3, 0)], "", true),
            constrain(7, 40.0, &[(0, 1), (0, 2)], "", true),
            constrain(8, 20.0, &[(1, 1), (1, 2)], "", true),
        ])
    );
    if let Some(e) = width_expression {
        out.push_str(&expressions(&[(".Constraints[9]", e)]));
    }
    out
}

#[test]
fn expressions_read_a_varset_through_a_link_and_move_a_sketch_without_a_support() {
    // `<<Vars>>` labels an App::Link of the VarSet: FreeCAD reads `Width`
    // from the VarSet it links. A sketch without a support is placed by its
    // `Placement`, which an expression moves along the sketch's normal:
    // an offset plane from the origin plane, by that expression.
    let xml = document(&[
        (
            "App::VarSet",
            "VarSet",
            variable("Width", "Length", "<Float value=\"40\"/>"),
        ),
        (
            "App::Link",
            "Link",
            format!("{}{}", label("Vars"), xlink("", "VarSet")),
        ),
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad"]),
                link("Tip", "Pad")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            sized_rectangle(Some("<<Vars>>.Width")),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 5.0),
                shape("Pad.brp")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Loose",
            format!(
                "{}{}{}",
                sized_rectangle(None),
                placement([0.0, -20.0, 0.0], [1.0, 0.0, 0.0], 90.0),
                expressions(&[(".Placement.Base.y", "-<<Vars>>.Width / 2")])
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[("Body.brp", b"6 body"), ("Pad.brp", b"6 pad")],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let row = report
        .expressions
        .iter()
        .find(|e| e.object == "Sketch")
        .unwrap();
    assert_eq!(row.outcome, ExpressionOutcome::Expression, "{row:?}");
    assert_eq!(row.mitcad.as_deref(), Some("Width"), "{row:?}");
    let row = report
        .expressions
        .iter()
        .find(|e| e.object == "Loose")
        .unwrap();
    assert_eq!(row.outcome, ExpressionOutcome::Expression, "{row:?}");
    // On an offset plane from xz, by the expression.
    let sketch = sketch_def(&doc, &report, "Loose");
    let plane = def_json(&doc, sketch["plane"].as_str().unwrap());
    assert_eq!(plane["type"], "construction_plane", "{plane}");
    assert_eq!(plane["definition"]["type"], "offset", "{plane}");
    assert_eq!(plane["definition"]["plane"], "xz", "{plane}");
    let distance = plane["definition"]["distance"].as_str().unwrap();
    let id = doc.parameters().find(distance).unwrap();
    assert!(
        doc.parameters()
            .get(id)
            .unwrap()
            .expression()
            .contains("Width"),
        "{plane}"
    );
    assert_eq!(doc.parameters().value(id).map(f64::abs), Some(20.0));
}

#[test]
fn a_clone_of_a_body_is_a_linked_copy_placed_as_freecad_places_it() {
    // Body B's base feature is a clone of Body A (FreeCAD's PartDesign
    // Clone): A's shape without A's placement, placed by the clone's own
    // placement, which an expression drives. A stays a body of its own.
    let xml = document(&[
        (
            "App::VarSet",
            "VarSet",
            variable("Off", "Length", "<Float value=\"10\"/>"),
        ),
        (
            "App::Part",
            "Head",
            links("Group", "App::PropertyLinkList", &["A", "B"]),
        ),
        (
            "PartDesign::Body",
            "A",
            format!(
                "{}{}{}{}",
                shape("A.brp"),
                links("Group", "App::PropertyLinkList", &["SketchA", "PadA"]),
                link("Tip", "PadA"),
                placement([0.0, 10.0, 0.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "Sketcher::SketchObject",
            "SketchA",
            rectangle_sketch(0.0, 0.0, 40.0, 20.0),
        ),
        (
            "PartDesign::Pad",
            "PadA",
            format!(
                "{}{}{}",
                link_sub("Profile", "SketchA", &[]),
                float("Length", 5.0),
                shape("PadA.brp")
            ),
        ),
        (
            "PartDesign::Body",
            "B",
            format!(
                "{}{}{}{}",
                shape("B.brp"),
                links("Group", "App::PropertyLinkList", &["Clone"]),
                link("Tip", "Clone"),
                placement([0.0, -30.0, 0.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "PartDesign::FeatureBase",
            "Clone",
            format!(
                "{}{}{}{}",
                link("BaseFeature", "A"),
                placement([0.0, 10.0, 0.0], [0.0, 0.0, 1.0], 0.0),
                expressions(&[(".Placement.Base.y", "VarSet.Off")]),
                shape("Clone.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("A.brp", b"6 a"),
            ("PadA.brp", b"6 pada"),
            ("B.brp", b"6 b"),
            ("Clone.brp", b"6 clone"),
        ],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    assert_eq!(item(&report, "A").outcome, ObjectOutcome::Body);
    let clone = feature(&report, "Clone");
    assert_eq!(clone.outcome, ObjectOutcome::Parametric, "{clone:?}");
    assert_eq!(clone.mitcad, "derive", "{clone:?}");
    let defs = defs_of(&doc, &report, "Clone");
    assert_eq!(defs.len(), 2, "{defs:?}");
    // A linked copy of A's body, seen from B's component.
    let derive = &defs[0];
    assert_eq!(derive["type"], "derive", "{derive}");
    let a_body = &feature(&report, "PadA").features[0];
    let copied = derive["bodies"][0].as_str().unwrap();
    assert!(copied.starts_with(a_body.as_str()), "{derive}");
    assert!(derive["links"][copied].is_object(), "{derive}");
    // Moved where FreeCAD puts it: the clone's 10 mm less the 40 mm the
    // occurrences put between A and B, the clone's expression driving it.
    let moved = &defs[1];
    assert_eq!(moved["type"], "move", "{moved}");
    let y = &moved["transform"]["y"];
    assert_eq!(number(&doc, y), -30.0, "{moved}");
    let id = doc.parameters().find(y.as_str().unwrap()).unwrap();
    assert_eq!(
        doc.parameters().get(id).unwrap().expression(),
        "Off - 40 mm"
    );
    assert_eq!(number(&doc, &moved["transform"]["x"]), 0.0);
}

#[test]
fn a_hole_at_a_face_drills_at_the_centre_of_its_circles() {
    // FreeCAD 1.x's hole whose profile is a planar face (`Pad.Face2`, the
    // pad's top) drills at the centres of the face's circles, along its
    // normal: the hole on that face, at that centre.
    let xml = document(&[
        (
            "PartDesign::Body",
            "Body",
            format!(
                "{}{}{}",
                shape("Body.brp"),
                links("Group", "App::PropertyLinkList", &["Sketch", "Pad", "Hole"]),
                link("Tip", "Hole")
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Sketch",
            rectangle_sketch(0.0, 0.0, 40.0, 30.0),
        ),
        (
            "PartDesign::Pad",
            "Pad",
            format!(
                "{}{}{}",
                link_sub("Profile", "Sketch", &[]),
                float("Length", 10.0),
                shape("Pad.brp")
            ),
        ),
        (
            "PartDesign::Hole",
            "Hole",
            format!(
                "{}{}{}{}{}{}{}{}",
                link_sub("Profile", "Pad", &["Face2"]),
                link("BaseFeature", "Pad"),
                float("Diameter", 6.0),
                float("Depth", 5.0),
                enumeration("DepthType", 0),
                enumeration("DrillPoint", 1),
                enumeration("HoleCutType", 0),
                shape("Hole.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("Body.brp", b"10 body"),
            ("Pad.brp", b"6 pad"),
            ("Hole.brp", b"10 hole"),
        ],
    );
    // (The mock gives every face of a body the curves listed: the top's
    // circle, found on the pad's body by its place among the faces.)
    let kernel = MockKernel::default();
    kernel
        .curves
        .borrow_mut()
        .push(mitcad_model::Curve3::Conic {
            center: [20.0, 15.0, 10.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 3.0,
            minor: 3.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        });
    let (doc, report) = import_with(file, Vec::new(), kernel, false);
    let hole = feature(&report, "Hole");
    assert_eq!(hole.outcome, ObjectOutcome::Parametric, "{hole:?}");
    let def = def_of(&doc, &hole.features[0]);
    assert_eq!(def["type"], "hole", "{def}");
    let at = &def["placement"];
    assert_eq!(at["type"], "face", "{def}");
    assert!(at["face"].as_str().unwrap().contains(":end("), "{def}");
    assert_eq!(at["points"], json!([[20.0, 15.0, 10.0]]), "{def}");
}

#[test]
fn assembly_joints_become_joints_where_the_parts_are() {
    // Four links of one block in an assembly, the first grounded: a Fixed
    // joint whose connectors meet, a Slider whose connectors are 30 mm
    // apart along their z axes, a Fixed joint whose z axes are opposed
    // (flipped), and a Distance joint (no MitCad kind).
    let kinds = [
        "Fixed",
        "Revolute",
        "Cylindrical",
        "Slider",
        "Ball",
        "Distance",
    ];
    let joint = |kind: usize, a: &str, pa: [f64; 3], b: &str, pb: [f64; 3], turn: f64| {
        format!(
            "{}{}{}{}{}",
            custom_enum("JointType", kind, &kinds),
            xlink_sub("Reference1", a, "Face1"),
            named_placement("Placement1", pa, [0.0, 0.0, 1.0], 0.0),
            xlink_sub("Reference2", b, "Face2"),
            named_placement("Placement2", pb, [1.0, 0.0, 0.0], turn)
        )
    };
    let at = |z: f64| placement([0.0, 0.0, z], [0.0, 0.0, 1.0], 0.0);
    let xml = document(&[
        ("Part::Box", "Block", shape("Block.brp")),
        (
            "Assembly::AssemblyObject",
            "Assembly",
            links(
                "Group",
                "App::PropertyLinkList",
                &["L1", "L2", "L3", "L4", "Joints"],
            ),
        ),
        (
            "App::Link",
            "L1",
            format!("{}{}", xlink("", "Block"), at(0.0)),
        ),
        (
            "App::Link",
            "L2",
            format!("{}{}", xlink("", "Block"), at(10.0)),
        ),
        (
            "App::Link",
            "L3",
            format!("{}{}", xlink("", "Block"), at(30.0)),
        ),
        (
            "App::Link",
            "L4",
            format!("{}{}", xlink("", "Block"), at(10.0)),
        ),
        (
            "Assembly::JointGroup",
            "Joints",
            links(
                "Group",
                "App::PropertyLinkList",
                &["Ground", "Fixed", "Slide", "Flipped", "Apart"],
            ),
        ),
        ("App::FeaturePython", "Ground", link("ObjectToGround", "L1")),
        (
            "App::FeaturePython",
            "Fixed",
            joint(0, "L1", [5.0, 5.0, 10.0], "L2", [5.0, 5.0, 0.0], 0.0),
        ),
        (
            "App::FeaturePython",
            "Slide",
            joint(3, "L1", [5.0, 5.0, 0.0], "L3", [5.0, 5.0, 0.0], 0.0),
        ),
        (
            "App::FeaturePython",
            "Flipped",
            joint(0, "L1", [5.0, 5.0, 10.0], "L4", [5.0, 5.0, 0.0], 180.0),
        ),
        (
            "App::FeaturePython",
            "Apart",
            joint(5, "L1", [5.0, 5.0, 10.0], "L2", [5.0, 5.0, 0.0], 0.0),
        ),
    ]);
    let file = fcstd(&xml, None, &[("Block.brp", b"6 block")]);
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    assert_eq!(item(&report, "Ground").outcome, ObjectOutcome::Included);
    let joint_def = |name: &str| -> serde_json::Value {
        let it = item(&report, name);
        // (Partial: the mock's faces give joints no frame, so the
        // connectors stay FreeCAD's frames, mitcad#1560.)
        assert_eq!(it.outcome, ObjectOutcome::Partial, "{it:?}");
        let note = it.note.as_deref().unwrap();
        assert!(note.contains("fixed in the part"), "{note}");
        let uid = note
            .split_whitespace()
            .find(|w| w.starts_with('F') && w.trim_end_matches(':')[1..].parse::<u32>().is_ok())
            .unwrap()
            .trim_end_matches(':');
        def_json(&doc, uid)
    };
    let fixed = joint_def("Fixed");
    assert_eq!(fixed["type"], "joint", "{fixed}");
    assert_eq!(fixed["kind"], "rigid", "{fixed}");
    assert!(fixed["flip"].is_null(), "{fixed}");
    assert_eq!(fixed["a"]["geometry"], "origin", "{fixed}");
    assert_eq!(
        fixed["a"]["frame_override"]["origin"],
        json!([5.0, 5.0, 10.0]),
        "{fixed}"
    );
    let slide = joint_def("Slide");
    assert_eq!(slide["kind"], "slider", "{slide}");
    assert!(slide["offset"].is_null(), "{slide}");
    let flipped = joint_def("Flipped");
    assert_eq!(flipped["kind"], "rigid", "{flipped}");
    assert_eq!(flipped["flip"], true, "{flipped}");
    let apart = item(&report, "Apart");
    assert_eq!(apart.outcome, ObjectOutcome::Skipped, "{apart:?}");
    assert!(
        apart.note.as_deref().unwrap().contains("a Distance joint"),
        "{apart:?}"
    );
    // Nothing moved: the block (at the top) and its four links where the
    // file places them.
    let zs: Vec<f64> = centres(&doc, "Block").iter().map(|c| c[2]).collect();
    assert_eq!(zs, [5.0, 5.0, 15.0, 15.0, 35.0]);
    // The grounded joint grounds its part, that one alone.
    let occurrences = &doc.assembly().occurrences;
    assert_eq!(occurrences.iter().filter(|o| o.grounded).count(), 1);
}

// Body placement expressions, joints on the picked elements, joint limits
// (mitcad#1560).

/// The definitions of the document's `move_occurrence` features, in
/// timeline order.
fn occurrence_moves(doc: &Document<MockKernel>) -> Vec<serde_json::Value> {
    let uids: Vec<String> = doc
        .features()
        .filter(|f| matches!(f.def, FeatureDef::MoveOccurrence(_)))
        .map(|f| f.uid.to_string())
        .collect();
    uids.iter().map(|uid| def_json(doc, uid)).collect()
}

/// Where the design shows a body's first instance.
fn shown_at(doc: &Document<MockKernel>, name: &str) -> [f64; 3] {
    doc.instances()
        .iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no instance of {name}"))
        .transform
        .translation
        .map(|v| (v * 1e6).round() / 1e6)
}

/// A parameter's expression by the name a definition gives it.
fn expression_of(doc: &Document<MockKernel>, v: &serde_json::Value) -> String {
    let name = v.as_str().unwrap_or_else(|| panic!("no parameter: {v}"));
    let id = doc.parameters().find(name).unwrap();
    doc.parameters().get(id).unwrap().expression().to_owned()
}

#[test]
fn a_body_s_position_driven_by_expressions_moves_its_occurrence() {
    // Body B is placed at x = Off (25) in part Head; Body Still is at the
    // origin, where an expression that gives 0 drives its z. Each is an
    // occurrence of its own component, moved by a move_occurrence of the
    // part by its expressions, and follows the parameter.
    let xml = document(&[
        (
            "App::VarSet",
            "VarSet",
            variable("Off", "Length", "<Float value=\"25\"/>"),
        ),
        (
            "App::Part",
            "Head",
            links("Group", "App::PropertyLinkList", &["B", "Still"]),
        ),
        (
            "PartDesign::Body",
            "B",
            format!(
                "{}{}{}{}{}",
                shape("B.brp"),
                links("Group", "App::PropertyLinkList", &["SketchB", "PadB"]),
                link("Tip", "PadB"),
                placement([25.0, 5.0, 0.0], [0.0, 0.0, 1.0], 0.0),
                expressions(&[(".Placement.Base.x", "VarSet.Off")])
            ),
        ),
        (
            "Sketcher::SketchObject",
            "SketchB",
            rectangle_sketch(0.0, 0.0, 40.0, 20.0),
        ),
        (
            "PartDesign::Pad",
            "PadB",
            format!(
                "{}{}{}",
                link_sub("Profile", "SketchB", &[]),
                float("Length", 5.0),
                shape("PadB.brp")
            ),
        ),
        (
            "PartDesign::Body",
            "Still",
            // (FreeCAD writes a Body's Placement also at the origin.)
            format!(
                "{}{}{}",
                shape("Still.brp"),
                placement([0.0; 3], [0.0, 0.0, 1.0], 0.0),
                expressions(&[(".Placement.Base.z", "VarSet.Off - 25 mm")])
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("B.brp", b"6 b"),
            ("PadB.brp", b"6 padb"),
            ("Still.brp", b"6 still"),
        ],
    );
    let (mut doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let row = expression_row(&report, "B", ".Placement.Base.x");
    assert_eq!(row.outcome, ExpressionOutcome::Expression, "{row:?}");
    assert_eq!(row.mitcad.as_deref(), Some("Off"), "{row:?}");
    let row = expression_row(&report, "Still", ".Placement.Base.z");
    assert_eq!(row.outcome, ExpressionOutcome::Expression, "{row:?}");
    let moves = occurrence_moves(&doc);
    assert_eq!(moves.len(), 2, "{moves:?}");
    // B's x is the parameter itself.
    let by = &moves[0]["transform"];
    assert_eq!(by["type"], "translate_xyz", "{by}");
    assert_eq!(by["x"], "Off", "{by}");
    assert_eq!(number(&doc, &by["y"]), 0.0, "{by}");
    assert_eq!(number(&doc, &by["z"]), 0.0, "{by}");
    let by = &moves[1]["transform"];
    assert_eq!(number(&doc, &by["z"]), 0.0, "{by}");
    assert_eq!(expression_of(&doc, &by["z"]), "Off - 25 mm", "{by}");
    // Where the file places them, and where the parameter moves them.
    assert_eq!(shown_at(&doc, "B"), [25.0, 5.0, 0.0]);
    assert_eq!(shown_at(&doc, "Still"), [0.0, 0.0, 0.0]);
    doc.set_parameter_expression("Off", "40 mm", None).unwrap();
    assert_eq!(shown_at(&doc, "B"), [40.0, 5.0, 0.0]);
    assert_eq!(shown_at(&doc, "Still"), [0.0, 0.0, 15.0]);
}

#[test]
fn a_clone_of_a_body_moved_by_an_expression_stays_where_the_clone_puts_it() {
    // A's position (y = Off) moves its occurrence, and the linked copy of
    // A in B with it: the clone's move takes A's expression off again, so
    // the copy stays where the clone's own placement (y = Off) puts it.
    let xml = document(&[
        (
            "App::VarSet",
            "VarSet",
            variable("Off", "Length", "<Float value=\"10\"/>"),
        ),
        (
            "App::Part",
            "Head",
            links("Group", "App::PropertyLinkList", &["A", "B"]),
        ),
        (
            "PartDesign::Body",
            "A",
            format!(
                "{}{}{}{}{}",
                shape("A.brp"),
                links("Group", "App::PropertyLinkList", &["SketchA", "PadA"]),
                link("Tip", "PadA"),
                placement([0.0, 10.0, 0.0], [0.0, 0.0, 1.0], 0.0),
                expressions(&[(".Placement.Base.y", "VarSet.Off")])
            ),
        ),
        (
            "Sketcher::SketchObject",
            "SketchA",
            rectangle_sketch(0.0, 0.0, 40.0, 20.0),
        ),
        (
            "PartDesign::Pad",
            "PadA",
            format!(
                "{}{}{}",
                link_sub("Profile", "SketchA", &[]),
                float("Length", 5.0),
                shape("PadA.brp")
            ),
        ),
        (
            "PartDesign::Body",
            "B",
            format!(
                "{}{}{}{}",
                shape("B.brp"),
                links("Group", "App::PropertyLinkList", &["Clone"]),
                link("Tip", "Clone"),
                placement([0.0, -30.0, 0.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "PartDesign::FeatureBase",
            "Clone",
            format!(
                "{}{}{}{}",
                link("BaseFeature", "A"),
                placement([0.0, 10.0, 0.0], [0.0, 0.0, 1.0], 0.0),
                expressions(&[(".Placement.Base.y", "VarSet.Off")]),
                shape("Clone.brp")
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[
            ("A.brp", b"6 a"),
            ("PadA.brp", b"6 pada"),
            ("B.brp", b"6 b"),
            ("Clone.brp", b"6 clone"),
        ],
    );
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let row = expression_row(&report, "A", ".Placement.Base.y");
    assert_eq!(row.outcome, ExpressionOutcome::Expression, "{row:?}");
    assert_eq!(occurrence_moves(&doc).len(), 1);
    let defs = defs_of(&doc, &report, "Clone");
    let moved = &defs[1];
    assert_eq!(moved["type"], "move", "{moved}");
    let y = &moved["transform"]["y"];
    assert_eq!(number(&doc, y), -30.0, "{moved}");
    assert_eq!(expression_of(&doc, y), "Off - Off - 30 mm", "{moved}");
}

/// An `App::PropertyAngle` of degrees.
fn angle(name: &str, degrees: f64) -> String {
    prop(
        name,
        "App::PropertyAngle",
        &format!("<Float value=\"{degrees}\"/>"),
    )
}

#[test]
fn joint_connectors_follow_their_elements_and_limits_come_along() {
    // Links of one block: an edge's connector is the edge's frame moved
    // along the edge to FreeCAD's connector (a shift); faces the mock gives
    // no frame keep FreeCAD's frames fixed, with why; a slider's length
    // limits come as they are, a revolute joint's angle limits turned round
    // (only so do they hold its turn of -30°).
    let kinds = [
        "Fixed",
        "Revolute",
        "Cylindrical",
        "Slider",
        "Ball",
        "Distance",
    ];
    let joint = |kind: usize, a: &str, sub: &str, pa: String, b: &str, pb: String| {
        format!(
            "{}{}{}{}{}",
            custom_enum("JointType", kind, &kinds),
            xlink_sub("Reference1", a, sub),
            pa.replacen("name=\"Placement\"", "name=\"Placement1\"", 1),
            xlink_sub("Reference2", b, sub),
            pb.replacen("name=\"Placement\"", "name=\"Placement2\"", 1)
        )
    };
    // At x = 5, z along x (and x along -z).
    let along_x = || placement([5.0, 0.0, 0.0], [0.0, 1.0, 0.0], 90.0);
    let at = |p: [f64; 3]| placement(p, [0.0, 0.0, 1.0], 0.0);
    let xml = document(&[
        ("Part::Feature", "Block", shape("Block.brp")),
        (
            "Assembly::AssemblyObject",
            "Assembly",
            links(
                "Group",
                "App::PropertyLinkList",
                &["L1", "L2", "L3", "L4", "Joints"],
            ),
        ),
        (
            "App::Link",
            "L1",
            format!("{}{}", xlink("", "Block"), at([0.0; 3])),
        ),
        (
            "App::Link",
            "L2",
            format!("{}{}", xlink("", "Block"), at([10.0, 0.0, 0.0])),
        ),
        (
            "App::Link",
            "L3",
            format!("{}{}", xlink("", "Block"), at([0.0, 0.0, 30.0])),
        ),
        (
            "App::Link",
            "L4",
            format!(
                "{}{}",
                xlink("", "Block"),
                placement([5.0, 5.0, 10.0], [0.0, 0.0, 1.0], 30.0)
            ),
        ),
        (
            "Assembly::JointGroup",
            "Joints",
            links(
                "Group",
                "App::PropertyLinkList",
                &["Ground", "Edge", "Slide", "Turn"],
            ),
        ),
        ("App::FeaturePython", "Ground", link("ObjectToGround", "L1")),
        (
            "App::FeaturePython",
            "Edge",
            joint(0, "L1", "Edge1", along_x(), "L2", along_x()),
        ),
        (
            "App::FeaturePython",
            "Slide",
            format!(
                "{}{}{}{}{}",
                joint(
                    3,
                    "L1",
                    "Face1",
                    at([5.0, 5.0, 0.0]),
                    "L3",
                    at([5.0, 5.0, 0.0])
                ),
                flag("EnableLengthMin", true),
                flag("EnableLengthMax", true),
                float("LengthMin", -50.0),
                float("LengthMax", 0.0)
            ),
        ),
        (
            "App::FeaturePython",
            "Turn",
            format!(
                "{}{}{}{}{}",
                joint(1, "L1", "Face1", at([5.0, 5.0, 10.0]), "L4", at([0.0; 3])),
                flag("EnableAngleMin", true),
                flag("EnableAngleMax", true),
                angle("AngleMin", 10.0),
                angle("AngleMax", 60.0)
            ),
        ),
    ]);
    let file = fcstd(&xml, None, &[("Block.brp", b"6 block")]);
    let (doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    let joint_def = |name: &str| -> (serde_json::Value, String, ObjectOutcome) {
        let it = item(&report, name);
        let note = it.note.clone().unwrap_or_default();
        let uid = note
            .split_whitespace()
            .find(|w| w.starts_with('F') && w.trim_end_matches(':')[1..].parse::<u32>().is_ok())
            .unwrap_or_else(|| panic!("{name} is no joint: {note}"))
            .trim_end_matches(':')
            .to_owned();
        (def_json(&doc, &uid), note, it.outcome)
    };
    // On the edge: its frame (at the edge's middle, z along it) shifted
    // 4.5 mm along z to FreeCAD's connector; the parts 10 mm apart along it.
    let (edge, note, outcome) = joint_def("Edge");
    assert_eq!(outcome, ObjectOutcome::Parametric, "{note}");
    assert_eq!(edge["kind"], "rigid", "{edge}");
    for side in ["a", "b"] {
        let origin = &edge[side];
        assert!(origin["geometry"]["edge"].is_string(), "{edge}");
        assert_eq!(
            origin["frame_override"],
            json!({"shift": [0.0, 0.0, 4.5]}),
            "{edge}"
        );
    }
    assert_eq!(number(&doc, &edge["offset"]), -10.0, "{edge}");
    assert!(
        note.contains("connector 1 on Edge1 of Block, following it"),
        "{note}"
    );
    // On faces the mock gives no frame: FreeCAD's frames, fixed, with why;
    // the slider's limits as they are.
    let (slide, note, outcome) = joint_def("Slide");
    assert_eq!(outcome, ObjectOutcome::Partial, "{note}");
    assert_eq!(slide["a"]["geometry"], "origin", "{slide}");
    assert!(
        note.contains("connector 1 is FreeCAD's frame, fixed in the part (Face1 of Block"),
        "{note}"
    );
    let tz = &slide["limits"]["tz"];
    assert_eq!(number(&doc, &tz["min"]), -50.0, "{slide}");
    assert_eq!(number(&doc, &tz["max"]), 0.0, "{slide}");
    // The revolute joint is turned -30° where the file places the parts:
    // its limits of 10° to 60° hold it turned round.
    let (turn, note, _) = joint_def("Turn");
    assert_eq!(turn["kind"], "revolute", "{turn}");
    let rz = &turn["limits"]["rz"];
    assert!(
        (number(&doc, &rz["min"]) + 60f64.to_radians()).abs() < 1e-9,
        "{turn} {note}"
    );
    assert!(
        (number(&doc, &rz["max"]) + 10f64.to_radians()).abs() < 1e-9,
        "{turn} {note}"
    );
    // Nothing moved.
    let centres = centres(&doc, "Block");
    for c in [[5.0, 5.0, 5.0], [15.0, 5.0, 5.0], [5.0, 5.0, 35.0]] {
        assert!(centres.contains(&c), "{centres:?}");
    }
}

#[test]
fn a_joint_on_a_face_of_a_body_in_a_linked_part_follows_a_face_on_its_surface() {
    // The joint picks `Core.Face2` through the link Roll of part RollPart:
    // a face of the Body Core (an occurrence of its own in the part) whose
    // boundary MitCad's body has otherwise (the stored face has a point
    // the body's faces do not, as a face a hole cut has other cut edges).
    // The connector is on the body's face of the same plane, shifted to
    // FreeCAD's connector.
    let kinds = ["Fixed", "Revolute"];
    let plane = mitcad_model::datum::SurfaceGeometry::Plane {
        origin: [0.0, 0.0, 10.0],
        normal: [0.0, 0.0, 1.0],
    };
    let kernel = MockKernel::default();
    // FreeCAD's stored shapes are read as F0; the bodies' base features
    // get uids of their own.
    kernel.named_curves.borrow_mut().insert(
        "F0:import(1)".to_owned(),
        mitcad_model::Curve3::Point([1.0, 2.0, 3.0]),
    );
    for k in 0..40 {
        kernel
            .surfaces
            .borrow_mut()
            .insert(format!("F{k}:import(1)"), plane.clone());
    }
    let xml = document(&[
        ("Part::Feature", "Block", shape("Block.brp")),
        (
            "App::Part",
            "RollPart",
            links("Group", "App::PropertyLinkList", &["Core"]),
        ),
        (
            "PartDesign::Body",
            "Core",
            format!(
                "{}{}",
                shape("Core.brp"),
                placement([0.0, 0.0, 5.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "Assembly::AssemblyObject",
            "Assembly",
            links("Group", "App::PropertyLinkList", &["L1", "Roll", "Joints"]),
        ),
        (
            "App::Link",
            "L1",
            format!(
                "{}{}",
                xlink("", "Block"),
                placement([0.0; 3], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "App::Link",
            "Roll",
            format!(
                "{}{}",
                xlink("", "RollPart"),
                placement([0.0; 3], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
        (
            "Assembly::JointGroup",
            "Joints",
            links("Group", "App::PropertyLinkList", &["Ground", "OnFace"]),
        ),
        ("App::FeaturePython", "Ground", link("ObjectToGround", "L1")),
        (
            "App::FeaturePython",
            "OnFace",
            format!(
                "{}{}{}{}{}",
                custom_enum("JointType", 0, &kinds),
                xlink_sub("Reference1", "L1", "Face1"),
                named_placement("Placement1", [5.0, 5.0, 10.0], [0.0, 0.0, 1.0], 0.0),
                xlink_sub("Reference2", "Roll", "Core.Face2"),
                named_placement("Placement2", [5.0, 5.0, 10.0], [0.0, 0.0, 1.0], 0.0)
            ),
        ),
    ]);
    let file = fcstd(
        &xml,
        None,
        &[("Block.brp", b"6 block"), ("Core.brp", b"6 core")],
    );
    let (doc, report) = import_with(file, Vec::new(), kernel, false);
    let it = item(&report, "OnFace");
    let note = it.note.clone().unwrap_or_default();
    let uid = note
        .split_whitespace()
        .find(|w| w.starts_with('F') && w.trim_end_matches(':')[1..].parse::<u32>().is_ok())
        .unwrap_or_else(|| panic!("no joint: {note}"))
        .trim_end_matches(':')
        .to_owned();
    let def = def_json(&doc, &uid);
    assert_eq!(def["kind"], "rigid", "{def}");
    // Side b: the Body's face on the stored face's plane, through the
    // link's and the Body's occurrences, its frame (the plane's origin, z
    // up) shifted to FreeCAD's connector at (5, 5, 10).
    let b = &def["b"];
    assert_eq!(
        b["occurrence"].as_str().unwrap().split('/').count(),
        2,
        "{def}"
    );
    let face = b["geometry"]["face"].as_str().unwrap();
    assert!(
        face.ends_with(":import(1)") && !face.starts_with("F0:"),
        "{def}"
    );
    assert_eq!(
        b["frame_override"],
        json!({"shift": [5.0, 5.0, 0.0]}),
        "{def}"
    );
    assert!(
        note.contains("connector 2 on Face2 of Core, following it"),
        "{note}"
    );
    // The parts where the file places them: 5 mm apart along z.
    assert_eq!(number(&doc, &def["offset"]), -5.0, "{def}");
}

#[test]
fn a_coordinate_system_s_driven_offset_moves_the_sketch_on_its_plane() {
    // (mitcad#1930) A bend's profile sketch lies on the XZ plane of a
    // local coordinate system whose attachment offset along x is
    // `-VarSet.Radius`: the sketch's place on its plane is that
    // expression, so a new radius moves the profile with it.
    let xml = document(&[
        (
            "App::VarSet",
            "VarSet",
            variable("Radius", "Length", "<Float value=\"45\"/>"),
        ),
        (
            "Part::LocalCoordinateSystem",
            "LCS",
            format!(
                "{}{}{}{}",
                links("OriginFeatures", "App::PropertyLinkList", &["XZ_Plane001"]),
                named_placement("AttachmentOffset", [-45.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0),
                placement([-45.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0),
                expressions(&[(".AttachmentOffset.Base.x", "-VarSet.Radius")])
            ),
        ),
        (
            "App::Plane",
            "XZ_Plane001",
            format!(
                "{}{}",
                prop(
                    "Role",
                    "App::PropertyString",
                    "<String value=\"XZ_Plane\"/>",
                ),
                placement([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0)
            ),
        ),
        (
            "Sketcher::SketchObject",
            "Profile",
            format!(
                "{}{}{}{}",
                prop(
                    "AttachmentSupport",
                    "App::PropertyLinkSubList",
                    "<LinkSubList count=\"1\"><Link obj=\"LCS\" sub=\"XZ_Plane001\"/></LinkSubList>"
                ),
                enumeration("MapMode", 5),
                geometry(&[segment([0.0, 0.0], [5.0, 0.0], false)]),
                placement([-45.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0)
            ),
        ),
        (
            "App::Origin",
            "Origin",
            links("OriginFeatures", "App::PropertyLinkList", &["XY_Plane"]),
        ),
        (
            "App::Plane",
            "XY_Plane",
            placement([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0),
        ),
    ]);
    let file = fcstd(&xml, None, &[]);
    let (mut doc, report) = import_with(file, Vec::new(), MockKernel::default(), false);
    // Neither the VarSet (its value is a parameter) nor the coordinate
    // system (the sketch on its plane carries it) is a skipped object
    // (mitcad#1960), nor an origin and its plane, which MitCad has itself.
    for name in ["VarSet", "LCS"] {
        let it = item(&report, name);
        assert_eq!(it.outcome, ObjectOutcome::Included, "{it:?}");
    }
    assert_eq!(report.counts().get(&ObjectOutcome::Skipped), None);
    // The offset's expression is carried, by the sketch.
    let row = expression_row(&report, "LCS", ".AttachmentOffset.Base.x");
    assert_eq!(row.outcome, ExpressionOutcome::Expression, "{row:?}");
    let sketch = report
        .sketches
        .iter()
        .find(|s| s.object == "Profile")
        .unwrap();
    assert!(
        sketch
            .notes
            .iter()
            .any(|n| n.contains("by its coordinate system's attachment offset")),
        "{sketch:?}"
    );
    let def = sketch_def(&doc, &report, "Profile");
    assert_eq!(def["plane"], "xz", "{def}");
    let x = &def["placement"]["x"];
    assert_eq!(number(&doc, x), -45.0, "{def}");
    let id = doc.parameters().find(x.as_str().unwrap()).unwrap();
    assert!(
        doc.parameters()
            .get(id)
            .unwrap()
            .expression()
            .contains("Radius"),
        "{def}"
    );
    assert!(def["placement"].get("y").is_none(), "{def}");
    assert!(def["placement"].get("offset").is_none(), "{def}");
    let uid = feature_uid(sketch.feature.as_deref().unwrap());
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
    let frame = doc.sketch_output(uid).unwrap().frame;
    assert!(near(frame.origin, [-45.0, 0.0, 0.0]), "{frame:?}");
    assert!(near(frame.x_axis, [1.0, 0.0, 0.0]), "{frame:?}");
    assert!(near(frame.y_axis, [0.0, 0.0, 1.0]), "{frame:?}");

    // A new radius moves it along x, on the same plane.
    doc.set_parameter_expression("Radius", "50 mm", None)
        .unwrap();
    assert!(doc.status(uid).and_then(|s| s.error()).is_none());
    let frame = doc.sketch_output(uid).unwrap().frame;
    assert!(near(frame.origin, [-50.0, 0.0, 0.0]), "{frame:?}");
    assert!(near(frame.y_axis, [0.0, 0.0, 1.0]), "{frame:?}");
}

#[test]
fn freecad_0_21_growing_helices_take_its_construction() {
    // mitcad#2818: FreeCAD 0.21 builds a growing helix along another path
    // and frame than 1.0 and 1.1, so a file it saved gets its construction:
    // a reversed helix narrowing at 8 degrees and a left-handed one growing
    // 0.5 a turn (Mode height-turns-growth), as in the files that fell back.
    let body = |name: &str, profile: &str, helix: &str| {
        (
            "PartDesign::Body",
            name.to_owned(),
            format!(
                "{}{}{}",
                shape(&format!("{name}.brp")),
                links("Group", "App::PropertyLinkList", &[profile, helix]),
                link("Tip", helix)
            ),
        )
    };
    let objects = [
        body("Narrowing", "NarrowingProfile", "NarrowingHelix"),
        (
            "Sketcher::SketchObject",
            "NarrowingProfile".to_owned(),
            geometry(&[round([10.0, 80.0], 1.0)]),
        ),
        (
            "PartDesign::AdditiveHelix",
            "NarrowingHelix".to_owned(),
            format!(
                "{}{}{}{}{}{}{}{}",
                link_sub("Profile", "NarrowingProfile", &[]),
                link_sub("ReferenceAxis", "NarrowingProfile", &["V_Axis"]),
                float("Pitch", 4.0),
                float("Height", 12.0),
                float("Angle", -8.0),
                flag("Reversed", true),
                enumeration("Mode", 0),
                shape("NarrowingHelix.brp")
            ),
        ),
        body("GrowingLeft", "GrowingLeftProfile", "GrowingLeftHelix"),
        (
            "Sketcher::SketchObject",
            "GrowingLeftProfile".to_owned(),
            geometry(&[round([8.0, 120.0], 1.0)]),
        ),
        (
            "PartDesign::AdditiveHelix",
            "GrowingLeftHelix".to_owned(),
            format!(
                "{}{}{}{}{}{}{}{}",
                link_sub("Profile", "GrowingLeftProfile", &[]),
                link_sub("ReferenceAxis", "GrowingLeftProfile", &["V_Axis"]),
                float("Height", 15.0),
                float("Turns", 3.0),
                float("Growth", 0.5),
                flag("LeftHanded", true),
                enumeration("Mode", 3),
                shape("GrowingLeftHelix.brp")
            ),
        ),
    ];
    let objects: Vec<(&str, &str, String)> = objects
        .iter()
        .map(|(t, n, p)| (*t, n.as_str(), p.clone()))
        .collect();
    let files: &[(&str, &[u8])] = &[
        ("Narrowing.brp", b"5 narrowing"),
        ("NarrowingHelix.brp", b"5 narrowing helix"),
        ("GrowingLeft.brp", b"5 growing"),
        ("GrowingLeftHelix.brp", b"5 growing helix"),
    ];
    let saved_by = |version: &str| {
        let xml = document(&objects).replace("1.0R39319 (Git)", version);
        let (doc, report) = import_with(
            fcstd(&xml, None, files),
            Vec::new(),
            MockKernel::default(),
            false,
        );
        let def = |name: &str| {
            let it = feature(&report, name);
            assert_eq!(it.outcome, ObjectOutcome::Parametric, "{it:?}");
            defs_of(&doc, &report, name).pop().unwrap()
        };
        (def("NarrowingHelix"), def("GrowingLeftHelix"))
    };
    let (narrowing, left) = saved_by("0.21R33771 (Git)");
    // Reversed: down the axis; narrowing: the pitch times the tangent of
    // the angle; left-handed, growing by the file's growth.
    assert_eq!(narrowing["type"], "helix", "{narrowing}");
    assert_eq!(narrowing["flip"], true, "{narrowing}");
    assert_eq!(narrowing["construction"], "freecad_0_21", "{narrowing}");
    assert_eq!(left["left_handed"], true, "{left}");
    assert_eq!(left["construction"], "freecad_0_21", "{left}");
    // The same helices saved by 1.0 (and 1.1) take 1.0's construction.
    let (narrowing, left) = saved_by("1.0R39319 (Git)");
    assert_eq!(narrowing["construction"], "freecad", "{narrowing}");
    assert_eq!(left["construction"], "freecad", "{left}");
    // The rule: before 1.0 (a known version) 0.21's.
    use mitcad_freecad::version::Version;
    for (text, construction) in [
        ("0.21R33771 (Git)", "freecad_0_21"),
        ("0.20.2R29603 (Git)", "freecad_0_21"),
        ("1.0.2R39319 (Git)", "freecad"),
        ("1.1.4R44000 (Git)", "freecad"),
        ("", "freecad"),
    ] {
        assert_eq!(
            features::helix_construction(&Version::parse(text)),
            construction,
            "{text}"
        );
    }
}

#[test]
fn a_symmetry_about_a_point_is_the_symmetry_about_a_center() {
    // (mitcad#3455) FreeCAD's Symmetric of two points about a third point
    // is MitCad's Symmetry about a center: no construction line, no
    // Midpoint. Two lines' ends a half turn apart about the origin, and two
    // points about a sketch point.
    let sketch = format!(
        "{}{}{}",
        placement([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0),
        geometry(&[
            segment([2.0, 1.0], [6.0, 4.0], false),
            segment([-6.0, -4.0], [-2.0, -1.0], false),
            sketch_point([10.0, 0.0], false),
            sketch_point([14.0, 2.0], false),
            sketch_point([6.0, -2.0], false),
        ]),
        constraints(&[
            constrain(14, 0.0, &[(0, 1), (1, 2), (-1, 1)], "", true),
            constrain(14, 0.0, &[(0, 2), (1, 1), (-1, 1)], "", true),
            constrain(14, 0.0, &[(3, 1), (4, 1), (2, 1)], "", true),
        ])
    );
    let xml = document(&[("Sketcher::SketchObject", "Turned", sketch)]);
    let (doc, report) = import_with(
        fcstd(&xml, None, &[]),
        Vec::new(),
        MockKernel::default(),
        false,
    );
    let s = &report.sketches[0];
    assert_eq!(s.outcome, ObjectOutcome::Parametric, "{s:?}");
    assert!(s.dropped.is_empty(), "{:?}", s.dropped);
    let def = sketch_def(&doc, &report, "Turned");
    let entities = def["entities"].as_array().unwrap();
    assert!(
        entities.iter().all(|e| e["construction"] != true),
        "no helper line: {entities:?}"
    );
    let id_at = |at: [f64; 2]| -> serde_json::Value {
        let close = |e: &serde_json::Value, key: &str| {
            e[key].as_array().is_some_and(|v| {
                (v[0].as_f64().unwrap() - at[0]).abs() < 1e-9
                    && (v[1].as_f64().unwrap() - at[1]).abs() < 1e-9
            })
        };
        entities
            .iter()
            .find(|e| e["type"] == "point" && close(e, "at"))
            .map(|e| e["id"].clone())
            .unwrap_or_else(|| panic!("no point at {at:?}: {entities:?}"))
    };
    let root = id_at([0.0, 0.0]);
    let constraints = def["constraints"].as_array().unwrap();
    assert!(
        constraints.iter().all(|c| c["type"] != "midpoint"),
        "{constraints:?}"
    );
    let symmetric: Vec<&serde_json::Value> = constraints
        .iter()
        .filter(|c| c["type"] == "symmetric")
        .collect();
    assert_eq!(symmetric.len(), 3, "{constraints:?}");
    // About the origin's point, then about the sketch point.
    assert_eq!(symmetric[0]["axis"], root, "{:?}", symmetric[0]);
    assert_eq!(symmetric[1]["axis"], root, "{:?}", symmetric[1]);
    assert_eq!(
        symmetric[2]["axis"],
        id_at([10.0, 0.0]),
        "{:?}",
        symmetric[2]
    );
    assert_eq!(symmetric[2]["a"], id_at([14.0, 2.0]), "{:?}", symmetric[2]);
    assert_eq!(symmetric[2]["b"], id_at([6.0, -2.0]), "{:?}", symmetric[2]);
}
