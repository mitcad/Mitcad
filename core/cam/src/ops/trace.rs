// SPDX-License-Identifier: MIT
//! Trace: the tool runs along lines, open or closed, its center on them
//! (engraving, single-line text, slots as wide as the tool) or beside them
//! by its radius (docs/cam.md, "Trace"). Each line has its own height and
//! depth, so that lines at several heights are one operation.
//!
//! A single-line font in a TrueType file draws each stroke out and back
//! again, a closed outline with no inside: [`single_strokes`] makes the
//! strokes of it, so that each is cut once.

use serde::{Deserialize, Serialize};

use super::contour::shape_loops;
use super::drill::HopCheck;
use super::entry::{Entry, EntrySpace, enter};
use super::path::{Path, dist2, distance_to, seg_length, seg_point};
use super::pocket::{open_offset, shape_offset};
use super::texture::held_feed;
use super::{Depths, Heights};
use crate::CamError;
use crate::geom::{Contour, POS_EPS, Segment, Vertex};
use crate::tool::{Cutting, Tool, ToolShape, fmt_mm};
use crate::toolpath::{PathBuilder, Toolpath, arc_sweep};

use cavalier_contours::shape_algorithms::Shape;

mod fade;

use fade::Profile;
pub use fade::{FadeShape, Fades, FadesTold};

/// Where the tool runs beside the lines (Sideways Compensation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sideways {
    /// The tool's center on the line.
    #[default]
    Off,
    /// Beside the line on its left, seen the way it is drawn: a climb cut
    /// along it.
    Left,
    /// Beside it on its right: a conventional cut.
    Right,
}

/// A line to trace: where the material over it starts and how deep the tip
/// goes (work Z).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TraceLine {
    pub line: Contour,
    pub top: f64,
    pub bottom: f64,
    /// The text it is of, numbered from 1: the way to another line of it
    /// may be taken lower down ([`Hop`]). 0 for a line of none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub text: u32,
}

/// Short ways between the lines of a text at a lower height than the
/// clearance: nothing stands up from the stock between its letters.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hop {
    /// The height (work Z): above all the stock, wherever nothing was cut.
    pub height: f64,
    /// The longest way it is taken for (mm).
    pub within: f64,
}

/// A Trace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TraceOp {
    pub lines: Vec<TraceLine>,
    #[serde(default)]
    pub sideways: Sideways,
    /// The deepest pass (mm).
    pub step_down: f64,
    pub heights: Heights,
    pub cutting: Cutting,
    /// How the tool goes down: straight, or down a ramp along the line.
    #[serde(default)]
    pub entry: Entry,
    /// Pass Extension: how far an open line runs on past each end, straight
    /// along it (mm).
    #[serde(default)]
    pub extension: f64,
    /// An open line cut the way it is drawn at every depth, back at the
    /// clearance height between them; else back and forth. Beside the line
    /// always the way it is drawn, back at the retract height without this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub one_way: bool,
    /// Repeat Passes: how many more times each line is cut at the bottom.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub repeat: u32,
    /// The lines in the order given, each from its start; else the nearest
    /// next.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preserve_order: bool,
    /// Every line at one depth before the next depth.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub order_by_depth: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hop: Option<Hop>,
    /// Fade In and Fade Out: the slopes at the ends of its open lines.
    #[serde(default, skip_serializing_if = "Fades::is_none")]
    pub fades: Fades,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The most Repeat Passes.
pub const MAX_REPEAT: u32 = 20;

const NO_LINES: &str = "The trace has no lines.";

