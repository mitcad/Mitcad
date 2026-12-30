// SPDX-License-Identifier: MIT
//! Swept Flange (mitcad#6670): an open flange profile carried along a chain
//! of edges of a flat face, joined to the sheet it starts on.
//!
//! - **Path.** Free edges of one flat face that follow each other along one
//!   loop of its outline: lines, arcs and other curves. They run on tangent;
//!   a sharp corner between two of them (a step) is rounded by an arc tangent
//!   to both, to the transverse bend radius, the least radius the flange then
//!   has there, and the face is rounded with it.
//! - **Profile.** Lines and arcs of a sketch square to the path at one of its
//!   ends, joined end to end from the edge's corner on the face's front or
//!   back. It is that surface of the sheet carried on: the material lies on
//!   the side the face's does. Corners between lines are bends of the
//!   longitudinal radius; where the first line leaves the face at an angle,
//!   the bend to it starts at the edge and the profile moves outwards by as
//!   much as the bend needs, as a joined Contour Roll does.
//! - **Body.** The face's sheet built by the sheet construction, joined with
//!   the kernel's sweep of the section along the path about the face's
//!   normal.
//! - **Sheet.** One panel with a [`SweptEmbedding`], in the coordinates of
//!   the face's own chart: laid flat, it lies in the face's plane beside the
//!   edges it is formed from. [`super::swept_map`] has the map between the
//!   two, by which cuts of the formed flange go into the blank
//!   (`lofted_cut.rs`).
//! - **Unfold** lays the flange flat whole, with the bends of the sheet that
//!   are picked with it; Refold gives the formed sheet back as it was.

use mitcad_vec3::{
    Vec3, cross as cross3, dot as dot3, norm as norm3, scale as scale3, sub as sub3,
};

use super::roll::{ChainWords, HalfPlane, Piece, TANGENT};
use super::swept_map::{Fault, SweptMap, excess, excess_beside, excess_over};
use super::*;
use crate::features::sheet_swept_flange::SheetSweptFlangeDef;
use crate::features::sheet_unfold::{SheetRefoldDef, SheetUnfoldDef};
use crate::kernel::Curve3;
use crate::sheet::BoundedCurve2Ext;
use crate::sheet::flat::{FlatBend, FlatLine};
use crate::sketch::fillet::{Rounding, Side, rounding_between};
use crate::sketch::geometry::{Curve2, P2, add, cross, dot, norm, scale, sub};
use crate::sweeps::{PathCurve, PathFrame, SweepOrientation, SweepSpec};
use crate::transform::Transform;

/// How near (mm) the profile starts to the edge's corner line, and its
/// sketch lies to the path's end.
const NEAR: f64 = 1e-4;
/// The sketch's normal may lean this much (a unit vector's) from the path.
const SQUARE: f64 = 1e-6;
/// How far from the path a turn's centre lies on the blank, in widths of the
/// flange laid flat, where the straight runs beside the turn are long enough.
const SPREAD: f64 = 2.5;
/// A turn (radians) of less than this is laid flat over as much of the runs
/// beside it as one of this turn: over less, what the flange has more or less
/// than the ring beside the path would bulge out of its free edge
/// (mitcad#7118).
const SHALLOW: f64 = std::f64::consts::FRAC_PI_6;
/// How much of a straight run that no other curve of the path follows a turn
/// is laid flat over at most; and how much of a curve, or of its half where
/// another curve follows it, so that some of its own turn is left to it.
const FREE: f64 = 0.9;
/// How far (mm) a bend line drawn as chords lies from the blank's own.
const CHORD: f64 = 0.01;

/// A free edge stretched by more than this (a fraction) is warned of: mild
/// steel and soft aluminium tear at about as much.
const TEARS: f64 = 0.4;

/// The chart's curves: its ends, the path's runs, the free edge's parts
/// (numbered by run and part, so that an edit that takes one away leaves the
/// others their names), and the arcs that round the face's steps.
const START: u32 = 1;
const END: u32 = 2;
const PATH: u32 = 1_000;
const EDGE: u32 = 2_000;
const ROUND: u32 = 5_000;

const PROFILE_WORDS: ChainWords = ChainWords {
    not_line_or_arc: "a curve of the flange profile is not a line or an arc: a swept flange's \
                      profile is made of lines and arcs joined end to end",
    gone: "a curve of the flange profile is no longer in its sketch",
    no_length: "a curve of the flange profile has no length",
    not_joined: "the flange profile's curves are not joined end to end in the order they are \
                 picked",
};

/// Why sheet metal features other than those that follow its body refuse a
/// sheet with a formed swept flange.
pub(super) const SWEPT_REFUSAL: &str = "a sheet with a swept flange takes Sheet Cut, Corner Round, \
     Corner Chamfer, Unfold, and holes and cuts through its thickness made by other features; other \
     sheet metal features do not take it while the flange is formed: use them before the swept \
     flange, or on the sheet unfolded";

/// The swept flange's panel and chart of a sheet, while it is formed.
pub(crate) fn swept_chart(state: &SheetState) -> Option<(PanelId, &SweptEmbedding)> {
    state
        .charts
        .iter()
        .find_map(|p| match (p.domain, &p.embedding) {
            (SheetDomainRef::Panel(id), SheetEmbedding::Swept(e)) => Some((id, e)),
            _ => None,
        })
}

/// Whether a body's sheet has a formed swept flange.
pub(crate) fn is_swept<K: Kernel>(ctx: &mut EvalContext<'_, K>, body: BodyUid) -> bool {
    ctx.require_sheet(body)
        .is_ok_and(|state| swept_chart(&state).is_some())
}

/// The swept flanges of a sheet, formed or laid flat by an Unfold.
pub(crate) fn flanges(state: &SheetState) -> Vec<(PanelId, &SweptEmbedding)> {
    let formed = state.charts.iter().map(|p| (p.domain, &p.embedding));
    let flat = state
        .opened_panels
        .iter()
        .map(|o| (SheetDomainRef::Panel(o.panel), &o.folded));
    formed
        .chain(flat)
        .filter_map(|(domain, embedding)| match (domain, embedding) {
            (SheetDomainRef::Panel(id), SheetEmbedding::Swept(e)) => Some((id, e)),
            _ => None,
        })
        .filter(|(id, _)| {
            let domain = SheetDomainRef::Panel(*id);
            state.charts.iter().any(|p| p.domain == domain)
        })
        .collect()
}

/// The swept flanges of a sheet with the faces they lie beside, formed or
/// laid flat, and a point of that face: they move as one with it.
pub(super) fn links(state: &SheetState) -> Vec<(SheetDomainRef, SheetDomainRef, Vec3)> {
    flanges(state)
        .into_iter()
        .filter_map(|(panel, e)| {
            let (frame, _) = plane(chart(state, e.base).ok()?).ok()?;
            Some((
                SheetDomainRef::Panel(e.base),
                SheetDomainRef::Panel(panel),
                frame.origin,
            ))
        })
        .collect()
}

/// The sheet with its swept flanges laid flat in the plane of their faces.
fn laid(state: &SheetState, by: FeatureUid) -> SheetState {
    let mut out = state.clone();
    for patch in &mut out.charts {
        let (SheetDomainRef::Panel(panel), SheetEmbedding::Swept(e)) =
            (patch.domain, &patch.embedding)
        else {
            continue;
        };
        let flat = SheetEmbedding::Plane {
            front_frame: e.front_frame,
            front_to_back_sign: e.front_to_back_sign,
        };
        let folded = std::mem::replace(&mut patch.embedding, flat);
        out.opened_panels.push(OpenedPanel { panel, by, folded });
    }
    out
}

/// The motion that lays the blank in the plane touching the formed flange
/// at its chart point `p`: from where the blank lies beside the face.
fn touching(e: &SweptEmbedding, p: P2) -> Result<Transform, String> {
    let lost = "the fixed face is not a face of the swept flange";
    let [origin, x, y, _] = SweptMap::new(e)?.tangent(p).ok_or(lost)?;
    let flat = SketchFrame {
        origin: e.front_frame.point(p),
        ..e.front_frame
    };
    let formed = SketchFrame {
        origin,
        x_axis: x,
        y_axis: y,
    };
    Ok(Transform::between_frames(&flat, &formed))
}

