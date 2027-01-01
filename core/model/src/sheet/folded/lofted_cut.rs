// SPDX-License-Identifier: MIT
//! Holes and cuts in a Lofted Flange's sheet made by ordinary features (a
//! hole, an extrusion cutting, mitcad#2560): the sheet follows them, so its
//! Flat Pattern shows them where they lie laid flat.
//!
//! - The cut's walls are the result's faces that are not the sheet's own
//!   (the lofted flange's, its flanges' and hems', mitcad#2575). Their
//!   edges on the front of the sheet (every sample on the transition's
//!   front, within 0.1 µm) are laid into the chart: on a flat facet
//!   exactly, by the facet's own map (a circle stays a circle), elsewhere
//!   through the rulings' triangles, as a spline through 65 laid points
//!   with their tangents. Edges laid on the chart's boundary already are
//!   earlier cuts' and are left as they are.
//! - The walls must run through the thickness at right angles to the
//!   sheet: every front edge moved the thickness along the material
//!   direction lies on one of the walls' edges on the back (within the
//!   import tolerance, 0.01 mm). A pocket, a slanted cut or material added
//!   is refused in words.
//! - The front edges join into closed loops (holes and cut-outs) and open
//!   chains whose ends lie on the chart's boundary (notches, cuts that
//!   reach the sheet's edge, mitcad#2575). An open chain takes the material
//!   on the side the result has none (a point beside its middle, half the
//!   thickness deep, classified in the result), closed along the chart's
//!   boundary on that side, from chain to chain (a joining line or a
//!   boundary piece within the sheet's tolerance of 0.1 nm left out: its
//!   ends are one vertex of the sheet's face, mitcad#5373). All of them are taken out
//!   of the chart in one sheet trim keeping the chart's other curves; a cut
//!   that would part the sheet in pieces is refused in words.
//! - The body stays the feature's result: the lofted flange's body is not
//!   built from its chart.
//!
//! A Sheet Cut on a lofted flange's sheet (mitcad#2575) is the same: its
//! profiles cut through the thickness at right angles to the flat facet
//! whose front or back their sketch lies on (developed), or swept along
//! the sketch's normal (straight), and the sheet follows the result.
//!
//! A Contour Roll's sheet of its own (mitcad#5356) takes cuts the same way
//! ([`Developed`]): its cut's front edges are laid into the rolled blank
//! by the chart's own map (a line where they lie on one there, otherwise a
//! spline), and a developed Sheet Cut is drawn on the front or the back of
//! a flat region of the roll, a line of its profile at right angles to its
//! axis, or on a curved region (mitcad#5373): wrapped onto the cylinder or
//! cone its sketch touches and sunk through the thickness along its
//! normals ([`Through::Wrapped`]).
//!
//! A sheet with a Swept Flange (mitcad#6670) takes them on the flange and on
//! its flat panels, as a joined roll's does. The flange starts in the plane
//! of the face it is formed from, so an edge of a cut can run from one onto
//! the other: it is divided where it crosses the path ([`parted`]), and
//! each part laid into its own chart.
//!
//! Fillet and Chamfer on a thickness edge (mitcad#5373) come here as any
//! ordinary feature's change: their faces through the thickness at a
//! corner of a flat facet or region are square to the sheet, and the blank
//! loses the rounded or bevelled corner.

use mitcad_vec3::{add, distance, dot, scale, sub};

use super::*;
use crate::features::sheet_cut::SheetCutDef;
use crate::kernel::{Curve3, KernelError};
use crate::sheet::BoundedCurve2Ext;
use crate::sheet::folded::swept_map::SweptMap;

/// Why a lofted flange's sheet does not follow an ordinary feature.
pub(crate) enum Refused {
    /// The kernel cannot read the result's faces.
    Unsupported,
    Because(String),
}

impl From<String> for Refused {
    fn from(reason: String) -> Self {
        Self::Because(reason)
    }
}

impl From<&str> for Refused {
    fn from(reason: &str) -> Self {
        Self::Because(reason.into())
    }
}

fn kernel<T>(result: Result<T, KernelError>) -> Result<T, Refused> {
    result.map_err(|e| match e {
        KernelError::Unsupported(_) => Refused::Unsupported,
        other => Refused::Because(other.to_string()),
    })
}

/// A point this near the front or the back lies on it (mm).
const ON: f64 = 1e-4;
/// A wall meets the back this near where its front edge moved through the
/// thickness lies (mm; the imports' geometric tolerance, mitcad#224).
const SQUARE: f64 = 0.01;
/// The samples of an edge (and its spline's stations in the chart).
const SAMPLES: usize = 64;

/// The chart a sheet's cuts are laid into, whose body is its feature's
/// result rather than the sheet construction's: a Lofted Flange's
/// transition, or a Contour Roll's rolled blank (mitcad#5356), which takes
/// holes and cuts through its thickness the same way. A roll joined to a
/// sheet's edge (mitcad#5792) has the sheet's flat panels beside its blank:
/// each of them takes them too, laid into its own chart.
#[derive(Debug, Clone)]
enum Developed {
    Lofted(LoftedEmbedding),
    Rolled(RolledEmbedding),
    /// A Swept Flange (mitcad#6670).
    Swept(Box<SweptMap>),
    /// A flat panel of the sheet a contour roll joins (mitcad#5792): its
    /// front's frame, its material along the frame's normal (1) or against
    /// it (-1), and its material regions as polygons in its chart, which a
    /// point of it lies on or beside. Of a sheet with a Swept Flange
    /// (mitcad#6670) `beside` is the flange, whose own points in the panel's
    /// plane are not the panel's.
    Plane {
        frame: SketchFrame,
        sign: f64,
        area: Vec<Vec<Vec<[f64; 2]>>>,
        beside: Option<Box<SweptMap>>,
    },
}

/// A body point located on a [`Developed`] chart.
#[derive(Debug, Clone, Copy)]
struct On {
    chart: [f64; 2],
    depth: f64,
    front_to_back: V3,
}

impl Developed {
    /// The chart's index in the sheet, its panel and its surface.
    fn of(state: &SheetState) -> Result<(usize, PanelId, Self), String> {
        let none = || {
            "the sheet has no lofted flange's, contour roll's or swept flange's chart".to_owned()
        };
        let index = state
            .charts
            .iter()
            .position(|p| {
                matches!(
                    p.embedding,
                    SheetEmbedding::Lofted(_)
                        | SheetEmbedding::Rolled(_)
                        | SheetEmbedding::Swept(_)
                )
            })
            .ok_or_else(none)?;
        let patch = &state.charts[index];
        let SheetDomainRef::Panel(panel) = patch.domain else {
            return Err("the lofted flange's chart is not a panel".into());
        };
        let surface = match &patch.embedding {
            SheetEmbedding::Lofted(l) => Self::Lofted(l.clone()),
            SheetEmbedding::Rolled(r) => Self::Rolled(r.clone()),
            SheetEmbedding::Swept(e) => Self::Swept(Box::new(SweptMap::new(e)?)),
            _ => return Err(none()),
        };
        Ok((index, panel, surface))
    }

    /// Every chart of a sheet a cut is laid into, with its panel: the
    /// lofted flange's or the roll's ([`Self::of`]), and for a roll joined
    /// to a sheet's edge (mitcad#5792) each flat panel of that sheet too, as
    /// for a Swept Flange (mitcad#6670).
    fn all(state: &SheetState) -> Result<Vec<(PanelId, Self)>, String> {
        let (index, panel, surface) = Self::of(state)?;
        let joined = matches!(surface, Self::Rolled(_) | Self::Swept(_)) && state.charts.len() > 1;
        let beside = match &surface {
            Self::Swept(map) => Some(map.clone()),
            _ => None,
        };
        let mut out = vec![(panel, surface)];
        if !joined {
            return Ok(out);
        }
        for (i, patch) in state.charts.iter().enumerate() {
            if i == index {
                continue;
            }
            if let (
                SheetDomainRef::Panel(id),
                SheetEmbedding::Plane {
                    front_frame,
                    front_to_back_sign,
                },
            ) = (patch.domain, &patch.embedding)
            {
                out.push((
                    id,
                    Self::Plane {
                        frame: *front_frame,
                        sign: front_to_back_sign.sign(),
                        area: material_areas(&patch.regions)?,
                        beside: beside.clone(),
                    },
                ));
            }
        }
        Ok(out)
    }

    /// The chart of `panel` among [`Self::all`]'s (mitcad#5792: a corner of
    /// a joined roll's sheet lies on the roll or on a flat panel).
    fn of_panel(state: &SheetState, panel: PanelId) -> Result<Self, String> {
        Self::all(state)?
            .into_iter()
            .find(|(id, _)| *id == panel)
            .map(|(_, surface)| surface)
            .ok_or_else(|| "the corner is not on a face of the sheet a cut is laid into".to_owned())
    }

    /// The refusal of a change that adds material (each refusal whole, so
    /// that the model messages' catalogs hold it).
    fn adds_material(&self) -> &'static str {
        match self {
            Self::Lofted(_) => {
                "it adds material to the sheet: a lofted flange's sheet takes holes and cuts \
                 through its thickness"
            }
            Self::Rolled(_) => {
                "it adds material to the sheet: a contour roll's sheet takes holes and cuts \
                 through its thickness"
            }
            Self::Swept(_)
            | Self::Plane {
                beside: Some(_), ..
            } => {
                "it adds material to the sheet: a sheet with a swept flange takes holes and cuts \
                 through its thickness"
            }
            Self::Plane { .. } => {
                "it adds material to the sheet: a contour roll joined to a sheet takes holes and \
                 cuts through its thickness"
            }
        }
    }

    /// The refusal of a cut whose walls are not square to the sheet.
    fn slanted(&self) -> &'static str {
        match self {
            Self::Lofted(_) => {
                "a cut in a lofted flange's sheet runs through its thickness at right angles to \
                 it: this one is slanted, or does not go through"
            }
            Self::Rolled(_) => {
                "a cut in a contour roll's sheet runs through its thickness at right angles to \
                 it: this one is slanted, or does not go through"
            }
            Self::Swept(_)
            | Self::Plane {
                beside: Some(_), ..
            } => {
                "a cut in a sheet with a swept flange runs through its thickness at right angles \
                 to it: this one is slanted, or does not go through"
            }
            Self::Plane { .. } => {
                "a cut in the sheet a contour roll joins runs through its thickness at right \
                 angles to it: this one is slanted, or does not go through"
            }
        }
    }

    /// The refusal of a change that takes the whole sheet away.
    fn removes_all(&self) -> &'static str {
        match self {
            Self::Lofted(_) => "it removes all of the lofted flange's sheet",
            Self::Rolled(_) => "it removes all of the contour roll's sheet",
            Self::Swept(_) => "it removes all of the swept flange",
            Self::Plane {
                beside: Some(_), ..
            } => "it removes all of a flat face of the sheet with the swept flange",
            Self::Plane { .. } => {
                "it removes all of a flat face of the sheet the contour roll joins"
            }
        }
    }

    /// The refusal of a change that parts the sheet.
    fn parts(&self) -> &'static str {
        match self {
            Self::Lofted(_) => {
                "it parts the lofted flange's sheet in pieces: its sheet stays one piece"
            }
            Self::Rolled(_) => {
                "it parts the contour roll's sheet in pieces: its sheet stays one piece"
            }
            Self::Swept(_) => "it parts the swept flange in pieces: the flange stays one piece",
            Self::Plane {
                beside: Some(_), ..
            } => {
                "it parts a flat face of the sheet with the swept flange in pieces: the face \
                 stays one piece"
            }
            Self::Plane { .. } => {
                "it parts a flat face of the sheet the contour roll joins in pieces: the sheet \
                 stays one piece"
            }
        }
    }

    /// The refusal of a Sheet Cut that parts the sheet.
    fn cut_parts(&self) -> &'static str {
        match self {
            Self::Lofted(_) => {
                "the cut parts the lofted flange's sheet in pieces: its sheet stays one piece"
            }
            Self::Rolled(_) => {
                "the cut parts the contour roll's sheet in pieces: its sheet stays one piece"
            }
            Self::Swept(_)
            | Self::Plane {
                beside: Some(_), ..
            } => {
                "the cut parts the sheet with the swept flange in pieces: the sheet stays one \
                 piece"
            }
            Self::Plane { .. } => {
                "the cut parts a flat face of the sheet the contour roll joins in pieces: the \
                 sheet stays one piece"
            }
        }
    }

    /// A point of the body on the chart, nearest to `target` behind the
    /// front (on a lofted flange within `slack` beside the transition, on
    /// a roll on the section through the point, within [`ON`] of the
    /// profile's normal: not past its ends; on a flat panel of the sheet a
    /// roll joins on its material or within `slack` beside it).
    fn locate(&self, p: V3, target: f64, slack: f64) -> Option<On> {
        match self {
            Self::Lofted(l) => bend_located(l, p, target, slack).map(|at| On {
                chart: at.chart,
                depth: at.depth,
                // On a fold's bend the material direction turns from
                // ruling to ruling (mitcad#5792).
                front_to_back: bend_normal(l, at.chart)
                    .filter(|n| dot(*n, at.front_to_back) > 0.0)
                    .unwrap_or(at.front_to_back),
            }),
            Self::Rolled(r) => {
                let (chart, depth) = r.coordinates(p)?;
                if distance(r.point(chart, depth), p) > ON {
                    return None;
                }
                let [_, _, _, front_to_back] = r.tangent(chart)?;
                Some(On {
                    chart,
                    depth,
                    front_to_back,
                })
            }
            Self::Swept(map) => {
                let (chart, depth) = map.coordinates(p)?;
                if distance(map.point(chart, depth)?, p) > ON {
                    return None;
                }
                let [_, _, _, front_to_back] = map.tangent(chart)?;
                Some(On {
                    chart,
                    depth,
                    front_to_back,
                })
            }
            Self::Plane {
                frame,
                sign,
                area,
                beside,
            } => {
                let d = sub(p, frame.origin);
                let chart = [dot(d, frame.x_axis), dot(d, frame.y_axis)];
                let front_to_back = scale(frame.normal(), *sign);
                // Beside a swept flange only what is not the flange's.
                let slack = match beside {
                    Some(map) if past_path(map, p, PAST_PATH) => return None,
                    Some(_) => slack.min(SQUARE),
                    None => slack,
                };
                let on = area.iter().any(|loops| in_area(loops, chart))
                    || area
                        .iter()
                        .flatten()
                        .any(|lp| polygon_distance(lp, chart) <= slack);
                on.then_some(On {
                    chart,
                    depth: dot(d, front_to_back),
                    front_to_back,
                })
            }
        }
    }

    /// The body point of a chart point `depth` behind the front.
    fn point(&self, chart: [f64; 2], depth: f64) -> V3 {
        match self {
            Self::Lofted(l) => super::chart_point(l, chart, depth),
            Self::Rolled(r) => r.point(chart, depth),
            Self::Swept(map) => map.point(chart, depth).unwrap_or([f64::NAN; 3]),
            Self::Plane { frame, sign, .. } => add(
                add(
                    frame.origin,
                    add(scale(frame.x_axis, chart[0]), scale(frame.y_axis, chart[1])),
                ),
                scale(frame.normal(), sign * depth),
            ),
        }
    }
}

