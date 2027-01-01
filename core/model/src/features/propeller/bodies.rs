// SPDX-License-Identifier: MIT
//! A propeller's bodies (mitcad#7254) by the kernel: each blade the solid of
//! its net of control points ([`Kernel::patch_body`]), whose buried end lies
//! inside the hub, and the hub a cylinder. Joined, they are one union with
//! its edges at the hub rounded on request, bored last; apart, the hub's
//! cylinder is cut off each blade, so that the two bodies share its surface.

use mitcad_vec3::{add, add_scaled, cross, scale};

use super::blade::{Place, split_net};
use super::outline::CURVES;
use super::{Laid, PropellerDef, PropellerOutput};
use crate::features::EvalContext;
use crate::features::face_refs::kernel_error;
use crate::ids::FeatureUid;
use crate::kernel::{
    BooleanOp, FilletSet, FilletSize, Kernel, KernelError, PatchBodySpec, SurfacePatch,
};
use crate::notice::said;
use crate::profile::SketchFrame;
use crate::topo::{EdgeName, FaceName};
use crate::transform::{PrimitiveShape, PrimitiveSpec, Transform};

/// How far the patches' shared boundaries may lie apart, mm: they are the
/// same curves.
const SEWN: f64 = 1e-6;

const NOT_JOINED: &str = "the blades could not be joined with the hub: use separate bodies, or \
                          change the root's section or the hub";

/// The flat end of a blade that is cut to the cylinder of its diameter.
const END: &str = "end";

/// Before the names of the round shank's faces.
const SHANK: &str = "shank_";

/// The bodies by their numbers, the hub's (or the one solid's) 0 and the
/// blade `n`'s `n`.
pub(super) struct Made<S> {
    pub(super) bodies: Vec<(u32, S)>,
}

impl<S: Clone> Made<S> {
    /// All of them as one shape.
    pub(super) fn tool<K: Kernel<Shape = S>>(&self, kernel: &K) -> Result<S, String> {
        match self.bodies.as_slice() {
            [(_, one)] => Ok(one.clone()),
            all => {
                let shapes: Vec<S> = all.iter().map(|(_, shape)| shape.clone()).collect();
                kernel.compound(&shapes).map_err(kernel_error)
            }
        }
    }
}

/// The feature's face `role`.
fn face(feature: FeatureUid, role: &str) -> FaceName {
    FaceName::new(feature, role, None)
}

/// The face `part` of the blade `number`, from 1.
fn blade_face(feature: FeatureUid, number: u32, part: &str) -> FaceName {
    face(feature, &format!("blade{number}_{part}"))
}

/// A point of the first blade in the model.
pub(super) fn placed(frame: &SketchFrame, hand: f64, [r, x, y]: Place) -> [f64; 3] {
    let axis = frame.normal();
    // Away from the way the blade moves.
    let back = scale(cross(axis, frame.x_axis), -hand);
    add_scaled(
        add_scaled(add_scaled(frame.origin, frame.x_axis, r), back, x),
        axis,
        y,
    )
}

/// The frame of the hub's cylinder, whose round face has its seam along x:
/// midway between two blades, as far from every root as it can be, so that no
/// root's edges are cut in two by it.
fn hub_frame(frame: &SketchFrame, blades: u32) -> SketchFrame {
    super::turned(frame, std::f64::consts::PI / f64::from(blades))
}

