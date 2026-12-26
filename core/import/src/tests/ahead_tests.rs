// SPDX-License-Identifier: MIT
//! Definitions evaluated ahead in parallel (mitcad#95) and work beside the replay (mitcad#103).

use super::*;
use mitcad_model_api::DocumentApi;

// An item's definitions evaluated ahead, in parallel (mitcad#95).

/// One profile of the two rectangles extruded as a new body (as
/// [`slow_profile_import`]) against the file's state `right` on `kernel`,
/// with `threads`: the report, each feature's name and definition, the
/// seconds the import took, and the kernel (whose forks count the slow
/// extrusions stopped in its `stopped`).
fn ahead_import(
    threads: usize,
    known: bool,
    right: (&str, f64, bool),
    kernel: impl Fn() -> MockKernel,
    item_seconds: f64,
) -> (
    DesignReport,
    Vec<Value>,
    f64,
    Arc<std::sync::atomic::AtomicUsize>,
) {
    let items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(MockKernel {
        slow: None,
        ..kernel()
    });
    import_design(
        &mut reference,
        &timeline_dump(items[..1].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let (region, distance, flip) = right;
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
               "extent": {"type": "distance", "distance": distance}, "flip": flip,
               "operation": "new_body"}),
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&reference)],
        items: if known {
            HashMap::from([(1, 1)])
        } else {
            HashMap::new()
        },
        ..TestGeometry::default()
    };
    let mut doc = Document::new(kernel());
    let started = std::time::Instant::now();
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options {
            item_seconds,
            threads,
            ..Options::default()
        },
    );
    let elapsed = started.elapsed().as_secs_f64();
    let features = doc
        .features()
        .map(|f| f.uid)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|uid| {
            let text = doc
                .query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                .unwrap();
            serde_json::from_str::<Value>(&text).unwrap()
        })
        .collect();
    (report, features, elapsed, Arc::clone(&doc.kernel().stopped))
}

/// The items as the report writes them, without the times measured
/// ([`super::support::unmeasured`]): they differ between two imports that
/// otherwise give the same report.
fn unmeasured(items: &[crate::ItemReport]) -> Value {
    super::support::unmeasured(serde_json::to_value(items).unwrap())
}

#[test]
fn definitions_evaluated_ahead_give_the_same_import() {
    wall_clock();
    // The history picks the profile and direction; with workers the
    // definitions after the one evaluated are evaluated ahead, and the one
    // taken (here a worker's, as it is not ranked first) comes in with the
    // same features, names and report as without them.
    let kernel = || MockKernel {
        directed: true,
        ..replay_kernel()
    };
    for known in [true, false] {
        for right in [(LARGE, 10.0, false), (LARGE, 10.0, true)] {
            let (one, one_features, _, _) = ahead_import(1, known, right, kernel, 60.0);
            let (eight, eight_features, _, _) = ahead_import(8, known, right, kernel, 60.0);
            assert_eq!(
                one.items[1].outcome,
                Outcome::Parametric,
                "{right:?} {known}: {}",
                one.text()
            );
            assert_eq!(one.text(), eight.text());
            assert_eq!(unmeasured(&one.items), unmeasured(&eight.items));
            assert_eq!(one_features, eight_features);
        }
    }
}

#[test]
fn the_first_definition_that_gives_the_state_is_taken() {
    wall_clock();
    // Every extrusion measures the same here, so each definition gives the
    // state. The first one ranked takes a while; the workers have the
    // others done before it, but it is the one taken, as without workers.
    let kernel = || MockKernel {
        alike: true,
        directed: true,
        slow: Some(SlowExtrusions {
            regions: &[SMALL],
            along: true,
            against: false,
            seconds: 0.5,
            deaf: false,
        }),
        ..replay_kernel()
    };
    for known in [true, false] {
        let (one, one_features, _, _) = ahead_import(1, known, (SMALL, 10.0, false), kernel, 60.0);
        let (eight, eight_features, _, _) =
            ahead_import(8, known, (SMALL, 10.0, false), kernel, 60.0);
        assert_eq!(one.items[1].verified, Some(true), "{}", one.text());
        assert_eq!(one.text(), eight.text());
        assert_eq!(one_features, eight_features);
        let def = &eight_features.last().unwrap()["def"];
        assert_eq!(def["profiles"][0]["region"], SMALL, "{}", eight.text());
        assert_ne!(def["flip"], true, "{}", eight.text());
    }
}

