// SPDX-License-Identifier: MIT
//! What the names of a coil's faces mean in a design saved before the coil
//! said it (mitcad#7056), settled once, when the design is read.
//!
//! Until MitCad 0.88 a side face of a coil with a square or triangular
//! section was one face, `F2:side0`, and a number after it a piece that a
//! later feature had cut. Since 0.89.0 (mitcad#4461) it is in pieces of a
//! third of a turn, `F2:side0#0`, `F2:side0#1`, …. A coil of a file without
//! `whole_names` can be of either time. The program that saved the file last
//! tells ([`DesignStatistics::last_saved_with`]), and what it tells is kept
//! on the coil, as the next save writes a program of its own:
//!
//! - **Before 0.89:** every name is one of whole faces, and is written as
//!   that, `F2:side0_whole#1`, wherever the file has it
//!   ([`in_whole_faces`]). Names picked from then on have no `_whole`, so
//!   the two never mix.
//! - **0.89 or later:** a name can have been picked with a program of either
//!   time, also in a design saved once, whose features can be copies of an
//!   older design's; what the last program built is what it finds today. The
//!   names stay, and those that hold a number of the coil's side are listed
//!   on the coil as unsure: where they find different faces read the other
//!   way, a warning says so (`features/coil_sides.rs`), and only there.
//! - **Not known:** the same. `mitcad-cli` and the MCP server write no
//!   statistics, and builds of the development branch all call themselves
//!   0.48.0, a version that was released long before the pieces: one that
//!   saved before the day they came is from before them.
//!
//! **A stale stamp.** A design saved by the application before 0.89 and then
//! by `mitcad-cli` 0.89 or later keeps the application's statistics. Where
//! the file has a field that no program before the pieces wrote
//! ([`LATER_FIELDS`]), it is of an unknown time. Where nothing in it tells,
//! its names are read as whole ones, and one that the later program picked
//! can change its face without a word: on a square coil with a notch,
//! `side3#0` picked then was the face of 1198 mm² on one side of the notch,
//! `side3_whole#0` is the one of 595 mm² on the other.
//! It is the price of old designs opening as they were saved.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::DesignStatistics;
use crate::def_json::Place;
use crate::features::in_whole_faces;
use crate::ids::FeatureUid;
use crate::topo::TopoName;

/// The first version (major, minor) whose coils have their faces in pieces.
const PIECES_SINCE: (u64, u64) = (0, 89);
/// The day (UTC) the pieces came to the development branch.
const PIECES_DAY: &str = "2026-12-12";

/// The file's fields that no program before the pieces wrote: one in a file
/// says that a later program saved it, whatever its statistics say. (Complete
/// as it is: programs that write newer fields mark the coils.)
const LATER_FIELDS: [&str; 14] = [
    "design_instructions",
    "display_states",
    "edge_places",
    "feature_appearances",
    "marker_before_entry",
    "mass_overrides",
    "modeled_threads",
    "next_component",
    "next_parameter",
    "nozzle_assignments",
    "simulation",
    "symbols",
    "thousands_separator",
    "timeline_entries",
];

/// The file's fields that hold other designs, with their own ids.
const FOREIGN: [&str; 1] = ["library_sources"];

/// The file's fields that remember what names have found: no references.
const REMEMBERED: [&str; 2] = ["found_edges", "edge_places"];

/// What the names of a file mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Saved {
    /// Whole faces' names.
    Whole,
    /// Either whole faces' or today's.
    Unknown,
}

/// What the names of the file `value` mean, by the program that saved it.
fn saved(value: &Value, statistics: Option<&DesignStatistics>) -> Saved {
    let before = statistics.is_some_and(|s| s.saved_before(PIECES_SINCE, PIECES_DAY));
    if before && LATER_FIELDS.iter().all(|key| value.get(key).is_none()) {
        Saved::Whole
    } else {
        Saved::Unknown
    }
}

