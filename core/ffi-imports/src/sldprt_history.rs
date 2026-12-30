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
//!   report telling how far the history agreed. Undone, it leaves no step
//!   on Redo (mitcad#6674): in a layout part (sketches only) no stored body
//!   comes in after it, whose step would clear them.
//! - With Preserve parametric history (mitcad#7372) the replay is kept
//!   whatever it gives: a feature that is not translated is a placeholder
//!   at its place ([`mitcad_sldprt::history::design::Design::keep_places`]),
//!   one that does not build stays with its definition, and no stored body
//!   comes in. Only a part whose history was not read comes in as its
//!   stored bodies, as always, and its report says so.

use std::collections::BTreeMap;
use std::path::Path;

use cxx::SharedPtr;
use serde_json::{Value, json};

use mitcad_import::sldprt_replay::not_kept;
use mitcad_import::whole_import;
use mitcad_import::{StoredBody, StoredGeometry};
use mitcad_model::{ImportBody, Kernel};
use mitcad_sldprt::PartFile;

use crate::Document;
use crate::kernel::Shape;
use crate::kernel::exchange::ffi::BodyWalks;

/// For tests: set, a layout part's replay is judged as that of a part with
/// bodies, which it does not give, and so is not kept.
const TEST_LAYOUT_NOT_KEPT: &str = "MITCAD_TEST_SLDPRT_LAYOUT_NOT_KEPT";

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

