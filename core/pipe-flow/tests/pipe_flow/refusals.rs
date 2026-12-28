// SPDX-License-Identifier: MIT
//! No number where data are missing or not known; the refusal names the
//! path.

use mitcad_pipe_flow::{Network, Refusal, State};
use serde_json::{Value, json};

use crate::parts::{controlled, straight, tee, valve, water};

/// The refusal of one part between 10 kPa and none.
fn refused(block: &Value, state: State) -> (String, String) {
    let mut net = Network::new(water());
    let part = net.add("part", block, state);
    net.hold((part, "a"), 10.0);
    net.hold((part, "b"), 0.0);
    match net.solve() {
        Err(Refusal::Unknown { part, path, why }) => {
            assert_eq!(part, "part");
            (path, why)
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_unknown_law_and_an_unknown_loss() {
    let (path, why) = refused(
        &straight(20.0, json!([{"kind": "regulator", "opens": 50}])),
        State::default(),
    );
    assert_eq!(path, "main");
    assert!(why.contains("regulator"), "{why}");
    let (path, _) = refused(&straight(20.0, Value::Null), State::default());
    assert_eq!(path, "main");
    // A shape without a coefficient or a formula.
    let grille = json!([{"kind": "local", "of": "grille", "diameter": 20}]);
    let (_, why) = refused(&straight(20.0, grille), State::default());
    assert!(why.contains("grille"), "{why}");
}

/// A pump that stands is calculated only when its data say what it lets
/// through then.
#[test]
fn a_stopped_pump_without_its_data() {
    let mut pump = controlled();
    pump["paths"][0]["laws"][0]
        .as_object_mut()
        .unwrap()
        .remove("off");
    let (path, why) = refused(&pump, State::at_setting("off"));
    assert_eq!(path, "main");
    assert!(why.contains("stands"), "{why}");
}

#[test]
fn a_setting_without_its_value_or_out_of_its_range() {
    let (_, why) = refused(&controlled(), State::at_setting("cp"));
    assert!(why.contains("set value"), "{why}");
    let (_, why) = refused(&controlled(), State::with_set("cp", 9.0));
    assert!(why.contains("0.5 to 6"), "{why}");
    let (_, why) = refused(&controlled(), State::at_setting("7"));
    assert!(why.contains('7'), "{why}");
}

/// Only the common ends of the run have a formula: a flow that comes in by
/// the branch and divides needs its coefficients.
#[test]
fn a_tee_with_a_pattern_that_has_neither_data_nor_a_formula() {
    let mut net = Network::new(water());
    let part = net.add("tee", &tee(None), State::default());
    net.feed((part, "c"), 2.0);
    net.hold((part, "a"), 0.0);
    net.hold((part, "b"), 0.0);
    match net.solve() {
        Err(Refusal::Unknown { path, .. }) => assert!(path == "a" || path == "b", "{path}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_end_left_loose_and_a_flow_without_a_way_out() {
    let mut net = Network::new(water());
    let part = net.add("valve", &valve(4.0), State::default());
    net.hold((part, "a"), 1.0);
    assert_eq!(
        net.solve(),
        Err(Refusal::Loose {
            part: "valve".to_owned(),
            end: "b".to_owned()
        })
    );
    let mut net = Network::new(water());
    let part = net.add("valve", &valve(4.0), State::default());
    net.feed((part, "a"), 1.0);
    net.plug((part, "b"));
    assert!(matches!(net.solve(), Err(Refusal::NoWay { .. })));
}

#[test]
fn a_component_that_is_not_calculated_as_a_whole() {
    let mut net = Network::new(water());
    let block = json!({"not_calculated": "it is mirrored", "ends": {}});
    net.add("elbow", &block, State::default());
    assert_eq!(
        net.solve(),
        Err(Refusal::Part {
            part: "elbow".to_owned(),
            why: "it is mirrored".to_owned()
        })
    );
}
