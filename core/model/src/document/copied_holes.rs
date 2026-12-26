// SPDX-License-Identifier: MIT
//! How patterns and mirrors built a copy of a hole (mitcad#6723), read back
//! from their definitions and what they kept of the last recompute, so that
//! a callout on the copy writes the copy's own sizes
//! (`core/model-api/src/hole_callouts.rs`). As a pattern makes its copies
//! (`features/pattern.rs`, `adjust_copies_among`), a copy of the hole is
//! one of these:
//!
//! - built again with the values of the parameters the patterns step for it;
//! - built again at its place with its diameters times the factor of a Size
//!   per Step (or of a `scale` about where the features start on their
//!   faces), its depth and extent its own;
//! - the hole as it is, moved, and scaled whole by any other `scale`.
//!
//! A pattern of bodies copies the hole with its body, which moves or scales
//! it whole besides.

use std::collections::BTreeMap;

use mitcad_vec3::{cross, dot, norm, unit};

use super::Document;
use crate::datum::Vec3;
use crate::features::pattern::{rebuilt_factor, repeated, scales_at_contact};
use crate::features::pattern_steps::{set_stepped, stepped_at};
use crate::features::{FeatureDef, PatternObjects};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::parameters::{ParamId, Parameters};
use crate::transform::Transform;

/// How a copy of a hole was built ([`Document::copied_hole`]).
#[derive(Debug, Clone)]
pub struct CopiedHole {
    /// The parameters with the values the copy was built with, where
    /// patterns stepped some of them for it.
    values: Option<Parameters>,
    /// What the diameters were multiplied by when it was built again.
    factor: f64,
    /// Where it was built again: the hole's motion there.
    built: Transform,
    /// What the finished hole was moved, turned or scaled by after that.
    moved: Transform,
}

/// How far a finished copy's lengths may be from round, relative to them.
const ROUND: f64 = 1e-9;

impl CopiedHole {
    /// The parameters the copy was built with; None: the design's.
    pub fn values(&self) -> Option<&Parameters> {
        self.values.as_ref()
    }

    /// What the hole's diameters (a counterbore's, countersink's or
    /// counterdrill's too) and its thread's size were multiplied by when the
    /// copy was built again, its depths kept.
    pub fn factor(&self) -> f64 {
        self.factor
    }

    /// Whether the copy has the hole's own sizes.
    pub fn is_alike(&self) -> bool {
        self.values.is_none() && self.factor == 1.0 && self.moved.is_orthogonal()
    }

    /// What the finished hole's lengths across and along its axis were
    /// multiplied by after it was built (1 and 1 for a hole only moved).
    /// `axis` gives the direction of the original hole's axis, asked only
    /// where the scale is not the same in every direction. None where that
    /// is not known, or where the scale leaves the hole not round.
    pub fn stretch(&self, axis: impl FnOnce() -> Option<Vec3>) -> Option<(f64, f64)> {
        let moved = &self.moved;
        if moved.is_orthogonal() {
            return Some((1.0, 1.0));
        }
        let determinant = moved.determinant().abs();
        if !determinant.is_finite() || determinant <= 0.0 {
            return None;
        }
        let factor = determinant.cbrt();
        if Transform::scale([0.0; 3], [1.0 / factor; 3])
            .after(moved)
            .is_orthogonal()
        {
            return Some((factor, factor));
        }
        let axis = unit(self.built.apply_vector(axis()?))?;
        // Two directions across the axis, and where the three go.
        let least = (0..3).min_by(|a, b| axis[*a].abs().total_cmp(&axis[*b].abs()))?;
        let x = unit(cross(
            axis,
            std::array::from_fn(|i| f64::from(u8::from(i == least))),
        ))?;
        let [a, u, v] = [axis, x, cross(axis, x)].map(|d| moved.apply_vector(d));
        let (along, across) = (norm(a), norm(u));
        let square = |p: Vec3, q: Vec3| dot(p, q).abs() <= ROUND * norm(p) * norm(q);
        let round = square(a, u)
            && square(a, v)
            && square(u, v)
            && (norm(v) - across).abs() <= ROUND * across;
        round.then_some((across, along))
    }
}

impl<K: Kernel> Document<K> {
    /// How the copy of hole feature `hole` was built that `copies` name,
    /// outermost first, each by the pattern or mirror that made it and its
    /// role (`F7:inst1(F5:inst2(F4:hole0.wall))`: F7's `inst1`, F5's
    /// `inst2`). None of them: the hole itself.
    pub fn copied_hole(&self, hole: FeatureUid, copies: &[(FeatureUid, String)]) -> CopiedHole {
        let mut built = Transform::IDENTITY;
        let mut moved = Transform::IDENTITY;
        // Whether every scale of the tool is about where it meets its face,
        // and whether a copier copied the hole with its body.
        let mut contact = true;
        let mut with_body = false;
        // The steps of the copiers inside the last one, added up, and the
        // last one's, which it sets first.
        let mut inner: BTreeMap<ParamId, f64> = BTreeMap::new();
        let mut outer: BTreeMap<ParamId, f64> = BTreeMap::new();
        let params = self.parameters();
        for (copier, role) in copies.iter().rev() {
            let def = self.feature(*copier).map(|entry| &entry.def);
            let element = self.copy_element(*copier, role);
            let step = element.map_or(Transform::IDENTITY, |(_, transform, _)| *transform);
            let of_features = matches!(
                def.and_then(repeated),
                Some((PatternObjects::Features { .. }, _))
            );
            if with_body || !of_features {
                with_body = true;
                moved = step.after(&moved);
                continue;
            }
            built = step.after(&built);
            contact &= step.is_rigid() || def.is_some_and(scales_at_contact);
            for (id, by) in std::mem::take(&mut outer) {
                *inner.entry(id).or_insert(0.0) += by;
            }
            if let (Some(def), Some((index, _, Some(record)))) = (def, element) {
                outer = stepped_at(def, record, index, &|id| params.value(id));
            }
        }
        inner.retain(|_, by| *by != 0.0);

        let mut copy = CopiedHole {
            values: None,
            factor: 1.0,
            built,
            moved,
        };
        // The finished hole moved to its place instead of built there.
        let finished = |copy: &mut CopiedHole| {
            copy.moved = copy.moved.after(&copy.built);
            copy.built = Transform::IDENTITY;
        };
        if !inner.is_empty() || !outer.is_empty() {
            // Built again with its values only where it is not scaled or
            // mirrored, and not one with a cut scope
            // (`HoleDef::placed_tool`).
            let scoped = matches!(
                self.feature(hole).map(|entry| &entry.def),
                Some(FeatureDef::Hole(def)) if def.cut_scope.is_some()
            );
            if built.is_rigid() && !scoped {
                let mut values = params.clone();
                let design = outer.is_empty().then_some(params);
                let set = set_stepped(&mut values, Some(params), &outer)
                    .and_then(|_| set_stepped(&mut values, design, &inner));
                copy.values = set.is_ok().then_some(values);
            } else {
                finished(&mut copy);
            }
        } else if !built.is_orthogonal() {
            match rebuilt_factor(&built).filter(|_| contact) {
                Some(factor) => copy.factor = factor,
                None => finished(&mut copy),
            }
        }
        copy
    }
}