/// The sheet laid flat for its Flat Pattern with every bend open, `stationary`
/// in place: of the swept flange itself, the point `picked` of its body or
/// the middle of its last flat part. None for a sheet without one.
pub(crate) fn developed(
    state: &SheetState,
    stationary: PanelId,
    thickness: f64,
    picked: Option<Vec3>,
) -> Option<Result<SheetState, String>> {
    let (panel, e) = swept_chart(state)?;
    let open = state.bends.iter().map(|b| (b.id, true)).collect();
    Some(laid_open(
        state,
        (panel, e),
        stationary,
        thickness,
        picked,
        &open,
        FeatureUid(0),
    ))
}

fn laid_open(
    state: &SheetState,
    (panel, e): (PanelId, &SweptEmbedding),
    stationary: PanelId,
    thickness: f64,
    picked: Option<Vec3>,
    open: &std::collections::BTreeMap<BendId, bool>,
    by: FeatureUid,
) -> Result<SheetState, String> {
    let mut out = laid(state, by);
    let fixed = if stationary == panel {
        e.base
    } else {
        stationary
    };
    develop::reconfigure(&mut out, thickness, fixed, open)?;
    if stationary == panel {
        let map = SweptMap::new(e)?;
        let at = picked
            .and_then(|x| map.coordinates(x))
            .map(|(p, _)| p)
            .or_else(|| {
                let piece = e.pieces.iter().rposition(|p| p.centre.is_none());
                map.middle(piece.unwrap_or(0), Some(0))
            })
            .ok_or("the fixed face is not a face of the swept flange")?;
        let motion = touching(e, at)?;
        for patch in &mut out.charts {
            patch.embedding = patch.embedding.transformed(&motion);
        }
        for bend in &mut out.bends {
            bend.folded_embedding = match SheetEmbedding::Cylinder(bend.folded_embedding.clone())
                .transformed(&motion)
            {
                SheetEmbedding::Cylinder(c) => c,
                _ => return Err("a bend of the sheet could not be moved".into()),
            };
        }
    }
    Ok(out)
}

// The Flat Pattern's lines.

/// The swept flange's bends on the Flat Pattern: each arc of its section
/// along the blank, each turn of its path across it, `map` from its chart to
/// the pattern, seen from `side`; with the lines along the blank's material
/// (`regions`, in the pattern).
pub(crate) fn flat_bends(
    panel: PanelId,
    e: &SweptEmbedding,
    map: Isometry2,
    side: SheetReferenceSide,
    regions: &[MaterialRegion],
) -> Result<Vec<FlatBend>, String> {
    let blank = SweptMap::new(e)?;
    let t = e.thickness;
    let direction = |inside_front: bool| {
        if inside_front == (side == SheetReferenceSide::Front) {
            "up"
        } else {
            "down"
        }
    };
    let placed = |[a, b]: [P2; 2]| FlatLine {
        start: map.point(a),
        end: map.point(b),
    };
    let along = |s: f64| -> Vec<FlatLine> {
        let lines: Vec<FlatLine> = blank
            .chords_along(s, CHORD)
            .into_iter()
            .map(placed)
            .collect();
        crate::sheet::flat::interior_lines(regions, &lines)
    };
    let turns = e.runs.iter().any(|r| r.turn != 0.0);
    // Outwards or towards the face, the way the back of the flange looks
    // where it stands up farthest along: that side of it faces a turn's axis
    // or turns away from it.
    let back = (0..=64)
        .rev()
        .filter_map(|i| blank.section(blank.width() * f64::from(i) / 64.0))
        .map(|[_, _, n]| n[0])
        .find(|n| n.abs() > 0.5)
        .unwrap_or(0.0);
    let mut out = Vec::new();
    for (slot, arc) in e.arcs().into_iter().enumerate() {
        let bend = BendId {
            feature: panel.feature,
            slot: slot as u32,
        };
        out.push(match arc {
            SweptArc::Section(i) => {
                let piece = &e.pieces[i];
                let rho = piece.radius().unwrap_or(0.0);
                // The material towards the arc's centre: its inside is the
                // back.
                let inside_front = piece.sweep < 0.0;
                let centerlines = along(0.5 * (piece.from + piece.to));
                FlatBend {
                    bend,
                    angle: if inside_front {
                        -piece.sweep.abs()
                    } else {
                        piece.sweep.abs()
                    },
                    radius: if inside_front { rho } else { rho - t },
                    k_factor: e.k_factor,
                    allowance: piece.to - piece.from,
                    direction: direction(inside_front),
                    curved: turns && !centerlines.is_empty(),
                    centerlines,
                    tangents: [along(piece.from), along(piece.to)].concat(),
                    slits: Vec::new(),
                    crease: Vec::new(),
                }
            }
            SweptArc::Path(run) => {
                let r = &e.runs[run];
                let inside_front = back * r.turn < 0.0;
                let line = |u: f64| placed(blank.line_across(run, u));
                FlatBend {
                    bend,
                    angle: if inside_front {
                        -r.turn.abs()
                    } else {
                        r.turn.abs()
                    },
                    radius: r.inside,
                    k_factor: e.transverse_k_factor,
                    allowance: r.turn.abs() * (r.inside + e.transverse_k_factor * t),
                    direction: direction(inside_front),
                    centerlines: vec![line(0.5)],
                    tangents: vec![line(0.0), line(1.0)],
                    slits: Vec::new(),
                    crease: Vec::new(),
                    curved: false,
                }
            }
        });
    }
    Ok(out)
}

/// What forming does at the turns of the paths of a developed sheet's swept
/// flanges, for its Flat Pattern: the areas of the formed neutral surface
/// and of the blank there, which agree, and how far the free edge is
/// stretched (`strain`, a fraction; negative: shrunk). None where every
/// swept flange runs straight, whose blank is exact.
pub(crate) fn approximation(state: &SheetState) -> Option<serde_json::Value> {
    let mut transitions = Vec::new();
    for (panel, e) in flanges(state) {
        let count = e.arcs().len();
        let formed = SweptMap::new(e).ok()?.forming();
        let first = count - formed.len();
        transitions.extend(formed.iter().enumerate().map(|(i, f)| {
            serde_json::json!({
                "bend": BendId {feature: panel.feature, slot: (first + i) as u32},
                "turn": f.turn,
                "inside_radius": f.inside,
                "formed_area": f.formed_area,
                "blank_area": f.blank_area,
                "formed_edge": f.formed_edge,
                "blank_edge": f.blank_edge,
                "strain": f.strain(),
            })
        }));
    }
    (!transitions.is_empty())
        .then(|| serde_json::json!({"method": "area", "transitions": transitions}))
}

// Unfold and Refold.

/// The Unfold `d` of a sheet with a formed swept flange (`state`): the
/// flange laid flat whole, with the picked bends of the sheet. No bends: the
/// flange alone.
pub(super) fn unfold<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    rules: &SheetRulesDef<f64>,
    d: &SheetUnfoldDef,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (panel, e) = swept_chart(state).ok_or("the sheet has no swept flange")?;
    let count = e.arcs().len();
    let (own, others): (Vec<BendId>, Vec<BendId>) =
        d.bends.iter().partition(|b| b.feature == panel.feature);
    if own.iter().any(|b| b.slot as usize >= count) {
        return Err("a chosen bend is not a bend of the swept flange".into());
    }
    if own.is_empty() && !others.is_empty() {
        return Err(
            "the sheet's other bends open with its swept flange, which is formed after them: \
             pick a bend of the swept flange too, or unfold before the swept flange"
                .into(),
        );
    }
    let fixed = if d.stationary == panel {
        e.base
    } else {
        d.stationary
    };
    for bend in &others {
        develop::bend_record(state, *bend, rules.thickness)?;
        if state.opened.iter().any(|o| o.bend == *bend) {
            return Err("a chosen bend is open already: leave it out, or refold it first".into());
        }
    }
    // The fixed face where it was picked on the flange.
    let map = SweptMap::new(e)?;
    let picked = d.stationary_at.and_then(|p| map.point(p, 0.0));
    let open = others.iter().map(|b| (*b, true)).collect();
    let mut flat = laid_open(
        state,
        (panel, e),
        d.stationary,
        rules.thickness,
        picked,
        &open,
        ctx.uid,
    )?;
    flat.opened.extend(others.iter().map(|bend| OpenedBend {
        bend: *bend,
        by: ctx.uid,
        stationary: Some(fixed),
        stationary_at: None,
    }));
    develop::check_overlaps(ctx.kernel, &flat)?;
    publish(ctx, flat, rules, None)
}