/// The bodies a part's imported features keep, built (the state its
/// history starts from); an error in words when there are none or one is
/// not built. `walks`: the stored bodies' walks, which it takes for the
/// faces it shares with them (mitcad#6072).
fn imported_shapes(
    part: &PartFile,
    configuration: u32,
    walks: &SharedPtr<BodyWalks>,
) -> Result<Vec<SharedPtr<Shape>>, String> {
    use crate::brep_import::{Source, neutral_to_ffi};
    use crate::kernel::abandon::abandonable;
    use crate::kernel::exchange::ffi::build_brep_body_walked;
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
        let known = walks.clone();
        let built = abandonable(move || {
            let mut list = new_shape_list();
            let r = build_brep_body_walked(&data, &known, list.pin_mut());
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
        (read, walks): (&mitcad_sldprt::PartBodies, &SharedPtr<BodyWalks>),
        label: &str,
        preserve: bool,
    ) -> (bool, Value) {
        use mitcad_sldprt::history::{not_read, read_report};
        let part = match PartFile::open(path) {
            Ok(p) => p,
            Err(e) => return (false, not_read(&e.to_string())),
        };
        let chosen = configuration
            .and_then(|c| part.configuration(c))
            .or_else(|| part.active());
        let Some(chosen) = chosen else {
            return (false, not_read("the part keeps no configuration"));
        };
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        // A scale is about its body's centre of volume, which only the built
        // body tells (mitcad#6547).
        let centre = match bodies {
            [body]
                if read.bodies.len() == 1
                    && mitcad_sldprt::history::has_scale(&part, chosen.id) =>
            {
                self.0
                    .kernel()
                    .mass_properties(&body.shape)
                    .ok()
                    .filter(|m| m.volume > 0.0)
                    .map(|m| m.center.map(|v| v / 1000.0))
            }
            _ => None,
        };
        let Some(mut design) =
            mitcad_sldprt::history::design_of_measured(&part, chosen.id, &name, Some(read), centre)
        else {
            // A tree kept in a form not read yet says so (mitcad#5441).
            return (
                false,
                not_read(mitcad_sldprt::history::tree_not_read_reason(
                    &part, chosen.id,
                )),
            );
        };
        crate::sldprt_import::trace("the feature history read");
        // The features read and, when they cannot be replayed, why
        // (`read_report`, mitcad#4551).
        let mut value = read_report(&design, &chosen.name);
        // A part that keeps no body and whose history holds sketches only
        // (a layout part): its sketches replay, and nothing is to compare.
        let sketches_only = bodies.is_empty() && design.sketches_only();
        value["sketches_only"] = json!(sketches_only);
        if sketches_only {
            value["replayable"] = json!(true);
            if let Some(fields) = value.as_object_mut() {
                fields.remove("reason");
            }
        } else if preserve && !design.features.is_empty() {
            design.keep_places();
        } else if bodies.is_empty() {
            value["reason"] = json!("the part keeps no body to compare its history with");
            return (false, value);
        } else if !design.replayable() {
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
        // feature's own bodies. Where the final bodies were read from those
        // very streams (no partition keeps the part's bodies) and all were
        // built, they are taken as they are, not read and built again
        // (mitcad#4882: the stream was parsed and its bodies built twice).
        if let Some(base) = design.base_item {
            let imported =
                if read.are_imported_features_of(chosen.id) && bodies.len() == read.bodies.len() {
                    Ok(bodies.iter().map(|b| b.shape.clone()).collect())
                } else {
                    imported_shapes(&part, chosen.id, walks)
                };
            match imported {
                Ok(shapes) => states.push((
                    base,
                    stored(
                        shapes.into_iter().map(|s| (s, None)).collect(),
                        "imported body",
                    ),
                )),
                // (Its item says that it brings no body, mitcad#7372.)
                Err(_) if preserve => {}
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
        let redo = self.0.set_redo_aside();
        // The replay has the other replays' memory guard (mitcad#6464): low
        // on memory it cuts an item short, and the part comes in as its
        // stored bodies; the guard of the import as a whole looks again
        // after it.
        let progress = std::sync::Arc::new(mitcad_import::Progress::new());
        let options = mitcad_import::Options {
            progress: Some(std::sync::Arc::clone(&progress)),
            verify: true,
            fallback: true,
            preserve_history: preserve,
            compare: true,
            // The replay is kept only where its bodies are the stored ones.
            compare_many_faces: true,
            undo_label: Some(label.to_owned()),
            validate: true,
            commands: Some(crate::f3d_import::import_commands()),
            // The imported body a history starts from may be its only
            // state: the features after it replay as in a part without one.
            states_may_end: true,
            // A slower machine's tests (MITCAD_TEST_TIME_SCALE, mitcad#2683):
            // every time of an item that many times as long; 1 for users.
            time_scale: f64::from(mitcad_model::abandon::test_time_scale()),
            ..mitcad_import::Options::default()
        };
        let report = whole_import::paused(|| {
            crate::f3d_import::MemoryGuard::with_limit(None).around(&progress, || {
                mitcad_import::import_design(&mut self.0, &dump, &mut geometry, &options)
            })
        });
        crate::sldprt_import::trace(&format!(
            "the feature history replayed: {}",
            report.replay_result.as_str()
        ));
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
            // Each item's time on the import's clock and its definitions'
            // part of it, so that a slow part shows which item and which
            // step took its time in every run (mitcad#5048).
            "items": report
                .items
                .iter()
                .map(|i| json!({
                    "index": i.index,
                    "name": i.name,
                    "type": i.object_type,
                    "outcome": i.outcome.as_str(),
                    "note": i.note,
                    "features": i.features,
                    "seconds": i.seconds,
                    "evaluated_seconds": i.evaluated_seconds,
                    // The steps of its translation (mitcad#2930).
                    "step_seconds": i.step_seconds,
                }))
                .collect::<Vec<_>>(),
        });
        // The features' outcomes by kind, which the corpus test sums
        // (mitcad#2930).
        let replayed_items: Vec<mitcad_sldprt::history::ReplayedItem> = report
            .items
            .iter()
            .map(|i| mitcad_sldprt::history::ReplayedItem {
                name: &i.name,
                object_type: &i.object_type,
                outcome: i.outcome.as_str(),
            })
            .collect();
        value["by_kind"] = mitcad_sldprt::history::outcomes_by_kind(&design, &replayed_items);
        // Kept as it is, whatever it gives (mitcad#7372).
        if preserve {
            value["replayed"] = json!(true);
            value["history_preserved"] = json!(true);
            value["notices"] = mitcad_model::notice::to_json(&report.notices());
            if let Some(fields) = value.as_object_mut() {
                fields.remove("reason");
            }
            return (true, value);
        }
        let without_bodies = sketches_only && std::env::var_os(TEST_LAYOUT_NOT_KEPT).is_none();
        let reason = match not_kept(&report, without_bodies) {
            None => {
                value["replayed"] = json!(true);
                return (true, value);
            }
            Some(reason) => reason,
        };
        // Dropped, not kept for Redo, as is what the replay undid while it
        // tried its items (a sketch's plane and its refused definitions).
        whole_import::take_back(&mut self.0, depth);
        self.0.put_redo_back(redo);
        crate::sldprt_import::trace("the replay undone");
        value["reason"] = json!(reason);
        (false, value)
    }
}
