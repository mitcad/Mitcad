// SPDX-License-Identifier: MIT
//! The import's time and memory guards: tries that give way, stops, memory pressure and kernel calls that do not return.

use super::*;
// (Reports compared without the times measured, mitcad#5060.)
use super::support::unmeasured_report;

/// The block's import (sketch, new body, join) on a thread of its own, its
/// first extrusion's kernel call running `hook`: the report, how many
/// extrusions the kernel was asked for and the states whose bodies before
/// were released, in order.
fn import_block_on_thread(
    options: Options,
    hook: Box<dyn FnMut(&MockKernel) + Send>,
) -> std::thread::JoinHandle<(DesignReport, usize, Vec<usize>)> {
    std::thread::spawn(move || {
        let (items, mut geometry) = block_history(Vec::new());
        let kernel = replay_kernel();
        let mut hook = Some(hook);
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        *kernel.on_call.borrow_mut() = Some((
            "extrude_feature",
            Box::new(move |mock: &MockKernel| {
                counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if let Some(mut h) = hook.take() {
                    h(mock);
                }
            }),
        ));
        let mut doc = Document::new(kernel);
        let report = import_design(&mut doc, &timeline_dump(items), &mut geometry, &options);
        (
            report,
            calls.load(std::sync::atomic::Ordering::Relaxed),
            geometry.released_before,
        )
    })
}

#[test]
fn a_try_the_watchdog_gave_up_does_no_more_items() {
    wall_clock();
    // The first extrusion's kernel call blocks past the hang limit (until
    // released); the watchdog gives the try up meanwhile (mitcad#71).
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    let progress = Arc::new(crate::Progress::new());
    let (entered, blocked) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    let worker = import_block_on_thread(
        Options {
            progress: Some(progress.clone()),
            ..Options::default()
        },
        Box::new(move |_| {
            entered.send(()).unwrap();
            released.recv().unwrap();
        }),
    );
    blocked
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap();
    // No step while the call blocks: the watchdog's hang.
    let step = progress.step.load(Ordering::Relaxed);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(progress.step.load(Ordering::Relaxed), step);
    assert_eq!(progress.item.load(Ordering::Relaxed), 1);
    progress.abandon();
    assert!(progress.abandoned());
    release.send(()).unwrap();
    let (report, extrusions, _) = worker.join().unwrap();
    // Once released it did no more items nor definitions: the join after
    // it was never started, nor the final comparison, and no definition
    // was tried after the blocked one.
    assert_eq!(report.items.len(), 2, "{}", report.text());
    assert_eq!(extrusions, 1, "{}", report.text());
    assert_eq!(progress.item.load(Ordering::Relaxed), 1);
    assert!(report.bodies.is_empty(), "{}", report.text());
    assert!(progress.failed_items().is_empty());
}

#[test]
fn an_extrusion_out_of_memory_takes_its_state_as_do_the_items_while_memory_is_low() {
    // The kernel's first extrusion fails for lack of memory (a C++
    // allocation that failed, mitcad#80): the process is low on memory, and
    // with no memory guard to say it recovered, it stays so.
    let (items, mut geometry) = block_history(Vec::new());
    let kernel = replay_kernel();
    kernel.extrusions_out_of_memory.set(1);
    let mut doc = Document::new(kernel);
    let progress = Arc::new(crate::Progress::new());
    let options = Options {
        progress: Some(progress.clone()),
        ..Options::default()
    };
    let report = import_design(&mut doc, &timeline_dump(items), &mut geometry, &options);
    let outcomes: Vec<_> = report.items.iter().map(|i| i.outcome).collect();
    assert_eq!(
        outcomes,
        [Outcome::Partial, Outcome::Fallback, Outcome::Fallback],
        "{}",
        report.text()
    );
    let note = |i: usize| report.items[i].note.clone().unwrap_or_default();
    assert!(note(1).contains(LOW_MEMORY), "{}", report.text());
    assert!(note(2).contains(LOW_MEMORY), "{}", report.text());
    // No extrusion was evaluated after the one that ran out of memory.
    assert_eq!(doc.kernel().count("extrude_feature"), 0);
    assert_eq!(doc.bodies().len(), 1);
    let low = report.low_memory.clone().expect("the report says where");
    assert_eq!(low.item, Some(1));
    assert_eq!(low.name.as_deref(), Some("Extrude1"));
    assert_eq!(low.items, 2);
    assert!(
        low.memory.contains(KernelError::OUT_OF_MEMORY),
        "{}",
        low.memory
    );
    assert!(
        report.warnings.iter().any(|w| w.contains(
            "ran low on memory at Extrude1 (a geometry kernel operation ran out of memory"
        ) && w.ends_with("compared by volume only")),
        "{}",
        report.text()
    );
    // Not the items' own failures: a try run again tries them.
    assert!(progress.failed_items().is_empty());
}

