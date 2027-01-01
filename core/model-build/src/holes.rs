// SPDX-License-Identifier: MIT
//! Where the holes of a placed profile are (mitcad#7472): each Hole
//! feature's axes, and those of a thread on a core bore's wall that stands
//! for one (mitcad#8176), in the profile's coordinates, with its size, whoever made
//! it (a connection, a connector, the part's own machining or the user), and
//! the supplier's machining codes for the holes at an end. The cut list
//! lists them, and a new connection is checked against them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geometry::{V3, add, cross, dot, norm, scale, sub, unit};
use crate::parts::PartInfo;
use crate::{BoreThread, MachiningCode};
use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::hole::placement_points;
use mitcad_model::features::{FeatureDef, HoleExtent, HoleKind, HolePlacement, SketchPoint};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::ParamId;
use mitcad_model::sketch::geometry::Curve2;

/// Sizes this near are the same, mm.
const SAME: f64 = 0.05;

/// One hole of a part, in the part's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PartHole {
    pub feature: FeatureUid,
    /// Where it starts, and the unit direction into the material.
    pub origin: V3,
    pub direction: V3,
    pub diameter: f64,
    /// None: through.
    pub depth: Option<f64>,
    pub thread: Option<String>,
    /// `counterbore` or `countersink` with its diameter and depth (a
    /// countersink's from its angle).
    pub mouth: Option<(&'static str, f64, f64)>,
}

/// Where a hole is on a profile cut to length, for the cut list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HolePlace {
    /// `a` or `b`: the end it is at, or nearest to.
    pub end: String,
    /// From that end to its axis; 0 for a hole into the end.
    pub from_end: f64,
    /// `end`, or the side it goes in from: `x+`, `x-`, `y+`, `y-`; empty
    /// for a slanted hole.
    pub side: String,
    /// `simple`, `counterbore` or `countersink`.
    pub style: String,
    /// The counterbore's or countersink's diameter and depth.
    #[serde(default)]
    pub mouth: Option<[f64; 2]>,
    pub through: bool,
}

/// The holes of a part at the timeline marker; one whose place cannot be
/// read (its feature failed) is left out.
pub fn part_holes<K: Kernel>(doc: &Document<K>, info: &PartInfo) -> Vec<PartHole> {
    let params = doc.parameters();
    let value = |id: &ParamId| params.value(*id).unwrap_or(f64::NAN);
    let threads = bore_threads(doc);
    let mut out = Vec::new();
    for entry in doc.features() {
        if entry.component != info.component {
            continue;
        }
        // A thread on a core bore's wall: the drilled hole it stands for.
        if let (FeatureDef::Thread(thread), Some(bore)) = (&entry.def, threads.get(&entry.uid)) {
            let Some(end) = info.mount(&bore.end) else {
                continue;
            };
            let out_of = crate::geometry::z_axis(end);
            let beside = dot(sub(bore.point, end.translation), out_of);
            out.push(PartHole {
                feature: entry.uid,
                origin: sub(bore.point, scale(out_of, beside)),
                direction: scale(out_of, -1.0),
                diameter: bore.diameter,
                depth: thread.length.as_ref().map(value),
                thread: Some(thread.thread.designation.clone()),
                mouth: None,
            });
            continue;
        }
        let FeatureDef::Hole(hole) = &entry.def else {
            continue;
        };
        let Some((points, normal)) = places(doc, info, &hole.placement) else {
            continue;
        };
        let Some(normal) = unit(normal) else {
            continue;
        };
        let direction = if hole.flip {
            normal
        } else {
            scale(normal, -1.0)
        };
        let diameter = value(&hole.diameter);
        let mouth = match &hole.kind {
            HoleKind::Counterbore { diameter, depth } => {
                Some(("counterbore", value(diameter), value(depth)))
            }
            HoleKind::Countersink { diameter: d, angle } => {
                let (d, angle) = (value(d), value(angle));
                Some(("countersink", d, (d - diameter) / 2.0 / (angle / 2.0).tan()))
            }
            _ => None,
        };
        for origin in points {
            out.push(PartHole {
                feature: entry.uid,
                origin,
                direction,
                diameter,
                depth: match &hole.extent {
                    HoleExtent::Distance { depth } => Some(value(depth)),
                    _ => None,
                },
                thread: hole
                    .thread
                    .as_ref()
                    .map(|t| t.designation.clone())
                    .filter(|t| !t.is_empty()),
                mouth,
            });
        }
    }
    out
}

