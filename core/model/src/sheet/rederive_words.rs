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
//!
//! A piece's faces are its own (the extrusion's sides, where they stand
//! free) or faces it shares with the body before it (where the extrusion
//! met the sheet's material, which the piece ends against: a bend, another
//! wall). Only its own sides can be tapered (mitcad#5114): a piece whose own
//! sides are square but which ends against the sheet's material at an
//! angle runs into that material ([`Misfit::RunsInto`], named by the
//! feature whose material it is), which the remark says with Corner Seam,
//! the feature that joins two walls at a corner. A face is shared when the
//! points inside it lie on the body before it; a plane or cylinder the
//! kernel stores as a spline or an extrusion counts as one.

use super::*;
use crate::datum::SurfaceGeometry;
use crate::kernel::BooleanOp;

/// What keeps added material from being the sheet's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Misfit {
    /// It lies in a flat panel's plane, through the thickness, but touches
    /// no panel's material there.
    TouchesNoPanel,
    /// It lies in a flat panel's plane, through the thickness, with its own
    /// sides square to the sheet, but ends against the sheet's material at
    /// an angle (mitcad#5114): a bend or another wall it runs into.
    RunsInto,
    /// Its own sides are not square to the sheet (a tapered extrusion).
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
    /// The reason the sheet keeps (after the adapter's `NOT_DERIVED`); for
    /// [`Misfit::RunsInto`] without the feature it runs into
    /// ([`Found::reason`] names it).
    pub(super) fn reason(self) -> &'static str {
        match self {
            Misfit::TouchesNoPanel => {
                "the added material touches no flat face of the sheet in its plane"
            }
            Misfit::RunsInto => {
                "the added material runs into the sheet's other material at an angle; to join \
                 two walls at a corner, use Corner Seam"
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

    /// The Extrude's remark: what happens, why, and what keeps it sheet;
    /// for [`Misfit::RunsInto`] without the feature it runs into
    /// ([`Found::remark`] names it).
    pub(super) fn remark(self) -> &'static str {
        match self {
            Misfit::TouchesNoPanel => {
                "This body stops being sheet metal: the added material touches no flat face of \
                 the sheet in its plane. Draw it so that it meets the sheet's edge, or add it with \
                 Face or Extend."
            }
            Misfit::RunsInto => {
                "This body stops being sheet metal: the added material runs into the sheet's \
                 other material at an angle. To join two walls at a corner, use Corner Seam with \
                 Extend Corner, or add the material with Face or Extend."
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

/// A misfit found, with the name of the feature whose material the added
/// material runs into ([`Misfit::RunsInto`], where its face names one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    pub misfit: Misfit,
    pub into: Option<String>,
}

impl Found {
    /// The reason the sheet keeps, naming the feature the added material
    /// runs into.
    pub(super) fn reason(&self) -> String {
        match (&self.misfit, &self.into) {
            (Misfit::RunsInto, Some(into)) => format!(
                "the added material runs into {into} at an angle; to join two walls at a corner, \
                 use Corner Seam"
            ),
            (misfit, _) => misfit.reason().to_owned(),
        }
    }

    /// The Extrude's remark, naming the feature the added material runs
    /// into.
    pub(super) fn remark(&self) -> String {
        match (&self.misfit, &self.into) {
            (Misfit::RunsInto, Some(into)) => format!(
                "This body stops being sheet metal: the added material runs into {into} at an \
                 angle. To join two walls at a corner, use Corner Seam with Extend Corner, or add \
                 the material with Face or Extend."
            ),
            (misfit, _) => misfit.remark().to_owned(),
        }
    }
}

/// The Extrude's remark where the added material fits the sheet but the
/// result still cannot be read as its material.
pub(super) const UNREAD: &str = "This body stops being sheet metal: the extrusion's result cannot \
                                 be read as the sheet's material. Add material to a sheet with \
                                 Face or Extend, or join it through the sheet's thickness in a \
                                 flat face's plane.";

/// How far from the body before it the points inside a face of the added
/// material may lie and the face still be one it shares with that body
/// (mm): well under the import's geometric tolerance (0.01 mm), well over
/// the kernel's.
const SHARED: f64 = 1e-4;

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
) -> Option<Found> {
    let volume = |s: &K::Shape| ctx.kernel.mass_properties(s).ok().map(|m| m.volume);
    let (v0, v1) = (volume(before)?, volume(shape)?);
    let gained = v1 - v0;
    if gained <= 1e-6 * v0.abs().max(1.0) {
        return None;
    }
    let added = ctx.kernel.boolean(BooleanOp::Cut, &[shape], before).ok()?;
    let planes = panel_planes(state);
    for piece in &added.pieces {
        // Slivers of the boolean's noise are no material.
        if volume(&piece.shape).is_none_or(|v| v <= 1e-6 * gained) {
            continue;
        }
        let faces = recognised(
            ctx,
            &piece.shape,
            ctx.kernel.face_geometries(&piece.shape).ok()?,
        );
        let own = own_faces(ctx, before, &piece.shape, &faces);
        match fit(&planes, thickness, &faces, &own) {
            // In a panel's plane, through the thickness, square: the
            // adapter's other checks decide, and only its own finding that
            // it touches no panel is said so.
            (Misfit::TouchesNoPanel, _) if reason != TOUCHES_NO_PANEL => {}
            (misfit, shared) => {
                let into = shared.and_then(|i| feature_of(ctx, &faces[i].0));
                return Some(Found { misfit, into });
            }
        }
    }
    None
}

/// `faces` with the faces the kernel gives as another surface type (a
/// plane or a cylinder stored as a spline or an extrusion) read as the
/// plane or cylinder they lie on, where they do; as they are where the
/// kernel cannot tell.
fn recognised<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    mut faces: Vec<(Vec<String>, SurfaceGeometry)>,
) -> Vec<(Vec<String>, SurfaceGeometry)> {
    let other: Vec<usize> = faces
        .iter()
        .enumerate()
        .filter(|(_, (_, surface))| matches!(surface, SurfaceGeometry::Other { .. }))
        .map(|(i, _)| i)
        .collect();
    if other.is_empty() {
        return faces;
    }
    if let Ok(read) = ctx.kernel.recognised_face_geometries(shape, &other)
        && read.len() == other.len()
    {
        for (i, surface) in other.into_iter().zip(read) {
            if !matches!(surface, SurfaceGeometry::Other { .. }) {
                faces[i].1 = surface;
            }
        }
    }
    faces
}

/// Which faces of the added `piece` are its own (true), not faces it
/// shares with the body `before` it (the points inside them lie on that
/// body's faces). Every face is its own where the kernel cannot tell.
fn own_faces<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    before: &K::Shape,
    piece: &K::Shape,
    faces: &[(Vec<String>, SurfaceGeometry)],
) -> Vec<bool> {
    let mut own = vec![true; faces.len()];
    let Ok(inside) = ctx.kernel.face_points(piece) else {
        return own;
    };
    // The kernel's points are of the named faces, in the shape's order.
    let named: Vec<usize> = faces
        .iter()
        .enumerate()
        .filter(|(_, (names, _))| !names.is_empty())
        .map(|(i, _)| i)
        .collect();
    if named.len() != inside.len()
        || named
            .iter()
            .zip(&inside)
            .any(|(&i, p)| faces[i].0.first().map(String::as_str) != Some(p.name.as_str()))
    {
        return own;
    }
    let points: Vec<[f64; 3]> = inside
        .iter()
        .flat_map(|p| p.points.iter().copied())
        .collect();
    if points.is_empty() {
        return own;
    }
    let Ok(distances) = ctx.kernel.boundary_distances(before, &points) else {
        return own;
    };
    if distances.len() != points.len() {
        return own;
    }
    let mut next = 0;
    for (&i, p) in named.iter().zip(&inside) {
        let these = &distances[next..next + p.points.len()];
        next += p.points.len();
        if !these.is_empty() && these.iter().all(|d| *d <= SHARED) {
            own[i] = false;
        }
    }
    own
}

