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
//! on the main host; the limits stayed, 2.4 to 2.8 times the worst of
//! those. Round 7 of mitcad#4693 (a B-surface's continuation past its
//! ranges with exact derivatives: the offset feet's Newton searches there
//! had stalled) took each of the three tests to 0.5-0.8 s of the whole
//! test process's processor time in both bundle checks that ran it, on
//! nodes that had read the parts in about 60 s, 55 s and 3.5 s just before
//! (and those checks' corpus shards that hold the slow parts read some
//! 300-450 s faster). The limits are now the 10x targets themselves, 38 s,
//! 42 s and 3.8 s, so a check that passes the tests shows each part read at
//! least ten times faster than before mitcad#4516; that is still about 50,
//! 50 and 6 times the processor time those checks recorded, room for a
//! fully loaded node (about 2.3 times slower).
//! A read back at its time before mitcad#4516 (384 s, 425 s and 38 s on
//! an idle machine), or at that of the rounds before round 7 (about 60 s,
//! 55 s and 3.5 s), fails them. Both times are named in the message when
//! the read is over the limit.
//!
//! A time says little when the bodies are not those of the file: each test
//! also checks that the part reads into the bodies and faces it read into
//! before the speed-ups (1 body of 665 faces, 4 bodies of 1032, 1 of 901),
//! with no issue, so a read cannot get faster by giving up on faces. A part
//! that is not found is skipped with a line on the process's standard
//! error that `core.sldprt.reading_time_1` to `_3` take as ctest's skip
//! (core/CMakeLists.txt): a check's record then says skipped, not passed
//! in a second.
//!
//! Each test writes its part's times and where its read went by the
//! reader's own steps (`mitcad_xt::profile`: each call path's calls, time
//! and own time, each step's own time over its paths, and what the scopes
//! cost themselves) straight to the process's standard error, past the
//! test harness's capture: the check keeps every test's whole output in
//! the test's log, so each check that runs the tests shows the parts'
//! hot steps without a profiler run of its own (mitcad#4693; the times
//! include the scopes' cost, which the last line gives).

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;
use mitcad_test_time::ThreadClock;
use mitcad_xt::profile::{self, Report};

/// The rows of a profile shown: those of at least this share of the read.
const SHOWN_SHARE: f64 = 0.002;
/// The most rows of the call paths and of the scopes shown.
const MOST_PATHS: usize = 120;
const MOST_SCOPES: usize = 30;
/// Scopes entered to time what one costs.
const CALIBRATION: u32 = 200_000;

/// Where the read went, by the reader's steps (`mitcad_xt::profile`): its
/// call paths (each scope's calls, time and own time, children indented
/// under their parents), then each scope's own time summed over its
/// paths, and what the scopes cost themselves. `wall`: the read's wall
/// time, the profile's own clock.
fn steps_text(steps: &Report, wall: Duration) -> String {
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let all = wall.as_secs_f64().max(1e-9);
    let share = |d: Duration| 100.0 * d.as_secs_f64() / all;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "where the read went (wall {:.0} ms; calls, ms with the steps inside, ms of its own, % of the read):",
        ms(wall)
    );
    let mut shown = 0;
    for r in &steps.rows {
        if r.total.as_secs_f64() < SHOWN_SHARE * all {
            continue;
        }
        if shown == MOST_PATHS {
            let _ = writeln!(out, "  ...");
            break;
        }
        shown += 1;
        let _ = writeln!(
            out,
            "  {:indent$}{} {} {:.1} {:.1} {:.1}%",
            "",
            r.name,
            r.calls,
            ms(r.total),
            ms(r.own),
            share(r.total),
            indent = 2 * r.depth
        );
    }
    let _ = writeln!(
        out,
        "by step, own time first (calls, ms of its own, %, ms with the steps inside):"
    );
    for r in steps.by_scope().iter().take(MOST_SCOPES) {
        let _ = writeln!(
            out,
            "  {} {} {:.1} {:.1}% {:.1}",
            r.name,
            r.calls,
            ms(r.own),
            share(r.own),
            ms(r.total)
        );
    }
    // What one scope costs, timed on the same machine just after: the
    // scopes' share of the read.
    profile::start();
    let began = Instant::now();
    for i in 0..CALIBRATION {
        let _s = profile::scope("calibration");
        std::hint::black_box(i);
    }
    let each = began.elapsed().as_secs_f64() / f64::from(CALIBRATION);
    let _ = profile::finish();
    let _ = writeln!(
        out,
        "{} scopes entered, {:.0} ns each: about {:.0} ms ({:.1}%) of the read",
        steps.entries,
        each * 1e9,
        each * 1e3 * steps.entries as f64,
        100.0 * each * steps.entries as f64 / all
    );
    out
}

