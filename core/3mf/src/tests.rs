// SPDX-License-Identifier: MIT
use super::*;

/// A cube of side `size` with its lower corner at `at`, its triangles
/// facing outwards.
fn cube(at: [f64; 3], size: f64) -> Mesh {
    let vertices = (0..8)
        .map(|i| {
            [
                at[0] + size * f64::from(i & 1),
                at[1] + size * f64::from((i >> 1) & 1),
                at[2] + size * f64::from((i >> 2) & 1),
            ]
        })
        .collect();
    let quads = [
        [0, 2, 3, 1], // bottom (-z)
        [4, 5, 7, 6], // top
        [0, 1, 5, 4], // -y
        [2, 6, 7, 3], // +y
        [0, 4, 6, 2], // -x
        [1, 3, 7, 5], // +x
    ];
    let triangles = quads
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    Mesh {
        vertices,
        triangles,
        triangle_colors: Vec::new(),
        triangle_paint: Vec::new(),
    }
}

fn part(name: &str, mesh: Mesh, color: Option<[f64; 3]>, placements: Vec<Placement>) -> Part {
    Part {
        name: name.to_owned(),
        color,
        mesh,
        placements,
        metadata: Vec::new(),
    }
}

fn model_xml(data: &[u8]) -> String {
    let archive = mitcad_zip::Archive::new(data.to_vec()).unwrap();
    String::from_utf8(archive.read_by_name("3D/3dmodel.model").unwrap()).unwrap()
}

#[test]
fn mesh_volume_closedness_and_placement() {
    let mesh = cube([1.0, 2.0, 3.0], 2.0);
    assert!((mesh.volume() - 8.0).abs() < 1e-12);
    assert_eq!(mesh.check_closed(), Ok(()));
    let mut open = mesh.clone();
    open.triangles.pop();
    assert!(
        open.check_closed()
            .unwrap_err()
            .contains("not shared by exactly two")
    );
    let mut turned = mesh.clone();
    turned.triangles[0].swap(1, 2);
    assert!(turned.check_closed().is_err());
    let mut degenerate = mesh.clone();
    degenerate.triangles[0] = [0, 0, 1];
    assert!(
        degenerate
            .check_closed()
            .unwrap_err()
            .contains("uses a vertex twice")
    );
    // A mirror keeps the triangles facing outwards.
    let mirror = Placement {
        linear: [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.0; 3],
    };
    let mirrored = mesh.placed(&mirror);
    assert!((mirrored.volume() - 8.0).abs() < 1e-12);
    assert_eq!(mirrored.vertices[0], [-1.0, 2.0, 3.0]);
}

#[test]
fn placements_in_3mf_form() {
    // A quarter turn about z, then 10 along x: (1, 0, 0) goes to (10, 1, 0).
    let turn = Placement {
        linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [10.0, 0.0, 0.0],
    };
    assert_eq!(turn.apply([1.0, 0.0, 0.0]), [10.0, 1.0, 0.0]);
    let m = turn.to_3mf();
    // 3MF: p' = p * M with p a row vector and the translation last.
    let p = [1.0, 0.0, 0.0];
    let mapped: [f64; 3] =
        std::array::from_fn(|c| p[0] * m[c] + p[1] * m[3 + c] + p[2] * m[6 + c] + m[9 + c]);
    assert_eq!(mapped, [10.0, 1.0, 0.0]);
    assert_eq!(Placement::from_3mf(m), turn);
    // (1, 0, 0) -> (10, 1, 0) -> (9, 10, 0).
    let twice = turn.after(&turn);
    assert_eq!(twice.apply([1.0, 0.0, 0.0]), [9.0, 10.0, 0.0]);
}

#[test]
fn numbers_have_six_decimals_at_most_in_millimetres() {
    use crate::Unit;
    use crate::write::number_for_tests;
    let number = |value: f64| number_for_tests(value, Unit::Millimeter.decimals());
    assert_eq!(number(12.5), "12.5");
    assert_eq!(number(-0.000125), "-0.000125");
    assert_eq!(number(1.0 / 3.0), "0.333333");
    assert_eq!(number(-0.0000004), "0");
    assert_eq!(number(100.0), "100");
    assert_eq!(number(1e-7), "0");
    // Coarser units keep a nanometre (mitcad#734): 20 mm in inches.
    assert_eq!(
        number_for_tests(20.0 / 25.4, Unit::Inch.decimals()),
        "0.78740157"
    );
}

#[test]
fn writes_one_object_of_parts_and_reads_it_back() {
    let shift = Placement {
        translation: [30.0, 0.0, 5.0],
        ..Placement::IDENTITY
    };
    let model = Model {
        name: "Bracket & <plate>".to_owned(),
        application: "Mitcad 0.0.1".to_owned(),
        parts: vec![
            part(
                "Body1",
                cube([0.0; 3], 10.0),
                Some([1.0, 0.5, 0.0]),
                vec![Placement::IDENTITY],
            ),
            part(
                "Pin \"A\"",
                cube([0.0; 3], 2.0),
                None,
                vec![shift, Placement::IDENTITY],
            ),
            part(
                "Body3",
                cube([20.0, 0.0, 0.0], 5.0),
                Some([0.2, 0.4, 0.8]),
                vec![Placement::IDENTITY],
            ),
        ],
        ..Model::default()
    };
    let data = write(&model).unwrap();
    assert_eq!(&data[..2], b"PK");
    let xml = model_xml(&data);
    assert!(xml.contains("<model unit=\"millimeter\""));
    assert!(xml.contains(&format!("xmlns=\"{CORE_NAMESPACE}\"")));
    assert!(xml.contains("<metadata name=\"Application\">Mitcad 0.0.1</metadata>"));
    assert!(xml.contains("<base name=\"Body1\" displaycolor=\"#FF8000FF\"/>"));
    assert!(xml.contains("<base name=\"Body3\" displaycolor=\"#3366CCFF\"/>"));
    assert!(xml.contains("<object id=\"2\" type=\"model\" name=\"Body1\" pid=\"1\" pindex=\"0\">"));
    assert!(xml.contains("<object id=\"3\" type=\"model\" name=\"Pin &quot;A&quot;\">"));
    assert!(xml.contains("<object id=\"4\" type=\"model\" name=\"Body3\" pid=\"1\" pindex=\"1\">"));
    assert!(xml.contains("<object id=\"5\" type=\"model\" name=\"Bracket &amp; &lt;plate&gt;\">"));
    assert!(xml.contains("<component objectid=\"3\" transform=\"1 0 0 0 1 0 0 0 1 30 0 5\"/>"));
    assert!(xml.contains("<component objectid=\"2\"/>"));
    // One build item: the object of components.
    assert_eq!(xml.matches("<item ").count(), 1);
    assert!(xml.contains("<item objectid=\"5\"/>"));

    let back = read(&data).unwrap();
    assert_eq!(back.name, "Bracket & <plate>");
    assert_eq!(back.parts.len(), 3);
    assert_eq!(back.parts[0].name, "Body1");
    assert_eq!(back.parts[0].color, Some([1.0, 128.0 / 255.0, 0.0]));
    assert_eq!(back.parts[1].name, "Pin \"A\"");
    assert_eq!(back.parts[1].color, None);
    assert_eq!(back.parts[1].placements, vec![shift, Placement::IDENTITY]);
    for (written, read) in model.parts.iter().zip(&back.parts) {
        assert_eq!(read.mesh, written.mesh);
        assert!((read.mesh.volume() - written.mesh.volume()).abs() < 1e-9);
    }
}

