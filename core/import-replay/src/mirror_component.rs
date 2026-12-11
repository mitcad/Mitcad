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
//! **A mirrored assembly (mitcad#4256).** Where the mirrored component
//! holds occurrences of its own (a bearing assembly inserted from another
//! document: its ring, balls, retainer, seals and set screws in a
//! sub-assembly, its housing beside it), the new component holds a mirrored
//! component for each of them, placed as their images: the file names the
//! new top component only, and the occurrence tree places the others in it.
//! The two trees are walked together from the pair of top occurrences: the
//! occurrences of a mirrored component and of its new one pair where the
//! plane reflects the mirrored one's origin onto the new one's (the first
//! in order where several do, as the parts of a sub-assembly placed at its
//! origin), and each new component whose mirrored one has bodies gets the
//! three features above, its copies seen through the paired paths. The
//! mirrored occurrences may be of several of MitCad's components where
//! they are copies of one component of the file (the copies the import
//! makes of another document's component for occurrences arranged
//! differently inside, `Document::give_occurrence_own_component`); each
//! of them must then have an image among the new component's occurrences.
//!
//! The decoder's detail (`core/f3d-design`, `build/mirror_component.rs`):
//! `mirrorPlane` (`origin`, `normal`, `xDirection`, cm, in the item's
//! component), `mirroredOccurrences` and `createdComponent` (object ids).

use mitcad_dump::{Detail, TimelineItem};
use mitcad_import_base::geom::mm;
use mitcad_model::assembly::inverse;
use mitcad_model::features::OccurrencePath;
use mitcad_model::{BodyUid, ComponentUid, OccurrenceUid, Transform};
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

/// For each of the new occurrences' origins `images` (in order), the index
/// of the mirrored occurrence whose reflected origin (`reflected`) lies
/// within `tolerance` of it: the first in order not taken yet, as the parts
/// of a sub-assembly placed at its origin all reflect onto the new ones'.
/// None when the counts differ or one has no such partner.
fn pair_by_origin(
    images: &[[f64; 3]],
    reflected: &[[f64; 3]],
    tolerance: f64,
) -> Option<Vec<usize>> {
    if images.len() != reflected.len() {
        return None;
    }
    let mut taken = vec![false; reflected.len()];
    images
        .iter()
        .map(|image| {
            let k = (0..reflected.len())
                .find(|&k| !taken[k] && norm(sub(reflected[k], *image)) <= tolerance)?;
            taken[k] = true;
            Some(k)
        })
        .collect()
}

/// A new component that gets mirrored bodies: the `derive` of its
/// mirrored component's bodies and the mirror plane as it sees it.
struct Mirrored {
    made: ComponentUid,
    derive: Value,
    plane: Value,
}

