// SPDX-License-Identifier: MIT
//! Contour Flange (mitcad#461): panels along an open chain of sketch lines
//! joined by bends at its corners.
//!
//! The chain is the sheet's surface on the rules' reference side (its front
//! for `front`, its back for `back`); the material lies on the chosen side
//! of it. Each corner is the virtual sharp of a bend on that surface: a
//! corner turning towards the material has the surface outside the bend,
//! so the panels on both sides are set back from the corner by the outer
//! setback `(r+t) tan(a/2)`; one turning away has it inside, set back by
//! `r tan(a/2)` (`a` the turn between the two lines). Panel `i` (slot `i`)
//! is the rectangle of line `i`'s length less its setbacks by the width,
//! its curves `g<50+100i>` to `g<53+100i>` (`53` at the bend before it,
//! `51` at the bend after it); bend `i` (slot `i`) joins panels `i` and
//! `i+1` and is built as a flange's bend is, from the tangent line at the
//! end of panel `i`.
//!
//! mitcad#3317: a centred wall (`side: center`) has the chain as its
//! middle: the chain moved half the thickness to the left of travel is its
//! surface, the material right of it. Two Sides (`width2`) and Symmetric
//! move the panels' origin back along the width's way by the part on the
//! other side of the sketch plane. Further chains of the section (a line
//! touching none of the chain before it starts one) are sheet bodies of
//! their own: chain `k` is body `b<k>`, its panels and bends from slot
//! `1000k` ([`CHAIN_SLOTS`]).

use super::bends::{BendMetrics, add_bend_strip, construction, port_frame, side};
use super::*;
use crate::features::sheet_contour::{ContourSide, SheetContourDef, rules_of};
use crate::sketch::geometry as g2;
use mitcad_vec3::cross;

/// The slots one chain's panels and bends take: chain `k`'s start at
/// `k * CHAIN_SLOTS`, so that a chain's ids stay when another chain gains
/// or loses lines.
const CHAIN_SLOTS: u32 = 1000;

fn world(frame: &SketchFrame, v: [f64; 2]) -> [f64; 3] {
    std::array::from_fn(|i| v[0] * frame.x_axis[i] + v[1] * frame.y_axis[i])
}

/// The section's chains, each its corner points in sketch coordinates in
/// the order it runs. Lines join end to end in the order given; a line
/// touching none of the chain before it starts a further chain; one that
/// touches that chain elsewhere than at its end is refused, and so are two
/// chains that meet.
fn chains(
    solved: &crate::sketch::solve::Solved,
    curves: &[crate::ids::EntityUid],
) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let mut lines = Vec::new();
    for id in curves {
        match crate::features::sketch::curve_of(solved, *id) {
            Some(g2::Curve2::Line { a, b }) => lines.push((*a, *b)),
            Some(_) => {
                return Err(format!(
                    "{} is not a line: a contour flange's chain is made of lines (its \
                     corners become the bends)",
                    id.curve_name()
                ));
            }
            None => return Err(format!("sketch curve {} is unavailable", id.curve_name())),
        }
    }
    let near = |p: [f64; 2], q: [f64; 2]| g2::dist(p, q) <= 1e-6;
    let mut chains: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let (a, b) = lines[i];
        // The first line runs away from the second.
        let first = match lines.get(i + 1) {
            Some(&(c, d)) if near(a, c) || near(a, d) => (b, a),
            _ => (a, b),
        };
        let mut points = vec![first.0, first.1];
        i += 1;
        while let Some(&(c, d)) = lines.get(i) {
            let end = *points.last().expect("two points");
            let next = if near(c, end) {
                d
            } else if near(d, end) {
                c
            } else if points.iter().any(|&p| near(p, c) || near(p, d)) {
                return Err(format!(
                    "the contour's lines are not joined end to end at {}",
                    curves[i].curve_name()
                ));
            } else {
                // Touching none of this chain: the next chain's first line.
                break;
            };
            points.push(next);
            i += 1;
        }
        if chains
            .iter()
            .any(|other| other.iter().any(|&p| points.iter().any(|&q| near(p, q))))
        {
            return Err(
                "two chains of the contour flange meet: pick the lines of one chain one after \
                 another, in the order they run"
                    .into(),
            );
        }
        chains.push(points);
    }
    Ok(chains)
}

