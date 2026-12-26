// SPDX-License-Identifier: MIT
//! A study's load cases kept in step with its loads (mitcad#6149). A case
//! names its loads, so a load renamed or deleted by an edit that says
//! nothing about the cases is renamed or left out in them too, in the same
//! undo step; and a case renamed is followed by the analysis that names it.
//! An edit that gives the cases itself is taken as it is, and the study's
//! check refuses what does not fit.

use std::mem::discriminant;

use super::{LoadSpec, SimulationStudy, StudyLoad, StudyLoadCase};

/// Takes what `before` had into `after`: the loads renamed or deleted in
/// the cases, the cases renamed in the study's settings.
pub fn follow(before: &SimulationStudy, after: &mut SimulationStudy) {
    // The phases of a vibration study's loads (mitcad#6433), unless the edit
    // gives them itself.
    if after.loads != before.loads && after.vibration == before.vibration {
        let (loads, vibration) = (&after.loads, &mut after.vibration);
        vibration.follow_loads(|name| {
            if loads.iter().any(|load| load.name == name) {
                Some(name.to_owned())
            } else {
                new_name(&before.loads, loads, name)
            }
        });
    }
    if after.load_cases == before.load_cases {
        if after.loads != before.loads {
            follow_loads(&before.loads, &after.loads, &mut after.load_cases);
        }
        return;
    }
    // The case a modal, buckling or nonlinear study solves.
    let renamed = |case: &Option<String>| renamed_case(before, after, case.as_ref()?);
    let eigen = renamed(&after.eigen.load_case);
    let nonlinear = renamed(&after.nonlinear.load_case);
    if eigen.is_some() {
        after.eigen.load_case = eigen;
    }
    if nonlinear.is_some() {
        after.nonlinear.load_case = nonlinear;
    }
}

/// What the case `named` of `before` is called in `after`: the case in its
/// place, when none was added or deleted. None: it has its name still, or it
/// is gone.
pub fn renamed_case(
    before: &SimulationStudy,
    after: &SimulationStudy,
    named: &str,
) -> Option<String> {
    if after.load_cases.iter().any(|c| c.name == *named)
        || after.load_cases.len() != before.load_cases.len()
    {
        return None;
    }
    let index = before.load_cases.iter().position(|c| c.name == *named)?;
    let new = &after.load_cases[index].name;
    (!before.load_cases.iter().any(|c| c.name == *new)).then(|| new.clone())
}

/// `cases`, which name loads of `before`, for the loads of `after`.
fn follow_loads(before: &[StudyLoad], after: &[StudyLoad], cases: &mut [StudyLoadCase]) {
    for case in cases {
        case.loads.retain_mut(|(name, _)| {
            if after.iter().any(|load| load.name == *name) {
                return true;
            }
            match new_name(before, after, name) {
                Some(new) => {
                    *name = new;
                    true
                }
                None => false,
            }
        });
    }
}

/// The name a load of `before` that `after` does not have goes by now: the
/// new load that applies the same in the same places, else, when no load
/// was added or deleted, the new one of its kind in its place. None: it was
/// deleted.
fn new_name(before: &[StudyLoad], after: &[StudyLoad], name: &str) -> Option<String> {
    let index = before.iter().position(|load| load.name == name)?;
    let old = &before[index];
    let is_new = |load: &StudyLoad| !before.iter().any(|b| b.name == load.name);
    if let Some(same) = after.iter().filter(|load| is_new(load)).find(|load| {
        load.at == old.at
            && load.kind == old.kind
            && load.frame == old.frame
            && load.direction == old.direction
            && load.area == old.area
    }) {
        return Some(same.name.clone());
    }
    if after.len() != before.len() {
        return None;
    }
    let here = &after[index];
    (is_new(here) && discriminant(&here.kind) == discriminant(&old.kind)).then(|| here.name.clone())
}