#[test]
fn a_definition_cut_short_for_lack_of_memory_falls_back_and_the_import_goes_on() {
    wall_clock();
    // While the first extrusion is evaluated, the memory guard finds the
    // process low on memory (mitcad#80): the evaluation stops, as the
    // kernel's long operations do on request, and the item takes its
    // state. The memory has recovered for the join after it.
    let progress = Arc::new(crate::Progress::new());
    let guard = progress.clone();
    let worker = import_block_on_thread(
        Options {
            progress: Some(progress.clone()),
            ..Options::default()
        },
        Box::new(move |mock| {
            guard.low_memory("9.9 GiB of 10.0 GiB (test)");
            slow_call(mock);
            guard.memory_recovered();
        }),
    );
    let (report, extrusions, _) = worker.join().unwrap();
    let outcomes: Vec<_> = report.items.iter().map(|i| i.outcome).collect();
    assert_eq!(
        outcomes,
        [Outcome::Partial, Outcome::Fallback, Outcome::Fallback],
        "{}",
        report.text()
    );
    let note = |i: usize| report.items[i].note.clone().unwrap_or_default();
    assert!(note(1).contains(LOW_MEMORY), "{}", report.text());
    // The join was tried (the mock kernel's join on the fallback's body is
    // not its state).
    assert!(!note(2).contains(LOW_MEMORY), "{}", report.text());
    assert!(extrusions > 1, "{}", report.text());
    let low = report.low_memory.clone().expect("the report says where");
    assert_eq!((low.item, low.items), (Some(1), 1));
    assert_eq!(low.memory, "9.9 GiB of 10.0 GiB (test)");
    let warning = report
        .warnings
        .iter()
        .find(|w| w.contains("ran low on memory"))
        .expect("a warning");
    assert!(
        warning.ends_with("cut short or not tried and 1 modeling items took the file's bodies"),
        "{warning}"
    );
}

#[test]
fn the_next_item_waits_for_the_memory_guard_to_see_the_memory_recover() {
    wall_clock();
    // The memory guard measures the process every so often: it sees the
    // memory recover after the definition cut short only a little later,
    // and the join after it is tried all the same.
    let progress = Arc::new(crate::Progress::new());
    let guard = progress.clone();
    let worker = import_block_on_thread(
        Options {
            progress: Some(progress.clone()),
            ..Options::default()
        },
        Box::new(move |mock| {
            guard.low_memory("9.9 GiB of 10.0 GiB (test)");
            slow_call(mock);
            let later = guard.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                later.memory_recovered();
            });
        }),
    );
    let (report, _, _) = worker.join().unwrap();
    let note = |i: usize| report.items[i].note.clone().unwrap_or_default();
    assert!(note(1).contains(LOW_MEMORY), "{}", report.text());
    assert!(!note(2).contains(LOW_MEMORY), "{}", report.text());
}

