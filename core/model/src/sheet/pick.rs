// SPDX-License-Identifier: MIT
//! Faces and edges of a sheet-metal body picked in a view, as the semantic
//! references the sheet features take (mitcad#210).
//!
//! The kernel names a sheet body's faces by their material domains:
//! `<F>:sheet_front(<slot>)` and `sheet_back` for a panel,
//! `sheet_bend_front`/`sheet_bend_back` for a bend, and
//! `<F>:sheet_side<slot>(<curve>)` (`sheet_bend_side` on a bend) for the wall
//! along a boundary curve, whose key is `<S>:sheet_curve(<segment>)` for a
//! sketch curve or `<G>:sheet_curve(<slot>)` for a generated one. An edge
//! is named by the two faces that meet there. A pick therefore names its
//! domain and, on a wall, its boundary; the sheet state says which pieces of
//! the curve exist, and the point picked chooses among several.
//!
//! The bodies whose features build them themselves name their faces
//! otherwise (mitcad#5356): a Lofted Flange's front and back faces are
//! `<F>:lofted_front(<i>)` and `lofted_back`, one for each region of the
//! transition, all its one panel's surface; a Contour Roll's are the
//! revolve's `<F>:side(c<k>)` of the front's and the back's curves of its
//! section ([`rolled_face`]). A pick on a roll's face also names the arc
//! of the roll it lies on, as Unfold's and Refold's Bends take it
//! (mitcad#5722, [`rolled_arc`]). Where the section is arcs alone, every
//! front and back face is an arc of the section, and the walls along the
//! roll at the section's two ends stand for the arcs the roll runs along
//! (mitcad#6290, [`rolled_wall`]). A Swept Flange's (mitcad#6670) are the
//! sweep's, numbered as a roll's ([`swept_piece`]).

use serde_json::{Value, json};

use super::folded::develop::chart_coordinates;
use super::folded::swept_map::SweptMap;
use super::*;
use crate::features::sheet_folded::SheetCorner;
use crate::topo::SegmentKey;

// Walls that carry an ordinary feature's names (mitcad#7820).
#[path = "pick_walls.rs"]
pub(crate) mod walls;

/// What one face name of a sheet body stands for.
#[derive(Debug, Clone, PartialEq)]
pub enum PickedFace {
    /// A front or back surface of a domain.
    Surface(SheetDomainRef),
    /// The thickness wall along a boundary curve of a domain.
    Wall(SheetDomainRef, SheetCurveId),
}

impl PickedFace {
    pub fn domain(&self) -> SheetDomainRef {
        match self {
            Self::Surface(d) | Self::Wall(d, _) => *d,
        }
    }
}

/// The curve of a wall's key: `F2:sheet_curve(c2[c1,c3])` or
/// `F4:sheet_curve(13)`.
fn curve_of(key: &str) -> Option<SheetCurveId> {
    let (feature, rest) = key.split_once(":sheet_curve(")?;
    let inner = rest.strip_suffix(')')?;
    let feature = feature.parse().ok()?;
    if let Ok(slot) = inner.parse::<u32>() {
        return Some(SheetCurveId::Generated { feature, slot });
    }
    Some(SheetCurveId::Sketch {
        sketch: feature,
        segment: inner.parse::<SegmentKey>().ok()?,
    })
}

/// A copy's face name without the copies' wrappers: `F6:inst1(n)` is `n`
/// (a mirror's or pattern's copy of a sheet body keeps its domains,
/// mitcad#1450).
fn without_instances(mut name: &str) -> &str {
    loop {
        let Some((feature, rest)) = name.split_once(':') else {
            return name;
        };
        let numbered = |text: &str, prefix: &str| {
            text.strip_prefix(prefix)
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        };
        let Some(open) = rest.find('(') else {
            return name;
        };
        if !numbered(feature, "F") || !crate::transform::is_copy_role(&rest[..open]) {
            return name;
        }
        let Some(inner) = rest[open + 1..].strip_suffix(')') else {
            return name;
        };
        name = inner;
    }
}

/// The domain and wall a face name of a sheet body stands for, or `None`
/// for a name of another kind. Piece numbers (`#k`) are ignored, and so
/// are the wrappers of copies (`F6:inst1(...)`).
pub fn parse_face(name: &str) -> Option<PickedFace> {
    // `#k` suffixes follow the closing parenthesis of the key (inside a
    // copy's wrapper too).
    let pieceless = |name: &'_ str| match name.rfind(')') {
        Some(close) => name[..=close].to_owned(),
        None => name.to_owned(),
    };
    let outer = pieceless(name);
    let name = pieceless(without_instances(&outer));
    let name = name.as_str();
    let (feature, rest) = name.split_once(':')?;
    let feature = feature.parse().ok()?;
    let open = rest.find('(')?;
    let (role, key) = (&rest[..open], rest[open + 1..].strip_suffix(')')?);
    let slot = |text: &str| text.parse::<u32>().ok();
    let panel = |slot| SheetDomainRef::Panel(PanelId { feature, slot });
    let bend = |slot| SheetDomainRef::Bend(BendId { feature, slot });
    match role {
        "sheet_front" | "sheet_back" => Some(PickedFace::Surface(panel(slot(key)?))),
        "sheet_bend_front" | "sheet_bend_back" => Some(PickedFace::Surface(bend(slot(key)?))),
        // A Lofted Flange's front and back, each region of the transition
        // a face of its own (mitcad#5356): its one panel's surface.
        "lofted_front" | "lofted_back" => slot(key).map(|_| PickedFace::Surface(panel(0))),
        _ => {
            if let Some(n) = role.strip_prefix("sheet_bend_side") {
                Some(PickedFace::Wall(bend(slot(n)?), curve_of(key)?))
            } else if let Some(n) = role.strip_prefix("sheet_side") {
                Some(PickedFace::Wall(panel(slot(n)?), curve_of(key)?))
            } else {
                None
            }
        }
    }
}

/// The front or the back of a Contour Roll's body (mitcad#5356), which the
/// kernel's revolve names after the roll's section: `<F>:side(c<k>)` for
/// the section's k-th curve, the front's pieces first, then the line across
/// the profile's end, the back's pieces run backwards and the line across
/// the profile's start. The front's and the back's faces are the roll's
/// panel's surface; None for any other name (the section's ends and the
/// roll's start and end are walls: only Unfold's and Refold's Bends take
/// those at the section's ends, of a section of arcs alone,
/// [`rolled_wall`]).
fn rolled_face(state: &SheetState, name: &str) -> Option<PickedFace> {
    let panel = rolled_piece(state, name)
        .map(|(panel, _, _)| panel)
        .or_else(|| swept_piece(state, name).map(|(panel, _, _)| panel))?;
    Some(PickedFace::Surface(SheetDomainRef::Panel(panel)))
}

/// The roll's panel, its chart and the number `k` of the curve of its
/// closed section that a face `<F>:side(c<k>)` of a Contour Roll's body
/// is swept from ([`rolled_face`]'s names).
fn rolled_curve<'a>(
    state: &'a SheetState,
    name: &str,
) -> Option<(PanelId, &'a RolledEmbedding, usize)> {
    let panel = super::folded::roll::rolled_panel(state)?;
    let domain = SheetDomainRef::Panel(panel);
    let patch = state.charts.iter().find(|p| p.domain == domain)?;
    let SheetEmbedding::Rolled(rolled) = &patch.embedding else {
        return None;
    };
    Some((panel, rolled, section_curve(panel, name)?))
}

/// The number `k` of a face `<F>:side(c<k>)` of the feature of `panel`.
fn section_curve(panel: PanelId, name: &str) -> Option<usize> {
    // Without piece numbers and copies' wrappers, as `parse_face` reads.
    let pieceless = |name: &str| match name.rfind(')') {
        Some(close) => name[..=close].to_owned(),
        None => name.to_owned(),
    };
    let outer = pieceless(name);
    let name = pieceless(without_instances(&outer));
    let (feature, rest) = name.split_once(':')?;
    if feature.parse::<crate::ids::FeatureUid>().ok()? != panel.feature {
        return None;
    }
    rest.strip_prefix("side(c")?.strip_suffix(')')?.parse().ok()
}