/// A part of the test: its content id, its size in bytes (only files of
/// that size are hashed), its reading time before mitcad#4516 on an idle
/// machine, the most processor time the reading thread may use for its
/// bodies now (on the usual machines, loaded ones too; times
/// `MITCAD_TEST_TIME_SCALE`), and the bodies and faces it reads into (with
/// no issue).
struct Part {
    id: &'static str,
    size: u64,
    before: Duration,
    limit: Duration,
    bodies: usize,
    faces: usize,
}

/// The start of the line a test writes when it skips its part, which the
/// ctests take as ctest's skip (`SKIP_REGULAR_EXPRESSION` of
/// `core.sldprt.reading_time_1` to `_3`, core/CMakeLists.txt).
const SKIPPED: &str = "reading time: skipped";

/// Writes the line straight to the process's standard error, past the test
/// harness's capture (which keeps a passing test's output to itself), so
/// that the check's log of the test holds it.
fn to_log(text: &str) {
    let mut err = std::io::stderr().lock();
    let _ = err.write_all(text.as_bytes());
    let _ = err.write_all(b"\n");
    let _ = err.flush();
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
    let id = part.id;
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        to_log(&format!(
            "{SKIPPED} (the part {id}: MITCAD_SLDPRT_CORPUS not set)"
        ));
        return;
    };
    let Some(path) = std::env::split_paths(&roots).find_map(|r| find(&r, id, part.size)) else {
        to_log(&format!(
            "{SKIPPED} (the part {id} is not in MITCAD_SLDPRT_CORPUS)"
        ));
        return;
    };
    let clock = ThreadClock::start();
    let wall = Instant::now();
    profile::start();
    let opening = profile::scope("open");
    let file = PartFile::open(&path).expect("the part opens");
    let active = file.active().expect("the part has a configuration");
    drop(opening);
    let reading = profile::scope("bodies");
    let b = file.bodies(active.id, &mitcad_xt::Options::default());
    drop(reading);
    let steps = profile::finish();
    let wall = wall.elapsed();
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
    // Straight to the process's stderr, past the test harness's capture:
    // the check keeps each test's whole output in its log (tools/testrun,
    // "Each test's whole output"), and so has the time and where it went
    // without a run of its own (mitcad#4693).
    let mut log = String::new();
    log.push_str(&read);
    log.push('\n');
    log.push_str(&steps_text(&steps, wall));
    to_log(log.trim_end());
    assert!(
        b.errors.is_empty(),
        "{read}; XT data not read: {:?}",
        b.errors
    );
    // The bodies of the file, as read before the speed-ups: a faster read
    // that gives up on faces is no speed-up.
    assert_eq!(
        (b.bodies.len(), faces),
        (part.bodies, part.faces),
        "{read}; the bodies and faces read are not those of the part (expected {} bodies, {} faces)",
        part.bodies,
        part.faces
    );
    let first_issues: Vec<&String> = b
        .bodies
        .iter()
        .flat_map(|x| x.issues.iter())
        .take(5)
        .collect();
    assert_eq!(
        issues, 0,
        "{read}; the part read with issues, the first ones: {first_issues:?}"
    );
    mitcad_test_time::assert_within(&format!("reading the bodies ({read})"), took, part.limit);
}

#[test]
fn a_part_of_many_exact_intersections_reads_in_time() {
    reads_in_time(&Part {
        id: "4626d8da",
        size: 7_737_400,
        before: Duration::from_secs(384),
        limit: Duration::from_secs(38),
        bodies: 1,
        faces: 665,
    });
}

#[test]
fn a_second_part_of_many_exact_intersections_reads_in_time() {
    reads_in_time(&Part {
        id: "9e96bf3b",
        size: 15_365_819,
        before: Duration::from_secs(425),
        limit: Duration::from_secs(42),
        bodies: 4,
        faces: 1032,
    });
}

#[test]
fn a_third_part_of_many_exact_intersections_reads_in_time() {
    reads_in_time(&Part {
        id: "35bf9dc6",
        size: 9_369_600,
        before: Duration::from_secs(38),
        limit: Duration::from_millis(3_800),
        bodies: 1,
        faces: 901,
    });
}
