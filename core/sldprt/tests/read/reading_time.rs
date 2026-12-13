// SPDX-License-Identifier: MIT
//! The reading time of a part whose bodies the reader builds with many
//! exact intersections (mitcad#4516): one of three corpus parts with many
//! blends, cliff-edge blends against intersection edges among them, that
//! together took about 14 minutes to read (the exact
//! intersections' surface evaluations allocated, and the same curves were
//! refined again for each blend face). The part is found by its content id
//! (the first 8 hex digits of its SHA-256) under `MITCAD_SLDPRT_CORPUS`
//! (private, never committed); skipped without it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;

/// The part's content id and its size in bytes (only files of that size are
/// hashed).
const PART: (&str, u64) = ("4626d8da", 7_737_400);

/// The longest the part's bodies may take to read (on the usual machines;
/// times `MITCAD_TEST_TIME_SCALE`).
const LIMIT: Duration = Duration::from_secs(90);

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

#[test]
fn a_part_of_many_exact_intersections_reads_in_time() {
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        eprintln!("MITCAD_SLDPRT_CORPUS not set: skipped");
        return;
    };
    let (id, size) = PART;
    let Some(path) = std::env::split_paths(&roots).find_map(|r| find(&r, id, size)) else {
        eprintln!("the part {id} is not in MITCAD_SLDPRT_CORPUS: skipped");
        return;
    };
    let started = Instant::now();
    let part = PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("the part has a configuration");
    let b = part.bodies(active.id, &mitcad_xt::Options::default());
    let took = started.elapsed();
    let faces: usize = b.bodies.iter().map(|x| x.body.faces.len()).sum();
    let issues: usize = b.bodies.iter().map(|x| x.issues.len()).sum();
    println!(
        "the part {id}: {} bodies, {faces} faces, {issues} issues, read in {:.1} s",
        b.bodies.len(),
        took.as_secs_f64()
    );
    assert!(b.errors.is_empty(), "XT data not read: {:?}", b.errors);
    assert!(!b.bodies.is_empty() && faces > 0, "no bodies read");
    mitcad_test_time::assert_within("reading the part's bodies", took, LIMIT);
}