/// The piece of a section of `m` pieces whose front or back the `k`-th
/// curve of the closed section is.
fn section_piece(m: usize, k: usize) -> Option<usize> {
    if (1..=m).contains(&k) {
        return Some(k - 1);
    }
    // The back's pieces run backwards.
    (m + 2..=2 * m + 1).contains(&k).then(|| 2 * m + 1 - k)
}

// A Swept Flange's faces (mitcad#6670).

/// The swept flange's panel, its chart and the piece of its section whose
/// front or back a face of a sheet's body is; None for any other face.
fn swept_piece<'a>(
    state: &'a SheetState,
    name: &str,
) -> Option<(PanelId, &'a SweptEmbedding, usize)> {
    let (panel, swept) = super::folded::swept::swept_chart(state)?;
    let piece = section_piece(swept.pieces.len(), section_curve(panel, name)?)?;
    Some((panel, swept, piece))
}

/// The bends of a swept flange a pick on its front or back face `name` lies
/// on: that of the section's arc the face is, and that of the path's turn
/// the point `at` lies beside. Numbered as [`SweptEmbedding::arcs`].
fn swept_bends(
    state: &SheetState,
    name: &str,
    at: Option<[f64; 3]>,
) -> Option<(Option<BendId>, Option<BendId>)> {
    let (panel, swept, piece) = swept_piece(state, name)?;
    let bend = |arc: SweptArc| {
        let slot = swept.arcs().iter().position(|a| *a == arc)?;
        Some(BendId {
            feature: panel.feature,
            slot: slot as u32,
        })
    };
    let turn = at.and_then(|at| {
        let map = SweptMap::new(swept).ok()?;
        bend(SweptArc::Path(map.run_beside(at)?))
    });
    Some((bend(SweptArc::Section(piece)), turn))
}

/// Where the bend `bend` of a swept flange lies on the body, as an edit of
/// an Unfold loads it: its panel, a front face and a point of it there,
/// where the blank has material (the bend's middle first).
fn swept_bend(state: &SheetState, bend: BendId) -> Option<(PanelId, String, [f64; 3])> {
    let (panel, swept) = super::folded::swept::swept_chart(state)?;
    if bend.feature != panel.feature {
        return None;
    }
    let arc = *swept.arcs().get(bend.slot as usize)?;
    let map = SweptMap::new(swept).ok()?;
    let patch = chart(state, SheetDomainRef::Panel(panel)).ok()?;
    let (pieces, runs): (Vec<usize>, Vec<usize>) = match arc {
        // Beside a straight run first, where the face turns one way only.
        SweptArc::Section(piece) => {
            let mut runs: Vec<usize> = (0..swept.runs.len()).collect();
            runs.sort_by_key(|r| swept.runs[*r].turn != 0.0);
            (vec![piece], runs)
        }
        // On the line of the section that stands up most.
        SweptArc::Path(run) => {
            let mut pieces: Vec<usize> = (0..swept.pieces.len()).collect();
            let rise = |k: usize| {
                let p = &swept.pieces[k];
                if p.centre.is_some() {
                    -1.0
                } else {
                    (p.end[1] - p.start[1]).abs()
                }
            };
            pieces.sort_by(|a, b| rise(*b).total_cmp(&rise(*a)));
            (pieces, vec![run])
        }
    };
    let mut first = None;
    for &k in &pieces {
        let piece = &swept.pieces[k];
        for &run in &runs {
            for u in SHARES {
                for v in SHARES {
                    let uv = map.blank_point(run, u, piece.from + v * (piece.to - piece.from));
                    let on = patch.regions.iter().any(|r| super::flat::contains(r, uv));
                    if on || first.is_none() {
                        let place = map
                            .point(uv, 0.0)
                            .map(|p| (panel, format!("{}:side(c{})", panel.feature, k + 1), p));
                        if on && place.is_some() {
                            return place;
                        }
                        first = first.or(place);
                    }
                }
            }
        }
    }
    first
}

/// The roll's panel, its chart and the index of the piece of its profile
/// whose front or back a face of a Contour Roll's body is
/// ([`rolled_face`]'s names).
fn rolled_piece<'a>(
    state: &'a SheetState,
    name: &str,
) -> Option<(PanelId, &'a RolledEmbedding, usize)> {
    let (panel, rolled, k) = rolled_curve(state, name)?;
    Some((panel, rolled, section_piece(rolled.pieces.len(), k)?))
}

/// Whether the section of a roll has no straight part (as it was rolled,
/// whichever of its arcs are open).
fn arcs_alone(rolled: &RolledEmbedding) -> bool {
    rolled.pieces.iter().all(|p| p.centre.is_some())
}

/// An end of a Contour Roll's section, where the sheet's thickness wall
/// runs along the whole roll (mitcad#6290).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SectionEnd {
    Start,
    End,
}

/// The wall along a Contour Roll at an end of its section that a face
/// name of its body is, for a section of arcs alone (mitcad#6290): there
/// each front and back face is an arc of the section, so the walls are what
/// stands for the arcs of the path, or the turn about the axis. None for a
/// section with a straight part, whose faces pick those arcs.
fn rolled_wall<'a>(
    state: &'a SheetState,
    name: &str,
) -> Option<(PanelId, &'a RolledEmbedding, SectionEnd)> {
    let (panel, rolled, k) = rolled_curve(state, name)?;
    if !arcs_alone(rolled) {
        return None;
    }
    let m = rolled.pieces.len();
    if k == m + 1 {
        Some((panel, rolled, SectionEnd::End))
    } else if k == 2 * m + 2 {
        Some((panel, rolled, SectionEnd::Start))
    } else {
        None
    }
}

