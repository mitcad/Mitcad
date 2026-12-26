// SPDX-License-Identifier: MIT
//! Mirror's symmetries, each point held once (mitcad#3491, GitHub
//! mitcad/Mitcad#1180).
//!
//! Mirror ties each copy of a line, circle or arc to its original. A
//! Symmetry of two curves holds all their points: a line's ends, a
//! circle's centre and radius, an arc's centre, one end, and the other
//! end's direction (the arc's own equation puts that end on its circle).
//! Where mirrored curves share a point, as a slot's sides and end arcs do,
//! a Symmetry of each curve holds that point twice and the solve reports
//! the repeat as redundant. [`hold`] chooses the constraints so that each
//! point of the copies is held once, the sketch's own solve deciding:
//!
//! - Each candidate is added and the sketch solved; it stays when the
//!   sketch's degrees of freedom go down by as many equations as it has
//!   and nothing more is redundant, else it goes again. So nothing stays
//!   that repeats another, by the very analysis that warns of repeats.
//! - Arcs and circles first, then lines, each in the order picked: the
//!   Symmetry of the whole curves (an arc's also written the other way
//!   round, the copy first, which holds the other end in full); then an
//!   arc's Symmetry of its ends alone (`centres: false`, for an arc whose
//!   centre the copy of another arc holds: an exact offset's arc shares
//!   its source's centre), the Symmetries of its points and the Equal of
//!   an arc's or a circle's radius. Arcs come before lines: a line held
//!   first would pin both ends of such an arc, and the end its Symmetry
//!   holds by direction would then repeat.
//! - The search stops when the sketch has the freedom it had before the
//!   copies (the copies keep none of their own). What is still free after
//!   it takes, in the same order, what takes freedom away at all (an arc
//!   that needs one equation no constraint holds by itself keeps a
//!   repeat), so that the copies always follow their originals.
//! - A point on the mirror line is its own copy: it is held on the line by
//!   a Coincident, once, unless it is already (an end of the line, a
//!   Coincident or a Midpoint on it, or the rest of the sketch: Mirror
//!   leaves out one the solve finds redundant).
//!
//! Sketches saved before keep what Mirror wrote then: a Symmetry of every
//! mirrored curve. [`repeats_warning`] tells a sketch whose mirror repeats
//! a point's symmetry, and [`hold_once`] rewrites those symmetries as
//! [`hold`] chooses them (Auto Fix, `core/model-commands/src/document/auto_fix.rs`).

use std::collections::{BTreeMap, BTreeSet};

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist, sub, unit};
use crate::ids::EntityUid;
use crate::solve::{SketchStatus, SolverItem};
use crate::{Constraint, ConstraintKind, ConstraintUid, EntityIndex, EntityKind, Ref};

/// The start of the warning of a sketch whose mirror holds points twice,
/// which Auto Fix fixes ([`repeats_warning`]).
pub const REPEATS_WARNING: &str = "A mirror's symmetries hold some points twice";

/// A sketch [`hold`] adds constraints to and solves.
pub trait Trial {
    fn def(&self) -> &SketchDef;
    fn def_mut(&mut self) -> &mut SketchDef;
    /// The degrees of freedom and the number of redundant items of the
    /// sketch's solve; None when it does not solve or conflicts.
    fn freedom(&self) -> Option<(usize, usize)>;
}

impl Trial for SketchEdit<'_> {
    fn def(&self) -> &SketchDef {
        &self.def
    }

    fn def_mut(&mut self) -> &mut SketchDef {
        &mut self.def
    }

    fn freedom(&self) -> Option<(usize, usize)> {
        self.solved()
            .ok()
            .filter(|s| s.status.conflicts.is_empty())
            .map(|s| (s.status.dof, s.status.redundant.len()))
    }
}

/// A definition solved with the values `value` gives (Auto Fix's).
pub struct DefTrial<'a> {
    pub def: SketchDef,
    pub freedom: &'a dyn Fn(&SketchDef) -> Option<(usize, usize)>,
}

impl Trial for DefTrial<'_> {
    fn def(&self) -> &SketchDef {
        &self.def
    }

    fn def_mut(&mut self) -> &mut SketchDef {
        &mut self.def
    }

    fn freedom(&self) -> Option<(usize, usize)> {
        (self.freedom)(&self.def)
    }
}

