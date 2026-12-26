// SPDX-License-Identifier: MIT
//! The feature history of the reporter's part of GitHub mitcad/Mitcad#1529
//! (mitcad#4551; `MITCAD_MITCAD_REPORTED`/`github-1529`, when it is there,
//! found by its content id, the first 8 hex digits of its SHA-256): a sheet
//! metal bracket of the record container whose tree has Russian default
//! names. 84 of its nodes are references to classes declared earlier whose
//! names no English default name matches; they stayed of an unknown type
//! (its two default planes among them) and its base flange found one of
//! its four bends, so its history could not be replayed and its report
//! named no feature but those. Each now takes its class: by its Russian
//! default name, or by an earlier node named alike but for its numbers
//! (`archive::resolve`). Its three through holes' sizes have Russian
//! names too; they are read as the English ones (mitcad#4797). Its edge
//! flange, on the top wall's side edge rather than a free end of the
//! contour, is read too (mitcad#4797); its second cut, blind with its
//! depth linked to the sheet's thickness (no depth of its own), is
//! translated with that depth (mitcad#5234). Skipped
//! without the variable or the folder; a folder without the part fails.
//! The import's replay of it: `cli.sldprt_feature_dimension_reported`
//! (`tools/cli/sldprt-feature-dimension-reported-test.py`).

use std::path::{Path, PathBuf};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;

/// The part's content id.
const PART: &str = "4a592255";

/// The part under `folder` with the content id.
fn find(folder: &Path, id: &str) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    entries.into_iter().find(|p| {
        mitcad_sldprt::is_part_path(p)
            && std::fs::read(p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with(id))
    })
}

#[test]
fn a_russian_sheet_metal_part_s_features_all_take_their_class() {
    let Some(root) = std::env::var_os("MITCAD_MITCAD_REPORTED") else {
        eprintln!("MITCAD_MITCAD_REPORTED not set: skipped");
        return;
    };
    let folder = PathBuf::from(root).join("github-1529");
    if !folder.is_dir() {
        eprintln!("no folder {}: skipped", folder.display());
        return;
    }
    // The folder holds the part (mitcad#4797: stored there, so a missing
    // part is a failure rather than a silent skip).
    let path =
        find(&folder, PART).unwrap_or_else(|| panic!("no part {PART} in {}", folder.display()));
    eprintln!("read the part {}", path.display());
    let part = PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("the part has a configuration");
    let design = mitcad_sldprt::history::design_of(&part, active.id, "part")
        .expect("the part keeps a feature tree for its configuration");
    let listed: Vec<String> = design
        .features
        .iter()
        .map(|f| format!("{} ({}): {}", f.name, f.kind.name(), f.notes.join("; ")))
        .collect();
    // The features as read, for the log (`--nocapture`).
    eprintln!("{listed:#?}");
    // No node of an unknown type: the planes change no body, the sheet
    // metal and flat pattern nodes neither.
    assert!(
        design
            .features
            .iter()
            .all(|f| f.kind.name() != "feature of an unknown type"),
        "{listed:#?}"
    );
    // The base flange finds its four bends, which its chain of five lines
    // fits.
    assert!(
        listed.iter().all(|f| !f.contains("does not fit its")),
        "{listed:#?}"
    );
    let counts = design.counts();
    // Its two fillets, its three hole wizard holes and its two cuts.
    assert_eq!(counts.get("fillet").map(|c| c.0), Some(2), "{listed:#?}");
    assert_eq!(counts.get("hole").map(|c| c.0), Some(3), "{listed:#?}");
    assert_eq!(counts.get("extrude").map(|c| c.0), Some(2), "{listed:#?}");
    // Its base flange and its edge flange (the sheet metal node before them
    // changes no body), both translated: the edge flange stands on the top
    // wall's side edge, its bend about an axis along the wall, bent from
    // the end of the sheet's width (mitcad#4797). Its profile sketch
    // (`Эскиз9`) and its bend (`EdgeBend1`) are its own, no items.
    assert_eq!(counts.get("sheet metal"), Some(&(2, 2)), "{listed:#?}");
    assert!(
        listed
            .iter()
            .all(|f| !f.starts_with("Эскиз9 ") && !f.starts_with("EdgeBend1 ")),
        "{listed:#?}"
    );
    // Translated: its fillets, its holes, its two cuts. Its second cut
    // (`Вырез-Вытянуть2`, a 40 mm square opening with 2 mm corner arcs
    // through the 1.2 mm top wall; the six holes on each side wall are the
    // third hole's, drilled from one wall through the other) is blind and
    // keeps no depth of its own: its depth is linked to the sheet's
    // thickness, which its first side's dimension record keeps
    // (`design::linked_depth`, mitcad#5234; before, "its depth was not
    // read").
    assert_eq!(counts.get("fillet"), Some(&(2, 2)), "{listed:#?}");
    assert_eq!(counts.get("hole"), Some(&(3, 3)), "{listed:#?}");
    assert_eq!(counts.get("extrude"), Some(&(2, 2)), "{listed:#?}");
    assert_eq!(counts.get("sketch"), Some(&(3, 3)), "{listed:#?}");
    assert!(
        listed.iter().any(|f| f.starts_with("Вырез-Вытянуть2 ")
            && f.contains("its depth is the sheet's thickness")),
        "{listed:#?}"
    );
    // Its holes' Russian sizes (`Диаметр сквозного отверстия`, `Глубина
    // сквозного отверстия`) are read, and close their sketches: the second
    // hole does not take the second cut's sketch (`Эскиз14`) after its
    // sizes (mitcad#4797).
    assert!(
        listed
            .iter()
            .all(|f| !f.contains("its diameter was not read")),
        "{listed:#?}"
    );
    assert!(
        listed.iter().any(|f| f.starts_with("Эскиз14 (sketch)")),
        "{listed:#?}"
    );
    // Read, its report says what became of the history: kept, or why not.
    let report = mitcad_sldprt::history::read_report(&design, &active.name);
    assert_eq!(report["read"], true);
    assert_eq!(
        report["reason"].is_string(),
        !design.replayable(),
        "{report:#}"
    );
}