/// The fold of a lofted flange or the arc of a contour roll's profile that
/// a front or back face of its body lies on (mitcad#5792: Across Bends of a
/// Sheet Cut takes it), numbered as its Flat Pattern numbers its bends: a
/// roll's face by the piece of its profile it turns, a lofted flange's by
/// the point picked (`at`) within the bend's lines or beside a sharp fold.
/// None for any other face.
fn fold_of(state: &SheetState, thickness: f64, face: &str, at: Option<[f64; 3]>) -> Option<BendId> {
    if let Some((panel, rolled, k)) = rolled_piece(state, face) {
        rolled.pieces[k].centre?;
        let slot = rolled.pieces[..k]
            .iter()
            .filter(|p| p.centre.is_some())
            .count();
        return Some(BendId {
            feature: panel.feature,
            slot: slot as u32,
        });
    }
    if !face.contains(":lofted_front(") && !face.contains(":lofted_back(") {
        return None;
    }
    let panel = super::folded::lofted::lofted_panel(state)?;
    let patch = chart(state, SheetDomainRef::Panel(panel)).ok()?;
    let SheetEmbedding::Lofted(lofted) = &patch.embedding else {
        return None;
    };
    let (uv, _) = chart_coordinates(&patch.embedding, at?, thickness)?;
    let inside = |polygon: &[[f64; 2]]| {
        let mut inside = false;
        for i in 0..polygon.len() {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            if (a[1] > uv[1]) != (b[1] > uv[1])
                && uv[0] < a[0] + (uv[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
            {
                inside = !inside;
            }
        }
        inside
    };
    lofted
        .lines
        .iter()
        .filter(|l| l.fold)
        .enumerate()
        .find_map(|(k, fold)| {
            let on = match fold.tangents.as_slice() {
                [a, b] => inside(&[a[0], a[1], b[1], b[0]]),
                // A sharp fold: within the thickness beside its line.
                _ => {
                    let d = [fold.end[0] - fold.start[0], fold.end[1] - fold.start[1]];
                    let l2 = d[0] * d[0] + d[1] * d[1];
                    let s = if l2 > 0.0 {
                        (((uv[0] - fold.start[0]) * d[0] + (uv[1] - fold.start[1]) * d[1]) / l2)
                            .clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    (fold.start[0] + s * d[0] - uv[0]).hypot(fold.start[1] + s * d[1] - uv[1])
                        <= thickness
                }
            };
            on.then_some(BendId {
                feature: panel.feature,
                slot: k as u32,
            })
        })
}

/// The lofted flange's or contour roll's panel a fold or arc `bend` of
/// it belongs to, as its Flat Pattern numbers its bends (mitcad#5792: an
/// edited Sheet Cut's Across Bends names them so); None for another bend.
fn developed_fold(state: &SheetState, bend: BendId) -> Option<PanelId> {
    if let Some(panel) = super::folded::lofted::lofted_panel(state) {
        let SheetEmbedding::Lofted(lofted) =
            &chart(state, SheetDomainRef::Panel(panel)).ok()?.embedding
        else {
            return None;
        };
        let folds = lofted.lines.iter().filter(|l| l.fold).count();
        return (panel.feature == bend.feature && (bend.slot as usize) < folds).then_some(panel);
    }
    let panel = super::folded::roll::rolled_panel(state)?;
    let SheetEmbedding::Rolled(rolled) =
        &chart(state, SheetDomainRef::Panel(panel)).ok()?.embedding
    else {
        return None;
    };
    let arcs = rolled.pieces.iter().filter(|p| p.centre.is_some()).count();
    (panel.feature == bend.feature && (bend.slot as usize) < arcs).then_some(panel)
}

/// Where a lofted flange's fold or a contour roll's arc that
/// [`developed_fold`] answers lies on the body (mitcad#5915: an edit loads a
/// Sheet Cut's Across Bends as a face the body has): a roll's arc as the
/// front face of the piece of its profile it turns (`<F>:side(c<k>)`, as
/// [`rolled_piece`] numbers them), a lofted flange's fold as a point of its
/// front on the fold's line, where the blank has material (the middle of
/// the line first, then points nearer its ends: a cut across the fold may
/// have taken the middle away). [`fold_of`] answers that face, or a front
/// face picked at that point, with the same fold.
fn fold_on_body(state: &SheetState, bend: BendId) -> (Option<String>, Option<[f64; 3]>) {
    if let Some(panel) = super::folded::lofted::lofted_panel(state) {
        let Ok(patch) = chart(state, SheetDomainRef::Panel(panel)) else {
            return (None, None);
        };
        let SheetEmbedding::Lofted(lofted) = &patch.embedding else {
            return (None, None);
        };
        let Some(fold) = lofted
            .lines
            .iter()
            .filter(|l| l.fold)
            .nth(bend.slot as usize)
        else {
            return (None, None);
        };
        let along = |s: f64| {
            [
                fold.start[0] + s * (fold.end[0] - fold.start[0]),
                fold.start[1] + s * (fold.end[1] - fold.start[1]),
            ]
        };
        let uv = SHARES
            .iter()
            .map(|s| along(*s))
            .find(|uv| patch.regions.iter().any(|r| super::flat::contains(r, *uv)))
            .unwrap_or_else(|| along(0.5));
        return (
            None,
            Some(super::folded::lofted::chart_point(lofted, uv, 0.0)),
        );
    }
    let Some(panel) = super::folded::roll::rolled_panel(state) else {
        return (None, None);
    };
    let Ok(SheetPatch {
        embedding: SheetEmbedding::Rolled(rolled),
        ..
    }) = chart(state, SheetDomainRef::Panel(panel))
    else {
        return (None, None);
    };
    let face = rolled
        .pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| p.centre.is_some())
        .nth(bend.slot as usize)
        .map(|(k, _)| format!("{}:side(c{})", panel.feature, k + 1));
    (face, None)
}

/// The arc of a Contour Roll a pick on its front or back face `name` lies
/// on (mitcad#5722), as the bend Unfold opens and Refold rolls back: a face
/// of an arc of the section is that arc; on a face of a line of the
/// section, the turn of a roll about an axis, or along a path the path's
/// arc the point `at` lies on (none on a straight run, or without a
/// point). Slots as [`RolledEmbedding::arcs`] numbers them: the Flat
/// Pattern's bends of the roll, then an axis roll's turn.
fn rolled_arc(state: &SheetState, name: &str, at: Option<[f64; 3]>) -> Option<BendId> {
    let (panel, rolled, piece) = rolled_piece(state, name)?;
    let arc = if rolled.pieces[piece].centre.is_some() {
        RolledArc::Section(piece)
    } else {
        arc_along(rolled, at)?
    };
    arc_bend(panel, rolled, arc)
}

/// The other arc a pick on a front or back face `name` of a roll whose
/// section is arcs alone could mean (mitcad#6290): [`rolled_arc`] answers
/// the section's arc, and this the path's arc at the point `at`, or the
/// turn about the axis. None on a straight run of the path or without a
/// point there, and for a section with a straight part.
fn other_arc(state: &SheetState, name: &str, at: Option<[f64; 3]>) -> Option<BendId> {
    let (panel, rolled, _) = rolled_piece(state, name)?;
    if !arcs_alone(rolled) {
        return None;
    }
    arc_bend(panel, rolled, arc_along(rolled, at)?)
}

/// The arc a roll runs along at the point `at` of its body: the turn about
/// its axis, wherever it is, or the arc of its path there (none on a
/// straight run, or without a point).
fn arc_along(rolled: &RolledEmbedding, at: Option<[f64; 3]>) -> Option<RolledArc> {
    if rolled.path.is_empty() {
        return Some(RolledArc::Turn);
    }
    let (chart, _) = rolled.coordinates(at?)?;
    let run = rolled.path.iter().position(|run| chart[0] <= run.to)?;
    (rolled.path[run].turn != 0.0).then_some(RolledArc::Path(run))
}

/// The bend an Unfold names the arc `arc` of the roll by.
fn arc_bend(panel: PanelId, rolled: &RolledEmbedding, arc: RolledArc) -> Option<BendId> {
    let slot = rolled.arcs().iter().position(|a| *a == arc)?;
    Some(BendId {
        feature: panel.feature,
        slot: slot as u32,
    })
}

/// Where along an arc or a line a point of the material is looked for: its
/// middle first, then nearer its ends.
const SHARES: [f64; 9] = [0.5, 0.25, 0.75, 0.125, 0.375, 0.625, 0.875, 0.0625, 0.9375];

/// Where an arc of a Contour Roll's path, or its turn about an axis, lies on
/// the body (mitcad#6200: an edit of an Unfold or a Refold loads it as a
/// face the body has): the front face of a line of the section
/// (`<F>:side(c<k>)`) and a point of it on the arc, which [`rolled_arc`]
/// answers with the same arc. The line that rises most along the axis or
/// the path plane's normal first, whose face is curved along the arc alone;
/// the point where the blank has material, the arc's middle first. A section
/// of arcs alone has no such line: the wall along the roll at an end of the
/// section, in the middle of the `thickness` (mitcad#6290, [`wall_place`]).
/// None for an arc of the section ([`fold_on_body`] places it).
fn arc_on_body(state: &SheetState, thickness: f64, bend: BendId) -> Option<(String, [f64; 3])> {
    let panel = super::folded::roll::rolled_panel(state)?;
    let patch = chart(state, SheetDomainRef::Panel(panel)).ok()?;
    let SheetEmbedding::Rolled(rolled) = &patch.embedding else {
        return None;
    };
    let (from, to) = match *rolled.arcs().get(bend.slot as usize)? {
        RolledArc::Section(_) => return None,
        RolledArc::Path(run) => (rolled.path[run].from, rolled.path[run].to),
        RolledArc::Turn => (0.0, rolled.length()),
    };
    if arcs_alone(rolled) {
        return Some(wall_place(panel, patch, rolled, thickness, [from, to]));
    }
    let pieces = &rolled.pieces;
    let mut lines: Vec<usize> = (0..pieces.len())
        .filter(|k| pieces[*k].centre.is_none())
        .collect();
    let rise = |k: usize| (pieces[k].end[1] - pieces[k].start[1]).abs();
    lines.sort_by(|a, b| rise(*b).total_cmp(&rise(*a)));
    let place = |k: usize, uv: [f64; 2]| {
        (
            format!("{}:side(c{})", panel.feature, k + 1),
            rolled.point(uv, 0.0),
        )
    };
    let mut first = None;
    for k in lines {
        let piece = &pieces[k];
        for u in SHARES {
            for v in SHARES {
                let uv = [
                    from + u * (to - from),
                    piece.from + v * (piece.to - piece.from),
                ];
                if patch.regions.iter().any(|r| super::flat::contains(r, uv)) {
                    return Some(place(k, uv));
                }
                if first.is_none() {
                    first = Some((k, uv));
                }
            }
        }
    }
    first.map(|(k, uv)| place(k, uv))
}

/// Where the arc of a roll from `along[0]` to `along[1]` of its chart lies
/// on the walls at its section's ends ([`rolled_wall`]): the wall's face
/// and a point on it in the middle of the thickness, where the blank still
/// reaches that end (a cut can have taken a wall away), at the section's
/// start first and the arc's middle first.
fn wall_place(
    panel: PanelId,
    patch: &SheetPatch,
    rolled: &RolledEmbedding,
    thickness: f64,
    along: [f64; 2],
) -> (String, [f64; 3]) {
    // How far inside the blank's edge (mm) its material is looked for.
    const INSIDE: f64 = 1e-3;
    let m = rolled.pieces.len();
    let width = rolled.width();
    let walls = [(2 * m + 2, 0.0, INSIDE), (m + 1, width, width - INSIDE)];
    let place = |k: usize, uv: [f64; 2]| {
        (
            format!("{}:side(c{k})", panel.feature),
            rolled.point(uv, 0.5 * thickness),
        )
    };
    for (k, edge, inside) in walls {
        for share in SHARES {
            let x = along[0] + share * (along[1] - along[0]);
            let uv = [x, inside];
            if patch.regions.iter().any(|r| super::flat::contains(r, uv)) {
                return place(k, [x, edge]);
            }
        }
    }
    place(2 * m + 2, [0.5 * (along[0] + along[1]), 0.0])
}

/// The point of a Contour Roll's blank (chart coordinates) under the point
/// `at` picked on its front or back face `name` (mitcad#6200: an Unfold of
/// the roll's arcs keeps it as `stationary_at`), to 1e-6 mm, so that the
/// point an edit loads from it ([`blank_place`]) gives the same again. None
/// for other faces and without a point. The same of a Swept Flange's faces
/// (mitcad#6670).
fn blank_point(state: &SheetState, name: &str, at: Option<[f64; 3]>) -> Option<[f64; 2]> {
    if let Some((_, swept, _)) = swept_piece(state, name) {
        let (chart, _) = SweptMap::new(swept).ok()?.coordinates(at?)?;
        return Some(chart.map(|v| (v * 1e6).round() / 1e6));
    }
    let (_, rolled, piece) = rolled_piece(state, name)?;
    let (chart, _) = rolled.coordinates(at?)?;
    let piece = &rolled.pieces[piece];
    let rounded = |v: f64| (v * 1e6).round() / 1e6;
    Some([
        rounded(chart[0]),
        rounded(chart[1].clamp(piece.from, piece.to)),
    ])
}

/// The `sheet_reference` query's answer for a point of a Contour Roll's
/// blank (`blank_at`, chart coordinates; mitcad#6200: an edit of an Unfold
/// loads its Fixed Face so): the roll's panel, the front face of the body
/// it lies on and the point there. A point past the blank is taken at its
/// edge. The same of a Swept Flange's blank (mitcad#6670), a point past it
/// refused.
pub fn blank_place(state: &SheetState, at: [f64; 2]) -> Result<Value, String> {
    if let Some((panel, swept)) = super::folded::swept::swept_chart(state) {
        let map = SweptMap::new(swept)?;
        let off = "the point is not on the swept flange laid flat";
        let s = map.distance_at(at).ok_or(off)?;
        let point = map.point(at, 0.0).ok_or(off)?;
        let piece = swept.pieces.iter().position(|p| s <= p.to).ok_or(off)?;
        return Ok(json!({
            "body": state.body,
            "domain": SheetDomainRef::Panel(panel),
            "face": format!("{}:side(c{})", panel.feature, piece + 1),
            "at": point,
            "blank_at": at,
        }));
    }
    let not_roll = "the sheet is not a contour roll's";
    let panel = super::folded::roll::rolled_panel(state).ok_or(not_roll)?;
    let domain = SheetDomainRef::Panel(panel);
    let SheetEmbedding::Rolled(rolled) = &chart(state, domain)?.embedding else {
        return Err(not_roll.into());
    };
    let uv = [
        at[0].clamp(0.0, rolled.length()),
        at[1].clamp(0.0, rolled.width()),
    ];
    let piece = rolled
        .pieces
        .iter()
        .position(|p| uv[1] <= p.to)
        .ok_or(not_roll)?;
    Ok(json!({
        "body": state.body,
        "domain": domain,
        "face": format!("{}:side(c{})", panel.feature, piece + 1),
        "at": rolled.point(uv, 0.0),
        "blank_at": uv,
    }))
}

/// The arc of a Contour Roll an edit of an Unfold or a Refold gives back by
/// its bend's face name (`<roll>:sheet_bend_front(<slot>)`, mitcad#5722),
/// if `bend` is one ([`rolled_arc`]'s slots).
fn rolled_bend(state: &SheetState, bend: BendId) -> Option<PanelId> {
    let panel = super::folded::roll::rolled_panel(state)?;
    let domain = SheetDomainRef::Panel(panel);
    let patch = state.charts.iter().find(|p| p.domain == domain)?;
    let SheetEmbedding::Rolled(rolled) = &patch.embedding else {
        return None;
    };
    (bend.feature == panel.feature && (bend.slot as usize) < rolled.arcs().len()).then_some(panel)
}

/// The two face names of an edge name `E{A|B}` (with an optional `#k`).
pub fn edge_faces(name: &str) -> Option<(String, String)> {
    let inner = name.strip_prefix("E{")?;
    let close = inner.rfind('}')?;
    let inner = &inner[..close];
    let mut depth = 0i32;
    for (i, c) in inner.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '|' if depth == 0 => return Some((inner[..i].to_owned(), inner[i + 1..].to_owned())),
            _ => {}
        }
    }
    None
}