/// The Refold `d` of a swept flange an Unfold laid flat (`state`): the sheet
/// and its body as they were before the Unfold, with the bends it opened.
/// The sheet construction forms no swept flange, so the sheet must not have
/// changed while it lay flat.
pub(super) fn refold<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    rules: &SheetRulesDef<f64>,
    d: &SheetRefoldDef,
) -> Result<FeatureOutput<K::Shape>, String> {
    if !d.bends.is_empty() {
        return Err(
            "a swept flange folds back whole, with every bend its Unfold opened: leave the bends \
             empty"
                .into(),
        );
    }
    let laid = develop::laid_by(ctx, d.unfold, d.body)
        .ok_or("the swept flange as the Unfold laid it flat is not there any more")?;
    let unchanged = laid.charts == state.charts
        && laid.bends == state.bends
        && laid.joins == state.joins
        && laid.overlays == state.overlays;
    if !unchanged {
        return Err(
            "the sheet was changed while its swept flange lay flat (cut, given a flange or \
             moved): Refold forms a swept flange again only as the Unfold laid it flat; make the \
             change before the Unfold or after the Refold"
                .into(),
        );
    }
    let gone = "the swept flange as it was before the Unfold is not there any more";
    let before = roll_open::sheet_before(ctx, d.unfold, d.body).ok_or(gone)?;
    let shape = ctx.body_before(d.unfold, d.body).ok_or(gone)?;
    let mut output = FeatureOutput::default();
    finish(&mut output, before, rules, shape)?;
    Ok(output)
}

// The feature.

/// The picked edges as places along one loop of their face's outline.
struct Picked {
    panel: PanelId,
    region: usize,
    outline: usize,
    /// The loop's edges in the path's order.
    edges: Vec<usize>,
}

/// The unit direction a curve runs in at its start or its end.
fn direction(c: &BoundedCurve2, end: bool) -> Result<P2, String> {
    let at = if end { c.range.last } else { c.range.first };
    let d = c.support()?.eval(at)[1];
    let length = norm(d);
    if length <= 1e-12 {
        return Err("an edge of the path has no direction at one of its ends".into());
    }
    let way = if c.range.last < c.range.first {
        -1.0
    } else {
        1.0
    };
    Ok(scale(d, way / length))
}

/// How far the path turns from one of its curves to the next: positive to
/// the left, towards the face.
fn corner(a: &BoundedCurve2, b: &BoundedCurve2) -> Result<f64, String> {
    let (a, b) = (direction(a, true)?, direction(b, false)?);
    Ok(cross(a, b).atan2(dot(a, b)))
}

fn picked(state: &SheetState, d: &SheetSweptFlangeDef<f64>) -> Result<Picked, String> {
    let first = d
        .path
        .first()
        .ok_or("select the edges the flange runs along")?;
    if d.path.iter().any(|b| b.panel != first.panel) {
        return Err(
            "the edge path runs along edges of several faces: a swept flange runs along edges of \
             one flat face"
                .into(),
        );
    }
    let patch = chart(state, first.panel)?;
    plane(patch).map_err(|_| {
        "the edge path is not on a flat face: a swept flange runs along edges of a flat face"
            .to_owned()
    })?;
    let mut found: Option<(usize, usize)> = None;
    let mut chosen: Vec<usize> = Vec::new();
    for reference in &d.path {
        let edge = boundary(state, reference)?;
        if roll::joined_edge(state, patch.domain, edge) {
            return Err(
                "an edge of the path is joined to a bend or another face: a swept flange runs \
                 along free edges"
                    .into(),
            );
        }
        let place = patch.regions.iter().enumerate().find_map(|(r, region)| {
            region.loops.iter().enumerate().find_map(|(l, lp)| {
                let i = lp.edges.iter().position(|e| std::ptr::eq(e, edge))?;
                Some((r, l, i))
            })
        });
        let (r, l, i) = place.ok_or("an edge of the path is no longer on its face")?;
        if *found.get_or_insert((r, l)) != (r, l) {
            return Err(
                "the edges of the path do not follow each other along the face's outline".into(),
            );
        }
        if !chosen.contains(&i) {
            chosen.push(i);
        }
    }
    let (region, outline) = found.ok_or("select the edges the flange runs along")?;
    let edges = &patch.regions[region].loops[outline].edges;
    let n = edges.len();
    if d.tangent_chain {
        // On along the outline, both ways, while it runs on tangent.
        let mut todo = chosen.clone();
        while let Some(i) = todo.pop() {
            for (from, to, next) in [
                (i, (i + 1) % n, (i + 1) % n),
                ((i + n - 1) % n, i, (i + n - 1) % n),
            ] {
                if chosen.contains(&next)
                    || roll::joined_edge(state, patch.domain, &edges[next])
                    || corner(&edges[from].curve, &edges[to].curve)?.abs() > TANGENT
                {
                    continue;
                }
                chosen.push(next);
                todo.push(next);
            }
        }
    }
    let on = |i: usize| chosen.contains(&(i % n));
    let starts: Vec<usize> = (0..n).filter(|i| on(*i) && !on(i + n - 1)).collect();
    let start = match starts.as_slice() {
        [one] => *one,
        [] => {
            return Err(
                "the edge path closes on itself: leave one of its edges out, so that the flange \
                 has two ends"
                    .into(),
            );
        }
        _ => {
            return Err(
                "the edges of the path do not follow each other along the face's outline".into(),
            );
        }
    };
    Ok(Picked {
        panel: first.panel,
        region,
        outline,
        edges: (0..chosen.len()).map(|k| (start + k) % n).collect(),
    })
}

/// The section's coordinates in the profile's sketch, at each end of the
/// path the sketch crosses square to it.
fn placings(
    frame: &SketchFrame,
    face: (SketchFrame, MaterialParity),
    path: &[BoundedCurve2],
) -> Result<Vec<HalfPlane>, String> {
    let (first, last) = match path {
        [first, .., last] => (first, last),
        [one] => (one, one),
        [] => return Err("select the edges the flange runs along".into()),
    };
    let in_plane = |v: P2| -> Vec3 {
        std::array::from_fn(|i| v[0] * face.0.x_axis[i] + v[1] * face.0.y_axis[i])
    };
    let back = scale3(face.0.normal(), face.1.sign());
    let mut out = Vec::new();
    for (at_end, curve) in [(false, first), (true, last)] {
        let ends = curve.ends()?;
        let point = face.0.point(if at_end { ends.1 } else { ends.0 });
        let along = direction(curve, at_end)?;
        let d3 = in_plane(along);
        if dot3(sub3(frame.origin, point), d3).abs() > NEAR
            || norm3(cross3(d3, frame.normal())) > SQUARE
        {
            continue;
        }
        let outwards = in_plane([along[1], -along[0]]);
        let from = sub3(point, frame.origin);
        let r = [dot3(frame.x_axis, outwards), dot3(frame.y_axis, outwards)];
        let h = [dot3(frame.x_axis, back), dot3(frame.y_axis, back)];
        out.push(HalfPlane {
            origin: [dot3(from, frame.x_axis), dot3(from, frame.y_axis)],
            r,
            h,
            flipped: cross(r, h) < 0.0,
        });
    }
    if out.is_empty() {
        return Err(
            "the flange profile's sketch does not stand square to the edge path at one of its \
             ends: draw the profile in a plane through an end of the path, at right angles to \
             the edge there"
                .into(),
        );
    }
    Ok(out)
}

