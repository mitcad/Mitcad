// SPDX-License-Identifier: MIT
//! What a study's mesh or its time steps make less sure in its results
//! (mitcad#sim-mend-mesh), in words: the `warnings` of the results' `mesh`
//! and of a thermal study's `over_time`, which the Results panel and the
//! report show.

use mitcad_fea::EigenKind;
use mitcad_fea::quality::{FLAT_AT_PEAK, flat_at_peak, thin_for_elements};
use mitcad_fea::store::StoredResults;
use mitcad_fea::transient::TransientResults;
use serde_json::{Value, json};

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

/// The nearly flat elements at or near a body's largest stress, per load
/// case (mitcad#6764): `at`, `body`, `load_case` and the element's
/// `jacobian_ratio`. None for mode shapes, whose stresses have no size.
/// `info` is the mesh's information; when it says that every element is
/// sound, they are not looked at.
pub(super) fn flat_at_peaks(results: &StoredResults, info: Option<&Value>) -> Vec<Value> {
    // An optimised shape's mesh is another than the one its information is of.
    let sound = results.topology.is_none()
        && info
            .and_then(|info| info["bodies"].as_array())
            .is_some_and(|bodies| {
                !bodies.is_empty()
                    && bodies.iter().all(|body| {
                        body["quality"]["min_jacobian_ratio"]
                            .as_f64()
                            .is_some_and(|ratio| ratio >= FLAT_AT_PEAK)
                    })
            });
    if sound || results.eigen.is_some() {
        return Vec::new();
    }
    let mesh = &results.mesh;
    results
        .solution
        .cases
        .iter()
        .flat_map(|case| {
            flat_at_peak(mesh, case).into_iter().map(move |flat| {
                json!({
                    "at": mesh.nodes[flat.node],
                    "body": results.bodies.get(flat.body),
                    "load_case": case.load_case,
                    "jacobian_ratio": flat.jacobian_ratio,
                })
            })
        })
        .collect()
}

/// The warnings of [`flat_at_peaks`], one for each body. Where the element
/// lies is not in the words: it is where the largest stress is, which the
/// results show, and in `flat_at_peak` for who reads the answer.
pub(super) fn flat_warnings(flat: &[Value]) -> Vec<String> {
    let mut names: Vec<&str> = Vec::new();
    for body in flat.iter().map(|f| f["body"].as_str().unwrap_or_default()) {
        if !names.contains(&body) {
            names.push(body);
        }
    }
    names
        .iter()
        .map(|name| {
            format!(
                "The largest stress of {name} may read too high and the safety factor too low: an element there is nearly flat. Give that place a local size."
            )
        })
        .collect()
}

/// The bodies whose walls are thin for their elements, in a study of natural
/// frequencies or of buckling: both come out too high there.
pub(super) fn wall_warnings(results: &StoredResults) -> Vec<String> {
    let Some(eigen) = &results.eigen else {
        return Vec::new();
    };
    let named = |body: usize| results.bodies.get(body).map_or("", String::as_str);
    thin_for_elements(&results.mesh)
        .into_iter()
        .map(|body| match eigen.kind {
            EigenKind::Modal => format!(
                "The frequencies of {} read too high: its elements are more than 8 times as long as its walls are thick. Use a smaller element size.",
                named(body)
            ),
            EigenKind::Buckling => format!(
                "The load multipliers of {} read too high: its elements are more than 8 times as long as its walls are thick. Use a smaller element size.",
                named(body)
            ),
        })
        .collect()
}