/// What the walk of the two trees found (see the module).
struct Walk {
    /// The world plane: origin and unit normal.
    origin: [f64; 3],
    normal: [f64; 3],
    /// Each new component and the mirrored component it is the image of,
    /// with the paths that pair them (the first pair met).
    pairs: Vec<(
        ComponentUid,
        ComponentUid,
        Vec<OccurrenceUid>,
        Vec<OccurrenceUid>,
    )>,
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
        let (mirrored, made) = match self.mirror_component_defs(detail) {
            Ok(d) => d,
            Err(e) => return not(&e),
        };
        let depth = self.doc.undo_depth();
        let mut features = Vec::new();
        let mut first = None;
        for m in &mirrored {
            let derive = match self.add_in(&m.derive, Some(&format!("{name} copies")), m.made) {
                Ok(uid) => uid,
                Err(e) => {
                    self.undo_to(depth);
                    return not(&format!("the derive failed: {e}"));
                }
            };
            let copies: Vec<String> = self
                .doc
                .component_bodies(m.made)
                .into_iter()
                .filter(|b| b.feature == derive)
                .map(|b| b.to_string())
                .collect();
            if copies.is_empty() {
                self.undo_to(depth);
                return not("the derive brought no body");
            }
            let mirror = json!({"type": "mirror", "objects": {"type": "bodies", "bodies": copies},
                                "plane": m.plane, "combine": false});
            let image = match self.add_in(&mirror, Some(&name), m.made) {
                Ok(uid) => uid,
                Err(e) => {
                    self.undo_to(depth);
                    return not(&format!("the mirror failed: {e}"));
                }
            };
            let remove = json!({"type": "remove_body", "bodies": copies});
            let removed = match self.add_in(&remove, Some(&format!("{name} copies out")), m.made) {
                Ok(uid) => uid,
                Err(e) => {
                    self.undo_to(depth);
                    return not(&format!("the copies could not be taken out: {e}"));
                }
            };
            if first.is_none() {
                first = Some(mirror);
            }
            features.extend([image, derive, removed]);
        }
        let Some(mirror) = first else {
            return not("the mirrored component has no bodies");
        };
        let candidate = Candidate {
            note: Some(MIRRORED.to_owned()),
            input_provenance: InputProvenance::Read,
            ..Candidate::new(mirror)
        };
        self.accepted(at, index, &features, &candidate, None);
        let report = &mut self.report.items[at];
        report.component = Some(self.doc.assembly().name(made));
        true
    }

    /// The `derive` and the plane of each new component that gets mirrored
    /// bodies, and the new (top) component.
    fn mirror_component_defs(
        &self,
        detail: &Map<String, Value>,
    ) -> Result<(Vec<Mirrored>, ComponentUid), String> {
        let walk = self.mirror_component_walk(detail)?;
        let made = walk.pairs.first().map(|p| p.0).ok_or("nothing to mirror")?;
        let x_axis = detail
            .get("mirrorPlane")
            .and_then(|p| vec3(p.get("xDirection")));
        let owner = self.mirror_owner()?;
        let mut mirrored = Vec::new();
        for (target_component, source_component, source, target) in &walk.pairs {
            let bodies: Vec<BodyUid> = self.doc.component_bodies(*source_component);
            if bodies.is_empty() {
                continue;
            }
            let to_made = inverse(&self.doc.path_transform(target));
            let plane_origin = to_made.apply_point(walk.origin);
            let plane_normal = to_made.apply_vector(walk.normal);
            let mut plane = json!({"origin": plane_origin, "normal": plane_normal});
            if let Some(x) = x_axis {
                plane["x_axis"] = json!(to_made.apply_vector(owner.apply_vector(x)));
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
            mirrored.push(Mirrored {
                made: *target_component,
                derive,
                plane,
            });
        }
        if mirrored.is_empty() {
            return Err("the mirrored component has no bodies".to_owned());
        }
        Ok((mirrored, made))
    }

    /// The transform of the item's component into the design's
    /// coordinates: the mirror plane lies in that component.
    fn mirror_owner(&self) -> Result<Transform, String> {
        if self.component.is_root() {
            return Ok(Transform::IDENTITY);
        }
        let path = self
            .doc
            .assembly()
            .paths_to(self.component)
            .into_iter()
            .next()
            .ok_or("its component is not placed")?;
        Ok(self.doc.path_transform(&path))
    }

    /// The mirror plane in the design's coordinates and the new components
    /// paired with the mirrored ones (see the module).
    fn mirror_component_walk(&self, detail: &Map<String, Value>) -> Result<Walk, String> {
        let plane = detail
            .get("mirrorPlane")
            .ok_or("the mirror plane was not decoded")?;
        let origin = vec3(plane.get("origin")).ok_or("the mirror plane was not decoded")?;
        let normal = vec3(plane.get("normal")).ok_or("the mirror plane was not decoded")?;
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
        let sources: Vec<OccurrenceUid> = detail
            .get("mirroredOccurrences")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .filter_map(|o| self.components.occurrence(o))
            .collect();
        let mut source_components: Vec<ComponentUid> = Vec::new();
        for o in &sources {
            let c = assembly
                .occurrence(*o)
                .map(|o| o.component)
                .ok_or("its mirrored occurrences are not in the design")?;
            if !source_components.contains(&c) {
                source_components.push(c);
            }
        }
        if source_components.is_empty() {
            return Err("its mirrored occurrences are not in the design".to_owned());
        }
        if source_components.contains(&made) {
            return Err("its new component is the mirrored one".to_owned());
        }
        let owner = self.mirror_owner()?;
        let world_origin = owner.apply_point(origin);
        let world_normal = owner.apply_vector(normal);
        let tolerance = crate::refs::geometric_tolerance().max(1e-4);
        let at = |path: &[OccurrenceUid]| self.doc.path_transform(path).translation;
        let image = |path: &[OccurrenceUid]| reflect(at(path), world_origin, world_normal);
        // The mirrored occurrences and the new ones the mirror placed for
        // them: the pair whose new occurrence lies nearest where the plane
        // reflects the mirrored one's origin.
        let source_paths: Vec<Vec<OccurrenceUid>> = source_components
            .iter()
            .flat_map(|c| assembly.paths_to(*c))
            .filter(|p| p.last().is_some_and(|o| sources.contains(o)))
            .collect();
        let target_paths = assembly.paths_to(made);
        let nearest = |s: &Vec<OccurrenceUid>| {
            let image = image(s);
            target_paths
                .iter()
                .map(|t| (norm(sub(at(t), image)), t))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        // Occurrences of several of MitCad's components: copies of one
        // component of the file, each with an image among the new
        // component's occurrences.
        if source_components.len() > 1
            && source_paths
                .iter()
                .any(|s| nearest(s).is_none_or(|(d, _)| d > tolerance))
        {
            return Err("it mirrors occurrences of several components".to_owned());
        }
        let mut best: Option<(f64, &Vec<OccurrenceUid>, &Vec<OccurrenceUid>)> = None;
        for s in &source_paths {
            if let Some((off, t)) = nearest(s)
                && best.is_none_or(|(d, _, _)| off < d)
            {
                best = Some((off, s, t));
            }
        }
        let (_, source, target) =
            best.ok_or("its mirrored occurrences or its new component are not placed")?;
        let mut walk = Walk {
            origin: world_origin,
            normal: world_normal,
            pairs: Vec::new(),
        };
        self.pair_subtrees(source.clone(), target.clone(), tolerance, &mut walk)?;
        if crate::tracing() {
            for (t, s, sp, tp) in &walk.pairs {
                eprintln!(
                    "import: component mirror: {} ({}) is the image of {} ({}), {} bodies",
                    assembly.name(*t),
                    assembly.path_name(tp),
                    assembly.name(*s),
                    assembly.path_name(sp),
                    self.doc.component_bodies(*s).len()
                );
            }
        }
        Ok(walk)
    }

    /// Pairs the new component at the end of `target` with the mirrored
    /// one at the end of `source`, then their occurrences by where the
    /// plane reflects the mirrored ones' origins (see the module).
    fn pair_subtrees(
        &self,
        source: Vec<OccurrenceUid>,
        target: Vec<OccurrenceUid>,
        tolerance: f64,
        walk: &mut Walk,
    ) -> Result<(), String> {
        let assembly = self.doc.assembly();
        let component = |path: &[OccurrenceUid]| {
            path.last()
                .and_then(|o| assembly.occurrence(*o))
                .map(|o| o.component)
        };
        let (Some(s), Some(t)) = (component(&source), component(&target)) else {
            return Err("its mirrored occurrences or its new component are not placed".to_owned());
        };
        if s == t {
            return Err("its new component is the mirrored one".to_owned());
        }
        if let Some(pair) = walk.pairs.iter().find(|p| p.0 == t) {
            // Placed more than once (set screws of a bearing): the first
            // pair stands; another mirrored component there is no image.
            return if pair.1 == s {
                Ok(())
            } else {
                Err("a component of its new one is the image of several mirrored ones".to_owned())
            };
        }
        walk.pairs.push((t, s, source.clone(), target.clone()));
        let children = |c: ComponentUid, above: &[OccurrenceUid]| -> Vec<Vec<OccurrenceUid>> {
            assembly
                .children(c)
                .map(|o| {
                    let mut p = above.to_vec();
                    p.push(o.uid);
                    p
                })
                .collect()
        };
        let mirrored = children(s, &source);
        let new = children(t, &target);
        if mirrored.is_empty() && new.is_empty() {
            return Ok(());
        }
        let reflected: Vec<[f64; 3]> = mirrored
            .iter()
            .map(|p| {
                reflect(
                    self.doc.path_transform(p).translation,
                    walk.origin,
                    walk.normal,
                )
            })
            .collect();
        let images: Vec<[f64; 3]> = new
            .iter()
            .map(|p| self.doc.path_transform(p).translation)
            .collect();
        let pairs = pair_by_origin(&images, &reflected, tolerance).ok_or_else(|| {
            format!(
                "the occurrences in {} are not where the plane reflects those in {}",
                assembly.name(t),
                assembly.name(s)
            )
        })?;
        for (k, m) in pairs.into_iter().enumerate() {
            self.pair_subtrees(mirrored[m].clone(), new[k].clone(), tolerance, walk)?;
        }
        Ok(())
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

    /// mitcad#4256: a bearing assembly mirrored across a plane 500 mm above
    /// it. Inside its sub-assembly four parts sit at the origin and two set
    /// screws beside it; the new sub-assembly's occurrences, in the same
    /// order, are their images (the screws' origins mirrored, 3.58 mm
    /// below the plane of the sub-assembly's origin instead of above).
    #[test]
    fn a_mirrored_assembly_s_occurrences_pair_by_their_reflected_origins() {
        let origin = [0.0, 0.0, 500.0];
        let normal = [0.0, 0.0, 1.0];
        let base = [142.64, 0.0, 3.85];
        let image_base = [142.64, 0.0, 996.15];
        let at = |b: [f64; 3], d: [f64; 3]| [b[0] + d[0], b[1] + d[1], b[2] + d[2]];
        let mirrored: Vec<[f64; 3]> = [
            [0.0; 3],
            [0.0; 3],
            [0.0; 3],
            [0.0; 3],
            [-3.577, 6.125, -3.577],
            [5.248, 6.0, 0.0],
        ]
        .iter()
        .map(|d| reflect(at(base, *d), origin, normal))
        .collect();
        let new: Vec<[f64; 3]> = [
            [0.0; 3],
            [0.0; 3],
            [0.0; 3],
            [0.0; 3],
            [-3.577, 6.125, 3.577],
            [5.248, 6.0, 0.0],
        ]
        .iter()
        .map(|d| at(image_base, *d))
        .collect();
        // In order, the parts at the origin each with the next one.
        assert_eq!(
            pair_by_origin(&new, &mirrored, 0.01),
            Some(vec![0, 1, 2, 3, 4, 5])
        );
        // The screws listed the other way round in the new sub-assembly
        // still pair with their own images.
        let swapped = vec![new[0], new[1], new[2], new[3], new[5], new[4]];
        assert_eq!(
            pair_by_origin(&swapped, &mirrored, 0.01),
            Some(vec![0, 1, 2, 3, 5, 4])
        );
        // A screw 0.1 mm off its image, or one occurrence fewer, pairs
        // nothing.
        let mut off = new.clone();
        off[4][0] += 0.1;
        assert_eq!(pair_by_origin(&off, &mirrored, 0.01), None);
        assert_eq!(pair_by_origin(&new[..5], &mirrored, 0.01), None);
    }
}