#[test]
fn memory_tight_drops_what_the_import_can_build_again() {
    wall_clock();
    // Asked to while the first extrusion is evaluated (mitcad#80), the
    // import drops before its next item the cached results of the
    // definitions it tried and the bodies of the history states behind it;
    // what it imports stays the same.
    let run = |tight: bool| {
        let progress = Arc::new(crate::Progress::new());
        let guard = progress.clone();
        let worker = import_block_on_thread(
            Options {
                progress: Some(progress.clone()),
                ..Options::default()
            },
            Box::new(move |_| {
                if tight {
                    guard.tight_on_memory();
                }
            }),
        );
        let (report, _, released) = worker.join().unwrap();
        (report, progress, released)
    };
    let (plain, _, passed) = run(false);
    let (report, progress, released) = run(true);
    let outcomes = |r: &DesignReport| r.items.iter().map(|i| i.outcome).collect::<Vec<_>>();
    assert_eq!(outcomes(&report), outcomes(&plain), "{}", report.text());
    // The whole report but the times measured, which may differ by a
    // hundredth of a second between the two imports (mitcad#5060).
    assert_eq!(unmeasured_report(&report), unmeasured_report(&plain));
    assert!(report.low_memory.is_none());
    assert!(!progress.take_tight());
    // The states behind the replay are released as it passes them, and once
    // more, at the first extrusion's, for the request.
    assert_eq!(passed, [0, 1, 2], "{}", plain.text());
    assert_eq!(released, [0, 1, 1, 2], "{}", report.text());
}

#[test]
fn the_oracle_builds_released_states_again() {
    let (_, mut geometry) = block_history(Vec::new());
    let kernel = replay_kernel();
    let mut oracle = Oracle::new(&mut geometry);
    let before: Vec<Sig> = oracle.sigs(&kernel, 1);
    oracle.sigs(&kernel, 2);
    oracle.cursor = Some(2);
    assert_eq!(oracle.kept(), 2);
    assert_eq!(oracle.release_behind(), 1);
    assert_eq!(oracle.kept(), 1);
    assert_eq!(oracle.sigs(&kernel, 1), before);
    // (Built again, not counted again.)
    assert_eq!(oracle.built, 2);
}

#[test]
fn a_definition_that_takes_longer_than_its_item_is_cut_short() {
    wall_clock();
    // The first extrusion's kernel call would take 30 s, checking for a
    // request to stop as the geometry kernel's long operations do; the item
    // has a quarter of a second (mitcad#69). Its only definition has the
    // whole time (of several, the first would give way at its share).
    let started = std::time::Instant::now();
    let worker = import_block_on_thread(
        Options {
            item_seconds: 0.25,
            max_candidates: 1,
            ..Options::default()
        },
        Box::new(slow_call),
    );
    let (report, _, _) = worker.join().unwrap();
    let elapsed = started.elapsed().as_secs_f64();
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the kernel call's 30 s.
    assert!(
        elapsed < 10.0,
        "the item's time did not cut it short: {elapsed} s"
    );
    // The item gave up like one out of time and took its state; the join
    // after it was tried in its own time (the mock kernel's join on the
    // fallback's body is not the state).
    let outcomes: Vec<_> = report.items.iter().map(|i| i.outcome).collect();
    assert_eq!(
        outcomes,
        [Outcome::Partial, Outcome::Fallback, Outcome::Fallback],
        "{}",
        report.text()
    );
    let note = |i: usize| report.items[i].note.clone().unwrap_or_default();
    assert!(note(1).contains(OUT_OF_TIME), "{}", report.text());
    // It says which definition the time went to (mitcad#78).
    assert!(
        note(1).contains("; cut short after 0.")
            && note(1).ends_with(" s: definition 1 of 1 (extrude, new_body, profiles: 1)"),
        "{}",
        report.text()
    );
    assert!(!note(2).contains(OUT_OF_TIME), "{}", report.text());
}