/// Whether a point of the body lies on a swept flange, more than `by` off
/// the path it starts at (mitcad#6670).
fn past_path(map: &SweptMap, p: V3, by: f64) -> bool {
    map.coordinates(p).is_some_and(|(chart, depth)| {
        map.point(chart, depth)
            .is_some_and(|q| distance(p, q) <= ON)
            && map.distance_at(chart).is_some_and(|s| s > by)
    })
}

/// A point farther than this (mm) from the path is a swept flange's alone.
const PAST_PATH: f64 = 1e-7;
/// Where an edge crosses the path it is divided this near (mm) to it: its two
/// parts then end on the path within much less than the tolerance the sheet's
/// faces take their ends as one vertex with.
const AT_PATH: f64 = 1e-11;

/// An edge of a cut on a sheet with a swept flange (`charts`, the flange's
/// first) in the parts that lie on the flange and beside it (mitcad#6670):
/// divided where it crosses the path, each the edge itself with its share
/// `[from, to]` of its parameter. Whole on any other sheet.
fn parted(charts: &[(PanelId, Developed)], curve: &Curve3) -> Vec<[f64; 2]> {
    let whole = vec![[0.0, 1.0]];
    let Some((_, Developed::Swept(map))) = charts.first() else {
        return whole;
    };
    let on = |s: f64, by: f64| point_at(curve, s).is_some_and(|p| past_path(map, p, by));
    let mut cuts = vec![0.0];
    let mut last = on(0.0, PAST_PATH);
    // (The first and the last sample may lie on the path itself.)
    for i in 1..=SAMPLES {
        let (s0, s1) = ((i - 1) as f64 / SAMPLES as f64, i as f64 / SAMPLES as f64);
        let now = on(s1, PAST_PATH);
        if now != last {
            let (mut a, mut b) = (s0, s1);
            for _ in 0..60 {
                let middle = 0.5 * (a + b);
                if on(middle, AT_PATH) == last {
                    a = middle;
                } else {
                    b = middle;
                }
            }
            cuts.push(0.5 * (a + b));
            last = now;
        }
    }
    cuts.push(1.0);
    let parts: Vec<[f64; 2]> = cuts
        .windows(2)
        .filter(|w| w[1] - w[0] > 1e-9)
        .map(|w| [w[0], w[1]])
        .collect();
    if parts.is_empty() { whole } else { parts }
}

/// The distance from a point to a closed polygon's edges.
fn polygon_distance(polygon: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let n = polygon.len();
    (0..n)
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            let s = if l2 > 0.0 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a[0] + s * d[0] - p[0]).hypot(a[1] + s * d[1] - p[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// The points of an edge's part `[from, to]` at `SAMPLES + 1` equal steps
/// of its parameter, None for a point or a helix.
fn sampled(curve: &Curve3, [from, to]: [f64; 2]) -> Option<Vec<V3>> {
    (0..=SAMPLES)
        .map(|i| point_at(curve, from + (to - from) * i as f64 / SAMPLES as f64))
        .collect()
}

/// The point of an edge at the share `s` of its parameter.
fn point_at(curve: &Curve3, s: f64) -> Option<V3> {
    use crate::features::path::{bspline_point, conic_point};
    Some(match curve {
        Curve3::Line { start, end } => add(*start, scale(sub(*end, *start), s)),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let (a, b) = if *closed {
                (0.0, std::f64::consts::TAU)
            } else {
                (*start, *end)
            };
            conic_point(*center, *normal, *x_axis, (*major, *minor), a + (b - a) * s)
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let p = *degree as usize;
            if p == 0 || poles.len() <= p || knots.len() != poles.len() + p + 1 {
                return None;
            }
            let (t0, t1) = (knots[p], knots[poles.len()]);
            bspline_point(p, poles, weights, knots, t0 + (t1 - t0) * s)
        }
        Curve3::Point(_) | Curve3::Helix { .. } => return None,
    })
}

/// The distance from a point to a polyline whose ends go on `reach`
/// further along its first and last segments (mitcad#2575: a wall of a
/// notch meets the transition's walls along its profiles, which the mitres
/// at the folds set off at the back, so its back edge ends a little short
/// of or past where its front edge's end lies through the thickness).
fn to_polyline(p: V3, points: &[V3], reach: f64) -> f64 {
    let mut best = f64::INFINITY;
    let last = points.len().saturating_sub(2);
    for (k, w) in points.windows(2).enumerate() {
        let d = sub(w[1], w[0]);
        let l2 = dot(d, d);
        let s = if l2 > 0.0 {
            let length = l2.sqrt();
            let lo = if k == 0 { -reach / length } else { 0.0 };
            let hi = if k == last { 1.0 + reach / length } else { 1.0 };
            (dot(sub(p, w[0]), d) / l2).clamp(lo, hi)
        } else {
            0.0
        };
        best = best.min(distance(add(w[0], scale(d, s)), p));
    }
    best
}

/// A front edge laid into the chart: on a lofted flange exactly by a
/// facet's map where every point of it lies on that facet, on a contour
/// roll as a line where its points lie on one in the chart (mitcad#5356),
/// otherwise a spline through its points laid flat one by one. `part` is
/// the share of the edge's parameter laid ([`parted`]), `points` its points.
fn charted(
    surface: &Developed,
    curve: &Curve3,
    [from, to]: [f64; 2],
    points: &[V3],
    slack: f64,
) -> Result<SegmentGeometry, String> {
    let lost = || "an edge of the cut could not be laid flat with the sheet".to_owned();
    // A flat panel of the sheet a roll joins (mitcad#5792): exactly.
    if let Developed::Plane { frame, .. } = surface {
        let whole = crate::sheet::rederive::planar_curve(curve, frame)?;
        if [from, to] == [0.0, 1.0] {
            return Ok(whole);
        }
        // The part of it that runs through the part's middle (mitcad#6670).
        let flat = |p: &V3| {
            let d = sub(*p, frame.origin);
            [dot(d, frame.x_axis), dot(d, frame.y_axis)]
        };
        let (Some(a), Some(m), Some(b)) =
            (points.first(), points.get(points.len() / 2), points.last())
        else {
            return Err(lost());
        };
        return planar_part(&whole, [flat(a), flat(m), flat(b)]);
    }
    if let Developed::Lofted(l) = surface {
        let at = |p: V3| located(l, p, 0.0, slack).ok_or_else(lost);
        let middle = at(points[points.len() / 2])?;
        let frame = middle.frame;
        let mut one_facet = true;
        for p in points {
            let here = at(*p)?;
            let d = sub(*p, frame.origin);
            let by_frame = [dot(d, frame.x_axis), dot(d, frame.y_axis)];
            if (by_frame[0] - here.chart[0]).hypot(by_frame[1] - here.chart[1]) > 1e-7 {
                one_facet = false;
                break;
            }
        }
        if one_facet {
            return crate::sheet::rederive::planar_curve(curve, &frame);
        }
    }
    let at = |p: V3| surface.locate(p, 0.0, slack).ok_or_else(lost);
    let chart: Vec<[f64; 2]> = points
        .iter()
        .map(|p| at(*p).map(|a| a.chart))
        .collect::<Result<_, _>>()?;
    if matches!(surface, Developed::Rolled(_) | Developed::Swept(_))
        && let Some(line) = chart_line(&chart)
    {
        return Ok(line);
    }
    let h = 1e-5;
    let mut derivatives = Vec::with_capacity(chart.len());
    for i in 0..chart.len() {
        let s = i as f64 / SAMPLES as f64;
        let (s0, s1) = ((s - h).max(0.0), (s + h).min(1.0));
        let p0 = point_at(curve, from + s0 * (to - from)).ok_or_else(lost)?;
        let p1 = point_at(curve, from + s1 * (to - from)).ok_or_else(lost)?;
        let (c0, c1) = (at(p0)?.chart, at(p1)?.chart);
        derivatives.push([(c1[0] - c0[0]) / (s1 - s0), (c1[1] - c0[1]) / (s1 - s0)]);
    }
    Ok(super::geometry::chart_spline(&chart, &derivatives))
}

/// The part of a plane curve from its point `a` to its point `b` through
/// `m` (mitcad#6670).
fn planar_part(
    whole: &SegmentGeometry,
    [a, m, b]: [[f64; 2]; 3],
) -> Result<SegmentGeometry, String> {
    let curve = BoundedCurve2::from_geometry(whole.clone())?;
    let support = curve.support()?;
    let ParamSpan { first, last } = curve.range;
    let closed = matches!(
        whole,
        SegmentGeometry::Circle { .. } | SegmentGeometry::Ellipse { .. }
    );
    let turning = closed
        || matches!(
            whole,
            SegmentGeometry::Arc { .. } | SegmentGeometry::EllipseArc { .. }
        );
    // A conic's parameters follow its range on from its start; its two ends
    // a hair before the start are at the start.
    let at = |p: [f64; 2]| {
        let t = support.closest(p).0;
        if !turning {
            return t.clamp(first, last);
        }
        let on = (t - first).rem_euclid(std::f64::consts::TAU);
        if on > std::f64::consts::TAU - 1e-7 {
            first
        } else if closed {
            first + on
        } else {
            (first + on).min(last)
        }
    };
    let (ta, tm, tb) = (at(a), at(m), at(b));
    let (mut lo, mut hi) = (ta.min(tb), ta.max(tb));
    if closed && !(lo..=hi).contains(&tm) {
        // Across the closed curve's start.
        (lo, hi) = (hi, lo + std::f64::consts::TAU);
    }
    BoundedCurve2 {
        geometry: match whole {
            SegmentGeometry::Circle { center, radius, .. } => SegmentGeometry::Arc {
                center: *center,
                radius: *radius,
                start_angle: lo,
                end_angle: hi,
            },
            other => other.clone(),
        },
        range: ParamSpan {
            first: lo,
            last: hi,
        },
    }
    .geometry_piece()
}

/// The line through laid points that lie on one, in order, from the first
/// to the last (within 0.1 nm); None for any other points.
fn chart_line(chart: &[[f64; 2]]) -> Option<SegmentGeometry> {
    let (&start, &end) = (chart.first()?, chart.last()?);
    let d = [end[0] - start[0], end[1] - start[1]];
    let length = d[0].hypot(d[1]);
    if length <= 1e-7 {
        return None;
    }
    let mut last = -1e-7;
    for p in chart {
        let w = [p[0] - start[0], p[1] - start[1]];
        let along = (w[0] * d[0] + w[1] * d[1]) / length;
        let off = (w[0] * d[1] - w[1] * d[0]).abs() / length;
        if off > 1e-7 || along < last - 1e-7 || along > length + 1e-7 {
            return None;
        }
        last = along;
    }
    Some(SegmentGeometry::Line { start, end })
}

/// The sheet of a lofted flange's or a contour roll's body (mitcad#5356)
/// re-derived after an ordinary feature changed it from `before` to
/// `shape` (see the module documentation): its chart with the cuts taken
/// out. On a roll joined to a sheet's edge (mitcad#5792) the roll's chart
/// and each flat panel of the sheet take the cuts whose front edges lie on
/// them, in one change ([`Developed::all`]).
pub(crate) fn rederived<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    thickness: f64,
    before: &K::Shape,
    shape: &K::Shape,
) -> Result<SheetState, Refused> {
    let charts = Developed::all(&state)?;
    let (panel, first) = &charts[0];
    let v0 = kernel(ctx.kernel.mass_properties(before))?.volume;
    let v1 = kernel(ctx.kernel.mass_properties(shape))?.volume;
    let size = v0.abs().max(1.0);
    if v1 > v0 + 1e-6 * size {
        return Err(first.adds_material().into());
    }
    let slack = 2.0 * thickness + 1e-3;
    let faces = kernel(ctx.kernel.face_geometries(shape))?;
    // The sheet's own faces: the lofted flange's, and its flanges' and
    // hems' (mitcad#2575); a joined roll's sheet's (mitcad#5792).
    let own: std::collections::BTreeSet<String> = std::iter::once(panel.feature)
        .chain(state.charts.iter().map(|p| match p.domain {
            SheetDomainRef::Panel(id) => id.feature,
            SheetDomainRef::Bend(id) => id.feature,
        }))
        .map(|f| format!("{f}:"))
        .collect();
    // Each chart's front edges of the cuts' walls and their back edges.
    type Front = (Curve3, [f64; 2], Vec<V3>);
    let mut front: Vec<Vec<Front>> = vec![Vec::new(); charts.len()];
    let mut back: Vec<Vec<Vec<V3>>> = vec![Vec::new(); charts.len()];
    for (names, _) in &faces {
        let Some(name) = names.first() else {
            continue;
        };
        // The cuts' walls are the faces that are not the sheet's own.
        if own.iter().any(|o| name.starts_with(o.as_str())) {
            continue;
        }
        let topo: crate::topo::TopoName = name
            .parse()
            .map_err(|_| "a face of the result has no usable name")?;
        for curve in kernel(ctx.kernel.curves_of(shape, &topo))? {
            for part in parted(&charts, &curve) {
                let Some(points) = sampled(&curve, part) else {
                    continue;
                };
                for (k, (_, surface)) in charts.iter().enumerate() {
                    let on = |depth: f64| {
                        points.iter().all(|p| {
                            surface
                                .locate(*p, depth, slack)
                                .is_some_and(|at| (at.depth - depth).abs() <= ON)
                        })
                    };
                    if on(0.0) {
                        front[k].push((curve.clone(), part, points.clone()));
                        break;
                    }
                    if on(thickness) {
                        back[k].push(points.clone());
                        break;
                    }
                }
            }
        }
    }
    let mut changed = false;
    for (k, (panel, surface)) in charts.iter().enumerate() {
        let domain = SheetDomainRef::Panel(*panel);
        let Some(patch) = state.charts.iter().find(|p| p.domain == domain) else {
            continue;
        };
        // Laid into the chart; edges on its boundary already are earlier
        // cuts'.
        let regions = patch.regions.clone();
        let mut laid: Vec<(SegmentGeometry, &[V3])> = Vec::new();
        for (curve, part, points) in &front[k] {
            let geometry = charted(surface, curve, *part, points, slack)?;
            if !on_boundary(&geometry, &regions)? {
                laid.push((geometry, points.as_slice()));
            }
        }
        if laid.is_empty() {
            continue;
        }
        changed = true;
        // The walls square to the sheet: through the thickness from each
        // front edge to a back edge.
        for (_, points) in &laid {
            for p in points.iter() {
                let at = surface
                    .locate(*p, 0.0, slack)
                    .ok_or("a cut's edge lies off the sheet")?;
                let through = add(*p, scale(at.front_to_back, thickness));
                let off = back[k]
                    .iter()
                    .map(|b| to_polyline(through, b, 2.0 * thickness))
                    .fold(f64::INFINITY, f64::min);
                if off > SQUARE {
                    // How far off, so a refusal says what it found.
                    let found = if off.is_finite() {
                        format!(
                            "a wall's back edge lies {off:.3} mm from where it would at right \
                             angles behind its front edge"
                        )
                    } else {
                        "no back edge of a wall lies behind its front edge".to_owned()
                    };
                    return Err(format!("{}: {found}", surface.slanted()).into());
                }
            }
        }
        let curves: Vec<SegmentGeometry> = laid.into_iter().map(|(g, _)| g).collect();
        let probe = Probe {
            surface,
            thickness,
            shape,
        };
        // Each chart's tools' curves numbered apart from the others'.
        let tools = cut_tools(ctx, &probe, &regions, curves, k as u32 * CHART_SLOTS)?;
        let pieces = regions.len();
        super::super::trim(
            ctx,
            &mut state,
            &[domain],
            SheetTrimOperation::Difference,
            &tools,
            &[Isometry2::IDENTITY],
        )?;
        let left = state
            .charts
            .iter()
            .find(|p| p.domain == domain)
            .map_or(0, |p| p.regions.len());
        if left == 0 {
            return Err(surface.removes_all().into());
        }
        if left > pieces {
            return Err(surface.parts().into());
        }
    }
    if !changed && (v0 - v1).abs() > 1e-6 * size {
        return Err(
            "it changes the sheet other than by holes and cuts through its thickness \
                    from the front"
                .into(),
        );
    }
    state.shape_generation.clear();
    Ok(state)
}