/// One constraint [`hold`] may write.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Piece {
    /// The Symmetry of the original curve and its copy; `turned` with the
    /// copy first (an arc's: it holds the copy's end in full).
    Curves {
        original: EntityUid,
        copy: EntityUid,
        turned: bool,
        /// False: two arcs' ends only, their centres held by another
        /// constraint (mitcad#3491).
        centres: bool,
    },
    /// The Symmetry of a point and its copy.
    Points {
        original: EntityUid,
        copy: EntityUid,
    },
    /// The Equal of an arc's or a circle's radius.
    Radius {
        original: EntityUid,
        copy: EntityUid,
    },
}

impl Piece {
    fn kind(self, axis: EntityUid) -> ConstraintKind {
        match self {
            Self::Curves {
                original,
                copy,
                turned,
                centres,
            } => {
                let (a, b) = if turned {
                    (copy, original)
                } else {
                    (original, copy)
                };
                ConstraintKind::Symmetric {
                    a: Ref::Curve(a),
                    b: Ref::Curve(b),
                    axis: Ref::Curve(axis),
                    radii: true,
                    centres,
                }
            }
            Self::Points { original, copy } => ConstraintKind::Symmetric {
                a: Ref::Point(original),
                b: Ref::Point(copy),
                axis: Ref::Curve(axis),
                radii: true,
                centres: true,
            },
            Self::Radius { original, copy } => ConstraintKind::Equal {
                a: original,
                b: copy,
            },
        }
    }

    /// How many equations it puts on the copies: a whole line's 4, a
    /// circle's 3, an arc's 5; an arc's ends alone 3; a point 2; a radius
    /// 1.
    fn equations(self, m: &Mirrored) -> usize {
        match self {
            Self::Curves { centres: false, .. } => 3,
            Self::Curves { .. } => match m.kind {
                EntityKind::Line { .. } => 4,
                EntityKind::Circle { .. } => 3,
                _ => 5,
            },
            Self::Points { .. } => 2,
            Self::Radius { .. } => 1,
        }
    }
}

/// A mirrored line, circle or arc.
#[derive(Debug, Clone)]
struct Mirrored {
    original: EntityUid,
    copy: EntityUid,
    /// The original's kind.
    kind: EntityKind,
    /// Each of the original's points with its copy (itself on the mirror
    /// line).
    points: Vec<(EntityUid, EntityUid)>,
}

impl Mirrored {
    fn round(&self) -> bool {
        matches!(
            self.kind,
            EntityKind::Circle { .. } | EntityKind::Arc { .. }
        )
    }

    fn touches_axis(&self) -> bool {
        self.points.iter().any(|(p, q)| p == q)
    }

    /// The Symmetries of the whole curves (an arc's either way round); none
    /// for a curve that touches the mirror line.
    fn whole(&self) -> Vec<Piece> {
        if self.touches_axis() {
            return Vec::new();
        }
        let turns: &[bool] = if matches!(self.kind, EntityKind::Arc { .. }) {
            &[false, true]
        } else {
            &[false]
        };
        turns
            .iter()
            .map(|&turned| Piece::Curves {
                original: self.original,
                copy: self.copy,
                turned,
                centres: true,
            })
            .collect()
    }

    /// What holds parts of it: an arc's Symmetry of its ends alone (either
    /// way round, its ends off the mirror line; a centre on it is no
    /// matter, as this holds no centre), its points' Symmetries (those off
    /// the mirror line), then its radius's Equal.
    fn parts(&self) -> Vec<Piece> {
        let mut out: Vec<Piece> = Vec::new();
        let ends_off = self.points.iter().skip(1).all(|(p, q)| p != q);
        if matches!(self.kind, EntityKind::Arc { .. }) && ends_off {
            for turned in [false, true] {
                out.push(Piece::Curves {
                    original: self.original,
                    copy: self.copy,
                    turned,
                    centres: false,
                });
            }
        }
        for (p, q) in &self.points {
            let piece = Piece::Points {
                original: *p,
                copy: *q,
            };
            if p != q && !out.contains(&piece) {
                out.push(piece);
            }
        }
        if self.round() {
            out.push(Piece::Radius {
                original: self.original,
                copy: self.copy,
            });
        }
        out
    }
}

