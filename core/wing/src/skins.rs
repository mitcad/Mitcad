// SPDX-License-Identifier: MIT
//! Sheeting, D-boxes and hollow shells (`docs/wings.md`, "Skins"). A skin's
//! outer face is the wing's own surface and its inner one the surface offset
//! by the thickness, square to it, as the envelope of the ribs is: what is
//! made to that envelope touches the skin without a gap.
//!
//! Where the two inner surfaces meet in front of a thin or a sharp trailing
//! edge the skin ends in one solid edge there; a sheet above and one below
//! part that edge between them. A skin thicker than the wing, or than its
//! surface bends, is refused.

use std::rc::Rc;

use mitcad_vec3::vec2::{self, Vec2};
use mitcad_vec3::{add_scaled, dot, sub};

use crate::checks::{Finding, FindingKind};
use crate::cut::Trimmed;
use crate::layout::{Seat, chosen};
use crate::level::{
    Edge, LevelSolid, Loop, closed_by, outline, section_on, solid, whole, with_stations,
};
use crate::refusal::Refusal;
use crate::spars::{Allowances, Member};
use crate::spec::{RibShape, Side};
use crate::wing::Wing;

/// Less of the chord than this is none.
const NO_SHARE: f64 = 1e-9;

/// How far what is cut away for a skin goes on past the wing's surface and
/// past a rib's faces, mm.
const PAST: f64 = 1.0;

/// How far apart what a skin lies on may be before it is told, mm.
const TOUCHES: f64 = 0.01;

/// Which of the surfaces a skin is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkinSides {
    #[default]
    Both,
    Upper,
    Lower,
}

/// Where on the chord a skin starts or ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChordLimit {
    Ratio(f64),
    /// From the leading edge, mm.
    Distance(f64),
    /// At the middle of the spar with this number, wherever it is.
    Spar(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkinSpec {
    pub number: u32,
    pub sides: SkinSides,
    /// The numbers of its panels; empty: all the structure has.
    pub panels: Vec<u32>,
    pub start: ChordLimit,
    pub end: ChordLimit,
    /// Square to the surface.
    pub upper: f64,
    pub lower: f64,
    /// A hollow body in one piece over its panels, closed at both ends by
    /// walls as thick as these; None: sheets, one in each panel.
    pub shell: Option<[f64; 2]>,
}

/// A body of a skin.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinPiece {
    pub skin: u32,
    /// The panel's number; of a shell the first one's.
    pub panel: u32,
    /// None: round the nose on both.
    pub side: Option<Side>,
    pub from: f64,
    pub to: f64,
    pub body: LevelSolid,
    /// The inside of a closed shell, wholly within the body: cut from it.
    pub hollow: Option<LevelSolid>,
}

fn is_whole(spec: &SkinSpec) -> bool {
    spec.start == ChordLimit::Ratio(0.0) && spec.end == ChordLimit::Ratio(1.0)
}

/// The panel whose surface alone a sheet lies on. One over a part of the
/// chord is cut out of the ribs, so nothing has to meet it but its own seat:
/// it keeps its thickness to its panel's surface up to the station. One over
/// the whole chord lies on ribs that end under the surfaces of both panels.
fn own_surface(wing: &Wing, spec: &SkinSpec, number: u32) -> Option<usize> {
    if is_whole(spec) {
        return None;
    }
    wing.panels().iter().position(|p| p.number == number)
}

/// What a skin takes of the two sides, where it is.
fn thickness(spec: &SkinSpec) -> Allowances {
    Allowances {
        upper: if spec.sides == SkinSides::Lower {
            0.0
        } else {
            spec.upper
        },
        lower: if spec.sides == SkinSides::Upper {
            0.0
        } else {
            spec.lower
        },
    }
}

