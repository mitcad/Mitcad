// SPDX-License-Identifier: MIT
//! The components an `.iam` assembly places absurdly far from the rest
//! (mitcad#7093): Fit leaves them out of the view
//! (`mitcad_model::far_groups`), and the import says so in one warning for
//! the whole assembly. Their placements stay as the file has them. The
//! bridges' import (`core/ffi-imports/src/iam_import.rs`) gives the placed
//! bodies' boxes; what is said of them is here, below the bridges, where
//! the tests run.

use std::collections::BTreeMap;

use mitcad_model::far_groups::{ShownBox, groups};
use serde_json::{Value, json};

/// The view the import takes Fit for: a large screen's, so that what it
/// names is left out in a smaller one too.
const VIEW_PIXELS: f64 = 4000.0;

/// How many of them the log's line names.
const MAX_LOGGED: usize = 20;

/// A shown body where an occurrence places it (mm, in the design).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedBody {
    /// The occurrence by its path of uids from the root, `O1/O4`.
    pub occurrence: String,
    /// The occurrence by its path of names.
    pub name: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// An occurrence with bodies far from the rest.
#[derive(Debug, Clone, PartialEq)]
pub struct FarComponent {
    pub occurrence: String,
    pub name: String,
    /// Its bodies there.
    pub bodies: usize,
    /// How far they are from what Fit frames, the nearest of them (mm).
    pub distance: f64,
}

/// The occurrences with bodies outside what Fit frames, by their paths;
/// none where it frames everything.
pub fn far_components(bodies: &[PlacedBody]) -> Vec<FarComponent> {
    let boxes: Vec<ShownBox> = bodies
        .iter()
        .map(|b| ShownBox {
            min: b.min,
            max: b.max,
            bodies: 1,
        })
        .collect();
    let found = groups(&boxes, VIEW_PIXELS);
    let Some((framed, far)) = found.split_first() else {
        return Vec::new();
    };
    let mut components: BTreeMap<&str, FarComponent> = BTreeMap::new();
    for &i in far.iter().flat_map(|group| &group.members) {
        let body = &bodies[i];
        let distance = framed.gap(&body.min, &body.max);
        components
            .entry(&body.occurrence)
            .and_modify(|c| {
                c.bodies += 1;
                c.distance = c.distance.min(distance);
            })
            .or_insert_with(|| FarComponent {
                occurrence: body.occurrence.clone(),
                name: body.name.clone(),
                bodies: 1,
                distance,
            });
    }
    components.into_values().collect()
}

/// The import's warning of them, in words; None without any.
pub fn far_warning(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some(
            "1 component is placed very far from the rest of the assembly, as the file places it. \
             Fit leaves it out of the view."
                .to_owned(),
        ),
        n => Some(format!(
            "{n} components are placed very far from the rest of the assembly, as the file places \
             them. Fit leaves them out of the view."
        )),
    }
}

/// Them in the JSON report (`far_components`): how many, and each with its
/// occurrence, its name, its bodies and its distance (mm).
pub fn far_report(components: &[FarComponent]) -> Value {
    let listed: Vec<Value> = components
        .iter()
        .map(|c| {
            json!({
                "occurrence": c.occurrence,
                "name": c.name,
                "bodies": c.bodies,
                "distance": c.distance,
            })
        })
        .collect();
    json!({"count": components.len(), "components": listed})
}

/// The log's line of them; None without any.
pub fn far_log(components: &[FarComponent]) -> Option<String> {
    if components.is_empty() {
        return None;
    }
    let mut named: Vec<String> = components
        .iter()
        .take(MAX_LOGGED)
        .map(|c| format!("{} ({}) {:.3} mm", c.name, c.occurrence, c.distance))
        .collect();
    if components.len() > MAX_LOGGED {
        named.push(format!("{} more", components.len() - MAX_LOGGED));
    }
    Some(format!(
        "import: IAM: {} components far from the rest: {}",
        components.len(),
        named.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(occurrence: &str, at: [f64; 3], size: f64) -> PlacedBody {
        PlacedBody {
            occurrence: occurrence.to_owned(),
            name: format!("part of {occurrence}"),
            min: at,
            max: at.map(|v| v + size),
        }
    }

    /// Four parts near each other and a sub-assembly's two, one of two
    /// bodies, 26 000 km away: two components are far, each once. (Four, as
    /// of two groups of as many bodies the one with the larger box is
    /// framed.)
    #[test]
    fn the_far_components_are_counted_by_occurrence() {
        let far = 2.6e10;
        let bodies = [
            body("O1", [0.0; 3], 10.0),
            body("O2", [30.0, 0.0, 0.0], 10.0),
            body("O3", [0.0, 50.0, 0.0], 10.0),
            body("O7", [0.0, 0.0, 30.0], 10.0),
            body("O4/O5", [far, 0.0, 0.0], 10.0),
            body("O4/O5", [far + 40.0, 0.0, 0.0], 10.0),
            body("O4/O6", [far, 100.0, 0.0], 10.0),
        ];
        let found = far_components(&bodies);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].occurrence, "O4/O5");
        assert_eq!(found[0].name, "part of O4/O5");
        assert_eq!(found[0].bodies, 2);
        assert_eq!(found[0].distance, far - 40.0);
        assert_eq!(
            (found[1].occurrence.as_str(), found[1].bodies),
            ("O4/O6", 1)
        );

        let report = far_report(&found);
        assert_eq!(report["count"], 2);
        assert_eq!(report["components"][1]["occurrence"], "O4/O6");
        assert!(far_log(&found).unwrap().contains("2 components far"));
        // The person's text has the count alone.
        assert_eq!(
            far_warning(found.len()).unwrap(),
            "2 components are placed very far from the rest of the assembly, as the file places \
             them. Fit leaves them out of the view."
        );
        assert!(far_warning(1).unwrap().starts_with("1 component is placed"));
    }
}