/// How many generated curves one chart's cut tools may take: the next
/// chart's are numbered from there (mitcad#5792).
const CHART_SLOTS: u32 = 100_000;

/// How near (mm) a laid point lies to the chart's boundary to be on it.
const ON_EDGE: f64 = 1e-4;

/// Whether every point of a laid edge lies on the chart's boundary (an
/// earlier cut's wall).
fn on_boundary(geometry: &SegmentGeometry, regions: &[MaterialRegion]) -> Result<bool, String> {
    let curve = BoundedCurve2::from_geometry(geometry.clone())?;
    let supports: Vec<_> = regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .map(|e| e.curve.support())
        .collect::<Result<_, _>>()?;
    for k in 0..=8 {
        let t = curve.range.first + (curve.range.last - curve.range.first) * f64::from(k) / 8.0;
        let p = curve.point(t)?;
        if !supports.iter().any(|s| s.closest(p).1 <= ON_EDGE) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// What tells which side of a cut lost its material: the result, and the
/// chart's points in it.
struct Probe<'a, S> {
    surface: &'a Developed,
    thickness: f64,
    shape: &'a S,
}

/// Laid edges joined end to end: their indices, each reversed or not, and
/// whether they close.
struct Joined {
    items: Vec<(usize, bool)>,
    closed: bool,
    start: [f64; 2],
    end: [f64; 2],
}

fn near2(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= ON_EDGE
}

/// The laid edges joined into closed loops and open chains.
fn joined(ends: &[([f64; 2], [f64; 2])]) -> Vec<Joined> {
    let mut used = vec![false; ends.len()];
    let mut out = Vec::new();
    for first in 0..ends.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut items = std::collections::VecDeque::from([(first, false)]);
        let (mut head, mut tail) = ends[first];
        let mut closed = near2(head, tail);
        // On from the tail, then back from the head.
        while !closed {
            let Some((k, reversed)) = (0..ends.len()).find_map(|k| {
                if used[k] {
                    None
                } else if near2(ends[k].0, tail) {
                    Some((k, false))
                } else if near2(ends[k].1, tail) {
                    Some((k, true))
                } else {
                    None
                }
            }) else {
                break;
            };
            used[k] = true;
            items.push_back((k, reversed));
            tail = if reversed { ends[k].0 } else { ends[k].1 };
            closed = near2(head, tail);
        }
        while !closed {
            let Some((k, reversed)) = (0..ends.len()).find_map(|k| {
                if used[k] {
                    None
                } else if near2(ends[k].1, head) {
                    Some((k, false))
                } else if near2(ends[k].0, head) {
                    Some((k, true))
                } else {
                    None
                }
            }) else {
                break;
            };
            used[k] = true;
            items.push_front((k, reversed));
            head = if reversed { ends[k].1 } else { ends[k].0 };
            closed = near2(head, tail);
        }
        out.push(Joined {
            items: items.into_iter().collect(),
            closed,
            start: head,
            end: tail,
        });
    }
    out
}

/// Where a chart point lies on the boundary: its region, loop, and place
/// along the loop (edge index plus the share of that edge, in the loop's
/// direction).
#[derive(Debug, Clone, Copy)]
struct Place {
    region: usize,
    lp: usize,
    at: f64,
    /// The chain's end there.
    point: [f64; 2],
}

/// The point of a loop at a place along it.
#[cfg(test)]
fn loop_point(lp: &MaterialLoop, at: f64) -> Result<[f64; 2], String> {
    let n = lp.edges.len();
    let whole = at.floor();
    let edge = &lp.edges[(whole as usize) % n];
    let (first, last) = (edge.curve.range.first, edge.curve.range.last);
    edge.curve.point(first + (at - whole) * (last - first))
}

fn place_on(regions: &[MaterialRegion], p: [f64; 2]) -> Result<Option<Place>, String> {
    let mut best: Option<(f64, Place)> = None;
    for (r, region) in regions.iter().enumerate() {
        for (li, lp) in region.loops.iter().enumerate() {
            for (ei, edge) in lp.edges.iter().enumerate() {
                let support = edge.curve.support()?;
                let (mut t, d) = support.closest(p);
                if d > ON_EDGE || best.as_ref().is_some_and(|(b, _)| d >= *b) {
                    continue;
                }
                let (first, last) = (edge.curve.range.first, edge.curve.range.last);
                let (lo, hi) = (first.min(last), first.max(last));
                if support.is_closed() {
                    let tau = std::f64::consts::TAU;
                    while t < lo - 1e-9 {
                        t += tau;
                    }
                    while t > hi + 1e-9 {
                        t -= tau;
                    }
                }
                if t < lo - 1e-9 || t > hi + 1e-9 {
                    continue;
                }
                let share = ((t - first) / (last - first)).clamp(0.0, 1.0);
                best = Some((
                    d,
                    Place {
                        region: r,
                        lp: li,
                        at: ei as f64 + share,
                        point: p,
                    },
                ));
            }
        }
    }
    Ok(best.map(|(_, p)| p))
}