/// How deep the tip of a V-bit goes to cut a line `width` wide at the
/// surface: the cone law of V-Carve and 2D Chamfer.
pub fn line_depth(tool: &Tool, width: f64) -> Result<f64, CamError> {
    let ToolShape::VBit {
        angle,
        tip_diameter,
    } = tool.shape
    else {
        return Err(CamError::new(
            "A Line Width needs an engraving cutter or a chamfer mill (a V-bit): this tool cuts as wide as it is.",
        ));
    };
    if !(angle > 0.0 && angle < 180.0) {
        return Err(CamError::new(
            "The V-bit's angle must be more than 0 and less than 180 degrees.",
        ));
    }
    if !(width.is_finite() && width > 0.0) {
        return Err(CamError::new("The Line Width must be more than 0."));
    }
    if width <= tip_diameter + 1e-9 {
        return Err(CamError::new(format!(
            "The V-bit's flat tip is {} mm wide: it cuts no line {} mm wide. Make the Line Width larger or use a finer V-bit.",
            fmt_mm(tip_diameter),
            fmt_mm(width)
        )));
    }
    if width > tool.diameter + 1e-9 {
        return Err(CamError::new(format!(
            "The V-bit is {} mm across: it cuts no line {} mm wide.",
            fmt_mm(tool.diameter),
            fmt_mm(width)
        )));
    }
    Ok((width - tip_diameter) / 2.0 / (angle / 2.0).to_radians().tan())
}

/// The strokes of a closed outline that runs out and back along itself
/// within `tolerance` (a single-line font's letter in a TrueType file):
/// every stroke once, the tool kept down where one runs on into another.
/// A speck, no longer than twice `tolerance` across, is one short stroke (a
/// dot). None for an outline with an inside.
pub fn single_strokes(outline: &Contour, tolerance: f64) -> Option<Vec<Contour>> {
    if !outline.closed {
        return None;
    }
    let whole = Path::of(outline);
    let length = whole.length();
    if whole.segs.len() < 2 {
        return None;
    }
    if length <= 4.0 * tolerance {
        let from = whole.segs[0].start;
        let far = whole
            .segs
            .iter()
            .map(|s| s.end)
            .max_by(|a, b| dist2(from, *a).total_cmp(&dist2(from, *b)))?;
        return (dist2(from, far) > POS_EPS).then(|| {
            vec![Contour::open(vec![
                Vertex::line(from[0], from[1]),
                Vertex::line(far[0], far[1]),
            ])]
        });
    }
    let close = |a: [f64; 2], b: [f64; 2]| dist2(a, b) <= tolerance;
    // Piece by piece: each has one the other way over it.
    let segs = &whole.segs;
    let middle = |i: usize| seg_point(&segs[i], whole.lens[i], whole.lens[i] / 2.0);
    let mut twin: Vec<Option<usize>> = vec![None; segs.len()];
    for i in 0..segs.len() {
        if twin[i].is_some() {
            continue;
        }
        let found = (i + 1..segs.len()).rev().find(|&j| {
            twin[j].is_none()
                && close(segs[i].start, segs[j].end)
                && close(segs[i].end, segs[j].start)
                && close(middle(i), middle(j))
        });
        if let Some(j) = found {
            twin[i] = Some(j);
            twin[j] = Some(i);
        }
    }
    let alone: f64 = (0..segs.len())
        .filter(|&i| twin[i].is_none())
        .map(|i| whole.lens[i])
        .sum();
    if alone <= tolerance {
        let once: Vec<Segment> = (0..segs.len())
            .filter(|&i| twin[i].is_some_and(|j| i < j))
            .map(|i| segs[i])
            .collect();
        return Some(strokes(&once, tolerance));
    }
    // One stroke whose halves are divided differently: from the place it
    // turns back at, both ways along it lie on each other.
    let mut turns = Vec::new();
    let mut at = 0.0;
    for (i, len) in whole.lens.iter().enumerate() {
        turns.push(at);
        // (A thin loop's end is a short piece, turned back at its middle.)
        if *len <= 4.0 * tolerance {
            turns.push(at + len / 2.0);
        }
        at += whole.lens[i];
    }
    let place = |t: f64| whole.point_at(t.rem_euclid(length));
    let steps = ((length / 2.0 / (4.0 * tolerance)).ceil() as usize).clamp(16, 400);
    turns.into_iter().find_map(|turn| {
        let folded = (1..steps).all(|k| {
            let t = length / 2.0 * k as f64 / steps as f64;
            matches!((place(turn + t), place(turn - t)), (Some(a), Some(b)) if close(a, b))
        });
        if !folded {
            return None;
        }
        let from = whole
            .slice(turn, length)
            .joined(&whole.slice(0.0, turn))
            .slice(0.0, length / 2.0);
        Some(vec![open_line(&from.segs)])
    })
}