#[test]
fn rejects_what_the_core_specification_does_not_allow() {
    let good = Model {
        name: "Part".to_owned(),
        application: String::new(),
        parts: vec![part(
            "Body1",
            cube([0.0; 3], 1.0),
            None,
            vec![Placement::IDENTITY],
        )],
        ..Model::default()
    };
    let data = write(&good).unwrap();
    assert!(read(&data).is_ok());
    let xml = model_xml(&data);
    let package = |model: &str| {
        let mut zip = mitcad_zip::Writer::new();
        let archive = mitcad_zip::Archive::new(data.clone()).unwrap();
        for name in ["[Content_Types].xml", "_rels/.rels"] {
            zip.add(
                name,
                &archive.read_by_name(name).unwrap(),
                mitcad_zip::Method::Stored,
            )
            .unwrap();
        }
        zip.add(
            "3D/3dmodel.model",
            model.as_bytes(),
            mitcad_zip::Method::Stored,
        )
        .unwrap();
        zip.finish().unwrap()
    };
    let fails = |model: String, text: &str| {
        let error = read(&package(&model)).unwrap_err().to_string();
        assert!(error.contains(text), "{error} (expected: {text})");
    };
    // A triangle turned round, one left out, an index out of range.
    fails(
        xml.replacen(
            "v1=\"0\" v2=\"2\" v3=\"3\"",
            "v1=\"0\" v2=\"3\" v3=\"2\"",
            1,
        ),
        "opposite directions",
    );
    fails(
        xml.replacen("<triangle v1=\"0\" v2=\"2\" v3=\"3\"/>", "", 1),
        "opposite directions",
    );
    fails(
        xml.replacen(
            "v1=\"0\" v2=\"2\" v3=\"3\"",
            "v1=\"0\" v2=\"2\" v3=\"9\"",
            1,
        ),
        "beyond the 8 vertices",
    );
    // References, units, extensions, the namespace.
    fails(
        xml.replace("<item objectid=\"3\"/>", "<item objectid=\"7\"/>"),
        "object 7, which is not defined",
    );
    fails(
        xml.replace("unit=\"millimeter\"", "unit=\"furlong\""),
        "unknown unit",
    );
    fails(
        xml.replace("<model ", "<model requiredextensions=\"p\" "),
        "which the file does not declare",
    );
    fails(
        xml.replace(CORE_NAMESPACE, "http://example.invalid/3mf"),
        "not a 3MF core <model>",
    );
    fails(xml.replace("<item objectid=\"3\"/>", ""), "no items");
    // Every triangle turned round: closed, but facing inwards.
    let inside_out = Model {
        parts: vec![part(
            "Body1",
            Mesh {
                triangles: cube([0.0; 3], 1.0)
                    .triangles
                    .iter()
                    .map(|&[a, b, c]| [a, c, b])
                    .collect(),
                ..cube([0.0; 3], 1.0)
            },
            None,
            vec![Placement::IDENTITY],
        )],
        ..good.clone()
    };
    let error = read(&write(&inside_out).unwrap()).unwrap_err().to_string();
    assert!(error.contains("face inwards"), "{error}");
    // Inches are read in millimetres.
    let inches = read(&package(
        &xml.replace("unit=\"millimeter\"", "unit=\"inch\""),
    ))
    .unwrap();
    assert!((inches.parts[0].mesh.volume() - 25.4f64.powi(3)).abs() < 1e-6);
    // Nothing to write.
    assert!(write(&Model::default()).is_err());
}

#[test]
fn settings_go_with_the_model_and_read_back() {
    let mut body = part(
        "Body1",
        cube([0.0; 3], 10.0),
        None,
        vec![Placement::IDENTITY],
    );
    body.metadata = vec![("cura:extruder_nr".to_owned(), "1".to_owned())];
    let model = Model {
        name: "Settings".to_owned(),
        application: "BambuStudio-02.00.00.00".to_owned(),
        parts: vec![body],
        metadata: vec![("BambuStudio:3mfVersion".to_owned(), "1".to_owned())],
        namespaces: vec![
            (
                "BambuStudio".to_owned(),
                "http://schemas.bambulab.com/package/2021".to_owned(),
            ),
            (
                "cura".to_owned(),
                "http://software.ultimaker.com/xml/cura/3mf/2015/10".to_owned(),
            ),
        ],
        files: vec![(
            "Metadata/project_settings.config".to_owned(),
            b"{\"layer_height\": \"0.2\"}".to_vec(),
        )],
        unit: Unit::Millimeter,
        objects: Vec::new(),
        modifiers: Vec::new(),
    };
    let data = write(&model).unwrap();
    let xml = model_xml(&data);
    assert!(xml.contains("xmlns:BambuStudio=\"http://schemas.bambulab.com/package/2021\""));
    assert!(xml.contains("<metadata name=\"BambuStudio:3mfVersion\">1</metadata>"));
    assert!(xml.contains(
        "<metadata name=\"cura:extruder_nr\" preserve=\"true\" type=\"xs:string\">1</metadata>"
    ));
    // The geometry reads as before.
    assert_eq!(read(&data).unwrap().parts.len(), 1);
    // The settings read back without it.
    let package = read_package(&data).unwrap();
    assert_eq!(
        package.metadata("Application"),
        Some("BambuStudio-02.00.00.00")
    );
    assert_eq!(package.metadata("BambuStudio:3mfVersion"), Some("1"));
    assert_eq!(
        package.file("Metadata/project_settings.config"),
        Some(&b"{\"layer_height\": \"0.2\"}"[..])
    );
    let body = package.objects.iter().find(|o| o.name == "Body1").unwrap();
    assert_eq!(
        body.metadata,
        vec![("cura:extruder_nr".to_owned(), "1".to_owned())]
    );
    // Other files have a content type, and paths outside the package are
    // refused.
    let types = String::from_utf8(
        mitcad_zip::Archive::new(data.clone())
            .unwrap()
            .read_by_name("[Content_Types].xml")
            .unwrap(),
    )
    .unwrap();
    assert!(types.contains("<Default Extension=\"config\""));
    let outside = Model {
        files: vec![("../escape.config".to_owned(), Vec::new())],
        ..model.clone()
    };
    assert!(write(&outside).is_err());
}