/// The mirror line's ends.
fn axis_ends(def: &SketchDef, axis: EntityUid) -> Result<(P2, P2), String> {
    let at = |p: EntityUid| match def.entity(p).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => Ok(*at),
        _ => Err(format!("point {} does not exist", p.0)),
    };
    match def.entity(axis).map(|e| &e.kind) {
        Some(EntityKind::Line { start, end, .. }) => Ok((at(*start)?, at(*end)?)),
        _ => Err(crate::said(
            "the mirror line is not a line",
            format!("the mirror line c{} is not a line", axis.0),
        )),
    }
}

/// The mirrored curves of `curves` (each original with its copy), with
/// their points paired by `points` (each original point with its copy,
/// itself on the mirror line).
fn mirrored(
    def: &SketchDef,
    curves: &[(EntityUid, EntityUid)],
    points: &BTreeMap<EntityUid, EntityUid>,
) -> Result<Vec<Mirrored>, String> {
    curves
        .iter()
        .map(|(original, copy)| {
            let kind = def
                .entity(*original)
                .map(|e| e.kind.clone())
                .ok_or_else(|| format!("entity {} does not exist", original.0))?;
            let pairs = kind
                .points()
                .into_iter()
                .map(|p| {
                    points
                        .get(&p)
                        .map(|q| (p, *q))
                        .ok_or_else(|| format!("point {} has no copy", p.0))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(Mirrored {
                original: *original,
                copy: *copy,
                kind,
                points: pairs,
            })
        })
        .collect()
}

/// Whether `p` is held on the line `axis` already: an end of it, or a
/// Coincident or a Midpoint on it.
fn on_axis(def: &SketchDef, p: EntityUid, axis: EntityUid) -> bool {
    let end = matches!(
        def.entity(axis).map(|e| &e.kind),
        Some(EntityKind::Line { start, end, .. }) if *start == p || *end == p
    );
    end || def.constraints.iter().any(|c| {
        c.active
            && match &c.kind {
                ConstraintKind::Coincident { point, entity } => {
                    *point == Ref::Point(p) && *entity == Ref::Curve(axis)
                }
                ConstraintKind::Midpoint { point, curve } => *point == p && *curve == axis,
                _ => false,
            }
    })
}

/// The Coincidents that hold the points of `curves` on the mirror line
/// `axis` (each a point of the original and of its copy, `keep`), each
/// once, but for those already held there ([`on_axis`]).
pub fn on_line(
    def: &SketchDef,
    curves: &[EntityUid],
    keep: &BTreeSet<EntityUid>,
    axis: EntityUid,
) -> Vec<ConstraintKind> {
    let mut kept: Vec<EntityUid> = Vec::new();
    for c in curves {
        for p in def.entity(*c).map(|e| e.kind.points()).unwrap_or_default() {
            if keep.contains(&p) && !kept.contains(&p) {
                kept.push(p);
            }
        }
    }
    kept.into_iter()
        .filter(|p| !on_axis(def, *p, axis))
        .map(|p| ConstraintKind::Coincident {
            point: Ref::Point(p),
            entity: Ref::Curve(axis),
        })
        .collect()
}

/// The ids [`hold`] gives the constraints it adds until they are numbered
/// as the sketch numbers them: counting down from the largest.
fn trial_id(n: usize) -> ConstraintUid {
    ConstraintUid(u32::MAX - n as u32)
}

/// Whether `id` is one [`hold`] gave.
pub fn is_trial_id(id: ConstraintUid) -> bool {
    id.0 > u32::MAX - 1_000_000
}

/// The search's state: the sketch's freedom and redundant items now.
struct Search {
    dof: usize,
    redundant: usize,
    target: usize,
    axis: EntityUid,
    added: usize,
}

impl Search {
    /// Adds `piece` and solves; it stays when the freedom goes down by its
    /// equations and nothing more is redundant (`exact`), or at all.
    fn try_piece(
        &mut self,
        trial: &mut dyn Trial,
        piece: Piece,
        m: &Mirrored,
        exact: bool,
    ) -> bool {
        if self.dof <= self.target {
            return false;
        }
        let id = trial_id(self.added);
        trial
            .def_mut()
            .constraints
            .push(Constraint::new(id, piece.kind(self.axis)));
        let keep = trial.freedom().filter(|(dof, redundant)| {
            if exact {
                *dof + piece.equations(m) == self.dof && *redundant == self.redundant
            } else {
                *dof < self.dof
            }
        });
        match keep {
            Some((dof, redundant)) => {
                self.dof = dof;
                self.redundant = redundant;
                self.added += 1;
                true
            }
            None => {
                trial.def_mut().constraints.pop();
                false
            }
        }
    }
}

/// Ties the copies of mirrored lines, circles and arcs to their originals
/// about the line `axis`, each point held once (see the module docs), by
/// adding constraints to `trial` and solving it. `curves` are the
/// originals with their copies in the order they were picked; `points`
/// each original point with its copy (a point on the mirror line with
/// itself); `target` the sketch's degrees of freedom with the copies held
/// whole (its freedom before them). The constraints added are the last
/// ones of the definition, with ids of [`is_trial_id`] for the caller to
/// number; returns how many. An error when the sketch does not solve.
pub fn hold(
    trial: &mut dyn Trial,
    curves: &[(EntityUid, EntityUid)],
    points: &BTreeMap<EntityUid, EntityUid>,
    axis: EntityUid,
    target: usize,
) -> Result<usize, String> {
    axis_ends(trial.def(), axis)?;
    let all = mirrored(trial.def(), curves, points)?;
    let (dof, redundant) = trial
        .freedom()
        .ok_or_else(|| "the sketch does not solve".to_owned())?;
    let mut search = Search {
        dof,
        redundant,
        target,
        axis,
        added: 0,
    };
    // Arcs and circles, whole and then by their parts, before lines.
    let round: Vec<&Mirrored> = all.iter().filter(|m| m.round()).collect();
    let straight: Vec<&Mirrored> = all.iter().filter(|m| !m.round()).collect();
    for group in [&round, &straight] {
        for m in group.iter() {
            if search.dof <= search.target {
                break;
            }
            if m.whole()
                .into_iter()
                .any(|piece| search.try_piece(trial, piece, m, true))
            {
                continue;
            }
            for piece in m.parts() {
                let ends = matches!(piece, Piece::Curves { .. });
                if search.try_piece(trial, piece, m, true) && ends {
                    break;
                }
            }
        }
    }
    // What is still free takes what takes freedom away at all.
    for m in round.iter().chain(&straight) {
        if search.dof <= search.target {
            break;
        }
        for piece in m.whole().into_iter().chain(m.parts()) {
            search.try_piece(trial, piece, m, false);
        }
    }
    Ok(search.added)
}

// Sketches saved before mitcad#3491.

/// What Mirror wrote about one line before mitcad#3491: a Symmetry of
/// every mirrored line, circle and arc.
#[derive(Debug, Clone)]
struct Group {
    axis: EntityUid,
    constraints: Vec<ConstraintUid>,
    /// Each original curve with its copy, in the constraints' order.
    curves: Vec<(EntityUid, EntityUid)>,
    /// Each original point with its copy (itself on the line).
    points: BTreeMap<EntityUid, EntityUid>,
}

/// The pairs of points of `a` and its mirror image `b`, matched by where
/// they are (`reflect` the mirror): None when `b` is not `a` mirrored.
fn matched(
    a: &EntityKind,
    b: &EntityKind,
    at: &dyn Fn(EntityUid) -> Option<P2>,
    reflect: &dyn Fn(P2) -> P2,
    tolerance: f64,
) -> Option<Vec<(EntityUid, EntityUid)>> {
    let near = |p: EntityUid, q: EntityUid| -> Option<bool> {
        Some(dist(reflect(at(p)?), at(q)?) <= tolerance)
    };
    match (a, b) {
        (
            EntityKind::Line { start, end, .. },
            EntityKind::Line {
                start: s2, end: e2, ..
            },
        ) => {
            if near(*start, *s2)? && near(*end, *e2)? {
                Some(vec![(*start, *s2), (*end, *e2)])
            } else if near(*start, *e2)? && near(*end, *s2)? {
                Some(vec![(*start, *e2), (*end, *s2)])
            } else {
                None
            }
        }
        (
            EntityKind::Circle { center, radius, .. },
            EntityKind::Circle {
                center: c2,
                radius: r2,
                ..
            },
        ) => {
            (near(*center, *c2)? && (radius - r2).abs() <= tolerance).then(|| vec![(*center, *c2)])
        }
        // A mirror turns an arc round: the start's image is the copy's end.
        (
            EntityKind::Arc { center, start, end },
            EntityKind::Arc {
                center: c2,
                start: s2,
                end: e2,
            },
        ) => (near(*center, *c2)? && near(*start, *e2)? && near(*end, *s2)?)
            .then(|| vec![(*center, *c2), (*start, *e2), (*end, *s2)]),
        _ => None,
    }
}

/// The entities other parts of the sketch own or hold: fixed, projected,
/// an offset's, a pattern's, a block's or an equation's.
fn owned(def: &SketchDef) -> BTreeSet<EntityUid> {
    let mut out: BTreeSet<EntityUid> = def
        .entities
        .iter()
        .filter(|e| e.fixed || e.reference)
        .map(|e| e.id)
        .collect();
    for o in &def.offsets {
        out.extend(o.curves.iter().chain(&o.results));
    }
    for p in &def.patterns {
        out.extend(p.entities.iter().map(|r| r.uid()));
    }
    if !def.blocks.is_empty() {
        let index = EntityIndex::new(&def.entities);
        for b in &def.blocks {
            out.extend(b.members(&index));
        }
    }
    out.extend(def.equations.iter().map(|e| e.curve));
    out
}

/// The groups of Symmetries Mirror wrote before mitcad#3491, one per
/// mirror line: Symmetries of two lines, circles or arcs, the second the
/// first mirrored, whose copies nothing else holds (no constraint or
/// dimension names a copy, but as the original of another Symmetry, and
/// no offset, pattern or block has it). A Symmetry the user added between
/// curves that other constraints hold too is no such group.
fn groups(def: &SketchDef) -> Vec<Group> {
    let at = |p: EntityUid| match def.entity(p).map(|e| &e.kind) {
        Some(EntityKind::Point { at }) => Some(*at),
        _ => None,
    };
    let size = def
        .entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some(at[0].abs().max(at[1].abs())),
            _ => None,
        })
        .fold(1.0, f64::max);
    let tolerance = 1e-6 * size;
    let mut by_axis: BTreeMap<EntityUid, Vec<(ConstraintUid, EntityUid, EntityUid)>> =
        BTreeMap::new();
    for c in &def.constraints {
        if let ConstraintKind::Symmetric {
            a: Ref::Curve(a),
            b: Ref::Curve(b),
            axis: Ref::Curve(axis),
            radii: true,
            centres: true,
        } = c.kind
            && c.active
            && a != b
        {
            by_axis.entry(axis).or_default().push((c.id, a, b));
        }
    }
    let owned = owned(def);
    let mut out = Vec::new();
    'axes: for (axis, found) in by_axis {
        let Ok((a0, a1)) = axis_ends(def, axis) else {
            continue;
        };
        let d = unit(sub(a1, a0));
        let reflect = |p: P2| {
            let v = sub(p, a0);
            let along = 2.0 * (v[0] * d[0] + v[1] * d[1]);
            [a0[0] + along * d[0] - v[0], a0[1] + along * d[1] - v[1]]
        };
        let mut group = Group {
            axis,
            constraints: Vec::new(),
            curves: Vec::new(),
            points: BTreeMap::new(),
        };
        for (k, a, b) in found {
            let (Some(ea), Some(eb)) = (def.entity(a), def.entity(b)) else {
                continue 'axes;
            };
            let Some(pairs) = matched(&ea.kind, &eb.kind, &at, &reflect, tolerance) else {
                continue 'axes;
            };
            for (p, q) in pairs {
                if *group.points.entry(p).or_insert(q) != q {
                    continue 'axes;
                }
            }
            group.constraints.push(k);
            group.curves.push((a, b));
        }
        // The copies: neither an original of the group nor held elsewhere.
        let originals: BTreeSet<EntityUid> = group
            .curves
            .iter()
            .map(|(a, _)| *a)
            .chain(group.points.keys().copied())
            .collect();
        let copies: BTreeSet<EntityUid> = group
            .curves
            .iter()
            .map(|(_, b)| *b)
            .chain(group.points.iter().filter(|(p, q)| p != q).map(|(_, q)| *q))
            .collect();
        if copies
            .iter()
            .any(|q| originals.contains(q) || owned.contains(q))
        {
            continue;
        }
        let ours: BTreeSet<ConstraintUid> = group.constraints.iter().copied().collect();
        let elsewhere = def.constraints.iter().any(|c| {
            !ours.contains(&c.id)
                && c.kind.refs().iter().any(|r| {
                    copies.contains(&r.uid())
                        && !matches!(c.kind, ConstraintKind::Symmetric { a, .. } if a == *r)
                })
        }) || def
            .dimensions
            .iter()
            .any(|d| d.kind.refs().iter().any(|r| copies.contains(&r.uid())));
        if !elsewhere {
            out.push(group);
        }
    }
    out
}