/// The bodies of a propeller in `frame`, x along its first blade.
pub(super) fn make<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    frame: &SketchFrame,
    values: &PropellerDef<f64>,
    laid: &Laid,
) -> Result<Made<K::Shape>, String> {
    let (kernel, feature) = (ctx.kernel, ctx.uid);
    let blade = &laid.blade;
    let first = first_blade(kernel, feature, frame, laid)?;
    let hub = cylinder(
        kernel,
        feature,
        &hub_frame(frame, blade.count),
        blade.hub_radius,
        values.hub_length,
        ["hub_back", "hub_front", "hub"],
    )?;
    if values.output == PropellerOutput::SingleBlade {
        return Ok(Made {
            bodies: vec![(1, freed(kernel, feature, &first, &hub, 1)?)],
        });
    }
    let blades = all_blades(kernel, feature, frame, laid, first)?;
    let bore = match values.bore_diameter {
        // Out of the hub at both ends.
        Some(diameter) => Some(cylinder(
            kernel,
            feature,
            frame,
            0.5 * diameter,
            1.5 * values.hub_length,
            ["bore_back", "bore_front", "bore"],
        )?),
        None => None,
    };
    let bored = |solid: K::Shape| -> Result<K::Shape, String> {
        match &bore {
            Some(bore) => one_piece(
                kernel,
                kernel
                    .boolean(BooleanOp::Cut, &[&solid], bore)
                    .map_err(kernel_error)?
                    .pieces
                    .into_iter()
                    .map(|piece| piece.shape)
                    .collect(),
                "the bore cuts the propeller apart: use a smaller bore or a larger hub",
            ),
            None => Ok(solid),
        }
    };
    if values.output == PropellerOutput::Separate {
        let mut bodies = vec![(0, bored(hub.clone())?)];
        for (number, blade) in (1..).zip(&blades) {
            bodies.push((number, freed(kernel, feature, blade, &hub, number)?));
        }
        return Ok(Made { bodies });
    }
    let tool = kernel.compound(&blades).map_err(kernel_error)?;
    let joined = ctx
        .boolean(BooleanOp::Join, &[&hub], &tool)
        .map_err(|e| said(NOT_JOINED, kernel_error(e)))?;
    let mut solid = one_piece(
        ctx.kernel,
        joined.pieces.into_iter().map(|piece| piece.shape).collect(),
        "the blades and the hub do not make one solid: use a larger hub or a smaller root",
    )?;
    holds_blades(ctx.kernel, feature, &solid, laid, true)?;
    if let Some(radius) = values.blend_radius {
        solid = blended(ctx.kernel, feature, &solid, laid, radius)?;
        ctx.warn_notes(&solid);
    }
    let solid = bored(solid)?;
    holds_blades(ctx.kernel, feature, &solid, laid, true)?;
    Ok(Made {
        bodies: vec![(0, solid)],
    })
}

/// Fails unless `solid` has every face of every blade that lies outside the
/// hub: the kernel's join has given the hub alone back as a valid solid,
/// without an error. `tips`: their tips too, which a ring round them hides.
pub(in crate::features) fn holds_blades<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    solid: &K::Shape,
    laid: &Laid,
    tips: bool,
) -> Result<(), String> {
    let wanted: Vec<FaceName> = (1..=laid.blade.count)
        .flat_map(|number| {
            let core = blade_face(feature, number, "core");
            let tip = blade_face(feature, number, "tip");
            blade_names(feature, laid, number)
                .into_iter()
                .filter(move |name| *name != core && (tips || *name != tip))
        })
        .collect();
    holds(kernel, solid, &wanted, NOT_JOINED)
}

/// Fails with `message` unless `solid` has every face of `wanted`, whole or
/// in pieces.
pub(in crate::features) fn holds<K: Kernel>(
    kernel: &K,
    solid: &K::Shape,
    wanted: &[FaceName],
    message: &str,
) -> Result<(), String> {
    let faces = kernel.faces(solid).map_err(kernel_error)?;
    let missing: Vec<String> = wanted
        .iter()
        .map(ToString::to_string)
        // A face in pieces has its name with more after it.
        .filter(|name| {
            !faces
                .iter()
                .any(|face| face.names.iter().any(|found| found.starts_with(name)))
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(said(
        message,
        format!(
            "the joined solid of {} faces lacks {}",
            faces.len(),
            missing.join(", ")
        ),
    ))
}

/// The one solid of `pieces`, else `message`.
pub(in crate::features) fn one_piece<K: Kernel>(
    kernel: &K,
    pieces: Vec<K::Shape>,
    message: &str,
) -> Result<K::Shape, String> {
    let mut solids = Vec::new();
    for piece in &pieces {
        solids.extend(kernel.solids(piece).map_err(kernel_error)?);
    }
    match solids.len() {
        1 => Ok(solids.remove(0)),
        n => Err(said(message, format!("{message} ({n} solids)"))),
    }
}

/// A cylinder about the shaft's axis, half of it on either side of the
/// frame's plane, its faces named `[back, front, round]`.
fn cylinder<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    frame: &SketchFrame,
    radius: f64,
    height: f64,
    [back, front, round]: [&str; 3],
) -> Result<K::Shape, String> {
    let shape = kernel
        .primitive(&PrimitiveSpec {
            feature,
            frame: SketchFrame {
                origin: add(frame.origin, scale(frame.normal(), -0.5 * height)),
                ..*frame
            },
            shape: PrimitiveShape::Cylinder { radius, height },
        })
        .map_err(kernel_error)?;
    let names = [("bottom", back), ("top", front), ("side0", round)]
        .map(|(old, new)| (face(feature, old), face(feature, new)));
    kernel
        .rename_faces(&shape, "", &names)
        .map_err(kernel_error)
}

/// The names of the faces round a blade, in the outline's order.
fn sides(laid: &Laid) -> &'static [&'static str] {
    &CURVES[..laid.blade.outlines[0].curves.len()]
}