fn check(spec: &SkinSpec) -> Result<(), String> {
    let above = |v: f64| v.is_finite() && v > 0.0;
    let upper = spec.sides == SkinSides::Lower || above(spec.upper);
    let lower = spec.sides == SkinSides::Upper || above(spec.lower);
    if !(upper && lower) {
        return Err("a skin's thickness must be greater than zero".to_owned());
    }
    for limit in [spec.start, spec.end] {
        let fits = match limit {
            ChordLimit::Ratio(ratio) => (0.0..=1.0).contains(&ratio),
            ChordLimit::Distance(distance) => distance.is_finite() && distance >= 0.0,
            ChordLimit::Spar(_) => true,
        };
        if !fits {
            return Err(
                "a skin starts and ends on the chord, from 0 % at the leading edge to 100 % at \
                 the trailing edge"
                    .to_owned(),
            );
        }
    }
    if let Some(walls) = spec.shell {
        if !walls.iter().all(|wall| above(*wall)) {
            return Err("the end walls of a hollow shell must be thicker than zero".to_owned());
        }
        if !(is_whole(spec) && spec.sides == SkinSides::Both) {
            return Err(
                "a closed shell goes all round the wing: give it both sides and the whole chord, \
                 or make it a sheet"
                    .to_owned(),
            );
        }
    }
    Ok(())
}

/// The share of the chord a limit is at.
fn share(wing: &Wing, limit: ChordLimit, members: &[Member], z: f64) -> Result<f64, String> {
    let chord = wing.placement(z).chord;
    match limit {
        ChordLimit::Ratio(ratio) => Ok(ratio),
        ChordLimit::Distance(distance) => Ok(distance / chord),
        ChordLimit::Spar(number) => {
            let [nose, tail] = [0.0, 1.0].map(|ratio| wing.chord_point(z, ratio));
            let along = sub(tail, nose);
            members
                .iter()
                .filter(|member| member.spar == number)
                .flat_map(|member| &member.runs)
                .find_map(|run| {
                    let (a, b) = (run.from[2], run.to[2]);
                    let at = (z - a) / (b - a);
                    // At a panel's end to the last bit, either piece's.
                    (-1e-6..=1.0 + 1e-6)
                        .contains(&at)
                        .then(|| add_scaled(run.from, sub(run.to, run.from), at.clamp(0.0, 1.0)))
                })
                .map(|p| dot(sub(p, nose), along) / dot(along, along))
                .ok_or_else(|| {
                    "a skin ends at a spar that does not reach all of the skin's panels: choose \
                     fewer panels, another spar or a place on the chord"
                        .to_owned()
                })
        }
    }
}

/// The part of the chord a skin has at `z`.
fn part(wing: &Wing, spec: &SkinSpec, members: &[Member], z: f64) -> Result<[f64; 2], String> {
    let from = share(wing, spec.start, members, z)?;
    let to = share(wing, spec.end, members, z)?;
    if !(from >= -NO_SHARE && to <= 1.0 + NO_SHARE && to - from > 1e-3) {
        return Err(
            "a skin must end behind its start on the chord, both between the leading and the \
             trailing edge"
                .to_owned(),
        );
    }
    let snap = |share: f64| {
        if share < NO_SHARE {
            0.0
        } else if share > 1.0 - NO_SHARE {
            1.0
        } else {
            share
        }
    };
    Ok([snap(from), snap(to)])
}

const TOO_THICK: &str = "the skin leaves no room inside the wing, or is thicker than the wing's \
     surface bends: use a thinner skin, a smaller part of the chord, or thicker airfoils";

/// The wing's own section and the one under the skin, between two shares.
struct Pair<'a> {
    outer: Rc<Trimmed<'a>>,
    inner: Rc<Trimmed<'a>>,
}