#[test]
fn definitions_after_the_one_taken_are_cut_short() {
    wall_clock();
    // The definitions of the small rectangle give no state, the third (the
    // large one along the sketch's normal) gives it, and the fourth
    // (against the normal) would take 30 s. Its worker is stopped as soon
    // as the third is taken, and the import does not wait for it.
    let began = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let stopped = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let kernel = || MockKernel {
        directed: true,
        slow: Some(SlowExtrusions {
            regions: &[LARGE],
            along: false,
            against: true,
            seconds: 30.0,
            deaf: false,
        }),
        began: Arc::clone(&began),
        stopped: Arc::clone(&stopped),
        ..replay_kernel()
    };
    let (report, features, elapsed, _) = ahead_import(8, false, (LARGE, 10.0, false), kernel, 60.0);
    assert_eq!(report.items[1].verified, Some(true), "{}", report.text());
    let def = &features.last().unwrap()["def"];
    assert_eq!(def["profiles"][0]["region"], LARGE, "{}", report.text());
    assert_ne!(def["flip"], true, "{}", report.text());
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the slow extrusion's 30 s.
    assert!(elapsed < 10.0, "{elapsed} s");
    // Its worker stops within a few milliseconds of the stop (unless the
    // stop came before its extrusion began).
    let load =
        |n: &Arc<std::sync::atomic::AtomicUsize>| n.load(std::sync::atomic::Ordering::SeqCst);
    let waited = std::time::Instant::now();
    while load(&stopped) < load(&began) && waited.elapsed().as_secs_f64() < 10.0 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(load(&stopped), load(&began));
}

#[test]
fn a_definition_evaluated_ahead_that_does_not_stop_is_given_up() {
    wall_clock();
    // The third definition (the large rectangle along the sketch's normal),
    // evaluated ahead, runs 15 s in a kernel call that does not check for a
    // request to stop, as a fillet's contour round a closed chain did for
    // hours (mitcad#434); the fourth (against the normal) gives the state.
    // The importer waits for the third until its share of the item's 6 s
    // (2 s) has passed and takes it as given way there (it goes on on its
    // worker, mitcad#874), and the fourth comes in. Before mitcad#434, the
    // import waited the 15 s (or for ever).
    let kernel = || MockKernel {
        directed: true,
        slow: Some(SlowExtrusions {
            regions: &[LARGE],
            along: true,
            against: false,
            seconds: 15.0,
            deaf: true,
        }),
        ..replay_kernel()
    };
    let (report, features, elapsed, _) = ahead_import(8, false, (LARGE, 10.0, true), kernel, 6.0);
    assert_eq!(report.items[1].verified, Some(true), "{}", report.text());
    let def = &features.last().unwrap()["def"];
    assert_eq!(def["profiles"][0]["region"], LARGE, "{}", report.text());
    assert_eq!(def["flip"], true, "{}", report.text());
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the deaf extrusion's 15 s.
    assert!(elapsed < 10.0, "{elapsed} s");
}

#[test]
fn a_definition_that_gave_way_goes_on_on_its_worker() {
    wall_clock();
    // The first definition (the small rectangle along the sketch's normal)
    // gives the state but takes 5 s of the item's 6 s: it gives way at its
    // share (2 s), and the others give no state. Without workers the
    // second round evaluates it again from the start, which takes longer
    // than the 4 s left, and the item runs out of its time (mitcad#78).
    // With workers it went to a worker of its own, went on there past its
    // share, and the second round takes its result at about 5 s
    // (mitcad#874): the time it ran is not spent twice.
    let kernel = || MockKernel {
        directed: true,
        slow: Some(SlowExtrusions {
            regions: &[SMALL],
            along: true,
            against: false,
            seconds: 5.0,
            deaf: false,
        }),
        ..replay_kernel()
    };
    let (report, features, elapsed, _) = ahead_import(8, false, (SMALL, 10.0, false), kernel, 6.0);
    assert_eq!(report.items[1].verified, Some(true), "{}", report.text());
    let def = &features.last().unwrap()["def"];
    assert_eq!(def["profiles"][0]["region"], SMALL, "{}", report.text());
    assert_ne!(def["flip"], true, "{}", report.text());
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): the item's 6 s.
    assert!(elapsed < 10.0, "{elapsed} s");
}

