// SPDX-License-Identifier: MIT
//! The reading times of three corpus parts whose bodies the reader builds
//! with many exact intersections (mitcad#4516, mitcad#4610): parts with many
//! blends, cliff-edge blends against intersection edges among them, that
//! together took about 14 minutes to read (on an idle machine 38 s, 425 s
//! and 384 s: the exact intersections' surface evaluations allocated, and
//! the same curves were refined again for each blend face; later the feet's
//! B-surface derivatives were taken by differences of nine points and four
//! more for the normal, mitcad#4610, and the analytic surfaces' and their
//! offsets' still so until mitcad#4693). One test per part, each with its own
//! limit, so that each part's time shows; each also runs as a ctest of its
//! own (`core.sldprt.reading_time_1` to `_3`, core/CMakeLists.txt), so
//! that a check's log shows each part's time (mitcad#4693). The limits: see
//! below (first set from a read of 61 s on a loaded check slot after
//! mitcad#4516, then from the reads of a fully loaded check, mitcad#4671).
//! Each part
//! is found by its content id (the first 8 hex digits of its SHA-256) under
//! `MITCAD_SLDPRT_CORPUS` (private, never committed); skipped without it.
//!
//! The limits are on the reading thread's processor time, not the wall
//! time (mitcad#4671): the reader runs on the test's own thread, so its
//! waits for a processor do not count. A fully loaded machine still slows
//! the read itself (two threads on every core, a lower clock): in one
//! check the first two parts took 148 s of processor time each (171 s and
//! 161 s on the wall clock), where a lighter check read them in 66 s and
//! 60 s on the wall clock and the third in 5 s. The limits are those
//! loaded times with half as much again for room, 225 s each, and for the
//! third its 5 s times the same slowdown of about 2.3 with that room, 20 s.
//! In the checks after that (mitcad#4693, twelve bundle checks on shared
//! slots) the three ctests took at most 112 s, 81 s and 14.2 s of wall time
//! (most of them 55-65 s, 51-60 s and 4-5 s): the first two limits stay,
//! two and almost three times the worst of those; the third, whose worst
//! was three times its usual, is now 25 s, 1.7 times its worst. The checks'
//! own records of the ctests' processor times after round 4 of mitcad#4693
//! (fourteen bundle checks, each test on a cluster node or the main host):
//! 56-69 s, 52-70 s and 3.1-7.4 s on the nodes, up to 88 s, 92 s and 9 s
//! on the main host; the limits stay, 2.4 to 2.8 times the worst of those.
//! A read back
//! at its time before mitcad#4516 (384 s, 425 s and 38 s on an idle
//! machine) fails them. Both times are printed (seen with `--nocapture`)
//! and named in the message when the read is over the limit.

use std::path::{Path, PathBuf};
use std::time::Duration;

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;
use mitcad_test_time::ThreadClock;

/// A part of the test: its content id, its size in bytes (only files of
/// that size are hashed), its reading time before mitcad#4516 on an idle
/// machine and the most processor time the reading thread may use for its
/// bodies now (on the usual machines, loaded ones too; times
/// `MITCAD_TEST_TIME_SCALE`).
struct Part {
    id: &'static str,
    size: u64,
    before: Duration,
    limit: Duration,
}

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

/// Reads the part's bodies of its active configuration and checks that
/// they are read within the part's limit.
fn reads_in_time(part: &Part) {
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        eprintln!("MITCAD_SLDPRT_CORPUS not set: skipped");
        return;
    };
    let id = part.id;
    let Some(path) = std::env::split_paths(&roots).find_map(|r| find(&r, id, part.size)) else {
        eprintln!("the part {id} is not in MITCAD_SLDPRT_CORPUS: skipped");
        return;
    };
    let clock = ThreadClock::start();
    let file = PartFile::open(&path).expect("the part opens");
    let active = file.active().expect("the part has a configuration");
    let b = file.bodies(active.id, &mitcad_xt::Options::default());
    let took = clock.took();
    let faces: usize = b.bodies.iter().map(|x| x.body.faces.len()).sum();
    let issues: usize = b.bodies.iter().map(|x| x.issues.len()).sum();
    let read = format!(
        "the part {id}: {} bodies, {faces} faces, {issues} issues, read in {} \
         ({:.1} times faster than the {:.0} s before mitcad#4516 on an idle machine)",
        b.bodies.len(),
        clock.describe(),
        part.before.as_secs_f64() / took.as_secs_f64().max(1e-3),
        part.before.as_secs_f64()
    );
    println!("{read}");
    assert!(
        b.errors.is_empty(),
        "{read}; XT data not read: {:?}",
        b.errors
    );
    assert!(!b.bodies.is_empty() && faces > 0, "{read}; no bodies read");
    mitcad_test_time::assert_within(&format!("reading the bodies ({read})"), took, part.limit);
}

#[test]
fn a_part_of_many_exact_intersections_reads_in_time() {
    reads_in_time(&Part {
        id: "4626d8da",
        size: 7_737_400,
        before: Duration::from_secs(384),
        limit: Duration::from_secs(225),
    });
}

#[test]
fn a_second_part_of_many_exact_intersections_reads_in_time() {
    reads_in_time(&Part {
        id: "9e96bf3b",
        size: 15_365_819,
        before: Duration::from_secs(425),
        limit: Duration::from_secs(225),
    });
}

#[test]
fn a_third_part_of_many_exact_intersections_reads_in_time() {
    reads_in_time(&Part {
        id: "35bf9dc6",
        size: 9_369_600,
        before: Duration::from_secs(38),
        limit: Duration::from_secs(25),
    });
}