#[test]
fn a_model_in_another_unit_reads_back_in_millimetres() {
    // A cube of 1 inch, moved by 2 inches (mitcad#734).
    let model = Model {
        name: "Inches".to_owned(),
        parts: vec![part(
            "Body1",
            cube([0.0; 3], 1.0),
            None,
            vec![Placement {
                translation: [2.0, 0.0, 0.0],
                ..Placement::IDENTITY
            }],
        )],
        unit: Unit::Inch,
        ..Model::default()
    };
    let data = write(&model).unwrap();
    assert!(model_xml(&data).contains("<model unit=\"inch\""));
    let read = read(&data).unwrap();
    assert_eq!(read.unit, Unit::Millimeter);
    assert!((read.parts[0].mesh.volume() - 25.4f64.powi(3)).abs() < 1e-6);
    assert!((read.parts[0].placements[0].translation[0] - 50.8).abs() < 1e-9);
    for (unit, name) in [
        (Unit::Micron, "micron"),
        (Unit::Millimeter, "millimeter"),
        (Unit::Centimeter, "centimeter"),
        (Unit::Meter, "meter"),
        (Unit::Foot, "foot"),
    ] {
        assert_eq!(unit.as_str(), name);
    }
}

#[test]
fn several_objects_are_build_items_of_their_own_and_read_back() {
    // A nut placed three times (mitcad#856): two objects of one placement
    // each, a third of the last placement and the washer's.
    let at = |x: f64| Placement {
        translation: [x, 0.0, 0.0],
        ..Placement::IDENTITY
    };
    let model = Model {
        name: "Nuts".to_owned(),
        parts: vec![
            part(
                "Nut",
                cube([0.0; 3], 5.0),
                None,
                vec![at(0.0), at(10.0), at(20.0)],
            ),
            part("Washer", cube([0.0; 3], 2.0), None, vec![at(30.0)]),
        ],
        objects: vec![
            BuildObject {
                name: "Nut (Nut:1)".to_owned(),
                components: vec![(0, 0)],
            },
            BuildObject {
                name: "Nut (Nut:2)".to_owned(),
                components: vec![(0, 1)],
            },
            BuildObject {
                name: "Rest".to_owned(),
                components: vec![(0, 2), (1, 0)],
            },
        ],
        ..Model::default()
    };
    let data = write(&model).unwrap();
    let xml = model_xml(&data);
    assert_eq!(xml.matches("<item ").count(), 3);
    for id in [4, 5, 6] {
        assert!(xml.contains(&format!("<item objectid=\"{id}\"/>")), "{xml}");
    }
    assert_eq!(build_object_id(2, 0), assembly_object_id(2));
    assert!(xml.contains("<object id=\"5\" type=\"model\" name=\"Nut (Nut:2)\">"));
    let back = read(&data).unwrap();
    assert_eq!(back.objects, model.objects);
    assert_eq!(back.parts[0].placements, model.parts[0].placements);
    // One object reads back as the model's one.
    let one = Model {
        objects: Vec::new(),
        ..model.clone()
    };
    assert!(read(&write(&one).unwrap()).unwrap().objects.is_empty());
    // An object of a placement that is not there is refused.
    let wrong = Model {
        objects: vec![BuildObject {
            name: "Wrong".to_owned(),
            components: vec![(0, 3)],
        }],
        ..model.clone()
    };
    assert!(write(&wrong).is_err());
}

/// A package of `(name, bytes, declared)` entries, stored; an entry with a
/// `declared` size declares itself a deflate entry of that many bytes (in
/// its local header and the central directory), what a deflate run of its
/// bytes inflating to `declared` bytes would declare, without the test
/// holding them. Bytes of 0xff are no valid deflate stream, so a read that
/// got past the size checks would fail to inflate them.
fn declared_package(entries: &[(&str, &[u8], Option<u32>)]) -> Vec<u8> {
    let files: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|&(name, bytes, _)| (name, bytes))
        .collect();
    let mut zip = mitcad_zip::stored_zip(&files);
    let u16_at = |b: &[u8], at: usize| usize::from(u16::from_le_bytes([b[at], b[at + 1]]));
    let u32_at =
        |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
    let mut central = u32_at(&zip, zip.len() - 22 + 16);
    for &(_, _, declared) in entries {
        if let Some(declared) = declared {
            let local = u32_at(&zip, central + 42);
            for (method_at, size_at) in [(local + 8, local + 22), (central + 10, central + 24)] {
                zip[method_at..method_at + 2]
                    .copy_from_slice(&mitcad_zip::Method::Deflate.code().to_le_bytes());
                zip[size_at..size_at + 4].copy_from_slice(&declared.to_le_bytes());
            }
        }
        central += 46
            + u16_at(&zip, central + 28)
            + u16_at(&zip, central + 30)
            + u16_at(&zip, central + 32);
    }
    zip
}

#[test]
fn a_package_refuses_a_model_part_over_its_budget_before_reading_it() {
    // 1 GiB declared from 1 MiB: within the zip reader's expansion ratio
    // (1024:1) and its large entry limit, but over the package's budget.
    let run = vec![0xffu8; 1 << 20];
    let bomb = declared_package(&[("3D/3dmodel.model", run.as_slice(), Some(1 << 30))]);
    let archive = mitcad_zip::Archive::new(bomb.clone()).unwrap();
    assert_eq!(archive.entries()[0].size, 1 << 30);
    let error = read_package(&bomb).unwrap_err().to_string();
    assert!(
        error.contains("3D/3dmodel.model declares 1073741824 bytes, more than"),
        "{error}"
    );
    // The model part the relationships name, and the relationships
    // themselves, are held to the budget too.
    let rels = format!(
        "<Relationships><Relationship Target=\"/3D/other.model\" \
         Type=\"{MODEL_RELATIONSHIP}\"/></Relationships>"
    );
    let named = declared_package(&[
        ("_rels/.rels", rels.as_bytes(), None),
        ("3D/other.model", run.as_slice(), Some(1 << 30)),
    ]);
    let error = read_package(&named).unwrap_err().to_string();
    assert!(error.contains("3D/other.model declares"), "{error}");
    let relationships = declared_package(&[("_rels/.rels", run.as_slice(), Some(1 << 30))]);
    let error = read_package(&relationships).unwrap_err().to_string();
    assert!(error.contains("_rels/.rels declares"), "{error}");
}

#[test]
fn a_package_of_too_many_entries_is_refused() {
    let mut zip = mitcad_zip::Writer::new();
    for i in 0..5000 {
        zip.add(&format!("a{i}.json"), b"{}", mitcad_zip::Method::Stored)
            .unwrap();
    }
    let error = read_package(&zip.finish().unwrap())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("the package has 5000 entries, more than the limit"),
        "{error}"
    );
}

#[test]
fn a_package_whose_files_declare_too_much_in_all_is_refused() {
    // Five files of 60 MiB each, from 60 KiB each: each within the file
    // limit, together over the total, refused before any is read.
    let run = vec![0xffu8; 60 << 10];
    let names: Vec<String> = (0..5)
        .map(|i| format!("Metadata/plate_{i}.config"))
        .collect();
    let entries: Vec<(&str, &[u8], Option<u32>)> = names
        .iter()
        .map(|name| (name.as_str(), run.as_slice(), Some(60 << 20)))
        .collect();
    let error = read_package(&declared_package(&entries))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("the package's files declare 314572800 bytes, more than the limit"),
        "{error}"
    );
    // A file over the file limit is still left out, not an error.
    let big = vec![0xffu8; 70 << 10];
    let package = read_package(&declared_package(&[
        ("Metadata/big.config", big.as_slice(), Some(70 << 20)),
        ("Metadata/project_settings.config", &b"{}"[..], None),
    ]))
    .unwrap();
    assert_eq!(package.file("Metadata/big.config"), None);
    assert_eq!(
        package.file("Metadata/project_settings.config"),
        Some(&b"{}"[..])
    );
}