#[test]
fn a_definition_that_gave_way_is_taken_once_it_ends() {
    wall_clock();
    // Every definition takes 3.6 s of the item's 9 s, more than its share
    // (3 s), and the first gives the state: it gives way at 3 s, the next
    // ones begin on workers, and at 3.6 s it is taken from its own. Before
    // mitcad#6081 the import waited for the second one's share to end
    // first, at 6 s (a rounding that ended 39.6 s after it began was taken
    // at 46.6 s).
    let kernel = || MockKernel {
        directed: true,
        slow: Some(SlowExtrusions {
            regions: &[SMALL, LARGE],
            along: true,
            against: true,
            seconds: 3.6,
            deaf: false,
        }),
        ..replay_kernel()
    };
    let (report, features, elapsed, _) = ahead_import(8, false, (SMALL, 10.0, false), kernel, 9.0);
    assert_eq!(report.items[1].verified, Some(true), "{}", report.text());
    let def = &features.last().unwrap()["def"];
    assert_eq!(def["profiles"][0]["region"], SMALL, "{}", report.text());
    assert_ne!(def["flip"], true, "{}", report.text());
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below two shares.
    assert!(elapsed < 6.0, "{elapsed} s");
}

// Work beside the replay in parallel (mitcad#103).

#[test]
fn in_order_hands_the_results_over_in_order() {
    wall_clock();
    for threads in [1, 2, 8] {
        for count in [0, 1, 5, 40] {
            let mut seen = Vec::new();
            crate::in_order(
                count,
                threads,
                |k| {
                    // Later ones finish first.
                    std::thread::sleep(std::time::Duration::from_micros(((count - k) * 50) as u64));
                    k * k
                },
                |k, square| seen.push((k, square)),
            );
            let expected: Vec<(usize, usize)> = (0..count).map(|k| (k, k * k)).collect();
            assert_eq!(seen, expected, "{threads} threads, {count} items");
        }
    }
}

#[test]
fn in_order_passes_a_panic_on() {
    let caught = std::panic::catch_unwind(|| {
        crate::in_order(
            20,
            4,
            |k| {
                assert!(k != 7, "item 7");
                k
            },
            |_, _| {},
        );
    });
    assert!(caught.is_err());
}

#[test]
fn in_order_shares_its_threads_with_work_beside_it() {
    wall_clock();
    use std::sync::atomic::{AtomicUsize, Ordering};
    let share = crate::Share::new(4);
    let a = share.take(1).expect("four left");
    let b = share.take(1).expect("three left");
    let c = share.take(1).expect("two left");
    assert!(share.take(1).is_none(), "the workers keep one");
    drop(c);
    assert_eq!(share.left(), 2);
    // Two threads taken: at most two workers at once, until one is given
    // back half way.
    let (running, most, done) = (
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    );
    let given = std::sync::Mutex::new(Some(a));
    let mut seen = Vec::new();
    crate::in_order_sharing(
        40,
        4,
        Some(&share),
        |k| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            if done.load(Ordering::SeqCst) < 20 {
                most.fetch_max(now, Ordering::SeqCst);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            running.fetch_sub(1, Ordering::SeqCst);
            if done.fetch_add(1, Ordering::SeqCst) + 1 == 20 {
                given.lock().unwrap().take();
            }
            k * 2
        },
        |k, twice| seen.push((k, twice)),
    );
    assert!(most.load(Ordering::SeqCst) <= 2, "{most:?}");
    assert_eq!(seen, (0..40).map(|k| (k, k * 2)).collect::<Vec<_>>());
    drop(b);
    assert_eq!(share.left(), 4);
}

#[test]
fn threads_beside_the_import_share_one_budget() {
    let progress = Progress::new();
    progress.set_threads(3);
    let a = progress.helper().expect("one of three");
    let b = progress.helper().expect("two of three");
    assert!(progress.helper().is_none(), "the import's own is the third");
    drop(a);
    let c = progress.helper().expect("given back");
    drop((b, c));
    // Not while memory is short.
    progress.set_memory_share(0.55);
    assert!(progress.helper().is_none());
    progress.set_memory_share(0.1);
    assert!(progress.helper().is_some());
    progress.set_threads(1);
    assert!(progress.helper().is_none(), "one thread: the import's own");
}

// A read definition that gave way is not overtaken by an inferred one
// (mitcad#3853).

