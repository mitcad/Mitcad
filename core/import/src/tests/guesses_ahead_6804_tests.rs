// SPDX-License-Identifier: MIT
//! A fillet's next edge guesses, found and evaluated while the definition
//! before them still runs on its worker (mitcad#6804): the import takes the
//! same definition as with one thread, without a processor idle meanwhile.

use super::support::unmeasured_report;
use super::*;
use mitcad_model::testing::replay::FilletLog;
use mitcad_model_api::DocumentApi;

/// An edge of the block by its two faces.
type Edge = (mitcad_model::FaceName, mitcad_model::FaceName);

/// Fillet1 of 2 mm on `edges`; `named` as the decoder finds them by their
/// names in the file, else as an external dump gives them.
fn fillet(edges: &[&Edge], named: bool) -> Value {
    let inputs: Vec<Value> = edges
        .iter()
        .enumerate()
        .map(|(k, (a, b))| {
            let mut edge = json!({"kind": "edge", "length": 0.1,
                                  "mid_point": edge_point(a, b).map(|x| x / 10.0)});
            if named {
                let tag = |n: usize| json!([{"tag": n.to_string(), "kind": 0, "ops": [301]}]);
                edge["_f3d"] = json!({"found": "BREP.x.smbh before state 2", "recipe": "edge",
                                      "entities": [tag(3 + 2 * k), tag(4 + 2 * k)]});
            }
            edge
        })
        .collect();
    json!({"index": 2, "name": "Fillet1", "objectType": "FilletFeature",
           "detail": {"edgeSets": [{"radius": param("d5", "2 mm", 0.2, "mm"), "edges": inputs}]}})
}

/// Which of the block's edges the file's state has rounded.
#[derive(Clone, Copy, Debug)]
enum State {
    /// Another edge than the two the file names: only the guess from the
    /// history gives it.
    Another,
    /// The two the file names, one after the other: the second definition.
    OneByOne,
}

/// The block and Fillet1, which names two of its edges in the file, against
/// a history with `state`, with `threads`. The fillets are logged; with
/// `waits` the second definition's first fillet goes on until the guess's
/// has begun. The report, the last feature's definition, the log and the
/// key of the guess's fillet.
fn import(
    state: State,
    threads: usize,
    waits: bool,
) -> (DesignReport, Value, Arc<FilletLog>, String) {
    let kernel = |fillets: Option<Arc<FilletLog>>| MockKernel {
        edge_points: true,
        edges_bound: true,
        fillets,
        ..replay_kernel()
    };
    let block_items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    let replayed = |items: Vec<Value>| {
        let mut doc = Document::new(kernel(None));
        import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        doc
    };
    let block = shapes(&replayed(block_items.clone()));
    let [first, second, third] = [0, 1, 2].map(|k| block[0].edges[k].clone());
    let name = |e: &Edge| EdgeName::new(e.0.clone(), e.1.clone());
    let rounded = match state {
        State::Another => {
            let mut items = block_items.clone();
            items.push(fillet(&[&third], false));
            shapes(&replayed(items))
        }
        State::OneByOne => {
            let mut doc = replayed(block_items.clone());
            for edge in [&first, &second] {
                add(
                    &mut doc,
                    json!({"type": "fillet", "body": "F2.b0",
                           "sets": [{"edges": [name(edge).to_string()],
                                     "size": {"type": "constant", "radius": 2}}]}),
                );
            }
            shapes(&doc)
        }
    };
    assert_ne!(rounded, block);
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), block, rounded],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let guess = FilletLog::key(&[name(&third)]);
    let log = Arc::new(FilletLog {
        waits: waits.then(|| (FilletLog::key(&[name(&first)]), guess.clone())),
        ..FilletLog::default()
    });
    let mut items = block_items;
    items.push(fillet(&[&first, &second], true));
    let mut doc = Document::new(kernel(Some(Arc::clone(&log))));
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options {
            threads,
            ..Options::default()
        },
    );
    let text = report.text();
    let uid = report.items[2].features.last().expect(&text);
    let answer = doc
        .query(&json!({"query": "feature", "uid": uid}).to_string())
        .unwrap();
    let def = serde_json::from_str::<Value>(&answer).unwrap()["def"].clone();
    (report, def, log, guess)
}

#[test]
fn the_next_guesses_begin_while_the_definition_before_them_runs() {
    wall_clock();
    // The first definition (both named edges at once) is evaluated alone;
    // the second (one after the other) goes on until the guess has begun,
    // which it does only when the import finds it meanwhile.
    let (report, def, log, guess) = import(State::Another, 8, true);
    let text = report.text();
    assert!(log.met.load(Ordering::SeqCst), "{:?}\n{text}", log.began());
    assert_eq!(report.items[2].outcome, Outcome::Parametric, "{text}");
    assert_eq!(report.items[2].verified, Some(true), "{text}");
    // (One plain set is written as `edges` and `radius`, without `sets`.)
    assert_eq!(def["edges"], json!([guess]), "{text}: {def}");
}

#[test]
fn guesses_found_meanwhile_give_the_same_import() {
    wall_clock();
    for state in [State::Another, State::OneByOne] {
        let (one, one_def, one_log, guess) = import(state, 1, false);
        let (eight, eight_def, _, _) = import(state, 8, false);
        let text = one.text();
        assert_eq!(
            one.items[2].outcome,
            Outcome::Parametric,
            "{state:?}: {text}"
        );
        assert_eq!(one.items[2].verified, Some(true), "{state:?}: {text}");
        assert_eq!(text, eight.text(), "{state:?}");
        assert_eq!(
            unmeasured_report(&one),
            unmeasured_report(&eight),
            "{state:?}"
        );
        assert_eq!(one_def, eight_def, "{state:?}");
        // With one thread the guess is evaluated only when it is needed.
        let guessed = matches!(state, State::Another);
        assert_eq!(
            one_log.began().contains(&guess),
            guessed,
            "{state:?}: {text}"
        );
    }
}
