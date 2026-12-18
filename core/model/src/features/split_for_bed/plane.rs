// SPDX-License-Identifier: MIT
//! Split for the print bed by a plane (mitcad#3779, GitHub
//! mitcad/Mitcad#1182; reference/solid-features.md "Split for the print bed"): the body cut
//! once where the user says, also when it fits the bed (an overhang that
//! prints without supports, two materials), joined by a connector at each
//! point the user picks.
//!
//! **The cut.** The plane (`plane`, any plane reference, oblique too) cuts
//! the body as Split Body's plane does ([`Kernel::split_body`]); the bed is
//! not read. The pieces are numbered along the connectors' direction: the
//! plane's normal, turned round by `flip`. Piece 1 lies behind the plane,
//! the last in front of it (a body the plane meets more than once has more
//! pieces on a side).
//!
//! **Connectors.** Each point of `points` is projected onto the plane
//! along its normal; the connector there joins the piece behind it to the
//! piece in front. `pins`: a hole across the cut along the direction, the
//! clearance wider and deeper, and a pin of its own as a body (default
//! [`PLANE_PIN`] across, three times as long). `dovetail`: a tenon of the
//! piece behind in a socket of the piece in front, running through the
//! body along the plane square to the line the points spread along (with
//! one point, the way the body is narrower; default [`PLANE_DOVETAIL`]
//! deep). A connector whose material is not all inside
//! the body there (the point off the cut face, near its edge, or the body
//! too thin for it) is left out with a warning that marks the point: the
//! point the user chose is never moved.

use mitcad_vec3::{add, cross, dot, norm, scale, sub};

use super::{
    Connector, FLARE_DEGREES, OVERLAP, Settings, SplitForBedDef, bounds_of, cut_socket, drill,
    inform_alike, join_tenon, output_of, polygon,
};
use crate::datum::{DatumPlane, Vec3};
use crate::features::face_refs::kernel_error;
use crate::features::geom_ref::GeomRef;
use crate::features::{EvalContext, FeatureOutput};
use crate::kernel::{BoundingBox, ExtrudeSpec, Kernel, ToolInput};
use crate::notice::NoticePlace;
use crate::profile::SketchFrame;
use crate::transform::{PrimitiveShape, PrimitiveSpec};

/// A pin's diameter at a point when none is given, mm.
pub const PLANE_PIN: f64 = 5.0;
/// A dovetail's depth at a point when none is given, mm.
pub const PLANE_DOVETAIL: f64 = 6.0;
/// How far from the plane a piece is looked for on each side of a point,
/// mm.
const NEAR: f64 = 0.25;

/// The seam: the connectors' direction and two unit vectors in the plane,
/// `u` across a dovetail and `v` along which it runs through the body.
struct Seam {
    direction: Vec3,
    u: Vec3,
    v: Vec3,
}

impl Seam {
    /// The point `along` the direction from `p`, moved `du` along `u` and
    /// `dv` along `v`.
    fn at(&self, p: Vec3, along: f64, du: f64, dv: f64) -> Vec3 {
        add(
            add(add(p, scale(self.direction, along)), scale(self.u, du)),
            scale(self.v, dv),
        )
    }

    /// A frame at `base` whose normal is the direction.
    fn frame(&self, base: Vec3) -> SketchFrame {
        SketchFrame {
            origin: base,
            x_axis: self.u,
            y_axis: cross(self.direction, self.u),
        }
    }
}

/// The corners of a box.
fn corners(b: &BoundingBox) -> [Vec3; 8] {
    std::array::from_fn(|k| {
        std::array::from_fn(|i| if k >> i & 1 == 0 { b.min[i] } else { b.max[i] })
    })
}

/// How far the box reaches along `axis` (its corners' spread).
fn extent(b: &BoundingBox, axis: Vec3) -> f64 {
    let along = corners(b).map(|c| dot(c, axis));
    let low = along.iter().copied().fold(f64::INFINITY, f64::min);
    let high = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    high - low
}