/// The loop's boundary from place `from` on to place `to`, in its
/// direction, as pieces of its edges, with the points where the pieces
/// begin and end (None without pieces). A first or last piece no longer
/// than [`crate::sheet::TOLERANCE`] is left out (mitcad#5373): the sheet's
/// face takes ends within it as one vertex, so such a piece would be an
/// edge from a vertex to itself and the face invalid.
#[allow(clippy::type_complexity)]
fn along(
    lp: &MaterialLoop,
    from: f64,
    to: f64,
) -> Result<(Vec<SegmentGeometry>, Option<([f64; 2], [f64; 2])>), String> {
    let n = lp.edges.len();
    let length = (to - from).rem_euclid(n as f64);
    let end = from + length;
    // Each piece with its first, middle and last point along the loop.
    let mut out: Vec<(SegmentGeometry, [[f64; 2]; 3])> = Vec::new();
    let mut s = from;
    let mut steps = 0;
    while s < end - 1e-12 && steps <= n + 1 {
        steps += 1;
        let whole = s.floor();
        let next = (whole + 1.0).min(end);
        let (f0, f1) = (s - whole, next - whole);
        s = next;
        if f1 - f0 <= 1e-9 {
            continue;
        }
        let edge = &lp.edges[(whole as usize) % n];
        let (first, last) = (edge.curve.range.first, edge.curve.range.last);
        let piece = BoundedCurve2 {
            geometry: edge.curve.geometry.clone(),
            range: ParamSpan {
                first: first + f0 * (last - first),
                last: first + f1 * (last - first),
            },
        };
        let (p0, p1) = (piece.range.first, piece.range.last);
        let points = [
            piece.point(p0)?,
            piece.point(0.5 * (p0 + p1))?,
            piece.point(p1)?,
        ];
        out.push((piece.geometry_piece()?, points));
    }
    let short = |(_, [a, m, b]): &(SegmentGeometry, [[f64; 2]; 3])| {
        crate::sketch::geometry::dist(*a, *b) <= crate::sheet::TOLERANCE
            && crate::sketch::geometry::dist(*a, *m) <= crate::sheet::TOLERANCE
    };
    if out.first().is_some_and(short) {
        out.remove(0);
    }
    if out.last().is_some_and(short) {
        out.pop();
    }
    let ends = match (out.first(), out.last()) {
        (Some((_, [a, _, _])), Some((_, [_, _, b]))) => Some((*a, *b)),
        _ => None,
    };
    Ok((out.into_iter().map(|(g, _)| g).collect(), ends))
}

/// The boundary that closes a removed region from a chain's end place
/// `end` on along the loop to the next chain's start place `start`: lines
/// from the chain's end onto the loop and from the loop to the next
/// chain's start, the loop's pieces between. A line no longer than
/// [`crate::sheet::TOLERANCE`] is left out, the ends it would join being
/// one vertex of the sheet's face (mitcad#5373: a Fillet's edge ending
/// nanometres from the chart's edge made a line from a vertex to itself).
fn closing(lp: &MaterialLoop, end: &Place, start: &Place) -> Result<Vec<SegmentGeometry>, String> {
    let joint = |a: [f64; 2], b: [f64; 2]| {
        (crate::sketch::geometry::dist(a, b) > crate::sheet::TOLERANCE)
            .then_some(SegmentGeometry::Line { start: a, end: b })
    };
    let (pieces, ends) = along(lp, end.at, start.at)?;
    let mut out = Vec::new();
    match ends {
        Some((first, last)) => {
            out.extend(joint(end.point, first));
            out.extend(pieces);
            out.extend(joint(last, start.point));
        }
        None => out.extend(joint(end.point, start.point)),
    }
    Ok(out)
}

/// The laid edges of a chain made to meet exactly where one ends and the
/// next begins (mitcad#5792). A cut's front edge that crosses from one face
/// of the sheet onto the next (a cut carried across a bend) is several
/// edges, whose ends are the kernel's vertices only within its tolerance:
/// laid into the chart they lie up to a few micrometres apart, which
/// [`joined`] takes as one point (within [`ON_EDGE`]) and the regions'
/// chaining (within a nanometre) would not. Each joint goes onto the end of
/// a curve that keeps its shape (an arc or an ellipse's), else onto the
/// middle of the two ends: a line's or a clamped spline's end moves there.
fn snapped(curves: &mut [SegmentGeometry], chain: &Joined) -> Result<(), String> {
    let n = chain.items.len();
    let joints = if chain.closed { n } else { n.saturating_sub(1) };
    for i in 0..joints {
        // The tail of item i (its curve's end unless reversed) and the head
        // of the next (its curve's start unless reversed).
        let (a, a_reversed) = chain.items[i];
        let (b, b_reversed) = chain.items[(i + 1) % n];
        let (a_end, b_end) = (!a_reversed, b_reversed);
        let end_of = |g: &SegmentGeometry, at_end: bool| -> Result<[f64; 2], String> {
            let (start, end) = BoundedCurve2::from_geometry(g.clone())?.ends()?;
            Ok(if at_end { end } else { start })
        };
        let (pa, pb) = (end_of(&curves[a], a_end)?, end_of(&curves[b], b_end)?);
        if pa == pb {
            continue;
        }
        let target = if !movable(&curves[a], a_end) {
            pa
        } else if !movable(&curves[b], b_end) {
            pb
        } else {
            [0.5 * (pa[0] + pb[0]), 0.5 * (pa[1] + pb[1])]
        };
        moved(&mut curves[a], a_end, target);
        moved(&mut curves[b], b_end, target);
    }
    Ok(())
}

/// Whether a laid curve's start (or end) can be moved by [`moved`]: a
/// line's, or a clamped spline's (its first or last pole the end).
fn movable(g: &SegmentGeometry, at_end: bool) -> bool {
    match g {
        SegmentGeometry::Line { .. } => true,
        SegmentGeometry::BSpline {
            degree,
            poles,
            multiplicities,
            periodic,
            ..
        } => {
            let m = if at_end {
                multiplicities.last()
            } else {
                multiplicities.first()
            };
            !*periodic && !poles.is_empty() && m.is_some_and(|m| *m == degree + 1)
        }
        _ => false,
    }
}

/// A laid curve with its start (or end) moved to `p` where [`movable`].
fn moved(g: &mut SegmentGeometry, at_end: bool, p: [f64; 2]) {
    if !movable(g, at_end) {
        return;
    }
    match g {
        SegmentGeometry::Line { start, end } => {
            if at_end {
                *end = p;
            } else {
                *start = p;
            }
        }
        SegmentGeometry::BSpline { poles, .. } => {
            let k = if at_end { poles.len() - 1 } else { 0 };
            poles[k] = p;
        }
        _ => {}
    }
}

/// The cut-out regions of the laid edges: closed loops as holes and
/// cut-outs, open chains closed along the chart's boundary on the side the
/// result has no material (see the module documentation).
fn cut_tools<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    probe: &Probe<'_, K::Shape>,
    regions: &[MaterialRegion],
    curves: Vec<SegmentGeometry>,
    first_slot: u32,
) -> Result<Vec<MaterialRegion>, Refused> {
    let bounded: Vec<BoundedCurve2> = curves
        .iter()
        .map(|g| BoundedCurve2::from_geometry(g.clone()))
        .collect::<Result<_, _>>()?;
    let ends: Vec<([f64; 2], [f64; 2])> =
        bounded.iter().map(|c| c.ends()).collect::<Result<_, _>>()?;
    let mut slot = first_slot;
    let mut closed = Vec::new();
    // Open chains: their pieces, ends' places, removed material on the left.
    let mut open: Vec<(Vec<SegmentGeometry>, Place, Place)> = Vec::new();
    let chains = joined(&ends);
    // Their edges made to meet exactly where they join (mitcad#5792).
    let mut curves = curves;
    for chain in &chains {
        snapped(&mut curves, chain)?;
    }
    for chain in chains {
        if chain.closed {
            closed.extend(chain.items.iter().map(|(k, _)| curves[*k].clone()));
            continue;
        }
        let unclosed = || {
            Refused::from(
                "a cut's edge on the sheet's front neither closes nor reaches the sheet's edge",
            )
        };
        let start = place_on(regions, chain.start)?.ok_or_else(unclosed)?;
        let end = place_on(regions, chain.end)?.ok_or_else(unclosed)?;
        // Beside the middle of the chain: which side kept its material.
        let (k, reversed) = chain.items[chain.items.len() / 2];
        let c = &bounded[k];
        let (first, last) = (c.range.first, c.range.last);
        let middle = 0.5 * (first + last);
        let h = 1e-3 * (last - first);
        let m = c.point(middle)?;
        let (a, b) = (c.point(middle - h)?, c.point(middle + h)?);
        let mut d = [b[0] - a[0], b[1] - a[1]];
        if reversed {
            d = [-d[0], -d[1]];
        }
        let length = d[0].hypot(d[1]);
        if length <= 1e-15 {
            return Err("a cut's edge on the sheet's front has no length".into());
        }
        let left = [-d[1] / length, d[0] / length];
        let step = (0.25 * probe.thickness).min(0.01);
        let beside = |s: f64| {
            probe.surface.point(
                [m[0] + s * step * left[0], m[1] + s * step * left[1]],
                probe.thickness / 2.0,
            )
        };
        let inside = kernel(
            ctx.kernel
                .points_inside(probe.shape, &[beside(1.0), beside(-1.0)]),
        )?;
        let pieces: Vec<SegmentGeometry> = chain
            .items
            .iter()
            .map(|(k, _)| curves[*k].clone())
            .collect();
        match inside.as_slice() {
            // Removed on the left: as the chain runs.
            [false, true] => open.push((pieces, start, end)),
            // Removed on the right: the chain the other way.
            [true, false] => open.push((pieces, end, start)),
            _ => {
                return Err(
                    "which side of a cut that reaches the sheet's edge was taken away could not \
                     be told"
                        .into(),
                );
            }
        }
    }
    let mut tools = if closed.is_empty() {
        Vec::new()
    } else {
        crate::sheet::rederive::regions(ctx.uid, &mut slot, closed)?
    };
    // Each removed region: a chain, the boundary on from its end (the
    // material lies left of the boundary, so the removed part does) to the
    // next chain's start, and so on round.
    let mut used = vec![false; open.len()];
    for first in 0..open.len() {
        if used[first] {
            continue;
        }
        let mut outline: Vec<SegmentGeometry> = Vec::new();
        let mut current = first;
        loop {
            used[current] = true;
            let (pieces, _, end) = &open[current];
            outline.extend(pieces.iter().cloned());
            let lp = &regions[end.region].loops[end.lp];
            let n = lp.edges.len() as f64;
            let ahead = |p: &Place| (p.at - end.at).rem_euclid(n);
            // The nearest chain start ahead on the same loop, with no
            // chain's end before it.
            let same = |p: &Place| p.region == end.region && p.lp == end.lp;
            let next = (0..open.len())
                .filter(|&j| same(&open[j].1))
                .min_by(|&i, &j| ahead(&open[i].1).total_cmp(&ahead(&open[j].1)))
                .ok_or("a cut that reaches the sheet's edge does not close along it")?;
            let crossed = (0..open.len()).any(|j| {
                j != current
                    && same(&open[j].2)
                    && ahead(&open[j].2) > 1e-9
                    && ahead(&open[j].2) < ahead(&open[next].1)
            });
            if crossed || (used[next] && next != first) {
                return Err(
                    "cuts that reach the sheet's edge cross each other: make them one cut".into(),
                );
            }
            // The chain's ends lie on the boundary within ON_EDGE: joined
            // to it exactly.
            outline.extend(closing(lp, end, &open[next].1)?);
            if next == first {
                break;
            }
            current = next;
        }
        tools.extend(crate::sheet::rederive::regions(
            ctx.uid, &mut slot, outline,
        )?);
    }
    Ok(tools)
}

#[cfg(test)]
#[path = "lofted_cut_tests.rs"]
mod tests;

/// A refusal of the lofted flange's sheet in words.
pub(crate) fn refusal(r: Refused) -> String {
    match r {
        Refused::Unsupported => "the geometry kernel cannot read the cut's faces".into(),
        Refused::Because(reason) => reason,
    }
}

/// The material direction of the flat facet whose front (along it) or
/// back (against it) holds a sketch's plane; None where no facet's does.
fn facet_side(l: &LoftedEmbedding, frame: &SketchFrame, thickness: f64) -> Option<V3> {
    facet_of(l, frame, thickness).map(|(direction, _)| direction)
}

/// [`facet_side`] with the frame that maps the facet's front into the
/// chart exactly (mitcad#5792: a cut carried across the folds is laid into
/// the chart by it).
fn facet_of(l: &LoftedEmbedding, frame: &SketchFrame, thickness: f64) -> Option<(V3, SketchFrame)> {
    let n = frame.normal();
    for pair in l.rulings.windows(2) {
        let (r, s) = (&pair[0], &pair[1]);
        let [r0, r1, s0, s1] = super::pair_at(l, r, s, 0.0);
        for (m, c) in [
            ([r0, r1, s0], [r.chart[0], r.chart[1], s.chart[0]]),
            ([r1, s1, s0], [r.chart[1], s.chart[1], s.chart[0]]),
        ] {
            let Some((facet, normal)) = super::triangle_frame(m, c, r.front_to_back) else {
                continue;
            };
            if dot(n, normal).abs() < 1.0 - 1e-9 {
                continue;
            }
            let offset = dot(sub(frame.origin, m[0]), normal);
            if offset.abs() <= 1e-6 {
                return Some((normal, facet));
            }
            if (offset - thickness).abs() <= 1e-6 {
                return Some((scale(normal, -1.0), facet));
            }
        }
    }
    None
}

