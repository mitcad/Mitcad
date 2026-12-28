// SPDX-License-Identifier: MIT
//! The parts of a Mortise and Tenon or a Wood Joint placed in components
//! of their own (mitcad#2825): timber members that Build placed as
//! occurrences side by side, each member a component placed once.
//!
//! A part is named by its body and, when it is not a body of the joint's
//! own component, by the occurrence path from the joint's component to the
//! part's (`body_occurrence`, `other_occurrence`; `mortise_occurrence` of
//! a Mortise and Tenon). The joint reads the part's body in its component
//! and moves it into the joint's coordinates by the placements on the path
//! at the joint's point of the timeline, so both parts meet as the design
//! shows them. What the joint makes of a part (its tenon or end grown, its
//! housing, groove or mortise cut, the pieces a cut splits off it) is moved
//! back into the part's coordinates and stays in the part's component,
//! under the part's ids, as an assembly cut of a component placed once
//! changes it (`extrude_scope`); the loose pieces of a joint are bodies of
//! the joint's component. The members keep their components and
//! placements.
//!
//! A part's component, and every component on its path, must be placed
//! once and not be linked: the joint changes the component's definition,
//! which every placement of it would show.

use std::collections::BTreeMap;

use super::super::{BodyChange, EvalContext, OccurrencePath};
use crate::assembly::inverse;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// The refusal of a part in a component placed more than once.
pub(crate) const SHARED: &str = "a part of the joint is in a component placed more than once, and \
                                 the joint would change every placement of it";

/// The refusal of a part in a linked component.
pub(crate) const LINKED: &str =
    "a part of the joint is in a linked component, which this design cannot change";

/// The refusal of a path that no longer leads to the part.
pub(crate) const GONE: &str =
    "a part of the joint is no longer placed where it was picked; pick it again";

/// A part of the joint: its body as the joint sees it.
pub(crate) struct Part<S> {
    pub uid: BodyUid,
    /// In the joint's coordinates.
    pub shape: S,
    /// The part's component and the map from the joint's coordinates into
    /// that component's; none for a body of the joint's own component.
    home: Option<(ComponentUid, Transform)>,
}

/// The body `uid` of the joint's component (an empty `path`) or of the
/// component the occurrence path `path` from the joint's component places,
/// in the joint's coordinates. A mesh body is refused.
pub(crate) fn part<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: BodyUid,
    path: &OccurrencePath,
) -> Result<Part<K::Shape>, String> {
    if path.is_empty() {
        let shape = ctx.surface_body(uid)?;
        return Ok(Part {
            uid,
            shape,
            home: None,
        });
    }
    // Whether the part's component is placed once and not linked depends
    // on the assembly's structure, which the placements and the body read
    // do not show: an occurrence placed since, or a link, makes the cached
    // result stale (as an Envelope's source, mitcad#1321).
    ctx.reads.push(crate::recompute::Read::Structure(
        super::super::extrude_scope::structure_key(&ctx.env),
    ));
    let assembly = ctx.env.assembly;
    let component = crate::joints::path_component(assembly, ctx.component(), &path.0)
        .map_err(|_| GONE.to_owned())?;
    let mut placement = Transform::IDENTITY;
    for uid in &path.0 {
        let Some(occurrence) = assembly.occurrence(*uid) else {
            return Err(GONE.to_owned());
        };
        let placed = occurrence.component;
        if assembly.component(placed).is_some_and(|c| c.link.is_some())
            || assembly.linked_in(placed).is_some()
        {
            return Err(LINKED.to_owned());
        }
        if assembly.occurrences_of(placed).nth(1).is_some() {
            return Err(SHARED.to_owned());
        }
        placement = placement.after(&ctx.placement(*uid));
    }
    let local = ctx.body_in(component, uid)?;
    ctx.require_surfaces(uid, &local)?;
    let shape = ctx
        .kernel
        .transform_shape(&local, &placement, None)
        .map_err(|e| e.to_string())?;
    Ok(Part {
        uid,
        shape,
        home: Some((component, inverse(&placement))),
    })
}

impl<S> Part<S> {
    /// The changes the joint made to this part (`apply_tool`'s, in the
    /// joint's coordinates) as the part's component holds them: each body
    /// set, the part's own and the pieces split off it, moved back into
    /// the component's coordinates and owned by it (`owners`). A part of
    /// the joint's own component keeps them as they are.
    pub(crate) fn settle<K: Kernel<Shape = S>>(
        &self,
        kernel: &K,
        changes: Vec<BodyChange<S>>,
        owners: &mut BTreeMap<BodyUid, ComponentUid>,
    ) -> Result<Vec<BodyChange<S>>, String> {
        let Some((component, back)) = &self.home else {
            return Ok(changes);
        };
        changes
            .into_iter()
            .map(|change| match change {
                BodyChange::Set(uid, shape) => {
                    owners.insert(uid, *component);
                    kernel
                        .transform_shape(&shape, back, None)
                        .map(|moved| BodyChange::Set(uid, moved))
                        .map_err(|e| e.to_string())
                }
                removed @ BodyChange::Remove(_) => Ok(removed),
            })
            .collect()
    }
}