/// The hang watchdog of `mitcad-ffi` in short: watches the progress of the
/// import `worker` runs and gives the try up ([`Progress::abandon`]) once it
/// made no step for longer than `limit`. The worker's result, and the
/// longest time the import made no step.
fn watched<T>(
    progress: &Progress,
    limit: std::time::Duration,
    worker: std::thread::JoinHandle<T>,
) -> (T, std::time::Duration) {
    use std::sync::atomic::Ordering;
    let mut step = progress.step.load(Ordering::Relaxed);
    let mut moved = std::time::Instant::now();
    let mut longest = std::time::Duration::ZERO;
    while !worker.is_finished() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        let now = progress.step.load(Ordering::Relaxed);
        if now != step {
            step = now;
            moved = std::time::Instant::now();
        }
        longest = longest.max(moved.elapsed());
        if moved.elapsed() > limit {
            progress.abandon();
        }
    }
    (worker.join().unwrap(), longest)
}

/// A design whose first item is a base feature of `bodies` stored bodies
/// (the file's first history state), imported on a thread of its own by a
/// test kernel whose `mass_properties` calls run `hook`.
fn import_base_feature_on_thread(
    bodies: usize,
    progress: Arc<Progress>,
    hook: Box<dyn FnMut(&MockKernel) + Send>,
) -> std::thread::JoinHandle<DesignReport> {
    std::thread::spawn(move || {
        let stored: Vec<MockShape> = (0..bodies)
            .map(|i| MockShape::imported(&format!("stored body {i}"), 6))
            .collect();
        let mut geometry = TestGeometry {
            states: vec![Vec::new(), stored],
            items: HashMap::from([(0, 1)]),
            ..TestGeometry::default()
        };
        let items = vec![json!({"index": 0, "name": "Base Feature1", "objectType": "BaseFeature"})];
        let kernel = replay_kernel();
        *kernel.on_call.borrow_mut() = Some(("mass_properties", hook));
        let mut doc = Document::new(kernel);
        let options = Options {
            progress: Some(progress),
            ..Options::default()
        };
        import_design(&mut doc, &timeline_dump(items), &mut geometry, &options)
    })
}

#[test]
fn long_loops_of_the_import_tick_the_watchdog() {
    wall_clock();
    // Measuring the bodies of a large history state takes long, a kernel
    // call each (mitcad#82: 110 s on the first item of a large design,
    // whose hang limit was 60 s): here 30 bodies of 20 ms each, measured
    // as the state, as the replay's and as the stored design's, under a
    // hang limit of 0.3 s. The import ticks between the calls, so the
    // watchdog does not take it for a hang.
    let limit = std::time::Duration::from_millis(300);
    let progress = Arc::new(Progress::new());
    let started = std::time::Instant::now();
    let worker = import_base_feature_on_thread(
        30,
        progress.clone(),
        Box::new(|_| std::thread::sleep(std::time::Duration::from_millis(20))),
    );
    let (report, longest) = watched(&progress, limit, worker);
    let took = started.elapsed();
    assert!(took > 2 * limit, "the import took only {took:?}");
    assert!(
        !progress.abandoned(),
        "no step for {longest:?}: {}",
        report.text()
    );
    // (The file's own base feature: its stored bodies are its translation.)
    let outcomes: Vec<_> = report.items.iter().map(|i| i.outcome).collect();
    assert_eq!(outcomes, [Outcome::Parametric], "{}", report.text());
    assert_eq!(report.bodies.len(), 30, "{}", report.text());
}

