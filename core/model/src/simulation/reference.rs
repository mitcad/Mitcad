// SPDX-License-Identifier: MIT
//! The analysis mesher against the stored reference meshes (mitcad#1335
//! section 15, criterion 2, and section 16; mitcad#3881): another mesher
//! (the Netgen tool of section 3, run once and again on request by
//! `tools/mesher-reference/`) meshed the same body at the same element
//! size, and its mesh's statistics are kept in the private test files. A
//! body meshed here is held to them:
//!
//! - **faces:** the body has the faces the reference read; when the
//!   reference meshed every face, every face is meshed here too (no
//!   tolerance);
//! - **the worst element:** its radius ratio and its smallest dihedral
//!   angle no lower, its largest dihedral angle no higher;
//! - **the distribution:** no larger share of elements with a radius ratio
//!   under 0.3, and a mean radius ratio no lower;
//! - **the volume:** the mesh's volume no farther from the body's than the
//!   reference's.
//!
//! "No worse" is exact, up to the rounding of the stored numbers
//! ([`ROUNDING`]). The reference's element counts and node places are not
//! targets: two good meshers never make the same mesh.

use serde_json::Value;

/// The rounding of the stored statistics: what "no worse" allows.
pub const ROUNDING: f64 = 1e-9;

/// The radius ratio under which an element counts as poor in the
/// distribution.
pub const POOR_RADIUS_RATIO: f64 = 0.3;

fn number(value: &Value, path: &[&str]) -> Option<f64> {
    path.iter().try_fold(value, |v, key| v.get(*key))?.as_f64()
}

/// The share of elements in the radius ratio bins under 0.3 (the first
/// three of ten); None without a distribution.
fn poor_share(checks: &Value) -> Option<f64> {
    let bins: Vec<f64> = checks
        .get("quality")?
        .get("radius_ratios")?
        .as_array()?
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    let total: f64 = bins.iter().sum();
    if bins.len() != 10 || total <= 0.0 {
        return None;
    }
    let poor = (POOR_RADIUS_RATIO * 10.0).round() as usize;
    Some(bins[..poor].iter().sum::<f64>() / total)
}

/// How far a mesh's volume is from the body's, as a share of it.
fn volume_error(volume: Option<f64>, body: Option<f64>) -> Option<f64> {
    let (volume, body) = (volume?, body?);
    (body.abs() > 0.0).then(|| ((volume - body) / body).abs())
}

