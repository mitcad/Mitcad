// SPDX-License-Identifier: MIT
//! Geometry of other components (mitcad#100). A feature works on its own
//! component's geometry, in that component's coordinates; a sketch's plane
//! and its projections may also be geometry of another component. An
//! [`OccurrenceLink`] says where both components are seen: the occurrence
//! path from the root to the component the geometry is in (`source`) and
//! the one to the sketch's own component (`target`, where the user saw
//! it). The geometry is resolved in its component's coordinates and moved
//! into the sketch's by the placements at the sketch's point of the
//! timeline:
//!
//! `T = placement(target)⁻¹ · placement(source)`
//!
//! so the sketch follows the geometry when either occurrence moves. The
//! occurrences both paths share from the root cancel out, so the transform
//! is taken from the paths below them (mitcad#7018): moving the
//! sub-assembly both are in changes nothing, to the last bit. A
//! target path that no longer ends in the sketch's component (a copy of
//! the component, an occurrence deleted) is replaced by the first path to
//! that component in a depth-first walk. Evaluation records the
//! placements and the other component's bodies it reads, so the recompute
//! cache keys on them like on the feature's own inputs.

use std::collections::BTreeMap;

use crate::assembly::{Assembly, Occurrence, inverse};
use crate::features::joint::OccurrencePath;
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::joints::path_component;
use crate::transform::Transform;

// The link itself is plain data in the base (mitcad#780); what of it
// needs the assembly is here.
pub use mitcad_model_base::occurrence::OccurrenceLink;

/// The link's components and transform, resolved in the assembly.
#[doc(hidden)]
pub trait OccurrenceLinkExt {
    /// The component the geometry is in.
    fn source_component(&self, assembly: &Assembly) -> Result<ComponentUid, String>;

    /// The path `component` (the using feature's) is seen at: the target,
    /// else the first path to it.
    fn target_path(
        &self,
        assembly: &Assembly,
        component: ComponentUid,
    ) -> Result<Vec<OccurrenceUid>, String>;

    /// The transform from the source component's coordinates into those of
    /// `component` (the using feature's), with `placement` giving each
    /// occurrence's placement at that point of the timeline: it is asked of
    /// the occurrences after the part both paths share ([`shared_part`]).
    fn transform(
        &self,
        assembly: &Assembly,
        component: ComponentUid,
        placement: &mut dyn FnMut(OccurrenceUid) -> Transform,
    ) -> Result<Transform, String>;
}

impl OccurrenceLinkExt for OccurrenceLink {
    /// The component the geometry is in.
    fn source_component(&self, assembly: &Assembly) -> Result<ComponentUid, String> {
        path_component(assembly, ComponentUid::ROOT, &self.source.0)
            .map_err(|e| format!("the linked geometry's occurrence: {e}"))
    }

    /// The path `component` (the using feature's) is seen at: the target,
    /// else the first path to it.
    fn target_path(
        &self,
        assembly: &Assembly,
        component: ComponentUid,
    ) -> Result<Vec<OccurrenceUid>, String> {
        first_path(assembly, component, Some(&self.target.0))
    }

    /// The transform from the source component's coordinates into those of
    /// `component` (the using feature's), with `placement` giving each
    /// occurrence's placement at that point of the timeline.
    fn transform(
        &self,
        assembly: &Assembly,
        component: ComponentUid,
        placement: &mut dyn FnMut(OccurrenceUid) -> Transform,
    ) -> Result<Transform, String> {
        let target = self.target_path(assembly, component)?;
        let along = |path: &[OccurrenceUid],
                     placement: &mut dyn FnMut(OccurrenceUid) -> Transform| {
            path.iter()
                .fold(Transform::IDENTITY, |t, o| t.after(&placement(*o)))
        };
        let shared = shared_part(&self.source.0, &target);
        let source = along(&self.source.0[shared..], &mut *placement);
        Ok(inverse(&along(&target[shared..], &mut *placement)).after(&source))
    }
}