#[test]
fn a_join_of_the_same_bodies_waits_behind_one_that_gave_way() {
    let mut turns = Turns::default();
    let combine = |target: &str, tools: &[&str], operation: &str, keep: bool| {
        Candidate::new(json!({"type": "combine", "target": target, "tools": tools,
                              "operation": operation, "keep_tools": keep}))
    };
    let candidates = vec![
        combine("F2.b0", &["F12.b0"], "join", false),
        combine("F12.b0", &["F2.b0"], "join", false),
        combine("F12.b0", &["F2.b0"], "join", true),
        combine("F12.b0", &["F2.b0"], "cut", false),
        combine("F2.b0", &["F12.b0", "F3.b0"], "join", false),
        combine("F12.b0", &["F2.b0"], "intersect", false),
    ];
    assert!(!turns.waits_behind(&candidates, 1));
    turns.cut_short(0, 20.0, true);
    // The same union with the other body as the target, keeping its tools
    // or not, waits behind the first; a cut, a union of more bodies and an
    // intersection are other booleans.
    assert!(turns.waits_behind(&candidates, 1));
    assert!(turns.waits_behind(&candidates, 2));
    assert!(!turns.waits_behind(&candidates, 3));
    assert!(!turns.waits_behind(&candidates, 4));
    assert!(!turns.waits_behind(&candidates, 5));
    // With the time they ran: tried again only when more is left.
    assert_eq!(turns.again(25.0), Some(0));
    assert_eq!(turns.again(25.0), Some(1));
    assert_eq!(turns.again(15.0), None);
}

/// A pattern along the file's vectors waits behind the same one along
/// entities that run the same way while that one is merely slow (W-782: two
/// cuts of 1,224 holes side by side used up the item's time), and is tried
/// once it has failed, whatever the error.
#[test]
fn a_pattern_along_the_vectors_waits_only_for_a_slow_one_along_its_entities() {
    let pattern = |feature: &str, axis: Value, distance: f64| {
        Candidate::new(json!({"type": "rectangular_pattern",
            "objects": {"type": "features", "features": [feature]},
            "direction1": {"axis": axis, "quantity": 3, "distance": distance}}))
    };
    let edge = json!({"body": "F2.b0", "edge": "E1"});
    let vector = json!({"origin": [0.0, 0.0, 0.0], "direction": [1.0, 0.0, 0.0]});
    let along = |feature: &str| Candidate {
        along_vectors: true,
        ..pattern(feature, vector.clone(), 5.0)
    };
    let candidates = vec![
        pattern("F3", edge, -5.0),
        along("F3"),
        // Of another feature, and along a vector the entity is off.
        along("F4"),
        pattern("F3", vector.clone(), 5.0),
    ];
    // The first one has failed: it does not wait for a second round.
    assert!(!Turns::default().waits_behind(&candidates, 1));
    let mut turns = Turns::default();
    turns.cut_short(0, 20.0, true);
    assert!(turns.waits_behind(&candidates, 1));
    assert!(!turns.waits_behind(&candidates, 2));
    assert!(!turns.waits_behind(&candidates, 3));
    assert_eq!(turns.again(40.0), Some(0));
    assert_eq!(turns.again(40.0), Some(1));
}

#[test]
fn definitions_that_gave_way_wait_for_the_rest_of_the_time() {
    let mut turns = Turns::default();
    // A share of the item's time each, the last one the rest.
    assert_eq!(turns.share(60.0, false, false), Some(SHARE * 60.0));
    assert_eq!(turns.share(60.0, true, false), None);
    turns.cut_short(1, 15.0, true);
    turns.cut_short(0, 16.0, true);
    // While some wait, the last one has a share too; they have the rest.
    assert_eq!(turns.share(60.0, true, false), Some(SHARE * 60.0));
    assert_eq!(turns.share(60.0, false, true), None);
    let join = json!({"type": "extrude", "operation": "join",
                      "profiles": [{"sketch": "F1", "region": "r{c1}"}]});
    let mut limited = join.clone();
    limited["participants"] = json!(["F2.b0"]);
    let candidates = vec![
        Candidate::new(json!({"type": "fillet"})),
        Candidate::new(join),
        Candidate::new(limited),
    ];
    // The join limited to participants waits behind the join untried.
    assert!(turns.waits_behind(&candidates, 2));
    assert!(!turns.waits_behind(&candidates, 0));
    // By rank, while more time is left than they ran.
    assert_eq!(turns.again(20.0), Some(1));
    assert_eq!(turns.again(16.0), Some(2));
    assert_eq!(turns.again(14.0), None);
    turns.cut_short(1, 19.0, false);
    let (seconds, note) = turns.note(&candidates).unwrap();
    assert_eq!(seconds, 19.0);
    assert_eq!(
        note,
        "cut short after 19.0 s: definition 2 of 3 (extrude, join, profiles: 1) (and 1 other)"
    );
}