/// Of the surface of one panel alone, or of the whole wing.
fn pair<'a>(
    (wing, own): (&'a Wing, Option<usize>),
    z: f64,
    skin: Allowances,
    [from, to]: [f64; 2],
) -> Result<Pair<'a>, String> {
    let shape = |skin: Allowances| RibShape {
        chord_start_ratio: from,
        chord_end_ratio: to,
        upper_allowance: skin.upper,
        lower_allowance: skin.lower,
        ..whole()
    };
    Ok(Pair {
        outer: section_on(wing, own, z, &shape(Allowances::default()))?,
        inner: section_on(wing, own, z, &shape(skin)).map_err(|_| TOO_THICK.to_owned())?,
    })
}

fn index(side: Side) -> usize {
    match side {
        Side::Upper => 0,
        Side::Lower => 1,
    }
}

/// A sheet on one surface: its inner face, its rear edge, the wing's surface
/// and its front edge. `faced`: a sheet on the other surface goes to the
/// trailing edge too, and `pair` has both.
fn strip<'a>(pair: &Pair<'a>, side: Side, faced: bool) -> Result<Loop<'a>, String> {
    let i = index(side);
    let (outer, inner) = (&pair.outer, &pair.inner);
    let under = Edge::side("inside", inner, side)?;
    let over = Edge::side("outside", outer, side)?;
    let mut edges = vec![under.clone()];
    // In front of a thin trailing edge the inside runs into the other
    // surface: the sheet goes on along that one to the edge itself. Where
    // that one has a sheet of its own the two insides meet between the
    // surfaces, and from there the sheets lie on each other.
    let other = match side {
        Side::Upper => Side::Lower,
        Side::Lower => Side::Upper,
    };
    let j = index(other);
    let met = inner.rear.is_empty() && outer.range[j][1] - inner.range[j][1] > 1e-6;
    if met && faced {
        let middle = vec2::lerp(outer.corners[i][1], outer.corners[j][1], 0.5);
        let to = if outer.rear.is_empty() {
            over.to
        } else {
            middle
        };
        edges.push(Edge::straight("edge", under.to, to));
        if vec2::distance(to, over.to) > 1e-7 {
            edges.push(Edge::straight("rear", to, over.to));
        }
    } else if met {
        let rest = Edge::along_side("edge", outer, other, [inner.range[j][1], outer.range[j][1]])?;
        // Both ends to the last bit those of what it lies between.
        let from = under.to;
        let to = if outer.rear.is_empty() {
            over.to
        } else {
            rest.to
        };
        edges.push(rest.between(from, to));
        if vec2::distance(to, over.to) > 1e-7 {
            edges.push(Edge::straight("rear", to, over.to));
        }
    } else {
        edges.push(Edge::straight("rear", under.to, over.to));
    }
    edges.push(over.clone().turned());
    edges.push(Edge::straight("front", over.from, under.from));
    // Counter-clockwise: the lower sheet's inner face is above it.
    if i == 1 {
        edges = edges.into_iter().rev().map(Edge::turned).collect();
    }
    Ok(edges)
}

/// A sheet round the nose, back to the same place on both surfaces.
fn nose<'a>(pair: &Pair<'a>) -> Result<Loop<'a>, String> {
    let (outer, inner) = (&pair.outer, &pair.inner);
    let [over, under] = [Side::Upper, Side::Lower].map(|side| Edge::side("", outer, side));
    let (over, under) = (over?.named("upper"), under?.named("lower"));
    let [above, below] = [Side::Upper, Side::Lower].map(|side| Edge::side("", inner, side));
    let (above, below) = (above?.named("inner_upper"), below?.named("inner_lower"));
    let mut edges = vec![under.clone()];
    edges.push(Edge::straight("lower_edge", under.to, below.to));
    edges.push(below.clone().turned());
    edges.extend(
        closed_by(&inner.front, "inner_")
            .into_iter()
            .rev()
            .map(Edge::turned),
    );
    edges.push(above.clone());
    edges.push(Edge::straight("upper_edge", above.to, over.to));
    edges.push(over.turned());
    edges.extend(closed_by(&outer.front, ""));
    Ok(edges)
}