/// A Sheet Cut on a lofted flange's sheet (mitcad#2575), developed: the
/// profiles of each sketch lying on the front or the back of a flat facet
/// cut through the thickness at right angles to it, and the sheet
/// re-derived from the result as for an ordinary feature's cut ([`rederived`]):
/// holes and cut-outs, and notches that reach the sheet's edge. A contour
/// roll's sheet (mitcad#5356) is cut the same way from a sketch on the
/// front or the back of a flat region of the roll ([`roll::flat_side`]).
///
/// [`roll::flat_side`]: super::super::roll::flat_side
pub(crate) fn sheet_cut<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    if super::super::roll::is_rolled(ctx, d.body) {
        return rolled_cut(d, ctx);
    }
    if super::super::swept::is_swept(ctx, d.body) {
        return swept_cut(d, ctx);
    }
    let (state, rules) = super::super::read_any(ctx, d.body)?;
    let panel = super::lofted_panel(&state).ok_or("the sheet has no lofted flange's chart")?;
    if d.profiles.is_empty() {
        return Err("no profiles selected".into());
    }
    if d.stationary.is_some_and(|s| s != panel) {
        return Err(
            "a sheet cut on a lofted flange's sheet cuts its transition, which stays fixed: cuts \
             in its flanges are not taken yet"
                .into(),
        );
    }
    if d.second_stationary.is_some() {
        return Err(
            "a sheet cut on a lofted flange's sheet cuts one face: a second face is not taken"
                .into(),
        );
    }
    let l = match &super::super::chart(&state, panel)?.embedding {
        SheetEmbedding::Lofted(l) => l.clone(),
        _ => return Err("the sheet has no lofted flange's chart".into()),
    };
    let t = rules.thickness;
    let surface = Developed::Lofted(l.clone());
    // Across Bends (mitcad#5792): the profile carried across the folds the
    // cut lists, by the Flat Pattern's numbers of its bends.
    if !d.open_bends.is_empty() {
        let folds: Vec<LoftedLine> = l.lines.iter().filter(|x| x.fold).cloned().collect();
        let listed = listed_bends(
            &d.open_bends,
            panel.feature,
            folds.len(),
            "a bend listed in Across Bends is not a fold of the lofted flange: its folds are \
             numbered as its Flat Pattern's bends",
        )?;
        let crossed = |loops: &[Vec<[f64; 2]>]| folds_crossed(&folds, loops);
        return cut_across(
            ctx,
            d,
            state,
            &rules,
            &surface,
            &listed,
            &crossed,
            &|sketch| {
                let (_, facet) = facet_of(&l, &sketch.frame, t).ok_or(
                    "the cut's sketch does not lie on the front or the back of a flat facet of the \
                 lofted flange",
                )?;
                Ok(ChartMap::facet(&sketch.frame, &facet))
            },
        );
    }
    cut_through(ctx, d, state, &rules, &surface, &|sketch| {
        facet_side(&l, &sketch.frame, t).map(Through::Along).ok_or(
            "the cut's sketch does not lie on the front or the back of a flat facet of the lofted \
             flange",
        )
    })
}

/// How a sketch's profiles go through a [`Developed`] sheet's thickness.
#[allow(clippy::large_enum_variant)]
enum Through {
    /// Extruded along the material direction of the flat facet or region
    /// whose front or back holds the sketch.
    Along(V3),
    /// Wrapped onto the curved region of a roll whose front or back holds
    /// the sketch and sunk through the thickness along its normals
    /// (mitcad#5373).
    Wrapped(super::super::roll::CurvedSide),
}

/// A developed Sheet Cut on a contour roll's sheet (mitcad#5356): as on a
/// lofted flange's, from sketches on the front or the back of a flat
/// region of the roll.
fn rolled_cut<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (state, rules) = super::super::read_rolled(ctx, d.body)?;
    let panel =
        super::super::roll::rolled_panel(&state).ok_or("the sheet has no contour roll's chart")?;
    // A roll joined to a sheet's edge (mitcad#5792): the sheet's flat
    // faces are cut too.
    let joined = state.charts.len() > 1;
    if d.profiles.is_empty() {
        return Err("no profiles selected".into());
    }
    let panels: Vec<PanelId> = state
        .charts
        .iter()
        .filter_map(|p| match (p.domain, &p.embedding) {
            (
                SheetDomainRef::Panel(id),
                SheetEmbedding::Rolled(_) | SheetEmbedding::Plane { .. },
            ) => Some(id),
            _ => None,
        })
        .collect();
    if d.stationary.is_some_and(|s| !panels.contains(&s)) {
        return Err(if joined {
            "a sheet cut on a contour roll joined to a sheet cuts the roll or the sheet's flat \
             faces: pick one of their faces"
        } else {
            "a sheet cut on a contour roll's sheet cuts the roll: pick a face of the roll"
        }
        .into());
    }
    if joined && !d.open_bends.is_empty() {
        return Err(
            "a sheet cut on a contour roll joined to a sheet does not cross the arcs of its \
             profile or the bend to the sheet: draw each cut within one region of the roll, or on \
             a flat face of the sheet"
                .into(),
        );
    }
    if d.second_stationary.is_some() {
        return Err(
            "a sheet cut on a contour roll's sheet cuts one face: a second face is not taken"
                .into(),
        );
    }
    let r = match &super::super::chart(&state, panel)?.embedding {
        SheetEmbedding::Rolled(r) => r.clone(),
        _ => return Err("the sheet has no contour roll's chart".into()),
    };
    let t = rules.thickness;
    let surface = Developed::Rolled(r.clone());
    // Across Bends (mitcad#5792): the profile carried across the arcs the
    // cut lists, by the Flat Pattern's numbers of its bends.
    if !d.open_bends.is_empty() {
        if !r.path.is_empty() {
            return Err(
                "a sheet cut on a contour roll along a path does not cross the arcs of its \
                 profile: draw the cut within one flat or curved region of the roll"
                    .into(),
            );
        }
        let arcs: Vec<[f64; 2]> = r
            .pieces
            .iter()
            .filter(|p| p.centre.is_some())
            .map(|p| [p.from, p.to])
            .collect();
        let listed = listed_bends(
            &d.open_bends,
            panel.feature,
            arcs.len(),
            "a bend listed in Across Bends is not an arc of the contour roll's profile: its arcs \
             are numbered as its Flat Pattern's bends",
        )?;
        let crossed = |loops: &[Vec<[f64; 2]>]| arcs_crossed(&arcs, loops);
        return cut_across(
            ctx,
            d,
            state,
            &rules,
            &surface,
            &listed,
            &crossed,
            &|sketch| {
                let rolled = |piece: usize, place: SketchOn| ChartMap::Rolled {
                    roll: r.clone(),
                    piece,
                    place,
                };
                if sketch.developed.is_none()
                    && let Some((piece, _)) = super::super::roll::flat_region(&r, &sketch.frame, t)
                {
                    return Ok(rolled(piece, SketchOn::Plane(sketch.frame)));
                }
                let curved = super::super::roll::curved_side(
                    &r,
                    &sketch.frame,
                    sketch.developed.as_deref(),
                    t,
                )
                .ok_or(
                    "the cut's sketch does not lie on the front or the back of the contour \
                         roll: draw it on a flat region (a line of the profile at right angles to \
                         the axis), on a plane touching a curved region (a line along the axis or \
                         slanted to it) along one of its lines, or on that curved face",
                )?;
                Ok(rolled(curved.piece, SketchOn::Wrapped(curved.development)))
            },
        );
    }
    let sheet = state.clone();
    cut_through(ctx, d, state, &rules, &surface, &|sketch| {
        let roll = super::super::roll::flat_side(&r, &sketch.frame, t)
            .filter(|_| sketch.developed.is_none())
            .map(Through::Along);
        // A curved region (mitcad#5373): a plane touching its cylinder or
        // cone, or the face itself.
        let found = roll.or_else(|| {
            super::super::roll::curved_side(&r, &sketch.frame, sketch.developed.as_deref(), t)
                .map(Through::Wrapped)
        });
        // A flat face of the sheet a roll joins (mitcad#5792).
        let found = found.or_else(|| {
            panel_side(&sheet, &sketch.frame, t)
                .filter(|_| joined && sketch.developed.is_none())
                .map(Through::Along)
        });
        found.ok_or(if joined {
            "the cut's sketch does not lie on the front or the back of the contour roll or of a \
             flat face of the sheet it joins: draw it on a flat face of the sheet, on a flat \
             region of the roll, on a plane touching a curved region of the roll along one of \
             its lines, or on that curved face"
        } else {
            "the cut's sketch does not lie on the front or the back of the contour roll: draw it \
             on a flat region (a line of the profile at right angles to the axis), on a plane \
             touching a curved region (a line along the axis or slanted to it) along one of \
             its lines, or on that curved face"
        })
    })
}

/// A developed Sheet Cut on a sheet with a swept flange (mitcad#6670), from
/// sketches on the front or the back of a flat part of the flange or of a
/// flat face of its sheet.
fn swept_cut<K: Kernel>(
    d: &SheetCutDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (state, rules) = super::super::read_rolled(ctx, d.body)?;
    if d.profiles.is_empty() {
        return Err("no profiles selected".into());
    }
    let known = |panel: PanelId| {
        let domain = SheetDomainRef::Panel(panel);
        state.charts.iter().any(|p| p.domain == domain)
    };
    if d.stationary.is_some_and(|s| !known(s)) {
        return Err(
            "a sheet cut on a sheet with a swept flange cuts the flange or the sheet's flat \
             faces: pick one of their faces"
                .into(),
        );
    }
    if !d.open_bends.is_empty() {
        return Err(
            "a sheet cut does not cross the bends of a sheet with a formed swept flange: draw \
             the cut within one flat part of the flange or on a flat face, or make it before the \
             swept flange"
                .into(),
        );
    }
    if d.second_stationary.is_some() {
        return Err(
            "a sheet cut on a sheet with a swept flange cuts one face: a second face is not taken"
                .into(),
        );
    }
    let (_, _, surface) = Developed::of(&state)?;
    let Developed::Swept(map) = &surface else {
        return Err("the sheet has no swept flange".into());
    };
    let t = rules.thickness;
    let sheet = state.clone();
    cut_through(ctx, d, state, &rules, &surface, &|sketch| {
        map.flat_side(&sketch.frame)
            .or_else(|| panel_side(&sheet, &sketch.frame, t))
            .filter(|_| sketch.developed.is_none())
            .map(Through::Along)
            .ok_or(
                "the cut's sketch does not lie on the front or the back of a flat part of the \
                 swept flange or of a flat face of its sheet",
            )
    })
}

/// The material direction of the flat panel of a sheet whose front (along
/// it) or back (against it) holds a sketch's plane (mitcad#5792: a flat
/// face of the sheet a contour roll joins); None where no panel's does.
fn panel_side(state: &SheetState, frame: &SketchFrame, thickness: f64) -> Option<V3> {
    let n = frame.normal();
    state.charts.iter().find_map(|patch| {
        let SheetEmbedding::Plane {
            front_frame,
            front_to_back_sign,
        } = &patch.embedding
        else {
            return None;
        };
        let material = scale(front_frame.normal(), front_to_back_sign.sign());
        if dot(n, material).abs() < 1.0 - 1e-9 {
            return None;
        }
        let offset = dot(sub(frame.origin, front_frame.origin), material);
        if offset.abs() <= 1e-6 {
            Some(material)
        } else if (offset - thickness).abs() <= 1e-6 {
            Some(scale(material, -1.0))
        } else {
            None
        }
    })
}

/// The tool of a developed cut on a roll's curved region (mitcad#5373):
/// the region's profiles wrapped onto the surface the sketch lies on
/// (lengths and angles on it the sketch's, as an emboss's wrap), sunk
/// through the thickness and a little past it along the surface's
/// normals, and raised a little out of it, so that its walls stand square
/// to the sheet and its ends lie clear of both surfaces.
fn wrapped_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    development: &crate::developed::Development,
    region: &crate::profile::ProfileRegion,
    t: f64,
    over: f64,
) -> Result<K::Shape, String> {
    use crate::features::developed::wrapped_regions;
    let regions = std::slice::from_ref(region);
    let sunk = wrapped_regions(ctx, development, regions, t + over, false, 0.0)?;
    let raised = wrapped_regions(ctx, development, regions, over, true, 0.0)?;
    let joined = ctx
        .kernel
        .boolean(crate::kernel::BooleanOp::Join, &[&sunk], &raised)
        .map_err(|e| e.to_string())?;
    match joined.pieces.as_slice() {
        [piece] => Ok(piece.shape.clone()),
        _ => Err(
            "the cut's profile could not be wrapped through the contour roll's thickness in \
                  one piece"
                .into(),
        ),
    }
}