/// The seam's `u` and `v` in the plane: `u` along the line the points
/// spread along most (their principal axis), so that each dovetail runs
/// square to it and two never share one slot; with one point (or all at
/// one place) `v` the way the body's box is narrower along the plane.
fn seam_axes(datum: &DatumPlane, bounds: &BoundingBox, points: &[Vec3]) -> (Vec3, Vec3) {
    let normal = datum.normal();
    if points.len() >= 2 {
        let flat: Vec<[f64; 2]> = points
            .iter()
            .map(|p| {
                let d = sub(*p, datum.origin);
                [dot(d, datum.x_axis), dot(d, datum.y_axis)]
            })
            .collect();
        let n = flat.len() as f64;
        let mean = [
            flat.iter().map(|q| q[0]).sum::<f64>() / n,
            flat.iter().map(|q| q[1]).sum::<f64>() / n,
        ];
        let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
        for q in &flat {
            let (dx, dy) = (q[0] - mean[0], q[1] - mean[1]);
            sxx += dx * dx;
            syy += dy * dy;
            sxy += dx * dy;
        }
        if sxx + syy > 1e-6 {
            let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
            let u = add(
                scale(datum.x_axis, angle.cos()),
                scale(datum.y_axis, angle.sin()),
            )
            .map(|c| c + 0.0);
            return (u, cross(normal, u).map(|c| c + 0.0));
        }
    }
    if extent(bounds, datum.x_axis) >= extent(bounds, datum.y_axis) {
        (datum.x_axis, datum.y_axis)
    } else {
        (datum.y_axis, datum.x_axis)
    }
}

/// The cut at the plane and its connectors.
pub(super) fn evaluate<K: Kernel>(
    def: &SplitForBedDef,
    plane: &GeomRef,
    settings: &Settings,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let datum = ctx
        .plane(plane)
        .map_err(|e| format!("the splitting plane: {e}"))?;
    let normal = datum.normal();
    let direction = if def.flip {
        scale(normal, -1.0)
    } else {
        normal
    };
    let shape = ctx.body(def.body)?;
    let bounds = bounds_of(ctx.kernel, &shape)?;
    // The points on the plane.
    let mut points = Vec::with_capacity(def.points.len());
    for (i, point) in def.points.iter().enumerate() {
        let at = ctx
            .point(point)
            .map_err(|e| format!("connector point {}: {e}", i + 1))?;
        let off = dot(sub(at, datum.origin), normal);
        points.push(sub(at, scale(normal, off)).map(|v| v + 0.0));
    }
    let side = |p: Vec3| dot(sub(p, datum.origin), direction);
    let sides = corners(&bounds).map(side);
    if sides.iter().all(|s| *s >= -super::TOUCH) || sides.iter().all(|s| *s <= super::TOUCH) {
        return Err(
            "the splitting plane does not cross the body: choose a plane through it".into(),
        );
    }
    let tool = ToolInput::Plane {
        origin: datum.origin,
        normal,
    };
    let pieces = ctx
        .kernel
        .split_body(ctx.uid, &shape, &tool, true)
        .map_err(|e| format!("the cut at the plane: {}", kernel_error(e)))?;
    if pieces.len() < 2 {
        return Err(
            "the splitting plane does not cross the body: choose a plane through it".into(),
        );
    }
    // Behind the plane first, along the direction: by each piece's centre,
    // which lies on its side as the whole piece does.
    let mut placed: Vec<(f64, K::Shape)> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let centre = match ctx.kernel.mass_properties(&piece) {
            Ok(m) => m.center,
            Err(_) => {
                let b = bounds_of(ctx.kernel, &piece)?;
                std::array::from_fn(|i| (b.min[i] + b.max[i]) / 2.0)
            }
        };
        placed.push((side(centre), piece));
    }
    placed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let behind: Vec<bool> = placed.iter().map(|(s, _)| *s < 0.0).collect();
    let mut shapes: Vec<K::Shape> = placed.into_iter().map(|(_, s)| s).collect();
    let (u, v) = seam_axes(&datum, &bounds, &points);
    let seam = Seam { direction, u, v };
    let (parts, made) = match settings.connector {
        Connector::None => (Vec::new(), 0),
        _ if points.is_empty() => {
            ctx.inform(format!(
                "{} pieces cut at the plane, not joined: pick points on the plane for the \
                 connectors.",
                shapes.len()
            ));
            inform_alike(ctx, &shapes);
            return Ok(output_of(ctx, def.body, shapes, Vec::new()));
        }
        connector => connectors(
            ctx,
            settings,
            connector,
            &seam,
            &shape,
            &bounds,
            &points,
            &behind,
            &mut shapes,
        )?,
    };
    ctx.inform(match settings.connector {
        Connector::None => format!("{} pieces cut at the plane.", shapes.len()),
        connector => format!(
            "{} pieces cut at the plane, joined by {made} {}.",
            shapes.len(),
            match (connector, made) {
                (Connector::Dovetail, 1) => "dovetail",
                (Connector::Dovetail, _) => "dovetails",
                (_, 1) => "pin",
                _ => "pins",
            }
        ),
    });
    inform_alike(ctx, &shapes);
    Ok(output_of(ctx, def.body, shapes, parts))
}