/// Whether an end of the profile lies on the edge's corner on the front or
/// the back.
fn on_corner(p: P2, t: f64) -> bool {
    p[0].abs() <= NEAR && (p[1].abs() <= NEAR || (p[1] - t).abs() <= NEAR)
}

/// The front and the back of the section in its coordinates, from the edge
/// outwards.
fn built_section(
    drawn: Vec<Piece>,
    t: f64,
    radius: f64,
) -> Result<(Vec<Piece>, Vec<Piece>), String> {
    let (Some(first), Some(last)) = (drawn.first(), drawn.last()) else {
        return Err("select the curves of the flange profile".into());
    };
    let drawn: Vec<Piece> = if on_corner(first.start(), t) {
        drawn
    } else if on_corner(last.end(), t) {
        drawn.iter().rev().map(Piece::reversed).collect()
    } else {
        return Err(
            "the flange profile does not start on the edge path: one of its ends lies on the \
             edge's corner at the end of the path, on the front or the back of the face"
                .into(),
        );
    };
    let start = drawn[0].start();
    let on_front = start[1].abs() <= NEAR;
    let depth = if on_front { 0.0 } else { t };
    let shift = [-start[0], depth - start[1]];
    let mut pieces: Vec<Piece> = drawn.iter().map(|p| p.moved(shift)).collect();
    // Where the profile leaves the face at an angle, the bend there starts
    // at the edge.
    let leaves = pieces[0].direction(0.0);
    let turn = leaves[1].atan2(leaves[0]).abs();
    if turn >= std::f64::consts::PI - TANGENT {
        return Err(
            "the flange profile turns back over the face it starts on: it runs outwards from the \
             edge"
                .into(),
        );
    }
    let pieces = if turn > TANGENT {
        let set_back = (radius + t) * (turn / 2.0).tan() + 1.0;
        pieces.insert(
            0,
            Piece::Line {
                a: [-set_back, depth],
                b: [0.0, depth],
            },
        );
        let bent = roll::with_bends(&pieces, on_front, t, radius)?;
        let out = -bent.get(1).map_or(0.0, |p| p.start()[0]);
        bent[1..].iter().map(|p| p.moved([out, 0.0])).collect()
    } else {
        roll::with_bends(&pieces, on_front, t, radius)?
    };
    for piece in &pieces {
        if let Piece::Arc { rho, sweep, .. } = *piece
            && roll::inside_radius(rho, sweep, on_front, t) <= TOLERANCE
        {
            return Err(
                "an arc of the flange profile is tighter than the sheet's thickness: where the \
                 material lies inside an arc, its radius must be more than the thickness"
                    .into(),
            );
        }
    }
    let other = pieces
        .iter()
        .map(|p| p.offset(t, on_front))
        .collect::<Option<Vec<_>>>()
        .ok_or("an arc of the flange profile is tighter than the sheet's thickness")?;
    Ok(if on_front {
        (pieces, other)
    } else {
        (other, pieces)
    })
}

/// The path with its steps rounded.
struct Rounded {
    curves: Vec<BoundedCurve2>,
    /// For each curve the edge of the face it is a part of; none for an arc
    /// that rounds a step.
    sources: Vec<Option<usize>>,
}

/// The arc that rounds the corner a curve of the path makes with the next,
/// its centre on the face's side (`left` positive) or the flange's: how far
/// it turns (as `left`) and where it touches the two curves (mitcad#6926).
fn arc_between(
    [a, b]: [&BoundedCurve2; 2],
    left: f64,
    radius: f64,
) -> Result<(f64, Rounding), String> {
    let supports = [a.support()?, b.support()?];
    let side = |i: usize, corner: f64, far: f64| Side {
        curve: &supports[i],
        corner,
        far,
    };
    let round = rounding_between(
        side(0, a.range.last, a.range.first),
        side(1, b.range.first, b.range.last),
        radius,
    )
    .ok_or(
        "no arc of the transverse bend radius fits a sharp corner of the edge path beside an arc \
         or a curve: make the transverse bend radius or the flange profile smaller, the edges \
         beside the corner longer, or round the corner in the face",
    )?;
    let [from, to] = round.touch.map(|p| sub(p, round.center));
    // From the one place to the other the way the path turns.
    let turn = (left.signum() * cross(from, to)).atan2(dot(from, to));
    let turn = if turn < 0.0 {
        turn + std::f64::consts::TAU
    } else {
        turn
    };
    Ok((left.signum() * turn, round))
}

/// The path's curves with every sharp corner rounded, the section reaching
/// from `least` to `greatest` outwards, so that its least radius there is
/// `radius`.
fn rounded(
    curves: &[BoundedCurve2],
    (least, greatest): (f64, f64),
    radius: f64,
) -> Result<Rounded, String> {
    let n = curves.len();
    let line = |c: &BoundedCurve2| matches!(c.geometry, SegmentGeometry::Line { .. });
    // What the arcs take of the lines' ends, and where the other curves then
    // start and end.
    let mut trims = vec![[0.0_f64; 2]; n];
    let mut ranges: Vec<ParamSpan> = curves.iter().map(|c| c.range).collect();
    let mut arcs: Vec<Option<(f64, f64)>> = vec![None; n];
    for j in 0..n.saturating_sub(1) {
        let left = corner(&curves[j], &curves[j + 1])?;
        if left.abs() <= TANGENT {
            continue;
        }
        if left.abs() >= std::f64::consts::PI - TANGENT {
            return Err("the edge path turns back on itself where two of its edges meet".into());
        }
        // The path's radius that leaves the section `radius` from the axis.
        let arc = if left < 0.0 {
            radius + greatest
        } else {
            radius - least
        };
        let beside = [&curves[j], &curves[j + 1]];
        if line(beside[0]) && line(beside[1]) {
            let set_back = arc * (left.abs() / 2.0).tan();
            trims[j][1] = set_back;
            trims[j + 1][0] = set_back;
            arcs[j] = Some((left, arc));
            continue;
        }
        let (turn, round) = arc_between(beside, left, arc)?;
        if line(beside[0]) {
            trims[j][1] = norm(sub(round.touch[0], beside[0].ends()?.1));
        } else {
            ranges[j].last = round.at[0];
        }
        if line(beside[1]) {
            trims[j + 1][0] = norm(sub(round.touch[1], beside[1].ends()?.0));
        } else {
            ranges[j + 1].first = round.at[1];
        }
        arcs[j] = Some((turn, arc));
    }
    let mut out = Rounded {
        curves: Vec::new(),
        sources: Vec::new(),
    };
    for (j, curve) in curves.iter().enumerate() {
        let [before, after] = trims[j];
        let mut run = curve.clone();
        if before > 0.0 || after > 0.0 {
            let (a, b) = curve.ends()?;
            let length = norm(sub(b, a));
            if length - before - after <= TOLERANCE {
                return Err(
                    "a straight part of the edge path is too short for the bends at its ends: \
                     make the transverse bend radius or the flange profile smaller, or the step \
                     longer"
                        .into(),
                );
            }
            let d = scale(sub(b, a), 1.0 / length);
            run = BoundedCurve2::from_geometry(SegmentGeometry::Line {
                start: add(a, scale(d, before)),
                end: sub(b, scale(d, after)),
            })?;
        } else if ranges[j] != curve.range {
            let ParamSpan { first, last } = ranges[j];
            let way = (curve.range.last - curve.range.first).signum();
            let speed = norm(curve.support()?.eval(0.5 * (first + last))[1]);
            if way * (last - first) * speed <= TOLERANCE {
                return Err(
                    "a curved part of the edge path is too short for the bends at its ends: make \
                     the transverse bend radius or the flange profile smaller, or the curve longer"
                        .into(),
                );
            }
            run.range = ranges[j];
        }
        let (end, along) = (run.ends()?.1, direction(&run, true)?);
        out.curves.push(run);
        out.sources.push(Some(j));
        if let Some((left, arc)) = arcs[j] {
            // Towards the face on a turn to the left.
            let side = [-along[1] * left.signum(), along[0] * left.signum()];
            let centre = add(end, scale(side, arc));
            let from = sub(end, centre);
            let start = from[1].atan2(from[0]);
            let stop = start + left;
            out.curves.push(BoundedCurve2 {
                geometry: SegmentGeometry::Arc {
                    center: centre,
                    radius: arc,
                    start_angle: start.min(stop),
                    end_angle: start.max(stop),
                },
                range: ParamSpan {
                    first: start,
                    last: stop,
                },
            });
            out.sources.push(None);
        }
    }
    Ok(out)
}

