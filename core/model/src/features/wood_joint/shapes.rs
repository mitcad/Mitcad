// SPDX-License-Identifier: MIT
//! The Wood Joint kinds built from shapes of their own (mitcad#2604):
//! profiles across the end face or along it rather than on it, or sizes
//! measured from the parts. Each kind gives prisms (a profile in a frame
//! extruded along a direction) of four uses: what grows out of the end
//! face and joins its part, what is cut from the other part and from the
//! end face's part, and the loose pieces, each a new body (a miter key's
//! trimmed to the parts' material). [`run`] builds them; the joint's
//! reference/build.md section says what each kind makes.
//!
//! Axes are the end face's (its length x, its thickness y, its outward
//! normal z). A profile across the end face lies in the plane of z and x
//! (coordinates along z, then along x) and is extruded along y; one along
//! the end face lies in the plane of y and z (along y, then along z) and is
//! extruded along x.

use std::collections::BTreeMap;

use mitcad_vec3::{add, cross, dot, norm, scale, sub};

use super::super::base::apply_tool;
use super::super::bearing_sizes::short_number;
use super::super::face_refs::kernel_error;
use super::super::mortise_tenon::placed::Part;
use super::super::mortise_tenon::{
    EndFace, SLACK, THROUGH_PAST, curve, extrude, one_shape, rectangle, through_length,
};
use super::super::router_edge;
use super::super::{BodyChange, EvalContext, FeatureOutput};
use super::{
    BISCUIT_BLADE, BISCUIT_THICKNESS, CURVE_STRIDE, DOVETAIL_SLOPE, POCKET_ANGLE, POCKET_DIAMETER,
    POCKET_PILOT, POCKET_PILOT_LENGTH, Values, WoodJointKind, check_inside, circle, spaced,
};
use crate::kernel::{BooleanOp, Kernel};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::topo::{RegionKey, SegmentKey};
use mitcad_cam::router::{RouterBit, RouterProfile};

/// How far two crossings of a cross lap's parts may differ across the
/// first part, mm: more is a crossing at another angle than square.
const CROSS_SLACK: f64 = 1e-3;

/// A profile in a frame extruded along a direction from `start` for
/// `distance`.
#[derive(Debug, Clone)]
pub(super) struct Prism {
    frame: SketchFrame,
    region: ProfileRegion,
    direction: [f64; 3],
    start: f64,
    distance: f64,
}

impl Prism {
    fn new(
        frame: SketchFrame,
        region: ProfileRegion,
        direction: [f64; 3],
        start: f64,
        distance: f64,
    ) -> Self {
        Self {
            frame,
            region,
            direction,
            start,
            distance,
        }
    }

    fn shape<K: Kernel>(&self, ctx: &EvalContext<'_, K>) -> Result<K::Shape, String> {
        extrude(
            ctx,
            self.frame,
            std::slice::from_ref(&self.region),
            self.direction,
            self.start,
            self.distance,
        )
    }
}

/// What a joint of these kinds makes.
#[derive(Debug, Clone, Default)]
pub(super) struct Shaped {
    /// Joins the end face's part.
    grow: Vec<Prism>,
    /// Cut from the other part.
    cut_other: Vec<Prism>,
    /// Cut from the end face's part (never with `grow`).
    cut_body: Vec<Prism>,
    /// Loose pieces, each a new body.
    pieces: Vec<Prism>,
    /// Loose pieces trimmed to the two parts' material, each a new body.
    trimmed: Vec<Prism>,
    /// Grooves cut from the other part as a router bit cuts them
    /// (mitcad#2604, step 6: a sliding dovetail's).
    routed: Vec<Routed>,
}

/// A groove routed along a line on the other part's face, its ends stopped
/// with the bit's round ([`router_edge::routed_groove`]).
#[derive(Debug, Clone)]
pub(super) struct Routed {
    bit: RouterBit,
    /// How deep the cutter's lowest point goes below the face.
    depth: f64,
    /// A point of the face and its outward normal (the bit's axis).
    origin: [f64; 3],
    normal: [f64; 3],
    /// The bit's centre line on the face.
    start: [f64; 3],
    end: [f64; 3],
}

impl Routed {
    fn shape<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<K::Shape, String> {
        router_edge::routed_groove(
            ctx,
            &self.bit,
            self.depth,
            self.origin,
            self.normal,
            self.start,
            self.end,
        )
    }
}

/// The end face's axes at its origin.
struct Axes {
    o: [f64; 3],
    x: [f64; 3],
    y: [f64; 3],
    z: [f64; 3],
}

impl Axes {
    fn of(end: &EndFace) -> Self {
        Self {
            o: end.origin,
            x: end.x,
            y: end.y,
            z: cross(end.x, end.y),
        }
    }

    fn point(&self, u: f64, v: f64, w: f64) -> [f64; 3] {
        add(
            self.o,
            add(scale(self.x, u), add(scale(self.y, v), scale(self.z, w))),
        )
    }

    /// The end face's plane: coordinates along x and y.
    fn face(&self) -> SketchFrame {
        SketchFrame {
            origin: self.o,
            x_axis: self.x,
            y_axis: self.y,
        }
    }