/// The profiles of `d` cut through the thickness of a [`Developed`]
/// sheet, each sketch's along the material direction `side` finds for it
/// (or wrapped onto a roll's curved region, mitcad#5373; or refused in
/// words), and the sheet re-derived from the result.
fn cut_through<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    d: &SheetCutDef<f64>,
    state: SheetState,
    rules: &SheetRulesDef<f64>,
    surface: &Developed,
    side: &dyn Fn(&crate::features::SketchOutput) -> Result<Through, &'static str>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let t = rules.thickness;
    let current = ctx.body(d.body)?;
    let mut sketches: Vec<crate::ids::FeatureUid> = d.profiles.iter().map(|p| p.sketch).collect();
    sketches.sort();
    sketches.dedup();
    let mut shape = current.clone();
    let mut touched = false;
    for uid in sketches {
        let sketch = ctx.sketch(uid)?;
        let frame = sketch.frame;
        let through = side(&sketch)?;
        // Each region once, a stored piece inside an area found whole left
        // out (mitcad#4410, mitcad#4490).
        let regions = super::super::cut::found_profiles_of(
            ctx,
            &sketch,
            uid,
            d.profiles.iter().filter(|p| p.sketch == uid),
        )?;
        // Through the thickness, a little past both surfaces.
        let over = (0.01 * t).min(0.01);
        let tools = match &through {
            Through::Along(direction) => vec![
                ctx.kernel
                    .extrude(&crate::kernel::ExtrudeSpec {
                        feature: ctx.uid,
                        frame,
                        regions: &regions,
                        direction: *direction,
                        start: -over,
                        end: t + over,
                    })
                    .map_err(|e| e.to_string())?,
            ],
            // On a roll's curved region (mitcad#5373): each region within
            // it, wrapped on its own.
            Through::Wrapped(curved) => {
                if !curved.holds(&regions) {
                    return Err(
                        "the cut reaches past the curved region of the contour roll its sketch \
                         lies on: list the arcs it crosses in Across Bends, or draw it within \
                         that region"
                            .into(),
                    );
                }
                regions
                    .iter()
                    .map(|region| wrapped_tool(ctx, &curved.development, region, t, over))
                    .collect::<Result<_, _>>()?
            }
        };
        for tool in tools {
            let cut = ctx
                .kernel
                .boolean(crate::kernel::BooleanOp::Cut, &[&shape], &tool)
                .map_err(|e| e.to_string())?;
            if !cut.touched.first().copied().unwrap_or(false) {
                continue;
            }
            let [piece] = cut.pieces.as_slice() else {
                return Err(surface.cut_parts().into());
            };
            shape = piece.shape.clone();
            touched = true;
        }
    }
    let mut output = FeatureOutput::default();
    if !touched {
        ctx.warn("the cut profiles do not reach the sheet material");
        super::super::finish(&mut output, state, rules, current)?;
        return Ok(output);
    }
    let state = rederived(ctx, state, t, &current, &shape).map_err(refusal)?;
    super::super::finish(&mut output, state, rules, shape)?;
    Ok(output)
}

/// A corner of a lofted flange's or a contour roll's blank that Corner
/// Round or Corner Chamfer trims (mitcad#5792): its vertex in the chart, a
/// point of the side coming into it, and the round or bevel.
pub(crate) struct ChartCorner {
    /// The panel whose chart holds it: the lofted flange's or the roll's,
    /// or a flat panel of the sheet a roll joins.
    pub(crate) panel: PanelId,
    pub(crate) vertex: [f64; 2],
    pub(crate) incoming: [f64; 2],
    pub(crate) size: super::super::CornerSize,
}

/// Corner Round and Corner Chamfer on a lofted flange's or a contour
/// roll's sheet (mitcad#5792). Each corner's edge through the thickness
/// (the body's straight edge from the corner's vertex on the front to it
/// on the back, within [`SQUARE`]) is rounded or bevelled by the kernel
/// (a bevel's first distance, or its distance and angle, on the wall of
/// the side coming into the corner), all of them in one change; the sheet
/// is then re-derived from the result ([`rederived`]). On a lofted flange's
/// flat facet or a roll's flat region the walls beside the corner stand
/// square to the sheet, so the trimmed corner goes through the thickness
/// at right angles to it and the blank loses it exactly (by the facet's
/// map, by the roll's map on a roll); a corner elsewhere is refused as a
/// slanted cut.
pub(crate) fn trimmed_corners<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: crate::ids::BodyUid,
    state: SheetState,
    rules: &SheetRulesDef<f64>,
    corners: &[ChartCorner],
) -> Result<FeatureOutput<K::Shape>, String> {
    use super::super::CornerSize;
    use crate::kernel::{Chamfer, ChamferCorner, ChamferSize, FilletSet, FilletSize};
    use crate::topo::{EdgeName, FaceName};
    let t = rules.thickness;
    let current = ctx.body(body)?;
    let edges = ctx
        .kernel
        .edge_geometries(&current)
        .map_err(|e| e.to_string())?;
    // Each corner's edge and the wall of its incoming side.
    let mut found: Vec<(EdgeName, FaceName, CornerSize)> = Vec::new();
    for corner in corners {
        let surface = Developed::of_panel(&state, corner.panel)?;
        let front = surface.point(corner.vertex, 0.0);
        let back = surface.point(corner.vertex, t);
        let name = edges
            .iter()
            .find_map(|(name, curve)| {
                // A lofted flange's walls are spline patches: their edge
                // through the thickness may be a spline of degree 1.
                let (start, end) = match curve {
                    crate::datum::CurveGeometry::Line { start, end }
                    | crate::datum::CurveGeometry::Other { start, end, .. } => (start, end),
                    crate::datum::CurveGeometry::Circle { .. } => return None,
                };
                let along = distance(*start, front) <= SQUARE && distance(*end, back) <= SQUARE;
                let against = distance(*start, back) <= SQUARE && distance(*end, front) <= SQUARE;
                (along || against).then_some(name.as_deref()?)
            })
            .ok_or(
                "the corner has no straight edge through the sheet's thickness: a corner of a \
                 lofted flange or a contour roll is rounded or beveled where its sides meet \
                 square to the sheet",
            )?;
        let edge: EdgeName = name
            .parse()
            .map_err(|_| "the corner's edge has no usable name")?;
        let walls = crate::sheet::pick::edge_faces(name)
            .and_then(|(a, b)| Some((a.parse::<FaceName>().ok()?, b.parse::<FaceName>().ok()?)))
            .ok_or("the corner's edge has no usable name")?;
        // The incoming side's wall: the one through its point.
        let q = surface.point(corner.incoming, t / 2.0);
        let off = |face: &FaceName| {
            ctx.kernel
                .face_point_normal(&current, face, q)
                .map_or(f64::INFINITY, |at| distance(at.point, q))
        };
        let incoming = if off(&walls.0) <= off(&walls.1) {
            walls.0
        } else {
            walls.1
        };
        found.push((edge, incoming, corner.size));
    }
    let shape = match found.first().map(|(_, _, size)| *size) {
        None => return Err("no corners selected".into()),
        Some(CornerSize::Round(radius)) => {
            let names: Vec<EdgeName> = found.iter().map(|(e, _, _)| e.clone()).collect();
            ctx.kernel.fillet(
                ctx.uid,
                &current,
                &[FilletSet {
                    edges: &names,
                    faces: &[],
                    topology: Default::default(),
                    size: FilletSize::Constant { radius },
                    tangent_chain: false,
                    curvature: false,
                    weight: 0.0,
                    two_span: false,
                }],
                false,
            )
        }
        Some(_) => {
            let single: Vec<[EdgeName; 1]> = found.iter().map(|(e, _, _)| [e.clone()]).collect();
            let sets: Vec<Chamfer<'_>> = found
                .iter()
                .zip(&single)
                .map(|((_, wall, size), edges)| Chamfer {
                    edges,
                    faces: &[],
                    size: match *size {
                        CornerSize::Chamfer([distance1, distance2]) => ChamferSize::TwoDistances {
                            distance1,
                            distance2,
                        },
                        CornerSize::ChamferAngle(distance, angle) => {
                            ChamferSize::DistanceAngle { distance, angle }
                        }
                        CornerSize::Round(radius) => {
                            ChamferSize::EqualDistance { distance: radius }
                        }
                    },
                    reference: Some(wall),
                    flip: false,
                    tangent_chain: false,
                })
                .collect();
            ctx.kernel
                .chamfer(ctx.uid, &current, &sets, ChamferCorner::Chamfer)
        }
    }
    .map_err(|e| crate::notice::user_message(&e.to_string()))?;
    let state = rederived(ctx, state, t, &current, &shape).map_err(refusal)?;
    let mut output = FeatureOutput::default();
    super::super::finish(&mut output, state, rules, shape)?;
    Ok(output)
}

// Across Bends on a lofted flange's folds and a contour roll's arcs
// (mitcad#5792).

/// Where the sketch of a developed cut carried across a sheet's folds or
/// arcs (mitcad#5792) lies on a roll: on its plane, or wrapped onto a
/// curved region.
enum SketchOn {
    Plane(SketchFrame),
    Wrapped(crate::developed::Development),
}

/// How the sketch of a developed cut carried across a sheet's folds or
/// arcs (mitcad#5792) lies in the chart.
#[allow(clippy::large_enum_variant)]
enum ChartMap {
    /// On a lofted flange's flat facet, laid flat with it: the sketch point
    /// `(u, v)` at `origin + u x + v y`.
    Facet {
        origin: [f64; 2],
        x: [f64; 2],
        y: [f64; 2],
    },
    /// On a roll's flat or curved region: the sketch point in the model
    /// (on the sketch's plane, or wrapped onto the region), then by the
    /// roll's map of that region's piece of the profile, continued past
    /// the piece's ends and the roll's (chart y along the piece's line,
    /// chart x the angle turned times the neutral radius).
    Rolled {
        roll: RolledEmbedding,
        piece: usize,
        place: SketchOn,
    },
}

impl ChartMap {
    /// The map of a sketch on the plane of the facet `facet` maps into the
    /// chart (its front's frame there).
    fn facet(sketch: &SketchFrame, facet: &SketchFrame) -> Self {
        let d = sub(sketch.origin, facet.origin);
        Self::Facet {
            origin: [dot(d, facet.x_axis), dot(d, facet.y_axis)],
            x: [
                dot(sketch.x_axis, facet.x_axis),
                dot(sketch.x_axis, facet.y_axis),
            ],
            y: [
                dot(sketch.y_axis, facet.x_axis),
                dot(sketch.y_axis, facet.y_axis),
            ],
        }
    }

    /// The chart point of a sketch point.
    fn chart(&self, p: [f64; 2]) -> Option<[f64; 2]> {
        match self {
            Self::Facet { origin, x, y } => Some([
                origin[0] + p[0] * x[0] + p[1] * y[0],
                origin[1] + p[0] * x[1] + p[1] * y[1],
            ]),
            Self::Rolled { roll, piece, place } => {
                let model = match place {
                    SketchOn::Plane(f) => {
                        add(f.origin, add(scale(f.x_axis, p[0]), scale(f.y_axis, p[1])))
                    }
                    SketchOn::Wrapped(d) => d.point(p),
                };
                region_chart(roll, roll.pieces.get(*piece)?, model)
            }
        }
    }
}

/// The chart point of a model point by the roll's map of one line piece
/// of its profile, continued past the piece's ends (along its line) and
/// past the roll's start and end (the angle turned on); None at the axis.
fn region_chart(r: &RolledEmbedding, piece: &RolledPiece, p: V3) -> Option<[f64; 2]> {
    use std::f64::consts::{PI, TAU};
    let d = sub(p, r.centre);
    let h = dot(d, r.axis);
    let w = sub(d, scale(r.axis, h));
    let rho = dot(w, w).sqrt();
    if rho <= 1e-12 {
        return None;
    }
    // The angle nearest the middle of the roll's turn.
    let middle = 0.5 * r.angle_extent;
    let mut phi = dot(w, r.angular_direction).atan2(dot(w, r.radial_start));
    while phi < middle - PI {
        phi += TAU;
    }
    while phi > middle + PI {
        phi -= TAU;
    }
    let along = [piece.end[0] - piece.start[0], piece.end[1] - piece.start[1]];
    let length = along[0].hypot(along[1]);
    if length <= 1e-12 {
        return None;
    }
    let s = ((rho - piece.start[0]) * along[0] + (h - piece.start[1]) * along[1]) / length;
    Some([
        phi * r.neutral_radius,
        piece.from + s * (piece.to - piece.from) / length,
    ])
}

