// SPDX-License-Identifier: MIT
//! Why material an Extrude joined to a sheet body keeps the body from
//! staying sheet metal, in words (mitcad#3117, GitHub #1057). Added
//! material stays sheet where it lies in the plane of a flat panel, goes
//! through the sheet's thickness with sides square to it, and touches that
//! panel's material ([`super::derive`]). Where the adapter cannot re-derive
//! such a Join, the material the Extrude added (the result less the body
//! before it) is measured against the planes of the sheet's flat panels:
//! outside the thickness (extruded away from the face it was drawn on),
//! thinner or thicker than the sheet, sides not square to it, in no
//! panel's plane, or in one but touching no panel there. The Extrude's
//! preview gives it as a remark before the user accepts the result, and
//! the sheet's invalid state keeps it as its reason.

use super::*;
use crate::datum::SurfaceGeometry;
use crate::kernel::BooleanOp;

/// What keeps added material from being the sheet's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Misfit {
    /// It lies in a flat panel's plane, through the thickness, but touches
    /// no panel's material there.
    TouchesNoPanel,
    /// Its sides are not square to the sheet (a tapered extrusion).
    Slanted,
    /// Between the sheet's two surfaces, but not from one to the other.
    Thinner,
    /// Thicker than the sheet, across one of its surfaces or both.
    Thicker,
    /// Outside the sheet's two surfaces: extruded away from the face it was
    /// drawn on.
    Outside,
    /// In the plane of no flat face of the sheet.
    NotFlat,
}

impl Misfit {
    /// The reason the sheet keeps (after the adapter's `NOT_DERIVED`).
    pub(super) fn reason(self) -> &'static str {
        match self {
            Misfit::TouchesNoPanel => {
                "the added material touches no flat face of the sheet in its plane"
            }
            Misfit::Slanted => "the added material's sides are not square to the sheet",
            Misfit::Thinner => "the added material does not go through the sheet's whole thickness",
            Misfit::Thicker => "the added material is thicker than the sheet",
            Misfit::Outside => "the added material lies outside the sheet's thickness",
            Misfit::NotFlat => {
                "the added material does not lie in the plane of a flat face of the sheet"
            }
        }
    }

    /// The Extrude's remark: what happens, why, and what keeps it sheet.
    pub(super) fn remark(self) -> &'static str {
        match self {
            Misfit::TouchesNoPanel => {
                "This body stops being sheet metal: the added material touches no flat face of \
                 the sheet in its plane. Draw it so that it meets the sheet's edge, or add it with \
                 Face or Extend."
            }
            Misfit::Slanted => {
                "This body stops being sheet metal: the added material's sides are not square to \
                 the sheet. Extrude it straight, without a taper, or add it with Face or Extend."
            }
            Misfit::Thinner => {
                "This body stops being sheet metal: the added material does not go through the \
                 sheet's whole thickness. Extrude it by the sheet's thickness, or add it with Face \
                 or Extend."
            }
            Misfit::Thicker => {
                "This body stops being sheet metal: the added material is thicker than the sheet. \
                 Extrude it by the sheet's thickness, or add it with Face or Extend."
            }
            Misfit::Outside => {
                "This body stops being sheet metal: the added material lies outside the sheet's \
                 thickness. Extrude it the other way, into the sheet, or add it with Face or \
                 Extend."
            }
            Misfit::NotFlat => {
                "This body stops being sheet metal: the added material does not lie in the plane \
                 of a flat face of the sheet. Add material to a sheet with Face or Extend, or \
                 join it through the sheet's thickness in a flat face's plane."
            }
        }
    }
}

/// The Extrude's remark where the added material fits the sheet but the
/// result still cannot be read as its material.
pub(super) const UNREAD: &str = "This body stops being sheet metal: the extrusion's result cannot \
                                 be read as the sheet's material. Add material to a sheet with \
                                 Face or Extend, or join it through the sheet's thickness in a \
                                 flat face's plane.";