/// The parts of a curve that is no line or arc between the places where it
/// turns the other way.
fn one_way(curve: &BoundedCurve2) -> Result<Vec<BoundedCurve2>, String> {
    if matches!(
        curve.geometry,
        SegmentGeometry::Line { .. } | SegmentGeometry::Arc { .. } | SegmentGeometry::Circle { .. }
    ) {
        return Ok(vec![curve.clone()]);
    }
    const N: usize = 256;
    let support = curve.support()?;
    let ParamSpan { first, last } = curve.range;
    let at = |i: usize| first + (last - first) * i as f64 / N as f64;
    // A curvature under 1e-9 / mm turns neither way.
    let turns = |t: f64| {
        let [_, d1, d2] = support.eval(t);
        let k = cross(d1, d2) / norm(d1).powi(3).max(1e-300);
        if k.abs() <= 1e-9 { 0.0 } else { k.signum() }
    };
    let mut cuts = vec![first];
    let (mut from, mut way) = (first, turns(first));
    for i in 1..=N {
        let t = at(i);
        let now = turns(t);
        if way != 0.0 && now == -way {
            let (mut a, mut b) = (from, t);
            for _ in 0..60 {
                let m = 0.5 * (a + b);
                if turns(m) == way {
                    a = m;
                } else {
                    b = m;
                }
            }
            cuts.push(b);
        }
        if now != 0.0 {
            (from, way) = (t, now);
        }
    }
    cuts.push(last);
    Ok(cuts
        .windows(2)
        .filter(|w| w[0] != w[1])
        .map(|w| BoundedCurve2 {
            geometry: curve.geometry.clone(),
            range: ParamSpan {
                first: w[0],
                last: w[1],
            },
        })
        .collect())
}

/// The path's curves as runs, `width` the flange's laid flat, the section
/// reaching from `least` to `greatest` outwards.
fn runs(
    curves: &[BoundedCurve2],
    (least, greatest): (f64, f64),
    width: f64,
) -> Result<Vec<SweptRun>, String> {
    let mut parts: Vec<BoundedCurve2> = Vec::new();
    for curve in curves {
        parts.extend(one_way(curve)?);
    }
    let n = parts.len();
    let length = |c: &BoundedCurve2| -> Result<f64, String> {
        let (a, b) = c.ends()?;
        Ok(norm(sub(b, a)))
    };
    let is_line = |i: usize| matches!(parts[i].geometry, SegmentGeometry::Line { .. });
    let mut out = Vec::with_capacity(n);
    let mut arcs: Vec<Option<(P2, f64)>> = vec![None; n];
    for (i, curve) in parts.iter().enumerate() {
        let support = curve.support()?;
        let ParamSpan { first, last } = curve.range;
        let way = if last < first { -1.0 } else { 1.0 };
        let (mut turn, mut inside, mut outside) = (0.0, 0.0, 0.0);
        let near = |radius: f64, outward: bool| {
            if outward {
                (radius - greatest, radius - least)
            } else {
                (radius + least, radius + greatest)
            }
        };
        match &support {
            Curve2::Line { .. } => {}
            Curve2::Circle { center, radius, .. } => {
                // Counter-clockwise the centre lies on the face's side.
                turn = first - last;
                (inside, outside) = near(*radius, turn > 0.0);
                arcs[i] = Some((*center, *radius));
            }
            _ => {
                const N: usize = 256;
                let mut tightest = 0.0_f64;
                let mut last_direction: Option<P2> = None;
                for k in 0..=N {
                    let t = first + (last - first) * k as f64 / N as f64;
                    let [_, d1, d2] = support.eval(t);
                    let speed = norm(d1).max(1e-300);
                    let along = scale(d1, way / speed);
                    let curvature = -way * cross(d1, d2) / speed.powi(3);
                    if curvature.abs() > tightest.abs() {
                        tightest = curvature;
                    }
                    if let Some(before) = last_direction {
                        turn -= cross(before, along).atan2(dot(before, along));
                    }
                    last_direction = Some(along);
                }
                if turn.abs() <= 1e-9 || tightest == 0.0 {
                    turn = 0.0;
                } else {
                    (inside, outside) = near(1.0 / tightest.abs(), turn > 0.0);
                }
            }
        }
        if turn != 0.0 && inside <= TOLERANCE {
            return Err(
                "the flange reaches the center of a curved part of the edge path: the path's \
                 radius there must be more than the flange reaches towards its center"
                    .into(),
            );
        }
        out.push(SweptRun {
            curve: curve.clone(),
            turn,
            inside,
            outside,
            continued: [i > 0, i + 1 < n],
            spread: None,
        });
    }
    // The arcs laid flat one by one, the one the flange is tightest round
    // first, of two alike the one it is stretched round: each may reach along
    // the curves beside it that come after it.
    let place = |i: usize| {
        let run: &SweptRun = &out[i];
        ((run.inside / TOLERANCE).round(), run.turn < 0.0)
    };
    let mut order: Vec<(usize, (f64, bool))> = (0..n)
        .filter(|i| arcs[*i].is_some())
        .map(|i| (i, place(i)))
        .collect();
    order.sort_by(|(_, a), (_, b)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut laying = Laying {
        kinds: (0..n)
            .map(|i| match arcs[i] {
                Some(_) => Kind::Arc(place(i)),
                None if is_line(i) => Kind::Line,
                None => Kind::Other,
            })
            .collect(),
        lengths: parts.iter().map(length).collect::<Result<_, _>>()?,
        parts: &parts,
        width,
        given: vec![[0.0; 2]; n],
    };
    for (i, _) in order {
        if let Some(arc) = arcs[i] {
            out[i].spread = Some(laying.spread(i, arc, out[i].turn)?);
        }
    }
    Ok(out)
}

/// What a run of the path is where a turn beside it is laid flat over it:
/// an arc with its place in the order the arcs are laid flat in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Line,
    Arc((f64, bool)),
    Other,
}

/// The arcs of a path being laid flat, each over a part of it.
struct Laying<'a> {
    parts: &'a [BoundedCurve2],
    kinds: Vec<Kind>,
    /// Each run's length from end to end, along a chord.
    lengths: Vec<f64>,
    width: f64,
    /// The fractions of each run at its start and its end that the turns
    /// beside it are laid flat over.
    given: Vec<[f64; 2]>,
}

