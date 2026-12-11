// SPDX-License-Identifier: MIT
//! A `.sldprt` part's feature history replayed (mitcad#2930): the
//! configuration's feature tree read into the import's dump
//! (`mitcad_sldprt::history`) and replayed by `mitcad-import` as an `.f3d`
//! design is, checked against the bodies the file stores.
//!
//! - The history is replayed only when every feature that changes the
//!   bodies is translated (sketches, extrusions and revolutions so far);
//!   otherwise the part comes in as its stored bodies and the report says
//!   which features are not translated yet.
//! - A part whose history starts from an imported body: the bodies its
//!   imported feature keeps are that item's state, taken as they are (the
//!   file's own base feature).
//! - The file keeps the bodies of its last state only. In a part of one
//!   feature that makes bodies they are that feature's state, so the
//!   replay checks it and chooses with it what the history leaves open (a
//!   revolution's axis). With more such features the replay keeps no
//!   history states (it would take the earlier features' results, which
//!   the file does not keep, for results it does not have) and the final
//!   bodies are compared.
//! - The replay is kept, and the part counted as replayed, only when it is
//!   a full one (its `replay_result` matching, mitcad#3318 and #3429: no
//!   feature fell back to stored bodies, and the import's last step brought
//!   no stored body in for a replayed one that differed), every stored body
//!   is matched within the import's geometric tolerance and no other body
//!   is made; otherwise it is undone and the stored bodies come in, the
//!   report telling how far the history agreed.

use std::collections::BTreeMap;
use std::path::Path;

use cxx::SharedPtr;
use serde_json::{Value, json};

use mitcad_import::{StoredBody, StoredGeometry};
use mitcad_model::ImportBody;
use mitcad_sldprt::PartFile;

use crate::Document;
use crate::kernel::Shape;

/// The stored bodies: the final ones, and the history's states the file
/// keeps: the one feature's when one feature makes the bodies, and the
/// imported body's the history starts from (its imported feature's own
/// bodies).
struct Stored {
    bodies: Vec<StoredBody<SharedPtr<Shape>>>,
    /// The states: the timeline index of the item whose state it is, and
    /// its bodies.
    states: Vec<(i64, Vec<StoredBody<SharedPtr<Shape>>>)>,
}

impl StoredGeometry<SharedPtr<Shape>> for Stored {
    fn state_count(&mut self) -> usize {
        self.states.len()
    }

    fn state(&mut self, index: usize) -> Result<Vec<StoredBody<SharedPtr<Shape>>>, String> {
        self.states
            .get(index)
            .map(|(_, b)| b.clone())
            .ok_or_else(|| format!("the file keeps no state {index}"))
    }

    fn item_state(&mut self, index: i64) -> Option<usize> {
        self.states.iter().position(|(i, _)| *i == index)
    }

    fn final_bodies(&mut self) -> Result<Vec<StoredBody<SharedPtr<Shape>>>, String> {
        Ok(self.bodies.clone())
    }
}

/// Whether a stored body's comparison with the replay's agrees: matched,
/// within the tolerance where the surfaces were compared, else by volume.
fn agrees(b: &mitcad_import::BodyReport) -> bool {
    b.mitcad.is_some()
        && match b.max_deviation {
            Some(d) => d <= mitcad_import::DEFAULT_GEOMETRIC_TOLERANCE,
            None => b
                .relative_difference
                .or(b.volume_difference.map(f64::abs))
                .is_some_and(|d| d <= 1e-6),
        }
}