/// The threads that Build put on core bores as wide as their drill
/// (mitcad#8176), by their features.
pub(crate) fn bore_threads<K: Kernel>(doc: &Document<K>) -> BTreeMap<FeatureUid, &BoreThread> {
    doc.assembly()
        .components
        .iter()
        .filter_map(|c| c.build.as_ref())
        .flat_map(|record| &record.threads)
        .map(|thread| (thread.feature, thread))
        .collect()
}

/// A hole feature's points and the normal it goes against.
fn places<K: Kernel>(
    doc: &Document<K>,
    info: &PartInfo,
    placement: &HolePlacement,
) -> Option<(Vec<V3>, V3)> {
    let params = doc.parameters();
    // Onto the plane through `o` across `n`.
    let onto = |points: &[V3], o: V3, n: V3| -> Vec<V3> {
        points
            .iter()
            .map(|p| sub(*p, scale(n, dot(sub(*p, o), n))))
            .collect()
    };
    match placement {
        HolePlacement::Plane { plane, points } => {
            // Build's own holes stand on mount frames.
            let mitcad_model::features::GeomRef::Mount { name, .. } = plane else {
                return None;
            };
            let t = info.mount(name)?;
            let n = crate::geometry::z_axis(t);
            Some((onto(points, t.translation, n), n))
        }
        HolePlacement::At { at } => {
            let at = at
                .map_params("at.", &mut |_, id: &ParamId| params.value(*id).ok_or(()))
                .ok()?;
            let placed = doc.place_frame(&at).ok()?;
            let n = placed.frame.normal();
            // Into a shaft or a hole along its axis.
            let n = if placed.seat.is_some() {
                scale(n, -1.0)
            } else {
                n
            };
            Some((vec![placed.frame.origin], n))
        }
        HolePlacement::Face { body, face, points } => {
            let shape = doc.body_shape(*body)?;
            match doc.kernel().face_geometry(shape, face).ok()? {
                SurfaceGeometry::Plane { origin, normal } => {
                    let n = unit(normal)?;
                    Some((onto(points, origin, n), n))
                }
                _ => None,
            }
        }
        HolePlacement::SketchPoints {
            sketch,
            points,
            all,
            start: None,
        } => {
            let output = doc.sketch_output(*sketch)?;
            // Every point of the sketch, as the Hole command makes them.
            let every: Vec<SketchPoint> = match (*all, doc.feature(*sketch).map(|e| &e.def)) {
                (true, Some(FeatureDef::Sketch(def))) => placement_points(def)
                    .into_iter()
                    .map(SketchPoint::Point)
                    .collect(),
                _ => points.clone(),
            };
            let at: Vec<V3> = every
                .iter()
                .filter_map(|p| {
                    let uv = match p {
                        SketchPoint::At(uv) => *uv,
                        SketchPoint::Point(id) => *output.solved.points.get(id)?,
                        SketchPoint::Center(curve) => match output.solved.curves.get(curve)? {
                            Curve2::Circle { center, .. } | Curve2::Arc { center, .. } => *center,
                            _ => return None,
                        },
                    };
                    Some(output.frame.point(uv))
                })
                .collect();
            (!at.is_empty()).then(|| (at, output.frame.normal()))
        }
        _ => None,
    }
}

/// Where a hole is on a profile whose material runs from `ends[0]` to
/// `ends[1]` along its z.
pub fn hole_place(hole: &PartHole, ends: [f64; 2]) -> HolePlace {
    let d = hole.direction;
    let into_end = d[2].abs() > 1.0 - 1e-6;
    let near_b = if into_end {
        d[2] < 0.0
    } else {
        hole.origin[2] > (ends[0] + ends[1]) / 2.0
    };
    let from_end = if into_end {
        0.0
    } else if near_b {
        ends[1] - hole.origin[2]
    } else {
        hole.origin[2] - ends[0]
    };
    let side = if into_end {
        "end"
    } else if d[0].abs() > 1.0 - 1e-6 {
        if d[0] < 0.0 { "x+" } else { "x-" }
    } else if d[1].abs() > 1.0 - 1e-6 {
        if d[1] < 0.0 { "y+" } else { "y-" }
    } else {
        ""
    };
    HolePlace {
        end: if near_b { "b" } else { "a" }.to_owned(),
        from_end,
        side: side.to_owned(),
        style: hole.mouth.map_or("simple", |m| m.0).to_owned(),
        mouth: hole.mouth.map(|m| [m.1, m.2]),
        through: hole.depth.is_none(),
    }
}

