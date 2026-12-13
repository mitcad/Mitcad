// SPDX-License-Identifier: MIT
//! Walls of a formed sheet that meet without a bend between them
//! (mitcad#4088): the closed corners of an imported sheet-metal part (two
//! flanges joined at a corner, no relief), an end wall resting on a flange,
//! a flange running into another's bend. The body has them as one solid; a
//! sheet cannot, so the conversion rips them there by itself, as the Bend
//! Edges conversion rips every edge between two converted faces that is no
//! bend (mitcad#1949).
//!
//! The places are found where the body's faces meet: an edge between the
//! front or back face of one panel (a plane a thickness behind its front,
//! facing the other way) and the front or back face of another panel that
//! no bend joins to it, or one of a bend that is not its own.
//!
//! - Two panels that both end there (a corner, whichever runs past the
//!   other in the body) are cut apart as at a rip of the Bend Edges
//!   conversion ([`rip_keeps`]): on the plane bisecting their faces, half
//!   the Corner Gap off it each way, or one running past the other, as the
//!   Miter says; the plane passes through the line where their front faces'
//!   planes meet.
//! - A panel that ends on the face of another running on past it on both
//!   sides (an end wall resting on a flange) ends the Corner Gap short of
//!   that face ([`short_of`]).
//! - A bend that ends on a panel's face (its axis square to it) ends the
//!   Corner Gap short of it; a panel whose edge rests on another's bend is
//!   cut back the Corner Gap from where it touches it.
//!
//! The bends at the panels cut end square where all their material keeps
//! to what the panels keep to ([`bend_limit`]), as at a rip of the Bend
//! Edges conversion. Each place where two panels were cut apart is
//! recorded as a corner gap of the sheet (mitcad#2098).

use super::*;

/// A bend of the formed sheet, as the contacts need it: its front
/// cylinder's face, a point of its axis, its unit axis, the panels before
/// and after it.
pub(super) struct BendAt {
    pub(super) face: FaceName,
    pub(super) axis_point: V3,
    pub(super) axis: V3,
    pub(super) from: usize,
    pub(super) to: usize,
}

/// A place where walls of the sheet meet without a bend, and what is cut
/// there.
pub(super) struct Contact {
    /// The body's edges there (the first one's ends the gap's line).
    pub(super) edges: Vec<EdgeName>,
    pub(super) ends: [V3; 2],
    /// The ends of all its edges: where the sheet may differ from the body.
    pub(super) points: Vec<V3>,
    /// The two panels cut apart, for the gap's record; none where a bend
    /// meets a panel.
    pub(super) panels: Option<[usize; 2]>,
    /// Each panel cut there, what its walls keep to and what its bends do.
    pub(super) walls: Vec<(usize, Vec<Keep>, Vec<Keep>)>,
    /// Each bend cut there and what it keeps to.
    pub(super) bends: Vec<(usize, Vec<Keep>)>,
}

impl Contact {
    /// The places the contact paints: its edges.
    pub(super) fn places(&self) -> Vec<NoticePlace> {
        self.edges
            .iter()
            .map(|e| NoticePlace::edge(e.to_string()))
            .collect()
    }

    /// What the bend `n` (between `from` and `to`) keeps to here.
    pub(super) fn keeps_of(&self, n: usize, from: usize, to: usize) -> Vec<Keep> {
        let mut out: Vec<Keep> = Vec::new();
        for (panel, _, bend) in &self.walls {
            if *panel == from || *panel == to {
                out.extend_from_slice(bend);
            }
        }
        for (bend, keeps) in &self.bends {
            if *bend == n {
                out.extend_from_slice(keeps);
            }
        }
        out
    }
}

/// What a face of the body is to the contacts.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    /// A panel's front face, or a plane a thickness behind it (its back).
    Panel(usize, bool),
    /// A bend's front cylinder or one about its axis.
    Bend(usize),
}