/// The pieces a skin is made of along the span: from where to where, and the
/// number of the first panel. `breaks`: where a joint parts the wing.
fn stretches(
    wing: &Wing,
    panels: &[u32],
    spec: &SkinSpec,
    breaks: &[f64],
) -> Result<Vec<(f64, f64, u32)>, String> {
    let structure = chosen(wing, panels)?;
    let own = chosen(wing, &spec.panels)?;
    let mut out: Vec<(f64, f64, u32)> = Vec::new();
    for i in own.into_iter().filter(|i| structure.contains(i)) {
        let panel = &wing.panels()[i];
        let parted = breaks.iter().any(|z| (z - panel.start).abs() < 1e-6);
        match out.last_mut() {
            Some(last) if spec.shell.is_some() && last.1 == panel.start && !parted => {
                last.1 = panel.end;
            }
            _ => out.push((panel.start, panel.end, panel.number)),
        }
    }
    if out.is_empty() {
        return Err("a skin lies outside the panels of the wing structure".to_owned());
    }
    Ok(out)
}

/// Where a spar that a skin ends at bends, between two places.
fn bends(spec: &SkinSpec, members: &[Member]) -> Vec<f64> {
    let named = |number: u32| [spec.start, spec.end].contains(&ChordLimit::Spar(number));
    // One that follows a bent wing has many: its line is that of the wing
    // then, and the faces go through as many sections as they need.
    members
        .iter()
        .filter(|member| named(member.spar) && member.runs.len() <= 4)
        .flat_map(|member| &member.runs)
        .flat_map(|run| [run.from[2], run.to[2]])
        .collect()
}

/// How thick the sheets on the other surface are that go to the trailing edge
/// in the panel between two places, for a skin on one surface; 0: there are
/// none.
fn faced(
    wing: &Wing,
    (panels, skins): (&[u32], &[SkinSpec]),
    spec: &SkinSpec,
    members: &[Member],
    [from, to]: [f64; 2],
) -> Result<f64, String> {
    let mut most = 0.0f64;
    for other in skins.iter().filter(|other| other.number != spec.number) {
        let own = thickness(other);
        let thick = match spec.sides {
            SkinSides::Both => 0.0,
            SkinSides::Upper => own.lower,
            SkinSides::Lower => own.upper,
        };
        if thick > 0.0
            && over(wing, panels, other, [from, to])?
            && part(wing, other, members, 0.5 * (from + to))?[1] == 1.0
        {
            most = most.max(thick);
        }
    }
    Ok(most)
}