/// The names of the faces of the blade `number` before it meets the hub, its
/// tip closed and cut as it stays.
fn blade_names(feature: FeatureUid, laid: &Laid, number: u32) -> Vec<FaceName> {
    let sides = sides(laid);
    let mut parts: Vec<String> = sides.iter().map(ToString::to_string).collect();
    if laid.shank.is_some() {
        parts.extend(sides.iter().map(|part| format!("{SHANK}{part}")));
    }
    parts.push("core".to_owned());
    if !laid.blade.is_pointed() {
        parts.push("tip".to_owned());
    }
    parts
        .iter()
        .map(|part| blade_face(feature, number, part))
        .collect()
}

/// The first blade as a solid with its tip as it stays.
pub(in crate::features) fn first_blade<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    frame: &SketchFrame,
    laid: &Laid,
) -> Result<K::Shape, String> {
    let blade = raw_blade(kernel, feature, frame, laid)?;
    if laid.blade.is_trimmed() {
        trimmed(kernel, feature, frame, laid, &blade)
    } else {
        Ok(blade)
    }
}

/// `first` and the other blades, each turned to its place.
pub(in crate::features) fn all_blades<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    frame: &SketchFrame,
    laid: &Laid,
    first: K::Shape,
) -> Result<Vec<K::Shape>, String> {
    let mut blades = vec![first];
    for number in 2..=laid.blade.count {
        blades.push(turned_blade(
            kernel, feature, frame, laid, &blades[0], number,
        )?);
    }
    Ok(blades)
}

/// The first blade as a solid, from its buried end to its tip.
fn raw_blade<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    frame: &SketchFrame,
    laid: &Laid,
) -> Result<K::Shape, String> {
    const WRONG: &str = "the blade's solid does not match its sections: change the twist, the \
                         chords or the profiles";
    let blade = &laid.blade;
    let patches = patches(feature, frame, laid);
    let shape = kernel
        .patch_body(&PatchBodySpec {
            patches: &patches,
            closed: true,
            tolerance: SEWN,
            flat_as_planes: true,
        })
        .map_err(|e| match e {
            KernelError::Unsupported(_) => kernel_error(e),
            KernelError::Failed(detail) => said(WRONG, detail),
        })?;
    let tip = blade_face(feature, 1, "tip");
    let wanted: Vec<FaceName> = blade_names(feature, laid, 1)
        .into_iter()
        .map(|name| {
            if blade.is_trimmed() && name == tip {
                blade_face(feature, 1, END)
            } else {
                name
            }
        })
        .collect();
    has_faces(kernel, &shape, &wanted, WRONG)?;
    match kernel.mass_properties(&shape) {
        Ok(measured) => {
            let volume = blade.volume(&laid.nodes);
            if (measured.volume - volume).abs() <= 1e-3 * volume {
                Ok(shape)
            } else {
                Err(said(
                    WRONG,
                    format!("volume {} mm³, not {volume} mm³", measured.volume),
                ))
            }
        }
        // A kernel that measures nothing (the model tests').
        Err(KernelError::Unsupported(_)) => Ok(shape),
        Err(e) => Err(kernel_error(e)),
    }
}

