// SPDX-License-Identifier: MIT
//! The feature history reader (mitcad#2930) on the corpus
//! `MITCAD_SLDPRT_CORPUS` names (folders, with their subfolders); skipped
//! without it. Every part's active configuration is read into its design;
//! the counts are printed per feature kind (read and translated), with the
//! sketches' entities not read and the parts whose whole history is
//! translated (no file names), and how extrusions take their regions: the
//! listed regions later uses take, the listed regions, contours and region
//! boxes read but not taken, against the choice among all the sketch's
//! regions, with the causes of listed regions not read (mitcad#5200).
//! Whether a replay gives the stored bodies
//! is the import's (`import_sldprt`), not checked here.
//!
//! Ignored in `core.sldprt`: the whole corpus takes over twenty minutes,
//! too long for the scoped check. The ctests `sldprt.corpus_reads.1` to `.12` run (each its shard, `MITCAD_SLDPRT_SHARD`)
//! it with the group's other corpus tests (`--ignored`), only in the full
//! check (`FULL_ONLY` in `tools/ctest-fingerprints.py`); by hand:
//! `cargo test --release -p mitcad-sldprt --test read history_corpus -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mitcad_sldprt::PartFile;

fn parts(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            parts(&p, out);
        } else if mitcad_sldprt::is_part_path(&p) {
            out.push(p);
        }
    }
}

/// The census line of a listed choice not read for the cause `cause`.
fn cause_key(cause: &'static str) -> &'static str {
    match cause {
        "no longer has" => "listed choices not read: a curve the sketch no longer has",
        "pieces of the sketch's curves" => "listed choices not read: pieces of curves",
        "does not close" => "listed choices not read: a contour that does not close",
        "cross" => "listed choices not read: loops that cross",
        "keep no box" => "listed choices not read: regions keep no box",
        "no one region" => "listed choices not read: loops bound no one region",
        "no loop" => "listed choices not read: curves make no loop",
        "outside of the sketch" => "listed choices not read: round the outside",
        _ => "listed choices not read: another cause",
    }
}

#[test]
#[ignore = "the whole corpus: ctests sldprt.corpus_reads.1 to .12, in the full check"]
fn the_corpus_histories_read() {
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        eprintln!("MITCAD_SLDPRT_CORPUS not set: skipped");
        return;
    };
    let mut all = Vec::new();
    for root in std::env::split_paths(&roots) {
        parts(&root, &mut all);
    }
    let all = super::corpus::of_shard(all);
    let mut kinds: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut count = |k: &'static str, n: usize| *counts.entry(k).or_default() += n;
    for path in &all {
        let Ok(part) = PartFile::open(path) else {
            count("parts not opened", 1);
            continue;
        };
        let Some(active) = part.active() else {
            count("parts without configurations", 1);
            continue;
        };
        let Some(design) = mitcad_sldprt::history::design_of(&part, active.id, "part") else {
            count("parts without a feature tree", 1);
            continue;
        };
        count("parts with a feature tree", 1);
        if design.replayable() {
            count("parts whose history is translated whole", 1);
        }
        for (k, (read, translated)) in design.counts() {
            let e = kinds.entry(k).or_default();
            e.0 += read;
            e.1 += translated;
        }
        // The design is well formed for the import.
        assert_eq!(design.dump["schema"], "mitcad-f3d-dump");
        let items = design.dump["timeline"]["items"]
            .as_array()
            .map_or(0, Vec::len);
        count("timeline items", items);
        // How extrusions take their regions (mitcad#5199, mitcad#5200):
        // the listed regions a later use takes, what the file lists but is
        // not taken (a first use's regions, contours, region boxes),
        // against the choice among all the sketch's regions.
        for item in design.dump["timeline"]["items"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let detail = &item["detail"];
            if detail["_profile_listed"] == "regions" {
                count("extrusions taking their listed regions", 1);
            }
            if detail["_profile_listed_contours_besides"].is_u64() {
                count(
                    "later uses listing contours besides their regions (the regions taken as they are)",
                    1,
                );
            }
            // Their contours' regions, which the replay adds where the
            // stored bodies agree (mitcad#5769).
            if detail["_profile_listed_contours"].is_array() {
                count(
                    "later uses whose contours besides their regions the replay checks",
                    1,
                );
            }
            match detail["_profile_listed_not_taken"].as_str() {
                Some("regions") => count("listed regions read, not taken", 1),
                Some("contours") => count("listed contours read, not taken", 1),
                Some("regions_and_contours") => {
                    count("listed regions and contours read, not taken", 1)
                }
                Some("boxes") => count("listed region boxes read, not taken", 1),
                _ => {}
            }
            // What goes to the replay to be taken where the stored bodies
            // agree (mitcad#5499), by what it lists.
            match detail["_profile_listed_check"]["kind"].as_str() {
                Some("regions") => count("listed regions the replay checks", 1),
                Some("contours") => count("listed contours the replay checks", 1),
                Some("regions_and_contours") => {
                    count("listed regions and contours the replay checks", 1)
                }
                Some("points") => count("listed regions by points the replay checks", 1),
                Some("boxes") => count("listed region boxes the replay checks", 1),
                _ => {}
            }
            if detail["_profile_among_all"] == true {
                count("extrusions choosing among all the sketch's regions", 1);
            }
        }
        for feature in &design.features {
            let Some(note) = feature
                .notes
                .iter()
                .find(|n| n.contains("the regions it takes are not read ("))
            else {
                continue;
            };
            let cause = [
                "no longer has",
                "pieces of the sketch's curves",
                "does not close",
                "cross",
                "keep no box",
                "no one region",
                "no loop",
                "outside of the sketch",
            ]
            .into_iter()
            .find(|c| note.contains(c))
            .unwrap_or("another cause");
            count(cause_key(cause), 1);
        }
    }
    for (k, v) in &counts {
        println!("{v:6} {k}");
    }
    for (k, (read, translated)) in &kinds {
        println!("{translated:6} of {read:6} {k} translated");
    }
}