impl Laying<'_> {
    /// Whether the turn of the arc `i` may be laid flat over the run
    /// `beside` it too.
    fn lends(&self, i: usize, beside: Option<usize>) -> bool {
        match (beside.and_then(|b| self.kinds.get(b)), self.kinds[i]) {
            (None, _) => false,
            (Some(Kind::Arc(other)), Kind::Arc(own)) => other > &own,
            (Some(_), _) => true,
        }
    }

    /// The fraction of the run `at` a turn at one end of it is laid flat over
    /// at most, `beyond` the run at its other end: a run with a turn there too
    /// is shared; at an end of the path some of it stays as it is, so that the
    /// free edge ends on it.
    fn room(&self, at: usize, beyond: Option<usize>) -> f64 {
        let shared = beyond.is_some_and(|b| b < self.parts.len());
        match (self.kinds[at], shared) {
            (Kind::Line, true) => 0.5,
            (_, true) => 0.5 * FREE,
            (_, false) => FREE,
        }
    }

    /// The part of the path the arc `i` (about `centre`, of the radius `arc`)
    /// is laid flat over: with a run beside it on one side or on both, as much
    /// of it as brings the blank's centre [`SPREAD`] flange widths from the
    /// path, and a [`SHALLOW`] turn as much as one of 30 degrees. A run
    /// between two curves is shared by its two ends, one that ends the path
    /// taken up to [`FREE`] of it.
    fn spread(
        &mut self,
        i: usize,
        (centre, arc): (P2, f64),
        turn: f64,
    ) -> Result<SweptSpread, String> {
        let from = scale(sub(self.parts[i].ends()?.0, centre), 1.0 / arc);
        // The direction from the arc's centre to its place `part` on.
        let towards = |part: f64| {
            let (s, c) = (-turn * part).sin_cos();
            [c * from[0] - s * from[1], s * from[0] + c * from[1]]
        };
        // What the tighter turns beside it leave of it.
        let [first, last] = [self.given[i][0], 1.0 - self.given[i][1]];
        let whole = turn.abs() * (last - first);
        let own = SweptSpread {
            centre,
            radius: arc,
            start: towards(first),
            lead: 0.0,
            sides: [true; 2],
            excess: 0.0,
            taken: None,
        };
        let (before, after) = (i.checked_sub(1), Some(i + 1));
        let line =
            |beside: Option<usize>| beside.and_then(|b| self.kinds.get(b)) == Some(&Kind::Line);
        let lines = [line(before), line(after)];
        if lines == [true; 2] {
            return Ok(self.between_lines(i, own, turn));
        }
        let mut made = if lines == [false; 2] {
            None
        } else {
            self.along_one(
                i,
                &own,
                whole,
                (lines, towards(if lines[0] { last } else { first })),
            )
        };
        if self.lends(i, before)
            && self.lends(i, after)
            && let Some(both) = self.between(i, &own, turn)?
            // Of the two the one whose lines across run together farther off.
            && made.as_ref().is_none_or(|one| one.radius <= both.radius)
        {
            let [before, after] = both.taken.unwrap_or_default();
            self.given[i - 1][1] = before;
            self.given[i + 1][0] = after;
            made = Some(both);
        }
        Ok(made.unwrap_or(own))
    }

    /// Between two straight runs: over as much of each, about a centre on the
    /// corner's bisector.
    fn between_lines(&self, i: usize, own: SweptSpread, turn: f64) -> SweptSpread {
        let (whole, arc) = (turn.abs(), own.radius);
        if whole >= std::f64::consts::PI - 0.1 {
            return own;
        }
        let room = (self.lengths[i - 1] * self.room(i - 1, i.checked_sub(2)))
            .min(self.lengths[i + 1] * self.room(i + 1, Some(i + 2)));
        let tan = (whole / 2.0).tan();
        let radius = self.reach(whole).max(arc).min(arc + room / tan);
        let lead = (radius - arc) * tan;
        if lead <= TOLERANCE {
            return own;
        }
        // Along the bisector, away from the path.
        let (s, c) = (-turn / 2.0).sin_cos();
        let e = own.start;
        let middle = [c * e[0] - s * e[1], s * e[0] + c * e[1]];
        let apart = (radius - arc) / (whole / 2.0).cos();
        SweptSpread {
            // (Its start square to the straight run, as the arc's own is.)
            centre: sub(own.centre, scale(middle, apart)),
            radius,
            lead,
            excess: excess(whole, arc, radius, lead),
            ..own
        }
    }

    /// How far from the path the centre of a turn by `whole` between two runs
    /// is to lie: far enough for the flange's width, and for a shallow turn as
    /// far as the runs are touched where one of 30 degrees touches them.
    fn reach(&self, whole: f64) -> f64 {
        SPREAD * self.width * ((SHALLOW / 2.0).tan() / (whole / 2.0).tan()).max(1.0)
    }

    /// Over a part of the one straight run beside the arc: the centre lies on
    /// the line square to the path at the arc's other end (towards `other`
    /// from its own centre), where the blank meets the next curve's without a
    /// step. From a quarter turn on it would lie no farther from the run than
    /// the arc's own.
    fn along_one(
        &self,
        i: usize,
        own: &SweptSpread,
        whole: f64,
        (lines, other): ([bool; 2], P2),
    ) -> Option<SweptSpread> {
        if whole >= std::f64::consts::FRAC_PI_2 {
            return None;
        }
        let room = if lines[0] {
            self.lengths[i - 1] * self.room(i - 1, i.checked_sub(2))
        } else {
            self.lengths[i + 1] * self.room(i + 1, Some(i + 2))
        };
        let arc = own.radius;
        let far = SPREAD * self.width * (SHALLOW.sin() / whole.sin()).max(1.0);
        let apart = (far - arc).min(room / whole.sin());
        let lead = apart * whole.sin();
        if lead <= TOLERANCE {
            return None;
        }
        let radius = arc + apart * whole.cos();
        Some(SweptSpread {
            centre: sub(own.centre, scale(other, apart)),
            radius,
            lead,
            sides: lines,
            excess: excess_beside(whole, arc, radius, lead),
            ..own.clone()
        })
    }

    /// Between two runs of which one or both are curves (mitcad#7118): about
    /// the centre of the largest circle that touches both within the room they
    /// have, up to [`Self::reach`], as between two straight ones. None where
    /// none larger than the arc does.
    fn between(
        &self,
        i: usize,
        own: &SweptSpread,
        turn: f64,
    ) -> Result<Option<SweptSpread>, String> {
        let (a, b) = (&self.parts[i - 1], &self.parts[i + 1]);
        let supports = [a.support()?, b.support()?];
        let (whole, arc) = (turn.abs(), own.radius);
        let most = [
            self.room(i - 1, i.checked_sub(2)),
            self.room(i + 1, Some(i + 2)),
        ];
        let sides = [
            (&supports[0], a.range.last, a.range.first),
            (&supports[1], b.range.first, b.range.last),
        ];
        let side = |k: usize| {
            let (curve, corner, far) = sides[k];
            Side {
                curve,
                corner,
                far: corner + most[k] * (far - corner),
            }
        };
        let touching =
            |radius: f64| rounding_between(side(0), side(1), radius).map(|round| (radius, round));
        let far = self.reach(whole).max(arc);
        let largest = touching(far).or_else(|| {
            let (mut least, mut greatest, mut found) = (arc, far, None);
            for _ in 0..60 {
                let middle = 0.5 * (least + greatest);
                match touching(middle) {
                    Some(round) => {
                        least = middle;
                        found = Some(round);
                    }
                    None => greatest = middle,
                }
            }
            found
        });
        let Some((radius, round)) = largest.filter(|(radius, _)| radius - arc > TOLERANCE) else {
            return Ok(None);
        };
        let middle = self.parts[i].support()?;
        let over = [
            (
                &supports[0],
                ParamSpan {
                    first: round.at[0],
                    last: a.range.last,
                },
            ),
            (&middle, self.parts[i].range),
            (
                &supports[1],
                ParamSpan {
                    first: b.range.first,
                    last: round.at[1],
                },
            ),
        ];
        let taken = std::array::from_fn(|k| {
            let (_, corner, far) = sides[k];
            (round.at[k] - corner) / (far - corner)
        });
        Ok(
            excess_over(&over, round.center, turn.signum()).map(|excess| SweptSpread {
                centre: round.center,
                radius,
                start: scale(sub(round.touch[0], round.center), 1.0 / radius),
                excess,
                taken: Some(taken),
                ..own.clone()
            }),
        )
    }
}

/// A curve of the face's front in the model, in its direction.
fn curve3(frame: &SketchFrame, curve: &BoundedCurve2, reversed: bool) -> Result<Curve3, String> {
    let piece = curve.geometry_piece()?;
    let flat = match &piece {
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => Curve2::Arc {
            center: *center,
            radius: *radius,
            start: *start_angle,
            end: *end_angle,
        },
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => Curve2::EllipticalArc {
            center: *center,
            major: *major_radius,
            minor: *minor_radius,
            rotation: *rotation,
            start: *start_angle,
            end: *end_angle,
        },
        SegmentGeometry::Circle { .. } | SegmentGeometry::Ellipse { .. } => {
            return Err(
                "the edge path closes on itself: leave one of its edges out, so that the flange \
                 has two ends"
                    .into(),
            );
        }
        other => BoundedCurve2::from_geometry(other.clone())?.support()?,
    };
    let forward = crate::features::path::curve3(frame, &flat);
    Ok(if (curve.range.last < curve.range.first) != reversed {
        mitcad_model_base::curves::reversed(forward)
    } else {
        forward
    })
}