/// The bodies a part's imported features keep, built (the state its
/// history starts from); an error in words when there are none or one is
/// not built.
fn imported_shapes(part: &PartFile, configuration: u32) -> Result<Vec<SharedPtr<Shape>>, String> {
    use crate::brep_import::{Source, neutral_to_ffi};
    use crate::kernel::abandon::abandonable;
    use crate::kernel::exchange::ffi::build_brep_body;
    use crate::kernel::shape::ffi::new_shape_list;
    let read = part.imported_bodies(configuration, &mitcad_xt::Options::default());
    if read.bodies.is_empty() {
        return Err("the imported body the history starts from was not read".to_owned());
    }
    let schema = read
        .transmits
        .first()
        .map(|t| t.schema.clone())
        .unwrap_or_default();
    let source = Source {
        document: "",
        blob: "imported feature",
        asm_version: &schema,
        history: false,
        history_step: 0,
    };
    let mut out = Vec::new();
    for xb in &read.bodies {
        let data = neutral_to_ffi(
            &source,
            xb.node,
            true,
            &xb.body,
            &xb.issues,
            xb.skipped_faces,
        );
        let built = abandonable(move || {
            let mut list = new_shape_list();
            let r = build_brep_body(&data, list.pin_mut());
            Ok((r.built && r.faces > 0).then(|| list.at(list.size() - 1)))
        });
        match built {
            Ok(Some(shape)) => out.push(shape),
            _ => return Err("the imported body the history starts from was not built".to_owned()),
        }
    }
    Ok(out)
}

impl Document {
    /// Replays the part's history into the document (see the module
    /// docs): whether it was kept, and its report.
    pub(crate) fn replay_sldprt_history(
        &mut self,
        path: &Path,
        configuration: Option<&str>,
        bodies: &[ImportBody<SharedPtr<Shape>>],
        read: &mitcad_sldprt::PartBodies,
        label: &str,
    ) -> (bool, Value) {
        let part = match PartFile::open(path) {
            Ok(p) => p,
            Err(e) => return (false, json!({"read": false, "reason": e.to_string()})),
        };
        let chosen = configuration
            .and_then(|c| part.configuration(c))
            .or_else(|| part.active());
        let Some(chosen) = chosen else {
            return (
                false,
                json!({"read": false, "reason": "the part keeps no configuration"}),
            );
        };
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some(design) =
            mitcad_sldprt::history::design_of_read(&part, chosen.id, &name, Some(read))
        else {
            return (
                false,
                json!({"read": false,
                       "reason": "the part keeps no feature tree for its configuration"}),
            );
        };
        let counts: BTreeMap<&str, Value> = design
            .counts()
            .into_iter()
            .map(|(k, (read, translated))| (k, json!({"read": read, "translated": translated})))
            .collect();
        let features: Vec<Value> = design
            .features
            .iter()
            .map(|f| {
                json!({"name": f.name, "kind": f.kind.name(), "translated": f.translated,
                       "notes": f.notes})
            })
            .collect();
        let mut value = json!({
            "read": true,
            "configuration": chosen.name,
            "features": features,
            "counts": counts,
            "replayable": design.replayable(),
            "replayed": false,
        });
        if !design.replayable() {
            value["reason"] = json!(if design.last_modelling_item.is_none() {
                "the history holds no feature that makes a body"
            } else {
                "features that change the bodies are not translated yet"
            });
            return (false, value);
        }
        let dump: mitcad_dump::Dump = match serde_json::from_value(design.dump.clone()) {
            Ok(d) => d,
            Err(e) => {
                value["reason"] = json!(format!("the history's design is not well formed: {e}"));
                return (false, value);
            }
        };
        let stored = |shapes: Vec<(SharedPtr<Shape>, Option<String>)>, what: &str| {
            shapes
                .into_iter()
                .enumerate()
                .map(|(i, (shape, name))| StoredBody {
                    shape,
                    name,
                    source: format!("{what} {}", i + 1),
                    component: None,
                    id: Some(i as u64),
                    lineage: Some(i as u64),
                })
                .collect::<Vec<_>>()
        };
        let finals = stored(
            bodies
                .iter()
                .map(|b| (b.shape.clone(), b.name.clone()))
                .collect(),
            "stored body",
        );
        let mut states = Vec::new();
        // The imported body the history starts from: its imported
        // feature's own bodies.
        if let Some(base) = design.base_item {
            match imported_shapes(&part, chosen.id) {
                Ok(shapes) => states.push((
                    base,
                    stored(
                        shapes.into_iter().map(|s| (s, None)).collect(),
                        "imported body",
                    ),
                )),
                Err(e) => {
                    value["reason"] = json!(e);
                    return (false, value);
                }
            }
        }
        if design.modelling_items() == 1
            && let Some(last) = design.last_modelling_item
            && !states.iter().any(|(i, _)| *i == last)
        {
            states.push((last, finals.clone()));
        }
        let mut geometry = Stored {
            bodies: finals,
            states,
        };
        let depth = self.0.undo_depth();
        let options = mitcad_import::Options {
            verify: true,
            fallback: true,
            compare: true,
            undo_label: Some(label.to_owned()),
            validate: true,
            commands: Some(crate::f3d_import::import_commands()),
            // The imported body a history starts from may be its only
            // state: the features after it replay as in a part without one.
            states_may_end: true,
            ..mitcad_import::Options::default()
        };
        let report = mitcad_import::import_design(&mut self.0, &dump, &mut geometry, &options);
        let outcomes: BTreeMap<&str, usize> = report
            .counts()
            .into_iter()
            .map(|(o, n)| (o.as_str(), n))
            .collect();
        value["replay"] = json!({
            "outcomes": outcomes,
            "bodies": report.bodies,
            "extra_bodies": report.extra_bodies,
            "warnings": report.warnings,
            "text": report.text(),
            "replay_result": report.replay_result,
            "replay_message": report.replay_message,
            "replaced": report.replaced,
        });
        let reason = match not_kept(&report) {
            None => {
                value["replayed"] = json!(true);
                return (true, value);
            }
            Some(reason) => reason,
        };
        while self.0.undo_depth() > depth {
            if self.0.undo().is_none() {
                break;
            }
        }
        value["reason"] = json!(reason);
        (false, value)
    }
}