/// The constraint ids of a solve's redundant items.
fn redundant_ids(status: &SketchStatus) -> BTreeSet<ConstraintUid> {
    status
        .redundant
        .iter()
        .filter_map(|item| match item {
            SolverItem::Constraint(k) => Some(*k),
            SolverItem::Fixed(_) => None,
        })
        .collect()
}

/// The warning of a sketch saved before mitcad#3491 whose Mirror wrote
/// Symmetries that hold some points twice (`status` its solve): how many
/// of them the solve finds redundant. Auto Fix rewrites them
/// ([`hold_once`]). None when there are none.
pub fn repeats_warning(def: &SketchDef, status: &SketchStatus) -> Option<String> {
    let redundant = redundant_ids(status);
    let symmetric = def
        .constraints
        .iter()
        .any(|c| redundant.contains(&c.id) && matches!(c.kind, ConstraintKind::Symmetric { .. }));
    if !symmetric {
        return None;
    }
    let count = groups(def)
        .iter()
        .flat_map(|g| &g.constraints)
        .filter(|k| redundant.contains(k))
        .count();
    let plural_count = count;
    match count {
        0 => None,
        1 => Some(
            "A mirror's symmetries hold some points twice: 1 constraint follows from the others"
                .to_owned(),
        ),
        _ => Some(format!(
            "A mirror's symmetries hold some points twice: {plural_count} constraints follow \
             from the others"
        )),
    }
}