/// The name of the feature a face of the body belongs to, by the first of
/// its topological names (`F41:sheet_bend(...)`): None where it names no
/// feature of the design.
fn feature_of<K: Kernel>(ctx: &EvalContext<'_, K>, names: &[String]) -> Option<String> {
    let uid = names
        .first()?
        .split(':')
        .next()?
        .parse::<FeatureUid>()
        .ok()?;
    ctx.env
        .feature(uid)
        .map(|entry| entry.name.clone())
        .filter(|name| !name.trim().is_empty())
}

/// A flat panel's front surface: a point of its plane and the unit vector
/// from its front surface towards its back.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PanelPlane {
    origin: [f64; 3],
    toward: [f64; 3],
}

/// The front surfaces of the sheet's flat panels.
fn panel_planes(state: &SheetState) -> Vec<PanelPlane> {
    state
        .charts
        .iter()
        .filter(|patch| matches!(patch.domain, SheetDomainRef::Panel(_)))
        .filter_map(|patch| match &patch.embedding {
            SheetEmbedding::Plane {
                front_frame,
                front_to_back_sign,
            } => Some(PanelPlane {
                origin: front_frame.origin,
                toward: front_frame.normal().map(|v| v * front_to_back_sign.sign()),
            }),
            _ => None,
        })
        .collect()
}