/// The face's outline with the steps of the path rounded: its edges beside
/// them shortened, the arcs between them, every edge keeping its identity.
fn round_face(
    state: &mut SheetState,
    uid: FeatureUid,
    place: &Picked,
    path: &Rounded,
) -> Result<(), String> {
    if path.sources.iter().all(Option::is_some) {
        return Ok(());
    }
    let domain = SheetDomainRef::Panel(place.panel);
    let mut lineage = std::mem::take(&mut state.lineage);
    let patch = state
        .charts
        .iter_mut()
        .find(|p| p.domain == domain)
        .ok_or("the face of the edge path is not there any more")?;
    let lp = &mut patch.regions[place.region].loops[place.outline];
    let mut edges = Vec::with_capacity(lp.edges.len() + path.curves.len());
    // The loop from the path's first edge on.
    let n = lp.edges.len();
    let first = place.edges[0];
    let mut arcs = 0;
    for (curve, source) in path.curves.iter().zip(&path.sources) {
        let piece = match source {
            Some(j) => {
                let old = &lp.edges[place.edges[*j]];
                if old.curve != *curve {
                    // Its other names stay with it.
                    let generation = CurveLineage::generation(curve);
                    for record in lineage.iter_mut().filter(|l| l.applies_to(domain, old)) {
                        record.curve_generation.clone_from(&generation);
                    }
                }
                old.piece.clone()
            }
            None => {
                arcs += 1;
                generated(uid, ROUND + arcs)
            }
        };
        edges.push(MaterialEdge {
            piece,
            curve: curve.clone(),
        });
    }
    edges.extend((place.edges.len()..n).map(|k| lp.edges[(first + k) % n].clone()));
    lp.edges = edges;
    state.lineage = lineage;
    Ok(())
}

/// The flange's part of the blank, counter-clockwise: back along the path,
/// out across its start, along the free edge and back in across its end.
fn blank(uid: FeatureUid, map: &SweptMap, runs: &[SweptRun]) -> Result<MaterialRegion, String> {
    // A curve divided where it turns the other way is one edge here, as it is
    // one of the face's.
    let mut path: Vec<(usize, BoundedCurve2)> = Vec::with_capacity(runs.len());
    for (i, run) in runs.iter().enumerate() {
        match path.last_mut() {
            Some((_, before))
                if !matches!(
                    run.curve.geometry,
                    SegmentGeometry::Line { .. }
                        | SegmentGeometry::Arc { .. }
                        | SegmentGeometry::Circle { .. }
                ) && before.geometry == run.curve.geometry
                    && before.range.last == run.curve.range.first =>
            {
                before.range.last = run.curve.range.last;
            }
            _ => path.push((i, run.curve.clone())),
        }
    }
    let mut edges: Vec<MaterialEdge> = path
        .into_iter()
        .rev()
        .map(|(i, curve)| MaterialEdge {
            piece: generated(uid, PATH + i as u32),
            curve: BoundedCurve2 {
                range: curve.range.reversed(),
                geometry: curve.geometry,
            },
        })
        .collect();
    let line = |slot: u32, [start, end]: [P2; 2]| -> Result<MaterialEdge, String> {
        Ok(MaterialEdge {
            piece: generated(uid, slot),
            curve: BoundedCurve2::from_geometry(SegmentGeometry::Line { start, end })?,
        })
    };
    let last = runs.len().saturating_sub(1);
    edges.push(line(START, map.line_across(0, 0.0))?);
    for (number, geometry) in map.line_along(map.width()) {
        edges.push(MaterialEdge {
            piece: generated(uid, EDGE + number),
            curve: BoundedCurve2::from_geometry(geometry)?,
        });
    }
    let [path, edge] = map.line_across(last, 1.0);
    edges.push(line(END, [edge, path])?);
    let mut region = MaterialRegion {
        loops: vec![MaterialLoop { edges }],
    };
    develop::orient(&mut region)?;
    Ok(region)
}

/// Whether the closed outline of a region crosses itself (by its samples).
fn crosses_itself(region: &MaterialRegion) -> Result<bool, String> {
    let mut points: Vec<P2> = Vec::new();
    for edge in region.loops.iter().flat_map(|l| &l.edges) {
        let support = edge.curve.support()?;
        let n = if matches!(support, Curve2::Line { .. }) {
            1
        } else {
            32
        };
        let ParamSpan { first, last } = edge.curve.range;
        points.extend(
            (0..n).map(|k| support.point(first + (last - first) * f64::from(k) / f64::from(n))),
        );
    }
    let n = points.len();
    let side = |a: P2, b: P2, p: P2| cross(sub(b, a), sub(p, a));
    Ok((0..n).any(|i| {
        let (a, b) = (points[i], points[(i + 1) % n]);
        (i + 2..n).filter(|j| (j + 1) % n != i).any(|j| {
            let (c, d) = (points[j], points[(j + 1) % n]);
            side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
        })
    }))
}

/// A K-factor given for the flange, else the rules'.
fn k_factor(own: Option<f64>, rules: &SheetRulesDef<f64>) -> Result<f64, String> {
    match own {
        Some(k) => Ok(k),
        None => curved::rolled_k(rules).map_err(|_| {
            "the sheet's rules give no K-factor (their bends develop by a table, an equation or \
             measured allowances): give the swept flange its own K-factors"
                .to_owned()
        }),
    }
}

