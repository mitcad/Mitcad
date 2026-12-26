// SPDX-License-Identifier: MIT
//! The feature history of the reporter's part of GitHub mitcad/Mitcad#1734
//! (mitcad#5441; the part of GitHub #1657, `MITCAD_MITCAD_REPORTED`/
//! `github-1657`, in its ZIP attachment, both found by their content ids):
//! a block with a through hole saved in 2006 (`_MO_VERSION_3100`), whose
//! default names are Japanese. The part keeps no feature stream
//! (`Contents/Config-0-ResolvedFeatures`): its tree is inside its model
//! stream (`Contents/Config-0`), laid out as a feature stream but for a
//! sketch record's shorter header, a dimension's value 4 bytes on and an
//! extrusion's shorter start. Before, the import said that the part keeps
//! no feature tree and brought its stored body in only. Now its two
//! sketches (a 50 mm square on the front plane, a 20 mm circle on the
//! block's top face), its 30 mm extrusion and its through-all cut are read
//! and translated. Skipped without the variable or the folder. The
//! import's replay of it: `cli.sldprt_older_reported_dimension`
//! (`tools/cli/sldprt-older-reported-dimension-test.py`).

use std::path::{Path, PathBuf};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;
use serde_json::Value;

const ARCHIVE_ID: &str = "f90eefc5";
const PART_ID: &str = "956090d9";

/// The part's bytes from the reporter's ZIP attachment in `folder`.
fn reported_part(folder: &Path) -> Option<Vec<u8>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        })
        .collect();
    files.sort();
    for path in files {
        let bytes = std::fs::read(&path).ok()?;
        if !Sha256::of(&bytes).to_string().starts_with(ARCHIVE_ID) {
            continue;
        }
        let archive = mitcad_zip::Archive::new(bytes).expect("the report archive opens");
        let entry = archive
            .entries()
            .iter()
            .find(|e| !e.is_dir() && mitcad_sldprt::is_part_path(Path::new(&e.name)))
            .expect("the archive holds the reported part");
        let part = archive.read(entry).expect("the part entry is readable");
        assert!(Sha256::of(&part).to_string().starts_with(PART_ID));
        return Some(part);
    }
    None
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array()
        .expect("numbers")
        .iter()
        .map(|x| x.as_f64().expect("a number"))
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6
}