impl Developed {
    /// The body point of a chart point `depth` behind the front, the
    /// chart's map continued past the sheet's edges (a notch's profile
    /// reaches past them): on a lofted flange by the nearest of the
    /// rulings' triangles, on a roll along its profile's first or last
    /// piece and on round its axis.
    fn extended(&self, chart: [f64; 2], depth: f64) -> V3 {
        match self {
            Self::Lofted(l) => extended_point(l, chart, depth),
            Self::Rolled(r) => r.point(chart, depth),
            Self::Swept(_) | Self::Plane { .. } => self.point(chart, depth),
        }
    }

    /// The chart's lines where its map onto the body's front and back
    /// turns (mitcad#5792): where a lofted flange's facet meets a bend or a
    /// formed region, or folds sharply, and where a contour roll's flat
    /// region meets an arc. The front and the back are stretched across a
    /// bend as their radii are and not on a facet, so a profile that
    /// crosses such a line obliquely turns there, at the front and at the
    /// back by different angles; a tube smoothed over that turn leans out
    /// of square by about a hundredth of a millimetre over a step.
    fn kinks(&self) -> Vec<[[f64; 2]; 2]> {
        match self {
            Self::Lofted(l) => l
                .lines
                .iter()
                .flat_map(|x| {
                    if x.radius > 0.0 && x.tangents.len() == 2 {
                        x.tangents.clone()
                    } else {
                        vec![[x.start, x.end]]
                    }
                })
                .collect(),
            Self::Rolled(r) => {
                let mut ys: Vec<f64> = r.pieces.iter().flat_map(|p| [p.from, p.to]).collect();
                ys.sort_by(f64::total_cmp);
                ys.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
                ys.into_iter().map(|y| [[0.0, y], [1.0, y]]).collect()
            }
            Self::Swept(_) | Self::Plane { .. } => Vec::new(),
        }
    }

    /// The refusal of a cut across a fold or an arc Across Bends does not
    /// list.
    fn not_listed(&self) -> &'static str {
        match self {
            Self::Lofted(_) => {
                "the cut runs across a fold of the lofted flange that Across Bends does not list: \
                 add that bend, or keep the cut within the facet its sketch lies on"
            }
            Self::Rolled(_) | Self::Swept(_) | Self::Plane { .. } => {
                "the cut runs across an arc of the contour roll's profile that Across Bends does \
                 not list: add that bend, or keep the cut within the region its sketch lies on"
            }
        }
    }
}

/// A lofted flange's chart point `depth` behind the front: as the rulings'
/// triangle that holds it maps it, or past the transition's edges as the
/// nearest triangle's plane continued.
fn extended_point(l: &LoftedEmbedding, p: [f64; 2], depth: f64) -> V3 {
    let cross2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut best: Option<(f64, [V3; 3], [[f64; 2]; 3])> = None;
    for pair in l.rulings.windows(2) {
        let (r, s) = (&pair[0], &pair[1]);
        let [r0, r1, s0, s1] = bend_pair_at(l, r, s, depth);
        for (m, c) in [
            ([r0, r1, s0], [r.chart[0], r.chart[1], s.chart[0]]),
            ([r1, s1, s0], [r.chart[1], s.chart[1], s.chart[0]]),
        ] {
            if cross2(c[0], c[1], c[2]).abs() <= 1e-18 {
                continue;
            }
            let off = super::outside(p, c);
            if best.as_ref().is_none_or(|(b, _, _)| off < *b) {
                best = Some((off, m, c));
            }
        }
    }
    let Some((_, m, c)) = best else {
        return [f64::NAN; 3];
    };
    let area = cross2(c[0], c[1], c[2]);
    let u = cross2(p, c[1], c[2]) / area;
    let v = cross2(c[0], p, c[2]) / area;
    let w = 1.0 - u - v;
    add(add(scale(m[0], u), scale(m[1], v)), scale(m[2], w))
}

/// Whether the rulings `r` and `s` bound a piece of a press brake fold's
/// bend (mitcad#5792): their chart ends all lie between the bend's tangent
/// lines (or on one). There the material direction turns from ruling to
/// ruling: the rulings' triangles are chords of the bend, whose own normals
/// are up to half a step off the bend's (0.35 degrees on a quarter turn, a
/// hundredth of a millimetre through 2 mm), so a point's direction is the
/// two rulings' mixed by where it lies between them.
fn in_bend(l: &LoftedEmbedding, r: &LoftedRuling, s: &LoftedRuling) -> bool {
    let cross2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let side = |t: [[f64; 2]; 2], q: [f64; 2]| {
        let length = (t[1][0] - t[0][0]).hypot(t[1][1] - t[0][1]);
        if length <= 1e-12 {
            0.0
        } else {
            cross2(t[0], t[1], q) / length
        }
    };
    l.lines
        .iter()
        .filter(|x| x.radius > 0.0 && x.tangents.len() == 2)
        .any(|x| {
            [r.chart[0], r.chart[1], s.chart[0], s.chart[1]]
                .iter()
                .all(|q| {
                    let (a, b) = (side(x.tangents[0], *q), side(x.tangents[1], *q));
                    a.abs() <= 1e-6 || b.abs() <= 1e-6 || a * b < 0.0
                })
        })
}

/// Two rulings' ends `depth` behind the front as [`super::pair_at`] gives
/// them, but on a fold's bend each ruling's moved along its own material
/// direction ([`in_bend`]), as the bend's back lies behind its front.
fn bend_pair_at(l: &LoftedEmbedding, r: &LoftedRuling, s: &LoftedRuling, depth: f64) -> [V3; 4] {
    if !in_bend(l, r, s) {
        return super::pair_at(l, r, s, depth);
    }
    let (dr, ds) = (
        depth - super::ruling_depth(l, r),
        depth - super::ruling_depth(l, s),
    );
    [
        add(r.model[0], scale(r.front_to_back, dr)),
        add(r.model[1], scale(r.front_to_back, dr)),
        add(s.model[0], scale(s.front_to_back, ds)),
        add(s.model[1], scale(s.front_to_back, ds)),
    ]
}

/// The material direction at a chart point on a fold's bend: the two
/// rulings' around it mixed by where it lies ([`in_bend`]); None off the
/// bends (a facet's triangles give its own).
fn bend_normal(l: &LoftedEmbedding, p: [f64; 2]) -> Option<V3> {
    let cross2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    for pair in l.rulings.windows(2) {
        let (r, s) = (&pair[0], &pair[1]);
        let (nr, ns) = (r.front_to_back, s.front_to_back);
        for (c, n) in [
            ([r.chart[0], r.chart[1], s.chart[0]], [nr, nr, ns]),
            ([r.chart[1], s.chart[1], s.chart[0]], [nr, ns, ns]),
        ] {
            let area = cross2(c[0], c[1], c[2]);
            if area.abs() <= 1e-18 {
                continue;
            }
            let u = cross2(p, c[1], c[2]) / area;
            let v = cross2(c[0], p, c[2]) / area;
            let w = 1.0 - u - v;
            if u < -1e-9 || v < -1e-9 || w < -1e-9 || !in_bend(l, r, s) {
                continue;
            }
            return super::unit3(add(add(scale(n[0], u), scale(n[1], v)), scale(n[2], w)));
        }
    }
    None
}