/// The bodies of a skin. `skins`: all of the structure's, for a sheet that
/// meets another one at the trailing edge; `members`: the spars', for one
/// that ends at a spar.
pub fn pieces(
    wing: &Wing,
    (panels, skins): (&[u32], &[SkinSpec]),
    spec: &SkinSpec,
    members: &[Member],
    breaks: &[f64],
) -> Result<Vec<SkinPiece>, Refusal> {
    let about = |why: String| Refusal::part(why, 'k', spec.number);
    check(spec).map_err(about)?;
    let skin = thickness(spec);
    let mut out = Vec::new();
    for (from, to, panel) in stretches(wing, panels, spec, breaks).map_err(about)? {
        let longest = wing.stations().iter().map(|s| s.chord).fold(0.0, f64::max);
        let start = part(wing, spec, members, from).map_err(about)?[0];
        let places = with_stations(wing, from, to, &bends(spec, members));
        if let Some([inner_wall, outer_wall]) = spec.shell {
            if inner_wall + outer_wall >= to - from {
                return Err(about(
                    "the end walls of a hollow shell are thicker than the panels it is on: use \
                     thinner walls"
                        .to_owned(),
                ));
            }
            let all = |z: f64| {
                Ok(vec![outline(
                    &pair((wing, None), z, skin, [0.0, 1.0])?.outer,
                    "",
                )?])
            };
            let inside = |z: f64| {
                Ok(vec![outline(
                    &pair((wing, None), z, skin, [0.0, 1.0])?.inner,
                    "inner_",
                )?])
            };
            let within = with_stations(wing, from + inner_wall, to - outer_wall, &[]);
            out.push(SkinPiece {
                skin: spec.number,
                panel,
                side: None,
                from,
                to,
                body: solid(&places, longest, &all, "a skin").map_err(about)?,
                hollow: Some(solid(&within, longest, &inside, "a skin").map_err(about)?),
            });
            continue;
        }
        let piece = |side: Option<Side>, body: LevelSolid| SkinPiece {
            skin: spec.number,
            panel,
            side,
            from,
            to,
            body,
            hollow: None,
        };
        let own = own_surface(wing, spec, panel);
        let cut = |z: f64| pair((wing, own), z, skin, part(wing, spec, members, z)?);
        if spec.sides == SkinSides::Both && start == 0.0 {
            let round = |z: f64| {
                let pair = cut(z)?;
                Ok(if is_whole(spec) {
                    vec![outline(&pair.outer, "")?, outline(&pair.inner, "inner_")?]
                } else {
                    vec![nose(&pair)?]
                })
            };
            let body = solid(&places, longest, &round, "a skin").map_err(about)?;
            out.push(piece(None, body));
            continue;
        }
        for side in [Side::Upper, Side::Lower] {
            let there = match spec.sides {
                SkinSides::Both => true,
                SkinSides::Upper => side == Side::Upper,
                SkinSides::Lower => side == Side::Lower,
            };
            if there {
                let mut both = skin;
                let beside =
                    faced(wing, (panels, skins), spec, members, [from, to]).map_err(about)?;
                match spec.sides {
                    SkinSides::Both => {}
                    SkinSides::Upper => both.lower = beside,
                    SkinSides::Lower => both.upper = beside,
                }
                let two = both.upper.min(both.lower) > 0.0;
                let sheet = |z: f64| {
                    let limits = part(wing, spec, members, z)?;
                    Ok(vec![strip(
                        &pair((wing, own), z, both, limits)?,
                        side,
                        two,
                    )?])
                };
                let body = solid(&places, longest, &sheet, "a skin").map_err(about)?;
                out.push(piece(Some(side), body));
            }
        }
    }
    Ok(out)
}

/// Whether the skin is anywhere between two places along z.
fn over(
    wing: &Wing,
    panels: &[u32],
    spec: &SkinSpec,
    [low, high]: [f64; 2],
) -> Result<bool, String> {
    let structure = chosen(wing, panels)?;
    Ok(chosen(wing, &spec.panels)?
        .into_iter()
        .filter(|i| structure.contains(i))
        .any(|i| {
            let panel = &wing.panels()[i];
            low < panel.end - TOUCHES && high > panel.start + TOUCHES
        }))
}

/// What the skins take all along the chord of what lies between two places
/// along z: those of the whole chord. The largest counts, for two on one
/// surface are not laid on each other.
pub fn allowances(
    wing: &Wing,
    panels: &[u32],
    skins: &[SkinSpec],
    span: [f64; 2],
) -> Result<Allowances, String> {
    let mut most = Allowances::default();
    for spec in skins.iter().filter(|spec| is_whole(spec)) {
        if over(wing, panels, spec, span)? {
            let own = thickness(spec);
            most.upper = most.upper.max(own.upper);
            most.lower = most.lower.max(own.lower);
        }
    }
    Ok(most)
}