    /// Across the end face at `v` along y: coordinates along z and x, the
    /// normal y.
    fn across(&self, v: f64) -> SketchFrame {
        SketchFrame {
            origin: self.point(0.0, v, 0.0),
            x_axis: self.z,
            y_axis: self.x,
        }
    }

    /// Along the end face at `u` along x: coordinates along y and z, the
    /// normal x.
    fn along(&self, u: f64) -> SketchFrame {
        SketchFrame {
            origin: self.point(u, 0.0, 0.0),
            x_axis: self.y,
            y_axis: self.z,
        }
    }
}

fn middle(end: &EndFace) -> [f64; 2] {
    [
        (end.min[0] + end.max[0]) / 2.0,
        (end.min[1] + end.max[1]) / 2.0,
    ]
}

fn stride(k: usize) -> u32 {
    CURVE_STRIDE * k as u32
}

fn not_reaching() -> String {
    "the joint does not reach the other part".to_owned()
}

/// A polygon of `points` (counter-clockwise or not), its sides the curves
/// `c<first>` … in order.
fn polygon(first: u32, points: &[[f64; 2]]) -> ProfileRegion {
    let mut points = points.to_vec();
    let n = points.len();
    let area: f64 = (0..n)
        .map(|i| {
            let (p, q) = (points[i], points[(i + 1) % n]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum();
    if area < 0.0 {
        points.reverse();
    }
    let count = n as u32;
    let id = |i: u32| curve(first + i % count);
    let segments: Vec<ProfileSegment> = (0..count)
        .map(|i| ProfileSegment {
            key: SegmentKey::between(id(i), id(i + count - 1), id(i + 1)),
            geometry: SegmentGeometry::Line {
                start: points[i as usize],
                end: points[(i as usize + 1) % n],
            },
        })
        .collect();
    region(segments)
}

fn region(segments: Vec<ProfileSegment>) -> ProfileRegion {
    let key = RegionKey::new(segments.iter().map(|s| s.key.clone())).expect("a loop has segments");
    ProfileRegion {
        key,
        loops: vec![ProfileLoop { segments }],
    }
}

/// A biscuit's lens across the end face: the two arcs of a blade of
/// `radius` reaching `sag` to each side of the end face's plane, centred
/// at `b` along x; the arcs `c<first>` (into the other part) and
/// `c<first + 1>`.
fn lens(first: u32, b: f64, sag: f64, radius: f64) -> ProfileRegion {
    let half_chord = (radius * radius - (radius - sag).powi(2)).sqrt();
    let angle = half_chord.atan2(radius - sag);
    let pi = std::f64::consts::PI;
    let ids = [curve(first), curve(first + 1)];
    region(vec![
        ProfileSegment {
            key: SegmentKey::between(ids[0], ids[1], ids[1]),
            geometry: SegmentGeometry::Arc {
                center: [sag - radius, b],
                radius,
                start_angle: -angle,
                end_angle: angle,
            },
        },
        ProfileSegment {
            key: SegmentKey::between(ids[1], ids[0], ids[0]),
            geometry: SegmentGeometry::Arc {
                center: [radius - sag, b],
                radius,
                start_angle: pi - angle,
                end_angle: pi + angle,
            },
        },
    ])
}

/// The prisms of a joint of a shaped kind.
pub(super) fn plan<K: Kernel>(
    kernel: &K,
    values: &Values,
    end: &EndFace,
    first: &K::Shape,
    other: &K::Shape,
) -> Result<Shaped, String> {
    let axes = Axes::of(end);
    match values.kind {
        WoodJointKind::DovetailThrough => {
            let m = middle(end);
            let depth = through_length(kernel, other, axes.point(m[0], m[1], 0.0), axes.z)
                .map_err(kernel_error)?
                .ok_or_else(not_reaching)?;
            dovetails(values, end, &axes, depth, true)
        }
        WoodJointKind::DovetailHalfBlind => dovetails(values, end, &axes, values.depth, false),
        WoodJointKind::DovetailSliding => sliding(values, end, &axes),
        WoodJointKind::CrossLap => cross_lap(kernel, values, end, &axes, first, other),
        WoodJointKind::Biscuit => biscuits(values, end, &axes),
        WoodJointKind::MiterKey => miter_keys(kernel, values, end, &axes, first, other),
        WoodJointKind::PocketHole => pocket_holes(values, end, &axes),
        WoodJointKind::Scarf => Ok(scarf(values, end, &axes)),
        _ => Err("this kind of joint is built from its plan".to_owned()),
    }
}

/// A dovetail's slope (the tangent of its angle).
fn slope(values: &Values) -> f64 {
    values.given.angle.map(f64::tan).unwrap_or(DOVETAIL_SLOPE)
}

/// The tails of a through or half-blind dovetail by default: one for
/// about each three times the end's thickness along it, at least one.
fn default_tails(length: f64, thickness: f64) -> usize {
    if thickness <= 0.0 || !thickness.is_finite() {
        return 1;
    }
    ((length / (3.0 * thickness)).round() as usize).max(1)
}

/// Through or half-blind dovetails `depth` deep: `count` tails evenly
/// along the end, each `width` wide at the end face (default half the
/// pitch) and wider by the slope on each side towards its tip, the whole
/// thickness across; their sockets wider by the clearance on each side
/// along the length.
fn dovetails(
    values: &Values,
    end: &EndFace,
    axes: &Axes,
    depth: f64,
    through: bool,
) -> Result<Shaped, String> {
    let length = end.max[0] - end.min[0];
    let across = end.max[1] - end.min[1];
    let count = values
        .count()
        .unwrap_or_else(|| default_tails(length, across));
    let pitch = length / count as f64;
    let slope = slope(values);
    let width = values.given.width.unwrap_or(pitch / 2.0);
    let c = values.clearance;
    let tip = width + 2.0 * depth * slope;
    if tip + 2.0 * c > pitch - SLACK {
        return Err(format!(
            "the dovetails' wide ends ({} mm with the clearance) leave no pins between them \
             ({} mm apart)",
            short_number(tip + 2.0 * c),
            short_number(pitch)
        ));
    }
    let delta = (depth * 0.05).clamp(1e-3, 0.5);
    let socket_end = depth + c + if through { THROUGH_PAST } else { 0.0 };
    let mut shaped = Shaped::default();
    for k in 0..count {
        let b = end.min[0] + (k as f64 + 0.5) * pitch;
        let half = |a: f64, grow: f64| width / 2.0 + grow + a * slope;
        let trapezoid = |first: u32, from: f64, to: f64, grow: f64| {
            polygon(
                first,
                &[
                    [from, b - half(from, grow)],
                    [to, b - half(to, grow)],
                    [to, b + half(to, grow)],
                    [from, b + half(from, grow)],
                ],
            )
        };
        let frame = axes.across(end.min[1]);
        shaped.grow.push(Prism::new(
            frame,
            trapezoid(1 + stride(k), -delta, depth, 0.0),
            axes.y,
            0.0,
            across,
        ));
        shaped.cut_other.push(Prism::new(
            frame,
            trapezoid(11 + stride(k), -c, socket_end, c),
            axes.y,
            0.0,
            across,
        ));
    }
    Ok(shaped)
}

/// A sliding dovetail: a tongue the whole length, `thickness` at the end
/// face and wider by the slope on each side towards its tip, `depth` into
/// the other part; its groove wider by the clearance on each side and past
/// the tip, and longer by it at both ends, routed as Router Edge routes a
/// path (mitcad#2604, step 6): a dovetail bit as wide as the groove's
/// bottom, its sides at the slope, along the middle of the groove on the
/// other part's face, each end stopped with the bit's round (outside the
/// other part where the groove runs out of it, cutting nothing more
/// there).
fn sliding(values: &Values, end: &EndFace, axes: &Axes) -> Result<Shaped, String> {
    let length = end.max[0] - end.min[0];
    let across = end.max[1] - end.min[1];
    let m = middle(end);
    let (thickness, depth, c) = (values.thickness, values.depth, values.clearance);
    if thickness > across + SLACK {
        return Err(format!(
            "the tongue ({} mm) is thicker than the end face ({} mm)",
            short_number(thickness),
            short_number(across)
        ));
    }
    let v = m[1] + values.offset[1];
    check_inside(end, &[[m[0], v]], [length, thickness])?;
    let slope = slope(values);
    let delta = (depth * 0.05).clamp(1e-3, 0.5);
    let half = |b: f64, grow: f64| thickness / 2.0 + grow + b * slope;
    let trapezoid = |first: u32, from: f64, to: f64, grow: f64| {
        polygon(
            first,
            &[
                [v - half(from, grow), from],
                [v - half(to, grow), to],
                [v + half(to, grow), to],
                [v + half(from, grow), from],
            ],
        )
    };
    Ok(Shaped {
        grow: vec![Prism::new(
            axes.along(end.min[0]),
            trapezoid(1, -delta, depth, 0.0),
            axes.x,
            0.0,
            length,
        )],
        routed: vec![sliding_groove(thickness, depth, c, slope, v, end, axes)],
        ..Shaped::default()
    })
}

/// A sliding dovetail's groove as a dovetail bit routes it: `thickness +
/// 2 c` wide at the face, the bit's sides at `slope` from its axis down to
/// `depth + c`, along y = `v` from `c` before the end face's start to `c`
/// past its end.
fn sliding_groove(
    thickness: f64,
    depth: f64,
    c: f64,
    slope: f64,
    v: f64,
    end: &EndFace,
    axes: &Axes,
) -> Routed {
    let deep = depth + c;
    Routed {
        bit: RouterBit {
            profile: RouterProfile::Dovetail,
            diameter: thickness + 2.0 * c + 2.0 * deep * slope,
            angle: slope.atan().to_degrees(),
            length: deep,
            ..RouterBit::default()
        },
        depth: deep,
        origin: axes.o,
        // The other part lies along +z: its face looks back along -z.
        normal: scale(axes.z, -1.0),
        start: axes.point(end.min[0] - c, v, 0.0),
        end: axes.point(end.max[0] + c, v, 0.0),
    }
}

/// A scarf `depth` long: the end face's part grows a wedge the whole
/// length, its whole thickness at the end face down to nothing at `depth`
/// (sloping from the side at -y to the side at +y; with `flip` the other
/// way); the other part loses the wedge with its sloped face moved the
/// clearance away.
fn scarf(values: &Values, end: &EndFace, axes: &Axes) -> Shaped {
    let length = end.max[0] - end.min[0];
    let across = end.max[1] - end.min[1];
    let (depth, c) = (values.depth, values.clearance);
    let (low, high) = if values.flip {
        (end.max[1], end.min[1])
    } else {
        (end.min[1], end.max[1])
    };
    let rise = high - low;
    let sign = rise.signum();
    let line = |b: f64| low + rise * b / depth;
    let delta = (depth * 0.05).clamp(1e-3, 0.5);
    // Its part inside the first part (before the end face) keeps to the
    // face's thickness, so that it adds nothing outside it.
    let wedge = polygon(
        1,
        &[
            [low, -delta],
            [high, -delta],
            [high, depth],
            [line(0.0), 0.0],
        ],
    );
    // The sloped face moved by the clearance across itself.
    let shift = sign * c * (depth * depth + across * across).sqrt() / depth;
    let beyond = high + sign;
    let top = (beyond + shift - low) * depth / rise;
    let hole = polygon(
        11,
        &[[line(-1.0) - shift, -1.0], [beyond, -1.0], [beyond, top]],
    );
    Shaped {
        grow: vec![Prism::new(
            axes.along(end.min[0]),
            wedge,
            axes.x,
            0.0,
            length,
        )],
        cut_other: vec![Prism::new(
            axes.along(end.min[0] - c),
            hole,
            axes.x,
            0.0,
            length + 2.0 * c,
        )],
        ..Shaped::default()
    }
}

/// The span along the line `from` + t (`to` - `from`) where `shape`'s
/// material begins first and ends last, as distances from `from`; None
/// when the line meets none of it.
fn span<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    from: [f64; 3],
    to: [f64; 3],
) -> Result<Option<[f64; 2]>, String> {
    let length = norm(sub(to, from));
    let crossings = kernel
        .segment_crossings(shape, from, to)
        .map_err(kernel_error)?;
    let enter = crossings.iter().find(|(_, enters)| *enters);
    let exit = crossings.iter().rev().find(|(_, enters)| !*enters);
    Ok(match (enter, exit) {
        (Some((a, _)), Some((b, _))) if b > a => Some([a * length, b * length]),
        _ => None,
    })
}

/// A cross lap: `face` is the first part's side the other part crosses
/// under or over. Where the other part crosses (measured along the face's
/// length at both edges and the middle, which must agree: the parts cross
/// square), the first part loses the half of the overlap away from its
/// face, the other part the half towards it (with `flip` the other way
/// round); each notch is wider than the other part by the clearance on
/// each side.
fn cross_lap<K: Kernel>(
    kernel: &K,
    values: &Values,
    end: &EndFace,
    axes: &Axes,
    first: &K::Shape,
    other: &K::Shape,
) -> Result<Shaped, String> {
    let m = middle(end);
    let across = end.max[1] - end.min[1];
    let c = values.clearance;
    // The first part's thickness under its face.
    let own = through_length(
        kernel,
        first,
        axes.point(m[0], m[1], 0.0),
        scale(axes.z, -1.0),
    )
    .map_err(kernel_error)?
    .ok_or("the cross lap's face must be a side of its part")?;
    // Where the other part crosses along the face's length.
    let (from, to) = (end.min[0] - 1.0, end.max[0] + 1.0);
    let mut range: Option<[f64; 2]> = None;
    for v in [end.min[1] + 0.05 * across, m[1], end.max[1] - 0.05 * across] {
        let [a, b] = span(
            kernel,
            other,
            axes.point(from, v, -own / 2.0),
            axes.point(to, v, -own / 2.0),
        )?
        .ok_or_else(not_reaching)?;
        let here = [from + a, from + b];
        match range {
            None => range = Some(here),
            Some(r) => {
                if (r[0] - here[0]).abs() > CROSS_SLACK || (r[1] - here[1]).abs() > CROSS_SLACK {
                    return Err("the parts of a cross lap must cross at right angles".to_owned());
                }
            }
        }
    }
    let [ua, ub] = range.ok_or_else(not_reaching)?;
    let uc = (ua + ub) / 2.0;
    // The other part's height along the face's normal there.
    let bounds = kernel
        .bounding_box(other)
        .map_err(kernel_error)?
        .ok_or_else(not_reaching)?;
    let reach = norm(sub(bounds.max, bounds.min)) + own + 1.0;
    let [low, high] = span(
        kernel,
        other,
        axes.point(uc, m[1], -reach),
        axes.point(uc, m[1], reach),
    )?
    .ok_or_else(not_reaching)?;
    let (other_low, other_high) = (low - reach, high - reach);
    let (bottom, top) = ((-own).max(other_low), other_high.min(0.0));
    if top - bottom <= SLACK {
        return Err(not_reaching());
    }
    let half = (bottom + top) / 2.0;
    let own_notch = rectangle(31, ub - ua + 2.0 * c, across + 2.0, 0.0, [uc, m[1]]);
    let other_notch = rectangle(11, ub - ua + 2.0, across + 2.0 * c, 0.0, [uc, m[1]]);
    let (own_range, other_range) = if values.flip {
        ([half, 1.0], [other_low - 1.0, half])
    } else {
        ([-own - 1.0, half], [half, other_high + 1.0])
    };
    let prism =
        |region: ProfileRegion, [a, b]: [f64; 2]| Prism::new(axes.face(), region, axes.z, a, b - a);
    Ok(Shaped {
        cut_body: vec![prism(own_notch, own_range)],
        cut_other: vec![prism(other_notch, other_range)],
        ..Shaped::default()
    })
}

/// Biscuits `depth` into each part: `count` lens-shaped plates
/// `thickness` thick (default 4 mm) of a blade of `diameter` (default
/// 100 mm), spaced along the end as loose pieces are; their slots in both
/// parts reach the clearance farther and are thicker by it on each side.
fn biscuits(values: &Values, end: &EndFace, axes: &Axes) -> Result<Shaped, String> {
    let radius = values.given.diameter.unwrap_or(BISCUIT_BLADE) / 2.0;
    let thickness = values.given.thickness.unwrap_or(BISCUIT_THICKNESS);
    let (sag, c) = (values.depth, values.clearance);
    if sag + c >= radius {
        return Err(format!(
            "the biscuit's depth ({} mm) must be less than the blade's radius ({} mm)",
            short_number(sag),
            short_number(radius)
        ));
    }
    let chord = 2.0 * (radius * radius - (radius - sag).powi(2)).sqrt();
    let centres = spaced(values, end, middle(end), [chord, thickness])?;
    let mut shaped = Shaped::default();
    for (k, [u, v]) in centres.into_iter().enumerate() {
        let slot = Prism::new(
            axes.across(v - thickness / 2.0 - c),
            lens(11 + stride(k), u, sag + c, radius),
            axes.y,
            0.0,
            thickness + 2.0 * c,
        );
        shaped.cut_other.push(slot.clone());
        shaped.cut_body.push(slot);
        shaped.pieces.push(Prism::new(
            axes.across(v - thickness / 2.0),
            lens(1 + stride(k), u, sag, radius),
            axes.y,
            0.0,
            thickness,
        ));
    }
    Ok(shaped)
}

/// Keys across a miter's outer corner: `face` is the first part's miter
/// face. The outer corner is the end of the face's length away from where
/// the parts lie (with `flip` the other end). Each key is `thickness`
/// thick across the face (`count` of them spaced across it as loose pieces
/// are along it), reaches `depth` in from the corner along the miter, and
/// is trimmed to the two parts' material; its kerf in both parts is thicker
/// by the clearance on each side and reaches it farther in.
fn miter_keys<K: Kernel>(
    kernel: &K,
    values: &Values,
    end: &EndFace,
    axes: &Axes,
    first: &K::Shape,
    other: &K::Shape,
) -> Result<Shaped, String> {
    let (depth, thickness, c) = (values.depth, values.thickness, values.clearance);
    let m = middle(end);
    // Where the two parts lie along the miter.
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for shape in [first, other] {
        if let Some(bounds) = kernel.bounding_box(shape).map_err(kernel_error)? {
            for corner in bounds.corners() {
                let u = dot(sub(corner, axes.o), axes.x);
                low = low.min(u);
                high = high.max(u);
            }
        }
    }
    let outer_at_max = ((low + high) / 2.0 < m[0]) != values.flip;
    let (corner, inward) = if outer_at_max {
        (end.max[0], -1.0)
    } else {
        (end.min[0], 1.0)
    };
    // The keys across the face.
    let n = values.count().unwrap_or(1);
    let across: Vec<f64> = if n <= 1 {
        vec![m[1] + values.offset[1]]
    } else {
        let [start, finish] = values.ends;
        let first_v = end.min[1] + start + thickness / 2.0;
        let last_v = end.max[1] - finish - thickness / 2.0;
        let pitch = (last_v - first_v) / (n - 1) as f64;
        if pitch < thickness + 2.0 * c + SLACK {
            return Err(format!(
                "the kerfs of the {n} keys overlap: {} mm across the face each with the \
                 clearance, their middles {} mm apart",
                short_number(thickness + 2.0 * c),
                short_number(pitch.max(0.0))
            ));
        }
        (0..n).map(|k| first_v + k as f64 * pitch).collect()
    };
    let centres: Vec<[f64; 2]> = across.iter().map(|v| [m[0], *v]).collect();
    check_inside(end, &centres, [0.0, thickness])?;
    if depth > end.max[0] - end.min[0] + SLACK {
        return Err(format!(
            "the keys ({} mm) reach past the miter ({} mm)",
            short_number(depth),
            short_number(end.max[0] - end.min[0])
        ));
    }
    // Wide enough across the joint for any corner of more than about 15°.
    let wide = 4.0 * depth + 2.0;
    let key = |first: u32, reach: f64| {
        polygon(
            first,
            &[
                [-wide, corner - inward],
                [wide, corner - inward],
                [wide, corner + inward * reach],
                [-wide, corner + inward * reach],
            ],
        )
    };
    let mut shaped = Shaped::default();
    for (k, v) in across.into_iter().enumerate() {
        let kerf = Prism::new(
            axes.across(v - thickness / 2.0 - c),
            key(11 + stride(k), depth + c),
            axes.y,
            0.0,
            thickness + 2.0 * c,
        );
        shaped.cut_other.push(kerf.clone());
        shaped.cut_body.push(kerf);
        shaped.trimmed.push(Prism::new(
            axes.across(v - thickness / 2.0),
            key(1 + stride(k), depth),
            axes.y,
            0.0,
            thickness,
        ));
    }
    Ok(shaped)
}

/// Pocket holes: `count` of them spaced along the end as loose pieces are,
/// each leaving the end face at its middle across (moved by
/// `offset_thickness`) and running back into the first part at `angle`
/// (default 15°) to its side at +y (with `flip` the side at -y): a pilot
/// of `pilot_diameter` (default 3.5 mm) `body_depth` (default 10 mm) long
/// from the end face, then a bore of `diameter` (default 9.5 mm) out of
/// that side; the pilot goes on `depth` into the other part for the screw.
fn pocket_holes(values: &Values, end: &EndFace, axes: &Axes) -> Result<Shaped, String> {
    let angle = values.given.angle.unwrap_or(POCKET_ANGLE);
    let bore = values.given.diameter.unwrap_or(POCKET_DIAMETER);
    let pilot = values.given.pilot_diameter.unwrap_or(POCKET_PILOT);
    let run = values.given.body_depth.unwrap_or(POCKET_PILOT_LENGTH);
    if pilot >= bore {
        return Err(format!(
            "the pocket hole's pilot ({} mm) must be narrower than its bore ({} mm)",
            short_number(pilot),
            short_number(bore)
        ));
    }
    let centres = spaced(values, end, middle(end), [bore, bore])?;
    let (side, face_v) = if values.flip {
        (-1.0, end.min[1])
    } else {
        (1.0, end.max[1])
    };
    let (sin, cos) = angle.sin_cos();
    let into = add(scale(axes.z, -cos), scale(axes.y, side * sin));
    let mut shaped = Shaped::default();
    for (k, [u, v]) in centres.into_iter().enumerate() {
        // Along the hole from the end face to the part's side.
        let out = (face_v - v) * side / sin;
        if out <= run + SLACK {
            return Err(format!(
                "the pocket hole's pilot ({} mm) must end before the hole reaches the part's \
                 side ({} mm along it)",
                short_number(run),
                short_number(out)
            ));
        }
        let frame = SketchFrame {
            origin: axes.point(u, v, 0.0),
            x_axis: axes.x,
            y_axis: cross(into, axes.x),
        };
        let pilot_hole = Prism::new(
            frame,
            circle(11 + stride(k), pilot, [0.0, 0.0]),
            into,
            -values.depth,
            values.depth + run,
        );
        // On past the side until the whole bore is out of it.
        let bore_hole = Prism::new(
            frame,
            circle(12 + stride(k), bore, [0.0, 0.0]),
            into,
            run,
            out - run + bore / angle.tan() + bore,
        );
        shaped.cut_other.push(pilot_hole.clone());
        shaped.cut_body.push(pilot_hole);
        shaped.cut_body.push(bore_hole);
    }
    Ok(shaped)
}

/// Builds a shaped joint: the other part's cuts first (a joint that
/// reaches nothing is refused as such), then the end face's part's cuts or
/// what joins it, then the loose pieces.
/// Each part's changes go to its component (mitcad#2825, [`Part::settle`]).
pub(super) fn run<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    shaped: Shaped,
    first_part: &Part<K::Shape>,
    other_part: &Part<K::Shape>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (first, other) = (&first_part.shape, &other_part.shape);
    let mut owners = BTreeMap::new();
    debug_assert!(shaped.grow.is_empty() || shaped.cut_body.is_empty());
    let build = |ctx: &EvalContext<'_, K>, prisms: &[Prism]| -> Result<Option<K::Shape>, String> {
        if prisms.is_empty() {
            return Ok(None);
        }
        let mut shapes = Vec::with_capacity(prisms.len());
        for prism in prisms {
            shapes.push(prism.shape(ctx)?);
        }
        one_shape(ctx.kernel, shapes).map(Some)
    };
    // (apply_tool's words for a tool that touches none of its bodies.)
    let missed = "the joint does not cut into any participant body";
    let mut changes = Vec::new();
    // The other part's cuts: its prisms and its routed grooves together.
    let mut hole_shapes = Vec::with_capacity(shaped.cut_other.len() + shaped.routed.len());
    for prism in &shaped.cut_other {
        hole_shapes.push(prism.shape(ctx)?);
    }
    for groove in &shaped.routed {
        hole_shapes.push(groove.shape(ctx)?);
    }
    let holes = if hole_shapes.is_empty() {
        None
    } else {
        Some(one_shape(ctx.kernel, hole_shapes)?)
    };
    if let Some(holes) = &holes {
        let cut = apply_tool(
            ctx,
            BooleanOp::Cut,
            &[(other_part.uid, other.clone())],
            holes,
            "joint",
        )
        .map_err(|e| if e == missed { not_reaching() } else { e })?;
        changes.extend(other_part.settle(ctx.kernel, cut, &mut owners)?);
    }
    if let Some(cut) = build(ctx, &shaped.cut_body)? {
        let cut = apply_tool(
            ctx,
            BooleanOp::Cut,
            &[(first_part.uid, first.clone())],
            &cut,
            "joint",
        )
        .map_err(|e| {
            if e == missed {
                "the joint's holes do not go into the end face's part".to_owned()
            } else {
                e
            }
        })?;
        changes.extend(first_part.settle(ctx.kernel, cut, &mut owners)?);
    }
    if let Some(grown) = build(ctx, &shaped.grow)? {
        let joined = apply_tool(
            ctx,
            BooleanOp::Join,
            &[(first_part.uid, first.clone())],
            &grown,
            "joint",
        )?;
        changes.extend(first_part.settle(ctx.kernel, joined, &mut owners)?);
    }
    for piece in &shaped.pieces {
        let shape = piece.shape(ctx)?;
        changes.push(BodyChange::Set(ctx.new_body(), shape));
    }
    for piece in &shaped.trimmed {
        let shape = piece.shape(ctx)?;
        let inside = ctx
            .boolean(BooleanOp::Intersect, &[first, other], &shape)
            .map_err(|e| e.to_string())?;
        let mut parts = inside.pieces.into_iter().map(|piece| piece.shape);
        let Some(mut key) = parts.next() else {
            return Err("the key does not reach the parts".to_owned());
        };
        let mut apart = Vec::new();
        for part in parts {
            let joined = ctx
                .boolean(BooleanOp::Join, &[&key], &part)
                .map_err(|e| e.to_string())?;
            let mut pieces = joined.pieces.into_iter().map(|piece| piece.shape);
            key = pieces
                .next()
                .ok_or("the key's pieces in the two parts do not join")?;
            apart.extend(pieces);
        }
        changes.push(BodyChange::Set(ctx.new_body(), key));
        for piece in apart {
            changes.push(BodyChange::Set(ctx.new_body(), piece));
        }
    }
    Ok(FeatureOutput {
        changes,
        owners,
        tool: holes,
        ..FeatureOutput::default()
    })
}