/// The sketch with the Symmetries Mirror wrote before mitcad#3491
/// rewritten so that each point is held once, as [`hold`] chooses them
/// (Auto Fix), `freedom` solving a definition with the document's values
/// (degrees of freedom and redundant items; None when it does not solve or
/// conflicts). Each group of such Symmetries goes and its copies are held
/// again until the sketch has the freedom it had; a constraint the same as
/// one that went takes its id, the others come after the sketch's own. The
/// whole is taken only with the same freedom and fewer redundant items.
/// None when there is nothing to rewrite or it would change that.
pub fn hold_once(
    def: &SketchDef,
    freedom: &dyn Fn(&SketchDef) -> Option<(usize, usize)>,
) -> Option<SketchDef> {
    let found = groups(def);
    if found.is_empty() {
        return None;
    }
    let (dof, redundant) = freedom(def)?;
    if redundant == 0 {
        return None;
    }
    let mut trial = DefTrial {
        def: def.clone(),
        freedom,
    };
    for group in found {
        let ours: BTreeSet<ConstraintUid> = group.constraints.iter().copied().collect();
        let mut gone: Vec<Constraint> = Vec::new();
        trial.def.constraints.retain(|c| {
            if ours.contains(&c.id) {
                gone.push(c.clone());
                false
            } else {
                true
            }
        });
        let added = hold(&mut trial, &group.curves, &group.points, group.axis, dof).ok()?;
        // The constraints added: one the same as one that went takes its
        // id, the others the sketch's next.
        let first = trial.def.constraints.len() - added;
        for i in first..trial.def.constraints.len() {
            let kind = trial.def.constraints[i].kind.clone();
            let id = match gone.iter().position(|c| c.kind == kind) {
                Some(k) => gone.remove(k).id,
                None => {
                    let used = trial
                        .def
                        .constraints
                        .iter()
                        .filter(|c| !is_trial_id(c.id))
                        .map(|c| c.id.0)
                        .chain(trial.def.dimensions.iter().map(|d| d.id.0))
                        .chain(trial.def.patterns.iter().map(|p| p.id.0))
                        .chain(trial.def.offsets.iter().map(|o| o.id.0))
                        .chain(trial.def.blocks.iter().map(|b| b.id.0))
                        .chain(gone.iter().map(|c| c.id.0))
                        .max()
                        .unwrap_or(0);
                    ConstraintUid(used + 1)
                }
            };
            trial.def.constraints[i].id = id;
        }
    }
    let (now, repeats) = trial.freedom()?;
    (now == dof && repeats < redundant).then_some(trial.def)
}