fn uid_of(feature: &Value) -> Option<FeatureUid> {
    feature.get("uid")?.as_str()?.parse().ok()
}

fn is_unmarked_coil(feature: &Value) -> bool {
    feature.get("type").and_then(Value::as_str) == Some("coil")
        && feature.get("whole_names").is_none_or(Value::is_null)
}

/// Every string of the value that can be a reference, the keys of its objects
/// too, replaced by what `rename` gives for it: no texts, and no names of
/// another design's geometry ([`Place`]).
fn walk(value: &mut Value, at: Place, rename: &mut dyn FnMut(&str) -> Option<String>) {
    match value {
        Value::String(text) => {
            if let Some(new) = rename(text) {
                *text = new;
            }
        }
        Value::Array(items) => {
            for item in items {
                walk(item, at, rename);
            }
        }
        Value::Object(fields) => {
            let at = at.within(fields);
            let renamed: Vec<(String, String)> = fields
                .keys()
                .filter_map(|key| rename(key).map(|new| (key.clone(), new)))
                .collect();
            for (key, new) in renamed {
                if let Some(item) = fields.remove(&key) {
                    fields.insert(new, item);
                }
            }
            for (key, item) in fields.iter_mut() {
                if let Some(at) = at.field(key, item) {
                    walk(item, at, rename);
                }
            }
        }
        _ => {}
    }
}

/// Whether the name `text` is an edge's with a number among several: the
/// pieces can have changed it (`coil_sides::numbers_changed`).
fn is_numbered_edge(text: &str) -> bool {
    matches!(text.parse(), Ok(TopoName::Edge(edge)) if edge.index.is_some())
}

