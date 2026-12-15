// SPDX-License-Identifier: MIT
//! Where a flange's sizes are drawn in the view while its panel is open
//! (mitcad#3717): its Angle, Length, Start and End Offsets and its bend
//! relief's Width and Depth, each where it is measured. The panel draws
//! each as a dimension from `origin` along `direction` by the value it
//! shows (an arrow), or as an angle about `axis` from `reference` (a
//! ring), so that the dimensions follow the panel's values.

use mitcad_vec3::{add, cross, scale};

use super::bends::{BendMetrics, PortFrame};
use crate::features::sheet::{Relief, ReliefKind};
use crate::features::sheet_folded::{
    FlangeSizes, SheetFlangeCorner, SheetFlangeDef, SheetLengthMode, SizeArrow, SizeRing,
};

impl FlangeSizes {
    /// The angle as the panel shows it (`shown`) where the flange was built
    /// with another (`built`, the angle from the panel's face that an Angle
    /// From plane gives, mitcad#3125): the ring's reference turned so that
    /// `shown` still turns it onto the wall.
    pub(crate) fn shown_angle(&mut self, built: f64, shown: f64) {
        if let Some(ring) = self.angle.as_mut() {
            ring.reference = turned(ring.reference, ring.axis, built - shown);
        }
    }
}

/// Where a flange on one edge is built (or a flange on several edges on
/// its first, mitcad#4727), as [`flange_sizes`] reads it: the
/// edge's frame (operation coordinates `x` along `frame.m`, out of the
/// panel across the edge, and `y` along `frame.e`), its first bend and
/// where it lies.
pub(super) struct FlangePlace<'a> {
    pub(super) frame: &'a PortFrame,
    pub(super) metrics: &'a BendMetrics,
    /// The bend's start line on the face (its stationary tangent line):
    /// `x` of it, negative inside the panel.
    pub(super) tangent: f64,
    /// Where the bend runs along the edge: from `y = span.0` to
    /// `y = frame.width - span.1`.
    pub(super) span: (f64, f64),
    /// The first wall's length (0: the bend alone), when the flange's
    /// Length makes it (one bend, no hem, profile or cross-section).
    pub(super) wall: Option<f64>,
    /// The bend relief and where it is cut: beside the bend's end at
    /// `y = ends.0` (towards smaller `y`) and at `y = frame.width - ends.1`
    /// (towards larger `y`), each when its bool says so.
    pub(super) relief: Option<ReliefPlace<'a>>,
}

/// A flange's bend relief and where [`super::bends::relief_tool`] cuts it.
pub(super) struct ReliefPlace<'a> {
    pub(super) relief: &'a Relief<f64>,
    pub(super) start: (f64, bool),
    pub(super) end: (f64, bool),
}

/// The sizes of a flange built at `place`, for the values of `d` (its
/// angle, length and offsets as built).
pub(super) fn flange_sizes(d: &SheetFlangeDef<f64>, place: &FlangePlace<'_>) -> FlangeSizes {
    let frame = place.frame;
    let at = |x: f64, y: f64| add(add(frame.origin, scale(frame.m, x)), scale(frame.e, y));
    let metrics = place.metrics;
    let (r, t) = (metrics.radius, metrics.thickness);
    let theta = metrics.angle.abs();
    let sign = metrics.angle.signum();
    // The bend's axis at `y` and the way from it to the bend's end, as
    // `construction` places the bend.
    let bend_axis_at = |y: f64| {
        add(
            at(place.tangent, y),
            scale(frame.n, if sign > 0.0 { r + t } else { -r }),
        )
    };
    let radial = add(
        scale(frame.n, -sign * theta.cos()),
        scale(frame.m, theta.sin()),
    );
    let wall = add(
        scale(frame.m, theta.cos()),
        scale(frame.n, sign * theta.sin()),
    );
    let (lo, hi) = (place.span.0, frame.width - place.span.1);
    let mut sizes = FlangeSizes {
        // `frame.m` turned by the built angle about `frame.e` is the wall's
        // direction (e x m = n).
        angle: Some(SizeRing {
            origin: bend_axis_at((lo + hi) / 2.0),
            axis: frame.e,
            reference: frame.m,
        }),
        ..FlangeSizes::default()
    };
    if let Some(built) = place.wall {
        // Inner and Tangent Length along the inner surface, Outer and
        // Outer Tangent along the outer one; a half open corner's wall
        // reaches past the length by half the thickness (flange_steps).
        let surface = match d.length.mode {
            SheetLengthMode::Tangent | SheetLengthMode::Inner => r,
            SheetLengthMode::Outer | SheetLengthMode::OuterTangent => r + t,
        };
        let reach = match d.corner {
            Some(SheetFlangeCorner::HalfOpen) => t / 2.0,
            _ => 0.0,
        };
        let end = add(
            add(bend_axis_at(lo), scale(radial, surface)),
            scale(wall, built - reach),
        );
        sizes.length = Some(SizeArrow {
            origin: add(end, scale(wall, -d.length.value)),
            direction: wall,
        });
    }
    if d.offsets.is_some() {
        sizes.start = Some(SizeArrow {
            origin: at(0.0, 0.0),
            direction: frame.e,
        });
        sizes.end = Some(SizeArrow {
            origin: at(0.0, frame.width),
            direction: scale(frame.e, -1.0),
        });
    }
    // A Tear (mitcad#4052) has no width or depth to draw.
    if let Some(relief) = place
        .relief
        .as_ref()
        .filter(|r| r.relief.kind != ReliefKind::Slit)
    {
        // The relief beside the flange's start, else the one beside its
        // end: across it away from the flange, and along its middle into
        // the panel.
        let cut = if relief.start.1 {
            Some((relief.start.0, -1.0))
        } else if relief.end.1 {
            Some((frame.width - relief.end.0, 1.0))
        } else {
            None
        };
        if let Some((y, away)) = cut {
            sizes.relief_width = Some(SizeArrow {
                origin: at(place.tangent, y),
                direction: scale(frame.e, away),
            });
            sizes.relief_depth = Some(SizeArrow {
                origin: at(place.tangent, y + away * relief.relief.width / 2.0),
                direction: scale(frame.m, -1.0),
            });
        }
    }
    sizes
}

/// `v` turned by `angle` about the unit `axis` it is at right angles to.
fn turned(v: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    add(scale(v, angle.cos()), scale(cross(axis, v), angle.sin()))
}

#[cfg(test)]
#[path = "flange_sizes_tests.rs"]
mod tests;