/// Why a replay is not kept, in words; None when it is (mitcad#3429): only
/// a full replay (`replay_result` matching, mitcad#3318: no item fell back,
/// the last step brought no stored body in for a replayed one that
/// differed, the import was not cut short) whose every stored body agrees
/// within the import's tolerance and that makes no other body is kept and
/// counted as replayed. A replay the stored bodies replace is not, though
/// its bodies, the file's own where they replaced the replay's, all match.
fn not_kept(report: &mitcad_import::DesignReport) -> Option<&'static str> {
    use mitcad_import::ReplayResult;
    let matched = !report.bodies.is_empty()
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
    //! Which replays are kept and counted as replayed (mitcad#3429).
    use super::*;
    use mitcad_import::{
        BodyReport, DesignReport, ItemReport, Outcome, ReplacedReport, ReplayResult,
    };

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

    #[test]
    fn a_full_replay_is_kept() {
        let report = part(replayed(), vec![body(1, false), body(2, false)], None);
        assert_eq!(report.replay_result, ReplayResult::Matching);
        assert_eq!(not_kept(&report), None);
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
            not_kept(&report),
            Some("the replayed history does not give the stored bodies: they come in as stored")
        );
    }

    #[test]
    fn a_replay_with_a_fallback_is_not_kept() {
        let mut items = replayed();
        items[2].outcome = Outcome::Fallback;
        let report = part(items, vec![body(1, false), body(2, false)], None);
        assert_eq!(report.replay_result, ReplayResult::Replaced);
        assert_eq!(
            not_kept(&report),
            Some("features of the history could not be replayed: the stored bodies come in")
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
        assert_eq!(not_kept(&report), None);
    }

    /// A full replay whose body lies past the tolerance, or that makes a
    /// body the file does not store, is not kept either.
    #[test]
    fn a_replay_that_differs_is_not_kept() {
        let mut far = body(1, false);
        far.max_deviation = Some(10.0 * mitcad_import::DEFAULT_GEOMETRIC_TOLERANCE);
        let report = part(replayed(), vec![far], None);
        assert_eq!(report.replay_result, ReplayResult::Matching);
        assert!(not_kept(&report).is_some());

        let mut extra = part(replayed(), vec![body(1, false)], None);
        extra.extra_bodies.push("F2.b9 Body9".to_owned());
        assert!(not_kept(&extra).is_some());
    }
}