/// Whether each set of points lies wholly inside the body; every set when
/// the kernel cannot tell inside from outside.
fn all_inside<K: Kernel>(kernel: &K, body: &K::Shape, sets: &[Vec<Vec3>]) -> Vec<bool> {
    let all: Vec<Vec3> = sets.iter().flatten().copied().collect();
    let Ok(inside) = kernel.points_inside(body, &all) else {
        return vec![true; sets.len()];
    };
    let mut at = 0;
    sets.iter()
        .map(|set| {
            let ok = inside
                .get(at..at + set.len())
                .is_some_and(|flags| flags.iter().all(|f| *f));
            at += set.len();
            ok
        })
        .collect()
}

/// The piece on one side of the plane (`behind` or in front) that has
/// material at `probe`: the only one on that side when the kernel cannot
/// tell.
fn piece_at<K: Kernel>(
    kernel: &K,
    shapes: &[K::Shape],
    sides: &[bool],
    behind: bool,
    probe: Vec3,
) -> Option<usize> {
    let mine: Vec<usize> = (0..shapes.len()).filter(|k| sides[*k] == behind).collect();
    let mut unknown = false;
    for k in &mine {
        match kernel.points_inside(&shapes[*k], &[probe]) {
            Ok(flags) if flags.first() == Some(&true) => return Some(*k),
            Ok(_) => {}
            Err(_) => unknown = true,
        }
    }
    match mine.as_slice() {
        [one] if unknown => Some(*one),
        _ => None,
    }
}

/// The connectors at the points; returns the connector parts and how many
/// connectors were made.
#[allow(clippy::too_many_arguments)]
fn connectors<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    settings: &Settings,
    connector: Connector,
    seam: &Seam,
    whole: &K::Shape,
    bounds: &BoundingBox,
    points: &[Vec3],
    behind: &[bool],
    shapes: &mut [K::Shape],
) -> Result<(Vec<K::Shape>, usize), String> {
    let c = settings.clearance;
    let pins = connector == Connector::Pins;
    let size = settings
        .size
        .unwrap_or(if pins { PLANE_PIN } else { PLANE_DOVETAIL });
    let length = settings.length.unwrap_or(3.0 * size);
    let flare = FLARE_DEGREES.to_radians();
    let (slope, grow) = (flare.tan(), c / flare.cos());
    // Pins: half the pin and the clearance in each piece; dovetails: the
    // tenon's depth and the clearance in the piece in front.
    let depth = if pins { length / 2.0 + c } else { size };
    let half = 0.6 * size;
    // The points that must lie in the body for a connector at `p`.
    let material = |p: Vec3| -> Vec<Vec3> {
        let mut out = Vec::with_capacity(12);
        if pins {
            let reach = size / 2.0 + c + (0.25 * size).max(1.0);
            let near = OVERLAP.min(depth / 2.0);
            for s in [-1.0, 1.0] {
                for along in [near, depth] {
                    out.push(seam.at(p, s * along, 0.0, 0.0));
                }
                for (du, dv) in [(reach, 0.0), (-reach, 0.0), (0.0, reach), (0.0, -reach)] {
                    out.push(seam.at(p, s * depth / 2.0, du, dv));
                }
            }
        } else {
            let wide = half + depth * slope + grow + OVERLAP;
            out.push(seam.at(p, -2.0 * OVERLAP, 0.0, 0.0));
            out.push(seam.at(p, depth + c + OVERLAP, 0.0, 0.0));
            for du in [-wide, wide] {
                out.push(seam.at(p, depth, du, 0.0));
                out.push(seam.at(p, depth / 2.0, du, 0.0));
            }
        }
        out
    };
    let sets: Vec<Vec<Vec3>> = points.iter().map(|p| material(*p)).collect();
    let roomy = all_inside(ctx.kernel, whole, &sets);
    // Through the body along `v` from any point.
    let reach = corners(bounds)
        .iter()
        .chain(points)
        .map(|corner| norm(sub(*corner, points[0])))
        .fold(0.0, f64::max)
        * 2.0
        + 1.0;
    let mut parts = Vec::new();
    let mut made = 0;
    for (i, (p, ok)) in points.iter().zip(roomy).enumerate() {
        let pair = if ok {
            let lower = piece_at(
                ctx.kernel,
                shapes,
                behind,
                true,
                seam.at(*p, -NEAR, 0.0, 0.0),
            );
            let upper = piece_at(
                ctx.kernel,
                shapes,
                behind,
                false,
                seam.at(*p, NEAR, 0.0, 0.0),
            );
            lower.zip(upper)
        } else {
            None
        };
        let Some((lower, upper)) = pair else {
            // Marked where the user put it, not moved (mitcad#3779).
            ctx.warn_at(
                format!(
                    "connector {} has too little material around it on one side of the plane, \
                     so it is left out: move its point within the cut face or make the \
                     connectors smaller",
                    i + 1
                ),
                vec![NoticePlace::Point { at: *p }],
            );
            continue;
        };
        if pins {
            let hole = primitive(
                ctx,
                seam.frame(seam.at(*p, -depth, 0.0, 0.0)),
                size / 2.0 + c,
                2.0 * depth,
            )?;
            drill(ctx, shapes, lower, upper, &hole)?;
            parts.push(primitive(
                ctx,
                seam.frame(seam.at(*p, -length / 2.0, 0.0, 0.0)),
                size / 2.0,
                length,
            )?);
        } else {
            let tenon = dovetail(ctx, seam, *p, -OVERLAP, depth, half, slope, reach, 1)?;
            if !join_tenon(ctx, shapes, lower, upper, &tenon)? {
                ctx.warn_at(
                    format!(
                        "connector {} finds no material in front of the plane, so it is left \
                         out: move its point within the cut face",
                        i + 1
                    ),
                    vec![NoticePlace::Point { at: *p }],
                );
                continue;
            }
            let socket = dovetail(
                ctx,
                seam,
                *p,
                -OVERLAP,
                depth + c,
                half + grow,
                slope,
                reach,
                5,
            )?;
            cut_socket(ctx, shapes, lower, upper, &socket)?;
        }
        made += 1;
    }
    Ok((parts, made))
}