/// Damaged files (mitcad#939): every cut of a package is refused or reads
/// the model as written, and what is no zip archive is refused, by both
/// readers, never with a panic.
#[test]
fn cut_packages_and_other_files_are_refused() {
    let model = Model {
        name: "Cut".to_owned(),
        parts: vec![part(
            "Body1",
            cube([0.0; 3], 10.0),
            Some([1.0, 0.5, 0.0]),
            vec![Placement::IDENTITY],
        )],
        files: vec![(
            "Metadata/project_settings.config".to_owned(),
            b"{\"layer_height\": \"0.2\"}".to_vec(),
        )],
        ..Model::default()
    };
    let data = write(&model).unwrap();
    let whole = read(&data).unwrap();
    for cut in 0..data.len() {
        let prefix = &data[..cut];
        if let Ok(back) = read(prefix) {
            assert_eq!(back.parts, whole.parts, "cut at {cut}");
        }
        let _ = read_package(prefix);
    }
    for other in [
        &b""[..],
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\0\0",
    ] {
        assert!(read(other).is_err());
        assert!(read_package(other).is_err());
    }
}

/// A mesh as the XML of a 3MF `<mesh>`.
fn mesh_xml(mesh: &Mesh) -> String {
    let mut xml = String::from("<mesh><vertices>");
    for v in &mesh.vertices {
        xml.push_str(&format!(
            "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
            v[0], v[1], v[2]
        ));
    }
    xml.push_str("</vertices><triangles>");
    for t in &mesh.triangles {
        xml.push_str(&format!(
            "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
            t[0], t[1], t[2]
        ));
    }
    xml.push_str("</triangles></mesh>");
    xml
}

/// A package of the root model `root` (`3D/3dmodel.model`) and the other
/// files by path, as a slicer's project is laid out.
fn slicer_package(root: &str, files: &[(&str, String)]) -> Vec<u8> {
    let mut zip = mitcad_zip::Writer::new();
    let types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"model\" ContentType=\"{MODEL_CONTENT_TYPE}\"/>\
         <Default Extension=\"config\" ContentType=\"text/xml\"/></Types>"
    );
    let relationships = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel-1\" Type=\"{MODEL_RELATIONSHIP}\"/>\
         </Relationships>"
    );
    let stored = mitcad_zip::Method::Stored;
    zip.add("[Content_Types].xml", types.as_bytes(), stored)
        .unwrap();
    zip.add("_rels/.rels", relationships.as_bytes(), stored)
        .unwrap();
    zip.add("3D/3dmodel.model", root.as_bytes(), stored)
        .unwrap();
    for (path, text) in files {
        zip.add(path, text.as_bytes(), stored).unwrap();
    }
    zip.finish().unwrap()
}

/// A model part's XML with the Production extension required.
fn production_model(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"{CORE_NAMESPACE}\" \
         xmlns:p=\"{PRODUCTION_NAMESPACE}\" requiredextensions=\"p\">{body}</model>"
    )
}

/// A slicer's project (mitcad#2156): the root model places objects whose
/// meshes are in `3D/Objects/object_1.model` through the Production
/// extension's `p:path`; the meshes have no names, the settings file
/// names them; the colour is a base material of the other model part.
fn production_project() -> (Vec<u8>, String, String) {
    let objects = production_model(&format!(
        "<resources>\
         <basematerials id=\"1\"><base name=\"Signal red\" displaycolor=\"#FF0000FF\"/></basematerials>\
         <object id=\"2\" type=\"model\" pid=\"1\" pindex=\"0\">{}</object>\
         <object id=\"3\" type=\"model\" name=\"Pin\">{}</object>\
         </resources><build/>",
        mesh_xml(&cube([0.0; 3], 10.0)),
        mesh_xml(&cube([0.0; 3], 2.0)),
    ));
    let root = production_model(
        "<resources>\
         <object id=\"5\" type=\"model\"><components>\
         <component p:path=\"/3D/Objects/object_1.model\" objectid=\"2\"/>\
         <component p:path=\"/3D/Objects/object_1.model\" objectid=\"3\" \
         transform=\"1 0 0 0 1 0 0 0 1 20 0 0\"/>\
         </components></object>\
         <object id=\"6\" type=\"model\"><components>\
         <component p:path=\"/3D/Objects/object_1.model\" objectid=\"2\"/>\
         </components></object>\
         </resources><build>\
         <item objectid=\"5\" transform=\"1 0 0 0 1 0 0 0 1 0 0 5\"/>\
         <item objectid=\"6\" transform=\"0 1 0 -1 0 0 0 0 1 50 0 5\"/>\
         </build>",
    );
    let settings = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\
         <object id=\"5\"><metadata key=\"name\" value=\"Bracket\"/>\
         <part id=\"2\" subtype=\"normal_part\"><metadata key=\"name\" value=\"Plate\"/></part>\
         </object></config>"
        .to_owned();
    (
        slicer_package(
            &root,
            &[
                ("3D/Objects/object_1.model", objects.clone()),
                ("Metadata/model_settings.config", settings),
            ],
        ),
        root,
        objects,
    )
}

#[test]
fn production_components_place_objects_of_other_model_parts() {
    let (data, _, _) = production_project();
    let model = read(&data).unwrap();
    // The plate placed twice (by both objects), the pin once.
    assert_eq!(model.parts.len(), 2, "{:?}", model.parts);
    let plate = &model.parts[0];
    let pin = &model.parts[1];
    // The plate's name from the settings (its object's part), the pin's
    // its own.
    assert_eq!(plate.name, "Plate");
    assert_eq!(pin.name, "Pin");
    assert_eq!(plate.color, Some([1.0, 0.0, 0.0]));
    assert_eq!(pin.color, None);
    assert_eq!(plate.mesh, cube([0.0; 3], 10.0));
    let up = Placement {
        translation: [0.0, 0.0, 5.0],
        ..Placement::IDENTITY
    };
    // A quarter turn about z, 50 mm along x and 5 up.
    let turned = Placement {
        linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [50.0, 0.0, 5.0],
    };
    assert_eq!(plate.placements, vec![up, turned]);
    assert_eq!(
        pin.placements,
        vec![Placement {
            translation: [20.0, 0.0, 5.0],
            ..Placement::IDENTITY
        }]
    );
    // Two build items: two objects, named by the settings or by their id.
    assert_eq!(model.objects.len(), 2);
    assert_eq!(model.objects[0].name, "Bracket");
    assert_eq!(model.objects[0].components, vec![(0, 0), (1, 0)]);
    assert_eq!(model.objects[1].name, "Object 6");
    assert_eq!(model.objects[1].components, vec![(0, 1)]);
    // The import's read: the same, and the base material's name.
    let imported = read_for_import(&data).unwrap();
    assert_eq!(imported.model, model);
    assert_eq!(
        imported.materials,
        vec![Some("Signal red".to_owned()), None]
    );
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);

    // Without the settings file: the reader's own names.
    let (_, root, objects) = production_project();
    let bare = slicer_package(&root, &[("3D/Objects/object_1.model", objects)]);
    let model = read(&bare).unwrap();
    assert_eq!(model.parts[0].name, "Object 2");
    assert_eq!(model.objects[0].name, "Object 5");
}

