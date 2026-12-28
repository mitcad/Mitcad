// SPDX-License-Identifier: MIT
//! Which replays of a `.sldprt` part's feature history are kept and
//! counted as replayed (mitcad#2930, mitcad#3429): the bridges' replay
//! (`core/ffi-imports/src/sldprt_history.rs`) asks here with the import's report,
//! below the bridges, where the tests run (mitcad#4444).

use crate::{BodyReport, DEFAULT_GEOMETRIC_TOLERANCE, DesignReport, ReplayResult};

/// Whether a stored body's comparison with the replay's agrees: matched,
/// within the tolerance where the surfaces were compared, else by volume.
/// Surfaces measured in part, so that a face had no point measured, only
/// tell where the bodies differ: within the tolerance, the volume must agree
/// too (mitcad#6526).
pub fn agrees(b: &BodyReport) -> bool {
    let volume = || {
        b.relative_difference
            .or(b.volume_difference.map(f64::abs))
            .is_some_and(|d| d <= 1e-6)
    };
    let every_face = b.deviation_in_part.is_none_or(|part| part.every_face);
    b.mitcad.is_some()
        && match b.max_deviation {
            Some(d) => d <= DEFAULT_GEOMETRIC_TOLERANCE && (every_face || volume()),
            None => volume(),
        }
}

/// Why a replay is not kept, in words; None when it is (mitcad#3429): only
/// a full replay (`replay_result` matching, mitcad#3318: no item fell back,
/// the last step brought no stored body in for a replayed one that
/// differed, the import was not cut short) whose every stored body agrees
/// within the import's tolerance and that makes no other body is kept and
/// counted as replayed. A replay the stored bodies replace is not, though
/// its bodies, the file's own where they replaced the replay's, all match.
/// A part of sketches only (`sketches_only`: it keeps no body and its
/// history makes none) has no body to agree: its full replay is kept where
/// it makes no body either.
pub fn not_kept(report: &DesignReport, sketches_only: bool) -> Option<&'static str> {
    let matched = (!report.bodies.is_empty() || sketches_only)
        && report.bodies.iter().all(agrees)
        && report.extra_bodies.is_empty();
    let replaced = report.replaced.as_ref();
    match report.replay_result {
        ReplayResult::Matching if matched => None,
        ReplayResult::Replaced if replaced.is_some_and(|r| !r.fallbacks.is_empty()) => {
            Some("features of the history could not be replayed: the stored bodies come in")
        }
        ReplayResult::Replaced if replaced.is_some_and(|r| r.cut_short_at.is_some()) => {
            Some("the replay was stopped before its end: the stored bodies come in")
        }
        ReplayResult::NotReplayed => {
            Some("no feature of the history could be replayed: the stored bodies come in")
        }
        _ => Some("the replayed history does not give the stored bodies: they come in as stored"),
    }
}

#[cfg(test)]
mod tests {
    //! Which replays are kept and counted as replayed (mitcad#3429); in
    //! the bridges' crate, where they were first, they never ran
    //! (mitcad#4444).
    use super::*;
    use crate::{DeviationPart, ItemReport, Outcome, ReplacedReport};

    fn item(index: i64, object_type: &str, outcome: Outcome) -> ItemReport {
        ItemReport {
            index,
            name: format!("Item{index}"),
            object_type: object_type.to_owned(),
            outcome,
            features: Vec::new(),
            verified: Some(true),
            input_provenance: None,
            change_difference: None,
            geometric_check: None,
            geometric_deviation: None,
            note: None,
            component: None,
            exact_retry: None,
            deviation: None,
            accepted_deviation: None,
            seconds: None,
            evaluated_seconds: None,
            step_seconds: Vec::new(),
            cleaned_faces: None,
        }
    }

    /// A stored body the replay's body matches exactly, or (`stored`) the
    /// file's own body the last step brought in for it.
    fn body(n: usize, stored: bool) -> BodyReport {
        BodyReport {
            file: format!("stored body {n}"),
            file_volume: 1000.0,
            mitcad: Some(format!("F2.b{n} Body{n}")),
            mitcad_volume: Some(1000.0),
            volume_difference: Some(0.0),
            max_deviation: Some(0.0),
            file_faces: Some(6),
            mitcad_faces: Some(6),
            stored,
            ..BodyReport::default()
        }
    }

    /// A part of a sketch, an extrusion and a fillet replayed, its bodies
    /// compared and its result settled as the import settles it.
    fn part(
        items: Vec<ItemReport>,
        bodies: Vec<BodyReport>,
        replaced: Option<ReplacedReport>,
    ) -> DesignReport {
        let mut report = DesignReport {
            label: "part".to_owned(),
            items,
            bodies,
            replaced,
            ..DesignReport::default()
        };
        report.settle_replay();
        report
    }

