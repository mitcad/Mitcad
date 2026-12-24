// SPDX-License-Identifier: MIT
//! What a study's mesh or its time steps make less sure in its results
//! (mitcad#sim-mend-mesh), in words: the `warnings` of the results' `mesh`
//! and of a thermal study's `over_time`, which the Results panel and the
//! report show.

use mitcad_fea::transient::TransientResults;
use serde_json::Value;

/// The share of a body's volume its mesh may miss without a word.
const VOLUME_OFF: f64 = 0.01;

/// The warnings of a mesh by its information as the results keep it.
pub(super) fn mesh_warnings(info: &Value) -> Vec<String> {
    let mut warnings = Vec::new();
    if info["coarse_for_heat"].is_number() {
        warnings.push(
            "The elements are too large for how the temperature changes inside the bodies. \
             The stress may read too low and the safety factor too high. \
             Use a smaller element size or Refine Until Settled."
                .to_owned(),
        );
    }
    for body in info["bodies"].as_array().into_iter().flatten() {
        let name = body["body"].as_str().unwrap_or_default();
        let off = body["volume_difference"].as_f64().unwrap_or(0.0);
        if off.abs() > VOLUME_OFF {
            let percent = format!("{:.1}", 100.0 * off.abs());
            warnings.push(if off < 0.0 {
                format!("The mesh of {name} is {percent} % smaller than the body. Use a smaller element size.")
            } else {
                format!("The mesh of {name} is {percent} % larger than the body. Use a smaller element size.")
            });
        }
        if body["missing_faces"].as_u64().unwrap_or(0) > 0 {
            warnings.push(format!(
                "The mesh of {name} leaves out faces smaller than its elements. Use a smaller element size."
            ));
        }
        // The improvement of the elements' shapes ends early as a rule; the
        // refinement only when it runs out of elements.
        let short = |note: &Value| {
            note.as_str()
                .is_some_and(|note| note.starts_with("refinement stopped"))
        };
        if body["notes"]
            .as_array()
            .is_some_and(|notes| notes.iter().any(short))
        {
            warnings.push(format!(
                "The mesh of {name} reached the largest number of elements before it was as fine as its sizes ask. Use a larger element size with local sizes where the stress matters."
            ));
        }
        if body["coarse_curves"].as_u64().unwrap_or(0) > 0 {
            warnings.push(format!(
                "The smallest rounded faces of {name} have fewer elements than Elements per 90° asks for. A peak stress there may read too low. Give those faces a local size."
            ));
        }
    }
    warnings
}

/// The warnings of a study over time: typed steps so long that the
/// second-order method left the range of the temperatures.
pub(super) fn time_warnings(transient: &TransientResults) -> Vec<String> {
    if transient.automatic || transient.first_order_steps == 0 {
        return Vec::new();
    }
    vec![
        "The time step is too long for how fast the temperatures change, so they may be far off. \
         Leave Time Step empty or type a shorter one."
            .to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_good_mesh_has_no_warnings() {
        assert!(mesh_warnings(&Value::Null).is_empty());
        let good = json!({"bodies": [{"body": "Plate", "volume_difference": -0.004,
            "missing_faces": 0, "coarse_curves": 0,
            "notes": ["improvement stopped after 30 passes"]}]});
        assert!(mesh_warnings(&good).is_empty());
    }

    #[test]
    fn each_fault_of_a_mesh_is_said_with_its_body() {
        let said = mesh_warnings(&json!({"coarse_for_heat": 0.4, "bodies": [
            {"body": "Plate", "volume_difference": -0.07, "missing_faces": 2, "coarse_curves": 1,
             "notes": ["refinement stopped at 100 inserted vertices"]},
            {"body": "Pin", "volume_difference": 0.02}]}));
        let starts = [
            "The elements are too large for how the temperature changes",
            "The mesh of Plate is 7.0 % smaller than the body.",
            "The mesh of Plate leaves out faces",
            "The mesh of Plate reached the largest number of elements",
            "The smallest rounded faces of Plate have fewer elements",
            "The mesh of Pin is 2.0 % larger than the body.",
        ];
        assert_eq!(said.len(), starts.len(), "{said:?}");
        for (warning, start) in said.iter().zip(starts) {
            assert!(warning.starts_with(start), "{warning}");
        }
    }

    #[test]
    fn typed_steps_that_are_too_long_are_said() {
        let mut steps = TransientResults {
            steps: 3,
            first_order_steps: 1,
            ..TransientResults::default()
        };
        assert_eq!(time_warnings(&steps).len(), 1);
        steps.automatic = true;
        assert!(time_warnings(&steps).is_empty());
        steps.automatic = false;
        steps.first_order_steps = 0;
        assert!(time_warnings(&steps).is_empty());
    }
}
