// SPDX-License-Identifier: MIT
//! The regions three cuts of one shared sketch take (mitcad#5199), on the
//! corpus' 1044-face sign (three contents of one design under
//! `MITCAD_SLDPRT_CORPUS`, private, never committed; each found by its
//! content id, the first 8 hex digits of its SHA-256, among the files of
//! its size; skipped without them). Its sketch outlines a border band, a
//! logo and lettering; a 40 mm plate is extruded from it, then three cuts
//! of it, each 10 mm deep from the sketch's plane, take one part each.
//! The cuts were each given the whole sketch, the regions chosen by the
//! stored bodies: the first cut emptied every region, the next two found
//! nothing to cut (the second fell back, the third was skipped). Each now
//! takes the regions its instance node lists: the border band (the outer
//! outline less the inner one), the logo (its outline less its 31
//! islands) and the 23 letters (each with its counters). The plate's own
//! extrusion lists one contour, an outline of five curves of its own,
//! which goes to the replay to be checked against the stored bodies
//! (mitcad#5499). The contours each cut lists besides its regions go to the
//! replay too, as the regions they bound (mitcad#5769).

use std::path::{Path, PathBuf};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;
use serde_json::Value;

/// The design's three contents: content id and size in bytes.
const CONTENTS: [(&str, u64); 3] = [
    ("035b1bcc", 4_594_688),
    ("72d9e9bd", 5_444_608),
    ("e7a60b47", 5_925_376),
];

/// The part file under `root` (with its subfolders) of the content id and
/// size.
fn find(root: &Path, id: &str, size: u64) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            if let Some(found) = find(&p, id, size) {
                return Some(found);
            }
        } else if mitcad_sldprt::is_part_path(&p)
            && std::fs::metadata(&p).is_ok_and(|m| m.len() == size)
            && std::fs::read(&p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with(id))
        {
            return Some(p);
        }
    }
    None
}

/// Per profile of an item's decoded loops: the curves of each loop.
fn loops(item: &Value) -> Vec<Vec<usize>> {
    item["detail"]["_f3d_profile_loops"]
        .as_array()
        .expect("the item lists its regions' loops")
        .iter()
        .map(|p| {
            let loops = p["loops"].as_array().expect("a profile's loops");
            assert_eq!(loops[0]["outer"], true, "{p}");
            assert!(loops[1..].iter().all(|l| l["outer"] == false), "{p}");
            loops
                .iter()
                .map(|l| l["curves"].as_array().map_or(0, Vec::len))
                .collect()
        })
        .collect()
}

