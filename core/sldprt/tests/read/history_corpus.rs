// SPDX-License-Identifier: MIT
//! The feature history reader (mitcad#2930) on the corpus
//! `MITCAD_SLDPRT_CORPUS` names (folders, with their subfolders); skipped
//! without it. Every part's active configuration is read into its design;
//! the counts are printed per feature kind (read and translated), with the
//! sketches' entities not read and the parts whose whole history is
//! translated (no file names). Whether a replay gives the stored bodies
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
    }
    for (k, v) in &counts {
        println!("{v:6} {k}");
    }
    for (k, (read, translated)) in &kinds {
        println!("{translated:6} of {read:6} {k} translated");
    }
}
