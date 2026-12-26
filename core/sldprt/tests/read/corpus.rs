// SPDX-License-Identifier: MIT
//! The reader on the corpus `MITCAD_SLDPRT_CORPUS` names (folders, with
//! their subfolders); skipped without it. Every container opens, every
//! XT transmit the parts keep reads to its end, and the counts are
//! printed by reason (no file names).
//!
//! `MITCAD_SLDPRT_SHARD=i/n` (1 <= i <= n) keeps every n-th file from the
//! i-th on, in the walk's sorted order, so that the ctests
//! `sldprt.corpus_reads.1` to `.12` read the corpus side by side; without
//! it the whole corpus is read, as by hand.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mitcad_sldprt::{AssemblyFile, BodySource, PartFile};

fn files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files(&p, out);
        } else if mitcad_sldprt::is_part_path(&p) || mitcad_sldprt::is_assembly_path(&p) {
            out.push(p);
        }
    }
}

/// The shard `MITCAD_SLDPRT_SHARD` names (`i/n`, 1-based), if any.
pub(crate) fn shard() -> Option<(usize, usize)> {
    let v = std::env::var("MITCAD_SLDPRT_SHARD").ok()?;
    let (i, n) = v.split_once('/')?;
    let (i, n) = (
        i.trim().parse::<usize>().ok()?,
        n.trim().parse::<usize>().ok()?,
    );
    assert!(
        n >= 1 && (1..=n).contains(&i),
        "MITCAD_SLDPRT_SHARD {v}: not i/n with 1 <= i <= n"
    );
    Some((i, n))
}

/// The files of this test's shard: every n-th from the i-th (all without a shard).
pub(crate) fn of_shard(all: Vec<PathBuf>) -> Vec<PathBuf> {
    match shard() {
        Some((i, n)) => all.into_iter().skip(i - 1).step_by(n).collect(),
        None => all,
    }
}

#[test]
#[ignore = "the whole corpus: ctests sldprt.corpus_reads.1 to .12, in the full check"]
fn the_corpus_reads() {
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        eprintln!("MITCAD_SLDPRT_CORPUS not set: skipped");
        return;
    };
    let mut all = Vec::new();
    for root in std::env::split_paths(&roots) {
        files(&root, &mut all);
    }
    let all = of_shard(all);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut count = |k: String| *counts.entry(k).or_default() += 1;
    let mut xt_errors = Vec::new();
    for path in &all {
        if mitcad_sldprt::is_part_path(path) {
            let part = match PartFile::open(path) {
                Ok(p) => p,
                Err(e) => {
                    count(format!("part not read: {e}"));
                    continue;
                }
            };
            count(format!("part in a {}", part.container.kind.name()));
            let Some(active) = part.active() else {
                count("part without configurations".into());
                continue;
            };
            let b = part.bodies(active.id, &mitcad_xt::Options::default());
            xt_errors.extend(b.errors.iter().cloned());
            count(format!("part bodies from: {}", b.source.name()));
            if b.source != BodySource::None {
                let issues = b.bodies.iter().filter(|x| !x.issues.is_empty()).count();
                count(format!(
                    "part bodies {}",
                    if issues == 0 {
                        "read whole"
                    } else {
                        "with geometry not read"
                    }
                ));
                for body in &b.bodies {
                    for i in &body.issues {
                        count(format!("issue: {i}"));
                    }
                }
            }
        } else {
            match AssemblyFile::open(path) {
                Ok(a) => {
                    count("assembly read".into());
                    let refs: usize = a.tree.models.iter().map(|m| m.references.len()).sum();
                    if refs == 0 {
                        count("assembly without components".into());
                    }
                }
                Err(e) => count(format!("assembly not read: {e}")),
            }
        }
    }
    for (k, v) in &counts {
        println!("{v:6} {k}");
    }
    // (No file names: the count of each reason.)
    let not_read: Vec<_> = counts
        .iter()
        .filter(|(k, _)| k.starts_with("part not read: ") || k.starts_with("assembly not read: "))
        .collect();
    assert!(not_read.is_empty(), "files not read: {not_read:?}");
    assert!(
        xt_errors.is_empty(),
        "XT data not read: {:?}",
        &xt_errors[..xt_errors.len().min(10)]
    );
}