/// The same for what lies at a part of the chord, `chord`, with the skins
/// that cover any of it.
pub fn allowances_at(
    wing: &Wing,
    panels: &[u32],
    skins: &[SkinSpec],
    members: &[Member],
    span: [f64; 2],
    chord: [f64; 2],
) -> Result<Allowances, Refusal> {
    let mut most = Allowances::default();
    for spec in skins {
        let about = |why: String| Refusal::part(why, 'k', spec.number);
        if !over(wing, panels, spec, span).map_err(about)? {
            continue;
        }
        let middle = 0.5 * (span[0] + span[1]);
        let [from, to] = if is_whole(spec) {
            [0.0, 1.0]
        } else {
            part(wing, spec, members, middle).map_err(about)?
        };
        if from < chord[1] && to > chord[0] {
            let own = thickness(spec);
            most.upper = most.upper.max(own.upper);
            most.lower = most.lower.max(own.lower);
        }
    }
    Ok(most)
}

/// What the skins take over a member: the most of those that cover any of
/// it. `guides`: the members of the spars that skins end at.
pub fn allowances_over(
    wing: &Wing,
    panels: &[u32],
    skins: &[SkinSpec],
    guides: &[Member],
    member: &Member,
) -> Result<Allowances, Refusal> {
    const PLACES: i32 = 4;
    if skins.is_empty() {
        return Ok(Allowances::default());
    }
    let mut chord = [f64::INFINITY, f64::NEG_INFINITY];
    for run in &member.runs {
        for i in 0..=PLACES {
            let z = run.from[2] + (run.to[2] - run.from[2]) * f64::from(i) / f64::from(PLACES);
            let [nose, tail] = [0.0, 1.0].map(|ratio| wing.chord_point(z, ratio));
            let along = sub(tail, nose);
            for way in [along, along.map(|v| -v)] {
                if let Some(p) = run.nearest_along(z, way) {
                    let share = dot(sub(p, nose), along) / dot(along, along);
                    chord = [chord[0].min(share), chord[1].max(share)];
                }
            }
        }
    }
    allowances_at(wing, panels, skins, guides, member.span(), chord)
}

/// What is cut from a part between two places along z for a skin that covers
/// a part of the chord: the skin and all outside it, up to `PAST` beyond the
/// places. Empty where the skin is not there; one with the whole chord is in
/// [`allowances`].
pub fn seats(
    wing: &Wing,
    panels: &[u32],
    spec: &SkinSpec,
    members: &[Member],
    [low, high]: [f64; 2],
) -> Result<Vec<LevelSolid>, Refusal> {
    let about = |why: String| Refusal::part(why, 'k', spec.number);
    if is_whole(spec) || !over(wing, panels, spec, [low, high]).map_err(about)? {
        return Ok(Vec::new());
    }
    let skin = thickness(spec);
    let structure = chosen(wing, panels).map_err(about)?;
    let mut out = Vec::new();
    for i in chosen(wing, &spec.panels).map_err(about)? {
        if !structure.contains(&i) {
            continue;
        }
        let panel = &wing.panels()[i];
        // What only touches the panel at its station has nothing to leave.
        if low >= panel.end - TOUCHES || high <= panel.start + TOUCHES {
            continue;
        }
        // Past the part's faces it goes on. Where the part itself goes on
        // into another panel it ends at the station, where that one's own
        // starts.
        let from = if i > 0 && low < panel.start - TOUCHES {
            panel.start
        } else {
            low - PAST
        };
        let to = if i + 1 < wing.panels().len() && high > panel.end + TOUCHES {
            panel.end
        } else {
            high + PAST
        };
        let limits = |z: f64| part(wing, spec, members, z.clamp(panel.start, panel.end));
        let far = 0.5
            * wing
                .placement(panel.start)
                .chord
                .max(wing.placement(panel.end).chord);
        let start = limits(0.5 * (from + to)).map_err(about)?[0];
        let places = with_stations(wing, from, to, &bends(spec, members));
        let own = own_surface(wing, spec, panel.number);
        let cut = |z: f64| pair((wing, own), z, skin, limits(z)?);
        if spec.sides == SkinSides::Both && start == 0.0 {
            let round = |z: f64| Ok(vec![outside_nose(&cut(z)?, far)?]);
            out.push(solid(&places, 2.0 * far, &round, "a skin").map_err(about)?);
            continue;
        }
        for side in [Side::Upper, Side::Lower] {
            let there = match spec.sides {
                SkinSides::Both => true,
                SkinSides::Upper => side == Side::Upper,
                SkinSides::Lower => side == Side::Lower,
            };
            if there {
                let sheet = |z: f64| {
                    let ends = limits(z)?;
                    let whole = [ends[0] == 0.0, ends[1] == 1.0];
                    Ok(vec![outside(
                        &pair((wing, own), z, skin, ends)?,
                        side,
                        far,
                        whole,
                    )?])
                };
                out.push(solid(&places, 2.0 * far, &sheet, "a skin").map_err(about)?);
            }
        }
    }
    Ok(out)
}