#[cfg(test)]
mod tests {
    use super::super::Given;
    use super::*;
    use crate::kernel::Curve3;

    fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
        Curve3::Line { start, end }
    }

    /// Mortise and Tenon's 20 x 60 end face at x = 0 (y 0 to 20, z 0 to
    /// 60), facing +X: its length along z from -30 to 30, its thickness
    /// along -y from -10 to 10.
    fn end_face() -> EndFace {
        let curves = [
            line([0.0, 0.0, 0.0], [0.0, 20.0, 0.0]),
            line([0.0, 20.0, 0.0], [0.0, 20.0, 60.0]),
            line([0.0, 20.0, 60.0], [0.0, 0.0, 60.0]),
            line([0.0, 0.0, 60.0], [0.0, 0.0, 0.0]),
        ];
        EndFace::new([0.0, 10.0, 30.0], [1.0, 0.0, 0.0], &curves, false).unwrap()
    }

    fn values(kind: WoodJointKind) -> Values {
        Values {
            kind,
            depth: 20.0,
            body_depth: 20.0,
            width: 0.0,
            thickness: 0.0,
            diameter: 0.0,
            offset: [0.0, 0.0],
            count: None,
            ends: [0.0, 0.0],
            flip: false,
            clearance: 0.1,
            given: Given::default(),
        }
    }

    /// The starts of a region's segments.
    fn starts(region: &ProfileRegion) -> Vec<[f64; 2]> {
        region.loops[0]
            .segments
            .iter()
            .map(|s| match s.geometry {
                SegmentGeometry::Line { start, .. } => start,
                _ => panic!("not a line"),
            })
            .collect()
    }

    #[test]
    fn polygons_run_counter_clockwise() {
        let region = polygon(1, &[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]);
        assert_eq!(starts(&region)[0], [1.0, 0.0]);
        assert_eq!(
            region.loops[0].segments[0].key,
            SegmentKey::between(curve(1), curve(4), curve(2))
        );
    }

    #[test]
    fn dovetails_flare_towards_their_tips_and_leave_pins() {
        let end = end_face();
        let axes = Axes::of(&end);
        let mut v = values(WoodJointKind::DovetailThrough);
        v.count = Some(2.0);
        v.given.width = Some(10.0);
        let shaped = dovetails(&v, &end, &axes, 20.0, true).unwrap();
        assert_eq!((shaped.grow.len(), shaped.cut_other.len()), (2, 2));
        // The first tail: 10 wide at the end face around -15 along the
        // length, 15 at its tip 20 in (a slope of 1 in 8 on each side).
        let tail = starts(&shaped.grow[0].region);
        assert!(tail.contains(&[20.0, -22.5]), "{tail:?}");
        assert!(tail.contains(&[20.0, -7.5]), "{tail:?}");
        assert_eq!(shaped.grow[0].direction, axes.y);
        assert_eq!(shaped.grow[0].distance, 20.0);
        // Its socket: 0.1 wider on each side, 1.1 past the far face.
        let socket = starts(&shaped.cut_other[0].region);
        assert!(
            socket
                .iter()
                .any(|p| (p[0] - 21.1).abs() < 1e-9 && (p[1] - (-15.0 - 7.7375)).abs() < 1e-9),
            "{socket:?}"
        );
        v.given.width = Some(25.0);
        assert_eq!(
            dovetails(&v, &end, &axes, 20.0, true).unwrap_err(),
            "the dovetails' wide ends (30.2 mm with the clearance) leave no pins between them \
             (30 mm apart)"
        );
    }

    #[test]
    fn a_sliding_dovetail_runs_the_whole_length() {
        let end = end_face();
        let axes = Axes::of(&end);
        let mut v = values(WoodJointKind::DovetailSliding);
        v.thickness = 8.0;
        v.depth = 10.0;
        let shaped = sliding(&v, &end, &axes).unwrap();
        assert_eq!(shaped.grow[0].distance, 60.0);
        // The groove routed by a dovetail bit 8.2 + 2 x 10.1 x 0.125 =
        // 10.725 across its tip, its sides at the slope, 10.1 deep, along
        // 60.2: the end face's 60 and the clearance at both ends.
        assert!(shaped.cut_other.is_empty());
        let groove = &shaped.routed[0];
        assert!((norm(sub(groove.end, groove.start)) - 60.2).abs() < 1e-9);
        assert!((groove.bit.diameter - 10.725).abs() < 1e-9, "{groove:?}");
        assert!((groove.depth - 10.1).abs() < 1e-9);
        assert!((groove.bit.angle - 0.125f64.atan().to_degrees()).abs() < 1e-9);
        groove.bit.check().unwrap();
        // The bit narrows to the groove's 8.2 at the face.
        let top = groove.bit.diameter / 2.0 - groove.depth * 0.125;
        assert!((top - 4.1).abs() < 1e-9);
        let tongue = starts(&shaped.grow[0].region);
        assert!(tongue.contains(&[-5.25, 10.0]), "{tongue:?}");
        assert!(tongue.contains(&[5.25, 10.0]), "{tongue:?}");
    }

    #[test]
    fn a_scarf_slopes_across_the_whole_thickness() {
        let end = end_face();
        let axes = Axes::of(&end);
        let mut v = values(WoodJointKind::Scarf);
        v.depth = 80.0;
        let shaped = scarf(&v, &end, &axes);
        // Inside the rail it keeps to the face's thickness (-10 to 10),
        // from the end face it slopes up to nothing at 80.
        assert_eq!(
            starts(&shaped.grow[0].region),
            vec![[-10.0, -0.5], [10.0, -0.5], [10.0, 80.0], [-10.0, 0.0]]
        );
        v.flip = true;
        let flipped = scarf(&v, &end, &axes);
        assert!(starts(&flipped.grow[0].region).contains(&[-10.0, 80.0]));
    }

    #[test]
    fn biscuits_are_lenses_in_both_parts() {
        let end = end_face();
        let axes = Axes::of(&end);
        let mut v = values(WoodJointKind::Biscuit);
        v.depth = 8.0;
        let shaped = biscuits(&v, &end, &axes).unwrap();
        assert_eq!(
            (
                shaped.cut_other.len(),
                shaped.cut_body.len(),
                shaped.pieces.len()
            ),
            (1, 1, 1)
        );
        // The slot 4.2 thick from 2.1 to the side of the middle.
        let origin = shaped.cut_other[0].frame.origin;
        assert!((origin[1] - 12.1).abs() < 1e-9 && origin[0] == 0.0 && origin[2] == 30.0);
        assert!((shaped.cut_other[0].distance - 4.2).abs() < 1e-9);
        assert_eq!(shaped.pieces[0].distance, 4.0);
        v.depth = 50.0;
        assert_eq!(
            biscuits(&v, &end, &axes).unwrap_err(),
            "the biscuit's depth (50 mm) must be less than the blade's radius (50 mm)"
        );
    }

    #[test]
    fn a_pocket_hole_runs_from_the_end_out_of_the_side() {
        let end = end_face();
        let axes = Axes::of(&end);
        let mut v = values(WoodJointKind::PocketHole);
        v.depth = 25.0;
        let shaped = pocket_holes(&v, &end, &axes).unwrap();
        assert_eq!((shaped.cut_body.len(), shaped.cut_other.len()), (2, 1));
        let pilot = &shaped.cut_other[0];
        assert_eq!((pilot.start, pilot.distance), (-25.0, 35.0));
        // Back into the part (-x) and towards its side at +y (-Y).
        let (sin, cos) = POCKET_ANGLE.sin_cos();
        assert!((pilot.direction[0] + cos).abs() < 1e-12);
        assert!((pilot.direction[1] + sin).abs() < 1e-12);
        v.given.body_depth = Some(40.0);
        assert_eq!(
            pocket_holes(&v, &end, &axes).unwrap_err(),
            "the pocket hole's pilot (40 mm) must end before the hole reaches the part's side \
             (38.637 mm along it)"
        );
    }
}