/// Points along a curve of a face's outline (for which side of a plane the
/// face lies on).
fn curve_samples(c: &Curve3) -> Vec<V3> {
    match c {
        Curve3::Point(p) => vec![*p],
        Curve3::Line { start, end } => vec![*start, *end],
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
            let y = cross(*normal, *x_axis);
            let (a, b) = if *closed {
                (0.0, std::f64::consts::TAU)
            } else {
                (*start, *end)
            };
            (0..=8)
                .map(|k| {
                    let t = a + (b - a) * k as f64 / 8.0;
                    let p = scale(*x_axis, major * t.cos());
                    let q = scale(y, minor * t.sin());
                    std::array::from_fn(|i| center[i] + p[i] + q[i])
                })
                .collect()
        }
        Curve3::BSpline { poles, .. } => poles.clone(),
        Curve3::Helix { .. } => Vec::new(),
    }
}

/// The points of a panel's slab: its front face's outline and the same a
/// thickness behind it.
fn slab_points(face: &Face, thickness: f64) -> Vec<V3> {
    let front: Vec<V3> = face.curves.iter().flat_map(curve_samples).collect();
    let back = front
        .iter()
        .map(|p| sub(*p, scale(face.normal, thickness)))
        .collect::<Vec<_>>();
    front.into_iter().chain(back).collect()
}

/// Whether the panel `p` reaches past the panel `q` on both sides of `q`'s
/// slab.
fn runs_past(p: &[V3], q: &Face, thickness: f64) -> bool {
    let d = |x: &V3| dot(sub(*x, q.origin), q.normal);
    p.iter().any(|x| d(x) > MEET) && p.iter().any(|x| d(x) < -thickness - MEET)
}

/// The point of the line where the planes of `a` and `b` meet nearest to
/// `near`, and the line's unit direction; none for parallel planes.
fn planes_meet(a: &Face, b: &Face, near: V3) -> Option<(V3, V3)> {
    let along = cross(a.normal, b.normal);
    let sine = norm(along);
    if sine < 1e-6 {
        return None;
    }
    let c = dot(a.normal, b.normal);
    let (da, db) = (
        -dot(sub(near, a.origin), a.normal),
        -dot(sub(near, b.origin), b.normal),
    );
    let det = 1.0 - c * c;
    let alpha = (da - c * db) / det;
    let beta = (db - c * da) / det;
    let point = std::array::from_fn(|i| near[i] + alpha * a.normal[i] + beta * b.normal[i]);
    Some((point, scale(along, 1.0 / sine)))
}

/// The in-plane direction of `face` square to the line through `point`
/// along `along` towards the face's material (the mean of its outline's
/// points), or none where the face lies across the line.
fn towards(face: &Face, point: V3, along: V3, samples: &[V3]) -> Option<V3> {
    let across = unit(cross(face.normal, along)).ok()?;
    let n = samples.len().max(1) as f64;
    let middle: V3 = std::array::from_fn(|i| samples.iter().map(|p| p[i]).sum::<f64>() / n);
    let side = dot(sub(middle, point), across);
    if side.abs() <= MEET {
        return None;
    }
    Some(scale(across, side.signum()))
}

