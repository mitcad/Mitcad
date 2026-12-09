// SPDX-License-Identifier: MIT
//! Linked curves that follow a curve of an earlier sketch (mitcad#3768).
//!
//! A sketch may project curves of another sketch of its component (the
//! shaft's outline of the first sketch drawn again in the second, on the
//! same plane, before any body exists). The file does not name what a
//! linked curve follows (the module documentation of `linked.rs`); where
//! no edge of the replay takes it, the curve is the projection of an
//! earlier sketch's curve when that curve, as the replay solved it,
//! projects exactly onto it, MitCad's projection of a sketch's curve
//! (mitcad#904), so that it follows the earlier sketch's dimensions as in
//! the file. Of several such curves the one that is not itself reference
//! geometry is taken (the original, not another projection of it); where
//! that does not leave one, the curve stays fixed.

use mitcad_model::{Curve3, EntityUid, FeatureDef, FeatureUid, SketchFrame};
use serde_json::{Value, json};

use crate::Importer;
use crate::linked::{Resolved, as_projection};
use crate::sketch::SketchParts;

/// An earlier sketch's curve a linked curve may follow.
struct Candidate {
    /// The definition's projection source, `{"sketch", "curve"}`.
    source: Value,
    /// Its curve in model space.
    curve: Curve3,
    /// Whether the earlier sketch keeps it as reference geometry.
    reference: bool,
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// The curves of the sketches replayed before timeline item `index`
    /// in the item's component, flat sketches only, in model space.
    fn earlier_sketch_curves(&self, index: i64) -> Vec<Candidate> {
        let mut sketches: Vec<(i64, FeatureUid)> = self
            .sketches
            .iter()
            .filter(|(i, _)| **i < index)
            .map(|(i, s)| (*i, s.uid))
            .collect();
        sketches.sort_unstable_by_key(|(i, _)| *i);
        let mut out = Vec::new();
        for (_, uid) in sketches {
            let Some(entry) = self.doc.feature(uid) else {
                continue;
            };
            let FeatureDef::Sketch(def) = &entry.def else {
                continue;
            };
            if entry.component != self.component || entry.suppressed {
                continue;
            }
            let Some(output) = self.doc.sketch_output(uid) else {
                continue;
            };
            if output.developed.is_some() {
                continue;
            }
            for (id, curve) in &output.solved.curves {
                let reference = def
                    .entities
                    .iter()
                    .find(|e| e.id == *id)
                    .is_some_and(|e| e.reference);
                out.push(Candidate {
                    source: json!({"sketch": uid.to_string(), "curve": curve_name(*id)}),
                    curve: mitcad_model::features::path::curve3(&output.frame, curve),
                    reference,
                });
            }
        }
        out
    }

    /// The linked curves of `parts` that no projection of `resolved` takes
    /// and that follow a curve of an earlier sketch (see the module
    /// documentation), added to `resolved` as projections of those curves.
    /// `frame` is the sketch's, `index` its timeline item's.
    pub(crate) fn resolve_sketch_curves(
        &self,
        parts: &mut SketchParts,
        frame: &SketchFrame,
        index: i64,
        resolved: &mut Resolved,
    ) -> usize {
        if parts.linked <= resolved.projections.len() {
            return 0;
        }
        let taken: Vec<String> = resolved
            .projections
            .iter()
            .flat_map(|p| p["entities"].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        let open: Vec<usize> = parts
            .entities
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e["reference"] == true
                    && e["type"].as_str().is_some_and(|t| t != "point")
                    && e["id"]
                        .as_str()
                        .is_some_and(|id| !taken.iter().any(|t| t == id))
            })
            .map(|(i, _)| i)
            .collect();
        if open.is_empty() {
            return 0;
        }
        let candidates = self.earlier_sketch_curves(index);
        let mut made = 0;
        for i in open {
            let found: Vec<(&Candidate, Vec<String>, bool)> = candidates
                .iter()
                .filter_map(|c| {
                    let (refs, swap) =
                        as_projection(&parts.entities, i, std::slice::from_ref(&c.curve), frame)?;
                    Some((c, refs, swap))
                })
                .collect();
            let originals: Vec<&(&Candidate, Vec<String>, bool)> =
                found.iter().filter(|(c, _, _)| !c.reference).collect();
            let chosen = match (originals.as_slice(), found.as_slice()) {
                ([one], _) => Some(*one),
                ([], [one]) => Some(one),
                _ => None,
            };
            if crate::tracing() {
                eprintln!(
                    "import:   linked {} follows {} curves of earlier sketches{}",
                    parts.entities[i]["id"],
                    found.len(),
                    chosen.map_or(": kept fixed".to_owned(), |(c, _, _)| format!(
                        ": {}",
                        c.source
                    ))
                );
            }
            let Some((c, refs, swap)) = chosen else {
                continue;
            };
            if *swap {
                let e = &mut parts.entities[i];
                let (start, end) = (e["start"].clone(), e["end"].clone());
                e["start"] = end;
                e["end"] = start;
            }
            resolved
                .projections
                .push(json!({"source": c.source, "entities": refs}));
            made += 1;
        }
        made
    }
}

/// A sketch curve's id as the definition names it.
fn curve_name(id: EntityUid) -> String {
    format!("c{}", id.0)
}