/// How many occurrences two paths from the root share from their start:
/// their placements cancel out of how the ends of the paths lie against
/// each other.
pub(crate) fn shared_part(a: &[OccurrenceUid], b: &[OccurrenceUid]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

/// Whether how the ends of two paths from the root lie against each other
/// depends on where the occurrence `uid` is placed (mitcad#6688): it is on
/// one of them after the part both share, which cancels out.
pub(crate) fn apart(a: &[OccurrenceUid], b: &[OccurrenceUid], uid: OccurrenceUid) -> bool {
    let shared = shared_part(a, b);
    a[shared..].contains(&uid) || b[shared..].contains(&uid)
}

/// A link's transform (as [`OccurrenceLinkExt::transform`] with the
/// `target` path it resolves to) with the occurrences inside flexible
/// occurrences where `inside` places them (mitcad#1805; `inside(prefix,
/// o)`, `joints::flexed_step` or a recorded read of it), as the design
/// shows them: only after the part of the two paths both share, so that a
/// feature of a component inside a flexible occurrence sees its
/// component's own placements, as the component's other occurrences do.
/// None when no step of either path is inside one (the plain transform
/// then).
pub(crate) fn flexed_transform(
    source: &[OccurrenceUid],
    target: &[OccurrenceUid],
    placement: &mut dyn FnMut(OccurrenceUid) -> Transform,
    inside: &mut dyn FnMut(&[OccurrenceUid], OccurrenceUid) -> Option<Transform>,
) -> Option<Transform> {
    let shared = shared_part(source, target);
    if source.len() <= shared + 1 && target.len() <= shared + 1 {
        return None;
    }
    let mut flexed = false;
    let mut along = |path: &[OccurrenceUid]| {
        let mut t = Transform::IDENTITY;
        for (i, o) in path.iter().enumerate().skip(shared) {
            let placed = if i > shared {
                inside(&path[shared..i], *o)
            } else {
                None
            };
            flexed |= placed.is_some();
            t = t.after(&placed.unwrap_or_else(|| placement(*o)));
        }
        t
    };
    let source_at = along(source);
    let target_at = along(target);
    flexed.then(|| inverse(&target_at).after(&source_at))
}

/// A link's transform as the sketches see it: [`OccurrenceLinkExt::transform`],
/// or [`flexed_transform`] when a step of either path is inside a flexible
/// occurrence (mitcad#1805), whose placements `flexed` gives.
pub(crate) fn seen_transform(
    link: &OccurrenceLink,
    assembly: &Assembly,
    component: ComponentUid,
    placement: &mut dyn FnMut(OccurrenceUid) -> Transform,
    flexed: &crate::joints::Flexed,
) -> Result<Transform, String> {
    let plain = link.transform(assembly, component, &mut *placement)?;
    let target = link.target_path(assembly, component)?;
    Ok(flexed_transform(
        &link.source.0,
        &target,
        &mut *placement,
        &mut |prefix, o| crate::joints::flexed_step(flexed, prefix, o),
    )
    .unwrap_or(plain))
}

/// `given` when it leads from the root to `component`, else the first path
/// to it in a depth-first walk of the occurrence tree (where the
/// application shows the component's sketches). Fails for a component
/// placed nowhere.
#[doc(hidden)]
pub fn first_path(
    assembly: &Assembly,
    component: ComponentUid,
    given: Option<&[OccurrenceUid]>,
) -> Result<Vec<OccurrenceUid>, String> {
    if let Some(given) = given
        && path_component(assembly, ComponentUid::ROOT, given) == Ok(component)
    {
        return Ok(given.to_vec());
    }
    fn walk(
        ended: &crate::ended_placements::EndedPlacements,
        children: &BTreeMap<ComponentUid, Vec<&Occurrence>>,
        parent: ComponentUid,
        component: ComponentUid,
        path: &mut Vec<OccurrenceUid>,
    ) -> bool {
        if parent == component {
            return true;
        }
        if path.len() >= 64 {
            return false;
        }
        for o in children.get(&parent).into_iter().flatten() {
            if path.contains(&o.uid) {
                continue;
            }
            path.push(o.uid);
            if !ended.ends_at(path) && walk(ended, children, o.component, component, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    // Every component's occurrences at once (mitcad#3721: a search of the
    // whole list for each occurrence walked through).
    let children = assembly.children_by_parent();
    let mut path = Vec::new();
    let ended = assembly.ended();
    if walk(ended, &children, ComponentUid::ROOT, component, &mut path) {
        Ok(path)
    } else {
        Err(format!(
            "{} is not placed in the design",
            assembly.name(component)
        ))
    }
}

/// The link for geometry picked at occurrence path `source` (from the
/// root) for a feature of `component` seen at `target` (the first path to
/// it when None or not leading there). None when the geometry is in the
/// feature's own component, whose coordinates need no link.
#[doc(hidden)]
pub fn link_for(
    assembly: &Assembly,
    component: ComponentUid,
    source: &[OccurrenceUid],
    target: Option<&[OccurrenceUid]>,
) -> Result<Option<OccurrenceLink>, String> {
    let at = path_component(assembly, ComponentUid::ROOT, source)
        .map_err(|e| format!("occurrence path {}: {e}", OccurrencePath(source.to_vec())))?;
    if at == component {
        return Ok(None);
    }
    Ok(Some(OccurrenceLink {
        source: OccurrencePath(source.to_vec()),
        target: OccurrencePath(first_path(assembly, component, target)?),
        position: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Root with A:1 (O1) and B:1 (O2) side by side, and C:1 (O3) in A.
    fn assembly() -> (Assembly, [ComponentUid; 3]) {
        let mut a = Assembly::default();
        let ca = a.create(Some("A"), None);
        let cb = a.create(Some("B"), None);
        let cc = a.create(Some("C"), None);
        a.place(
            ca,
            ComponentUid::ROOT,
            Transform::translation([10.0, 0.0, 0.0]),
        );
        a.place(
            cb,
            ComponentUid::ROOT,
            Transform::translation([0.0, 20.0, 0.0]),
        );
        a.place(cc, ca, Transform::translation([0.0, 0.0, 5.0]));
        (a, [ca, cb, cc])
    }

    #[test]
    fn a_link_moves_geometry_between_sibling_components() {
        let (assembly, [_, b, _]) = assembly();
        let link = link_for(&assembly, b, &[OccurrenceUid(1), OccurrenceUid(3)], None)
            .unwrap()
            .expect("another component");
        assert_eq!(link.target.0, vec![OccurrenceUid(2)]);
        let mut placement = |o: OccurrenceUid| {
            assembly
                .occurrence(o)
                .map_or(Transform::IDENTITY, |o| o.transform)
        };
        let t = link.transform(&assembly, b, &mut placement).unwrap();
        // C's origin is at (10, 0, 5) in the design, (10, -20, 5) in B.
        assert_eq!(t.apply_point([0.0; 3]), [10.0, -20.0, 5.0]);
    }

    #[test]
    fn the_own_component_needs_no_link_and_a_stale_target_falls_back() {
        let (assembly, [a, b, _]) = assembly();
        assert_eq!(link_for(&assembly, a, &[OccurrenceUid(1)], None), Ok(None));
        // A target that does not lead to B: B's first path instead.
        let link = link_for(&assembly, b, &[], Some(&[OccurrenceUid(1)]))
            .unwrap()
            .unwrap();
        assert_eq!(link.target.0, vec![OccurrenceUid(2)]);
        assert!(link_for(&assembly, b, &[OccurrenceUid(9)], None).is_err());
    }

    /// Two components inside one sub-assembly: where that is placed is
    /// neither asked for nor told in the transform's last bits (mitcad#7018).
    #[test]
    fn the_part_both_paths_share_is_left_out() {
        let mut a = Assembly::default();
        let outer = a.create(Some("Outer"), None);
        let first = a.create(Some("First"), None);
        let second = a.create(Some("Second"), None);
        let whole = a.place(outer, ComponentUid::ROOT, Transform::IDENTITY);
        let one = a.place(first, outer, Transform::translation([0.1, 0.2, 0.3]));
        let two = a.place(second, outer, Transform::translation([7.7, 0.0, 0.0]));
        let link = link_for(&a, second, &[whole, one], None)
            .unwrap()
            .expect("another component");
        let mut asked = Vec::new();
        let mut placement = |o: OccurrenceUid| {
            asked.push(o);
            a.occurrence(o).map_or(Transform::IDENTITY, |o| o.transform)
        };
        let t = link.transform(&a, second, &mut placement).unwrap();
        assert_eq!(t.translation, [0.1 - 7.7, 0.2, 0.3]);
        assert_eq!(asked, vec![one, two]);
    }
}
