// SPDX-License-Identifier: MIT
//! The walls of a cut that takes the regions its file lists (mitcad#6490),
//! on a corpus part under `MITCAD_SLDPRT_CORPUS` (private, never committed;
//! found by its content id, the first 8 hex digits of its SHA-256, among the
//! files of its size; skipped without it), and [`corpus_item`], which the
//! tests of the region lists share.

use std::path::{Path, PathBuf};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;
use serde_json::Value;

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

/// The item `name` of the corpus part of content id `id` and `size` bytes;
/// None (said why) without the corpus or the part.
pub(crate) fn corpus_item(id: &str, size: u64, name: &str) -> Option<Value> {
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