/// The base flange's sketch (`Эскиз1`, a hat of an open contour: two
/// tabs, two side walls, a top, and a centre line) of the feature stream
/// carries the file's dimensions (mitcad#5443): its side walls 140 mm apart
/// and its top 118.8 mm from the right tab (distances between parallel
/// lines, by their line records' places), the right tab 15 mm long (a
/// distance between its ends), with the relations its geometry keeps.
/// Skipped as the test above.
#[test]
fn a_russian_sheet_metal_part_s_sketch_keeps_its_dimensions() {
    let Some(root) = std::env::var_os("MITCAD_MITCAD_REPORTED") else {
        eprintln!("MITCAD_MITCAD_REPORTED not set: skipped");
        return;
    };
    let folder = PathBuf::from(root).join("github-1529");
    if !folder.is_dir() {
        eprintln!("no folder {}: skipped", folder.display());
        return;
    }
    let path =
        find(&folder, PART).unwrap_or_else(|| panic!("no part {PART} in {}", folder.display()));
    let part = PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("the part has a configuration");
    let design = mitcad_sldprt::history::design_of(&part, active.id, "part")
        .expect("the part keeps a feature tree for its configuration");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("items")
        .clone();
    let sketch = items
        .iter()
        .find(|i| i["name"] == "Эскиз1")
        .unwrap_or_else(|| panic!("no sketch Эскиз1: {items:#?}"));
    let detail = &sketch["detail"];
    let dims = detail["dimensions"].as_array().expect("dimensions");
    let mut found: Vec<(String, i64)> = dims
        .iter()
        .map(|d| {
            assert_eq!(d["isDriving"], true, "{d:#}");
            let value = d["value"].as_f64().expect("a value");
            // In the dump's centimetres; tenths of a millimetre here.
            (
                d["type"].as_str().unwrap_or_default().to_owned(),
                (value * 100.0).round() as i64,
            )
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            ("SketchLinearDimension".to_owned(), 150),
            ("SketchOffsetDimension".to_owned(), 1188),
            ("SketchOffsetDimension".to_owned(), 1400),
        ],
        "{detail:#}"
    );
    // Each names entities the sketch holds: lines for the distances between
    // lines, points for the tab's length.
    let ids = |key: &str| -> Vec<String> {
        detail[key]
            .as_array()
            .expect("entities")
            .iter()
            .filter_map(|e| e["id"].as_str().map(str::to_owned))
            .collect()
    };
    let (curves, points) = (ids("curves"), ids("points"));
    for d in dims {
        let refs = d["refs"].as_object().expect("refs");
        for (key, r) in refs {
            let r = r.as_str().expect("a reference");
            let held = if r.starts_with('c') { &curves } else { &points };
            assert!(
                held.iter().any(|h| h == r),
                "{key} {r} is not the sketch's: {d:#}"
            );
        }
    }
    let constraints = detail["constraints"].as_array().expect("constraints");
    eprintln!("the sketch's constraints: {constraints:#?}");
    assert_eq!(detail["counts"]["dimensions"], 3);
    // Its relations, in the record container's shorter form: its feet and
    // top horizontal, its walls and its construction line vertical, each
    // on a line of the sketch, so that its walls stay upright when a
    // dimension is edited.
    let lines = |kind: &str| -> Vec<String> {
        constraints
            .iter()
            .filter(|c| c["type"] == kind)
            .filter_map(|c| c["refs"]["line"].as_str().map(str::to_owned))
            .collect()
    };
    let (horizontal, vertical) = (lines("HorizontalConstraint"), lines("VerticalConstraint"));
    assert_eq!(
        (horizontal.len(), vertical.len()),
        (3, 3),
        "{constraints:#?}"
    );
    for line in horizontal.iter().chain(&vertical) {
        assert!(curves.contains(line), "{line} is not the sketch's");
    }
}
