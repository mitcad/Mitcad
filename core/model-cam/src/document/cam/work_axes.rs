// SPDX-License-Identifier: MIT
//! A mill setup's work axes (mitcad#3012): its orientation says which two
//! axes are given (Z and X, Z and Y, X and Y), each picked or the design's
//! own; the third follows from them, right-handed. A flip turns a given
//! axis the other way and the axis that follows with it (a half turn about
//! the other given axis), so the axes never become a mirror frame. The one
//! frame these give is the setup's ([`Document::cam_setup_frame`]): the
//! preview's axes, the stock's box, the work zero's corners and the posted
//! moves all read it.
//!
//! Z and X with nothing new set gives exactly the axes of before: Z the
//! picked face's or plane's normal or axis (the design's Z), X the picked
//! edge, else the picked plane's own X, else the design's X, turned square
//! to Z.

#[allow(unused_imports)]
use crate::ops::*;

use super::Document;
use crate::cam::{Wcs, WcsOrientation};
use crate::datum::DatumPlane;
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::kernel::Kernel;
use mitcad_vec3::{cross, dot, scale, sub, unit_above};

const NO_Z: &str = "The work Z cannot be found: pick a planar face, a plane or an axis.";
const NO_X: &str = "The work X cannot be found: pick a straight edge or an axis.";
const NO_Y: &str = "The work Y cannot be found: pick a straight edge or an axis.";
/// Both given axes picked along each other.
const ALONG: &str = "The work axes picked lie along each other: pick axes at right angles.";
/// One given axis picked along the design's own other one.
const ALONG_DESIGN: &str = "The work axis picked lies along the design's axis given with it: pick \
                            the other axis too, at right angles.";

const DESIGN_X: [f64; 3] = [1.0, 0.0, 0.0];
const DESIGN_Y: [f64; 3] = [0.0, 1.0, 0.0];
const DESIGN_Z: [f64; 3] = [0.0, 0.0, 1.0];

fn unit(v: [f64; 3], why: &str) -> Result<[f64; 3], String> {
    unit_above(v, 1e-12).ok_or_else(|| why.to_owned())
}

/// A pick's direction as its occurrence places it (not unit), and a
/// picked plane's own X.
pub(crate) type AxisPick = ([f64; 3], Option<[f64; 3]>);

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamWorkAxesOps<K: Kernel> {
    /// A pick's direction and plane X; `None` when nothing is picked.
    fn cam_axis_pick(
        &self,
        pick: &Option<GeomRef>,
        occurrence: &OccurrencePath,
        plane_first: bool,
        why: &str,
    ) -> Result<Option<AxisPick>, String>;

    /// A setup's work axes X, Y and Z (unit, right-handed) in model
    /// coordinates, from its orientation, picks and flips.
    fn cam_work_axes(&self, wcs: &Wcs) -> Result<[[f64; 3]; 3], String>;
}

impl<K: Kernel> CamWorkAxesOps<K> for Document<K> {
    fn cam_axis_pick(
        &self,
        pick: &Option<GeomRef>,
        occurrence: &OccurrencePath,
        plane_first: bool,
        why: &str,
    ) -> Result<Option<AxisPick>, String> {
        pick.as_ref()
            .map(|r| {
                self.cam_direction(r, occurrence, plane_first)
                    .ok_or_else(|| why.to_owned())
            })
            .transpose()
    }

    fn cam_work_axes(&self, wcs: &Wcs) -> Result<[[f64; 3]; 3], String> {
        wcs.check_axes().map_err(str::to_owned)?;
        let picked_z = self.cam_axis_pick(&wcs.z, &wcs.z_occurrence, true, NO_Z)?;
        let picked_x = self.cam_axis_pick(&wcs.x, &wcs.x_occurrence, false, NO_X)?;
        let picked_y = self.cam_axis_pick(&wcs.y, &wcs.y_occurrence, false, NO_Y)?;
        // Z and a picked plane's own X; the design's Z.
        let (z, plane_x) = match picked_z {
            Some((z, plane_x)) => (unit(z, NO_Z)?, plane_x),
            None => (DESIGN_Z, None),
        };
        // `b` turned square to the unit `a`; refused along it, in the
        // words of whether both were picked.
        let square = |a: [f64; 3], b: [f64; 3], both_picked: bool| {
            let why = if both_picked { ALONG } else { ALONG_DESIGN };
            unit(sub(b, scale(a, dot(a, b))), why)
        };
        let [mut x, mut y, mut z] = match wcs.orientation {
            WcsOrientation::ZAndX => {
                // As before the orientation: the X picked, else the
                // plane's own, else the design's, turned square to Z.
                let hint = picked_x.map(|(x, _)| x).or(plane_x).or(Some(DESIGN_X));
                let plane = DatumPlane::from_normal([0.0; 3], z, hint);
                [plane.x_axis, plane.y_axis, z]
            }
            WcsOrientation::ZAndY => {
                // The Y picked turned square to Z, else the Y Z and X
                // would give; X follows.
                let y = match picked_y {
                    Some((y, _)) => square(z, unit(y, NO_Y)?, wcs.z.is_some())?,
                    None => DatumPlane::from_normal([0.0; 3], z, plane_x.or(Some(DESIGN_X))).y_axis,
                };
                [cross(y, z), y, z]
            }
            WcsOrientation::XAndY => {
                // The X picked (the design's), the Y picked turned square
                // to it (the design's); Z follows.
                let x = match picked_x {
                    Some((x, _)) => unit(x, NO_X)?,
                    None => DESIGN_X,
                };
                let y = match picked_y {
                    Some((y, _)) => unit(y, NO_Y)?,
                    None => DESIGN_Y,
                };
                let both = wcs.x.is_some() && wcs.y.is_some();
                let y = square(x, y, both)?;
                [x, y, cross(x, y)]
            }
        };
        // A flip: its axis and the one that follows the other way.
        let follows = wcs.orientation.follows();
        for (k, flip) in wcs.flips().into_iter().enumerate() {
            if !flip {
                continue;
            }
            for axis in [k, follows] {
                let v = match axis {
                    0 => &mut x,
                    1 => &mut y,
                    _ => &mut z,
                };
                *v = scale(*v, -1.0);
            }
        }
        Ok([x, y, z])
    }
}