pub(crate) fn swept_flange<K: Kernel>(
    d: &SheetSweptFlangeDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    if is_swept(ctx, d.body) {
        return Err(
            "the sheet has a swept flange already: a sheet takes one; put the edges of both into \
             one edge path, or edit that flange"
                .into(),
        );
    }
    let (mut state, rules) = read(ctx, d.body)?;
    super::overlay_refusal(ctx, &state, "a swept flange")?;
    let t = rules.thickness;
    let radius = d.radius.unwrap_or(rules.bend_radius);
    let transverse_radius = d.transverse_radius.unwrap_or(rules.bend_radius);
    if !(radius > TOLERANCE && transverse_radius > TOLERANCE) {
        return Err("the swept flange's bends need positive bend radii".into());
    }
    let k = k_factor(d.k_factor, &rules)?;
    let transverse_k = k_factor(d.transverse_k_factor, &rules)?;
    let place = picked(&state, d)?;
    let patch = chart(&state, place.panel)?;
    let (front_frame, front_to_back_sign) = plane(patch)?;
    let edges = &patch.regions[place.region].loops[place.outline].edges;
    let drawn_path: Vec<BoundedCurve2> = place
        .edges
        .iter()
        .map(|i| edges[*i].curve.clone())
        .collect();
    // The section, in the plane square to the path at one of its ends.
    let sketch = ctx.sketch(d.sketch)?;
    if sketch.developed.is_some() {
        return Err(
            "the flange profile's sketch lies on a curved face: a swept flange's profile lies in \
             a sketch plane"
                .into(),
        );
    }
    let places = placings(
        &sketch.frame,
        (front_frame, front_to_back_sign),
        &drawn_path,
    )?;
    let chain = roll::chain(&sketch.solved, &d.curves, &PROFILE_WORDS)?;
    let mut drawn: Vec<Vec<Piece>> = places
        .iter()
        .map(|half| chain.iter().map(|p| half.piece(p)).collect())
        .collect();
    // Of two ends in the sketch's plane, the one the profile starts on.
    let starts = |pieces: &Vec<Piece>| {
        pieces.first().is_some_and(|p| on_corner(p.start(), t))
            || pieces.last().is_some_and(|p| on_corner(p.end(), t))
    };
    let at = drawn.iter().position(starts).unwrap_or(0);
    let (front, back) = built_section(drawn.swap_remove(at), t, radius)?;
    // A strip that only widens the face is no flange.
    if front
        .iter()
        .all(|p| [p.start(), p.end()].iter().all(|q| q[1].abs() <= NEAR))
    {
        return Err(
            "the flange profile stays in the plane of the face: draw a line or an arc that leaves \
             it, or use Extend to widen the face"
                .into(),
        );
    }
    let (pieces, width) = roll::across(&front, true, t, k);
    if width <= TOLERANCE {
        return Err("the flange profile has no length".into());
    }
    let reach = roll::radial_extent(&front, &back);
    let path = rounded(&drawn_path, reach, transverse_radius)?;
    let uid = ctx.uid;
    let chart = SweptEmbedding {
        base: place.panel,
        front_frame,
        front_to_back_sign,
        thickness: t,
        pieces,
        k_factor: k,
        transverse_k_factor: transverse_k,
        runs: runs(&path.curves, reach, width)?,
    };
    let map = SweptMap::new(&chart)?;
    match map.fault() {
        None => {}
        Some(Fault::Stretched) => {
            return Err(
                "the flange cannot be laid flat where the edge path turns towards it: its material \
                 would fold over itself; make the transverse bend radius larger, the flange lower \
                 or the edges beside the turn longer"
                    .into(),
            );
        }
        Some(Fault::Shrunk) => {
            return Err(
                "the flange cannot be laid flat where the edge path turns away from it: it has \
                 too much material to gather there; make the transverse bend radius larger or the \
                 flange lower"
                    .into(),
            );
        }
    }
    round_face(&mut state, uid, &place, &path)?;
    let region = blank(uid, &map, &chart.runs)?;
    if crosses_itself(&region)? {
        return Err(
            "laid flat, the flange would run over itself between two turns of the edge path: make \
             the flange lower or the turns farther apart"
                .into(),
        );
    }
    let formed = map.forming();
    // The sheet the flange joins, its steps rounded.
    let base = built_base(ctx, &state, &rules)?;
    let panel = PanelId {
        feature: uid,
        slot: 0,
    };
    let body = swept_body(ctx, &chart, &front, &back, &path.curves)?;
    state.charts.push(SheetPatch {
        domain: SheetDomainRef::Panel(panel),
        regions: vec![region],
        embedding: SheetEmbedding::Swept(chart),
    });
    develop::check_overlaps(ctx.kernel, &laid(&state, uid)).map_err(|e| {
        crate::notice::FeatureError::new(
            "laid flat, the flange would run over the face it is formed from: make the flange \
             lower, or leave out the edges that face each other",
        )
        .with_detail(e)
        .text()
    })?;
    let free = path.curves.iter().any(|c| {
        !matches!(
            c.geometry,
            SegmentGeometry::Line { .. }
                | SegmentGeometry::Arc { .. }
                | SegmentGeometry::Circle { .. }
        )
    });
    let shape = joined(ctx, &base, &body, free)?;
    let most = |sign: f64| {
        formed
            .iter()
            .map(|f| sign * f.strain())
            .fold(0.0_f64, f64::max)
            * 100.0
    };
    if formed.is_empty() {
        ctx.inform(format!("the flange is {width:.3} mm wide laid flat"));
    } else {
        ctx.inform(format!(
            "the flange is {width:.3} mm wide laid flat beside straight edges; where the path \
             turns, its Flat Pattern is an estimate that keeps the area: the free edge is \
             stretched by up to {:.1} % and shrunk by up to {:.1} %",
            most(1.0),
            most(-1.0)
        ));
    }
    if most(1.0) > TEARS * 100.0 {
        ctx.warn(
            "the flange's free edge is stretched by more than 40 % where the edge path turns \
             towards it: most sheet metal tears before that; make the flange lower or the \
             transverse bend radius larger",
        );
    }
    let mut output = FeatureOutput::default();
    finish(&mut output, state, &rules, shape)?;
    Ok(output)
}

/// The body of the sheet without the flange, from its charts.
fn built_base<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    rules: &SheetRulesDef<f64>,
) -> Result<K::Shape, String> {
    let geometry = ctx
        .kernel
        .sheet_shape(
            &SheetShapeSpec {
                thickness: rules.thickness,
                patches: &state.charts,
                ports: &state.joins,
                tolerance: TOLERANCE,
            },
            &ctx.uid.to_string(),
        )
        .map_err(|e| name_walls(ctx, &e.to_string()))?;
    for diagnostic in geometry.diagnostics.clone() {
        ctx.warn(diagnostic);
    }
    let [solid] = geometry.solids.as_slice() else {
        return Err(
            "the sheet comes apart where the steps of the edge path are rounded: make the \
             transverse bend radius smaller"
                .into(),
        );
    };
    cut::with_overlays(ctx, state, solid.shape.clone())
}

/// The formed flange: the section swept along the path.
fn swept_body<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    chart: &SweptEmbedding,
    front: &[Piece],
    back: &[Piece],
    path: &[BoundedCurve2],
) -> Result<K::Shape, String> {
    let region = roll::section(front, back)?;
    let frame = &chart.front_frame;
    let binormal = scale3(frame.normal(), chart.front_to_back_sign.sign());
    // The section's frame looks along the path it is swept on: from the
    // path's end where the face's material lies along its frame's normal.
    let reversed = chart.front_to_back_sign == MaterialParity::Positive;
    let ordered: Vec<&BoundedCurve2> = if reversed {
        path.iter().rev().collect()
    } else {
        path.iter().collect()
    };
    let curves: Vec<PathCurve> = ordered
        .iter()
        .enumerate()
        .map(|(i, c)| {
            Ok(PathCurve {
                name: format!("c{}", i + 1),
                curve: curve3(frame, c, reversed)?,
            })
        })
        .collect::<Result<_, String>>()?;
    let first = ordered
        .first()
        .ok_or("select the edges the flange runs along")?;
    let ends = first.ends()?;
    let along = direction(first, reversed)?;
    let out = [along[1], -along[0]];
    let lateral: Vec3 =
        std::array::from_fn(|i| out[0] * frame.x_axis[i] + out[1] * frame.y_axis[i]);
    ctx.kernel
        .sweep(&SweepSpec {
            feature: ctx.uid,
            frame: SketchFrame {
                origin: frame.point(if reversed { ends.1 } else { ends.0 }),
                x_axis: lateral,
                y_axis: binormal,
            },
            regions: std::slice::from_ref(&region),
            path: &curves,
            extent1: 1.0,
            extent2: 0.0,
            orientation: SweepOrientation::Perpendicular,
            twist: 0.0,
            taper: 0.0,
            guide: None,
            binormal: None,
            end_scale: 1.0,
            path_frame: Some(PathFrame::ConstantBinormal(binormal)),
            tips: [None, None],
            older_start: false,
        })
        .map_err(|e| {
            format!(
                "the swept flange's body could not be built: {}",
                crate::notice::user_message(&e.to_string())
            )
        })
}

/// The sheet and the formed flange as one body: they touch at the path only.
/// Along a `free` path, one with a curve that is no line or arc, the two
/// faces that touch are free-form surfaces that lie in each other: gluing the
/// bodies joins them by their edges, where the kernel's join looks for curves
/// the surfaces cross in (mitcad#6926). A glued body is taken only where it is
/// the union of the two, else they are joined as along any other path.
fn joined<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sheet: &K::Shape,
    flange: &K::Shape,
    free: bool,
) -> Result<K::Shape, String> {
    if free && let Ok(Some(shape)) = ctx.kernel.glued_join(sheet, flange) {
        return Ok(shape);
    }
    let volume = |shape: &K::Shape| -> Result<f64, String> {
        Ok(ctx
            .kernel
            .mass_properties(shape)
            .map_err(|e| e.to_string())?
            .volume)
    };
    let parts = volume(sheet)? + volume(flange)?;
    let joined = ctx
        .kernel
        .boolean(crate::kernel::BooleanOp::Join, &[sheet], flange)
        .map_err(|e| {
            format!(
                "the swept flange could not be joined to the sheet: {}",
                crate::notice::user_message(&e.to_string())
            )
        })?;
    let [piece] = joined.pieces.as_slice() else {
        return Err("the swept flange does not meet the sheet along its edge path".into());
    };
    if (volume(&piece.shape)? - parts).abs() > 1e-6 * parts.abs().max(1.0) {
        return Err(
            "the swept flange runs into the sheet it is formed from: turn its profile the other \
             way, or make it smaller"
                .into(),
        );
    }
    Ok(piece.shape.clone())
}

#[cfg(test)]
#[path = "swept_tests.rs"]
mod tests;