/// Why the material the feature added to `before` (its result `shape`)
/// keeps the sheet `state` (`thickness` thick) from being re-derived, or
/// None where it added none, fits the sheet, or the kernel cannot tell.
/// `reason` is the adapter's own reason.
pub(super) fn added_material<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    thickness: f64,
    before: &K::Shape,
    shape: &K::Shape,
    reason: &str,
) -> Option<Misfit> {
    let volume = |s: &K::Shape| ctx.kernel.mass_properties(s).ok().map(|m| m.volume);
    let (v0, v1) = (volume(before)?, volume(shape)?);
    let gained = v1 - v0;
    if gained <= 1e-6 * v0.abs().max(1.0) {
        return None;
    }
    let added = ctx.kernel.boolean(BooleanOp::Cut, &[shape], before).ok()?;
    for piece in &added.pieces {
        // Slivers of the boolean's noise are no material.
        if volume(&piece.shape).is_none_or(|v| v <= 1e-6 * gained) {
            continue;
        }
        let faces = ctx.kernel.face_geometries(&piece.shape).ok()?;
        match fit(state, thickness, &faces) {
            // In a panel's plane, through the thickness, square: the
            // adapter's other checks decide, and only its own finding that
            // it touches no panel is said so.
            Misfit::TouchesNoPanel if reason != TOUCHES_NO_PANEL => {}
            misfit => return Some(misfit),
        }
    }
    None
}

/// How one piece of added material (its faces) lies against the sheet's
/// flat panels: against the panel it fits best. A piece in a panel's
/// plane, through the thickness, with square sides is
/// [`Misfit::TouchesNoPanel`], which only the adapter can confirm.
fn fit(state: &SheetState, thickness: f64, faces: &[(Vec<String>, SurfaceGeometry)]) -> Misfit {
    let tolerance = 1e-6 * thickness.max(1.0);
    // Against the panels whose thickness it reaches or touches first, then
    // the best fit, then the nearest.
    let mut best: Option<(bool, Misfit, f64)> = None;
    for patch in &state.charts {
        if !matches!(patch.domain, SheetDomainRef::Panel(_)) {
            continue;
        }
        let SheetEmbedding::Plane {
            front_frame,
            front_to_back_sign,
        } = &patch.embedding
        else {
            continue;
        };
        let f = front_frame.normal().map(|v| v * front_to_back_sign.sign());
        // The heights of the piece's faces parallel to the panel, from its
        // front surface towards its back.
        let heights: Vec<f64> = faces
            .iter()
            .filter_map(|(_, surface)| match surface {
                SurfaceGeometry::Plane { origin, normal }
                    if dot(*normal, f).abs() >= 1.0 - 1e-9 =>
                {
                    Some(dot(sub(*origin, front_frame.origin), f))
                }
                _ => None,
            })
            .collect();
        if heights.is_empty() {
            continue;
        }
        let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
        let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let misfit = if low.abs() <= tolerance && (high - thickness).abs() <= tolerance {
            // Its other faces must be square to the panel: planes normal to
            // it, cylinders about axes along it.
            let square = faces.iter().all(|(_, surface)| match surface {
                SurfaceGeometry::Plane { normal, .. } => {
                    let c = dot(*normal, f).abs();
                    c <= 1e-9 || c >= 1.0 - 1e-9
                }
                SurfaceGeometry::Cylinder { axis, .. } => dot(*axis, f).abs() >= 1.0 - 1e-9,
                _ => false,
            });
            if square {
                Misfit::TouchesNoPanel
            } else {
                Misfit::Slanted
            }
        } else if low >= -tolerance && high <= thickness + tolerance {
            Misfit::Thinner
        } else if high - low > thickness + tolerance {
            Misfit::Thicker
        } else {
            Misfit::Outside
        };
        let apart = low > thickness + tolerance || high < -tolerance;
        let off = low.abs() + (high - thickness).abs();
        if best.is_none_or(|(a, m, d)| (apart, misfit, off) < (a, m, d)) {
            best = Some((apart, misfit, off));
        }
    }
    best.map_or(Misfit::NotFlat, |(_, misfit, _)| misfit)
}