/// The blade that reaches past the cylinder of its diameter, cut off by it:
/// its tip is a piece of that cylinder.
fn trimmed<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    frame: &SketchFrame,
    laid: &Laid,
    blade: &K::Shape,
) -> Result<K::Shape, String> {
    const WRONG: &str = "the blade's tip could not be cut to the diameter: change the twist or the \
                         chord near the tip";
    let radius = laid.blade.radius;
    // Longer than the blade reaches along the shaft.
    let along = laid
        .nodes
        .iter()
        .flat_map(|v| laid.blade.round_at(*v))
        .fold(radius, |far, p| far.max(p[2].abs()));
    // Its seam on the side away from the blade.
    let around = cylinder(
        kernel,
        feature,
        &super::turned(frame, std::f64::consts::PI),
        radius,
        4.0 * along,
        ["trim_back", "trim_front", "blade1_tip"],
    )?;
    let cut = kernel
        .boolean(BooleanOp::Intersect, &[blade], &around)
        .map_err(|e| said(WRONG, kernel_error(e)))?;
    let shape = one_piece(
        kernel,
        cut.pieces.into_iter().map(|piece| piece.shape).collect(),
        WRONG,
    )?;
    // The flat end is off all round.
    let faces = kernel.faces(&shape).map_err(kernel_error)?;
    let missing: Vec<String> = blade_names(feature, laid, 1)
        .iter()
        .map(ToString::to_string)
        .filter(|name| !faces.iter().any(|face| face.names.contains(name)))
        .collect();
    if missing.is_empty() {
        Ok(shape)
    } else {
        Err(said(WRONG, format!("it lacks {}", missing.join(", "))))
    }
}

/// Fails with `wrong` unless `shape` has these faces and no others.
fn has_faces<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    wanted: &[FaceName],
    wrong: &str,
) -> Result<(), String> {
    let mut found: Vec<String> = kernel
        .faces(shape)
        .map_err(kernel_error)?
        .into_iter()
        .map(|face| face.names.join(" "))
        .collect();
    let mut wanted: Vec<String> = wanted.iter().map(ToString::to_string).collect();
    found.sort_unstable();
    wanted.sort_unstable();
    if found == wanted {
        Ok(())
    } else {
        Err(said(wrong, format!("faces {found:?}, not {wanted:?}")))
    }
}

/// The blade `number`: the first one turned to its place.
fn turned_blade<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    frame: &SketchFrame,
    laid: &Laid,
    first: &K::Shape,
    number: u32,
) -> Result<K::Shape, String> {
    let angle = laid.angles[number as usize - 1];
    let turn = Transform::rotation(frame.origin, frame.normal(), angle)
        .ok_or("the propeller's axis has no direction")?;
    let shape = kernel
        .transform_shape(first, &turn, None)
        .map_err(kernel_error)?;
    let names: Vec<(FaceName, FaceName)> = blade_names(feature, laid, 1)
        .into_iter()
        .zip(blade_names(feature, laid, number))
        .collect();
    kernel
        .rename_faces(&shape, "", &names)
        .map_err(kernel_error)
}

/// A blade without what lies inside the hub, its new end named as its root.
fn freed<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    blade: &K::Shape,
    hub: &K::Shape,
    number: u32,
) -> Result<K::Shape, String> {
    let cut = kernel
        .boolean(BooleanOp::Cut, &[blade], hub)
        .map_err(kernel_error)?;
    let shape = one_piece(
        kernel,
        cut.pieces.into_iter().map(|piece| piece.shape).collect(),
        "the hub cuts the blade apart: use a larger hub or a smaller root",
    )?;
    kernel
        .rename_faces(
            &shape,
            "",
            &[(face(feature, "hub"), blade_face(feature, number, "root"))],
        )
        .map_err(kernel_error)
}

/// The joined solid with the edges between the hub and the blades rounded:
/// of a round shank one rounding all the way round its foot.
pub(in crate::features) fn blended<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    solid: &K::Shape,
    laid: &Laid,
    radius: f64,
) -> Result<K::Shape, String> {
    // The faces that come out of the hub.
    let root = if laid.shank.is_some() { SHANK } else { "" };
    let edges: Vec<EdgeName> = (1..=laid.blade.count)
        .flat_map(|number| {
            sides(laid).iter().map(move |part| {
                let side = blade_face(feature, number, &format!("{root}{part}"));
                EdgeName::new(face(feature, "hub"), side)
            })
        })
        .collect();
    let set = FilletSet {
        edges: &edges,
        faces: &[],
        topology: Default::default(),
        size: FilletSize::Constant { radius },
        tangent_chain: false,
        curvature: false,
        weight: 0.0,
        two_span: false,
    };
    kernel
        .fillet(feature, solid, &[set], true)
        .map_err(|e| match e {
            KernelError::Unsupported(_) => kernel_error(e),
            KernelError::Failed(detail) => said(
                "the blend between the hub and the blades could not be made: use a smaller blend \
                 radius, a longer hub or a rounder root",
                detail,
            ),
        })
}