    fn replayed() -> Vec<ItemReport> {
        vec![
            item(0, "Sketch", Outcome::Parametric),
            item(1, "ExtrudeFeature", Outcome::Parametric),
            item(2, "FilletFeature", Outcome::Parametric),
        ]
    }

    /// The replayed body 2 differed and the last step brought the stored
    /// one in for it: every body then matches the file's and no item fell
    /// back, which the import once counted as replayed (253 of the
    /// corpus's 1149 "replayed" parts were such swaps). It is not kept.
    #[test]
    fn a_replay_the_stored_body_replaces_is_not_counted_as_replayed() {
        let swapped = ReplacedReport {
            bodies: vec![2],
            taken_out: 1,
            ..ReplacedReport::default()
        };
        let report = part(
            replayed(),
            vec![body(1, false), body(2, true)],
            Some(swapped),
        );
        assert!(report.bodies.iter().all(agrees));
        assert!(report.extra_bodies.is_empty());
        assert!(!report.counts().contains_key(&Outcome::Fallback));
        assert_eq!(report.replay_result, ReplayResult::Replaced);
        assert_eq!(
            not_kept(&report, false),
            Some("the replayed history does not give the stored bodies: they come in as stored")
        );
    }

    /// The part's imported body, taken as it is, is its translation, not a
    /// fallback: the features after it replayed to the stored bodies are
    /// kept.
    #[test]
    fn a_history_from_an_imported_body_is_kept() {
        let mut items = vec![item(0, "BaseFeature", Outcome::Parametric)];
        items.extend(replayed().into_iter().map(|mut i| {
            i.index += 1;
            i
        }));
        let report = part(items, vec![body(1, false)], None);
        assert_eq!(not_kept(&report, false), None);
    }

    /// A full replay whose body lies past the tolerance, or that makes a
    /// body the file does not store, is not kept either.
    #[test]
    fn a_replay_that_differs_is_not_kept() {
        let mut far = body(1, false);
        far.max_deviation = Some(10.0 * DEFAULT_GEOMETRIC_TOLERANCE);
        let report = part(replayed(), vec![far], None);
        assert_eq!(report.replay_result, ReplayResult::Matching);
        assert!(not_kept(&report, false).is_some());

        let mut extra = part(replayed(), vec![body(1, false)], None);
        extra.extra_bodies.push("F2.b9 Body9".to_owned());
        assert!(not_kept(&extra, false).is_some());
    }

    /// A body of many faces 1.5e-6 off in volume is kept where its surfaces
    /// were measured within the tolerance on every face, not by its volume
    /// alone, nor where a face had no point measured (mitcad#6526).
    #[test]
    fn a_body_s_surfaces_tell_where_its_volume_does_not() {
        let mut off = body(1, false);
        off.volume_difference = Some(1.54e-6);
        off.max_deviation = None;
        assert!(!agrees(&off));
        off.max_deviation = Some(0.0067);
        assert!(agrees(&off));
        off.deviation_in_part = Some(DeviationPart {
            measured: 600,
            points: 4000,
            every_face: true,
        });
        assert!(agrees(&off));
        off.deviation_in_part = Some(DeviationPart {
            measured: 60,
            points: 4000,
            every_face: false,
        });
        assert!(!agrees(&off));
        off.volume_difference = Some(0.5e-6);
        assert!(agrees(&off));
    }

    /// A part of sketches only keeps no body to compare: its full replay
    /// is kept, not one that makes a body or where a sketch fell back; a
    /// part with bodies still needs them.
    #[test]
    fn a_replay_of_sketches_only_is_kept() {
        let sketches = vec![
            item(0, "Sketch", Outcome::Parametric),
            item(1, "Sketch", Outcome::Parametric),
        ];
        let report = part(sketches.clone(), Vec::new(), None);
        assert_eq!(report.replay_result, ReplayResult::Matching);
        assert_eq!(not_kept(&report, true), None);
        assert!(not_kept(&report, false).is_some());

        let mut extra = part(sketches.clone(), Vec::new(), None);
        extra.extra_bodies.push("F2.b0 Body1".to_owned());
        assert!(not_kept(&extra, true).is_some());

        let mut fell = sketches;
        fell[1].outcome = Outcome::Fallback;
        assert!(not_kept(&part(fell, Vec::new(), None), true).is_some());
    }
}