/// The chain moved `offset` to the left of travel (seen from the sketch's
/// front): each line moved square to itself by `offset`, the corners where
/// the moved lines meet.
fn moved_left(points: &[[f64; 2]], offset: f64) -> Result<Vec<[f64; 2]>, String> {
    let n = points.len() - 1;
    let mut left = Vec::with_capacity(n);
    for i in 0..n {
        let along = g2::sub(points[i + 1], points[i]);
        if g2::norm(along) <= TOLERANCE {
            return Err(format!("contour line {} has no length", i + 1));
        }
        left.push(g2::perp(g2::unit(along)));
    }
    let mut moved = Vec::with_capacity(points.len());
    moved.push(g2::add(points[0], g2::scale(left[0], offset)));
    for i in 1..n {
        let (a, b) = (left[i - 1], left[i]);
        let cos = g2::dot(a, b);
        if cos <= -1.0 + 1e-9 {
            return Err(format!(
                "contour lines {i} and {} turn back onto each other: a wall centred on them has \
                 no corner",
                i + 1
            ));
        }
        moved.push(g2::add(
            points[i],
            g2::scale(g2::add(a, b), offset / (1.0 + cos)),
        ));
    }
    moved.push(g2::add(points[n], g2::scale(left[n - 1], offset)));
    for i in 0..n {
        let was = g2::sub(points[i + 1], points[i]);
        let now = g2::sub(moved[i + 1], moved[i]);
        if g2::dot(was, now) <= TOLERANCE * g2::norm(was) {
            return Err(format!(
                "contour line {} is too short for a wall centred on it: its corners' faces \
                 cross",
                i + 1
            ));
        }
    }
    Ok(moved)
}

pub(crate) fn contour<K: Kernel>(
    d: &SheetContourDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (rules, rules_version) = rules_of(ctx, d.rules)?;
    let sketch = ctx.sketch(d.sketch)?;
    if d.curves.is_empty() {
        return Err("a contour flange needs at least one sketch line".into());
    }
    let width = d.width;
    if !width.is_finite() || width <= TOLERANCE {
        return Err("the contour flange width must be positive".into());
    }
    // The part of the width on the width's way and on the other side of
    // the sketch plane.
    let (ahead, behind) = if d.symmetric {
        if d.width2.is_some() {
            return Err(
                "a symmetric contour flange has one width, split evenly about the sketch plane"
                    .into(),
            );
        }
        (width / 2.0, width / 2.0)
    } else {
        (width, d.width2.unwrap_or(0.0))
    };
    if !behind.is_finite() || behind < 0.0 {
        return Err("the contour flange's second width must not be negative".into());
    }
    let chains = chains(&sketch.solved, &d.curves)?;
    if chains.len() > CHAIN_SLOTS as usize || chains.iter().any(|c| c.len() > CHAIN_SLOTS as usize)
    {
        // The numbers are CHAIN_SLOTS's.
        return Err(
            "a contour flange takes at most a thousand chains of at most 999 lines each".into(),
        );
    }
    let frame = sketch.frame;
    let mut output = FeatureOutput::default();
    for (k, points) in chains.into_iter().enumerate() {
        let chain = Chain {
            index: k as u32,
            points,
            frame,
            width: ahead + behind,
            behind,
        };
        let state = chain_sheet(d, ctx, &rules, &rules_version, chain)?;
        let one = publish(ctx, state, &rules, None)?;
        output.changes.extend(one.changes);
        output.sheets.extend(one.sheets);
        output.owners.extend(one.owners);
    }
    Ok(output)
}

/// One chain of the section and where its sheet lies.
struct Chain {
    /// Its place in the section: its body `b<index>`, its slots from
    /// `index * CHAIN_SLOTS`.
    index: u32,
    points: Vec<[f64; 2]>,
    frame: SketchFrame,
    /// The whole width across the sketch plane.
    width: f64,
    /// The part of it on the other side of the sketch plane.
    behind: f64,
}