#[test]
fn a_2006_part_s_tree_in_its_model_stream_is_read() {
    let Some(root) = std::env::var_os("MITCAD_MITCAD_REPORTED") else {
        eprintln!("MITCAD_MITCAD_REPORTED not set: skipped");
        return;
    };
    let folder = PathBuf::from(root).join("github-1657");
    if !folder.is_dir() {
        eprintln!("no folder {}: skipped", folder.display());
        return;
    }
    let bytes = reported_part(&folder)
        .unwrap_or_else(|| panic!("no archive {ARCHIVE_ID} in {}", folder.display()));
    let part = PartFile::parse(bytes).expect("the part opens");
    assert_eq!(part.container.version(), Some(3100));
    let active = part.active().expect("the part has a configuration");
    // No feature stream: the tree is the model stream's.
    assert!(
        part.container
            .get(&mitcad_sldprt::history::stream_name(active.id))
            .is_none()
    );
    assert!(mitcad_sldprt::history::tree_stream(&part, active.id).is_some());
    let design = mitcad_sldprt::history::design_of(&part, active.id, "part")
        .expect("the part's tree is read");
    let listed: Vec<String> = design
        .features
        .iter()
        .map(|f| {
            format!(
                "{} ({}{}): {}",
                f.name,
                f.kind.name(),
                if f.translated { "" } else { ", not translated" },
                f.notes.join("; ")
            )
        })
        .collect();
    eprintln!("{listed:#?}");
    // Its planes (by their Japanese default names), lights and folders
    // change no body; nothing is of an unknown type.
    assert!(
        design
            .features
            .iter()
            .all(|f| f.kind.name() != "feature of an unknown type"),
        "{listed:#?}"
    );
    let counts = design.counts();
    assert_eq!(counts.get("sketch"), Some(&(2, 2)), "{listed:#?}");
    assert_eq!(counts.get("extrude"), Some(&(2, 2)), "{listed:#?}");
    assert_eq!(counts.len(), 2, "{listed:#?}");
    // Every feature without a note (its start on its sketch's plane read,
    // its sketches read whole).
    assert!(
        design.features.iter().all(|f| f.notes.is_empty()),
        "{listed:#?}"
    );
    assert!(design.replayable(), "{listed:#?}");

    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("items")
        .clone();
    let types: Vec<&str> = items
        .iter()
        .map(|i| i["objectType"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        types,
        ["Sketch", "ExtrudeFeature", "Sketch", "ExtrudeFeature"],
        "{items:#?}"
    );
    // The square of 50 mm on the front plane (cm in the dump): four lines
    // between its corners, the origin one of them.
    let square = &items[0]["detail"];
    assert_eq!(numbers(&square["origin"]), [0.0, 0.0, 0.0]);
    assert_eq!(numbers(&square["model_frame"]["z_axis"]), [0.0, 0.0, 1.0]);
    let curves = square["curves"].as_array().expect("curves");
    assert_eq!(curves.len(), 4, "{square:#}");
    let mut lengths: Vec<f64> = curves
        .iter()
        .map(|c| {
            assert_eq!(c["type"], "SketchLine");
            let (a, b) = (
                numbers(&c["geometry"]["startPoint"]),
                numbers(&c["geometry"]["endPoint"]),
            );
            (a[0] - b[0]).hypot(a[1] - b[1])
        })
        .collect();
    lengths.dedup_by(|a, b| near(*a, *b));
    assert!(lengths.len() == 1 && near(lengths[0], 5.0), "{lengths:?}");
    // Its driving dimensions (the file's `D1` and `D2`, 50 mm each: the top
    // side between its corners and the right one), and the relations they
    // need: its sides horizontal and vertical, its corner at the projected
    // origin.
    let dims = square["dimensions"].as_array().expect("dimensions");
    assert_eq!(dims.len(), 2, "{square:#}");
    for d in dims {
        assert_eq!(d["type"], "SketchLinearDimension", "{d:#}");
        assert_eq!(d["isDriving"], true);
        assert!(near(d["value"].as_f64().expect("a value"), 5.0), "{d:#}");
        let (a, b) = (
            d["refs"]["entityOne"].as_str().expect("a point"),
            d["refs"]["entityTwo"].as_str().expect("a point"),
        );
        assert!(a.starts_with('p') && b.starts_with('p'), "{d:#}");
    }
    let constraints = square["constraints"].as_array().expect("constraints");
    let kinds: Vec<&str> = constraints
        .iter()
        .map(|c| c["type"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == "HorizontalConstraint")
            .count(),
        2,
        "{kinds:?}"
    );
    assert_eq!(
        kinds.iter().filter(|k| **k == "VerticalConstraint").count(),
        2,
        "{kinds:?}"
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == "CoincidentConstraint")
            .count(),
        1,
        "{kinds:?}"
    );
    assert_eq!(square["counts"]["dimensions"], 2);
    // The extrusion: a new body, 30 mm along the front plane's normal.
    let extrusion = &items[1]["detail"];
    assert_eq!(extrusion["operation"], "NewBodyFeatureOperation");
    assert_eq!(
        extrusion["extentOne"]["_type"], "DistanceExtentDefinition",
        "{extrusion:#}"
    );
    let depth = extrusion["extentOne"]["distance"]["value"]
        .as_f64()
        .expect("a depth");
    assert!(near(depth, 3.0), "{depth}");
    // The circle of 20 mm on the top face, 30 mm up, at the square's
    // middle.
    let circle = &items[2]["detail"];
    let o = numbers(&circle["origin"]);
    assert!(
        near(o[0], 0.0) && near(o[1], 0.0) && near(o[2], 3.0),
        "{o:?}"
    );
    let curves = circle["curves"].as_array().expect("curves");
    assert_eq!(curves.len(), 1, "{circle:#}");
    assert_eq!(curves[0]["type"], "SketchCircle");
    assert!(near(curves[0]["radius"].as_f64().expect("a radius"), 1.0));
    let centre = numbers(&curves[0]["geometry"]["center"]);
    assert!(near(centre[0], 2.5) && near(centre[1], 2.5), "{centre:?}");
    // Its diameter, the file's `D1` of 20 mm.
    let dims = circle["dimensions"].as_array().expect("dimensions");
    assert_eq!(dims.len(), 1, "{circle:#}");
    assert_eq!(dims[0]["type"], "SketchDiameterDimension");
    assert_eq!(dims[0]["refs"]["entity"], "c0");
    assert!(near(dims[0]["value"].as_f64().expect("a value"), 2.0));
    // The cut through all.
    let cut = &items[3]["detail"];
    assert_eq!(cut["operation"], "CutFeatureOperation");
    assert_eq!(
        cut["extentOne"]["_type"], "ThroughAllExtentDefinition",
        "{cut:#}"
    );
}