/// Which of a text's strokes to leave out: the specks (open, no longer than
/// twice `tolerance`) that lie on another stroke, as the tick a font may end
/// a dot with. A speck by itself is a dot, and stays.
pub fn specks_on_strokes(strokes: &[Contour], tolerance: f64) -> Vec<bool> {
    let speck: Vec<bool> = strokes
        .iter()
        .map(|c| !c.closed && c.length() <= 2.0 * tolerance + POS_EPS)
        .collect();
    let on = |i: usize, j: usize| {
        strokes[i]
            .vertices
            .iter()
            .all(|v| distance_to(std::slice::from_ref(&strokes[j]), [v.x, v.y]) <= 2.0 * tolerance)
    };
    (0..strokes.len())
        .map(|i| speck[i] && (0..strokes.len()).any(|j| j != i && (!speck[j] || j < i) && on(i, j)))
        .collect()
}

/// The bulge of the vertex a segment starts at.
fn bulge_of(s: &Segment) -> f64 {
    match s.arc {
        Some((center, ccw)) => {
            let sweep = arc_sweep(s.start, s.end, center, ccw).abs();
            (sweep / 4.0).tan() * if ccw { 1.0 } else { -1.0 }
        }
        None => 0.0,
    }
}

/// An open outline of segments end to end.
fn open_line(segs: &[Segment]) -> Contour {
    let mut vertices: Vec<Vertex> = segs
        .iter()
        .map(|s| Vertex::new(s.start[0], s.start[1], bulge_of(s)))
        .collect();
    if let Some(last) = segs.last() {
        vertices.push(Vertex::line(last.end[0], last.end[1]));
    }
    Contour::open(vertices)
}