/// The decoded small rectangle extruded by 10 mm with every input in the
/// stream (its definition is read), against the file's state of that
/// extrusion, on a kernel whose extrusions all measure alike (so the
/// inferred definitions of the other regions give the state too) and
/// whose read extrusion (the small rectangle along the sketch's normal)
/// takes `slow` seconds: the report, the item's definition and the seconds
/// the import took.
fn read_slow_import(
    threads: usize,
    known: bool,
    slow: f64,
    item_seconds: f64,
) -> (DesignReport, Value, f64) {
    let mut items = decoded_small_rectangle();
    items[1]["_f3d"]["extrude"] = json!({"operation_code": 4, "extent_a": 1, "extent_b": 2,
        "direction": 1.0, "direction_vector": [0.0, 0.0, -1.0], "flag": 0, "solid": true,
        "start": 0, "sides": [1, 0], "thin": false, "thin_location": 0});
    let kernel = |slow: Option<SlowExtrusions>| MockKernel {
        alike: true,
        directed: true,
        slow,
        ..replay_kernel()
    };
    let mut reference = Document::new(kernel(None));
    import_design(
        &mut reference,
        &timeline_dump(items[..1].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": SMALL}],
               "extent": {"type": "distance", "distance": 10.0}, "operation": "new_body"}),
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), shapes(&reference)],
        items: if known {
            HashMap::from([(1, 1)])
        } else {
            HashMap::new()
        },
        ..TestGeometry::default()
    };
    let mut doc = Document::new(kernel(Some(SlowExtrusions {
        regions: &[SMALL],
        along: true,
        against: false,
        seconds: slow,
        deaf: false,
    })));
    let started = std::time::Instant::now();
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options {
            item_seconds,
            threads,
            ..Options::default()
        },
    );
    let elapsed = started.elapsed().as_secs_f64();
    let def = report.items[1]
        .features
        .last()
        .and_then(|uid| {
            doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
                .ok()
        })
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|def| def["def"].clone())
        .unwrap_or_default();
    (report, def, elapsed)
}

#[test]
fn a_read_definition_slower_than_its_share_is_taken_over_an_inferred_one() {
    wall_clock();
    // The read definition takes 4 s of the item's 9 s, more than its share
    // (3 s): it gives way, and an inferred one after it (another region)
    // gives the state at once. That one is held: the read one is evaluated
    // on (on its worker) or again (without workers, in the 6 s left) and
    // gives the state within the item's time, so it is taken, as on a
    // machine fast enough for it to end within its share. Before
    // mitcad#3853 the inferred one was taken whenever the read one ran
    // past its share (a design's rounding came in inferred under load).
    for threads in [1, 8] {
        for known in [true, false] {
            let (report, def, elapsed) = read_slow_import(threads, known, 4.0, 9.0);
            let item = &report.items[1];
            assert_eq!(
                item.outcome,
                Outcome::Parametric,
                "{threads} {known}: {}",
                report.text()
            );
            assert_eq!(
                item.input_provenance,
                Some(InputProvenance::Read),
                "{threads} {known}: {}",
                report.text()
            );
            assert_eq!(
                def["profiles"][0]["region"], SMALL,
                "{threads} {known}: {def}"
            );
            assert_ne!(def["flip"], true, "{threads} {known}: {def}");
            mitcad_test_time::assert_within(
                &format!("the import ({threads} threads, known {known})"),
                std::time::Duration::from_secs_f64(elapsed),
                std::time::Duration::from_secs(20),
            );
        }
    }
}

#[test]
fn an_inferred_definition_held_for_a_read_one_is_taken_when_that_one_runs_out_of_time() {
    wall_clock();
    // The read definition would take 30 s of the item's 4 s: it gives way
    // at its share, the inferred one after it that gives the state is
    // held, the read one runs out of the item's time in the second round,
    // and the one held is taken then (its results kept from the first
    // round), so the item stays parametric.
    for threads in [1, 8] {
        for known in [true, false] {
            let (report, def, elapsed) = read_slow_import(threads, known, 30.0, 4.0);
            let item = &report.items[1];
            assert_eq!(
                item.outcome,
                Outcome::Parametric,
                "{threads} {known}: {}",
                report.text()
            );
            assert_ne!(
                item.input_provenance,
                Some(InputProvenance::Read),
                "{threads} {known}: {}",
                report.text()
            );
            assert!(
                def["profiles"][0]["region"] != SMALL || def["flip"] == true,
                "{threads} {known}: {def}"
            );
            // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the read definition's 30 s.
            assert!(elapsed < 20.0, "{threads} {known}: {elapsed} s");
        }
    }
}