/// Across the chord, upwards, in a section's coordinates.
fn upwards(pair: &Pair<'_>) -> Result<Vec2, String> {
    let outer = &pair.outer;
    let [front, rear] =
        [0, 1].map(|end| vec2::lerp(outer.corners[0][end], outer.corners[1][end], 0.5));
    vec2::unit(vec2::sub(rear, front))
        .map(vec2::perp)
        .map(|up| {
            if up[1] < 0.0 {
                vec2::scale(up, -1.0)
            } else {
                up
            }
        })
        .ok_or_else(|| TOO_THICK.to_owned())
}

/// All on the outer side of a sheet's inner face, `far` up or down. `whole`:
/// the sheet starts at the leading and ends at the trailing edge. All of the
/// wing in front of the inner face's start, on its side of the nose, and all
/// behind its end is the sheet's then: the cut goes on past the wing there
/// and does not end on its surface.
fn outside<'a>(
    pair: &Pair<'a>,
    side: Side,
    far: f64,
    whole: [bool; 2],
) -> Result<Loop<'a>, String> {
    let up = upwards(pair)?;
    let aft = [up[1], -up[0]];
    let way = match side {
        Side::Upper => vec2::scale(up, far),
        Side::Lower => vec2::scale(up, -far),
    };
    let corners = &pair.outer.corners;
    let ends = corners[index(side)];
    let under = Edge::side("inside", &pair.inner, side)?;
    let mut edges = vec![under.clone()];
    let rear = if whole[1] {
        // Straight on as the inner face ends.
        let along = vec2::unit(vec2::sub(under.to, under.at(0.999)?)).unwrap_or(aft);
        let left = [0, 1]
            .map(|i: usize| vec2::dot(vec2::sub(corners[i][1], under.to), aft))
            .into_iter()
            .fold(0.0, f64::max);
        let long = (left + PAST) / vec2::dot(along, aft).max(0.1);
        let past = vec2::add(under.to, vec2::scale(along, long));
        edges.push(Edge::straight("past_tail", under.to, past));
        past
    } else {
        under.to
    };
    let front = if whole[0] {
        // Along the sheet's own front edge.
        let along =
            vec2::unit(vec2::sub(ends[0], under.from)).unwrap_or_else(|| vec2::scale(aft, -1.0));
        vec2::add(ends[0], vec2::scale(along, PAST))
    } else {
        under.from
    };
    let top = [
        if whole[0] { front } else { ends[0] },
        if whole[1] { rear } else { ends[1] },
    ]
    .map(|p| vec2::add(p, way));
    edges.push(Edge::straight("rear", rear, top[1]));
    edges.push(Edge::straight("beyond", top[1], top[0]));
    edges.push(Edge::straight("front", top[0], front));
    if whole[0] {
        edges.push(Edge::straight("past_nose", front, under.from));
    }
    if side == Side::Lower {
        edges = edges.into_iter().rev().map(Edge::turned).collect();
    }
    Ok(edges)
}