#[test]
fn other_required_extensions_and_bad_references_are_refused_in_words() {
    let (_, root, objects) = production_project();
    let fails = |root: &str, objects: &str, text: &str| {
        let data = slicer_package(root, &[("3D/Objects/object_1.model", objects.to_owned())]);
        let error = read(&data).unwrap_err().to_string();
        assert!(error.contains(text), "{error} (expected: {text})");
        let error = read_for_import(&data).unwrap_err().to_string();
        assert!(error.contains(text), "{error} (expected: {text})");
    };
    // The Slice extension required beside the Production extension.
    let slice = root.replace(
        "requiredextensions=\"p\"",
        "xmlns:s=\"http://schemas.microsoft.com/3dmanufacturing/slice/2015/07\" \
         requiredextensions=\"p s\"",
    );
    fails(
        &slice,
        &objects,
        "the file requires the 3MF Slice extension, which MitCad does not read",
    );
    // Required by the other model part only.
    let material = objects.replace(
        "requiredextensions=\"p\"",
        "xmlns:m=\"http://schemas.microsoft.com/3dmanufacturing/material/2015/02\" \
         requiredextensions=\"m\"",
    );
    fails(&root, &material, "Materials and Properties extension");
    // A part that is not in the package, an object that is not in it.
    fails(
        &root.replace(
            "object_1.model\" objectid=\"3\"",
            "object_9.model\" objectid=\"3\"",
        ),
        &objects,
        "has no model part 3D/Objects/object_9.model",
    );
    fails(
        &root.replace("objectid=\"3\"", "objectid=\"4\""),
        &objects,
        "refers to object 4 of 3D/Objects/object_1.model, which is not defined",
    );
    // Only the root model refers to other model parts.
    let chained = objects.replace(
        "</resources>",
        "<object id=\"7\" type=\"model\"><components>\
         <component p:path=\"/3D/3dmodel.model\" objectid=\"5\"/></components></object>\
         </resources>",
    );
    fails(
        &root,
        &chained,
        "only the root model refers to other model parts",
    );
    // Not a zip archive at all.
    let error = read_for_import(b"solid cube\nendsolid cube\n")
        .unwrap_err()
        .to_string();
    assert!(error.contains("not a zip package"), "{error}");
}

#[test]
fn the_import_takes_an_open_mesh_with_a_warning() {
    let model = Model {
        name: "Open".to_owned(),
        parts: vec![part(
            "Shell",
            cube([0.0; 3], 10.0),
            Some([0.0, 0.0, 1.0]),
            vec![Placement::IDENTITY],
        )],
        ..Model::default()
    };
    let data = write(&model).unwrap();
    let xml = model_xml(&data);
    let repack = |model: &str| {
        let archive = mitcad_zip::Archive::new(data.clone()).unwrap();
        let mut zip = mitcad_zip::Writer::new();
        for name in ["[Content_Types].xml", "_rels/.rels"] {
            let bytes = archive.read_by_name(name).unwrap();
            zip.add(name, &bytes, mitcad_zip::Method::Stored).unwrap();
        }
        zip.add(
            "3D/3dmodel.model",
            model.as_bytes(),
            mitcad_zip::Method::Stored,
        )
        .unwrap();
        zip.finish().unwrap()
    };
    // The top left open, one triangle that uses a vertex twice.
    let open = repack(
        &xml.replacen("<triangle v1=\"4\" v2=\"5\" v3=\"7\"/>", "", 1)
            .replacen(
                "<triangle v1=\"0\" v2=\"2\" v3=\"3\"/>",
                "<triangle v1=\"0\" v2=\"2\" v3=\"3\"/>\n<triangle v1=\"1\" v2=\"1\" v3=\"3\"/>",
                1,
            ),
    );
    assert!(
        read(&open)
            .unwrap_err()
            .to_string()
            .contains("uses a vertex twice")
    );
    let imported = read_for_import(&open).unwrap();
    let shell = &imported.model.parts[0];
    assert_eq!(shell.name, "Shell");
    assert_eq!(shell.mesh.triangles.len(), 11);
    assert_eq!(shell.color, Some([0.0, 0.0, 1.0]));
    assert_eq!(imported.materials, vec![Some("Shell".to_owned())]);
    assert_eq!(imported.warnings.len(), 1, "{:?}", imported.warnings);
    let warning = &imported.warnings[0];
    assert!(warning.starts_with("Shell: "), "{warning}");
    assert!(
        warning.contains("triangles that use a vertex twice are left out: 1"),
        "{warning}"
    );
    assert!(warning.contains("its mesh is not closed"), "{warning}");
    assert!(
        warning.contains("Convert Mesh cannot make a solid"),
        "{warning}"
    );
    // An index out of range is still refused.
    let beyond = repack(&xml.replacen(
        "v1=\"0\" v2=\"2\" v3=\"3\"",
        "v1=\"0\" v2=\"2\" v3=\"9\"",
        1,
    ));
    let error = read_for_import(&beyond).unwrap_err().to_string();
    assert!(error.contains("beyond the 8 vertices"), "{error}");
}

/// sRGB bytes as the colour components [`read`] gives.
fn from_bytes(bytes: [u8; 3]) -> [f64; 3] {
    bytes.map(|c| f64::from(c) / 255.0)
}