/// The warnings of a study over time: typed steps so long that the
/// second-order method left the range of the temperatures, or moderately too
/// long (mitcad#6634): its error estimate passes 0.2 of the range where a
/// warming body is some 4 % of the range off, and 0.4 at 9 %.
pub(super) fn time_warnings(transient: &TransientResults) -> Vec<String> {
    if transient.automatic {
        return Vec::new();
    }
    if transient.first_order_steps == 0 {
        return if transient.step_error > 0.2 {
            vec![
                "The time step is long for how fast the temperatures change: just after a change they may be off by 4 to 9 % of their range. \
                 Leave Time Step empty or type a shorter one."
                    .to_owned(),
            ]
        } else {
            Vec::new()
        };
    }
    vec![
        "The time step is too long for how fast the temperatures change, so they may be far off. \
         Leave Time Step empty or type a shorter one."
            .to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use mitcad_fea::mesh::TET10_EDGES;
    use mitcad_fea::{Mesh, Method, StaticResult, StaticSolution, SymTensor, Tet10};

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

    /// Two elements of one body apart from each other, `stress` (MPa) the
    /// pull in each; the first edge's middle of the first is moved so that its
    /// Jacobian at that end is `ratio` of the straight one's.
    fn two_elements(ratio: f64, stress: [f64; 2], info: Value) -> StoredResults {
        let mut mesh = Mesh::default();
        for k in 0..2 {
            let x = 10.0 * k as f64;
            let corners = [
                [x, 0.0, 0.0],
                [x + 4.0, 0.0, 0.0],
                [x, 4.0, 0.0],
                [x, 0.0, 4.0],
            ];
            let first = mesh.nodes.len();
            mesh.nodes.extend(corners);
            for [a, b] in TET10_EDGES {
                let middle = [0, 1, 2].map(|c| 0.5 * (corners[a][c] + corners[b][c]));
                mesh.nodes.push(middle);
            }
            mesh.elements.push(Tet10 {
                nodes: std::array::from_fn(|n| first + n),
                body: 0,
            });
        }
        mesh.nodes[4] = [1.0 + ratio, 0.0, 0.0];
        let pulled = stress.map(|s| [SymTensor([s, 0.0, 0.0, 0.0, 0.0, 0.0]); 10]);
        let count = mesh.nodes.len();
        StoredResults {
            key: String::new(),
            mesh,
            bodies: vec!["Plate".to_owned()],
            mesh_info: info.to_string(),
            solution: StaticSolution {
                cases: vec![StaticResult {
                    load_case: "Tip".to_owned(),
                    displacement: vec![[0.0; 3]; count],
                    strain: vec![[SymTensor::default(); 10]; 2],
                    stress: pulled.to_vec(),
                    reactions: Vec::new(),
                    iterations: 0,
                    applied: Default::default(),
                }],
                method: Method::Direct,
                dofs: 0,
                memory: 0,
                device: String::new(),
                gpu_full: None,
            },
            eigen: None,
            thermal: None,
            nonlinear: None,
            contact: None,
            structural: None,
            topology: None,
            printed: None,
            vibration: None,
            impact: None,
        }
    }

    /// mitcad#6764: an element folded nearly flat at the largest stress is
    /// said, with its place in the answer; not one elsewhere, a sound one, or
    /// when the mesher found every element sound.
    #[test]
    fn a_nearly_flat_element_at_the_largest_stress_is_said() {
        let summary = |ratio, stress, info| {
            crate::simulation::mesh_summary(&two_elements(ratio, stress, info))
        };
        let said = "The largest stress of Plate may read too high and the safety factor too low: an element there is nearly flat. Give that place a local size.";
        let known = |ratio: f64| json!({"bodies": [{"body": "Plate", "quality": {"min_jacobian_ratio": ratio}}]});
        for info in [Value::Null, json!({}), known(2e-4)] {
            let mesh = summary(2e-4, [42.0, 0.5], info);
            assert_eq!(mesh["warnings"], json!([said]));
            let place = &mesh["flat_at_peak"][0];
            assert_eq!(place["at"], json!([0.0, 0.0, 0.0]));
            assert_eq!(place["body"], "Plate");
            assert_eq!(place["load_case"], "Tip");
            let ratio = place["jacobian_ratio"].as_f64().expect("a number");
            assert!((ratio - 2e-4).abs() < 1e-9, "{ratio}");
        }
        // Near the largest: said too. Far below it, or sound: not.
        let near = summary(2e-4, [0.45, 0.5], json!({}));
        assert_eq!(near["warnings"], json!([said]));
        for (ratio, stress, info) in [
            (2e-4, [0.2, 0.5], json!({})),
            (0.12, [42.0, 0.5], json!({})),
            (2e-4, [42.0, 0.5], known(0.3)),
        ] {
            let mesh = summary(ratio, stress, info);
            assert_eq!(mesh["warnings"], json!([]));
            assert!(mesh.get("flat_at_peak").is_none(), "{mesh}");
        }
    }

    /// A sheet of 14 mm elements, one through it (Bryan 1891 against the same
    /// mesh: 2 % too high at 2 mm, 5 to 6 % at 1 mm).
    #[test]
    fn a_sheet_thin_for_its_elements_is_said_with_frequencies_and_buckling() {
        let sheet = |thickness: f64| {
            let sound =
                json!({"bodies": [{"body": "Plate", "quality": {"min_jacobian_ratio": 0.3}}]});
            let mut results = two_elements(0.5, [0.0, 0.0], sound);
            let mesh = &mut results.mesh;
            // A square of the sheet in two triangles, each a tetrahedron from
            // one side to the other.
            let square = [[0.0, 0.0], [14.0, 0.0], [14.0, 14.0], [0.0, 14.0]];
            for (element, corners) in [[0, 1, 2, 0], [0, 2, 3, 2]].iter().enumerate() {
                for (local, corner) in corners.iter().enumerate() {
                    let [x, y] = square[*corner];
                    let z = if local == 3 { thickness } else { 0.0 };
                    mesh.nodes[10 * element + local] = [x, y, z];
                }
            }
            results
        };
        let warned = |thickness: f64, kind: Option<EigenKind>| {
            let mut results = sheet(thickness);
            results.eigen = kind.map(|kind| mitcad_fea::EigenSummary {
                kind,
                modes: Vec::new(),
                total_mass: [0.0; 6],
                centre: [0.0; 3],
                load_case: None,
                stress: Vec::new(),
            });
            crate::simulation::mesh_summary(&results)["warnings"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        };
        let modal = warned(1.0, Some(EigenKind::Modal));
        assert_eq!(modal.len(), 1, "{modal:?}");
        let said = modal[0].as_str().unwrap();
        assert!(said.starts_with("The frequencies of Plate"), "{said}");
        let buckling = warned(1.0, Some(EigenKind::Buckling));
        let said = buckling[0].as_str().unwrap();
        assert!(said.starts_with("The load multipliers of Plate"), "{said}");
        assert!(warned(2.0, Some(EigenKind::Modal)).is_empty());
        assert!(warned(1.0, None).is_empty());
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
        steps.step_error = 0.33;
        let said = time_warnings(&steps);
        assert!(said.len() == 1 && said[0].contains("4 to 9 %"), "{said:?}");
        steps.automatic = true;
        assert!(time_warnings(&steps).is_empty());
    }
}
