// SPDX-License-Identifier: MIT
//! Component mirrors (mitcad#3002): a `MirrorComponent` item mirrors
//! occurrences of a component into a new component, which the occurrence
//! tree places once for each of them (the derived-instance item after it
//! places nothing of its own).
//!
//! The new component's bodies are the mirrored component's, reflected: in
//! the new component the item becomes a `derive` of the mirrored
//! component's bodies (linked to them, so they follow it), a `mirror` of
//! those copies about the file's mirror plane as the new component sees it,
//! and a `remove_body` of the copies, which leaves the images. The copies
//! are seen through one mirrored occurrence and the new component through
//! the occurrence of it that the mirror placed for that one: the pair whose
//! new occurrence lies where the mirror plane reflects the mirrored one's
//! origin (in a reported design four parts in a row 13 mm apart, mirrored
//! across a plane 5.9 mm below them: each new occurrence 11.8 mm below
//! its part). The file keeps no state of its own for the item: the new
//! component's bodies are checked against the file's at the end of the
//! import, as the other final bodies are.
//!
//! The decoder's detail (`core/f3d-design`, `build/mirror_component.rs`):
//! `mirrorPlane` (`origin`, `normal`, `xDirection`, cm, in the item's
//! component), `mirroredOccurrences` and `createdComponent` (object ids).

use mitcad_dump::{Detail, TimelineItem};
use mitcad_import_base::geom::mm;
use mitcad_model::assembly::inverse;
use mitcad_model::features::OccurrencePath;
use mitcad_model::{BodyUid, ComponentUid, Transform};
use mitcad_vec3::{dot, norm, scale, sub};
use serde_json::{Map, Value, json};

use crate::{Candidate, Importer, InputProvenance};

/// The note of a component mirror that came in.
pub const MIRRORED: &str = "the mirrored component's bodies, derived into the new component, \
                            mirrored there about the item's plane and the copies taken out";