/// Whether a face is square to a panel whose front-to-back direction is
/// `f`: a plane parallel or normal to it, a cylinder about an axis along
/// it.
fn square(surface: &SurfaceGeometry, f: [f64; 3]) -> bool {
    match surface {
        SurfaceGeometry::Plane { normal, .. } => {
            let c = dot(*normal, f).abs();
            c <= 1e-9 || c >= 1.0 - 1e-9
        }
        SurfaceGeometry::Cylinder { axis, .. } => dot(*axis, f).abs() >= 1.0 - 1e-9,
        _ => false,
    }
}

/// How one piece of added material (its faces, `own` telling which are
/// its own sides rather than faces it shares with the body before it)
/// lies against the sheet's flat panels (`planes`): against the panel it
/// fits best. A piece in a panel's plane, through the thickness, with
/// square sides is [`Misfit::TouchesNoPanel`], which only the adapter can
/// confirm; with its own sides square but a shared face not,
/// [`Misfit::RunsInto`], with the index of that face.
fn fit(
    planes: &[PanelPlane],
    thickness: f64,
    faces: &[(Vec<String>, SurfaceGeometry)],
    own: &[bool],
) -> (Misfit, Option<usize>) {
    let tolerance = 1e-6 * thickness.max(1.0);
    // Against the panels whose thickness it reaches or touches first, then
    // the best fit, then the nearest.
    let mut best: Option<(bool, Misfit, f64, Option<usize>)> = None;
    for plane in planes {
        let f = plane.toward;
        // The heights of the piece's faces parallel to the panel, from its
        // front surface towards its back.
        let heights: Vec<f64> = faces
            .iter()
            .filter_map(|(_, surface)| match surface {
                SurfaceGeometry::Plane { origin, normal }
                    if dot(*normal, f).abs() >= 1.0 - 1e-9 =>
                {
                    Some(dot(sub(*origin, plane.origin), f))
                }
                _ => None,
            })
            .collect();
        if heights.is_empty() {
            continue;
        }
        let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
        let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut shared = None;
        let misfit = if low.abs() <= tolerance && (high - thickness).abs() <= tolerance {
            // Its other faces must be square to the panel: planes normal to
            // it, cylinders about axes along it. Its own sides first (a
            // taper); then the faces it ends against the sheet with.
            let is_own = |i: usize| own.get(i).copied().unwrap_or(true);
            let slanted = (0..faces.len()).find(|&i| !square(&faces[i].1, f));
            match slanted {
                None => Misfit::TouchesNoPanel,
                Some(_) if (0..faces.len()).any(|i| is_own(i) && !square(&faces[i].1, f)) => {
                    Misfit::Slanted
                }
                Some(i) => {
                    shared = Some(i);
                    Misfit::RunsInto
                }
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
        if best.is_none_or(|(a, m, d, _)| (apart, misfit, off) < (a, m, d)) {
            best = Some((apart, misfit, off, shared));
        }
    }
    best.map_or((Misfit::NotFlat, None), |(_, misfit, _, shared)| {
        (misfit, shared)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(origin: [f64; 3], normal: [f64; 3]) -> (Vec<String>, SurfaceGeometry) {
        (Vec::new(), SurfaceGeometry::Plane { origin, normal })
    }

    fn named(name: &str, surface: SurfaceGeometry) -> (Vec<String>, SurfaceGeometry) {
        (vec![name.to_owned()], surface)
    }

    /// A flange's wall: its front surface the plane x = 4, its material
    /// towards -x (x in [2, 4]).
    const WALL: PanelPlane = PanelPlane {
        origin: [4.0, 0.0, 0.0],
        toward: [-1.0, 0.0, 0.0],
    };

    /// A block in the wall's slab, x in [2, 4], y in [0, 10], z in [4, 32].
    fn block() -> Vec<(Vec<String>, SurfaceGeometry)> {
        vec![
            plane([4.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            plane([2.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
            plane([0.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            plane([0.0, 10.0, 0.0], [0.0, 1.0, 0.0]),
            plane([0.0, 0.0, 4.0], [0.0, 0.0, -1.0]),
            plane([0.0, 0.0, 32.0], [0.0, 0.0, 1.0]),
        ]
    }

    /// A face at 30 degrees to the wall's planes (its normal in the xz
    /// plane): what a taper makes, or a bend crossing the wall's slab.
    fn oblique() -> SurfaceGeometry {
        let (s, c) = (0.5_f64, 3.0_f64.sqrt() / 2.0);
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 20.0 * c],
            normal: [s, 0.0, c],
        }
    }

    #[test]
    fn a_square_block_in_the_slab_touches_no_panel_for_the_adapter_to_decide() {
        let faces = block();
        let own = vec![true; faces.len()];
        assert_eq!(
            fit(&[WALL], 2.0, &faces, &own),
            (Misfit::TouchesNoPanel, None)
        );
    }

    #[test]
    fn an_own_side_at_an_angle_is_a_taper() {
        let mut faces = block();
        faces[5] = (Vec::new(), oblique());
        let own = vec![true; faces.len()];
        assert_eq!(fit(&[WALL], 2.0, &faces, &own), (Misfit::Slanted, None));
    }

    #[test]
    fn a_shared_face_at_an_angle_runs_into_the_sheet_and_names_that_face() {
        let mut faces = block();
        faces[5] = named("F40:sheet_front(0)", oblique());
        let mut own = vec![true; faces.len()];
        own[5] = false;
        assert_eq!(fit(&[WALL], 2.0, &faces, &own), (Misfit::RunsInto, Some(5)));
        // A bend's cylinder across the slab, its axis along y, shared too.
        faces.push(named(
            "F40:sheet_bend(0)",
            SurfaceGeometry::Cylinder {
                origin: [0.0, 0.0, 4.0],
                axis: [0.0, 1.0, 0.0],
                radius: 2.0,
            },
        ));
        own.push(false);
        assert_eq!(fit(&[WALL], 2.0, &faces, &own), (Misfit::RunsInto, Some(5)));
    }

    #[test]
    fn a_taper_beside_a_shared_face_at_an_angle_is_still_a_taper() {
        let mut faces = block();
        faces[5] = named("F40:sheet_front(0)", oblique());
        faces[3] = plane([0.0, 10.0, 0.0], [0.5, 3.0_f64.sqrt() / 2.0, 0.0]);
        let mut own = vec![true; faces.len()];
        own[5] = false;
        assert_eq!(fit(&[WALL], 2.0, &faces, &own), (Misfit::Slanted, None));
    }

    #[test]
    fn faces_the_kernel_could_not_place_are_own_sides() {
        let mut faces = block();
        faces[5] = named("F40:sheet_front(0)", oblique());
        // No `own` known: every face is the piece's own.
        assert_eq!(fit(&[WALL], 2.0, &faces, &[]), (Misfit::Slanted, None));
    }

    #[test]
    fn the_other_misfits_are_as_before() {
        let own = vec![true; 6];
        // Outside the slab: x in [4, 6].
        let mut faces = block();
        faces[0] = plane([6.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        faces[1] = plane([4.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        assert_eq!(fit(&[WALL], 2.0, &faces, &own).0, Misfit::Outside);
        // Thinner: x in [3, 4].
        let mut faces = block();
        faces[1] = plane([3.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        assert_eq!(fit(&[WALL], 2.0, &faces, &own).0, Misfit::Thinner);
        // Thicker: x in [1, 4].
        let mut faces = block();
        faces[1] = plane([1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        assert_eq!(fit(&[WALL], 2.0, &faces, &own).0, Misfit::Thicker);
        // No panel's plane at all.
        assert_eq!(fit(&[], 2.0, &block(), &own).0, Misfit::NotFlat);
    }

    #[test]
    fn the_words_name_the_feature_it_runs_into() {
        let found = Found {
            misfit: Misfit::RunsInto,
            into: Some("SheetContourFlange1".to_owned()),
        };
        assert_eq!(
            found.reason(),
            "the added material runs into SheetContourFlange1 at an angle; to join two walls at \
             a corner, use Corner Seam"
        );
        assert!(found.remark().starts_with(
            "This body stops being sheet metal: the added material runs into SheetContourFlange1 \
             at an angle."
        ));
        let unnamed = Found {
            misfit: Misfit::RunsInto,
            into: None,
        };
        assert_eq!(unnamed.reason(), Misfit::RunsInto.reason());
        let taper = Found {
            misfit: Misfit::Slanted,
            into: Some("ignored".to_owned()),
        };
        assert_eq!(
            taper.reason(),
            "the added material's sides are not square to the sheet"
        );
    }
}