#[test]
fn a_shared_sketch_s_three_cuts_take_the_regions_they_list() {
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        eprintln!("MITCAD_SLDPRT_CORPUS not set: skipped");
        return;
    };
    let roots: Vec<PathBuf> = std::env::split_paths(&roots).collect();
    // The contents keep one feature stream: the first one found is read.
    let Some((id, path)) = CONTENTS
        .iter()
        .find_map(|&(id, size)| Some((id, roots.iter().find_map(|r| find(r, id, size))?)))
    else {
        eprintln!("none of the design's contents in MITCAD_SLDPRT_CORPUS: skipped");
        return;
    };
    let part = PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("the part has a configuration");
    let design = mitcad_sldprt::history::design_of(&part, active.id, "part")
        .expect("the part keeps a feature tree");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("a timeline");
    let item = |name: &str| -> &Value {
        items
            .iter()
            .find(|i| i["name"] == name)
            .unwrap_or_else(|| panic!("{id}: no item {name}"))
    };
    for name in ["Cut-Extrude1", "Cut-Extrude3", "Cut-Extrude4"] {
        let cut = item(name);
        // The file's own regions, no choice by the stored bodies.
        for flag in [
            "_profile_among_all",
            "_profile_by_stored_bodies",
            "_profile_join_by_stored_bodies",
        ] {
            assert!(cut["detail"][flag].is_null(), "{id} {name}: {flag}");
        }
        // It starts on its sketch's plane.
        assert_eq!(cut["_f3d"]["extrude"]["start"], 0, "{id} {name}");
        let feature = design
            .features
            .iter()
            .find(|f| f.name == name)
            .expect("the feature");
        assert!(feature.translated, "{id} {name}: {:?}", feature.notes);
        assert!(
            feature.notes.iter().all(|n| !n.contains("earlier feature")),
            "{id} {name}: {:?}",
            feature.notes
        );
    }
    // The border band: the outer outline (35 curves) less the inner one
    // (27 curves).
    assert_eq!(loops(item("Cut-Extrude1")), [vec![35, 27]], "{id}");
    // The plate (mitcad#5499): its first use of the sketch lists one
    // contour, an outline of five curves of its own (none of them a curve
    // of the band's loops), whole (no hole), which goes to the replay to be
    // taken where the stored bodies agree (`_profile_listed_check`); the
    // choice by the stored bodies stays for where they do not.
    let plate = &item("Boss-Extrude1")["detail"];
    assert_eq!(plate["_profile_by_stored_bodies"], true, "{id}");
    let check = &plate["_profile_listed_check"];
    assert_eq!(check["kind"], "contours", "{id}: {check}");
    let listed = check["value"].as_array().expect("the contours' regions");
    assert_eq!(listed.len(), 1, "{id}: {check}");
    let outline = listed[0]["loops"].as_array().expect("its loops");
    assert_eq!(outline.len(), 1, "{id}: one outline, no hole: {check}");
    let curves = |l: &Value| -> std::collections::BTreeSet<u64> {
        l["curves"]
            .as_array()
            .expect("a loop's curves")
            .iter()
            .filter_map(|c| c["primary"].as_u64())
            .collect()
    };
    let own = curves(&outline[0]);
    assert_eq!(own.len(), 5, "{id}: {check}");
    let band = &item("Cut-Extrude1")["detail"]["_f3d_profile_loops"][0]["loops"];
    for l in band.as_array().expect("the band's loops") {
        assert!(curves(l).is_disjoint(&own), "{id}: {check}");
    }
    // The logo: its outline (20 curves) less its 31 islands.
    let logo = loops(item("Cut-Extrude3"));
    assert_eq!(logo.len(), 1, "{id}");
    assert_eq!(logo[0][0], 20, "{id}");
    assert_eq!(logo[0].len(), 32, "{id}");
    // The 23 letters, seven of them with a counter.
    let letters = loops(item("Cut-Extrude4"));
    assert_eq!(
        letters.iter().map(Vec::len).collect::<Vec<_>>(),
        [
            1, 2, 1, 1, 2, 2, 1, 1, 2, 2, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 2, 1, 1
        ],
        "{id}"
    );
    // The contours each cut's chooser lists besides its regions
    // (mitcad#5769), as the regions they bound, for the replay to add where
    // the stored bodies agree with them: the band cut's outer outline
    // whole (35 curves), the logo cut's one contour (5 curves), and the
    // letters cut's three (52, 40 and 36 curves), the three regions it
    // empties besides its letters.
    for (name, outlines) in [
        ("Cut-Extrude1", vec![35]),
        ("Cut-Extrude3", vec![5]),
        ("Cut-Extrude4", vec![36, 40, 52]),
    ] {
        let detail = &item(name)["detail"];
        assert_eq!(
            detail["_profile_listed_contours_besides"],
            outlines.len(),
            "{id} {name}"
        );
        let contours = detail["_profile_listed_contours"]
            .as_array()
            .unwrap_or_else(|| panic!("{id} {name}: no contours' regions: {detail}"));
        let mut outer: Vec<usize> = contours
            .iter()
            .map(|p| p["loops"][0]["curves"].as_array().map_or(0, Vec::len))
            .collect();
        outer.sort_unstable();
        assert_eq!(outer, outlines, "{id} {name}");
    }
}

/// The item `name` of the corpus part of content id `id` and `size` bytes;
/// None (said why) without the corpus or the part.
fn corpus_item(id: &str, size: u64, name: &str) -> Option<Value> {
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        eprintln!("MITCAD_SLDPRT_CORPUS not set: skipped");
        return None;
    };
    let Some(path) = std::env::split_paths(&roots).find_map(|r| find(&r, id, size)) else {
        eprintln!("no part {id} in MITCAD_SLDPRT_CORPUS: skipped");
        return None;
    };
    let part = PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("the part has a configuration");
    let design = mitcad_sldprt::history::design_of(&part, active.id, "part")
        .expect("the part keeps a feature tree");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("a timeline");
    let item = items.iter().find(|i| i["name"] == name);
    Some(
        item.unwrap_or_else(|| panic!("{id}: no item {name}"))
            .clone(),
    )
}

/// A bar's tip pocket (mitcad#6490): a line splits its sketch into two
/// halves, and the cut lists both. The first region of the sketch's own
/// table of regions was read as the cut's list: half the pocket, without
/// the corner its fillet rounds.
#[test]
fn a_pocket_lists_both_halves_of_its_sketch() {
    let Some(cut) = corpus_item("368a8836", 805_888, "Cut-Extrude5") else {
        return;
    };
    let check = &cut["detail"]["_profile_listed_check"];
    let listed = check["value"].as_array().expect("the regions it lists");
    assert_eq!(listed.len(), 2, "{check}");
}

/// A bar's later cut that takes the regions its file lists keeps its walls
/// on the stored bodies (five holes), which tell the cuts before it where it
/// reached (mitcad#6490).
#[test]
fn a_cut_that_takes_its_listed_regions_keeps_its_walls() {
    let Some(cut) = corpus_item("013f9b4e", 1_896_448, "Cut-Extrude7") else {
        return;
    };
    let detail = &cut["detail"];
    assert_eq!(detail["_profile_listed"], "regions", "{detail}");
    let walls = detail["_cut_wall_points"].as_array().expect("its walls");
    assert_eq!(walls.len(), 5, "{detail}");
}
