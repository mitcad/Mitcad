// SPDX-License-Identifier: MIT
//! A survey scan larger than the memory it may take (mitcad#3434, the
//! acceptance of mitcad#3363): a generated coloured binary PLY bigger than
//! a memory cap set for the test is inserted from its path with Most Points
//! 500,000 and with All Points. Both succeed while the memory this thread
//! holds stays under the cap (this crate's allocator counts what the
//! test's own thread holds, its peak); the sampled cloud keeps at most
//! 500,000 points and the full one every valid point and its colour, read
//! back from its point data file.
//!
//! `survey_acceptance_of_a_large_file` (ignored) is the one-off run of the
//! ticket on a file of about 10 GB: Most Points 500,000 and All Points,
//! then saved, reopened without the scan file and Terrain Volume over the
//! whole cloud; run under a memory cap smaller than the file (a memory
//! limited job), it prints what it did. `MITCAD_SURVEY_ACCEPTANCE_DIR` is
//! the folder for the files (about twice the file's size free), and
//! `MITCAD_SURVEY_ACCEPTANCE_GB` the file's size (10 when not given).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use serde_json::json;

use mitcad_model::point_cloud_store::{self, StoreReader};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat};

use super::survey_point_cloud_tests::{DATA_DIR, command, folder, query};

/// The system allocator, counting what one thread holds while it measures.
struct Counting;

/// The bytes a thread holds beyond what it held when it began to measure,
/// and their peak.
#[derive(Clone, Copy, Default)]
struct Held {
    now: isize,
    peak: isize,
}

std::thread_local! {
    /// Some while this thread measures. A const thread local without a
    /// destructor, so the allocator may use it.
    static HELD: Cell<Option<Held>> = const { Cell::new(None) };
}

fn count(change: isize) {
    let _ = HELD.try_with(|cell| {
        if let Some(mut held) = cell.get() {
            held.now = held.now.saturating_add(change);
            held.peak = held.peak.max(held.now);
            cell.set(Some(held));
        }
    });
}

fn signed(size: usize) -> isize {
    isize::try_from(size).unwrap_or(isize::MAX)
}

// SAFETY: every call goes to the system allocator unchanged; the counting
// only reads and writes a thread-local Cell and does not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(signed(layout.size()));
        // SAFETY: the caller's contract is the system allocator's.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(signed(layout.size()));
        // SAFETY: as in `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count(signed(new_size) - signed(layout.size()));
        // SAFETY: as in `alloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(-signed(layout.size()));
        // SAFETY: as in `alloc`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The result of `f` and the most bytes this thread held more than before
/// while it ran.
fn measured<T>(f: impl FnOnce() -> T) -> (T, usize) {
    HELD.set(Some(Held::default()));
    let result = f();
    let held = HELD.replace(None).unwrap_or_default();
    (result, usize::try_from(held.peak).unwrap_or(0))
}

/// Points of a row of the generated survey.
const ROW: u64 = 3000;
/// Every this many points one is not three finite numbers (its x is NaN):
/// left out, with a warning.
const BAD_EVERY: u64 = 1_000_003;

fn is_bad(i: u64) -> bool {
    i % BAD_EVERY == BAD_EVERY - 1
}

/// The `i`-th point of the generated survey (mm), as the file has it: a
/// grid of 10 mm, its height a slope with small steps.
fn point(i: u64) -> [f32; 3] {
    let (col, row) = (i % ROW, i / ROW);
    [
        col as f32 * 10.0,
        row as f32 * 10.0,
        (row % 1000) as f32 * 2.0 + (i % 7) as f32 * 0.5,
    ]
}

/// The `i`-th point's colour.
fn color(i: u64) -> [u8; 3] {
    [(i % 251) as u8, (i / 251 % 241) as u8, (i % 7 * 30) as u8]
}

/// Writes a coloured binary PLY of `count` points, streamed (never held
/// whole); returns its valid points.
fn write_survey(path: &Path, count: u64) -> u64 {
    let file = std::fs::File::create(path).unwrap();
    let mut out = BufWriter::with_capacity(1 << 20, file);
    write!(
        out,
        "ply\nformat binary_little_endian 1.0\ncomment a generated survey\nelement vertex {count}\n\
         property float x\nproperty float y\nproperty float z\n\
         property uchar red\nproperty uchar green\nproperty uchar blue\nend_header\n"
    )
    .unwrap();
    let mut record = [0u8; 15];
    let mut valid = 0;
    for i in 0..count {
        let mut p = point(i);
        if is_bad(i) {
            p[0] = f32::NAN;
        } else {
            valid += 1;
        }
        for (k, c) in p.iter().enumerate() {
            record[4 * k..4 * k + 4].copy_from_slice(&c.to_le_bytes());
        }
        record[12..].copy_from_slice(&color(i));
        out.write_all(&record).unwrap();
    }
    out.flush().unwrap();
    valid
}

/// Checks every point and colour of a full import's point data file
/// against the generated survey, in order, the bad points left out.
fn check_every_point(doc: &Document<MockKernel>, valid: u64) {
    let data = doc.point_clouds()[0].data.clone().unwrap();
    assert_eq!(data.count, valid);
    assert!(data.colored);
    let path = point_cloud_store::locate(&data).unwrap();
    let mut reader = StoreReader::open(&path).unwrap();
    let mut i = 0u64;
    let mut seen = 0u64;
    reader
        .for_each_chunk(None, |_, chunk| -> Result<bool, ()> {
            for (k, p) in chunk.points.iter().enumerate() {
                while is_bad(i) {
                    i += 1;
                }
                let want = point(i);
                // Single precision from each chunk's own middle.
                for c in 0..3 {
                    assert!(
                        (p[c] - f64::from(want[c])).abs() < 1e-2,
                        "point {i}: {p:?}, not {want:?}"
                    );
                }
                assert_eq!(chunk.colors[k], color(i), "the colour of point {i}");
                i += 1;
                seen += 1;
            }
            Ok(true)
        })
        .unwrap();
    assert_eq!(seen, valid);
}