/// Segments that meet, in strokes: where some meet, those that run on
/// straightest into each other are one stroke; a stroke that comes back to
/// its start is closed.
fn strokes(segs: &[Segment], tolerance: f64) -> Vec<Contour> {
    // Each segment's ends (its start, its end): where, and the way into it.
    let ends: Vec<([f64; 2], [f64; 2])> = segs
        .iter()
        .flat_map(|s| {
            let along = Path {
                lens: vec![seg_length(s)],
                segs: vec![*s],
            };
            let last = along.tangent_at(along.length());
            [
                (s.start, along.tangent_at(0.0)),
                (s.end, [-last[0], -last[1]]),
            ]
        })
        .collect();
    let mut pairs = Vec::new();
    for i in 0..ends.len() {
        for j in i + 1..ends.len() {
            // (Never a short piece's own two ends.)
            if j != i ^ 1 && dist2(ends[i].0, ends[j].0) <= tolerance {
                let (a, b) = (ends[i].1, ends[j].1);
                pairs.push((a[0] * b[0] + a[1] * b[1], i, j));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut joined: Vec<Option<usize>> = vec![None; ends.len()];
    for (_, i, j) in pairs {
        if joined[i].is_none() && joined[j].is_none() {
            joined[i] = Some(j);
            joined[j] = Some(i);
        }
    }
    let mut left = vec![true; segs.len()];
    let mut out = Vec::new();
    // From the loose ends first; what is left then are closed strokes.
    let loose = (0..ends.len()).filter(|&e| joined[e].is_none());
    let any = (0..segs.len()).map(|i| 2 * i);
    for first in loose.chain(any) {
        let mut stroke = Vec::new();
        let mut from = Some(first);
        while let Some(e) = from.filter(|e| left[e / 2]) {
            left[e / 2] = false;
            let s = segs[e / 2];
            stroke.push(if e % 2 == 0 {
                s
            } else {
                Segment {
                    start: s.end,
                    end: s.start,
                    arc: s.arc.map(|(c, ccw)| (c, !ccw)),
                }
            });
            from = joined[e ^ 1];
        }
        if stroke.is_empty() {
            continue;
        }
        let line = open_line(&stroke);
        let mut ring = line.clone();
        ring.closed = true;
        ring.vertices.pop();
        // (A stroke so short that it only seems to close stays open.)
        let closes = joined[first].is_some() && ring.validate().is_ok();
        out.push(if closes { ring } else { line });
    }
    out
}

/// A line to cut: where the tool's center goes and the depths of its
/// passes.
struct Cut {
    line: Contour,
    top: f64,
    levels: Vec<f64>,
    /// How many times more at its last depth.
    repeat: u32,
    text: u32,
    /// The profile of a line that fades, in its direction.
    faded: Option<Profile>,
}

fn check(op: &TraceOp, tool: &Tool) -> Result<(), CamError> {
    tool.validate().map_err(CamError::new)?;
    op.cutting.validate().map_err(CamError::new)?;
    op.entry.validate()?;
    if op.lines.is_empty() {
        return Err(CamError::new(NO_LINES));
    }
    if matches!(
        tool.shape,
        ToolShape::Drill { .. }
            | ToolShape::Router { .. }
            | ToolShape::Lollipop { .. }
            | ToolShape::Dovetail { .. }
    ) {
        return Err(CamError::new(
            "A trace needs an end mill, an engraving cutter or a chamfer mill: this tool does not cut along a line.",
        ));
    }
    if op.sideways != Sideways::Off && !tool.shape.flat_bottom() {
        return Err(CamError::new(
            "Beside the line a trace needs a flat or bull nose end mill: with this tool set Sideways Compensation to Off.",
        ));
    }
    if matches!(op.entry, Entry::Helix { .. }) {
        return Err(CamError::new(
            "A trace has no room for a helix: go down by a ramp or a plunge.",
        ));
    }
    if !(op.extension.is_finite() && op.extension >= 0.0) {
        return Err(CamError::new("The Pass Extension must be 0 or more."));
    }
    op.fades.validate()?;
    if op.repeat > MAX_REPEAT {
        return Err(CamError::new("Repeat Passes is at most 20."));
    }
    if op.step_down > tool.flute_length + 1e-9 {
        return Err(CamError::new(
            "The step down is deeper than the tool's flutes are long.",
        ));
    }
    Ok(())
}

/// The lines the tool's center runs along for `line`: the line itself, run
/// on past its ends, or its offset.
fn center_lines(op: &TraceOp, tool: &Tool, line: &Contour) -> Result<Vec<Contour>, CamError> {
    let line = super::contour::extended(line, op.extension);
    let left = match op.sideways {
        Sideways::Off => return Ok(vec![line]),
        Sideways::Left => true,
        Sideways::Right => false,
    };
    let r = tool.radius();
    let found: Vec<Contour> = if line.closed {
        // The left of an outline drawn counter-clockwise is its inside.
        let inside = left == line.is_ccw();
        let shape = Shape::from_plines([line.oriented(true).to_pline()]);
        shape_loops(&shape_offset(&shape, if inside { r } else { -r }), false)
            .into_iter()
            .map(|c| c.oriented(line.is_ccw()))
            .collect()
    } else {
        open_offset(&line.to_pline(), if left { r } else { -r })
            .iter()
            .map(Contour::from_pline)
            .filter(|c| c.vertices.len() > 1 && c.length() > 1e-3)
            .collect()
    };
    if found.is_empty() {
        return Err(CamError::new(
            "The tool does not fit beside a line: use a smaller one, or trace on the line.",
        ));
    }
    Ok(found)
}

/// The toolpath of a trace.
pub fn trace(op: &TraceOp, tool: &Tool) -> Result<Toolpath, CamError> {
    trace_with(op, tool, None)
}

/// [`trace`], its short ways ([`Hop`]) taken only where `hops` finds the
/// way clear, at the clearance height elsewhere.
pub fn trace_with(
    op: &TraceOp,
    tool: &Tool,
    hops: Option<&HopCheck>,
) -> Result<Toolpath, CamError> {
    trace_told(op, tool, hops).map(|(path, _)| path)
}

/// [`trace_with`], and what became of its fades.
pub fn trace_told(
    op: &TraceOp,
    tool: &Tool,
    hops: Option<&HopCheck>,
) -> Result<(Toolpath, FadesTold), CamError> {
    check(op, tool)?;
    let mut told = FadesTold::default();
    let mut cuts = Vec::new();
    for l in &op.lines {
        l.line.validate().map_err(CamError::new)?;
        op.heights.validate(l.top)?;
        let levels = Depths {
            top: l.top,
            bottom: l.bottom,
            step_down: op.step_down,
        }
        .levels()?;
        if l.top - l.bottom > tool.length + 1e-9 {
            return Err(CamError::new(
                "The cut is deeper than the tool sticks out of its holder.",
            ));
        }
        for (line, faded) in faded_lines(op, tool, l, &mut told)? {
            cuts.push(Cut {
                line,
                top: l.top,
                levels: levels.clone(),
                repeat: op.repeat,
                text: l.text,
                faded,
            });
        }
    }
    // Each line down through all its depths, or every line's first depth,
    // every line's second, and so on.
    let rounds: Vec<Vec<Cut>> = if op.order_by_depth {
        let deepest = cuts.iter().map(|c| c.levels.len()).max().unwrap_or(0);
        (0..deepest)
            .map(|k| {
                cuts.iter()
                    .filter(|c| k < c.levels.len())
                    .map(|c| Cut {
                        line: c.line.clone(),
                        top: if k == 0 { c.top } else { c.levels[k - 1] },
                        levels: vec![c.levels[k]],
                        repeat: if k + 1 == c.levels.len() { c.repeat } else { 0 },
                        text: c.text,
                        faded: c.faded,
                    })
                    .collect()
            })
            .collect()
    } else {
        vec![cuts]
    };
    let mut b = PathBuilder::new();
    let mut last_text = 0;
    for mut cuts in rounds {
        while !cuts.is_empty() {
            crate::stop::check()?;
            let at = b.at().map_or([0.0, 0.0], |p| [p[0], p[1]]);
            // Both ways, an open line may start at either end.
            let either = !op.preserve_order && op.sideways == Sideways::Off && !op.one_way;
            let next = if op.preserve_order {
                0
            } else {
                let far = |c: &Contour| {
                    let (a, e) = ends(c);
                    if c.closed {
                        c.distance_to(at)
                    } else if either {
                        dist2(a, at).min(dist2(e, at))
                    } else {
                        dist2(a, at)
                    }
                };
                (0..cuts.len())
                    .min_by(|&i, &j| far(&cuts[i].line).total_cmp(&far(&cuts[j].line)))
                    .unwrap_or(0)
            };
            let mut cut = cuts.remove(next);
            if cut.line.closed && !op.preserve_order {
                cut.line = cut.line.started_near(at);
            } else if !cut.line.closed && either {
                let (a, e) = ends(&cut.line);
                if dist2(e, at) < dist2(a, at) {
                    cut.line = cut.line.reversed();
                    cut.faded = cut.faded.map(Profile::reversed);
                }
            }
            let same_text = cut.text != 0 && cut.text == last_text;
            cut_line(&mut b, op, tool, &cut, same_text, hops);
            last_text = cut.text;
        }
    }
    if let Some(at) = b.at() {
        b.rapid([at[0], at[1], op.heights.clearance]);
    }
    Ok((b.finish(), told))
}

/// The lines the tool's center runs along for `l`, each with the profile it
/// is cut to where it fades. The fades' lengths are the tool's way from the
/// ends it has, run on and beside the line: of a line that falls into pieces
/// beside it, Fade In is the first one's and Fade Out the last one's.
fn faded_lines(
    op: &TraceOp,
    tool: &Tool,
    l: &TraceLine,
    told: &mut FadesTold,
) -> Result<Vec<(Contour, Option<Profile>)>, CamError> {
    let lines = center_lines(op, tool, &l.line)?;
    if op.fades.is_none() {
        return Ok(lines.into_iter().map(|line| (line, None)).collect());
    }
    if l.line.closed {
        told.closed += 1;
        return Ok(lines.into_iter().map(|line| (line, None)).collect());
    }
    let last = lines.len().saturating_sub(1);
    let mut cut = [0.0; 2];
    let mut shorter = false;
    let mut out = Vec::with_capacity(lines.len());
    for (k, line) in lines.into_iter().enumerate() {
        let own = Fades {
            fade_in: if k == 0 { op.fades.fade_in } else { 0.0 },
            fade_out: if k == last { op.fades.fade_out } else { 0.0 },
            ..op.fades
        };
        let length = Path::of(&line).length();
        let fitted = own.fitted(length);
        for (end, asked) in [own.fade_in, own.fade_out].into_iter().enumerate() {
            if asked > 0.0 {
                cut[end] = fitted[end];
                shorter |= fitted[end] < asked - 1e-6;
            }
        }
        let faded = Profile::new(op.fades.shape, fitted, length, l.top, l.bottom).map_err(|e| {
            let (a, b) = ends(&line);
            let first = fitted[0] > 0.0 && fitted[0] < l.top - l.bottom;
            let [x, y] = if first { a } else { b };
            e.placed_at([x, y, l.top])
        })?;
        out.push((line, faded));
    }
    if shorter {
        told.shortened.push(cut);
    }
    Ok(out)
}

/// The tool once along each of the lines of `op` as deep as it is to go in
/// the end, from over all of them: what a Trace on its lines cuts on purpose,
/// for the check of what it does cut.
pub fn trace_sweep(op: &TraceOp, tool: &Tool) -> Result<Toolpath, CamError> {
    check(op, tool)?;
    let highest = op
        .lines
        .iter()
        .map(|l| l.top)
        .fold(f64::NEG_INFINITY, f64::max);
    let over = highest.max(op.heights.clearance);
    let mut b = PathBuilder::new();
    for l in &op.lines {
        for (line, faded) in faded_lines(op, tool, l, &mut FadesTold::default())? {
            crate::stop::check()?;
            let path = Path::of(&line);
            let ([x, y], _) = ends(&line);
            b.retract_to([x, y], over);
            match faded.map(Profile::finer) {
                Some(faded) => {
                    b.line([x, y, faded.height(0.0)], op.cutting.plunge_feed);
                    faded.follow(&mut b, &path, [0.0, faded.length()], l.bottom, &op.cutting);
                }
                None => {
                    b.line([x, y, l.bottom], op.cutting.plunge_feed);
                    path.cut(&mut b, l.bottom, l.bottom, op.cutting.feed);
                }
            }
        }
    }
    if let Some([x, y, _]) = b.at() {
        b.rapid([x, y, over]);
    }
    Ok(b.finish())
}

/// The ends of an outline (a closed one's start twice).
fn ends(c: &Contour) -> ([f64; 2], [f64; 2]) {
    let first = c.vertices[0].pos();
    if c.closed {
        (first, first)
    } else {
        (first, c.vertices[c.vertices.len() - 1].pos())
    }
}

/// Cuts one line at its depths, then its repeats at the last; the tool is
/// left at the end of the cut.
fn cut_line(
    b: &mut PathBuilder,
    op: &TraceOp,
    tool: &Tool,
    cut: &Cut,
    same_text: bool,
    hops: Option<&HopCheck>,
) {
    let heights = &op.heights;
    let mut path = Path::of(&cut.line);
    // A line that fades starts where its fade comes down to the material.
    let start = cut
        .faded
        .and_then(|faded| path.point_at(faded.span(cut.top)[0]))
        .unwrap_or(ends(&cut.line).0);
    let feed = op.cutting.feed;
    // Across at the clearance height, or a short way within a text lower
    // down, over all the stock whatever was cut before, where nothing else
    // stands in the way.
    let low = op.hop.zip(b.at()).and_then(|(h, at)| {
        let from = [at[0], at[1]];
        let z = h.height.clamp(heights.retract, heights.clearance);
        let clear = || hops.is_none_or(|check| check.clear(from, start, z));
        (same_text && dist2(from, start) <= h.within && clear()).then_some(z)
    });
    let across = low.unwrap_or(heights.clearance);
    b.retract_to(start, across);
    b.rapid([start[0], start[1], heights.approach()]);
    let one_way = !cut.line.closed && (op.one_way || op.sideways != Sideways::Off);
    let space = EntrySpace {
        helix_fits: &|_, _| false,
        min_ramp: tool.radius().min(path.length() / 2.0),
        max_helix_step: None,
    };
    if let Some(faded) = cut.faded {
        cut_faded(b, op, cut, (path, faded), one_way, &space);
        return;
    }
    let mut top = cut.top;
    let bottom = cut.levels.last().copied().unwrap_or(top);
    let again = std::iter::repeat_n(bottom, cut.repeat as usize);
    for (k, z) in cut.levels.iter().copied().chain(again).enumerate() {
        if k > 0 && one_way {
            back(b, op, start);
        }
        enter(
            b,
            &op.entry,
            &path,
            top,
            z,
            op.cutting.entry_feeds(),
            &space,
        );
        path.cut(b, z, z, feed);
        if !cut.line.closed && !one_way {
            path = path.reversed();
        }
        top = z;
    }
}

/// Back to the `start` of the next pass the same way.
fn back(b: &mut PathBuilder, op: &TraceOp, start: [f64; 2]) {
    let heights = &op.heights;
    // (One Way over what may stand beside a line that lies lower; else
    // as a Contour beside an open outline.)
    let over = match op.one_way {
        true => heights.clearance,
        false => heights.retract,
    };
    b.retract_to(start, over);
    b.rapid([start[0], start[1], heights.approach()]);
}

/// [`cut_line`]'s passes along a line that fades, the tool over the start of
/// the first. Each runs from where the profile leaves the depth before to
/// where it comes back to it: what lies higher is cut. A faded end is its own
/// way down; an unfaded start is entered as the operation says, above the
/// profile all the way. A repeat runs along the whole profile.
fn cut_faded(
    b: &mut PathBuilder,
    op: &TraceOp,
    cut: &Cut,
    (mut path, mut faded): (Path, Profile),
    one_way: bool,
    space: &EntrySpace,
) {
    let cutting = &op.cutting;
    let bottom = cut.levels.last().copied().unwrap_or(cut.top);
    let from = std::iter::once(cut.top).chain(cut.levels.iter().copied());
    let passes = from.zip(cut.levels.iter().copied());
    let again = std::iter::repeat_n((faded.top(), bottom), cut.repeat as usize);
    // The depth cut so far, and where along the line the tool is.
    let mut above = cut.top;
    let mut at = 0.0;
    for (k, (from, z)) in passes.chain(again).enumerate() {
        let mut span = faded.span(from);
        if k > 0 && one_way {
            if let Some(start) = path.point_at(span[0]) {
                back(b, op, start);
            }
        } else if k > 0 {
            // On to this pass's end and back to where it starts, both along
            // the floor as it is cut.
            faded.follow(b, &path, [at, span[1]], above, cutting);
            at = faded.length() - span[1].max(at);
            path = path.reversed();
            faded = faded.reversed();
            span = faded.span(from);
            faded.follow(b, &path, [at, span[0]], above, cutting);
        }
        if faded.fades_in() {
            if let Some([x, y]) = path.point_at(span[0]) {
                b.line(
                    [x, y, faded.height(span[0]).max(above)],
                    cutting.plunge_feed,
                );
            }
        } else {
            enter_beside_fade(b, op, (&path, &faded), above, z, space);
        }
        faded.follow(b, &path, span, z, cutting);
        at = span[1];
        above = z;
    }
}

/// The entry at an unfaded start, down from `top` to `z`: a ramp where the
/// other end's fade leaves it room, else straight down.
fn enter_beside_fade(
    b: &mut PathBuilder,
    op: &TraceOp,
    (path, faded): (&Path, &Profile),
    top: f64,
    z: f64,
    space: &EntrySpace,
) {
    let mut feeds = op.cutting.entry_feeds();
    let depth = top - z;
    let room = match op.entry {
        Entry::Ramp { angle } if depth > 1e-9 => faded.ramp_room(z, depth, angle, space.min_ramp),
        _ => None,
    };
    let (entry, stretch) = match room {
        Some([leg, way]) => {
            feeds.ramp = held_feed(feeds.ramp, feeds.plunge, way, depth);
            (op.entry, path.slice(0.0, leg))
        }
        None => (Entry::Plunge, path.clone()),
    };
    enter(b, &entry, &stretch, top, z, feeds, space);
}

#[cfg(test)]
mod fade_tests;
#[cfg(test)]
#[path = "trace_tests.rs"]
mod tests;