/// Faces coloured on their own (mitcad#2385): a white cube whose top's two
/// triangles are gold and one side's first triangle red writes them as
/// the triangles' base materials, after the part's, and reads them back.
#[test]
fn triangle_colors_are_written_as_base_materials_and_read_back() {
    let white = from_bytes([0xF6, 0xF6, 0xF3]);
    let gold = from_bytes([0xE8, 0xAD, 0x23]);
    let red = from_bytes([0xC4, 0x35, 0x27]);
    let mut mesh = cube([0.0; 3], 10.0);
    let mut colors = vec![None; mesh.triangles.len()];
    colors[2] = Some(gold);
    colors[3] = Some(gold);
    colors[4] = Some(red);
    mesh.triangle_colors = colors.clone();
    let model = Model {
        name: "Lettering".to_owned(),
        parts: vec![
            part("Plate", mesh, Some(white), vec![Placement::IDENTITY]),
            part(
                "Plain",
                cube([20.0, 0.0, 0.0], 5.0),
                Some(gold),
                vec![Placement::IDENTITY],
            ),
        ],
        ..Model::default()
    };
    let data = write(&model).unwrap();
    let xml = model_xml(&data);
    // The parts' materials first, then one per triangle colour.
    assert!(
        xml.contains("<base name=\"Plate\" displaycolor=\"#F6F6F3FF\"/>"),
        "{xml}"
    );
    assert!(xml.contains("<base name=\"Plain\" displaycolor=\"#E8AD23FF\"/>"));
    assert!(xml.contains("<base name=\"Color #E8AD23\" displaycolor=\"#E8AD23FF\"/>"));
    assert!(xml.contains("<base name=\"Color #C43527\" displaycolor=\"#C43527FF\"/>"));
    assert!(xml.contains("<object id=\"2\" type=\"model\" name=\"Plate\" pid=\"1\" pindex=\"0\">"));
    assert_eq!(xml.matches("pid=\"1\" p1=\"2\"").count(), 2);
    assert_eq!(xml.matches("pid=\"1\" p1=\"3\"").count(), 1);
    // The second part's triangles have none of their own.
    let back = read(&data).unwrap();
    assert_eq!(back.parts[0].color, Some(white));
    assert_eq!(back.parts[0].mesh.triangle_colors, colors);
    assert!(back.parts[1].mesh.triangle_colors.is_empty());
    // The import reads them alike.
    let imported = read_for_import(&data).unwrap();
    assert_eq!(imported.model.parts[0].mesh.triangle_colors, colors);
    // Placed (mirrored too) they stay with their triangles.
    let mirror = Placement {
        linear: [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.0; 3],
    };
    assert_eq!(back.parts[0].mesh.placed(&mirror).triangle_colors, colors);

    // A triangle colour needs a colour of the part's own, and one per
    // triangle.
    let mut uncoloured = model.clone();
    uncoloured.parts[0].color = None;
    let error = write(&uncoloured).unwrap_err().to_string();
    assert!(error.contains("none of its own"), "{error}");
    let mut short = model.clone();
    short.parts[0].mesh.triangle_colors.pop();
    let error = write(&short).unwrap_err().to_string();
    assert!(
        error.contains("11 triangle colours for 12 triangles"),
        "{error}"
    );

    // A triangle's group that is no base material group (a colour group of
    // the Materials extension): refused by `read`, the part's colour for
    // the import.
    let archive = mitcad_zip::Archive::new(data.clone()).unwrap();
    let mut zip = mitcad_zip::Writer::new();
    for name in ["[Content_Types].xml", "_rels/.rels"] {
        let bytes = archive.read_by_name(name).unwrap();
        zip.add(name, &bytes, mitcad_zip::Method::Stored).unwrap();
    }
    let other = xml.replacen("pid=\"1\" p1=\"3\"", "pid=\"9\" p1=\"0\"", 1);
    zip.add(
        "3D/3dmodel.model",
        other.as_bytes(),
        mitcad_zip::Method::Stored,
    )
    .unwrap();
    let other = zip.finish().unwrap();
    let error = read(&other).unwrap_err().to_string();
    assert!(error.contains("material group 9"), "{error}");
    let imported = read_for_import(&other).unwrap();
    let mut expected = colors.clone();
    expected[4] = None;
    assert_eq!(imported.model.parts[0].mesh.triangle_colors, expected);
}

/// A painting of `triangles` triangles: `state` on those listed.
fn painting(attribute: &str, triangles: usize, painted: &[(usize, u8)]) -> TrianglePaint {
    let mut values = vec![String::new(); triangles];
    for &(t, state) in painted {
        values[t] = paint::whole_triangle(state).unwrap();
    }
    TrianglePaint {
        attribute: attribute.to_owned(),
        values,
    }
}

/// A slicer's paintings of the triangles (mitcad#4406): the Bambu
/// family's support painting beside its colour painting and a base
/// material colour on the same triangle, and PrusaSlicer's under its
/// namespace, written on exactly the painted triangles and read back.
#[test]
fn triangle_paintings_are_written_on_their_triangles_and_read_back() {
    let white = from_bytes([0xF6, 0xF6, 0xF3]);
    let gold = from_bytes([0xE8, 0xAD, 0x23]);
    let mut mesh = cube([0.0; 3], 10.0);
    let count = mesh.triangles.len();
    let mut colors = vec![None; count];
    colors[2] = Some(gold);
    mesh.triangle_colors = colors.clone();
    mesh.triangle_paint = vec![
        painting(
            paint::BAMBU_SUPPORTS,
            count,
            &[
                (2, paint::ENFORCER),
                (3, paint::ENFORCER),
                (5, paint::BLOCKER),
            ],
        ),
        painting(paint::BAMBU_COLORS, count, &[(2, 3)]),
    ];
    let model = Model {
        name: "Painted".to_owned(),
        parts: vec![part("Body1", mesh, Some(white), vec![Placement::IDENTITY])],
        ..Model::default()
    };
    let data = write(&model).unwrap();
    let xml = model_xml(&data);
    assert_eq!(xml.matches("paint_supports=\"4\"").count(), 2, "{xml}");
    assert_eq!(xml.matches("paint_supports=\"8\"").count(), 1, "{xml}");
    // Triangle 2 keeps its colour, its support state and its filament.
    assert!(
        xml.contains(" pid=\"1\" p1=\"1\" paint_supports=\"4\" paint_color=\"0C\"/>"),
        "{xml}"
    );
    let back = read(&data).unwrap();
    let mesh = &back.parts[0].mesh;
    assert_eq!(mesh.triangle_colors, colors);
    assert_eq!(mesh.triangle_paint, model.parts[0].mesh.triangle_paint);
    let imported = read_for_import(&data).unwrap();
    assert_eq!(
        imported.model.parts[0].mesh.triangle_paint,
        model.parts[0].mesh.triangle_paint
    );
    let states: Vec<Option<u8>> = mesh.triangle_paint[0]
        .values
        .iter()
        .map(|v| paint::whole_triangle_state(v.as_str()))
        .collect();
    assert_eq!(states[2], Some(paint::ENFORCER));
    assert_eq!(states[5], Some(paint::BLOCKER));
    assert_eq!(states.iter().flatten().count(), 3);

    // PrusaSlicer's, under its namespace.
    let mut prusa = model.clone();
    prusa.parts[0].mesh.triangle_paint = vec![painting(
        paint::PRUSA_SUPPORTS,
        count,
        &[(0, paint::BLOCKER), (1, paint::ENFORCER)],
    )];
    // Without the namespace its prefix is refused in words.
    let error = write(&prusa).unwrap_err().to_string();
    assert!(error.contains("needs the namespace"), "{error}");
    prusa.namespaces = vec![("slic3rpe".to_owned(), paint::SLIC3RPE_NAMESPACE.to_owned())];
    let data = write(&prusa).unwrap();
    let xml = model_xml(&data);
    assert_eq!(xml.matches("slic3rpe:custom_supports=").count(), 2, "{xml}");
    assert!(xml.contains("slic3rpe:custom_supports=\"8\""), "{xml}");
    let back = read(&data).unwrap();
    assert_eq!(
        back.parts[0].mesh.triangle_paint,
        prusa.parts[0].mesh.triangle_paint
    );

    // A model without paintings writes none and reads none.
    let plain = Model {
        parts: vec![part(
            "Body1",
            cube([0.0; 3], 10.0),
            None,
            vec![Placement::IDENTITY],
        )],
        ..Model::default()
    };
    let data = write(&plain).unwrap();
    assert!(!model_xml(&data).contains("paint"));
    assert!(read(&data).unwrap().parts[0].mesh.triangle_paint.is_empty());

    // One value per triangle, each attribute once, no core attribute.
    let mut short = model.clone();
    short.parts[0].mesh.triangle_paint[0].values.pop();
    let error = write(&short).unwrap_err().to_string();
    assert!(
        error.contains("11 values of paint_supports for 12"),
        "{error}"
    );
    let mut twice = model.clone();
    twice.parts[0].mesh.triangle_paint[1].attribute = paint::BAMBU_SUPPORTS.to_owned();
    let error = write(&twice).unwrap_err().to_string();
    assert!(error.contains("twice"), "{error}");
    let mut core_attribute = model.clone();
    core_attribute.parts[0].mesh.triangle_paint[1].attribute = "p1".to_owned();
    let error = write(&core_attribute).unwrap_err().to_string();
    assert!(error.contains("no attribute"), "{error}");
}