/// The memory cap of the narrow test.
const CAP: usize = 128 << 20;

#[test]
fn a_survey_larger_than_the_memory_cap_comes_in_sampled_and_whole() {
    let _turn = DATA_DIR.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("large");
    let scan = dir.join("survey.ply");
    // 10 million points of 15 bytes: about 143 MiB, more than the cap.
    let count = 10_000_000;
    let valid = write_survey(&scan, count);
    let size = std::fs::metadata(&scan).unwrap().len();
    assert!(size > CAP as u64, "the file is {size} bytes");

    // Most Points 500,000: thinned while it is read.
    let mut doc = Document::new(MockKernel::default());
    let (inserted, peak) = measured(|| {
        command(
            &mut doc,
            json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "unit": "mm",
                   "max_points": 500_000}),
        )
    });
    assert!(peak < CAP, "Most Points held {peak} bytes, more than {CAP}");
    let kept = inserted["count"].as_u64().unwrap();
    assert!(kept <= 500_000 && kept > 400_000, "{inserted}");
    assert_eq!(inserted["stored"], json!(false), "{inserted}");
    drop(doc);

    // All Points: every valid point and colour in its point data file.
    let mut doc = Document::new(MockKernel::default());
    let (inserted, peak) = measured(|| {
        command(
            &mut doc,
            json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "unit": "mm",
                   "all_points": true}),
        )
    });
    assert!(peak < CAP, "All Points held {peak} bytes, more than {CAP}");
    assert_eq!(inserted["count"], json!(valid), "{inserted}");
    assert_eq!(inserted["stored"], json!(true), "{inserted}");
    check_every_point(&doc, valid);
    drop(doc);
    // The test's large files go; the point data goes with its design.
    let _ = std::fs::remove_file(&scan);
    point_cloud_store::sweep(None, point_cloud_store::SWEEP_GRACE);
}

#[test]
#[ignore = "a one-off acceptance run on a file of about 10 GB under a memory cap"]
fn survey_acceptance_of_a_large_file() {
    let _turn = DATA_DIR.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::path::PathBuf::from(
        std::env::var_os("MITCAD_SURVEY_ACCEPTANCE_DIR")
            .expect("MITCAD_SURVEY_ACCEPTANCE_DIR: the folder for the files"),
    );
    let gigabytes: f64 = std::env::var("MITCAD_SURVEY_ACCEPTANCE_GB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10.0);
    std::fs::create_dir_all(&dir).unwrap();
    point_cloud_store::set_data_dir(Some(dir.join("point-data")));
    let scan = dir.join("survey.ply");
    // Whole rows of 15-byte points.
    let count = ((gigabytes * 1e9 / 15.0) as u64).div_ceil(ROW) * ROW;
    let clock = Instant::now();
    let valid = write_survey(&scan, count);
    let size = std::fs::metadata(&scan).unwrap().len();
    println!(
        "acceptance: wrote {count} points ({valid} valid), {:.2} GB, in {:.0} s",
        size as f64 / 1e9,
        clock.elapsed().as_secs_f64()
    );

    let mut doc = Document::new(MockKernel::default());
    let clock = Instant::now();
    let (inserted, peak) = measured(|| {
        command(
            &mut doc,
            json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "unit": "mm",
                   "max_points": 500_000}),
        )
    });
    let kept = inserted["count"].as_u64().unwrap();
    println!(
        "acceptance: Most Points 500000 kept {kept} of {} in {:.0} s, peak {} MiB held",
        inserted["file_points"],
        clock.elapsed().as_secs_f64(),
        peak >> 20
    );
    assert!(kept <= 500_000, "{inserted}");
    drop(doc);

    let mut doc = Document::new(MockKernel::default());
    let clock = Instant::now();
    let (inserted, peak) = measured(|| {
        command(
            &mut doc,
            json!({"cmd": "insert_point_cloud", "path": scan.to_string_lossy(), "unit": "mm",
                   "all_points": true}),
        )
    });
    println!(
        "acceptance: All Points kept {} in {:.0} s, peak {} MiB held",
        inserted["count"],
        clock.elapsed().as_secs_f64(),
        peak >> 20
    );
    assert_eq!(inserted["count"], json!(valid), "{inserted}");
    let name = inserted["name"].as_str().unwrap().to_owned();
    let design = dir.join("Acceptance.mitcad");
    let clock = Instant::now();
    doc.save_file(&design, FileFormat::Single).unwrap();
    println!(
        "acceptance: saved in {:.0} s",
        clock.elapsed().as_secs_f64()
    );
    drop(doc);
    // Reopened without the scan file.
    let moved = dir.join("survey-moved.ply");
    std::fs::rename(&scan, &moved).unwrap();
    let mut back = Document::load_design(&design, MockKernel::default()).unwrap();
    back.recompute();
    assert!(
        back.load_warnings().is_empty(),
        "{:?}",
        back.load_warnings()
    );
    let clock = Instant::now();
    let (volume, peak) = measured(|| {
        query(
            &back,
            json!({"query": "terrain_volume", "name": name, "cell": 1000, "datum": 0}),
        )
    });
    println!(
        "acceptance: Terrain Volume over {} points in {:.0} s, peak {} MiB held: {volume}",
        volume["points"],
        clock.elapsed().as_secs_f64(),
        peak >> 20
    );
    assert_eq!(volume["points"], json!(valid), "{volume}");
    drop(back);
    point_cloud_store::sweep(None, point_cloud_store::SWEEP_GRACE);
}
