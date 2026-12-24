// SPDX-License-Identifier: MIT
//! A load case's reactions beside its loads (mitcad#6149): the supports'
//! sum and the loads' sum that `simulation_results` gives with each case,
//! and how the report writes them and a force that points by geometry.

use serde_json::{Value, json};

use mitcad_fea::StaticResult;

/// Adds `reactions_sum` and `applied` to a load case's answer: each a
/// `force` and its `moment` about the origin.
pub(crate) fn add_sums(answer: &mut Value, case: &StaticResult) {
    let mut force = [0.0; 3];
    let mut moment = [0.0; 3];
    let add = |sum: &mut [f64; 3], part: &[f64; 3]| {
        for (total, value) in sum.iter_mut().zip(part) {
            *total += value;
        }
    };
    for reaction in &case.reactions {
        add(&mut force, &reaction.force);
        add(&mut moment, &reaction.moment);
    }
    // + 0.0 turns -0.0 into 0.0.
    let plain = |v: [f64; 3]| v.map(|x| x + 0.0);
    answer["reactions_sum"] = json!({"force": plain(force), "moment": plain(moment)});
    answer["applied"] = json!({
        "force": plain(case.applied.force),
        "moment": plain(case.applied.moment),
    });
}

/// The rows a reactions table ends with, from [`add_sums`]' answer: what
/// each is called and its force and moment. None for results without them.
pub(crate) fn sum_rows(case: &Value) -> Vec<(&'static str, &Value)> {
    [
        ("Sum of the reactions", &case["reactions_sum"]),
        ("Sum of the loads", &case["applied"]),
    ]
    .into_iter()
    .filter(|(_, sum)| sum.is_object())
    .collect()
}

/// A load in its file form as the report lists it: a force that points by
/// geometry with its size and its direction in words, the others as they
/// are.
pub(crate) fn load_in_words(mut load: Value) -> Value {
    let flipped = load["direction"]["flip"] == json!(true);
    let words = match (load["direction"]["type"].as_str(), flipped) {
        (Some("normal"), false) => "into its faces",
        (Some("normal"), true) => "out of its faces",
        (Some("along"), false) => "along a picked edge, axis or face",
        (Some("along"), true) => "along a picked edge, axis or face, flipped",
        _ => "",
    };
    if words.is_empty() {
        return load;
    }
    let size = load["force"]
        .as_array()
        .map(|v| {
            v.iter()
                .filter_map(Value::as_f64)
                .map(|x| x * x)
                .sum::<f64>()
                .sqrt()
        })
        .unwrap_or_default();
    load["force"] = json!(size);
    load["direction"] = json!(words);
    load
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_fea::{Applied, Reaction};

    #[test]
    fn a_case_has_the_sum_of_its_reactions_and_of_its_loads() {
        let reaction = |force, moment| Reaction {
            support: "Wall".to_owned(),
            force,
            moment,
        };
        let case = StaticResult {
            load_case: "Working".to_owned(),
            displacement: Vec::new(),
            strain: Vec::new(),
            stress: Vec::new(),
            reactions: vec![
                reaction([1.0, 0.0, 60.0], [0.0, 5.0, 0.0]),
                reaction([-1.0, 0.0, 40.0], [0.0, 7.0, 0.0]),
            ],
            iterations: 0,
            applied: Applied {
                force: [0.0, -0.0, -100.0],
                moment: [0.0, -12.0, 0.0],
            },
        };
        let mut answer = json!({});
        add_sums(&mut answer, &case);
        assert_eq!(
            answer,
            json!({"reactions_sum": {"force": [0.0, 0.0, 100.0], "moment": [0.0, 12.0, 0.0]},
                   "applied": {"force": [0.0, 0.0, -100.0], "moment": [0.0, -12.0, 0.0]}})
        );
        assert_eq!(sum_rows(&answer).len(), 2);
        assert!(sum_rows(&json!({"reactions": []})).is_empty());
    }

    #[test]
    fn a_force_by_geometry_is_told_by_its_size_and_direction() {
        let told = |direction: Value| {
            load_in_words(json!({"name": "Tip", "force": [0.0, 3.0, 4.0], "direction": direction}))
        };
        let into = told(json!({"type": "normal"}));
        assert_eq!(into["force"], json!(5.0));
        assert_eq!(into["direction"], json!("into its faces"));
        let out = told(json!({"type": "normal", "flip": true}));
        assert_eq!(out["direction"], json!("out of its faces"));
        let along = told(json!({"type": "along", "reference": "z", "flip": true}));
        assert_eq!(
            along["direction"],
            json!("along a picked edge, axis or face, flipped")
        );
        let plain = json!({"name": "Tip", "force": [0.0, 3.0, 4.0]});
        assert_eq!(load_in_words(plain.clone()), plain);
    }
}