/// All outside the inner face of a sheet round the nose.
fn outside_nose<'a>(pair: &Pair<'a>, far: f64) -> Result<Loop<'a>, String> {
    let up = upwards(pair)?;
    let inner = &pair.inner;
    let above = Edge::side("inner_upper", inner, Side::Upper)?;
    let below = Edge::side("inner_lower", inner, Side::Lower)?;
    // Forward, square to `up`.
    let ahead = vec2::scale([up[1], -up[0]], -far);
    let nose = pair.outer.corners[0][0];
    let top = vec2::add(pair.outer.corners[0][1], vec2::scale(up, far));
    let bottom = vec2::add(pair.outer.corners[1][1], vec2::scale(up, -far));
    let height = |p: Vec2| vec2::dot(vec2::sub(p, nose), up);
    let front = |p: Vec2| vec2::add(vec2::add(nose, ahead), vec2::scale(up, height(p)));
    let mut edges = vec![
        Edge::straight("lower_edge", bottom, below.to),
        below.clone().turned(),
    ];
    edges.extend(
        closed_by(&inner.front, "inner_")
            .into_iter()
            .rev()
            .map(Edge::turned),
    );
    edges.push(above.clone());
    edges.push(Edge::straight("upper_edge", above.to, top));
    edges.push(Edge::straight("beyond_upper", top, front(top)));
    edges.push(Edge::straight("beyond_front", front(top), front(bottom)));
    edges.push(Edge::straight("beyond_lower", front(bottom), bottom));
    Ok(edges)
}

/// Two skins that lie on one another: on the same surface, in the same panel
/// and on the same part of the chord.
pub fn skin_findings(
    wing: &Wing,
    panels: &[u32],
    skins: &[SkinSpec],
    guides: &[Member],
) -> Result<Vec<Finding>, Refusal> {
    let mut findings = Vec::new();
    for (i, a) in skins.iter().enumerate() {
        for b in &skins[..i] {
            let about = |why: String| Refusal::part(why, 'k', a.number);
            let (one, other) = (thickness(a), thickness(b));
            let same = one.upper.min(other.upper) > 0.0 || one.lower.min(other.lower) > 0.0;
            if !same {
                continue;
            }
            let own = chosen(wing, &a.panels).map_err(about)?;
            let its = chosen(wing, &b.panels).map_err(about)?;
            for i in chosen(wing, panels).map_err(about)? {
                if !(own.contains(&i) && its.contains(&i)) {
                    continue;
                }
                let panel = &wing.panels()[i];
                let z = 0.5 * (panel.start + panel.end);
                let [from, to] = part(wing, a, guides, z).map_err(about)?;
                let [low, high] = part(wing, b, guides, z).map_err(about)?;
                let shared = (to.min(high) - from.max(low)) * wing.placement(z).chord;
                if shared > TOUCHES {
                    findings.push(Finding {
                        kind: FindingKind::SkinFit,
                        rib: None,
                        spars: Vec::new(),
                        parts: vec![('k', a.number), ('k', b.number)],
                        message: "Two skins lie on the same part of the wing's surface: let one \
                                  end where the other starts."
                            .to_owned(),
                        points: vec![wing.chord_point(z, 0.5 * (from.max(low) + to.min(high)))],
                        amount: Some(shared),
                    });
                }
            }
        }
    }
    Ok(findings)
}

/// What a rib says that its own allowances leave more than the skins over it
/// take: it does not touch them then.
pub fn gap(
    key: crate::spec::RibKey,
    seat: &Seat,
    given: Allowances,
    skin: Allowances,
) -> Option<Finding> {
    let over = |own: f64, skin: f64| if skin > 0.0 { own - skin } else { 0.0 };
    let gap = over(given.upper, skin.upper).max(over(given.lower, skin.lower));
    (gap > TOUCHES).then(|| Finding {
        kind: FindingKind::SkinFit,
        rib: Some(key),
        spars: Vec::new(),
        parts: Vec::new(),
        message: "A rib does not touch the skin: its own skin allowance is larger than the skin \
                  is thick."
            .to_owned(),
        points: vec![seat.at],
        amount: Some(gap),
    })
}
