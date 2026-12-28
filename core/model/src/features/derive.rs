// SPDX-License-Identifier: MIT
//! Derive (mitcad#324): copies of bodies of other components as new bodies
//! of the feature's component, linked to them. Each body is read in its own
//! component at the derive's point of the timeline and moved into the
//! derive's coordinates by the placements there (`links`, one
//! [`OccurrenceLink`] per body of another component, as a combine's
//! `tool_links`), so the copies follow when the source bodies change or
//! their occurrences move. The source bodies stay where they are. The
//! copies are bodies `<derive>.b<j>` in the order listed, their faces
//! named `<derive>:inst1(<name>)`.
//!
//! The `.f3d` import brings a design's derived bodies in so: the documents
//! they come from are copied into the design as hidden components, each
//! placed where the derive put its bodies, and the derive copies their
//! bodies from there.
//!
//! With `component` (mitcad#5521) the bodies are that component's, copied
//! as they lie in its own coordinates, whatever places it: a Mirror of
//! components' new mirrored component copies its source's bodies so and
//! reflects them in one of its own origin planes, which the mirror's
//! placement of the new component turns into the mirror image.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::extras::Extras;
use super::mapping::map_params;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::transform::{Instance, Transform};

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeriveDef<P = ParamId> {
    /// The bodies copied, in order.
    pub bodies: Vec<BodyUid>,
    /// Where each body of another component and the derive's component are
    /// seen; a body without a link is one of the derive's own component.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    /// The component every body is copied from, in its own coordinates
    /// (mitcad#5521): no placement moves the copies. Not with `links`.
    /// Not named `component`: a saved feature's `component` is the
    /// component the feature is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_component: Option<ComponentUid>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> DeriveDef<P> {
    pub const TYPE: &'static str = "derive";
    pub const BASE_NAME: &'static str = "Derive";

    pub fn new(bodies: Vec<BodyUid>, links: BTreeMap<BodyUid, OccurrenceLink>) -> Self {
        Self {
            bodies,
            links,
            from_component: None,
            values: PhantomData,
        }
    }

    map_params! {
        DeriveDef {
            bodies: clone,
            links: clone,
            from_component: copy,
            values: phantom,
        }
    }
}

impl FeatureInfo for DeriveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for body in &self.bodies {
            references.body(*body);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.bodies.is_empty() {
            return Err("no bodies selected".to_owned());
        }
        for (i, body) in self.bodies.iter().enumerate() {
            if self.bodies[..i].contains(body) {
                return Err(format!("body {body} is listed more than once"));
            }
            ctx.body(*body)?;
        }
        if let Some(other) = self.links.keys().find(|b| !self.bodies.contains(b)) {
            return Err(format!("body {other} is linked but not derived"));
        }
        if self.from_component.is_some() && !self.links.is_empty() {
            return Err(
                "bodies copied in their component's own coordinates take no links".to_owned(),
            );
        }
        Ok(())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::uses(self.bodies.iter().copied())
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for DeriveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let mut changes = Vec::with_capacity(self.bodies.len());
        let mut places = Vec::with_capacity(self.bodies.len());
        for (j, body) in self.bodies.iter().enumerate() {
            let (shape, transform) = match (self.from_component, self.links.get(body)) {
                // In its component's own coordinates (mitcad#5521).
                (Some(component), _) => (ctx.body_in(component, *body)?, Transform::IDENTITY),
                (None, Some(link)) => {
                    let (component, transform) =
                        ctx.linked(link).map_err(|e| format!("body {body}: {e}"))?;
                    (ctx.body_in(component, *body)?, transform)
                }
                (None, None) => (ctx.body(*body)?, Transform::IDENTITY),
            };
            let instance = Instance::new(ctx.uid, 1);
            let copy = ctx
                .kernel
                .transform_shape(&shape, &transform, Some(instance))
                .map_err(|e| format!("body {body}: {e}"))?;
            changes.push(BodyChange::Set(BodyUid::new(ctx.uid, j as u32), copy));
            places.push(transform);
        }
        if self.links.is_empty() {
            places.clear();
        }
        Ok(FeatureOutput {
            changes,
            // Where the copies are, for what is known of the sources only
            // (a threaded hole's bore, mitcad#7247).
            extras: Extras {
                derived_places: places,
                ..Extras::default()
            },
            ..FeatureOutput::default()
        })
    }
}
