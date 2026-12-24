// SPDX-License-Identifier: MIT
//! Simulation is experimental (the owner's order of 23.12.2026): whoever
//! reads a study's numbers is told so where the numbers are. The answers of
//! a solve and of the queries that give results have `experimental` (true)
//! and `experimental_notice` (the text), so that an assistant tells its user
//! too; a study's report has the text at its head, and the VTK files have it
//! as a comment (`mitcad_fea::vtk`, `mitcad_flow::vtk`).

use serde_json::{Value, json};

/// What a reader of simulation's numbers is told.
pub(super) const EXPERIMENTAL_NOTICE: &str = "MitCad Simulate is experimental: its results can be wrong. Do not size a real part, wing or machine by them alone. Check them by hand or with another program.";

/// `answer` with the notice; as it is when it says that the study is not
/// solved, since it has no numbers then.
pub(super) fn marked(mut answer: Value) -> Value {
    if let Some(fields) = answer.as_object_mut()
        && fields.get("solved") != Some(&Value::Bool(false))
    {
        fields.insert("experimental".to_owned(), json!(true));
        fields.insert("experimental_notice".to_owned(), json!(EXPERIMENTAL_NOTICE));
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_say_that_they_are_experimental() {
        let answer = marked(json!({"study": "Bracket", "solved": true}));
        assert_eq!(answer["experimental"], json!(true));
        assert_eq!(answer["experimental_notice"], json!(EXPERIMENTAL_NOTICE));
        // A solve's answer has no `solved`, an aircraft's air forces have the
        // solved flight there.
        for answer in [json!({"study": "A"}), json!({"solved": {"speed": 9.0}})] {
            assert_eq!(marked(answer)["experimental"], json!(true));
        }
        let unsolved = json!({"study": "Bracket", "solved": false});
        assert_eq!(marked(unsolved.clone()), unsolved);
    }

    #[test]
    fn the_files_for_other_programs_have_the_same_text() {
        assert_eq!(mitcad_fea::vtk::EXPERIMENTAL_NOTICE, EXPERIMENTAL_NOTICE);
        assert_eq!(mitcad_flow::vtk::EXPERIMENTAL_NOTICE, EXPERIMENTAL_NOTICE);
    }
}