/// A body point located on a lofted flange's chart as [`located`] does, but
/// on a fold's bend by the triangles between the rulings' own front points
/// ([`bend_pair_at`]; mitcad#5792). [`located`] moves both rulings of a
/// pair along the first one's material direction, which on a bend sets the
/// second one's front point a step's turn times the neutral depth aside
/// (0.0125 mm on a quarter turn of 128 steps, 1 mm deep) and up to a tenth
/// of a micrometre off the front: enough for a back edge of a cut across
/// the bend to miss [`ON`] and its chart point to be 0.0125 mm off.
fn bend_located(l: &LoftedEmbedding, x: V3, target: f64, slack: f64) -> Option<Located> {
    let mut best: Option<(f64, Located)> = None;
    for pair in l.rulings.windows(2) {
        let (r, s) = (&pair[0], &pair[1]);
        let [r0, r1, s0, s1] = bend_pair_at(l, r, s, 0.0);
        for (m, c) in [
            ([r0, r1, s0], [r.chart[0], r.chart[1], s.chart[0]]),
            ([r1, s1, s0], [r.chart[1], s.chart[1], s.chart[0]]),
        ] {
            let Some((frame, normal)) = super::triangle_frame(m, c, r.front_to_back) else {
                continue;
            };
            let d = sub(x, frame.origin);
            let p = [dot(d, frame.x_axis), dot(d, frame.y_axis)];
            let beside = super::outside(p, c);
            if beside > slack {
                continue;
            }
            let depth = dot(sub(x, m[0]), normal);
            let score = (depth - target).abs() + beside;
            if best.as_ref().is_none_or(|(b, _)| score < *b) {
                best = Some((
                    score,
                    Located {
                        chart: p,
                        depth,
                        front_to_back: normal,
                        frame,
                    },
                ));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// The slots of the bends Across Bends lists (mitcad#5792), each one of the
/// sheet's `count` folds or arcs of its feature `feature`, or `foreign`.
fn listed_bends(
    open: &[BendId],
    feature: crate::ids::FeatureUid,
    count: usize,
    foreign: &str,
) -> Result<std::collections::BTreeSet<u32>, String> {
    open.iter()
        .map(|b| {
            if b.feature == feature && (b.slot as usize) < count {
                Ok(b.slot)
            } else {
                Err(foreign.to_owned())
            }
        })
        .collect()
}

/// Whether the segments `a`-`b` and `c`-`d` cross or touch.
fn segments_meet(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let cross2 = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let (d1, d2) = (cross2(c, d, a), cross2(c, d, b));
    let (d3, d4) = (cross2(a, b, c), cross2(a, b, d));
    d1 * d2 <= 0.0 && d3 * d4 <= 0.0 && (d1 != d2 || d3 != d4)
}

/// Whether a point lies inside a closed polygon (even-odd).
fn in_polygon(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    let n = polygon.len();
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Whether a point lies inside an area of loops (even-odd over them all:
/// an outer loop less its holes).
fn in_area(loops: &[Vec<[f64; 2]>], p: [f64; 2]) -> bool {
    loops.iter().filter(|l| in_polygon(l, p)).count() % 2 == 1
}

/// The folds of a lofted flange (by their slots) that loops in the chart
/// run across: crossing its line or the lines where its bend meets the
/// facets, or lying within its bend.
fn folds_crossed(folds: &[LoftedLine], loops: &[Vec<[f64; 2]>]) -> std::collections::BTreeSet<u32> {
    let mut out = std::collections::BTreeSet::new();
    for (k, fold) in folds.iter().enumerate() {
        let mut lines = vec![[fold.start, fold.end]];
        lines.extend(fold.tangents.iter().copied());
        let crosses = loops.iter().any(|lp| {
            (0..lp.len()).any(|i| {
                let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
                lines.iter().any(|l| segments_meet(a, b, l[0], l[1]))
            })
        });
        let within = match fold.tangents.as_slice() {
            [a, b] => {
                let strip = [a[0], a[1], b[1], b[0]];
                loops.iter().flatten().any(|p| in_polygon(&strip, *p))
            }
            _ => false,
        };
        if crosses || within {
            out.insert(k as u32);
        }
    }
    out
}

/// The arcs of a contour roll's profile (by their slots; each its chart y
/// from and to) that loops in the chart reach onto.
fn arcs_crossed(arcs: &[[f64; 2]], loops: &[Vec<[f64; 2]>]) -> std::collections::BTreeSet<u32> {
    let ys = loops.iter().flatten().map(|p| p[1]);
    let low = ys.clone().fold(f64::INFINITY, f64::min);
    let high = ys.fold(f64::NEG_INFINITY, f64::max);
    arcs.iter()
        .enumerate()
        .filter(|(_, [from, to])| high > from + 1e-6 && low < to - 1e-6)
        .map(|(k, _)| k as u32)
        .collect()
}

/// A curve of the tube [`cut_across`] builds, at its parameters: its
/// points and their derivatives by the fraction along the profile's curve.
#[derive(Default)]
struct Side {
    points: Vec<V3>,
    derivatives: Vec<V3>,
}

/// A cubic B-spline through a [`Side`]'s points at the parameters `at`
/// (rising from 0 to 1), each span a Hermite cubic of its ends'
/// derivatives (smooth: tangent continuous at every point).
fn hermite_curve(at: &[f64], side: &Side) -> Curve3 {
    let n = side.points.len() - 1;
    let mut poles = Vec::with_capacity(3 * n + 1);
    for i in 0..n {
        let h = at[i + 1] - at[i];
        poles.push(side.points[i]);
        poles.push(add(side.points[i], scale(side.derivatives[i], h / 3.0)));
        poles.push(sub(
            side.points[i + 1],
            scale(side.derivatives[i + 1], h / 3.0),
        ));
    }
    poles.push(side.points[n]);
    let mut knots = vec![at[0]; 4];
    for s in &at[1..n] {
        knots.extend([*s; 3]);
    }
    knots.extend([at[n]; 4]);
    Curve3::BSpline {
        degree: 3,
        poles,
        weights: Vec::new(),
        knots,
    }
}

/// The parameters (fractions along a profile's curve, `at` its chart
/// point) at which [`cut_across`] samples it: [`SAMPLES`] equal steps, and
/// on each side of every point where it crosses one of the `kinks` lines
/// (found by halving between the points of a finer division) a step
/// [`TURN`] away along the chart. The body turns at such a crossing, its
/// front and back by different angles; the tube stays smooth and takes the
/// turn within those two steps, so it leans out of square there by about
/// the turn's angle times twice [`TURN`] over 8 (a micrometre for 0.17
/// rad),
/// where smoothing it over an equal step leaned it 0.015 mm. The tube has
/// no crease on the body's edge between the faces either side, which the
/// kernel's intersections did not close around on a contour roll. Equal
/// steps between or beside those two give way; points closer than 1e-4
/// of the fraction are one.
fn kinked_steps(
    at: &dyn Fn(f64) -> Result<[f64; 2], String>,
    kinks: &[[[f64; 2]; 2]],
) -> Result<Vec<f64>, String> {
    const FINER: usize = 8;
    const APART: f64 = 1e-4;
    let equal = (0..=SAMPLES).map(|k| k as f64 / SAMPLES as f64);
    if kinks.is_empty() {
        return Ok(equal.collect());
    }
    let side = |line: &[[f64; 2]; 2], q: [f64; 2]| {
        let [a, b] = *line;
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        ((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])) / length.max(1e-300)
    };
    let mut crossings: Vec<f64> = Vec::new();
    let mut length = 0.0;
    {
        let n = SAMPLES * FINER;
        let mut last = at(0.0)?;
        for j in 1..=n {
            let (s0, s1) = ((j - 1) as f64 / n as f64, j as f64 / n as f64);
            let here = at(s1)?;
            for line in kinks {
                let (mut lo, mut hi) = (s0, s1);
                let (mut f_lo, f_hi) = (side(line, last), side(line, here));
                if f_lo * f_hi >= 0.0 {
                    continue;
                }
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    let f_mid = side(line, at(mid)?);
                    if f_lo * f_mid <= 0.0 {
                        hi = mid;
                    } else {
                        (lo, f_lo) = (mid, f_mid);
                    }
                }
                crossings.push(0.5 * (lo + hi));
            }
            length += (here[0] - last[0]).hypot(here[1] - last[1]);
            last = here;
        }
    }
    // The two steps' distance as a fraction, wider than the difference
    // quotients' (1e-5) so each derivative is one side's.
    let apart = (TURN / length.max(1e-300)).max(4e-5);
    let mut candidates: Vec<f64> = equal
        .filter(|s| {
            *s == 0.0 || *s == 1.0 || crossings.iter().all(|c| (s - c).abs() > apart + APART)
        })
        .chain(crossings.iter().flat_map(|c| [c - apart, c + apart]))
        .filter(|s| (0.0..=1.0).contains(s))
        .collect();
    candidates.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for s in candidates {
        if out.last().is_none_or(|last| s - last > APART) {
            out.push(s);
        }
    }
    if out.last() != Some(&1.0) {
        if out.last().is_some_and(|last| 1.0 - last <= APART) {
            out.pop();
        }
        out.push(1.0);
    }
    Ok(out)
}

/// How far either side of a crossing of a line the chart's map turns at
/// the tube of [`cut_across`] has a point (mm along the chart).
const TURN: f64 = 0.025;

/// A sheet's material regions as polygons in the chart (16 points an
/// edge), each its loops.
fn material_areas(regions: &[MaterialRegion]) -> Result<Vec<Vec<Vec<[f64; 2]>>>, String> {
    regions
        .iter()
        .map(|region| {
            region
                .loops
                .iter()
                .map(|lp| {
                    let mut points = Vec::new();
                    for edge in &lp.edges {
                        let (a, b) = (edge.curve.range.first, edge.curve.range.last);
                        for k in 0..16 {
                            points.push(edge.curve.point(a + (b - a) * f64::from(k) / 16.0)?);
                        }
                    }
                    Ok(points)
                })
                .collect()
        })
        .collect()
}

/// A developed Sheet Cut carried across a lofted flange's folds or a
/// contour roll's arcs (mitcad#5792). Each sketch's profiles are laid into
/// the chart from the facet or region the sketch lies on (`to_chart`: a
/// facet's own map, the roll's map of the region continued past it); the
/// folds or arcs they reach must be the ones listed (`crossed`, `listed`).
/// Each profile's curve, sampled at [`SAMPLES`] steps and mapped onto the
/// body a little in front of the front and a little behind the back along
/// the chart's material direction, gives a ruled band between the two
/// curves (`Kernel::ruled_bands`): its straight lines run through the
/// thickness at right angles to the region they cross, on a facet, a bend
/// or an arc alike. The bands split the body (`Kernel::split_body`), the
/// pieces whose own faces lie inside the profiles in the chart are taken
/// away, and the sheet is re-derived from the piece left ([`rederived`]).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn cut_across<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    d: &SheetCutDef<f64>,
    state: SheetState,
    rules: &SheetRulesDef<f64>,
    surface: &Developed,
    listed: &std::collections::BTreeSet<u32>,
    crossed: &dyn Fn(&[Vec<[f64; 2]>]) -> std::collections::BTreeSet<u32>,
    to_chart: &dyn Fn(&crate::features::SketchOutput) -> Result<ChartMap, &'static str>,
) -> Result<FeatureOutput<K::Shape>, String> {
    use crate::kernel::{RuledBand, ToolInput};
    let t = rules.thickness;
    let over = (0.01 * t).min(0.01);
    let slack = 2.0 * t + 1e-3;
    let current = ctx.body(d.body)?;
    let (index, panel, _) = Developed::of(&state)?;
    let lost =
        || "an edge of the cut could not be carried across the bends with the sheet".to_owned();
    let mut sketches: Vec<crate::ids::FeatureUid> = d.profiles.iter().map(|p| p.sketch).collect();
    sketches.sort();
    sketches.dedup();
    // Each profile region's loops in the chart, and the bands through the
    // thickness along their curves.
    let mut areas: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
    let mut bands: Vec<RuledBand> = Vec::new();
    let kinks = surface.kinks();
    for uid in sketches {
        let sketch = ctx.sketch(uid)?;
        let map = to_chart(&sketch)?;
        let regions = super::super::cut::found_profiles_of(
            ctx,
            &sketch,
            uid,
            d.profiles.iter().filter(|p| p.sketch == uid),
        )?;
        for region in &regions {
            let mut loops = Vec::new();
            for lp in &region.loops {
                let mut points: Vec<[f64; 2]> = Vec::new();
                for (segment, reverse) in lp.segments.iter().zip(lp.reversed()) {
                    let curve = BoundedCurve2::from_geometry(segment.geometry.clone())?;
                    let (a, b) = if reverse {
                        (curve.range.last, curve.range.first)
                    } else {
                        (curve.range.first, curve.range.last)
                    };
                    let at = |s: f64| -> Result<[f64; 2], String> {
                        map.chart(curve.point(a + s * (b - a))?).ok_or_else(lost)
                    };
                    // Equal steps, and two close steps around each point
                    // where the profile crosses a line the map turns at
                    // ([`Developed::kinks`]), which take the turn.
                    let params = kinked_steps(&at, &kinks)?;
                    let mut chart = Vec::with_capacity(params.len());
                    let mut sides: [Side; 2] = Default::default();
                    let h = 1e-5;
                    for &s in &params {
                        let (s0, s1) = ((s - h).max(0.0), (s + h).min(1.0));
                        let (c, c0, c1) = (at(s)?, at(s0)?, at(s1)?);
                        chart.push(c);
                        for (side, depth) in sides.iter_mut().zip([-over, t + over]) {
                            let (p0, p1) =
                                (surface.extended(c0, depth), surface.extended(c1, depth));
                            side.points.push(surface.extended(c, depth));
                            side.derivatives.push(scale(sub(p1, p0), 1.0 / (s1 - s0)));
                        }
                    }
                    let finite = |v: &V3| v.iter().all(|x| x.is_finite());
                    if !sides.iter().all(|side| {
                        side.points.iter().all(finite) && side.derivatives.iter().all(finite)
                    }) {
                        return Err(lost());
                    }
                    let [front, back] = sides;
                    // Named as sketch curves are, one after another (the
                    // walls' faces are named after them).
                    bands.push(RuledBand {
                        name: format!("c{}", bands.len() + 1),
                        from: hermite_curve(&params, &front),
                        to: hermite_curve(&params, &back),
                    });
                    points.extend(&chart[..chart.len() - 1]);
                }
                loops.push(points);
            }
            areas.push(loops);
        }
    }
    // The folds or arcs it reaches are the ones listed.
    let all: Vec<Vec<[f64; 2]>> = areas.iter().flatten().cloned().collect();
    if !crossed(&all).is_subset(listed) {
        return Err(surface.not_listed().into());
    }
    let mut output = FeatureOutput::default();
    // A cut that does not reach the sheet's material changes nothing.
    let material = material_areas(&state.charts[index].regions)?;
    let inside = |p: &[f64; 2]| areas.iter().any(|loops| in_area(loops, *p));
    let reaches = all
        .iter()
        .flatten()
        .any(|p| material.iter().any(|m| in_area(m, *p)))
        || material.iter().flatten().flatten().any(inside);
    if !reaches {
        ctx.warn("the cut profiles do not reach the sheet material");
        super::super::finish(&mut output, state, rules, current)?;
        return Ok(output);
    }
    let tube = ctx
        .kernel
        .ruled_bands(ctx.uid, &bands)
        .map_err(|e| crate::notice::user_message(&e.to_string()))?;
    let pieces = ctx
        .kernel
        .split_body(ctx.uid, &current, &ToolInput::Body { shape: &tube }, false)
        .map_err(|e| crate::notice::user_message(&e.to_string()))?;
    // The sheet's own faces (the feature's, and a lofted flange's flanges'
    // and hems'): a piece whose own faces lie inside the profiles in the
    // chart is taken away.
    let own: std::collections::BTreeSet<String> = std::iter::once(panel.feature)
        .chain(state.charts.iter().map(|p| match p.domain {
            SheetDomainRef::Panel(id) => id.feature,
            SheetDomainRef::Bend(id) => id.feature,
        }))
        .map(|f| format!("{f}:"))
        .collect();
    let mut kept = Vec::new();
    for piece in pieces {
        let faces = ctx
            .kernel
            .face_points(&piece)
            .map_err(|e| crate::notice::user_message(&e.to_string()))?;
        let (mut within, mut without) = (0usize, 0usize);
        for p in faces
            .iter()
            .filter(|f| own.iter().any(|o| f.name.starts_with(o.as_str())))
            .flat_map(|f| &f.points)
        {
            if let Some(at) = surface.locate(*p, 0.5 * t, slack) {
                if inside(&at.chart) {
                    within += 1;
                } else {
                    without += 1;
                }
            }
        }
        if without > within {
            kept.push(piece);
        }
    }
    let shape = match kept.len() {
        0 => return Err(surface.removes_all().into()),
        1 => kept.pop().expect("one piece"),
        _ => return Err(surface.cut_parts().into()),
    };
    let state = rederived(ctx, state, t, &current, &shape).map_err(refusal)?;
    super::super::finish(&mut output, state, rules, shape)?;
    Ok(output)
}