/// Whether an edge name `E{A|B}` lies between the walls of two different
/// panels (mitcad#3520): its names give no corner of one panel, so where
/// it runs has to.
pub fn between_panel_walls(name: &str) -> bool {
    let Some((a, b)) = edge_faces(name) else {
        return false;
    };
    matches!(
        (parse_face(&a), parse_face(&b)),
        (
            Some(PickedFace::Wall(SheetDomainRef::Panel(p), _)),
            Some(PickedFace::Wall(SheetDomainRef::Panel(q), _)),
        ) if p != q
    )
}

fn chart(state: &SheetState, domain: SheetDomainRef) -> Result<&SheetPatch, String> {
    state
        .charts
        .iter()
        .find(|p| p.domain == domain)
        .ok_or_else(|| format!("{} is not a domain of this sheet", label(domain)))
}

fn label(domain: SheetDomainRef) -> String {
    super::folded::develop::domain_label(domain)
}

/// Every edge of a chart with its loop and position in it.
fn edges(patch: &SheetPatch) -> impl Iterator<Item = (&MaterialLoop, usize, &MaterialEdge)> {
    patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| l.edges.iter().enumerate().map(move |(i, e)| (l, i, e)))
}

/// The distance of a chart point from a bounded curve (sampled).
fn distance(curve: &BoundedCurve2, uv: [f64; 2]) -> f64 {
    let Ok(support) = curve.support() else {
        return f64::INFINITY;
    };
    (0..=64)
        .map(|i| {
            let t =
                curve.range.first + (curve.range.last - curve.range.first) * f64::from(i) / 64.0;
            let p = support.point(t);
            (p[0] - uv[0]).hypot(p[1] - uv[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// The chart coordinates of a picked point of the body, if it lies on the
/// domain's chart.
fn chart_uv(patch: &SheetPatch, at: Option<[f64; 3]>, thickness: f64) -> Option<[f64; 2]> {
    chart_coordinates(&patch.embedding, at?, thickness).map(|(uv, _)| uv)
}

fn is_line(edge: &MaterialEdge) -> bool {
    matches!(
        edge.curve.geometry,
        crate::profile::SegmentGeometry::Line { .. }
    )
}

/// The boundary of a picked wall: its panel, curve and, when the curve has
/// several pieces there, the piece nearest the point picked. When the
/// piece's number does not tell it from the others (the stretches on both
/// sides of a partial flange, mitcad#3726), a point of the chart in its
/// middle does (`at` of the reference). Without a point picked, `stored`
/// (the boundary an edit loaded, on the same wall) chooses the piece, and
/// a stored piece that is gone is refused in words.
fn boundary(
    state: &SheetState,
    thickness: f64,
    domain: SheetDomainRef,
    curve: &SheetCurveId,
    at: Option<[f64; 3]>,
    stored: Option<&BoundaryRef>,
) -> Result<Value, String> {
    let SheetDomainRef::Panel(panel) = domain else {
        return Ok(Value::Null); // bends have no boundary references
    };
    let patch = chart(state, domain)?;
    let pieces: Vec<&MaterialEdge> = edges(patch)
        .map(|(_, _, e)| e)
        .filter(|e| &e.piece.curve == curve)
        .collect();
    if pieces.is_empty() {
        return Err(format!(
            "{} has no boundary along the picked wall at the timeline marker",
            label(domain)
        ));
    }
    let picked = chart_uv(patch, at, thickness);
    let kept = stored.filter(|s| s.panel == panel && &s.curve == curve);
    let (chosen, reference) = match (picked, kept) {
        (None, Some(kept)) => (
            Some(super::folded::boundary(state, kept)?),
            serde_json::to_value(kept).map_err(|e| e.to_string())?,
        ),
        _ => {
            let chosen = if pieces.len() == 1 {
                Some(pieces[0])
            } else {
                picked.and_then(|uv| {
                    pieces
                        .iter()
                        .min_by(|a, b| distance(&a.curve, uv).total_cmp(&distance(&b.curve, uv)))
                        .copied()
                })
            };
            let reference = picked_reference(state, panel, curve, pieces.len(), chosen);
            (
                chosen,
                serde_json::to_value(reference).map_err(|e| e.to_string())?,
            )
        }
    };
    // Without a point picked on a wall of several pieces, whether they are
    // all straight: the Flange then refuses the choice in the model's
    // words (pick the piece again), not as a curved edge.
    let straight = match chosen {
        Some(edge) => is_line(edge),
        None => pieces.iter().all(|e| is_line(e)),
    };
    let mut answer = json!({
        "boundary": reference,
        "pieces": pieces.len(),
        "straight": straight,
    });
    // Where a flange's offsets and widths are measured from (mitcad#242):
    // the boundary's ends on the front surface along the canonical axial
    // direction `e` (`e x outward = material normal`), start first.
    if let Some(edge) = chosen.filter(|e| is_line(e))
        && let Ok((front, parity)) = super::folded::plane(patch)
        && let Ok((a, b)) = edge.curve.ends()
    {
        let (first, last) = if parity == MaterialParity::Positive {
            (b, a)
        } else {
            (a, b)
        };
        answer["axial"] = json!({"start": front.point(first), "end": front.point(last)});
        // A point picked on the wall (mitcad#3378, a Rip's Single Point):
        // the boundary's ends on the front surface in its own direction,
        // and how far along it the point lies, 0 at its start, 1 at its end.
        answer["line"] = json!({"start": front.point(a), "end": front.point(b)});
        if let Some(uv) = chart_uv(patch, at, thickness)
            && let Some(along) = share_along((a, b), uv)
        {
            answer["along"] = json!(along);
        }
    }
    Ok(answer)
}

/// How far along the segment from `a` to `b` the point `uv` lies: 0 at its
/// start, 1 at its end; None for a segment of no length.
fn share_along((a, b): ([f64; 2], [f64; 2]), uv: [f64; 2]) -> Option<f64> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0] * d[0] + d[1] * d[1];
    (length > 0.0).then(|| ((uv[0] - a[0]) * d[0] + (uv[1] - a[1]) * d[1]) / length)
}

/// The reference of the picked piece `chosen` of `curve` (one of `pieces`
/// on the wall): its piece number when there are several, and a point of
/// the chart in its middle when the number alone leaves the sheet features
/// several pieces to choose from (mitcad#3726: a trim leaves the stretches
/// on both sides of a partial flange with one number and one range).
fn picked_reference(
    state: &SheetState,
    panel: PanelId,
    curve: &SheetCurveId,
    pieces: usize,
    chosen: Option<&MaterialEdge>,
) -> BoundaryRef {
    let mut reference = BoundaryRef {
        panel,
        curve: curve.clone(),
        piece: None,
        range: None,
        at: None,
    };
    let Some(edge) = chosen.filter(|_| pieces > 1) else {
        return reference;
    };
    reference.piece = Some(edge.piece.piece);
    let resolves = |r: &BoundaryRef| {
        super::folded::boundary(state, r).is_ok_and(|found| std::ptr::eq(found, edge))
    };
    if !resolves(&reference)
        && let Ok(middle) = edge
            .curve
            .point(0.5 * (edge.curve.range.first + edge.curve.range.last))
    {
        let placed = BoundaryRef {
            at: Some(middle),
            ..reference.clone()
        };
        if resolves(&placed) {
            return placed;
        }
    }
    reference
}

/// The corner where the walls along two curves of a panel meet: the
/// directed contour's incoming and outgoing curves.
fn corner(
    state: &SheetState,
    thickness: f64,
    panel: PanelId,
    a: &SheetCurveId,
    b: &SheetCurveId,
    at: Option<[f64; 3]>,
) -> Result<Value, String> {
    let domain = SheetDomainRef::Panel(panel);
    let patch = chart(state, domain)?;
    let count = |curve: &SheetCurveId| {
        edges(patch)
            .filter(|(_, _, e)| &e.piece.curve == curve)
            .count()
    };
    let mut found = Vec::new();
    for (contour, i, edge) in edges(patch) {
        let next = &contour.edges[(i + 1) % contour.edges.len()];
        let pair = (&edge.piece.curve, &next.piece.curve);
        if pair == (a, b) || pair == (b, a) {
            found.push((edge, next));
        }
    }
    let uv = chart_uv(patch, at, thickness);
    let (incoming, outgoing) = match (found.len(), uv) {
        (0, _) => {
            return Err(format!(
                "the two picked walls do not meet at a corner of {}",
                label(domain)
            ));
        }
        (1, _) | (_, None) => found[0],
        (_, Some(uv)) => *found
            .iter()
            .min_by(|x, y| {
                let end =
                    |e: &MaterialEdge| e.curve.point(e.curve.range.last).unwrap_or([f64::NAN; 2]);
                let d = |p: [f64; 2]| (p[0] - uv[0]).hypot(p[1] - uv[1]);
                d(end(x.0)).total_cmp(&d(end(y.0)))
            })
            .expect("several corners"),
    };
    let mut corner = json!({"panel": panel, "incoming": incoming.piece.curve,
                            "outgoing": outgoing.piece.curve});
    if count(&incoming.piece.curve) > 1 {
        corner["incoming_piece"] = json!(incoming.piece.piece);
    }
    if count(&outgoing.piece.curve) > 1 {
        corner["outgoing_piece"] = json!(outgoing.piece.piece);
    }
    Ok(json!({"corner": corner, "straight": is_line(incoming) && is_line(outgoing)}))
}

/// The corner of `panel` where its wall along `curve` meets its tangent
/// line to `bend` (mitcad#1765: the thickness edge between that wall and
/// the bend's side), None when they do not meet there.
fn corner_beside_bend(
    state: &SheetState,
    thickness: f64,
    panel: PanelId,
    bend: SheetDomainRef,
    curve: &SheetCurveId,
    at: Option<[f64; 3]>,
) -> Option<Value> {
    let domain = SheetDomainRef::Panel(panel);
    let patch = chart(state, domain).ok()?;
    let tangent = |edge: &MaterialEdge| {
        state.joins.iter().any(|port| {
            [(&port.first, &port.second), (&port.second, &port.first)]
                .iter()
                .any(|(own, other)| {
                    own.boundary.domain == domain
                        && own.boundary.piece == edge.piece
                        && other.boundary.domain == bend
                })
        })
    };
    let mut line = None;
    for (contour, i, edge) in edges(patch) {
        if &edge.piece.curve != curve {
            continue;
        }
        let n = contour.edges.len();
        for next in [&contour.edges[(i + 1) % n], &contour.edges[(i + n - 1) % n]] {
            if tangent(next) {
                line.get_or_insert_with(|| next.piece.curve.clone());
            }
        }
    }
    corner(state, thickness, panel, curve, &line?, at).ok()
}

/// The corner whose thickness edge runs from `start` to `end` (mitcad#242:
/// an edge named after an ordinary feature, of a body whose domains the
/// sheet-domain adapter re-derived): the panel contour vertex where one
/// end lies on the front surface and the other on the back, over it.
pub fn corner_at(
    state: &SheetState,
    thickness: f64,
    start: [f64; 3],
    end: [f64; 3],
) -> Result<Value, String> {
    let mut found = Vec::new();
    for patch in &state.charts {
        let SheetDomainRef::Panel(panel) = patch.domain else {
            continue;
        };
        let (Some((a, da)), Some((b, db))) = (
            chart_coordinates(&patch.embedding, start, thickness),
            chart_coordinates(&patch.embedding, end, thickness),
        ) else {
            continue;
        };
        let through = (da.abs() <= 1e-6 && (db - thickness).abs() <= 1e-6)
            || (db.abs() <= 1e-6 && (da - thickness).abs() <= 1e-6);
        if !through || (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-6 {
            continue;
        }
        for (contour, i, edge) in edges(patch) {
            let Ok(vertex) = edge.curve.point(edge.curve.range.last) else {
                continue;
            };
            if (vertex[0] - a[0]).hypot(vertex[1] - a[1]) <= 1e-6 {
                let next = &contour.edges[(i + 1) % contour.edges.len()];
                found.push((panel, edge.piece.curve.clone(), next.piece.curve.clone()));
            }
        }
    }
    let [(panel, a, b)] = found.as_slice() else {
        return Err(format!(
            "the edge is the thickness edge of {} panel corners",
            found.len()
        ));
    };
    corner(state, thickness, *panel, a, b, Some(start))
}

/// How far (mm) a point named by where it runs may lie off a chart's
/// surface or boundary ([`boundary_at`]), as [`corner_at`]'s.
const ON_CHART: f64 = 1e-6;

/// The boundary a straight edge of the body named after an ordinary feature
/// runs along (mitcad#2117: the outline of material a Join added to a panel
/// in its plane, which the sheet-domain adapter keeps with the Join's own
/// face names), by where it runs (`start`, `end`, the body's coordinates):
/// the panel whose front or back surface holds both ends, and the straight
/// boundary piece of its chart that holds them; exactly one, or it fails.
/// The answer is a picked wall's (`boundary`, `pieces`, `straight`,
/// `axial`) with the `domain` and the `surface` the edge lies on (`front`,
/// `back`).
pub fn boundary_at(
    state: &SheetState,
    thickness: f64,
    start: [f64; 3],
    end: [f64; 3],
) -> Result<Value, String> {
    let mut found = Vec::new();
    for patch in &state.charts {
        let SheetDomainRef::Panel(_) = patch.domain else {
            continue;
        };
        let (Some((a, da)), Some((b, db))) = (
            chart_coordinates(&patch.embedding, start, thickness),
            chart_coordinates(&patch.embedding, end, thickness),
        ) else {
            continue;
        };
        let surface = if da.abs() <= ON_CHART && db.abs() <= ON_CHART {
            "front"
        } else if (da - thickness).abs() <= ON_CHART && (db - thickness).abs() <= ON_CHART {
            "back"
        } else {
            continue;
        };
        if (a[0] - b[0]).hypot(a[1] - b[1]) <= ON_CHART {
            continue;
        }
        for (_, _, edge) in edges(patch) {
            if !is_line(edge) {
                continue;
            }
            let Ok((p, q)) = edge.curve.ends() else {
                continue;
            };
            if on_segment(p, q, a) && on_segment(p, q, b) {
                found.push((patch.domain, edge.piece.curve.clone(), surface));
            }
        }
    }
    let [(domain, curve, surface)] = found.as_slice() else {
        return Err(format!(
            "the edge runs along {} straight boundaries of the panels' surfaces",
            found.len()
        ));
    };
    let middle = std::array::from_fn(|i| 0.5 * (start[i] + end[i]));
    let mut answer = boundary(state, thickness, *domain, curve, Some(middle), None)?;
    answer["domain"] = json!(domain);
    answer["surface"] = json!(surface);
    Ok(answer)
}

/// Whether the chart point `x` lies on the segment `p q` (within
/// [`ON_CHART`]).
fn on_segment(p: [f64; 2], q: [f64; 2], x: [f64; 2]) -> bool {
    let d = [q[0] - p[0], q[1] - p[1]];
    let length = d[0].hypot(d[1]);
    if length <= ON_CHART {
        return false;
    }
    let w = [x[0] - p[0], x[1] - p[1]];
    let along = (w[0] * d[0] + w[1] * d[1]) / length;
    let off = (w[0] * d[1] - w[1] * d[0]).abs() / length;
    off <= ON_CHART && along >= -ON_CHART && along <= length + ON_CHART
}

/// The panel whose front or back surface holds a point of the body (`at`),
/// on its material (mitcad#2117: a planar face named after an ordinary
/// feature on a sheet): `{body, domain}`; exactly one, or it fails.
pub fn panel_at(state: &SheetState, thickness: f64, at: [f64; 3]) -> Result<Value, String> {
    let found: Vec<SheetDomainRef> = state
        .charts
        .iter()
        .filter(|p| matches!(p.domain, SheetDomainRef::Panel(_)))
        .filter(|p| {
            chart_coordinates(&p.embedding, at, thickness).is_some_and(|(uv, depth)| {
                let surface =
                    depth.abs().min((depth - thickness).abs()) <= 1e-3 * thickness.max(1.0);
                surface && p.regions.iter().any(|r| super::flat::contains(r, uv))
            })
        })
        .map(|p| p.domain)
        .collect();
    let [domain] = found.as_slice() else {
        return Err(format!(
            "the point lies on the surfaces of {} panels' material",
            found.len()
        ));
    };
    Ok(json!({"body": state.body, "domain": domain}))
}

/// The panel a picked panel surface stands for at the point picked. The
/// kernel joins the coplanar caps of panels that meet at a seam into one
/// face, named after one of them: a point outside the named panel's
/// material that lies on another panel's surface picks that panel.
fn surface_at(
    state: &SheetState,
    thickness: f64,
    named: SheetDomainRef,
    at: Option<[f64; 3]>,
) -> Result<SheetDomainRef, String> {
    let (SheetDomainRef::Panel(_), Some(at)) = (named, at) else {
        return Ok(named);
    };
    let on_material = |patch: &SheetPatch| {
        chart_coordinates(&patch.embedding, at, thickness).is_some_and(|(uv, depth)| {
            let surface = depth.abs().min((depth - thickness).abs()) <= 1e-3 * thickness.max(1.0);
            surface && patch.regions.iter().any(|r| super::flat::contains(r, uv))
        })
    };
    if on_material(chart(state, named)?) {
        return Ok(named);
    }
    Ok(state
        .charts
        .iter()
        .find(|p| matches!(p.domain, SheetDomainRef::Panel(_)) && on_material(p))
        .map_or(named, |p| p.domain))
}

/// The `sheet_reference` query's answer for a face or an edge of the body
/// (`at`: a point of the pick in the body's coordinates).
pub fn reference(
    state: &SheetState,
    thickness: f64,
    face: Option<&str>,
    edge: Option<&str>,
    at: Option<[f64; 3]>,
) -> Result<Value, String> {
    reference_kept(state, thickness, face, edge, at, None)
}

/// [`reference`] with the boundary an edit loaded for the face or edge
/// (mitcad#3726): without a point picked it chooses the piece of a wall
/// of several, and a piece that is gone is refused.
pub fn reference_kept(
    state: &SheetState,
    thickness: f64,
    face: Option<&str>,
    edge: Option<&str>,
    at: Option<[f64; 3]>,
    stored: Option<&BoundaryRef>,
) -> Result<Value, String> {
    let not_sheet = |name: &str| format!("{name} is not a face or edge of this sheet");
    let mut answer = json!({"body": state.body});
    match (face, edge) {
        (Some(face), None) => {
            // The wall along a contour roll at an end of its section of
            // arcs alone (mitcad#6290): no panel's surface, so no `domain`,
            // but the arc of the path there, or the roll's turn, as `bend`.
            if let Some((panel, rolled, end)) = rolled_wall(state, face) {
                answer["wall"] = json!(match end {
                    SectionEnd::Start => "start",
                    SectionEnd::End => "end",
                });
                if let Some(bend) =
                    arc_along(rolled, at).and_then(|arc| arc_bend(panel, rolled, arc))
                {
                    answer["bend"] = json!(bend);
                }
                return Ok(answer);
            }
            let picked = parse_face(face)
                .or_else(|| rolled_face(state, face))
                .ok_or_else(|| not_sheet(face))?;
            // A lofted flange's fold or a contour roll's arc named as its
            // Flat Pattern names its bends (mitcad#5792: an edited Sheet
            // Cut's Across Bends): its panel, and the fold. A contour
            // roll's arc an Unfold opens (mitcad#5722: an edited Unfold's
            // or Refold's Bends; its Flat Pattern's bends, then an axis
            // roll's turn): its panel, and the arc as `bend`.
            if let PickedFace::Surface(SheetDomainRef::Bend(bend)) = picked
                && chart(state, picked.domain()).is_err()
            {
                // A swept flange's bend (mitcad#6670).
                if let Some((panel, on_face, on_point)) = swept_bend(state, bend) {
                    answer["domain"] = json!(SheetDomainRef::Panel(panel));
                    answer["bend"] = json!(bend);
                    answer["face"] = json!(on_face);
                    answer["at"] = json!(on_point);
                    return Ok(answer);
                }
                let fold = developed_fold(state, bend);
                let arc = rolled_bend(state, bend);
                if let Some(panel) = fold.or(arc) {
                    answer["domain"] = json!(SheetDomainRef::Panel(panel));
                    if arc.is_some() {
                        answer["bend"] = json!(bend);
                    }
                    if fold.is_some() {
                        answer["fold"] = json!(bend);
                        // Where it lies on the body (mitcad#5915): an edit
                        // loads it as that face.
                        let (on_face, on_point) = fold_on_body(state, bend);
                        if let Some(on_face) = on_face {
                            answer["face"] = json!(on_face);
                        }
                        if let Some(on_point) = on_point {
                            answer["at"] = json!(on_point);
                        }
                    } else if let Some((on_face, on_point)) = arc_on_body(state, thickness, bend) {
                        // A path's arc or a roll's turn, by a face and a
                        // point on it (mitcad#6200).
                        answer["face"] = json!(on_face);
                        answer["at"] = json!(on_point);
                    }
                    return Ok(answer);
                }
            }
            chart(state, picked.domain())?;
            // The fold or arc a lofted flange's or a roll's face lies on
            // (mitcad#5792).
            if let Some(fold) = fold_of(state, thickness, face, at) {
                answer["fold"] = json!(fold);
            }
            // On a Contour Roll's face, the arc an Unfold opens there
            // (mitcad#5722).
            if let Some(bend) = rolled_arc(state, face, at) {
                answer["bend"] = json!(bend);
            }
            // The arc the roll runs along there, where the section's arc is
            // the one taken (mitcad#6290).
            if let Some(other) = other_arc(state, face, at) {
                answer["other_bend"] = json!(other);
            }
            // On a swept flange's face the bend along it or, on a flat part,
            // the one across it there (mitcad#6670).
            if let Some((along, across)) = swept_bends(state, face, at)
                && let Some(bend) = along.or(across)
            {
                answer["bend"] = json!(bend);
            }
            // And where on the roll's blank it was picked (mitcad#6200).
            if let Some(point) = blank_point(state, face, at) {
                answer["blank_at"] = json!(point);
            }
            answer["domain"] = json!(match &picked {
                PickedFace::Surface(domain) => surface_at(state, thickness, *domain, at)?,
                PickedFace::Wall(domain, _) => *domain,
            });
            if let PickedFace::Wall(domain, curve) = &picked
                && let Value::Object(found) =
                    boundary(state, thickness, *domain, curve, at, stored)?
            {
                answer.as_object_mut().expect("an object").extend(found);
            }
        }
        (None, Some(edge)) => {
            let (a, b) = edge_faces(edge).ok_or_else(|| not_sheet(edge))?;
            let (a, b) = (
                parse_face(&a).ok_or_else(|| not_sheet(edge))?,
                parse_face(&b).ok_or_else(|| not_sheet(edge))?,
            );
            match (&a, &b) {
                (PickedFace::Wall(da, ca), PickedFace::Wall(db, cb)) if da == db => {
                    let SheetDomainRef::Panel(panel) = *da else {
                        return Err(format!("{edge} is not a corner of a panel"));
                    };
                    answer["domain"] = json!(da);
                    if let Value::Object(found) = corner(state, thickness, panel, ca, cb, at)? {
                        answer.as_object_mut().expect("an object").extend(found);
                    }
                }
                (PickedFace::Wall(domain, curve), PickedFace::Surface(surface))
                | (PickedFace::Surface(surface), PickedFace::Wall(domain, curve))
                    if surface == domain =>
                {
                    answer["domain"] = json!(domain);
                    if let Value::Object(found) =
                        boundary(state, thickness, *domain, curve, at, stored)?
                    {
                        answer.as_object_mut().expect("an object").extend(found);
                    }
                }
                // The kernel joins the coplanar caps of panels that meet at
                // a seam into one face named after one of them (mitcad#4051:
                // a flat sheet of several panels, its whole front one face):
                // the edge between a panel's wall and that face is still the
                // wall's panel's boundary.
                (
                    PickedFace::Wall(SheetDomainRef::Panel(panel), curve),
                    PickedFace::Surface(SheetDomainRef::Panel(other)),
                )
                | (
                    PickedFace::Surface(SheetDomainRef::Panel(other)),
                    PickedFace::Wall(SheetDomainRef::Panel(panel), curve),
                ) if coplanar_panels(state, thickness, *panel, *other) => {
                    let domain = SheetDomainRef::Panel(*panel);
                    answer["domain"] = json!(domain);
                    if let Value::Object(found) =
                        boundary(state, thickness, domain, curve, at, stored)?
                    {
                        answer.as_object_mut().expect("an object").extend(found);
                    }
                }
                // The thickness edge where a panel's wall meets the side of
                // a bend (mitcad#1765): the corner of the panel between
                // that wall and its tangent line to the bend, which Corner
                // Round and Corner Chamfer trim in the developed outline.
                (PickedFace::Wall(SheetDomainRef::Panel(panel), curve), other)
                | (other, PickedFace::Wall(SheetDomainRef::Panel(panel), curve))
                    if matches!(other, PickedFace::Wall(SheetDomainRef::Bend(_), _)) =>
                {
                    answer["domain"] = json!(SheetDomainRef::Panel(*panel));
                    if let Some(Value::Object(found)) =
                        corner_beside_bend(state, thickness, *panel, other.domain(), curve, at)
                    {
                        answer.as_object_mut().expect("an object").extend(found);
                    }
                }
                // A seam, or the edge between a panel and a bend: the
                // first panel's domain.
                _ => {
                    let domain = [a.domain(), b.domain()]
                        .into_iter()
                        .find(|d| matches!(d, SheetDomainRef::Panel(_)))
                        .unwrap_or(a.domain());
                    answer["domain"] = json!(domain);
                }
            }
        }
        _ => return Err("give either a face or an edge".into()),
    }
    Ok(answer)
}

/// Whether two flat panels' surfaces lie in one plane (mitcad#4051), so
/// that the kernel may join their caps into one face: three points of the
/// front of `other` lie on the front or on the back of `panel` (within
/// [`ON_CHART`]), all on the same one.
fn coplanar_panels(state: &SheetState, thickness: f64, panel: PanelId, other: PanelId) -> bool {
    let plane = |id: PanelId| {
        state
            .charts
            .iter()
            .find(|p| p.domain == SheetDomainRef::Panel(id))
            .and_then(|p| match &p.embedding {
                SheetEmbedding::Plane { front_frame, .. } => Some((p, *front_frame)),
                _ => None,
            })
    };
    let (Some((patch, _)), Some((_, front))) = (plane(panel), plane(other)) else {
        return false;
    };
    let points = [
        front.origin,
        std::array::from_fn(|i| front.origin[i] + front.x_axis[i]),
        std::array::from_fn(|i| front.origin[i] + front.y_axis[i]),
    ];
    let depths: Option<Vec<f64>> = points
        .iter()
        .map(|p| chart_coordinates(&patch.embedding, *p, thickness).map(|(_, depth)| depth))
        .collect();
    let Some(depths) = depths else {
        return false;
    };
    [0.0, thickness]
        .iter()
        .any(|level| depths.iter().all(|d| (d - level).abs() <= ON_CHART))
}

/// The face name of the wall along `curve` of `panel`:
/// `F3:sheet_side0(F2:sheet_curve(c2[c1,c3]))`.
pub(crate) fn wall_name(panel: PanelId, curve: &SheetCurveId) -> String {
    let key = match curve {
        SheetCurveId::Sketch { sketch, segment } => format!("{sketch}:sheet_curve({segment})"),
        SheetCurveId::Generated { feature, slot } => format!("{feature}:sheet_curve({slot})"),
    };
    format!("{}:sheet_side{}({key})", panel.feature, panel.slot)
}

/// Whether a corner `reference` found is the stored one: the same panel
/// and curves, and the same pieces where both name them.
fn same_corner(found: &SheetCorner, stored: &SheetCorner) -> bool {
    let piece = |a: Option<u32>, b: Option<u32>| a.is_none() || b.is_none() || a == b;
    found.panel == stored.panel
        && found.incoming == stored.incoming
        && found.outgoing == stored.outgoing
        && piece(found.incoming_piece, stored.incoming_piece)
        && piece(found.outgoing_piece, stored.outgoing_piece)
}

/// An edge of the body with its ends, in the body's coordinates.
pub struct EdgeEnds {
    pub name: String,
    pub start: [f64; 3],
    pub end: [f64; 3],
}

/// Whether the answer of [`reference`] or [`corner_at`] is the corner
/// `stored`.
fn answers_corner(answer: &Value, stored: &SheetCorner) -> bool {
    let found: Option<SheetCorner> = serde_json::from_value(answer["corner"].clone()).ok();
    found.is_some_and(|c| same_corner(&c, stored))
}

/// The edge of the body that [`corner_at`] finds the stored corner by,
/// whatever its faces are named (mitcad#7835): among the edges at the
/// corner's vertices in its panel's chart. None when no edge runs through
/// the thickness there, and, without reading the body's edges (`ends`),
/// when the corner's curves do not meet.
fn edge_through_corner<'a>(
    state: &SheetState,
    thickness: f64,
    corner: &SheetCorner,
    ends: &dyn Fn() -> &'a [EdgeEnds],
) -> Option<String> {
    let patch = chart(state, SheetDomainRef::Panel(corner.panel)).ok()?;
    let vertices: Vec<[f64; 2]> = edges(patch)
        .filter(|(contour, i, edge)| {
            let next = &contour.edges[(i + 1) % contour.edges.len()];
            edge.piece.curve == corner.incoming && next.piece.curve == corner.outgoing
        })
        .filter_map(|(_, _, edge)| edge.curve.point(edge.curve.range.last).ok())
        .collect();
    if vertices.is_empty() {
        return None;
    }
    ends()
        .iter()
        .find(|edge| {
            chart_uv(patch, Some(edge.start), thickness).is_some_and(|uv| {
                vertices
                    .iter()
                    .any(|v| (v[0] - uv[0]).hypot(v[1] - uv[1]) <= ON_CHART)
            }) && corner_at(state, thickness, edge.start, edge.end)
                .is_ok_and(|answer| answers_corner(&answer, corner))
        })
        .map(|edge| edge.name.clone())
}

/// The thickness edge a stored corner of Corner Round or Corner Chamfer
/// lies on in the body (the `sheet_corner_edges` query, mitcad#1766):
/// among the body's edges (`listed`, with `at` a point on one), the edge
/// between a wall of the corner's panel along one of its curves and
/// another wall (of that panel, or the side of a bend for a corner beside
/// a bend) that `reference` answers as this corner. Where none is, the edge
/// that runs through the thickness at the corner (`ends`, the body's edges
/// with their ends, asked only then): a wall an Extrude cut or another
/// ordinary feature left keeps that feature's name until a sheet feature
/// builds the body again (mitcad#7835). A kernel that lists no edge between
/// two walls gives the edge between the walls of the corner's two curves
/// when `reference` answers that as the corner. None when the body has no
/// edge there (a corner its round or bevel has taken away).
pub fn corner_edge<'a>(
    state: &SheetState,
    thickness: f64,
    corner: &SheetCorner,
    listed: &[String],
    at: &dyn Fn(&str) -> Option<[f64; 3]>,
    ends: &dyn Fn() -> &'a [EdgeEnds],
) -> Option<String> {
    let panel = SheetDomainRef::Panel(corner.panel);
    let own = |face: &PickedFace| match face {
        PickedFace::Wall(domain, curve) => {
            *domain == panel && (curve == &corner.incoming || curve == &corner.outgoing)
        }
        PickedFace::Surface(_) => false,
    };
    let answers = |name: &str, point: Option<[f64; 3]>| {
        reference(state, thickness, None, Some(name), point)
            .is_ok_and(|answer| answers_corner(&answer, corner))
    };
    // The listed edges between two walls, with the faces they join.
    let between_walls: Vec<(&str, PickedFace, PickedFace)> = listed
        .iter()
        .filter_map(|name| {
            let (a, b) = edge_faces(name)?;
            let (a, b) = (parse_face(&a)?, parse_face(&b)?);
            let walls = matches!(a, PickedFace::Wall(..)) && matches!(b, PickedFace::Wall(..));
            walls.then_some((name.as_str(), a, b))
        })
        .collect();
    let named = between_walls
        .iter()
        .find(|(name, a, b)| (own(a) || own(b)) && answers(name, at(name)))
        .map(|(name, _, _)| (*name).to_owned());
    let found = named.or_else(|| edge_through_corner(state, thickness, corner, ends));
    if found.is_none() && between_walls.is_empty() {
        let mut walls = [
            wall_name(corner.panel, &corner.incoming),
            wall_name(corner.panel, &corner.outgoing),
        ];
        walls.sort();
        let name = format!("E{{{}|{}}}", walls[0], walls[1]);
        return answers(&name, None).then_some(name);
    }
    found
}

/// The `sheet_seam` query: the boundaries of a registered seam between two
/// panels (a coplanar seam that a Bend can fold), stationary first.
pub fn seam(state: &SheetState, stationary: PanelId, moving: PanelId) -> Result<Value, String> {
    let (s, m) = (
        SheetDomainRef::Panel(stationary),
        SheetDomainRef::Panel(moving),
    );
    let found: Vec<(&ShapePortSide, &ShapePortSide)> = state
        .joins
        .iter()
        .filter_map(|port| {
            if port.first.boundary.domain == s && port.second.boundary.domain == m {
                Some((&port.first, &port.second))
            } else if port.first.boundary.domain == m && port.second.boundary.domain == s {
                Some((&port.second, &port.first))
            } else {
                None
            }
        })
        .collect();
    let [(a, b)] = found.as_slice() else {
        return Err(if found.is_empty() {
            format!("{} and {} share no seam", label(s), label(m))
        } else {
            format!("{} and {} share several seams", label(s), label(m))
        });
    };
    let side = |side: &ShapePortSide, panel: PanelId| -> Result<Value, String> {
        let patch = chart(state, side.boundary.domain)?;
        let pieces = edges(patch)
            .filter(|(_, _, e)| e.piece.curve == side.boundary.piece.curve)
            .count();
        let mut boundary = json!({"panel": panel, "curve": side.boundary.piece.curve});
        if pieces > 1 {
            boundary["piece"] = json!(side.boundary.piece.piece);
        }
        Ok(boundary)
    };
    Ok(json!({"stationary": side(a, stationary)?, "moving": side(b, moving)?}))
}

#[cfg(test)]
#[path = "pick_tests.rs"]
mod tests;