/// A tetrahedron with its corner at `at` and edges `size` along the axes,
/// its triangles facing outwards.
fn tetrahedron(at: [f64; 3], size: f64) -> Mesh {
    let corner = |d: [f64; 3]| std::array::from_fn(|k| at[k] + size * d[k]);
    Mesh {
        vertices: vec![
            corner([0.0, 0.0, 0.0]),
            corner([1.0, 0.0, 0.0]),
            corner([0.0, 1.0, 0.0]),
            corner([0.0, 0.0, 1.0]),
        ],
        triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        triangle_colors: Vec::new(),
        triangle_paint: Vec::new(),
    }
}

/// mitcad#5116: a design of about 10,000 bodies (an architectural model
/// imported from a `.f3d` file, in inches, each body coloured) writes as
/// one 3MF file whose model part is compressed as it is written, and reads
/// back with every body in its place.
#[test]
fn ten_thousand_bodies_write_and_read_back() {
    let count = 10_000;
    let parts: Vec<Part> = (0..count)
        .map(|i| {
            let at = [f64::from(i % 100) * 3.0, f64::from(i / 100) * 3.0, 0.0];
            let shade = f64::from(i % 7) / 6.0;
            part(
                &format!("Body{}", i + 1),
                tetrahedron(at, 2.0),
                Some([shade, 0.5, 1.0 - shade]),
                vec![Placement::IDENTITY],
            )
        })
        .collect();
    assert!(parts[0].mesh.volume() > 0.0);
    let model = Model {
        name: "Large design".to_owned(),
        parts,
        unit: Unit::Inch,
        ..Model::default()
    };
    let data = write(&model).unwrap();
    let xml = model_xml(&data);
    assert!(xml.len() > 1 << 20, "{} bytes", xml.len());
    assert!(xml.starts_with("<?xml"));
    assert!(xml.ends_with("</build>\n</model>\n"));
    assert_eq!(xml.matches("<object ").count(), count as usize + 1);
    assert_eq!(xml.matches("<base ").count(), count as usize);
    let back = read(&data).unwrap();
    assert_eq!(back.parts.len(), count as usize);
    for (written, read) in model.parts.iter().zip(&back.parts) {
        assert_eq!(read.name, written.name);
        assert_eq!(read.mesh.triangles, written.mesh.triangles);
        // In millimetres, as read gives them.
        for (a, b) in read.mesh.vertices.iter().zip(&written.mesh.vertices) {
            for k in 0..3 {
                assert!((a[k] - b[k] * 25.4).abs() < 1e-6, "{a:?} {b:?}");
            }
        }
    }
}