/// The places where walls of the formed sheet of `faces` (its panels, the
/// picked face first) and `bends` meet without a bend between them, each
/// with what is cut there: the Corner Gap `gap`, the Miter `miter`, a
/// sheet `thickness` thick. The picked rips `picked` must be edges of
/// those places.
pub(super) fn find<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    shape: &K::Shape,
    (faces, bends): (&[Face], &[BendAt]),
    (thickness, gap, miter): (f64, f64, SheetMiter),
    picked: &[EdgeName],
) -> Result<Vec<Contact>, String> {
    let surfaces = ctx.kernel.face_geometries(shape).map_err(kernel_error)?;
    // Each face's name to what it is to the sheet.
    let side_of = |name: &FaceName| -> Option<Side> {
        let text = name.to_string();
        if let Some(k) = faces.iter().position(|f| f.is(name)) {
            return Some(Side::Panel(k, true));
        }
        if let Some(n) = bends.iter().position(|b| b.face == *name) {
            return Some(Side::Bend(n));
        }
        let (_, surface) = surfaces.iter().find(|(names, _)| names.contains(&text))?;
        match surface {
            SurfaceGeometry::Plane { origin, normal } => {
                let n = unit(*normal).ok()?;
                faces
                    .iter()
                    .position(|f| {
                        dot(n, f.normal) < -1.0 + 1e-6
                            && (dot(sub(*origin, f.origin), f.normal) + thickness).abs() <= 1e-3
                    })
                    .map(|k| Side::Panel(k, false))
            }
            SurfaceGeometry::Cylinder { origin, axis, .. } => {
                let a = unit(*axis).ok()?;
                bends
                    .iter()
                    .position(|b| {
                        let d = sub(*origin, b.axis_point);
                        norm(cross(a, b.axis)) <= 1e-6
                            && norm(sub(d, scale(b.axis, dot(d, b.axis)))) <= 1e-3
                    })
                    .map(Side::Bend)
            }
            _ => None,
        }
    };
    let joined = |i: usize, j: usize| {
        bends
            .iter()
            .any(|b| (b.from == i && b.to == j) || (b.from == j && b.to == i))
    };
    let samples: Vec<Vec<V3>> = faces.iter().map(|f| slab_points(f, thickness)).collect();
    // Each panel's outline, made when first asked for: a face in the plane
    // of a panel's back is its back only where the panel lies over it.
    // (One region for each piece of a panel a cut-out splits, mitcad#4602.)
    type Outline = Option<(SketchFrame, Vec<MaterialRegion>)>;
    let mut regions: Vec<Option<Outline>> = vec![None; faces.len()];
    let mut on_panel = |k: usize, p: V3| -> bool {
        let made = regions[k].get_or_insert_with(|| {
            let face = &faces[k];
            let frame = frame_on(face.origin, face.normal, [1.0, 0.0, 0.0]).ok()?;
            let mut slot = 0;
            let pieces = outlines(face, &frame, ctx.uid, &mut slot).ok()?;
            Some((frame, pieces))
        });
        // A panel whose outline cannot be read is taken as it is.
        let Some((frame, pieces)) = made else {
            return true;
        };
        let at = chart_point(frame, p);
        let d = 1e-2;
        [-d, 0.0, d].iter().any(|u| {
            [-d, 0.0, d].iter().any(|v| {
                pieces
                    .iter()
                    .any(|region| crate::sheet::flat::contains(region, [at[0] + u, at[1] + v]))
            })
        })
    };
    let mut contacts: Vec<Contact> = Vec::new();
    // Each pair met: (panel or bend keys, the contact's index).
    let mut met: Vec<((Side, Side), usize)> = Vec::new();
    for info in ctx.kernel.edges(shape).map_err(kernel_error)? {
        let Some(name) = info.name else { continue };
        let Ok(TopoName::Edge(edge)) = name.parse::<TopoName>() else {
            continue;
        };
        let [a, b] = edge.faces();
        let (Some(sa), Some(sb)) = (side_of(a), side_of(b)) else {
            continue;
        };
        let (start, end) = match ctx.kernel.edge_geometry(shape, &edge) {
            Ok(CurveGeometry::Line { start, end }) => (start, end),
            Ok(CurveGeometry::Circle { start, end, .. }) => (start, end),
            _ => continue,
        };
        let middle: V3 = std::array::from_fn(|i| (start[i] + end[i]) / 2.0);
        if [sa, sb]
            .iter()
            .any(|s| matches!(s, Side::Panel(k, false) if !on_panel(*k, middle)))
        {
            continue;
        }
        // The panels' indices (the earlier first), or a bend and a panel.
        let key = match (sa, sb) {
            (Side::Panel(i, _), Side::Panel(j, _)) if i != j && !joined(i, j) => {
                let (i, j) = (i.min(j), i.max(j));
                (Side::Panel(i, true), Side::Panel(j, true))
            }
            (Side::Panel(i, front), Side::Bend(n)) | (Side::Bend(n), Side::Panel(i, front))
                if bends[n].from != i && bends[n].to != i =>
            {
                (Side::Bend(n), Side::Panel(i, front))
            }
            _ => continue,
        };
        // One contact for each pair of walls meeting along one line.
        let near_line = |c: &Contact| {
            let [p, q] = c.ends;
            let Ok(d) = unit(sub(q, p)) else {
                return norm(sub(middle, p)) <= 2.0 * thickness + gap;
            };
            let w = sub(middle, p);
            norm(sub(w, scale(d, dot(w, d)))) <= 2.0 * thickness + gap
        };
        if let Some((_, c)) = met
            .iter()
            .find(|(k, c)| same_pair(*k, key) && near_line(&contacts[*c]))
        {
            contacts[*c].edges.push(edge);
            contacts[*c].points.extend([start, end]);
            continue;
        }
        let places = vec![NoticePlace::edge(edge.to_string())];
        let contact = match key {
            (Side::Panel(i, _), Side::Panel(j, _)) => panels_meet(PanelsMeet {
                faces: [&faces[i], &faces[j]],
                indices: [i, j],
                samples: [&samples[i], &samples[j]],
                middle,
                thickness,
                gap,
                miter,
                places: &places,
            })?,
            (Side::Bend(n), Side::Panel(i, front)) => bend_meets(
                &bends[n],
                n,
                (&faces[i], i, front),
                (start, end, middle),
                thickness,
                gap,
                &samples[i],
            ),
            _ => continue,
        };
        let Some(walls) = contact else { continue };
        met.push((key, contacts.len()));
        contacts.push(Contact {
            edges: vec![edge],
            ends: [start, end],
            points: vec![start, end],
            ..walls
        });
    }
    for rip in picked {
        if !contacts
            .iter()
            .any(|c| c.edges.iter().any(|e| e.faces() == rip.faces()))
        {
            return Err(placed_at(
                vec![NoticePlace::edge(rip.to_string())],
                "a rip edge must lie where two walls of the sheet meet without a bend between \
                 them",
                format!(
                    "rip edge {rip} lies where no two walls of the sheet meet without a bend \
                     between them"
                ),
            ));
        }
    }
    Ok(contacts)
}