/// Where `ours` (a body's mesh checks as `mesh_info_json` gives them, with
/// `faces`) is worse than `reference` (the stored statistics: `faces`,
/// `faces_meshed`, `volume`, `body_volume` and `quality` with
/// `min_dihedral`, `max_dihedral`, `min_radius_ratio`,
/// `mean_radius_ratio`, `radius_ratios`), each in words; empty when it is
/// no worse anywhere. A statistic the reference lacks is not compared; one
/// it has and ours lacks is a failure.
pub fn compare_with_reference(ours: &Value, reference: &Value) -> Vec<String> {
    let mut failures = Vec::new();
    let mut ours_has = |path: &[&str], what: &str| -> Option<f64> {
        let value = number(ours, path);
        if value.is_none() {
            failures.push(format!("the mesh's checks give no {what}"));
        }
        value
    };
    let faces = number(reference, &["faces"]);
    let our_faces = faces.and_then(|_| ours_has(&["faces"], "face count"));
    let missing = ours_has(&["missing_faces"], "count of lost faces");
    let lowest_ratio = number(reference, &["quality", "min_radius_ratio"]).map(|r| {
        (
            r,
            ours_has(&["quality", "min_radius_ratio"], "worst radius ratio"),
        )
    });
    let smallest_angle = number(reference, &["quality", "min_dihedral"]).map(|r| {
        (
            r,
            ours_has(&["quality", "min_dihedral"], "smallest dihedral angle"),
        )
    });
    let largest_angle = number(reference, &["quality", "max_dihedral"]).map(|r| {
        (
            r,
            ours_has(&["quality", "max_dihedral"], "largest dihedral angle"),
        )
    });
    let mean_ratio = number(reference, &["quality", "mean_radius_ratio"]).map(|r| {
        (
            r,
            ours_has(&["quality", "mean_radius_ratio"], "mean radius ratio"),
        )
    });
    if let (Some(faces), Some(ours)) = (faces, our_faces)
        && ours != faces
    {
        failures.push(format!(
            "the body has {ours} faces here, the reference read {faces}"
        ));
    }
    let all_meshed = match (faces, number(reference, &["faces_meshed"])) {
        (Some(faces), Some(meshed)) => meshed >= faces,
        _ => false,
    };
    if all_meshed && let Some(missing) = missing.filter(|m| *m > 0.0) {
        failures.push(format!(
            "{missing} faces are lost here, the reference meshed every face"
        ));
    }
    if let Some((reference, Some(ours))) = lowest_ratio
        && ours < reference - ROUNDING
    {
        failures.push(format!(
            "the worst element's radius ratio is {ours:.4}, the reference's {reference:.4}"
        ));
    }
    if let Some((reference, Some(ours))) = smallest_angle
        && ours < reference - ROUNDING
    {
        failures.push(format!(
            "the smallest dihedral angle is {ours:.2}°, the reference's {reference:.2}°"
        ));
    }
    if let Some((reference, Some(ours))) = largest_angle
        && ours > reference + ROUNDING
    {
        failures.push(format!(
            "the largest dihedral angle is {ours:.2}°, the reference's {reference:.2}°"
        ));
    }
    if let Some((reference, Some(ours))) = mean_ratio
        && ours < reference - ROUNDING
    {
        failures.push(format!(
            "the mean radius ratio is {ours:.4}, the reference's {reference:.4}"
        ));
    }
    if let (Some(reference), Some(ours)) = (poor_share(reference), poor_share(ours))
        && ours > reference + ROUNDING
    {
        failures.push(format!(
            "{:.2} % of the elements have a radius ratio under {POOR_RADIUS_RATIO}, the reference's {:.2} %",
            100.0 * ours,
            100.0 * reference
        ));
    }
    let body = number(reference, &["body_volume"]).or_else(|| number(ours, &["body_volume"]));
    if let (Some(reference), Some(ours)) = (
        volume_error(number(reference, &["volume"]), body),
        volume_error(number(ours, &["volume"]), body),
    ) && ours > reference + ROUNDING
    {
        failures.push(format!(
            "the mesh's volume is {:.4} % off the body's, the reference's {:.4} %",
            100.0 * ours,
            100.0 * reference
        ));
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reference() -> Value {
        json!({"tool": "netgen", "faces": 6, "faces_meshed": 6, "volume": 999.0, "body_volume": 1000.0,
            "quality": {"min_dihedral": 10.0, "max_dihedral": 160.0, "min_radius_ratio": 0.2,
                "mean_radius_ratio": 0.8, "radius_ratios": [0, 1, 1, 2, 4, 8, 16, 32, 20, 16]}})
    }

    fn ours() -> Value {
        json!({"body": "Body1", "faces": 6, "missing_faces": 0, "volume": 1000.0, "body_volume": 1000.0,
            "quality": {"min_dihedral": 12.0, "max_dihedral": 150.0, "min_radius_ratio": 0.25,
                "mean_radius_ratio": 0.82, "radius_ratios": [0, 0, 1, 2, 4, 8, 16, 32, 21, 16]}})
    }

    #[test]
    fn a_mesh_no_worse_than_the_reference_passes() {
        assert!(compare_with_reference(&ours(), &reference()).is_empty());
        // Equal is no worse.
        let mut same = ours();
        same["quality"]["min_radius_ratio"] = json!(0.2);
        same["quality"]["min_dihedral"] = json!(10.0);
        same["quality"]["max_dihedral"] = json!(160.0);
        assert!(compare_with_reference(&same, &reference()).is_empty());
        // A reference without statistics compares nothing.
        assert!(compare_with_reference(&ours(), &json!({"tool": "netgen"})).is_empty());
    }

    #[test]
    fn each_way_of_being_worse_is_said() {
        let mut worse = ours();
        worse["faces"] = json!(7);
        worse["missing_faces"] = json!(1);
        worse["quality"]["min_radius_ratio"] = json!(0.1);
        worse["quality"]["min_dihedral"] = json!(5.0);
        worse["quality"]["max_dihedral"] = json!(170.0);
        worse["quality"]["mean_radius_ratio"] = json!(0.7);
        worse["quality"]["radius_ratios"] = json!([1, 1, 1, 2, 4, 8, 16, 32, 20, 15]);
        worse["volume"] = json!(990.0);
        let failures = compare_with_reference(&worse, &reference());
        assert_eq!(failures.len(), 8, "{failures:?}");
        assert!(failures[0].contains("7 faces here, the reference read 6"));
        assert!(failures[1].contains("1 faces are lost here"));
        assert!(
            failures
                .iter()
                .any(|f| f.contains("worst element's radius ratio is 0.1000"))
        );
        assert!(
            failures
                .iter()
                .any(|f| f.contains("smallest dihedral angle is 5.00°"))
        );
        assert!(
            failures
                .iter()
                .any(|f| f.contains("largest dihedral angle is 170.00°"))
        );
        assert!(
            failures
                .iter()
                .any(|f| f.contains("mean radius ratio is 0.7000"))
        );
        assert!(
            failures
                .iter()
                .any(|f| f.contains("radius ratio under 0.3"))
        );
        assert!(
            failures
                .iter()
                .any(|f| f.contains("1.0000 % off the body's, the reference's 0.1000 %"))
        );
    }

    #[test]
    fn lost_faces_count_only_where_the_reference_meshed_every_face() {
        let mut lost = ours();
        lost["missing_faces"] = json!(1);
        let mut partial = reference();
        partial["faces_meshed"] = json!(5);
        assert!(compare_with_reference(&lost, &partial).is_empty());
        assert_eq!(compare_with_reference(&lost, &reference()).len(), 1);
    }

    #[test]
    fn a_statistic_ours_lacks_is_a_failure() {
        let mut bare = ours();
        bare["quality"] = json!({});
        let failures = compare_with_reference(&bare, &reference());
        assert!(
            failures
                .iter()
                .any(|f| f == "the mesh's checks give no worst radius ratio")
        );
    }
}