/// A hole as the codes are matched against it.
#[derive(Debug, Clone, PartialEq)]
pub struct AtEnd {
    pub place: HolePlace,
    pub diameter: f64,
    pub thread: Option<String>,
}

fn matches(code: &crate::CodeHole, hole: &AtEnd) -> bool {
    let size = |v: &Option<crate::MetaValue>, is: f64| {
        v.as_ref()
            .and_then(crate::MetaValue::millimetres)
            .is_none_or(|v| (v - is).abs() <= SAME)
    };
    let end = hole.place.side == "end";
    let style = if code.kind.is_empty() {
        "simple"
    } else {
        code.kind.as_str()
    };
    let axis = hole.place.side.get(..1).unwrap_or_default();
    (code.at == "end") == end
        && !hole.place.side.is_empty()
        && style == hole.place.style
        && size(&code.diameter, hole.diameter)
        && match (&code.thread, &hole.thread) {
            (Some(a), Some(b)) => a.trim().eq_ignore_ascii_case(b.trim()),
            (None, None) => true,
            _ => false,
        }
        && code.through.is_none_or(|t| t == hole.place.through)
        // One without a distance stands for no hole across the profile.
        && (end || (code.from_end.is_some() && size(&code.from_end, hole.place.from_end)))
        && (end || code.axis.is_empty() || code.axis == axis)
}

/// How an end is ordered (mitcad#7472): the supplier's code, and which of
/// the row's holes at that end it does not cover, the user's own work.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EndCode {
    pub code: Option<String>,
    /// What the code means, for people.
    pub name: String,
    /// Its connector comes mounted.
    pub mounted: bool,
    /// Indices into the row's machining.
    pub own: Vec<usize>,
}

/// The code whose holes are all among an end's, the one with the most
/// holes, and which of the end's holes it stands for. The holes left over
/// are the user's own work: no near code is given for them. `mounted`: the
/// connection ordered mounted at the end, None for the holes alone.
pub fn code_of<'a>(
    codes: &'a [MachiningCode],
    holes: &[AtEnd],
    mounted: Option<&str>,
) -> Option<(&'a MachiningCode, Vec<usize>)> {
    let mut best: Option<(&MachiningCode, Vec<usize>)> = None;
    let ordered = |c: &&MachiningCode| match mounted {
        None => !c.mounted,
        Some(id) => c.mounted && (c.connection.is_empty() || c.connection == id),
    };
    for code in codes.iter().filter(ordered).filter(|c| !c.holes.is_empty()) {
        let mut used: Vec<usize> = Vec::new();
        let all = code.holes.iter().all(|wanted| {
            let found = holes
                .iter()
                .enumerate()
                .position(|(i, h)| !used.contains(&i) && matches(wanted, h));
            found.is_some_and(|i| {
                used.push(i);
                true
            })
        });
        if all && best.as_ref().is_none_or(|(_, b)| used.len() > b.len()) {
            best = Some((code, used));
        }
    }
    best
}

/// The least distance between two segments, each from a point along a unit
/// direction for a length.
pub(crate) fn segments_apart(a: (V3, V3, f64), b: (V3, V3, f64)) -> f64 {
    let (p, u, la) = a;
    let (q, v, lb) = b;
    let w = sub(p, q);
    let (uv, uw, vw) = (dot(u, v), dot(u, w), dot(v, w));
    let den = 1.0 - uv * uv;
    let mut s = if den > 1e-12 {
        ((uv * vw - uw) / den).clamp(0.0, la)
    } else {
        0.0
    };
    let mut t = (vw + s * uv).clamp(0.0, lb);
    s = (t * uv - uw).clamp(0.0, la);
    t = (vw + s * uv).clamp(0.0, lb);
    norm(sub(add(p, scale(u, s)), add(q, scale(v, t))))
}

/// Whether two holes lie on one axis.
pub(crate) fn one_axis(o1: V3, d1: V3, o2: V3, d2: V3) -> bool {
    norm(cross(d1, d2)) < 1e-6 && norm(cross(sub(o2, o1), d1)) < 1e-3
}