/// A length along the blade: the beginning of its faces' names, its nodes
/// and its rows of the net.
type Length<'a> = (&'a str, &'a [f64], Vec<Vec<[f64; 3]>>);

/// The first blade's faces: its sides, those of a round shank for
/// themselves, and the flat ends, each ruled from the lower curve to the
/// upper one.
fn patches(feature: FeatureUid, frame: &SketchFrame, laid: &Laid) -> Vec<SurfacePatch> {
    let (blade, nodes) = (&laid.blade, &laid.nodes);
    let net: Vec<Vec<[f64; 3]>> = blade
        .net(nodes)
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|p| placed(frame, blade.hand, p))
                .collect()
        })
        .collect();
    let curves = &blade.outlines[0].curves;
    // Along the blade: the names' beginning, the nodes and the net's rows.
    let lengths: Vec<Length> = match laid.shank {
        Some(at) => {
            let [shank, rest] = split_net(&net, nodes, at);
            vec![(SHANK, &nodes[..=at], shank), ("", &nodes[at..], rest)]
        }
        None => vec![("", &nodes[..], net.clone())],
    };
    let mut patches = Vec::with_capacity(lengths.len() * curves.len() + 2);
    let mut from = 0;
    let mut starts = Vec::with_capacity(curves.len());
    for (part, curve) in CURVES.iter().zip(curves) {
        let nu = curve.control.len();
        let (u_knots, u_mults) = curve.distinct_knots();
        for (before, nodes, rows) in &lengths {
            let mut along = vec![2; nodes.len()];
            along[0] = 4;
            along[nodes.len() - 1] = 4;
            patches.push(SurfacePatch {
                face: blade_face(feature, 1, &format!("{before}{part}")),
                u_degree: curve.degree as u32,
                v_degree: 3,
                nu,
                nv: rows.len(),
                poles: (from..from + nu)
                    .flat_map(|i| rows.iter().map(move |row| row[i]))
                    .collect(),
                u_knots: u_knots.clone(),
                u_mults: u_mults.clone(),
                v_knots: nodes.to_vec(),
                v_mults: along,
            });
        }
        starts.push(from);
        from += nu;
    }
    let mut end = |part: &str, row: &[[f64; 3]]| {
        let nu = curves[0].control.len();
        let (u_knots, u_mults) = curves[0].distinct_knots();
        let mut poles = Vec::with_capacity(4 * nu);
        for i in 0..nu {
            let (lower, upper) = (row[starts[0] + i], row[starts[1] + i]);
            for k in 0..4 {
                poles.push(match starts.get(2) {
                    // The closing curve's own points.
                    Some(closing) if i + 1 == nu => row[closing + k],
                    _ => {
                        let share = k as f64 / 3.0;
                        std::array::from_fn(|m| lower[m] + share * (upper[m] - lower[m]))
                    }
                });
            }
        }
        patches.push(SurfacePatch {
            face: blade_face(feature, 1, part),
            u_degree: curves[0].degree as u32,
            v_degree: 3,
            nu,
            nv: 4,
            poles,
            u_knots,
            u_mults,
            v_knots: vec![0.0, 1.0],
            v_mults: vec![4, 4],
        });
    };
    end("core", &net[0]);
    if !blade.is_pointed() {
        let part = if blade.is_trimmed() { END } else { "tip" };
        end(part, &net[net.len() - 1]);
    }
    patches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hubs_seam_is_midway_between_two_blades() {
        for blades in 1..=12u32 {
            let hub = hub_frame(&SketchFrame::XY, blades);
            let apart = std::f64::consts::TAU / f64::from(blades);
            let nearest = (0..blades)
                .map(|n| {
                    let (sin, cos) = (f64::from(n) * apart).sin_cos();
                    let along = hub.x_axis[0] * cos + hub.x_axis[1] * sin;
                    along.clamp(-1.0, 1.0).acos()
                })
                .fold(f64::INFINITY, f64::min);
            assert!((nearest - 0.5 * apart).abs() < 1e-7, "{blades}: {nearest}");
            // The cylinder itself stays where it is.
            assert_eq!(hub.origin, [0.0; 3]);
            assert!((hub.normal()[2] - 1.0).abs() < 1e-12);
        }
    }
}