/// What a study's load cases leave out, in words: a load that is in none of
/// them, so nothing solves with it, and a case without a load. Neither
/// keeps the study from being solved. A point mass is there in every case
/// without being listed (mitcad#6151).
pub fn notes(study: &SimulationStudy) -> Vec<String> {
    if study.load_cases.is_empty() {
        return Vec::new();
    }
    let unused = study
        .loads
        .iter()
        .filter(|load| !matches!(load.kind, LoadSpec::PointMass { .. }))
        .filter(|load| {
            !study
                .load_cases
                .iter()
                .any(|case| case.loads.iter().any(|(name, _)| *name == load.name))
        })
        .map(|load| format!("load {} is in no load case, so nothing uses it", load.name));
    let empty = study
        .load_cases
        .iter()
        .filter(|case| case.loads.is_empty())
        .map(|case| format!("load case {} has no loads", case.name));
    unused.chain(empty).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Two loads, both in Working and one in Limit; a modal study is
    /// prestressed by Limit.
    fn study() -> SimulationStudy {
        serde_json::from_value(json!({
            "name": "S", "bodies": [{"body": "F1.b0"}],
            "loads": [
                {"name": "Tip", "faces": ["F1:top"], "type": "force", "force": [0, 0, -5]},
                {"name": "Wind", "faces": ["F1:side1"], "type": "force", "force": [3, 0, 0]}],
            "load_cases": [
                {"name": "Working", "loads": [["Tip", 1.0], ["Wind", 1.0]]},
                {"name": "Limit", "loads": [["Tip", 1.5]]}],
            "eigen": {"load_case": "Limit"}
        }))
        .expect("a study")
    }

    #[test]
    fn a_renamed_load_is_renamed_in_every_case() {
        let before = study();
        let mut after = before.clone();
        // Renamed, and its value changed in the same edit.
        after.loads[0] = serde_json::from_value(json!({"name": "End", "faces": ["F1:top"],
            "type": "force", "force": [0, 0, -9]}))
        .unwrap();
        follow(&before, &mut after);
        assert_eq!(
            after.load_cases[0].loads,
            vec![("End".to_owned(), 1.0), ("Wind".to_owned(), 1.0)]
        );
        assert_eq!(after.load_cases[1].loads, vec![("End".to_owned(), 1.5)]);
        after.check().unwrap();
    }

    #[test]
    fn a_deleted_load_leaves_every_case() {
        let before = study();
        let mut after = before.clone();
        after.loads.remove(0);
        follow(&before, &mut after);
        assert_eq!(after.load_cases[0].loads, vec![("Wind".to_owned(), 1.0)]);
        assert!(after.load_cases[1].loads.is_empty());
        after.check().unwrap();
        assert_eq!(notes(&after), vec!["load case Limit has no loads"]);
    }

    #[test]
    fn a_load_renamed_while_another_goes_is_found_by_what_it_applies() {
        let before = study();
        let mut after = before.clone();
        after.loads.remove(0);
        after.loads[0].name = "Gust".to_owned();
        follow(&before, &mut after);
        assert_eq!(after.load_cases[0].loads, vec![("Gust".to_owned(), 1.0)]);
    }

    #[test]
    fn a_load_of_another_kind_in_its_place_is_another_load() {
        let before = study();
        let mut after = before.clone();
        after.loads[0] = serde_json::from_value(json!({"name": "Push", "faces": ["F1:top"],
            "type": "pressure", "pressure": 2}))
        .unwrap();
        follow(&before, &mut after);
        assert_eq!(after.load_cases[0].loads, vec![("Wind".to_owned(), 1.0)]);
        assert!(notes(&after)[0].contains("Push"));
    }

    #[test]
    fn cases_given_by_the_edit_are_taken_as_they_are() {
        let before = study();
        let mut after = before.clone();
        after.loads[0].name = "End".to_owned();
        after.load_cases = vec![StudyLoadCase {
            name: "Limit".to_owned(),
            loads: vec![("Tip".to_owned(), 1.0)],
        }];
        follow(&before, &mut after);
        assert!(after.check().unwrap_err().contains("names no load"));
    }

    #[test]
    fn a_renamed_case_is_still_the_one_solved() {
        let before = study();
        let mut after = before.clone();
        after.load_cases[1].name = "Extreme".to_owned();
        follow(&before, &mut after);
        assert_eq!(after.eigen.load_case.as_deref(), Some("Extreme"));
        // A deleted one is not replaced by another in silence.
        let mut after = before.clone();
        after.load_cases.remove(1);
        follow(&before, &mut after);
        assert_eq!(after.eigen.load_case.as_deref(), Some("Limit"));
    }

    #[test]
    fn a_point_mass_is_in_every_case_without_being_listed() {
        let mut study = study();
        study.loads.push(
            serde_json::from_value(json!({"name": "Motor", "faces": ["F1:top"],
                "type": "point_mass", "point": [0, 0, 20], "mass": 1.5}))
            .unwrap(),
        );
        study.check().unwrap();
        assert!(notes(&study).is_empty());
    }

    #[test]
    fn a_load_in_no_case_is_told() {
        let mut study = study();
        assert!(notes(&study).is_empty());
        study.load_cases.remove(0);
        assert_eq!(
            notes(&study),
            vec!["load Wind is in no load case, so nothing uses it"]
        );
        study.load_cases.clear();
        assert!(notes(&study).is_empty());
    }
}