/// mitcad#5116: one body's mesh larger than a piece of the model part
/// (a torus of 60,000 triangles, megabytes of text) goes into the file
/// whole across the pieces.
#[test]
fn a_mesh_across_pieces_of_the_model_part_reads_back_whole() {
    let (around, across) = (200u32, 150u32);
    let index = |i: u32, j: u32| (i % around) * across + (j % across);
    let mut vertices = Vec::new();
    for i in 0..around {
        let u = f64::from(i) / f64::from(around) * std::f64::consts::TAU;
        for j in 0..across {
            let v = f64::from(j) / f64::from(across) * std::f64::consts::TAU;
            let r = 40.0 + 10.0 * v.cos();
            vertices.push([r * u.cos(), r * u.sin(), 10.0 * v.sin()]);
        }
    }
    let mut triangles = Vec::new();
    for i in 0..around {
        for j in 0..across {
            let (a, b, c, d) = (
                index(i, j),
                index(i + 1, j),
                index(i + 1, j + 1),
                index(i, j + 1),
            );
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    let mut mesh = Mesh {
        vertices,
        triangles,
        triangle_colors: Vec::new(),
        triangle_paint: Vec::new(),
    };
    if mesh.volume() < 0.0 {
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
    }
    assert_eq!(mesh.check_closed(), Ok(()));
    let model = Model {
        name: "Ring".to_owned(),
        parts: vec![part("Ring", mesh, None, vec![Placement::IDENTITY])],
        ..Model::default()
    };
    let data = write(&model).unwrap();
    assert!(model_xml(&data).len() > 3 << 20);
    let back = read(&data).unwrap();
    let (written, read) = (&model.parts[0].mesh, &back.parts[0].mesh);
    assert_eq!(read.triangles, written.triangles);
    assert_eq!(read.vertices.len(), written.vertices.len());
    assert!((read.volume() - written.volume()).abs() < 1e-3 * written.volume());
}

/// mitcad#5116: meshes whose model part cannot be a zip entry (4 GB) are
/// refused in words before anything is written; just below the limit they
/// are not.
#[test]
fn meshes_too_large_for_one_file_are_refused_in_words() {
    use crate::write::check_model_size;
    // 38 bytes the shortest triangle's line: 113,025,455 of them fit.
    assert_eq!(check_model_size(0, 113_025_455), Ok(()));
    let error = check_model_size(0, 113_025_456).unwrap_err().to_string();
    assert!(error.contains("too large for one 3MF file"), "{error}");
    assert!(error.contains("about 113.0 million triangles"), "{error}");
    assert!(error.contains("coarser refinement"), "{error}");
    let error = check_model_size(60_000_000, 120_000_000)
        .unwrap_err()
        .to_string();
    assert!(error.contains("about 120.0 million triangles"), "{error}");
    assert_eq!(check_model_size(10_000 * 8, 10_000 * 12), Ok(()));
}

// mitcad#6068: modifier volumes as each slicer's project keeps them
// (`crate::modifiers`) are read as modifiers of the part they lie in, in
// its coordinates, not as parts.
fn zoned(parts: Vec<Part>) -> Model {
    Model {
        name: "Zoned".to_owned(),
        parts,
        ..Model::default()
    }
}

fn modifier(name: &str, mesh: Mesh, density: f64) -> Modifier {
    Modifier {
        name: name.to_owned(),
        part: 0,
        mesh,
        density,
        metadata: Vec::new(),
    }
}

/// The part of the Bambu Studio family's settings for objects `parts`.
fn bambu_settings(object: u32, parts: &[(u32, &str, &str)]) -> Vec<u8> {
    let parts: String = parts
        .iter()
        .map(|(id, subtype, density)| {
            format!(
                "<part id=\"{id}\" subtype=\"{subtype}\"><metadata key=\"name\" value=\"P{id}\"/>\
                 <metadata key=\"sparse_infill_density\" value=\"{density}\"/></part>"
            )
        })
        .collect();
    format!("<?xml version=\"1.0\"?><config><object id=\"{object}\">{parts}</object></config>")
        .into_bytes()
}

#[test]
fn modifier_objects_are_placed_with_their_part_and_read_back() {
    let turned = Placement {
        linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [30.0, 5.0, 0.0],
    };
    let mut model = zoned(vec![
        part(
            "Body",
            cube([0.0; 3], 10.0),
            Some([1.0, 0.0, 0.0]),
            vec![Placement::IDENTITY, turned],
        ),
        part(
            "Other",
            cube([20.0, 0.0, 0.0], 5.0),
            None,
            vec![Placement::IDENTITY],
        ),
    ]);
    model.modifiers = vec![
        modifier("Low", cube([-1.0; 3], 12.0), 10.0),
        modifier("High", cube([2.0; 3], 4.0), 40.0),
    ];
    // The ids of the parts (2, 3), the object (4), the modifiers (5, 6).
    assert_eq!(modifier_object_id(2, 0, 0), 5);
    assert_eq!(modifier_object_id(2, 1, 1), 6);
    model.files = vec![(
        "Metadata/model_settings.config".to_owned(),
        bambu_settings(
            4,
            &[
                (2, "normal_part", "20%"),
                (5, "modifier_part", "10%"),
                (6, "modifier_part", "40%"),
                (3, "normal_part", "20%"),
            ],
        ),
    )];
    let data = write(&model).unwrap();
    // Each placement of the part places its modifiers after it.
    let xml = model_xml(&data);
    let placed: Vec<&str> = xml
        .split("<component objectid=\"")
        .skip(1)
        .map(|s| &s[..1])
        .collect();
    assert_eq!(placed, ["2", "5", "6", "2", "5", "6", "3"]);
    let back = read(&data).unwrap();
    let names: Vec<&str> = back.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Body", "Other"]);
    assert_eq!(back.parts[0].placements, model.parts[0].placements);
    // One of each, though placed twice, with the settings' name.
    assert_eq!(back.modifiers.len(), 2);
    for (read, (name, density)) in back.modifiers.iter().zip([("P5", 10.0), ("P6", 40.0)]) {
        assert_eq!(
            (read.name.as_str(), read.part, read.density),
            (name, 0, density)
        );
    }
    assert_eq!(back.modifiers[1].mesh, model.modifiers[1].mesh);

    // Without the settings that make them modifiers they are parts.
    model.files.clear();
    let plain = read(&write(&model).unwrap()).unwrap();
    assert_eq!((plain.parts.len(), plain.modifiers.len()), (4, 0));
}

#[test]
fn modifier_runs_of_a_mesh_are_joined_and_split_again() {
    let mut mesh = cube([0.0; 3], 10.0);
    mesh.triangle_paint = vec![TrianglePaint {
        attribute: paint::PRUSA_SUPPORTS.to_owned(),
        values: vec!["4".to_owned(); 12],
    }];
    let run = modifiers::join(&mut mesh, &cube([2.0; 3], 4.0));
    assert_eq!(run, (12, 23));
    assert_eq!(mesh.vertices.len(), 16);
    assert_eq!(mesh.triangle_paint[0].values[12], "");
    let mut model = zoned(vec![part("Body", mesh, None, vec![Placement::IDENTITY])]);
    model.namespaces = vec![(
        "slic3rpe".to_owned(),
        "http://schemas.slic3r.org/3mf/2017/06".to_owned(),
    )];
    let settings = |last: usize| {
        format!(
            "<?xml version=\"1.0\"?><config><object id=\"2\" instances_count=\"1\">\
             <volume firstid=\"0\" lastid=\"11\">\
             <metadata type=\"volume\" key=\"volume_type\" value=\"ModelPart\"/></volume>\
             <volume firstid=\"12\" lastid=\"{last}\">\
             <metadata type=\"volume\" key=\"name\" value=\"Dense\"/>\
             <metadata type=\"volume\" key=\"volume_type\" value=\"ParameterModifier\"/>\
             <metadata type=\"volume\" key=\"fill_density\" value=\"42.5%\"/></volume>\
             </object></config>"
        )
        .into_bytes()
    };
    let file = "Metadata/Slic3r_PE_model.config".to_owned();
    model.files = vec![(file.clone(), settings(23))];
    let back = read(&write(&model).unwrap()).unwrap();
    assert_eq!(back.parts[0].mesh.triangles, cube([0.0; 3], 10.0).triangles);
    assert_eq!(back.parts[0].mesh.triangle_paint[0].values.len(), 12);
    assert_eq!(back.modifiers.len(), 1);
    assert_eq!(back.modifiers[0].name, "Dense");
    assert_eq!(back.modifiers[0].density, 42.5);
    assert!((back.modifiers[0].mesh.volume() - 64.0).abs() < 1e-9);
    assert_eq!(
        back.modifiers[0].mesh.triangles,
        cube([2.0; 3], 4.0).triangles
    );
    // A run that is not the mesh's, or not closed, splits nothing.
    for last in [40, 20] {
        model.files = vec![(file.clone(), settings(last))];
        let back = read(&write(&model).unwrap()).unwrap();
        assert_eq!(back.parts[0].mesh.triangles.len(), 24);
        assert!(back.modifiers.is_empty());
    }
}

#[test]
fn an_infill_mesh_is_read_by_its_own_settings() {
    let mut model = zoned(vec![part(
        "Body",
        cube([0.0; 3], 10.0),
        None,
        vec![Placement::IDENTITY],
    )]);
    model.namespaces = vec![(
        "cura".to_owned(),
        "http://software.ultimaker.com/xml/cura/3mf/2015/10".to_owned(),
    )];
    let mut dense = modifier("Dense", cube([2.0; 3], 4.0), 60.0);
    dense.metadata = vec![
        ("cura:infill_mesh".to_owned(), "True".to_owned()),
        ("cura:infill_sparse_density".to_owned(), "60".to_owned()),
    ];
    model.modifiers = vec![dense];
    let back = read(&write(&model).unwrap()).unwrap();
    assert_eq!(back.parts.len(), 1);
    assert_eq!(back.modifiers.len(), 1);
    assert_eq!(back.modifiers[0].name, "Dense");
    assert_eq!(back.modifiers[0].density, 60.0);
}

#[test]
fn a_placement_and_its_inverse_undo_each_other() {
    let placement = Placement {
        linear: [[0.0, -2.0, 0.0], [1.0, 0.5, 0.0], [0.0, 0.25, 3.0]],
        translation: [4.0, -5.0, 6.0],
    };
    let both = placement.inverse().expect("not flat").after(&placement);
    for r in 0..3 {
        for c in 0..3 {
            let one = f64::from(u8::from(r == c));
            assert!((both.linear[r][c] - one).abs() < 1e-12);
        }
        assert!(both.translation[r].abs() < 1e-12);
    }
    let flat = Placement {
        linear: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]],
        translation: [0.0; 3],
    };
    assert_eq!(flat.inverse(), None);
}