/// A vector of three numbers in a detail.
fn vec3(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

/// `p` reflected about the plane through `origin` with unit `normal`.
fn reflect(p: [f64; 3], origin: [f64; 3], normal: [f64; 3]) -> [f64; 3] {
    let d = dot(sub(p, origin), normal);
    sub(p, scale(normal, 2.0 * d))
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// Translates the component mirror item `item` at `at` (see the
    /// module); false, saying why in the trace, when it cannot, and the
    /// item takes the usual route (the stored bodies stand in).
    pub(crate) fn mirror_component(&mut self, at: usize, index: i64, item: &TimelineItem) -> bool {
        let name = crate::item_name(item);
        let not = |why: &str| {
            if crate::tracing() {
                eprintln!("import: {name}: not mirrored: {why}");
            }
            false
        };
        if !self.pending.is_empty() {
            return not("items before it are pending");
        }
        let Some(Detail::Other(detail)) = &item.detail else {
            return not("its record was not decoded");
        };
        let (defs, made) = match self.mirror_component_defs(detail) {
            Ok(d) => d,
            Err(e) => return not(&e),
        };
        let depth = self.doc.undo_depth();
        let derive = match self.add_in(&defs[0], Some(&format!("{name} copies")), made) {
            Ok(uid) => uid,
            Err(e) => {
                self.undo_to(depth);
                return not(&format!("the derive failed: {e}"));
            }
        };
        let copies: Vec<String> = self
            .doc
            .component_bodies(made)
            .into_iter()
            .filter(|b| b.feature == derive)
            .map(|b| b.to_string())
            .collect();
        if copies.is_empty() {
            self.undo_to(depth);
            return not("the derive brought no body");
        }
        let mirror = json!({"type": "mirror", "objects": {"type": "bodies", "bodies": copies},
                            "plane": defs[1]["plane"], "combine": false});
        let mirrored = match self.add_in(&mirror, Some(&name), made) {
            Ok(uid) => uid,
            Err(e) => {
                self.undo_to(depth);
                return not(&format!("the mirror failed: {e}"));
            }
        };
        let remove = json!({"type": "remove_body", "bodies": copies});
        let removed = match self.add_in(&remove, Some(&format!("{name} copies out")), made) {
            Ok(uid) => uid,
            Err(e) => {
                self.undo_to(depth);
                return not(&format!("the copies could not be taken out: {e}"));
            }
        };
        let candidate = Candidate {
            note: Some(MIRRORED.to_owned()),
            input_provenance: InputProvenance::Read,
            ..Candidate::new(mirror)
        };
        self.accepted(at, index, &[mirrored, derive, removed], &candidate, None);
        let report = &mut self.report.items[at];
        report.component = Some(self.doc.assembly().name(made));
        true
    }

    /// The `derive` and `mirror` definitions of a component mirror (the
    /// mirror's objects left to fill in) and the new component.
    fn mirror_component_defs(
        &self,
        detail: &Map<String, Value>,
    ) -> Result<(Vec<Value>, ComponentUid), String> {
        let plane = detail
            .get("mirrorPlane")
            .ok_or("the mirror plane was not decoded")?;
        let origin = vec3(plane.get("origin")).ok_or("the mirror plane was not decoded")?;
        let normal = vec3(plane.get("normal")).ok_or("the mirror plane was not decoded")?;
        let x_axis = vec3(plane.get("xDirection"));
        let length = norm(normal);
        if length.is_nan() || length <= 0.5 {
            return Err("the mirror plane has no normal".to_owned());
        }
        let normal = scale(normal, 1.0 / length);
        let origin = origin.map(mm);
        let made = detail
            .get("createdComponent")
            .and_then(Value::as_u64)
            .and_then(|o| self.components.of_object(o))
            .ok_or("its new component is not in the design")?;
        let assembly = self.doc.assembly();
        let sources: Vec<_> = detail
            .get("mirroredOccurrences")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .filter_map(|o| self.components.occurrence(o))
            .collect();
        let source_component = sources
            .first()
            .and_then(|o| assembly.occurrence(*o))
            .map(|o| o.component)
            .ok_or("its mirrored occurrences are not in the design")?;
        if sources.iter().any(|o| {
            assembly
                .occurrence(*o)
                .is_none_or(|o| o.component != source_component)
        }) {
            return Err("it mirrors occurrences of several components".to_owned());
        }
        if source_component == made {
            return Err("its new component is the mirrored one".to_owned());
        }
        // The plane in the design's coordinates: the item's component is
        // where the plane lies.
        let owner = if self.component.is_root() {
            Transform::IDENTITY
        } else {
            let path = assembly
                .paths_to(self.component)
                .into_iter()
                .next()
                .ok_or("its component is not placed")?;
            self.doc.path_transform(&path)
        };
        let world_origin = owner.apply_point(origin);
        let world_normal = owner.apply_vector(normal);
        // The mirrored occurrence and the new one the mirror placed for it.
        let source_paths: Vec<Vec<_>> = assembly
            .paths_to(source_component)
            .into_iter()
            .filter(|p| p.last().is_some_and(|o| sources.contains(o)))
            .collect();
        let target_paths = assembly.paths_to(made);
        let mut best: Option<(f64, &Vec<_>, &Vec<_>)> = None;
        for s in &source_paths {
            let image = reflect(
                self.doc.path_transform(s).translation,
                world_origin,
                world_normal,
            );
            for t in &target_paths {
                let off = norm(sub(self.doc.path_transform(t).translation, image));
                if best.is_none_or(|(d, _, _)| off < d) {
                    best = Some((off, s, t));
                }
            }
        }
        let (_, source, target) =
            best.ok_or("its mirrored occurrences or its new component are not placed")?;
        let to_made = inverse(&self.doc.path_transform(target));
        let plane_origin = to_made.apply_point(world_origin);
        let plane_normal = to_made.apply_vector(world_normal);
        let mut plane = json!({"origin": plane_origin, "normal": plane_normal});
        if let Some(x) = x_axis {
            plane["x_axis"] = json!(to_made.apply_vector(owner.apply_vector(x)));
        }
        let bodies: Vec<BodyUid> = self.doc.component_bodies(source_component);
        if bodies.is_empty() {
            return Err("the mirrored component has no bodies".to_owned());
        }
        let link = json!({"source": OccurrencePath(source.clone()).to_string(),
                          "target": OccurrencePath(target.clone()).to_string()});
        let links: Map<String, Value> = bodies
            .iter()
            .map(|b| (b.to_string(), link.clone()))
            .collect();
        let derive = json!({"type": "derive",
                            "bodies": bodies.iter().map(ToString::to_string).collect::<Vec<_>>(),
                            "links": links});
        Ok((vec![derive, json!({"plane": plane})], made))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirrored_occurrence_origin_lands_where_its_new_occurrence_is() {
        // The reported component mirror: parts 13 mm apart along x, the
        // plane 5.9 mm below them with its normal down; the new occurrences
        // 11.8 mm below the parts.
        let origin = [0.0, 0.0, -5.9];
        let normal = [0.0, 0.0, -1.0];
        for x in [0.0, 13.0, 26.0, 39.0] {
            let image = reflect([x, 0.0, 0.0], origin, normal);
            assert!(norm(sub(image, [x, 0.0, -11.8])) < 1e-12, "{image:?}");
        }
        // A point on the plane stays.
        assert_eq!(reflect([4.0, 2.0, -5.9], origin, normal), [4.0, 2.0, -5.9]);
    }

    #[test]
    fn vectors_of_three_numbers_only() {
        assert_eq!(vec3(Some(&json!([1.0, 2.0, 3.0]))), Some([1.0, 2.0, 3.0]));
        assert_eq!(vec3(Some(&json!([1.0, 2.0]))), None);
        assert_eq!(vec3(Some(&json!(["a", 2.0, 3.0]))), None);
        assert_eq!(vec3(None), None);
    }
}