/// A cylinder of `radius` along the frame's normal from its origin,
/// `height` long.
fn primitive<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    frame: SketchFrame,
    radius: f64,
    height: f64,
) -> Result<K::Shape, String> {
    ctx.kernel
        .primitive(&PrimitiveSpec {
            feature: ctx.uid,
            frame,
            shape: PrimitiveShape::Cylinder { radius, height },
        })
        .map_err(|e| e.to_string())
}

/// A dovetail's outline at `p` as a prism through the body along the
/// seam's `v`: from `from` to `to` along the direction (from the plane),
/// its half width along `u` at the plane `half`, widening by `slope` per
/// mm; lines `c<first>` on.
#[allow(clippy::too_many_arguments)]
fn dovetail<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    seam: &Seam,
    p: Vec3,
    from: f64,
    to: f64,
    half: f64,
    slope: f64,
    reach: f64,
    first: u32,
) -> Result<K::Shape, String> {
    let width = |s: f64| half + s * slope;
    let region = polygon(
        first,
        &[
            [from, -width(from)],
            [to, -width(to)],
            [to, width(to)],
            [from, width(from)],
        ],
    );
    let x_axis = seam.direction;
    let y_axis = seam.u;
    ctx.kernel
        .extrude(&ExtrudeSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin: p,
                x_axis,
                y_axis,
            },
            regions: std::slice::from_ref(&region),
            direction: cross(x_axis, y_axis),
            start: -reach,
            end: reach,
        })
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_reaches_along_any_way() {
        let b = BoundingBox {
            min: [0.0, 0.0, 0.0],
            max: [400.0, 120.0, 20.0],
        };
        assert_eq!(extent(&b, [1.0, 0.0, 0.0]), 400.0);
        assert_eq!(extent(&b, [0.0, 0.0, 1.0]), 20.0);
        let diagonal = std::f64::consts::FRAC_1_SQRT_2;
        let along = extent(&b, [diagonal, 0.0, diagonal]);
        assert!((along - 420.0 * diagonal).abs() < 1e-9, "{along}");
    }

    #[test]
    fn a_seam_frame_points_along_the_direction() {
        let seam = Seam {
            direction: [0.0, 0.0, -1.0],
            u: [1.0, 0.0, 0.0],
            v: [0.0, 1.0, 0.0],
        };
        let frame = seam.frame([1.0, 2.0, 3.0]);
        assert_eq!(cross(frame.x_axis, frame.y_axis), [0.0, 0.0, -1.0]);
        assert_eq!(seam.at([0.0; 3], 2.0, 1.0, 3.0), [1.0, 3.0, -2.0]);
    }
}