fn same_pair(a: (Side, Side), b: (Side, Side)) -> bool {
    let strip = |s: Side| match s {
        Side::Panel(i, _) => (0, i),
        Side::Bend(n) => (1, n),
    };
    strip(a.0) == strip(b.0) && strip(a.1) == strip(b.1)
}

/// Two panels meeting without a bend.
struct PanelsMeet<'a> {
    faces: [&'a Face; 2],
    indices: [usize; 2],
    samples: [&'a [V3]; 2],
    middle: V3,
    thickness: f64,
    gap: f64,
    miter: SheetMiter,
    places: &'a [NoticePlace],
}

/// What two panels meeting at an edge whose middle is `middle` keep to: a
/// corner's rip, or the one ending on the other's face cut short of it;
/// refused where they cross or lie face to face.
fn panels_meet(m: PanelsMeet<'_>) -> Result<Option<Contact>, String> {
    let PanelsMeet {
        faces,
        indices,
        samples,
        middle,
        thickness,
        gap,
        miter,
        places,
    } = m;
    let refused = |said: &str| placed_at(places.to_vec(), said, said);
    if gap <= TOLERANCE {
        return Err(refused(
            "walls of the sheet meet without a bend between them: ripping them needs a Corner Gap \
             above 0",
        ));
    }
    let past = [
        runs_past(samples[0], faces[1], thickness),
        runs_past(samples[1], faces[0], thickness),
    ];
    let walls = match past {
        [true, true] => {
            return Err(refused(
                "two walls of the sheet pass through each other: a sheet cannot be ripped there",
            ));
        }
        [false, false] => {
            let Some((point, along)) = planes_meet(faces[0], faces[1], middle) else {
                return Err(refused(
                    "two walls of the sheet lie against each other face to face: a sheet cannot \
                     be ripped there",
                ));
            };
            let (Some(a), Some(b)) = (
                towards(faces[0], point, along, samples[0]),
                towards(faces[1], point, along, samples[1]),
            ) else {
                return Err(refused(
                    "two walls of the sheet meet at a corner that neither ends at: a sheet cannot \
                     be ripped there",
                ));
            };
            let (wall, bend) = rip_keeps(faces, [a, b], point, (thickness, gap), miter, places)?;
            let [wa, wb] = wall;
            let [ba, bb] = bend;
            vec![(indices[0], wa, ba), (indices[1], wb, bb)]
        }
        // One ends on the face of the other, which runs on past it.
        _ => {
            let (p, q) = if past[1] { (0, 1) } else { (1, 0) };
            let toward = toward_face(faces[q], samples[p], thickness);
            let Some(keep) = short_of(faces[q], thickness, toward, gap) else {
                return Ok(None);
            };
            vec![(indices[p], vec![keep], vec![keep])]
        }
    };
    Ok(Some(Contact {
        edges: Vec::new(),
        ends: [middle; 2],
        points: Vec::new(),
        panels: Some(indices),
        walls,
        bends: Vec::new(),
    }))
}

/// The direction from the points `p` (on one side of `q`'s slab) towards
/// the panel `q`.
fn toward_face(q: &Face, p: &[V3], thickness: f64) -> V3 {
    let n = p.len().max(1) as f64;
    let mean = p
        .iter()
        .map(|x| dot(sub(*x, q.origin), q.normal))
        .sum::<f64>()
        / n;
    if mean < -thickness / 2.0 {
        q.normal
    } else {
        scale(q.normal, -1.0)
    }
}

/// What a bend `bend` (index `n`) and the panel `face` (index `i`; the
/// edge on its front or back) that meet at an edge from `start` to `end`
/// keep to: a bend ending on the panel's face (its axis square to it) ends
/// the gap short of it; a panel resting on the bend is cut back the gap
/// from where it touches it.
fn bend_meets(
    bend: &BendAt,
    n: usize,
    (face, i, front): (&Face, usize, bool),
    (start, end, middle): (V3, V3, V3),
    thickness: f64,
    gap: f64,
    samples: &[V3],
) -> Option<Contact> {
    if gap <= TOLERANCE {
        return None;
    }
    let (walls, bends) = if norm(cross(bend.axis, face.normal)) <= 1e-6 {
        // The bend's material lies on the side of the panel's face the
        // edge is on: before its front, behind its back.
        let toward = if front {
            scale(face.normal, -1.0)
        } else {
            face.normal
        };
        let keep = short_of(face, thickness, toward, gap)?;
        (Vec::new(), vec![(n, vec![keep])])
    } else {
        let along = unit(sub(end, start)).ok()?;
        // The edge on the panel's front plane.
        let on_front = if front {
            middle
        } else {
            std::array::from_fn(|k| middle[k] + thickness * face.normal[k])
        };
        let inward = towards(face, on_front, along, samples)?;
        let keep = Keep {
            normal: inward,
            offset: dot(inward, on_front) + gap,
        };
        (vec![(i, vec![keep], vec![keep])], Vec::new())
    };
    Some(Contact {
        edges: Vec::new(),
        ends: [start, end],
        points: Vec::new(),
        panels: None,
        walls,
        bends,
    })
}