#[test]
fn a_slow_definition_gives_way_to_the_next_ones() {
    wall_clock();
    // The file's extrusion goes against the sketch's normal; the one
    // along it is tried first and would take 30 s: at its share of the
    // item's 2 s it gives way, and the next one gives the state (mitcad#78).
    // Before, it used up the item's time.
    let slow = SlowExtrusions {
        regions: &[LARGE],
        along: true,
        against: false,
        seconds: 30.0,
        deaf: false,
    };
    for known in [true, false] {
        let options = Options {
            item_seconds: 2.0,
            ..Options::default()
        };
        let (report, def, slow, elapsed) =
            slow_profile_import(known, (LARGE, 10.0, true), slow, options);
        assert_eq!(
            report.items[1].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
        assert_eq!(report.items[1].verified, Some(true));
        assert_eq!(def["profiles"][0]["region"], LARGE, "{}", report.text());
        assert_eq!(def["flip"], true, "{}", report.text());
        assert_eq!(slow, 1, "{}", report.text());
        // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the slow extrusion's 30 s.
        assert!(elapsed < 10.0, "{elapsed} s");
    }
}

/// A thread on the side of a cylinder, its offset of the threaded face
/// (the sizing offset) running `offset`: the document, the report and the
/// seconds the import took.
fn import_thread_with_offset(
    offset: Box<dyn FnMut(&MockKernel) + Send>,
) -> (Document<MockKernel>, DesignReport, f64) {
    let kernel = || MockKernel {
        face_listing: true,
        ..replay_kernel()
    };
    let mut items = vec![
        circle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(kernel());
    import_design(
        &mut reference,
        &timeline_dump(items.clone()),
        &mut NoGeometry,
        &Options::default(),
    );
    let side = reference.bodies()[0]
        .shape
        .faces
        .iter()
        .find(|f| f.role == "side")
        .cloned()
        .expect("a side face");
    let info = json!({"_type": "ThreadInfo", "threadType": "ISO Metric profile",
        "threadDesignation": "M10x1.5", "threadClass": "6g", "isInternal": false,
        "majorDiameter": 0.985, "minorDiameter": 0.8141});
    items.push(thread_item(
        2,
        info,
        true,
        1.0,
        face_point(&side).map(|x| x / 10.0),
    ));
    let k = kernel();
    *k.on_call.borrow_mut() = Some(("offset_faces", offset));
    let mut doc = Document::new(k);
    let started = std::time::Instant::now();
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    (doc, report, started.elapsed().as_secs_f64())
}

#[test]
fn a_sizing_offset_that_takes_long_gives_way_to_the_next_definition() {
    wall_clock();
    // The offset of the threaded face would work for 30 s: it is cut short
    // at its few seconds and the thread comes in without it (mitcad#68).
    let (doc, report, elapsed) = import_thread_with_offset(Box::new(|mock: &MockKernel| {
        busy_call_for(mock, 30.0);
    }));
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the offset's 30 s.
    assert!(
        (SIZING_OFFSET_SECONDS..10.0).contains(&elapsed),
        "{elapsed} s"
    );
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert!(
        !doc.features()
            .any(|f| matches!(f.def, FeatureDef::OffsetFace(_))),
        "{}",
        report.text()
    );
}