/// The sheet of one chain: its panels and bends.
fn chain_sheet<K: Kernel>(
    d: &SheetContourDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    rules: &SheetRulesDef<f64>,
    rules_version: &str,
    chain: Chain,
) -> Result<SheetState, String> {
    let t = rules.thickness;
    // Material to the right of travel (seen from the sketch's front), or
    // to the left; a centred wall's is right of its left surface.
    let (points, hand) = match d.side {
        ContourSide::Right => (chain.points, 1.0),
        ContourSide::Left => (chain.points, -1.0),
        ContourSide::Center => (moved_left(&chain.points, t / 2.0)?, 1.0),
    };
    let width = chain.width;
    let base = chain.index * CHAIN_SLOTS;
    let n = points.len() - 1;
    let mut dirs = Vec::with_capacity(n);
    let mut lengths = Vec::with_capacity(n);
    for i in 0..n {
        let length = g2::dist(points[i], points[i + 1]);
        if length <= TOLERANCE {
            return Err(format!("contour line {} has no length", i + 1));
        }
        dirs.push(g2::unit(g2::sub(points[i + 1], points[i])));
        lengths.push(length);
    }
    let front_on_chain = rules.reference_side == SheetReferenceSide::Front;
    let mut metrics = Vec::with_capacity(n.saturating_sub(1));
    let mut setbacks = Vec::with_capacity(n.saturating_sub(1));
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (dirs[i], dirs[i + 1]);
        let turn = g2::dot(a, b).clamp(-1.0, 1.0).acos();
        if turn <= 1e-9 {
            return Err(format!(
                "contour lines {} and {} run on in one line: there is no bend between them",
                i + 1,
                i + 2
            ));
        }
        // Turning towards the material: the chain is the bend's outside.
        let up = g2::cross(a, b) * hand < 0.0;
        let towards_back = up == front_on_chain;
        let angle = if towards_back { turn } else { -turn };
        let m = BendMetrics::new(angle, d.radius, rules)?;
        let setback = if up {
            m.setback(m.outer, "outer")?
        } else {
            m.setback(m.inner, "inner")?
        };
        metrics.push(m);
        setbacks.push(setback);
    }
    let mut straight = Vec::with_capacity(n);
    for i in 0..n {
        let before = if i > 0 { setbacks[i - 1] } else { 0.0 };
        let after = setbacks.get(i).copied().unwrap_or(0.0);
        let length = lengths[i] - before - after;
        if length <= TOLERANCE {
            return Err(format!(
                "contour line {} ({:.4} mm) is not longer than the setbacks of its bends \
                 ({:.4} mm)",
                i + 1,
                lengths[i],
                before + after
            ));
        }
        straight.push(length);
    }
    // The first panel: x along the first line, y along the width, the chain
    // on its reference-side surface.
    let frame = chain.frame;
    let x = world(&frame, dirs[0]);
    let material = world(&frame, g2::scale([dirs[0][1], -dirs[0][0]], hand));
    let normal = frame.normal();
    let y = if d.reverse {
        normal.map(|v| -v)
    } else {
        normal
    };
    // The width starts on the other side of the sketch plane (Two Sides,
    // Symmetric).
    let start = frame.point(points[0]);
    let start: [f64; 3] = std::array::from_fn(|i| start[i] - chain.behind * y[i]);
    let front_to_back = if front_on_chain {
        material
    } else {
        material.map(|v| -v)
    };
    let origin = if front_on_chain {
        start
    } else {
        std::array::from_fn(|i| start[i] + t * material[i])
    };
    let parity = if mitcad_vec3::dot(cross(x, y), front_to_back) > 0.0 {
        MaterialParity::Positive
    } else {
        MaterialParity::Negative
    };
    let uid = ctx.uid;
    let owner = ctx
        .env
        .features
        .iter()
        .find(|f| f.uid == uid)
        .ok_or("the contour flange is not in the timeline")?
        .component;
    let mut state = SheetState {
        schema: 2,
        algorithm: ALGORITHM_VERSION,
        body: BodyUid::new(uid, chain.index),
        owner,
        shape_generation: String::new(),
        rules: d.rules,
        rules_version: rules_version.to_owned(),
        panels: Vec::new(),
        charts: vec![SheetPatch {
            domain: SheetDomainRef::Panel(PanelId {
                feature: uid,
                slot: base,
            }),
            regions: vec![rectangle(
                uid,
                50 + 100 * base,
                [0.0, 0.0],
                [straight[0], width],
            )?],
            embedding: SheetEmbedding::Plane {
                front_frame: SketchFrame {
                    origin,
                    x_axis: x,
                    y_axis: y,
                },
                front_to_back_sign: parity,
            },
        }],
        bends: Vec::new(),
        joins: Vec::new(),
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: Vec::new(),
        invalidated: None,
        blockers: Vec::new(),
        approximation: None,
    };
    for (i, m) in metrics.iter().enumerate() {
        let slot = base + i as u32;
        let panel = PanelId { feature: uid, slot };
        let end = 51 + 100 * slot;
        let port = port_frame(
            &state,
            &BoundaryRef {
                panel,
                curve: SheetCurveId::Generated {
                    feature: uid,
                    slot: end,
                },
                piece: None,
                range: None,
                at: None,
            },
        )?;
        let stationary = side(
            chart(&state, panel)?,
            &generated(uid, end),
            port.to_operation,
        )?;
        let constructed = construction(&port, 0.0, 0.0, m);
        let next = slot + 1;
        let moving = SheetPatch {
            domain: SheetDomainRef::Panel(PanelId {
                feature: uid,
                slot: next,
            }),
            regions: vec![rectangle(
                uid,
                50 + 100 * next,
                [0.0, 0.0],
                [straight[i + 1], width],
            )?],
            embedding: constructed.moving,
        };
        let moving_side = side(
            &moving,
            &generated(uid, 53 + 100 * next),
            Isometry2::IDENTITY,
        )?;
        add_bend_strip(
            ctx,
            &mut state,
            m,
            constructed.cylinder,
            vec![stationary],
            vec![moving_side],
            port.width,
            None,
            slot,
        )?;
        state.charts.push(moving);
    }
    Ok(state)
}