/// Settles the coils of a design file's object that do not say what the
/// names of their faces mean (module docs), and the names with them.
pub(super) fn settle(value: &mut Value, statistics: Option<&DesignStatistics>) {
    let coils: Vec<FeatureUid> = value
        .get("features")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|feature| is_unmarked_coil(feature))
        .filter_map(uid_of)
        .collect();
    if coils.is_empty() {
        return;
    }
    let saved = saved(value, statistics);
    // The names of each coil's sides to tell about, by the feature that
    // holds them; by the coil itself those outside the features.
    let mut unsure: BTreeMap<FeatureUid, BTreeMap<FeatureUid, BTreeSet<String>>> = BTreeMap::new();
    let mut read = |text: &str, holder: Option<FeatureUid>, remembered: bool| -> Option<String> {
        let coil = coils
            .iter()
            .copied()
            .find(|coil| in_whole_faces(text, &[*coil]).is_some())?;
        let whole = (saved == Saved::Whole)
            .then(|| in_whole_faces(text, &coils))
            .flatten();
        let told = match &whole {
            Some(whole) => is_numbered_edge(whole),
            // (Without a number the pieces' names never had this form: it
            // finds nothing, or what it found as a whole face's.)
            None => text.contains('#'),
        };
        if told && !remembered {
            unsure
                .entry(coil)
                .or_default()
                .entry(holder.unwrap_or(coil))
                .or_default()
                .insert(whole.clone().unwrap_or_else(|| text.to_owned()));
        }
        whole
    };
    if let Some(fields) = value.as_object_mut() {
        for (key, item) in fields.iter_mut() {
            match item {
                _ if FOREIGN.contains(&key.as_str()) => {}
                Value::Array(features) if key == "features" => {
                    for feature in features {
                        let holder = uid_of(feature);
                        walk(feature, Place::default(), &mut |text| {
                            read(text, holder, false)
                        });
                    }
                }
                _ => {
                    let remembered = REMEMBERED.contains(&key.as_str());
                    walk(item, Place::default(), &mut |text| {
                        read(text, None, remembered)
                    });
                }
            }
        }
    }
    let features = value.get_mut("features").and_then(Value::as_array_mut);
    for feature in features.into_iter().flatten() {
        if !is_unmarked_coil(feature) {
            continue;
        }
        let listed: Vec<Value> = uid_of(feature)
            .and_then(|uid| unsure.remove(&uid))
            .into_iter()
            .flatten()
            .map(|(holder, names)| json!({"feature": holder, "names": names}))
            .collect();
        if let Some(coil) = feature.as_object_mut() {
            coil.insert("whole_names".to_owned(), Value::Bool(true));
            if !listed.is_empty() {
                coil.insert("unsure_names".to_owned(), Value::Array(listed));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statistics(created: Option<&str>, last_saved: &str, with: &str) -> DesignStatistics {
        DesignStatistics {
            created: created.map(str::to_owned),
            last_saved: Some(last_saved.to_owned()),
            last_saved_with: Some(with.to_owned()),
            ..DesignStatistics::default()
        }
    }

    /// The version decides, one of a development build with its day. A later
    /// one leaves it open, also for a design it alone saved.
    #[test]
    fn the_program_that_saved_a_design_tells_what_its_names_mean() {
        let day = "2026-12-20T10:00:00Z";
        let before = "2026-12-01T10:00:00Z";
        let file = json!({"features": [], "found_edges": {}});
        for (created, last_saved, with, expected) in [
            (Some(before), day, "MitCad 0.88.0", Saved::Whole),
            (Some(before), day, "MitCad 0.9.3", Saved::Whole),
            (Some(before), before, "MitCad 0.48.0", Saved::Whole),
            (Some(day), day, "MitCad 0.48.0", Saved::Unknown),
            (Some(day), day, "MitCad 0.89.0", Saved::Unknown),
            (Some(day), day, "MitCad 1.2.0", Saved::Unknown),
            (Some(before), day, "MitCad 0.89.0", Saved::Unknown),
            (None, day, "MitCad 0.96.0", Saved::Unknown),
            (Some(day), day, "Another 0.88.0", Saved::Unknown),
            (Some(day), day, "MitCad", Saved::Unknown),
        ] {
            assert_eq!(
                saved(&file, Some(&statistics(created, last_saved, with))),
                expected,
                "{with}, {created:?}, {last_saved}"
            );
        }
        assert_eq!(saved(&file, None), Saved::Unknown);
        let none = DesignStatistics::default();
        assert_eq!(saved(&file, Some(&none)), Saved::Unknown);
    }

    /// A field that came after the pieces says that the stamp of a program
    /// before them is not the last one's.
    #[test]
    fn a_later_field_makes_an_old_stamp_unknown() {
        let old = [
            statistics(None, "2026-12-20T10:00:00Z", "MitCad 0.88.0"),
            statistics(None, "2026-12-01T10:00:00Z", "MitCad 0.48.0"),
        ];
        for stamp in &old {
            for key in LATER_FIELDS {
                let mut file = design();
                assert_eq!(saved(&file, Some(stamp)), Saved::Whole);
                file[key] = json!([]);
                assert_eq!(saved(&file, Some(stamp)), Saved::Unknown, "{key}");
            }
        }
    }

    fn design() -> Value {
        json!({
            "features": [
                {"uid": "F1", "type": "cylinder"},
                {"uid": "F2", "type": "coil", "diameter": "d1"},
                {"uid": "F3", "type": "coil", "whole_names": false},
                {"uid": "F4", "type": "chamfer", "edges": ["E{F2:side0#1|F2:side2#1}",
                    "E{F1:top|F2:side0}#1", "E{F1:top|F2:side0}", "E{F3:side0#1|F3:side2#1}"]}
            ],
            "found_edges": {"F4": ["E{F2:side0#1|F2:side2#1}"]},
            "bodies": [{"uid": "F1.b0", "face_appearances": {"F2:side0#1": "red", "F1:top": "red"}}]
        })
    }

    #[test]
    fn a_design_from_before_the_pieces_gets_whole_names_everywhere() {
        let mut file = design();
        let stamp = statistics(None, "2026-12-20T10:00:00Z", "MitCad 0.88.0");
        settle(&mut file, Some(&stamp));
        assert_eq!(
            file,
            json!({
                "features": [
                    {"uid": "F1", "type": "cylinder"},
                    // (The number of an edge can have changed.)
                    {"uid": "F2", "type": "coil", "diameter": "d1", "whole_names": true,
                     "unsure_names": [
                        {"feature": "F4", "names": ["E{F1:top|F2:side0_whole}#1"]}]},
                    {"uid": "F3", "type": "coil", "whole_names": false},
                    {"uid": "F4", "type": "chamfer", "edges": [
                        "E{F2:side0_whole#1|F2:side2_whole#1}", "E{F1:top|F2:side0_whole}#1",
                        "E{F1:top|F2:side0}", "E{F3:side0#1|F3:side2#1}"]}
                ],
                "found_edges": {"F4": ["E{F2:side0_whole#1|F2:side2_whole#1}"]},
                "bodies": [{"uid": "F1.b0",
                    "face_appearances": {"F2:side0_whole#1": "red", "F1:top": "red"}}]
            })
        );
        // Once: with another program's stamp it stays as it is.
        let settled = file.clone();
        settle(&mut file, None);
        assert_eq!(file, settled);
    }

    #[test]
    fn names_of_an_unknown_time_stay_and_are_listed() {
        let mut file = design();
        settle(&mut file, None);
        let coil = file["features"][1].take();
        assert_eq!(
            coil,
            json!({"uid": "F2", "type": "coil", "diameter": "d1", "whole_names": true,
                "unsure_names": [
                    {"feature": "F2", "names": ["F2:side0#1"]},
                    {"feature": "F4",
                     "names": ["E{F1:top|F2:side0}#1", "E{F2:side0#1|F2:side2#1}"]}]})
        );
        let mut same = design();
        same["features"][1].take();
        assert_eq!(file, same);
    }

    /// Another design's faces whose feature has the coil's number are not the
    /// coil's: those a sketch projects from an assembly's file and a linked
    /// body records, a derived part's and a library part's. Nor are texts.
    #[test]
    fn names_of_other_designs_and_texts_stay_and_are_not_listed() {
        let foreign = json!({
            "features": [
                {"uid": "F2", "type": "coil"},
                {"uid": "F3", "type": "sketch", "plane": "xy", "name": "F2:side0#1",
                 "assembly_projections": [
                    {"assembly": "a.mitcad", "body": "F2.b0", "source": "F2:side0#1"}],
                 "texts": [{"text": "F2:side0#1"}]},
                {"uid": "F4", "type": "base", "bodies": [
                    {"source": {"body": "F2.b0", "faces": [["F2:side0#1"]]}}]},
                {"uid": "F5", "type": "shell", "faces": ["F9:part(F2:side0#1)"]}
            ],
            "library_sources": [{"id": "S1", "build": {"face": "F2:side0#1"}}],
            "comments": [{"text": "F2:side0#1"}]
        });
        let old = statistics(None, "2026-12-20T10:00:00Z", "MitCad 0.88.0");
        for stamp in [Some(&old), None] {
            let mut file = foreign.clone();
            settle(&mut file, stamp);
            let mut expected = foreign.clone();
            expected["features"][0]["whole_names"] = json!(true);
            assert_eq!(file, expected);
            // A projection of the design's own faces is one of the coil's.
            let mut file = foreign.clone();
            file["features"][1]["projections"] = json!([{"source": "F2:side0#1", "entities": []}]);
            settle(&mut file, stamp);
            let source = &file["features"][1]["projections"][0]["source"];
            let unsure = &file["features"][0]["unsure_names"];
            if stamp.is_some() {
                assert_eq!((source, unsure), (&json!("F2:side0_whole#1"), &Value::Null));
            } else {
                let listed = json!([{"feature": "F3", "names": ["F2:side0#1"]}]);
                assert_eq!((source, unsure), (&json!("F2:side0#1"), &listed));
            }
        }
    }
}
