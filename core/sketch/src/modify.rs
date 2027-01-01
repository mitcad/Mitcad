// SPDX-License-Identifier: MIT
//! Modifying a sketch (the sketch's Modify menu and the constraint and
//! dimension edits): delete, construction and fixed flags, dimension values,
//! drag, move and copy, trim and extend, fillet and chamfer, offset, mirror
//! and sketch patterns. Like the drawing tools, they make entities and
//! constraints.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, TAU};

use super::edit::DRIVEN_SUFFIX;
use super::edit::{PointInput, SketchEdit, resolve_dimension_value};
use super::fillet::{Leg, fillet_at, is_corner};
use super::geometry::{Curve2, P2, add, cross, dist, dot, norm, perp, scale, sub, unit};
use super::intersect::intersections;
use super::solve::{Goal, Solved, circle_cap, measure_in};
use super::{
    Constraint, ConstraintKind, ConstraintUid, DimensionKind, Entity, EntityIndex, EntityKind, Ref,
    SpacingMode, TangentSide,
};
use crate::expr::ParamKind;
use crate::ids::EntityUid;
use crate::known_solve::{KnownSolve, solve_reading};
use crate::values::ValueInput;
use mitcad_model_base::tolerance::Tolerance;

// Break and Split at Point (mitcad#2108).
mod breaks;
pub use breaks::{BreakAt, BreakMode, BreakOutcome};

// Extend to Meet (mitcad#2178).
mod meet;
pub use meet::{MeetEnd, MeetResult, Met, NoMeet, meet_results};

// Sketch Chamfer at several corners at once (mitcad#3942).
mod chamfers;

/// Something of a sketch a command names: `p3`, `c4`, `t5` or `k6`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Entity(Ref),
    Text(EntityUid),
    Constraint(ConstraintUid),
}

impl std::str::FromStr for Item {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if let Ok(r) = text.parse::<Ref>() {
            return Ok(Self::Entity(r));
        }
        if let Ok(k) = text.parse::<ConstraintUid>() {
            return Ok(Self::Constraint(k));
        }
        if let Some(n) = mitcad_model_base::internal::ids::parse_number(text, "t") {
            return Ok(Self::Text(EntityUid(n)));
        }
        Err(format!(
            "“{text}” is not a point, curve, text, constraint or dimension (p3, c4, t5, k6)"
        ))
    }
}

/// An affine map of the plane: `p -> m p + t`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Map2 {
    pub m: [[f64; 2]; 2],
    pub t: P2,
}

impl Map2 {
    pub fn translation(by: P2) -> Self {
        Self {
            m: [[1.0, 0.0], [0.0, 1.0]],
            t: by,
        }
    }

    pub fn rotation(center: P2, angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        let m = [[c, -s], [s, c]];
        let rotated = [c * center[0] - s * center[1], s * center[0] + c * center[1]];
        Self {
            m,
            t: sub(center, rotated),
        }
    }

    /// The mirror about the line through `a` and `b`.
    pub fn mirror(a: P2, b: P2) -> Self {
        let d = unit(sub(b, a));
        let m = [
            [d[0] * d[0] - d[1] * d[1], 2.0 * d[0] * d[1]],
            [2.0 * d[0] * d[1], d[1] * d[1] - d[0] * d[0]],
        ];
        let ma = [
            m[0][0] * a[0] + m[0][1] * a[1],
            m[1][0] * a[0] + m[1][1] * a[1],
        ];
        Self { m, t: sub(a, ma) }
    }

    pub fn apply(&self, p: P2) -> P2 {
        [
            self.m[0][0] * p[0] + self.m[0][1] * p[1] + self.t[0],
            self.m[1][0] * p[0] + self.m[1][1] * p[1] + self.t[1],
        ]
    }

    /// A map that scales by `factor` about `center` (Sketch Scale's Create
    /// Copy, mitcad#2109).
    pub fn scaling(center: P2, factor: f64) -> Self {
        Self {
            m: [[factor, 0.0], [0.0, factor]],
            t: [center[0] * (1.0 - factor), center[1] * (1.0 - factor)],
        }
    }

    /// Whether the map keeps every direction: a translation, or a scale by
    /// a positive factor.
    pub fn keeps_directions(&self) -> bool {
        self.m[0][1] == 0.0
            && self.m[1][0] == 0.0
            && self.m[0][0] == self.m[1][1]
            && self.m[0][0] > 0.0
    }

    fn reverses(&self) -> bool {
        self.m[0][0] * self.m[1][1] - self.m[0][1] * self.m[1][0] < 0.0
    }

    /// The angle a turning map turns by (mitcad#1563), counter-clockwise;
    /// None for a translation or a mirror.
    pub(crate) fn turn(&self) -> Option<f64> {
        let identity = (self.m[0][0] - 1.0).abs() <= 1e-12
            && self.m[0][1].abs() <= 1e-12
            && self.m[1][0].abs() <= 1e-12
            && (self.m[1][1] - 1.0).abs() <= 1e-12;
        (!identity && !self.reverses()).then(|| self.m[1][0].atan2(self.m[0][0]))
    }
}

/// The offset by which every point of `pairs` (each where it was and where
/// it is now) moved, within `tolerance` (mitcad#2580); None where they
/// moved apart, or did not move.
fn common_offset(pairs: &[(P2, P2)], tolerance: f64) -> Option<P2> {
    if pairs.is_empty() {
        return None;
    }
    let total = pairs
        .iter()
        .fold([0.0, 0.0], |sum, (was, now)| add(sum, sub(*now, *was)));
    let by = scale(total, 1.0 / pairs.len() as f64);
    (norm(by) > tolerance
        && pairs
            .iter()
            .all(|(was, now)| dist(sub(*now, *was), by) <= tolerance))
    .then_some(by)
}

/// The rigid motion (a turn and an offset) that took every point of
/// `pairs` (each where it was and where it is now) to where it is, within
/// `tolerance`, in a Move that turns by `turn` (mitcad#2586); None where
/// the points changed their places among themselves, or did not move.
/// Points all in one place show no angle of their own: if they are among
/// those the Move moved (`selected`) and went where the turn puts them,
/// they turned with it, else they moved by their offset.
fn rigid_motion(pairs: &[(P2, P2)], turn: &Map2, selected: bool, tolerance: f64) -> Option<Map2> {
    if pairs.is_empty() {
        return None;
    }
    let n = pairs.len() as f64;
    let mean = |pick: fn(&(P2, P2)) -> P2| {
        scale(
            pairs.iter().fold([0.0, 0.0], |sum, p| add(sum, pick(p))),
            1.0 / n,
        )
    };
    let (was, now) = (mean(|p| p.0), mean(|p| p.1));
    let spread = pairs.iter().map(|(a, _)| dist(*a, was)).fold(0.0, f64::max);
    let motion = if spread > tolerance {
        // The angle that turns the points about their middle onto where
        // they are about theirs (a least-squares fit; checked below).
        let (mut s, mut c) = (0.0, 0.0);
        for (a, b) in pairs {
            let (u, v) = (sub(*a, was), sub(*b, now));
            s += cross(u, v);
            c += dot(u, v);
        }
        let turned = Map2::rotation([0.0, 0.0], s.atan2(c));
        Map2 {
            m: turned.m,
            t: sub(now, turned.apply(was)),
        }
    } else if selected
        && pairs
            .iter()
            .all(|(a, b)| dist(turn.apply(*a), *b) <= tolerance)
    {
        return Some(*turn);
    } else {
        Map2::translation(sub(now, was))
    };
    let moved = pairs.iter().any(|(a, b)| dist(*a, *b) > tolerance);
    (moved
        && pairs
            .iter()
            .all(|(a, b)| dist(motion.apply(*a), *b) <= tolerance))
    .then_some(motion)
}

/// An ellipse's axes where it is now (mitcad#3899): its centre, the unit
/// direction of its major axis `u` and the one a quarter turn from it `n`,
/// and the radius along each.
#[derive(Debug, Clone, Copy)]
struct EllipseFrame {
    center: P2,
    u: P2,
    n: P2,
    major: f64,
    minor: f64,
}

impl EllipseFrame {
    /// Its point at ellipse parameter `t`.
    fn point(&self, t: f64) -> P2 {
        add(
            self.center,
            add(
                scale(self.u, self.major * t.cos()),
                scale(self.n, self.minor * t.sin()),
            ),
        )
    }
}

/// What a drag pulls on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragTarget {
    /// A point to a position.
    Point(EntityUid, P2),
    /// A curve's points by an offset.
    By(EntityUid, P2),
    /// A circle's radius.
    Radius(EntityUid, f64),
    /// A curve grabbed at a point of it (`from`) toward a position (`to`,
    /// mitcad#3899): its points by the offset, as [`DragTarget::By`]. An
    /// ellipse or an elliptical arc dragged alone then takes what its
    /// held points leave with its radii, so its grabbed point follows the
    /// pointer as far as the constraints allow.
    Grab(EntityUid, P2, P2),
}

impl SketchEdit<'_> {
    fn entity(&self, id: EntityUid) -> Result<&Entity, String> {
        self.def
            .entity(id)
            .ok_or_else(|| format!("entity {} does not exist", id.0))
    }

    /// The curves that use a point.
    fn users(&self, point: EntityUid) -> Vec<EntityUid> {
        self.def
            .entities
            .iter()
            .filter(|e| e.kind.points().contains(&point))
            .map(|e| e.id)
            .collect()
    }

    /// A point a projection made for itself, not as a point of its own
    /// curves (mitcad#4128): a vertex projected, or where the sketch's plane
    /// crosses an edge. Curves joined to it later (another pick's section
    /// through that point) do not take it when they are deleted; deleting
    /// it by name still does.
    fn projected_on_its_own(&self, point: EntityUid) -> bool {
        self.def
            .projections
            .iter()
            .chain(&self.def.unlinked_projections)
            .any(|p| {
                p.entities.iter().any(|r| r.is_point() && r.uid() == point)
                    && !p.entities.iter().any(|r| {
                        !r.is_point()
                            && self
                                .def
                                .entity(r.uid())
                                .is_some_and(|e| e.kind.points().contains(&point))
                    })
            })
    }

    // Deleting.

    /// Deletes entities, texts, constraints and dimensions. A deleted point
    /// takes the curves that use it; a deleted curve takes its points no
    /// other curve uses, except a point a projection made for itself
    /// (`projected_on_its_own`, mitcad#4128); constraints and dimensions on deleted entities go
    /// too. A pattern's copy deleted leaves its instance out of the
    /// pattern, the rest of that instance plain sketch geometry
    /// ([`SketchEdit::skip_deleted_copies`], mitcad#2007). A deleted
    /// projected point that a curve of the sketch's own still uses becomes
    /// an ordinary point of that curve instead (mitcad#3182,
    /// [`SketchEdit::projected_points_kept`]). All of a derived offset's
    /// curves picked go with its record; a part of them alone is refused
    /// ([`SketchEdit::whole_derived`], mitcad#4525).
    pub fn remove(&mut self, items: &[Item]) -> Result<(), String> {
        let mut entities = BTreeSet::new();
        let mut texts = BTreeSet::new();
        let mut constraints = BTreeSet::new();
        // A derived offset's result goes whole, all of its curves picked,
        // with its record; a part of it alone is refused (mitcad#361,
        // mitcad#4525).
        let picked: BTreeSet<EntityUid> = items
            .iter()
            .filter_map(|item| match item {
                Item::Entity(r) => Some(r.uid()),
                _ => None,
            })
            .collect();
        let whole = self.whole_derived(&picked)?;
        for item in items {
            match item {
                Item::Entity(r) => {
                    let e = self.entity(r.uid())?;
                    if e.is_point() != r.is_point() {
                        return Err(r.wrong_kind());
                    }
                    // A point of the whole result goes with its curves, unless
                    // a curve outside the result still uses it (below).
                    if !whole.points.contains(&r.uid()) {
                        entities.insert(r.uid());
                    }
                }
                Item::Text(t) => {
                    if !self.def.texts.iter().any(|x| x.id == *t) {
                        return Err(format!("text t{} does not exist", t.0));
                    }
                    texts.insert(*t);
                }
                Item::Constraint(k) => {
                    // A block instance by its id goes whole (mitcad#2110).
                    if let Some(b) = self.def.blocks.iter().find(|b| b.id == *k) {
                        let index = EntityIndex::new(&self.def.entities);
                        entities.extend(b.members(&index));
                        continue;
                    }
                    // An airfoil by its id too (mitcad#6184): the rest of
                    // it goes with its curves (below).
                    if let Some(a) = self.def.airfoils.iter().find(|a| a.id == *k) {
                        entities.extend(a.curves());
                        continue;
                    }
                    let exists = self.def.constraints.iter().any(|c| c.id == *k)
                        || self.def.dimensions.iter().any(|d| d.id == *k)
                        || self.def.patterns.iter().any(|p| p.id == *k)
                        || self.def.offsets.iter().any(|o| o.id == *k);
                    if !exists {
                        return Err(format!("{k} does not exist"));
                    }
                    constraints.insert(*k);
                }
            }
        }
        // The whole result's curves, corners and helpers (mitcad#4525).
        entities.extend(whole.curves.iter().copied());
        // A block instance goes whole (mitcad#2110).
        self.whole_instances(&mut entities);
        // So does an airfoil (mitcad#6184).
        self.whole_airfoils(&mut entities)?;
        // A deleted projected point that a curve of the sketch's own uses
        // as its end or centre stays as an ordinary point of that curve
        // (mitcad#3182): only its projection goes, with the projected
        // curves on it.
        let unprojected = self.projected_points_kept(&entities);
        for p in &unprojected {
            entities.remove(p);
            for e in &self.def.entities {
                if !e.is_point() && self.projected(e.id) && e.kind.points().contains(p) {
                    entities.insert(e.id);
                }
            }
        }
        // Curves on deleted points, then points only deleted curves used.
        for e in &self.def.entities {
            if e.kind.points().iter().any(|p| entities.contains(p)) {
                entities.insert(e.id);
            }
        }
        let curves: Vec<EntityUid> = entities
            .iter()
            .copied()
            .filter(|id| self.def.entity(*id).is_some_and(|e| !e.is_point()))
            .collect();
        for c in curves {
            let points = self.entity(c)?.kind.points();
            for p in points {
                let still_used = self
                    .users(p)
                    .iter()
                    .any(|u| *u != c && !entities.contains(u));
                if !still_used && !self.projected_on_its_own(p) {
                    entities.insert(p);
                }
            }
        }
        // A deleted offset leaves its curves as plain sketch geometry, no
        // longer tied to the source nor made again from it (mitcad#1755).
        let offsets: Vec<ConstraintUid> = self
            .def
            .offsets
            .iter()
            .map(|o| o.id)
            .filter(|k| constraints.contains(k))
            .collect();
        for k in &offsets {
            self.free_offset(*k)?;
        }
        self.note_freed(&offsets);
        // A pattern's copy deleted leaves its instance out of the pattern,
        // which does not make it again (mitcad#2007).
        self.skip_deleted_copies(&entities);
        self.drop_entities(&entities);
        // The derived offsets deleted whole go with their records, which
        // would otherwise make their curves again (mitcad#4525).
        self.drop_constraints(&whole.offsets);
        self.unproject_points(&unprojected);
        self.drop_texts(&texts);
        // A mirrored conic whose symmetry goes has a Rho of its own again
        // (mitcad#6468).
        self.unlink_conics(&constraints);
        self.drop_constraints(&constraints);
        Ok(())
    }

    /// Removes texts with the links of what they follow: their text
    /// parameters (mitcad#664) and their numbers' (mitcad#4328).
    pub(crate) fn drop_texts(&mut self, texts: &BTreeSet<EntityUid>) {
        self.def.texts.retain(|t| !texts.contains(&t.id));
        self.def.text_values.retain(|v| !texts.contains(&v.text));
        self.def.text_numbers.retain(|n| !texts.contains(&n.text));
        for t in texts {
            self.report.removed.push(format!("t{}", t.0));
        }
    }

    /// Removes entities and everything that refers to them: constraints,
    /// dimensions, projections, the copies patterns made of them and the
    /// curves on removed points.
    pub(crate) fn drop_entities(&mut self, entities: &BTreeSet<EntityUid>) {
        if entities.is_empty() {
            return;
        }
        let mut entities = entities.clone();
        loop {
            let before = entities.len();
            for pattern in &self.def.patterns {
                for copy in &pattern.copies {
                    for (original, made) in &copy.entities {
                        if entities.contains(&original.uid()) {
                            entities.insert(made.uid());
                        }
                    }
                }
            }
            for e in &self.def.entities {
                if e.kind.points().iter().any(|p| entities.contains(p)) {
                    entities.insert(e.id);
                }
            }
            // A linked Convert to Curve's spline takes its record and its
            // other splines along; a record that loses a piece is unlinked
            // (mitcad#4153).
            self.forget_in_curve_fits(&mut entities);
            // An airfoil goes whole with its record (mitcad#6184).
            self.forget_in_airfoils(&mut entities);
            if entities.len() == before {
                break;
            }
        }
        let entities = &entities;
        for e in &self.def.entities {
            if entities.contains(&e.id) {
                self.report.removed.push(e.as_ref().to_string());
            }
        }
        self.def.entities.retain(|e| !entities.contains(&e.id));
        // A conic's Rho parameter goes with it (mitcad#2236).
        self.def.conic_rhos.retain(|r| !entities.contains(&r.curve));
        // A mirrored conic without its original keeps the Rho it has
        // (mitcad#6468).
        self.def
            .conic_links
            .retain(|l| !entities.contains(&l.curve) && !entities.contains(&l.of));
        // An equation curve's formulas go with it (mitcad#2237).
        self.def.equations.retain(|q| !entities.contains(&q.curve));
        // Block instances forget them (mitcad#2110).
        self.forget_in_blocks(entities);
        // Equal spacings (mitcad#221) lose the removed anchors; one too
        // short or without its direction goes.
        let spacings = self.spacings_without(entities);
        let on_removed = |refs: Vec<Ref>| refs.iter().any(|r| entities.contains(&r.uid()));
        let constraints: BTreeSet<ConstraintUid> = self
            .def
            .constraints
            .iter()
            .filter(|c| on_removed(c.kind.refs()))
            .map(|c| c.id)
            .chain(spacings)
            .chain(
                self.def
                    .dimensions
                    .iter()
                    .filter(|d| on_removed(d.kind.refs()))
                    .map(|d| d.id),
            )
            .collect();
        self.drop_constraints(&constraints);
        let had_curves: Vec<bool> = self
            .def
            .projections
            .iter()
            .map(|p| p.entities.iter().any(|r| !r.is_point()))
            .collect();
        for projection in &mut self.def.projections {
            projection.entities.retain(|r| !entities.contains(&r.uid()));
            projection.keep_listed_boundaries();
        }
        // A projection left with only points other projections' curves
        // use hands them over (mitcad#3836).
        self.hand_over_shared_points(&had_curves);
        self.def.projections.retain(|p| !p.entities.is_empty());
        // Assembly projections (mitcad#3496) forget them too.
        self.forget_in_assembly_projections(entities);
        // And projections with Projection Link off (mitcad#3836).
        self.forget_in_unlinked_projections(entities);
        // Patterns forget what is gone; one without originals or centre
        // goes, leaving its remaining copies as free geometry.
        let mut gone = BTreeSet::new();
        for pattern in &mut self.def.patterns {
            pattern.entities.retain(|r| !entities.contains(&r.uid()));
            for copy in &mut pattern.copies {
                copy.entities.retain(|original, made| {
                    !entities.contains(&original.uid()) && !entities.contains(&made.uid())
                });
            }
            let centre_gone = matches!(
                pattern.kind,
                super::pattern::PatternKind::Circular { center, .. } if entities.contains(&center)
            );
            if pattern.entities.is_empty() || centre_gone {
                gone.insert(pattern.id);
            }
        }
        // A text whose frame or path is gone stays where it is.
        for t in &mut self.def.texts {
            if t.frame.iter().any(|p| entities.contains(p)) {
                t.frame.clear();
            }
            if t.path.is_some_and(|p| entities.contains(&p.curve)) {
                t.path = None;
            }
        }
        // Offsets forget removed results; one whose sources are gone goes.
        for offset in &mut self.def.offsets {
            offset.results.retain(|r| !entities.contains(r));
            // An open outline (mitcad#1246) stays open: the result before an
            // end that is gone ends it.
            let open: Vec<bool> = offset
                .outlines
                .iter()
                .map(|o| o.last().is_some_and(|r| offset.ends.contains(r)))
                .collect();
            for outline in &mut offset.outlines {
                outline.retain(|r| !entities.contains(r));
            }
            offset.ends = offset
                .outlines
                .iter()
                .zip(&open)
                .filter(|(_, open)| **open)
                .filter_map(|(o, _)| o.last().copied())
                .collect();
            offset.outlines.retain(|o| !o.is_empty());
            offset.helpers.retain(|h| !entities.contains(h));
            if offset.curves.iter().any(|c| entities.contains(c)) || offset.results.is_empty() {
                gone.insert(offset.id);
            }
        }
        self.drop_constraints(&gone);
    }

    pub(crate) fn drop_constraints(&mut self, ids: &BTreeSet<ConstraintUid>) {
        // An equal spacing's dimension goes with it (mitcad#221).
        let mut ids = ids.clone();
        for d in &self.def.dimensions {
            if let DimensionKind::Spacing { constraint } = d.kind
                && ids.contains(&constraint)
            {
                ids.insert(d.id);
            }
        }
        let ids = &ids;
        // What a pattern or an offset made beside an open block stays the
        // sketch's without its record (mitcad#6919).
        let freed = self.def.patterns.iter().any(|p| ids.contains(&p.id))
            || self.def.offsets.iter().any(|o| ids.contains(&o.id));
        if freed {
            self.note_beside();
        }
        for c in &self.def.constraints {
            if ids.contains(&c.id) {
                self.report.removed.push(c.id.to_string());
            }
        }
        for d in &self.def.dimensions {
            if ids.contains(&d.id) {
                self.report.removed.push(d.id.to_string());
            }
        }
        for p in &self.def.patterns {
            if ids.contains(&p.id) {
                self.report.removed.push(p.id.to_string());
            }
        }
        for o in &self.def.offsets {
            if ids.contains(&o.id) {
                self.report.removed.push(o.id.to_string());
            }
        }
        self.def.constraints.retain(|c| !ids.contains(&c.id));
        self.def.dimensions.retain(|d| !ids.contains(&d.id));
        self.def.patterns.retain(|p| !ids.contains(&p.id));
        self.def.offsets.retain(|o| !ids.contains(&o.id));
    }

    // Flags.

    pub fn set_construction(&mut self, curves: &[EntityUid], on: bool) -> Result<(), String> {
        for id in curves {
            self.curve(*id)?;
            // Without one of its curves an airfoil bounds no profile
            // (mitcad#6184).
            self.airfoil_editable(*id)?;
            let e = self.def.entity_mut(*id).expect("checked");
            e.construction = on;
            if let EntityKind::Line { centerline, .. } = &mut e.kind
                && on
            {
                *centerline = false;
            }
        }
        Ok(())
    }

    pub fn set_centerline(&mut self, lines: &[EntityUid], on: bool) -> Result<(), String> {
        for id in lines {
            self.airfoil_editable(*id)?;
            let e = self
                .def
                .entity_mut(*id)
                .ok_or_else(|| format!("line c{} does not exist", id.0))?;
            match &mut e.kind {
                EntityKind::Line { centerline, .. } => *centerline = on,
                other => {
                    return Err(crate::said(
                        not_a_line(other),
                        format!("c{} is not a line", id.0),
                    ));
                }
            }
            if on {
                e.construction = false;
            }
        }
        Ok(())
    }

    pub fn set_fixed(&mut self, entities: &[Ref], on: bool) -> Result<(), String> {
        // An airfoil's values hold it (mitcad#6184).
        self.airfoils_editable(entities)?;
        for r in entities {
            self.entity(r.uid())?;
            self.def.entity_mut(r.uid()).expect("checked").fixed = on;
        }
        Ok(())
    }

    /// Activates or deactivates constraints and dimensions (mitcad#721):
    /// an inactive one stays in the sketch but the solve leaves it out.
    /// `reason` says why one is deactivated (kept with it until it is
    /// activated). Whether the sketch still solves with those activated is
    /// for the command to check. An equal spacing takes its spacing
    /// dimension with it either way, and activating a spacing dimension
    /// activates its equal spacing, since the dimension applies only with
    /// it (mitcad#723); deactivating the dimension alone leaves the equal
    /// spacing. Returns the ids whose state changed.
    pub fn set_active(
        &mut self,
        ids: &[ConstraintUid],
        active: bool,
        reason: Option<&str>,
    ) -> Result<Vec<ConstraintUid>, String> {
        let reason = reason.map(str::trim).filter(|r| !r.is_empty());
        let mut all: Vec<ConstraintUid> = Vec::new();
        for id in ids {
            let spacing = self.def.dimensions.iter().find_map(|d| match d.kind {
                DimensionKind::Spacing { constraint } if d.id == *id && active => Some(constraint),
                _ => None,
            });
            let dimensions = self.def.dimensions.iter().filter_map(|d| match d.kind {
                DimensionKind::Spacing { constraint } if constraint == *id => Some(d.id),
                _ => None,
            });
            for k in spacing.into_iter().chain([*id]).chain(dimensions) {
                if !all.contains(&k) {
                    all.push(k);
                }
            }
        }
        let mut changed = Vec::new();
        for id in &all {
            let (flag, why) = if let Some(c) = self.def.constraints.iter_mut().find(|c| c.id == *id)
            {
                (&mut c.active, &mut c.inactive_reason)
            } else if let Some(d) = self.def.dimensions.iter_mut().find(|d| d.id == *id) {
                (&mut d.active, &mut d.inactive_reason)
            } else {
                return Err(format!("constraint or dimension {id} does not exist"));
            };
            if *flag != active {
                changed.push(*id);
            }
            *flag = active;
            *why = if active {
                None
            } else {
                reason.map(str::to_owned).or_else(|| why.take())
            };
        }
        Ok(changed)
    }

    // Dimensions.

    fn dimension_index(&self, id: ConstraintUid) -> Result<usize, String> {
        self.def
            .dimensions
            .iter()
            .position(|d| d.id == id)
            .ok_or_else(|| format!("dimension {id} does not exist"))
    }

    /// Sets a dimension's value: a number, an expression (its own parameter
    /// takes it) or another parameter's name. A driven dimension becomes
    /// driving.
    ///
    /// A distance dimension of an offset (mitcad#3468,
    /// [`crate::offset_labels`]) shows the offset's distance: its value is
    /// set as Edit Offset sets the distance, so that the offset, every one
    /// of its distance dimensions and a Symmetric pair's other side follow.
    /// So is the value of a derived offset's label, which is no dimension
    /// and is named by the offset (mitcad#7206).
    pub fn set_dimension(&mut self, id: ConstraintUid, value: &ValueInput) -> Result<(), String> {
        if let Some(offset) = crate::offset_labels::offset_of_label(&self.def, id) {
            return self.edit_offset_sides(offset, Some(value), None, None, false);
        }
        let i = self.dimension_index(id)?;
        // A plain negative number for a horizontal or vertical distance
        // puts its point on the other side (mitcad#5804): kept as its
        // size, the direction turned around.
        let size = if self.def.dimensions[i].kind.stored_direction().is_some() {
            crate::directions::absolute_of_negative(value)
        } else {
            None
        };
        if size.is_some() {
            self.def.dimensions[i].kind.turn_direction();
        }
        let value = size.as_ref().unwrap_or(value);
        self.tangent_across_when_driving(i)?;
        self.keep_circle_cap(i);
        let d = &self.def.dimensions[i];
        let slot = d.slot();
        let comment = format!("{} {}", self.owner_name(), d.kind.type_name());
        // A driven dimension's reference becomes its driving parameter,
        // keeping the name (mitcad#231).
        let reference = d
            .reference
            .filter(|id| self.params.owner(*id) == Some(self.owner()));
        if let Some(id) = reference {
            self.params.set_kind(id, ParamKind::Model);
            let kept = self.params.get(id).map(|p| p.comment().to_owned());
            if let Some(stem) = kept.as_deref().and_then(|c| c.strip_suffix(DRIVEN_SUFFIX)) {
                self.params
                    .set_comment(id, stem)
                    .map_err(|e| e.to_string())?;
            }
        }
        let old = d.value.or(reference);
        // A value that uses the dimension's own parameter keeps that
        // parameter as a user parameter (mitcad#1535; the rule is shared
        // with 3D sketch dimensions: `resolve_dimension_value`).
        let owner = self.owner();
        let dimensions = &self.def.dimensions;
        let resolved =
            resolve_dimension_value(self.params, owner, id, &slot, &comment, value, old, |p| {
                dimensions
                    .iter()
                    .enumerate()
                    .any(|(j, other)| j != i && other.value == Some(p))
            })?;
        self.report.parameters.extend(resolved.created);
        if let Some((kept, note)) = resolved.kept {
            self.report.notes.push(note);
            self.report.kept.push(kept);
        }
        let param = resolved.param;
        self.def.dimensions[i].value = Some(param);
        self.def.dimensions[i].reference = None;
        // A value of its own: no factor of a radius and diameter switch to
        // take off (mitcad#3213).
        self.def.dimensions[i].switched = false;
        Ok(())
    }

    /// Makes a dimension driven (it only measures) or driving again with
    /// the value it measures.
    pub fn set_driven(&mut self, id: ConstraintUid, driven: bool) -> Result<(), String> {
        let i = self.dimension_index(id)?;
        if self.def.dimensions[i].is_driven() == driven {
            return Ok(());
        }
        if driven {
            // Its own parameter becomes its reference, keeping the name
            // (mitcad#231); the value is set when the sketch solves.
            let owner = self.owner();
            let d = &mut self.def.dimensions[i];
            let own = d.value.filter(|id| self.params.owner(*id) == Some(owner));
            d.reference = own;
            d.value = None;
            d.switched = false;
            if let Some(id) = own {
                self.params.set_kind(id, ParamKind::Reference);
                let comment = self.params.get(id).map(|p| p.comment().to_owned());
                if let Some(comment) = comment.filter(|c| !c.ends_with(DRIVEN_SUFFIX)) {
                    self.params
                        .set_comment(id, &format!("{comment}{DRIVEN_SUFFIX}"))
                        .map_err(|e| e.to_string())?;
                }
            }
            return Ok(());
        }
        self.tangent_across_when_driving(i)?;
        let solved = self.solved()?;
        let value = measure_in(&self.def.dimensions[i].kind, &solved, &self.def.constraints)
            .ok_or("the dimension cannot be measured")?;
        self.set_dimension(id, &ValueInput::Number(value))
    }

    /// Writes the side of the line its cap is on into an inside tangent
    /// distance on a full circle that has none (mitcad#3971), as `kind`
    /// measures in the geometry as it is now ([`circle_cap`]): without
    /// `value` the side away from the centre (a newly placed one), with it
    /// the side whose depth is nearer that value, the one it holds now.
    /// The circle then keeps that cap when a depth past the radius takes
    /// its centre across the line, through recomputes and reopening. An
    /// arc (its middle tells), another dimension or a sketch that does not
    /// solve is left as it is.
    pub(crate) fn place_circle_cap(&self, kind: &mut DimensionKind, value: Option<f64>) {
        let DimensionKind::TangentDistance {
            circle,
            line,
            side: TangentSide::Inside,
            cap,
        } = kind
        else {
            return;
        };
        let full = matches!(
            self.def.entity(*circle).map(|e| &e.kind),
            Some(EntityKind::Circle { .. })
        );
        if cap.is_some() || !full {
            return;
        }
        if let Ok(solved) = self.solved() {
            *cap = circle_cap(&solved, *circle, *line, value);
        }
    }

    /// [`SketchEdit::place_circle_cap`] for dimension `i` before its value
    /// changes: one stored without its cap's side (placed before
    /// mitcad#3971) keeps the cap the geometry has with the value it holds.
    fn keep_circle_cap(&mut self, i: usize) {
        let d = &self.def.dimensions[i];
        if !matches!(
            d.kind,
            DimensionKind::TangentDistance {
                side: TangentSide::Inside,
                cap: None,
                ..
            }
        ) {
            return;
        }
        let value = d.value.and_then(|p| self.params.value(p));
        let mut kind = d.kind.clone();
        self.place_circle_cap(&mut kind, value);
        self.def.dimensions[i].kind = kind;
    }

    /// A driven near tangent distance to a line that cuts its circle
    /// measures less than nothing, the centre's distance minus the radius,
    /// which no driving value can hold. Made driving (mitcad#3901), it
    /// measures the depth of the circle across the line instead, as a newly
    /// placed one does (side inside). Its reference parameter then reads
    /// that depth: when other parameters use it, a note says so.
    fn tangent_across_when_driving(&mut self, i: usize) -> Result<(), String> {
        let d = &self.def.dimensions[i];
        if !d.is_driven()
            || !matches!(
                d.kind,
                DimensionKind::TangentDistance {
                    side: TangentSide::Outside,
                    ..
                }
            )
        {
            return Ok(());
        }
        let (id, reference) = (d.id, d.reference);
        let solved = self.solved()?;
        let measured = |kind: &DimensionKind| measure_in(kind, &solved, &self.def.constraints);
        let Some(was) = measured(&self.def.dimensions[i].kind) else {
            return Ok(());
        };
        if was >= 0.0 {
            return Ok(());
        }
        let mut kind = self.def.dimensions[i].kind.clone();
        if let DimensionKind::TangentDistance { side, .. } = &mut kind {
            *side = TangentSide::Inside;
        }
        let now = measured(&kind);
        self.def.dimensions[i].kind = kind;
        let users: Vec<String> = reference
            .map(|r| self.params.table().dependents(r))
            .unwrap_or_default()
            .into_iter()
            .map(|p| self.params.name(p))
            .collect();
        if let (Some(r), false) = (reference, users.is_empty()) {
            self.report.notes.push(crate::said(
                "the dimension now measures how far the circle reaches across the line, a \
                 positive value: what uses its value reads that from now on",
                format!(
                    "{id} ({}) now measures the circle's depth across the line, {} instead of \
                     {was}: {} use it",
                    self.params.name(r),
                    now.unwrap_or(f64::NAN),
                    users.join(", ")
                ),
            ));
        }
        Ok(())
    }

    /// `sketch.set_signed`, kept for older scripts (mitcad#409): every
    /// horizontal and vertical distance keeps its direction now
    /// (mitcad#5804), so that a negative value puts its point on the other
    /// side and none is refused for its sign; there is no signed or
    /// unsigned to switch between. A horizontal or vertical distance is
    /// left as it is, the point where it is; another kind is refused.
    pub fn set_signed(&mut self, id: ConstraintUid, _signed: bool) -> Result<(), String> {
        let i = self.dimension_index(id)?;
        match self.def.dimensions[i].kind {
            DimensionKind::HorizontalDistance { .. } | DimensionKind::VerticalDistance { .. } => {
                Ok(())
            }
            _ => Err(format!(
                "dimension {id} is not a horizontal or vertical distance"
            )),
        }
    }

    pub fn set_text_position(&mut self, id: ConstraintUid, at: P2) -> Result<(), String> {
        let i = self.dimension_index(id)?;
        if !at.iter().all(|v| v.is_finite()) {
            return Err("the position must be finite".to_owned());
        }
        self.def.dimensions[i].text = Some(at);
        Ok(())
    }

    /// Gives a dimension its own tolerance (mitcad#8219), or takes it off:
    /// the checks and words are an annotation's. It moves nothing.
    pub fn set_tolerance(
        &mut self,
        id: ConstraintUid,
        tolerance: Option<Tolerance>,
    ) -> Result<(), String> {
        if self.def.offsets.iter().any(|o| o.id == id) {
            return Err(
                "the distance label of an offset is no dimension and has no tolerance".to_owned(),
            );
        }
        let i = self.dimension_index(id)?;
        if let Some(tolerance) = &tolerance {
            tolerance.check(!self.def.dimensions[i].kind.is_angular())?;
        }
        self.def.dimensions[i].tolerance = tolerance;
        Ok(())
    }

    // Drag, move and copy.

    /// Pulls points toward targets as far as the constraints allow (a
    /// drag), and stores the result. What a derived offset computes pulls
    /// its source chain by as much (see [`SketchEdit::moved_points`]).
    pub fn drag(&mut self, targets: &[DragTarget]) -> Result<(), String> {
        if let [DragTarget::Grab(c, from, to)] = *targets
            && self.computing_offset(c).is_none()
            && matches!(
                self.curve(c)?.kind,
                EntityKind::Ellipse { .. } | EntityKind::EllipticalArc { .. }
            )
        {
            return self.drag_ellipse_rim(c, from, to);
        }
        let mut goals = Vec::new();
        for target in targets {
            match *target {
                DragTarget::Point(p, to) => {
                    let at = self.at(p)?;
                    // An inner control point of a spline that follows its
                    // original pieces (mitcad#4153).
                    self.fit_editable(p)?;
                    if self.computing_offset(p).is_some() {
                        let by = sub(to, at);
                        for q in self.moved_points(p)? {
                            goals.push(Goal::Point(q, add(self.at(q)?, by)));
                        }
                    } else {
                        goals.push(Goal::Point(p, to));
                    }
                }
                DragTarget::By(c, by) => {
                    self.curve(c)?;
                    for p in self.moved_points(c)? {
                        goals.push(Goal::Point(p, add(self.at(p)?, by)));
                    }
                }
                DragTarget::Grab(c, from, to) => {
                    self.curve(c)?;
                    let by = sub(to, from);
                    for p in self.moved_points(c)? {
                        goals.push(Goal::Point(p, add(self.at(p)?, by)));
                    }
                }
                DragTarget::Radius(c, r) => {
                    self.editable(c)?;
                    if !matches!(self.curve(c)?.kind, EntityKind::Circle { .. }) {
                        return Err(crate::said(
                            "the curve is not a circle",
                            format!("c{} is not a circle", c.0),
                        ));
                    }
                    goals.push(Goal::Radius(c, r));
                }
            }
        }
        self.drag_goals(&goals)
    }

    /// Drags a selection together by an offset (mitcad#837): every point
    /// of the entities, the points of their curves included, is pulled by
    /// `by` as far as the constraints allow, in one solve as a single
    /// drag. A point shared by several of them (a selected end of a
    /// selected curve) is pulled once; constraints among them hold, so the
    /// set moves rigidly unless fixed geometry or a constraint to geometry
    /// outside it holds it back.
    pub fn drag_together(&mut self, entities: &[Ref], by: P2) -> Result<(), String> {
        self.pull_entities(entities, &Map2::translation(by), false)
    }

    /// The rim of an ellipse or an elliptical arc dragged from `from` (a
    /// point of it) toward `to` (mitcad#3899, GitHub mitcad/Mitcad#1348).
    /// First its points are pulled by the offset, as any curve's: a free
    /// curve moves with the pointer. Where its centre or major point is
    /// held and the grabbed point stays short of the pointer, its radii
    /// take the rest in a second solve of the same drag: the point at the
    /// grabbed ellipse parameter goes to the pointer along each axis, the
    /// minor radius by its goal, the major one by the major point along
    /// its axis, with the centre held where it is. A radius a dimension
    /// drives or the constraints hold stays; a grab near the end of an
    /// axis leaves the other axis's radius (a pull along it cannot change
    /// it). The radii may cross: the curve stays an ellipse with its axes
    /// in the order its dimensions name them. An elliptical arc's ends
    /// keep their ellipse parameters as far as the constraints allow.
    fn drag_ellipse_rim(&mut self, c: EntityUid, from: P2, to: P2) -> Result<(), String> {
        let Some(before) = self.ellipse_frame(c)? else {
            return Ok(());
        };
        // The grabbed point's ellipse parameter.
        let d = sub(from, before.center);
        let t = (dot(d, before.n) / before.minor).atan2(dot(d, before.u) / before.major);
        let by = sub(to, from);
        let mut goals = Vec::new();
        for p in self.moved_points(c)? {
            goals.push(Goal::Point(p, add(self.at(p)?, by)));
        }
        let start = self.def.clone();
        self.drag_goals(&goals)?;
        let Some(mut now) = self.ellipse_frame(c)? else {
            return Ok(());
        };
        // At the pointer (to the solve's accuracy): the curve went with it.
        let near = 1e-6 * before.major.max(before.minor).max(1.0);
        if dist(now.point(t), to) <= near {
            return Ok(());
        }
        // The ellipse itself stayed (its centre and major point held): the
        // pull only slid an elliptical arc's free ends along it. The radii
        // take the drag from where it started, so the ends keep their
        // places on the ellipse.
        if dist(now.center, before.center) <= near
            && dist(scale(now.u, now.major), scale(before.u, before.major)) <= near
        {
            self.def = start;
            now = before;
        }
        // The pointer in the moved ellipse's axes; each radius that puts
        // the grabbed parameter's point there along its axis, kept
        // positive. A grab within this of an axis's end leaves the other
        // radius as it is.
        const ALONG: f64 = 0.2;
        const SMALLEST: f64 = 1e-3;
        let local = sub(to, now.center);
        let (x, y) = (dot(local, now.u), dot(local, now.n));
        let (cos, sin) = (t.cos(), t.sin());
        let (EntityKind::Ellipse { center, major, .. }
        | EntityKind::EllipticalArc { center, major, .. }) = self.curve(c)?.kind
        else {
            return Ok(());
        };
        let mut goals = vec![Goal::Point(center, now.center)];
        let major_to = if cos.abs() >= ALONG {
            (x / cos).max(SMALLEST)
        } else {
            now.major
        };
        goals.push(Goal::Point(major, add(now.center, scale(now.u, major_to))));
        if sin.abs() >= ALONG {
            goals.push(Goal::Radius(c, (y / sin).max(SMALLEST)));
        }
        self.drag_goals(&goals)
    }

    /// Where an ellipse or an elliptical arc is now: its centre, major and
    /// minor radius and axis directions; None for another curve or one
    /// without a major axis.
    fn ellipse_frame(&self, c: EntityUid) -> Result<Option<EllipseFrame>, String> {
        let (EntityKind::Ellipse {
            center,
            major,
            minor_radius,
        }
        | EntityKind::EllipticalArc {
            center,
            major,
            minor_radius,
            ..
        }) = self.curve(c)?.kind
        else {
            return Ok(None);
        };
        let center_at = self.at(center)?;
        let axis = sub(self.at(major)?, center_at);
        let length = norm(axis);
        if length <= 0.0 || minor_radius <= 0.0 {
            return Ok(None);
        }
        let u = unit(axis);
        Ok(Some(EllipseFrame {
            center: center_at,
            u,
            n: perp(u),
            major: length,
            minor: minor_radius,
        }))
    }

    fn drag_goals(&mut self, goals: &[Goal]) -> Result<(), String> {
        // Where the geometry of the dimensions with a placed value is
        // before the drag (mitcad#2580).
        let placed = self.placed_dimension_points();
        self.drag_goals_carrying(goals, &placed, None)
    }

    /// [`SketchEdit::drag_goals`] with the dimensions' geometry as it was
    /// before the edit (`placed`, taken before a turn moved any point) and
    /// the map of a Move that turns (`turn`, mitcad#2586), by which the
    /// placed values turn with what they measure.
    fn drag_goals_carrying(
        &mut self,
        goals: &[Goal],
        placed: &[(usize, Vec<(EntityUid, P2)>)],
        turn: Option<(&Map2, &BTreeSet<EntityUid>)>,
    ) -> Result<(), String> {
        let params = &*self.params;
        let (solved, reads) = solve_reading(&self.def, params, goals);
        let solved = solved.map_err(|e| e.message)?;
        solved.store(&mut self.def.entities);
        // A dragged free end of an offset's result keeps where it now lies
        // from its source's end (mitcad#2277): the next solve starts it
        // there, not back on the source's end.
        let dragged: BTreeSet<EntityUid> = goals
            .iter()
            .filter_map(|g| match g {
                Goal::Point(p, _) => Some(*p),
                Goal::Radius(..) => None,
            })
            .collect();
        if !dragged.is_empty() && self.def.offsets.iter().any(|o| !o.derived) {
            let held = super::offset::held_points(&self.def.constraints, &self.def.dimensions);
            super::offset::record_shifts(
                &mut self.def.offsets,
                &self.def.entities,
                &held,
                &dragged,
                &mut |id| {
                    params
                        .value(id)
                        .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
                },
            );
        }
        self.carry_dimension_texts(placed, turn);
        // What finishing the edit would solve again (mitcad#679).
        let known = KnownSolve::of_drag(self.def.clone(), reads, solved);
        *self.last_solve.get_mut() = Some(Box::new(known));
        Ok(())
    }

    /// The dimensions with a placed value, by index, each with the points
    /// of its geometry and where they are now (mitcad#2580): a point
    /// itself, a curve's points (ends, centre, control points); an equal
    /// spacing's dimension its constraint's. A dimension whose geometry is
    /// missing is left out.
    fn placed_dimension_points(&self) -> Vec<(usize, Vec<(EntityUid, P2)>)> {
        let mut placed = Vec::new();
        'dimensions: for (i, d) in self.def.dimensions.iter().enumerate() {
            if d.text.is_none() {
                continue;
            }
            let mut points = BTreeSet::new();
            for r in self.def.dimension_refs(d) {
                match self.def.entity(r.uid()) {
                    Some(e) if e.is_point() => {
                        points.insert(e.id);
                    }
                    Some(e) => points.extend(e.kind.points()),
                    None => continue 'dimensions,
                }
            }
            let mut places = Vec::with_capacity(points.len());
            for p in points {
                match self.at(p) {
                    Ok(at) => places.push((p, at)),
                    Err(_) => continue 'dimensions,
                }
            }
            if !places.is_empty() {
                placed.push((i, places));
            }
        }
        placed
    }

    /// Carries the placed values of dimensions whose geometry a drag or
    /// move translated together (mitcad#2580, GitHub mitcad/Mitcad#739):
    /// where every point of a dimension's geometry moved by the same
    /// offset, its value moves by that offset too, so it stays where it
    /// was put beside what it measures, also after it was dragged by
    /// hand. The offset is the one the solve made, not the one asked for:
    /// a move the constraints hold back moves the value as far as the
    /// geometry went, a blocked one leaves it. A dimension to geometry
    /// that stays, or whose geometry changes shape, keeps its value where
    /// it is and goes on spanning its own references. `placed` is
    /// [`SketchEdit::placed_dimension_points`] from before the solve.
    ///
    /// A Move that turns (`turn`: its map and the points it moves;
    /// mitcad#2586) turns the values too: where a dimension's geometry
    /// turned and moved as one rigid motion, its value goes with that
    /// motion, about the same centre by the same angle, so it keeps its
    /// place beside what it measures. The motion is the one the solve
    /// made. Geometry of a single point (a circle's centre) shows no angle
    /// of its own: a moved point that went where the turn puts it turns
    /// its value by the turn (also a circle turned about its own centre);
    /// held elsewhere, the value moves by the point's offset. Other edits
    /// only translate values.
    ///
    /// A linear diameter to a point goes by its span instead of its points
    /// (mitcad#2999, [`SketchEdit::linear_diameter_span`]): the point and
    /// its mirror image across the axis.
    fn carry_dimension_texts(
        &mut self,
        placed: &[(usize, Vec<(EntityUid, P2)>)],
        turn: Option<(&Map2, &BTreeSet<EntityUid>)>,
    ) {
        // Points that moved within this of one offset (or one rigid
        // motion) moved together; an offset within it is no move. Above
        // the solver's noise (also of its looser second solve) and far
        // below what the view shows.
        const TOGETHER: f64 = 1e-5;
        'dimensions: for (i, points) in placed {
            let pairs = match self.linear_diameter_span(*i, points) {
                Some(span) => span,
                None => {
                    let mut pairs = Vec::with_capacity(points.len());
                    for &(p, was) in points {
                        match self.at(p) {
                            Ok(now) => pairs.push((was, now)),
                            Err(_) => continue 'dimensions,
                        }
                    }
                    pairs
                }
            };
            let Some(motion) = (match turn {
                Some((map, moved)) => {
                    let selected = points.iter().all(|(p, _)| moved.contains(p));
                    rigid_motion(&pairs, map, selected, TOGETHER)
                }
                None => common_offset(&pairs, TOGETHER).map(Map2::translation),
            }) else {
                continue;
            };
            if let Some(text) = self
                .def
                .dimensions
                .get_mut(*i)
                .and_then(|d| d.text.as_mut())
            {
                *text = motion.apply(*text);
            }
        }
    }

    /// The span a linear diameter to a point measures (mitcad#2999, GitHub
    /// mitcad/Mitcad#1002): the point (a circle's centre) and its mirror
    /// image across the axis, between which the view draws its arrows,
    /// each where it was before the edit (from `points`, the dimension's
    /// points then) and where it is now. The axis and the point may move
    /// by different offsets while the span moves as one (a circle slid
    /// along its centre line, a centre line pulled aslant), or the axis
    /// may slide along itself while the span stays: the placed value
    /// follows the span, not the points. None for other dimensions, a
    /// linear diameter to a line, and an axis without a length.
    fn linear_diameter_span(&self, i: usize, points: &[(EntityUid, P2)]) -> Option<Vec<(P2, P2)>> {
        let DimensionKind::LinearDiameter {
            axis,
            entity: Ref::Point(point),
        } = &self.def.dimensions.get(i)?.kind
        else {
            return None;
        };
        let EntityKind::Line { start, end, .. } = &self.def.entity(*axis)?.kind else {
            return None;
        };
        let (start, end, point) = (*start, *end, *point);
        let was = |p: EntityUid| points.iter().find(|(q, _)| *q == p).map(|(_, at)| *at);
        let span = |a: P2, b: P2, p: P2| -> Option<[P2; 2]> {
            let along = sub(b, a);
            let length = dot(along, along);
            if length <= 1e-24 {
                return None;
            }
            let foot = add(a, scale(along, dot(sub(p, a), along) / length));
            Some([p, sub(scale(foot, 2.0), p)])
        };
        let before = span(was(start)?, was(end)?, was(point)?)?;
        let after = span(
            self.at(start).ok()?,
            self.at(end).ok()?,
            self.at(point).ok()?,
        )?;
        Some(vec![(before[0], after[0]), (before[1], after[1])])
    }

    /// The points of entities: points themselves and the points of curves.
    fn points_of(&self, entities: &[Ref]) -> Result<BTreeSet<EntityUid>, String> {
        let mut points = BTreeSet::new();
        for r in entities {
            let e = self.entity(r.uid())?;
            if e.is_point() {
                points.insert(e.id);
            } else {
                points.extend(e.kind.points());
            }
        }
        Ok(points)
    }

    /// Moves entities by a map (a rigid motion), keeping the constraints
    /// (Move): the points are dragged to their new places. What a derived
    /// offset computes moves its source chain by the map, and follows it
    /// (see [`SketchEdit::moved_points`]).
    pub fn move_entities(&mut self, entities: &[Ref], map: &Map2) -> Result<(), String> {
        // An airfoil is moved and turned by its values (mitcad#6184).
        self.airfoils_editable(entities)?;
        self.pull_entities(entities, map, false)
    }

    /// [`SketchEdit::move_entities`] by a rotation whose solve starts where
    /// it puts the points also when it turned no constraint (mitcad#6990): a
    /// driving angle whose value was just changed has two places that fit
    /// it, one to each side of its other line, and the solve then stays at
    /// the one the rotation goes to.
    pub(crate) fn turn_entities(&mut self, entities: &[Ref], map: &Map2) -> Result<(), String> {
        self.airfoils_editable(entities)?;
        self.pull_entities(entities, map, true)
    }

    /// [`SketchEdit::move_entities`], also of what stays where it is held;
    /// with `start_moved` the solve starts at the moved places in any case.
    fn pull_entities(
        &mut self,
        entities: &[Ref],
        map: &Map2,
        start_moved: bool,
    ) -> Result<(), String> {
        let mut points = BTreeSet::new();
        for r in entities {
            self.entity(r.uid())?;
            points.extend(self.moved_points(r.uid())?);
        }
        // Where the dimensions' geometry is before the move, before a turn
        // starts the solve from the turned places below (mitcad#2580,
        // mitcad#2586).
        let placed = self.placed_dimension_points();
        // A turn first turns the directions the moved geometry is held to
        // (mitcad#1563): kept, a horizontal line pulled to a vertical
        // place collapsed to a point.
        let turned = match map.turn() {
            Some(angle) => self.turn_directions(&points, angle)?,
            None => false,
        };
        let mut places = Vec::new();
        for &p in &points {
            places.push((p, map.apply(self.at(p)?)));
        }
        // The own tangents of fit point splines that move whole turn with
        // them (mitcad#2627).
        for e in &mut self.def.entities {
            let whole = matches!(
                &e.kind,
                EntityKind::FittedSpline { points: fit, tangents, .. }
                    if !tangents.is_empty() && fit.iter().all(|p| points.contains(p))
            );
            if whole {
                crate::spline_tangents::map_tangents(&mut e.kind, map.m);
            }
        }
        if turned || start_moved {
            // When the turn turned what holds the geometry to the axes, the
            // solve starts where the turn puts the points: from where they
            // were, the turned directions held them and the drag settled
            // elsewhere (a rectangle's corners swapped, a line stopped
            // short). Otherwise it starts where they are, as before, so
            // that geometry held by what does not move (a polygon about its
            // fixed centre) comes as near as its constraints let it. Not
            // fixed or projected points, nor those of fixed or projected
            // curves: they stay for the solve to hold.
            for &(p, to) in &places {
                let held = |e: &Entity| e.fixed || e.reference;
                if self.def.entity(p).is_none_or(held)
                    || self
                        .users(p)
                        .iter()
                        .any(|c| self.def.entity(*c).is_some_and(held))
                {
                    continue;
                }
                if let Some(e) = self.def.entity_mut(p)
                    && let EntityKind::Point { at } = &mut e.kind
                {
                    *at = to;
                }
            }
        }
        let goals: Vec<Goal> = places
            .into_iter()
            .map(|(p, to)| Goal::Point(p, to))
            .collect();
        self.drag_goals_carrying(&goals, &placed, map.turn().map(|_| (map, &points)))
    }

    /// The middle of entities (mitcad#1563): the center of the box round
    /// their points, a circle's whole round included. Rotate turns about
    /// it when no pivot is given.
    pub fn middle_of(&self, entities: &[Ref]) -> Result<P2, String> {
        self.middle_with(entities, &[])
    }

    /// The middle of entities and further places (mitcad#1911: the anchors
    /// of moved texts), as [`SketchEdit::middle_of`] counts them.
    pub(crate) fn middle_with(&self, entities: &[Ref], places: &[P2]) -> Result<P2, String> {
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        let mut include = |p: P2| {
            low = [low[0].min(p[0]), low[1].min(p[1])];
            high = [high[0].max(p[0]), high[1].max(p[1])];
        };
        for r in entities {
            if let EntityKind::Circle { center, radius, .. } = self.entity(r.uid())?.kind {
                let c = self.at(center)?;
                include(sub(c, [radius, radius]));
                include(add(c, [radius, radius]));
            }
        }
        for p in self.points_of(entities)? {
            include(self.at(p)?);
        }
        for p in places {
            include(*p);
        }
        if !(low[0].is_finite() && high[0].is_finite()) {
            return Err("\"entities\" is empty".to_owned());
        }
        Ok([(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0])
    }

    /// Turns what holds moved geometry to the sketch's axes by a rotation
    /// (mitcad#1563), for the constraints and dimensions whose geometry
    /// all moves (`moved`: the points that move). By a quarter turn (or
    /// three) a horizontal one becomes vertical and the other way round; a
    /// half turn keeps them; a horizontal or vertical distance's stored
    /// direction turns around where the turn would change the sign of its
    /// offset (mitcad#5804). By any other angle the horizontal and
    /// vertical lines are held parallel or perpendicular to the first of
    /// them instead, a horizontal or vertical distance between two points
    /// level or plumb becomes their distance, and the other directional
    /// constraints and dimensions are deactivated, each said in the edit's
    /// notes. Kept as they were, they pulled the turned geometry back onto
    /// the axes: a horizontal line turned by 90 degrees collapsed to a
    /// point.
    pub(crate) fn turn_directions(
        &mut self,
        moved: &BTreeSet<EntityUid>,
        angle: f64,
    ) -> Result<bool, String> {
        use ConstraintKind as K;
        let quarters = angle / FRAC_PI_2;
        let exact = (quarters - quarters.round()).abs() <= 1e-9;
        let turns = (quarters.round() as i64).rem_euclid(4);
        let curves: BTreeSet<EntityUid> = self
            .def
            .entities
            .iter()
            .filter(|e| {
                let points = e.kind.points();
                !e.is_point() && !points.is_empty() && points.iter().all(|p| moved.contains(p))
            })
            .map(|e| e.id)
            .collect();
        let inside = |r: &Ref| match r {
            Ref::Point(p) => moved.contains(p),
            // A midpoint moves with its curve (mitcad#3356), a handle's tip
            // with its spline (mitcad#6707).
            Ref::Curve(c) | Ref::Mid(c) => curves.contains(c),
            Ref::Tip(h) => curves.contains(&h.curve),
        };
        // Horizontal and vertical lines (true: horizontal) and the other
        // directional constraints, by an angle that is no quarter turn.
        let mut lines: Vec<(ConstraintUid, EntityUid, bool)> = Vec::new();
        let mut off: Vec<ConstraintUid> = Vec::new();
        // Whether anything was turned, replaced or deactivated.
        let mut changed = false;
        for c in &mut self.def.constraints {
            if !c.kind.refs().iter().all(&inside) {
                continue;
            }
            let Some(swapped) = quarter_turned(&c.kind) else {
                continue;
            };
            if exact {
                if turns % 2 == 1 {
                    c.kind = swapped;
                    changed = true;
                }
            } else if !c.active {
                // It holds nothing now; its meaning is the user's.
            } else if let K::Horizontal { line } | K::Vertical { line } = c.kind {
                lines.push((c.id, line, matches!(c.kind, K::Horizontal { .. })));
            } else {
                off.push(c.id);
            }
        }
        // Horizontal and vertical distances between moved points.
        let mut changes: Vec<(usize, DimensionKind)> = Vec::new();
        let mut aligned: Vec<String> = Vec::new();
        for (i, d) in self.def.dimensions.iter().enumerate() {
            let (a, b, horizontal, signed, reversed) = match d.kind {
                DimensionKind::HorizontalDistance {
                    a,
                    b,
                    signed,
                    reversed,
                } => (a, b, true, signed, reversed),
                DimensionKind::VerticalDistance {
                    a,
                    b,
                    signed,
                    reversed,
                } => (a, b, false, signed, reversed),
                _ => continue,
            };
            // A midpoint moves with its curve (mitcad#4587).
            if !(inside(&a) && inside(&b)) {
                continue;
            }
            if exact {
                // A quarter turn counter-clockwise takes (dx, dy) to
                // (-dy, dx), three of them to (dy, -dx): where the new
                // offset is the old one negated, the stored direction
                // turns around (mitcad#5804), so that the value holds.
                let (now_horizontal, negated) = match turns {
                    1 => (!horizontal, !horizontal),
                    2 => (horizontal, true),
                    3 => (!horizontal, horizontal),
                    _ => (horizontal, false),
                };
                let reversed = reversed != (negated && signed);
                let kind = if now_horizontal {
                    DimensionKind::HorizontalDistance {
                        a,
                        b,
                        signed,
                        reversed,
                    }
                } else {
                    DimensionKind::VerticalDistance {
                        a,
                        b,
                        signed,
                        reversed,
                    }
                };
                if kind != d.kind {
                    changes.push((i, kind));
                }
            } else if d.active {
                let (pa, pb) = (self.position(a)?, self.position(b)?);
                let (along, across) = if horizontal {
                    (pb[0] - pa[0], pb[1] - pa[1])
                } else {
                    (pb[1] - pa[1], pb[0] - pa[0])
                };
                // A distance between the points holds the size: not a
                // value below zero, which the distance would refuse.
                let not_negative = d
                    .value
                    .is_none_or(|p| self.params.value(p).is_some_and(|v| v >= 0.0));
                if not_negative && across.abs() <= 1e-9 * along.abs().max(1.0) {
                    changes.push((i, DimensionKind::Distance { a, b }));
                    aligned.push(d.id.to_string());
                } else {
                    off.push(d.id);
                }
            }
        }
        changed = changed || !changes.is_empty() || !lines.is_empty() || !off.is_empty();
        for (i, kind) in changes {
            self.def.dimensions[i].kind = kind;
        }
        if let Some(&(_, first, first_horizontal)) = lines.first() {
            let removed: BTreeSet<ConstraintUid> = lines.iter().map(|l| l.0).collect();
            self.def.constraints.retain(|c| !removed.contains(&c.id));
            let mut held = BTreeSet::from([first]);
            for &(_, line, horizontal) in &lines {
                if !held.insert(line) {
                    continue;
                }
                self.add_constraint(if horizontal == first_horizontal {
                    K::Parallel { a: first, b: line }
                } else {
                    K::perpendicular(first, line)
                });
            }
            let names: Vec<String> = removed.iter().map(ToString::to_string).collect();
            self.report.removed.extend(names.iter().cloned());
            let held = if names.len() == 1 {
                "its line"
            } else {
                "their lines"
            };
            // Whole messages, each one template (mitcad#1626).
            let said = if names.len() == 1 {
                "the rotation turned a constraint off the sketch's axes: its line held parallel \
                 or perpendicular to the first line instead"
                    .to_owned()
            } else {
                format!(
                    "the rotation turned {} constraints off the sketch's axes: their lines held \
                     parallel or perpendicular to the first line instead",
                    names.len()
                )
            };
            self.report.notes.push(crate::said(
                said,
                format!(
                    "the rotation turned {} off the sketch's axes: {held} held parallel or \
                     perpendicular to {} instead",
                    names.join(", "),
                    Ref::Curve(first)
                ),
            ));
        }
        if !aligned.is_empty() {
            let said = if aligned.len() == 1 {
                "the rotation turned a dimension off the sketch's axes: now an aligned distance"
                    .to_owned()
            } else {
                format!(
                    "the rotation turned {} dimensions off the sketch's axes: now an aligned \
                     distance",
                    aligned.len()
                )
            };
            self.report.notes.push(crate::said(
                said,
                format!(
                    "the rotation turned {} off the sketch's axes: now an aligned distance",
                    aligned.join(", ")
                ),
            ));
        }
        if !off.is_empty() {
            let reason = "turned off the sketch's axes by a rotation";
            self.set_active(&off, false, Some(reason))?;
            let names: Vec<String> = off.iter().map(ToString::to_string).collect();
            let said = if names.len() == 1 {
                "a constraint deactivated: turned off the sketch's axes by a rotation".to_owned()
            } else {
                format!(
                    "{} constraints deactivated: turned off the sketch's axes by a rotation",
                    names.len()
                )
            };
            self.report.notes.push(crate::said(
                said,
                format!("{} deactivated: {reason}", names.join(", ")),
            ));
        }
        Ok(changed)
    }

    /// Copies entities mapped by `map`: points and curves, and the
    /// constraints among them. Points listed in `keep` (on a mirror axis)
    /// are shared, not copied. Returns the copy of each entity.
    pub fn copy_entities(
        &mut self,
        entities: &[Ref],
        map: &Map2,
        keep: &BTreeSet<EntityUid>,
        constraints: bool,
    ) -> Result<BTreeMap<EntityUid, EntityUid>, String> {
        let mut copies: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
        let mut curves = Vec::new();
        for r in entities {
            let e = self.entity(r.uid())?.clone();
            if !e.is_point() {
                curves.push(e);
            }
        }
        // Curves first in id order, as the tools make them.
        let curve_ids = self.ids(curves.len());
        for (e, id) in curves.iter().zip(&curve_ids) {
            copies.insert(e.id, *id);
        }
        for p in self.points_of(entities)? {
            if keep.contains(&p) {
                copies.insert(p, p);
                continue;
            }
            let at = map.apply(self.at(p)?);
            let id = self.id();
            self.push(Entity::point(id, at));
            copies.insert(p, id);
        }
        for (e, id) in curves.iter().zip(curve_ids) {
            let mut kind = e.kind.clone();
            for p in e.kind.points() {
                kind.replace_point(p, copies[&p]);
            }
            // A fit point spline's own tangents turn with it (mitcad#2627).
            crate::spline_tangents::map_tangents(&mut kind, map.m);
            // A mirror turns counter-clockwise arcs around.
            if map.reverses() {
                match &mut kind {
                    EntityKind::Arc { start, end, .. }
                    | EntityKind::EllipticalArc { start, end, .. } => std::mem::swap(start, end),
                    _ => {}
                }
            }
            // A scaling map (Sketch Scale's Create Copy, mitcad#2109) sizes
            // the radii with it; a turn or a mirror keeps them.
            let scale = (map.m[0][0] * map.m[1][1] - map.m[0][1] * map.m[1][0])
                .abs()
                .sqrt();
            match &mut kind {
                EntityKind::Circle { radius, .. } => *radius *= scale,
                EntityKind::Ellipse { minor_radius, .. }
                | EntityKind::EllipticalArc { minor_radius, .. } => *minor_radius *= scale,
                _ => {}
            }
            let mut copy = Entity::new(id, kind);
            copy.construction = e.construction;
            self.push(copy);
        }
        if constraints {
            // Turned copies are no longer horizontal or vertical; scaled
            // ones are (mitcad#2109).
            let turned = !map.keeps_directions();
            let all: Vec<Constraint> = self.def.constraints.clone();
            for c in all {
                let refs = c.kind.refs();
                let directional = matches!(
                    c.kind,
                    ConstraintKind::Horizontal { .. }
                        | ConstraintKind::Vertical { .. }
                        | ConstraintKind::HorizontalPoints { .. }
                        | ConstraintKind::VerticalPoints { .. }
                        | ConstraintKind::EqualSpacing {
                            mode: SpacingMode::Horizontal | SpacingMode::Vertical,
                            ..
                        }
                        // Level and plumb handles (mitcad#3619).
                        | ConstraintKind::HandleHorizontal { .. }
                        | ConstraintKind::HandleVertical { .. }
                        // And control polygon segments (mitcad#4706).
                        | ConstraintKind::SegmentHorizontal { .. }
                        | ConstraintKind::SegmentVertical { .. }
                );
                if refs.iter().all(|r| copies.contains_key(&r.uid())) && !(turned && directional) {
                    let mut kind = c.kind.clone();
                    remap(&mut kind, &copies);
                    if kind != c.kind {
                        let id = self.add_constraint(kind);
                        // An inactive one's copy is inactive too (mitcad#721).
                        if !c.active
                            && let Some(made) = self.def.constraints.iter_mut().find(|k| k.id == id)
                        {
                            made.active = false;
                            made.inactive_reason = c.inactive_reason.clone();
                        }
                    }
                }
            }
        }
        Ok(copies)
    }

    /// Holds moved or copied geometry where the user dropped it on a point
    /// or a curve (mitcad#1645, Move/Copy's handle and Target Point): each
    /// of `holds` is added as a constraint, with an entity of `copies`
    /// (a copy's map, empty for a move) standing for its copy. Two curve
    /// ends stay two points, held together. A hold the sketch refuses (it
    /// conflicts with the others, or they imply it) is left out with a
    /// warning, the sketch as it was without it: the move is kept.
    /// Returns the constraints added.
    pub fn hold_moved(
        &mut self,
        holds: &[ConstraintKind],
        copies: &BTreeMap<EntityUid, EntityUid>,
    ) -> Vec<ConstraintUid> {
        let mut added = Vec::new();
        for hold in holds {
            let mut kind = hold.clone();
            remap(&mut kind, copies);
            let named = kind
                .refs()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ");
            // The hold named by what it holds, its kind no value
            // (mitcad#5071).
            let leave_out = |reason: &str| {
                crate::said(
                    format!(
                        "not held where it was dropped: {}",
                        mitcad_model_base::notice::user_message(reason)
                    ),
                    format!("the hold on {named} was left out: {reason}"),
                )
            };
            let before = match self.solved() {
                Ok(solved) => super::edit::Freedom::of(&solved.status),
                Err(e) => {
                    self.report.warnings.push(leave_out(&e));
                    continue;
                }
            };
            let saved = self.def.clone();
            let id = self.add_constraint(kind);
            if let Err(e) = self.require_needed(before) {
                self.def = saved;
                self.report.constraints.retain(|k| *k != id);
                self.report.warnings.push(leave_out(&e));
                continue;
            }
            added.push(id);
        }
        added
    }

    /// Mirrors entities about a line (Mirror): copies with
    /// symmetric constraints; points on the axis are shared. The line
    /// itself among the entities (a window over the sketch takes it too)
    /// is left out: it mirrors onto itself (mitcad#876). The copies of
    /// lines, circles and arcs hold each point's symmetry once, also where
    /// they share points (a slot, a chain; mitcad#3491,
    /// [`crate::mirror_holds::hold`]); a point of theirs on the axis is
    /// held on it by a Coincident unless the sketch holds it there already.
    pub fn mirror(&mut self, entities: &[Ref], axis: EntityUid) -> Result<Vec<Ref>, String> {
        let (a, b) = match self.curve(axis)?.kind {
            EntityKind::Line { start, end, .. } => (self.at(start)?, self.at(end)?),
            _ => {
                return Err(crate::said(
                    "the mirror line is not a line",
                    format!("the mirror line c{} is not a line", axis.0),
                ));
            }
        };
        let entities: Vec<Ref> = entities
            .iter()
            .copied()
            .filter(|r| r.uid() != axis)
            .collect();
        // The mirror ties each control point to its copy; an airfoil's come
        // and go with its shape (mitcad#6184).
        self.airfoils_editable(&entities)?;
        if entities.is_empty() {
            return Err("the mirror line cannot be mirrored: give other entities".to_owned());
        }
        let map = Map2::mirror(a, b);
        let d = unit(sub(b, a));
        let size = dist(a, b).max(1.0);
        let mut keep = BTreeSet::new();
        for p in self.points_of(&entities)? {
            if cross(d, sub(self.at(p)?, a)).abs() <= 1e-9 * size {
                keep.insert(p);
            }
        }
        // The points a mirrored line's, circle's or arc's symmetry holds
        // already (its ends, its centre), and those of the other curves,
        // which get a symmetry each below. A point picked as well, as a
        // window gives a circle with its centre, gets no constraint of its
        // own, which would only be redundant (mitcad#876).
        let mut held = BTreeSet::new();
        let mut of_others = BTreeSet::new();
        for r in &entities {
            let e = self.entity(r.uid())?;
            match e.kind {
                EntityKind::Point { .. } => {}
                EntityKind::Line { .. } | EntityKind::Circle { .. } | EntityKind::Arc { .. } => {
                    held.extend(e.kind.points());
                }
                _ => of_others.extend(e.kind.points()),
            }
        }
        // Lines, circles and arcs: each point's symmetry held once, also
        // where the curves share points (mitcad#3491). Their points on the
        // mirror line first, held on it once (one the rest of the sketch
        // holds there already keeps no Coincident of its own); the
        // sketch's freedom then is what it keeps with the copies.
        let curves: Vec<EntityUid> = entities
            .iter()
            .map(|r| r.uid())
            .filter(|id| {
                self.def.entity(*id).is_some_and(|e| {
                    matches!(
                        e.kind,
                        EntityKind::Line { .. }
                            | EntityKind::Circle { .. }
                            | EntityKind::Arc { .. }
                    )
                })
            })
            .collect();
        let mut on_line = Vec::new();
        for kind in crate::mirror_holds::on_line(&self.def, &curves, &keep, axis) {
            on_line.push(self.add_constraint(kind));
        }
        let solved = self.solved().ok();
        if let Some(solved) = &solved
            && !on_line.is_empty()
        {
            let implied: BTreeSet<ConstraintUid> = solved
                .status
                .redundant
                .iter()
                .filter_map(|item| match item {
                    crate::solve::SolverItem::Constraint(k) => Some(*k),
                    crate::solve::SolverItem::Fixed(_) => None,
                })
                .filter(|k| on_line.contains(k))
                .collect();
            self.def.constraints.retain(|c| !implied.contains(&c.id));
            self.report.constraints.retain(|k| !implied.contains(k));
        }
        let target = solved
            .filter(|s| s.status.conflicts.is_empty())
            .map(|s| s.status.dof);
        let copies = self.copy_entities(&entities, &map, &keep, false)?;
        let whole: Vec<(EntityUid, EntityUid)> = curves.iter().map(|c| (*c, copies[c])).collect();
        let holding = target
            .and_then(|target| crate::mirror_holds::hold(self, &whole, &copies, axis, target).ok());
        match holding {
            // Numbered as the sketch numbers its constraints.
            Some(added) => {
                let first = self.def.constraints.len() - added;
                for i in first..self.def.constraints.len() {
                    let id = self.constraint_id();
                    self.def.constraints[i].id = id;
                    self.report.constraints.push(id);
                }
            }
            // A sketch that does not solve: each curve whole, as before.
            None => {
                for (original, copy) in &whole {
                    self.add_constraint(ConstraintKind::Symmetric {
                        a: Ref::Curve(*original),
                        b: Ref::Curve(*copy),
                        axis: Ref::Curve(axis),
                        radii: true,
                        centres: true,
                    });
                }
            }
        }
        let mut made = Vec::new();
        // The points of the other curves given a symmetry so far: one each,
        // also where two of them share a point.
        let mut symmetric = BTreeSet::new();
        for r in &entities {
            let original = r.uid();
            let copy = copies[&original];
            let kind = self.entity(original)?.kind.clone();
            match kind {
                EntityKind::Point { .. } => {
                    if copy != original
                        && !held.contains(&original)
                        && !of_others.contains(&original)
                    {
                        self.add_constraint(ConstraintKind::Symmetric {
                            a: Ref::Point(original),
                            b: Ref::Point(copy),
                            axis: Ref::Curve(axis),
                            radii: true,
                            centres: true,
                        });
                    }
                }
                // Held above.
                EntityKind::Line { .. } | EntityKind::Circle { .. } | EntityKind::Arc { .. } => {}
                other => {
                    for p in other.points() {
                        if copies[&p] != p && !held.contains(&p) && symmetric.insert(p) {
                            self.add_constraint(ConstraintKind::Symmetric {
                                a: Ref::Point(p),
                                b: Ref::Point(copies[&p]),
                                axis: Ref::Curve(axis),
                                radii: true,
                                centres: true,
                            });
                        }
                    }
                    // The points leave an ellipse's minor radius free: the
                    // copy keeps it equal to the original's (mitcad#363).
                    if matches!(
                        other,
                        EntityKind::Ellipse { .. } | EntityKind::EllipticalArc { .. }
                    ) {
                        self.add_constraint(ConstraintKind::Equal {
                            a: original,
                            b: copy,
                        });
                    }
                    // Nor do they hold a conic's Rho, which is no unknown of
                    // the solve: the copy takes the original's
                    // (mitcad#6468).
                    if matches!(other, EntityKind::Conic { .. }) {
                        self.def.conic_links.push(crate::ConicLink {
                            curve: copy,
                            of: original,
                        });
                    }
                }
            }
            made.push(self.entity(copy)?.as_ref());
        }
        Ok(made)
    }

    // Trim and extend.

    /// Where Trim and Break cut a curve (mitcad#3681), sorted along it,
    /// ends of an open curve left out: where other curves cross it, and at
    /// every sketch point lying on it that is none of its own and a lone
    /// point or another curve's end (`cuts_curves`; never its own ends,
    /// centre or fit points, mitcad#783, nor another curve's centre). A
    /// point lies on it within [`POINT_ON`] of the
    /// sketch size; one at a crossing adds no cut of its own (the
    /// crossing's cut joins it). The app's preview of the piece
    /// (`app/sketch/TrimPiece.cpp`) follows the same rule, and both are
    /// tested against `trim_pieces_3681.json`.
    fn crossings(&self, id: EntityUid, solved: &Solved) -> Result<(Curve2, Vec<Cut>), String> {
        let curve = solved
            .curves
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("curve c{} does not exist", id.0))?;
        let size = sketch_size(&solved.curves);
        let tol = 1e-9 * size;
        // Extend's reach for an existing point (`extend`: ten times its
        // tolerance on ten times the size).
        let reach = 1e-7 * size;
        let (lo, hi) = curve.domain();
        let mut cuts = Vec::new();
        for (other, c) in &solved.curves {
            if *other == id {
                continue;
            }
            for hit in intersections(&curve, c, tol) {
                let t = curve.wrap(hit.ta);
                let at_end = !curve.is_closed()
                    && ((t - lo).abs() <= 1e-9 * (hi - lo) || (t - hi).abs() <= 1e-9 * (hi - lo));
                if at_end {
                    continue;
                }
                let touching = cross(unit(curve.eval(hit.ta)[1]), unit(c.eval(hit.tb)[1])).abs()
                    <= TANGENT_JOIN;
                cuts.push(Cut {
                    t,
                    by: CutBy::Curve(*other),
                    reach: if touching {
                        reach.max(TANGENT_REACH * size)
                    } else {
                        reach
                    },
                });
            }
        }
        // The sketch points lying on the curve (mitcad#3681), in the order
        // of their ids: of two at one place the first cuts.
        let on = POINT_ON * size;
        let own = self
            .def
            .entity(id)
            .map(|e| e.kind.points())
            .unwrap_or_default();
        let crossings = cuts.len();
        for (p, &q) in &solved.points {
            if own.contains(p) || !self.cuts_curves(*p) {
                continue;
            }
            let (t, off) = curve.closest(q);
            if off > on {
                continue;
            }
            let t = curve.wrap(t);
            let at_end = !curve.is_closed()
                && ((t - lo).abs() <= 1e-9 * (hi - lo) || (t - hi).abs() <= 1e-9 * (hi - lo));
            if at_end {
                continue;
            }
            let place = curve.point(t);
            // At a crossing: its cut reaches the point and ends there.
            if let Some(cut) = cuts[..crossings]
                .iter_mut()
                .find(|c| dist(curve.point(c.t), place) <= c.reach.max(on))
            {
                cut.reach = cut.reach.max(dist(curve.point(cut.t), q));
                continue;
            }
            if cuts[crossings..]
                .iter()
                .any(|c| dist(curve.point(c.t), place) <= on)
            {
                continue;
            }
            cuts.push(Cut {
                t,
                by: CutBy::Point(*p),
                reach: on,
            });
        }
        cuts.sort_by(|a, b| a.t.total_cmp(&b.t));
        Ok((curve, cuts))
    }

    /// Whether the point `p` cuts the other curves it lies on in Trim and
    /// Break (mitcad#3681): a lone point (no curve uses it) or an end of a
    /// curve. A centre, an ellipse's major point, a conic's shoulder or a
    /// spline's inner control or fit point does not: a line drawn through
    /// a circle's centre is cut where it crosses the circle, not at the
    /// centre. The app's preview (`app/sketch/TrimPiece.cpp`,
    /// `cutsCurves`) takes the same.
    fn cuts_curves(&self, p: EntityUid) -> bool {
        let mut used = false;
        for e in self.def.entities.iter().filter(|e| !e.is_point()) {
            if e.kind.ends().is_some_and(|(s, t)| s == p || t == p) {
                return true;
            }
            used |= e.kind.points().contains(&p);
        }
        !used
    }

    /// The end a trim gives a curve at a cut (mitcad#1191), as Extend joins
    /// a point (mitcad#259): an existing point there (one of the crossing
    /// curve first, then any other, never one of the trimmed curve `id`)
    /// becomes the end, held on the crossing curve when it is none of its
    /// points and nothing holds it there yet (a lone point, another curve's
    /// end); one the curve cannot end at (projected, computed by a derived
    /// offset or a pattern's, see `points.rs`) holds a new end with a
    /// point-to-point coincident constraint; elsewhere (a T) the end is a
    /// new point on the crossing curve. A cut at a sketch point lying on
    /// the curve (mitcad#3681) ends at that point the same way, with
    /// nothing to hold it on. Returns the end and the point it joined.
    fn cut_end(
        &mut self,
        id: EntityUid,
        curve: &Curve2,
        cut: &Cut,
        solved: &Solved,
    ) -> (EntityUid, Option<EntityUid>) {
        let at = curve.point(cut.t);
        let (reached, crossing) = match cut.by {
            CutBy::Curve(c) => (
                self.point_reached(at, &solved.points, c, id, cut.reach),
                Some(c),
            ),
            CutBy::Point(q) => (Some((q, self.mergeable_point(q))), None),
        };
        match reached {
            Some((q, true)) => {
                if let Some(crossing) = crossing {
                    let of_crossing = self
                        .def
                        .entity(crossing)
                        .is_some_and(|e| e.kind.points().contains(&q));
                    let held = self.def.constraints.iter().any(|c| {
                        matches!(c.kind, ConstraintKind::Coincident { point: Ref::Point(point), entity: Ref::Curve(on) }
                            if point == q && on == crossing)
                    });
                    if !of_crossing && !held && self.computing_offset(crossing).is_none() {
                        self.add_constraint(ConstraintKind::Coincident {
                            point: Ref::Point(q),
                            entity: Ref::Curve(crossing),
                        });
                    }
                }
                (q, Some(q))
            }
            Some((q, false)) => {
                let p = self.add_point(solved.points.get(&q).copied().unwrap_or(at));
                if self.computing_offset(q).is_none() {
                    self.add_constraint(ConstraintKind::Coincident {
                        point: Ref::Point(p),
                        entity: Ref::Point(q),
                    });
                }
                (p, Some(q))
            }
            None => match crossing {
                Some(c) => (self.point_on_crossing(at, c), None),
                // Not reached: a point's cut always has its point.
                None => (self.add_point(at), None),
            },
        }
    }

    /// After a trim joined existing points: a point-on-curve of one of them
    /// on the trimmed curves, which its end there now holds, and what else
    /// then says nothing on a point that became an end (`points.rs`) go.
    fn drop_idle_after_trim(&mut self, joined: &[EntityUid], curves: &[EntityUid]) {
        let on: BTreeSet<ConstraintUid> = self
            .def
            .constraints
            .iter()
            .filter(|c| {
                matches!(c.kind, ConstraintKind::Coincident { point: Ref::Point(point), entity: Ref::Curve(curve) }
                    if joined.contains(&point) && curves.contains(&curve))
            })
            .map(|c| c.id)
            .collect();
        self.drop_constraints(&on);
        for q in joined {
            if self.def.entity(*q).is_some() {
                self.drop_idle_on(*q);
            }
        }
    }

    /// After a trim's cut end `end` of the curve `id` joined the existing
    /// point `joined` (mitcad#1220): a tangent between the curve and each
    /// curve there that it meets tangentially (the directions within
    /// [`TANGENT_JOIN`]), the crossing curve and any other curve that ends
    /// at the joined point, as the Line and Arc tools add one when drawing
    /// tangentially. None where one already holds (an active tangent or
    /// smooth constraint between the two at that point), none between two
    /// lines or with an ellipse or a curve a derived offset computes, and
    /// none that the other constraints already imply or that conflicts with
    /// them (see `add_tangent_if_safe`). Returns whether one was added.
    fn tangent_at_join(
        &mut self,
        id: EntityUid,
        curve: &Curve2,
        cut: &Cut,
        end: EntityUid,
        joined: Option<EntityUid>,
        solved: &Solved,
    ) -> bool {
        let Some(q) = joined else {
            return false;
        };
        let Some(&at) = solved.points.get(&q) else {
            return false;
        };
        let along = unit(curve.eval(cut.t)[1]);
        // The crossing curve, none at a point's cut (mitcad#3681).
        let mut others: Vec<EntityUid> = match cut.by {
            CutBy::Curve(c) => vec![c],
            CutBy::Point(_) => Vec::new(),
        };
        let crossing = others.first().copied();
        others.extend(
            self.def
                .entities
                .iter()
                .filter(|e| e.id != id && Some(e.id) != crossing)
                .filter(|e| e.kind.ends().is_some_and(|(s, t)| s == q || t == q))
                .map(|e| e.id),
        );
        let mut added = false;
        for other in others {
            if !self.takes_tangent(id, other) || self.tangent_holds(id, other, &[end, q]) {
                continue;
            }
            let Some(c) = solved.curves.get(&other) else {
                continue;
            };
            let (t, _) = c.closest(at);
            if cross(along, unit(c.eval(t)[1])).abs() > TANGENT_JOIN {
                continue;
            }
            added |= self.add_tangent_if_safe(id, other);
        }
        added
    }

    /// Whether a tangent between the curves `a` and `b` is one the solver
    /// takes: lines, circles, arcs and splines, not two lines, and neither
    /// computed by a derived offset (whose curves take no constraints,
    /// mitcad#361).
    fn takes_tangent(&self, a: EntityUid, b: EntityUid) -> bool {
        let kind = |c: EntityUid| match self.def.entity(c).map(|e| &e.kind) {
            Some(EntityKind::Line { .. }) => Some(true),
            Some(
                EntityKind::Arc { .. }
                | EntityKind::Circle { .. }
                | EntityKind::Spline { .. }
                | EntityKind::FittedSpline { .. }
                | EntityKind::Conic { .. },
            ) => Some(false),
            _ => None,
        };
        match (kind(a), kind(b)) {
            (Some(true), Some(true)) | (None, _) | (_, None) => false,
            _ => self.computing_offset(a).is_none() && self.computing_offset(b).is_none(),
        }
    }

    /// Whether an active tangent or smooth constraint between the curves
    /// `a` and `b` applies at one of the points `at` (or, without a point
    /// of its own, where they meet).
    fn tangent_holds(&self, a: EntityUid, b: EntityUid, at: &[EntityUid]) -> bool {
        self.def.constraints.iter().any(|c| match c.kind {
            ConstraintKind::Tangent { a: x, b: y, at: on }
            | ConstraintKind::Smooth { a: x, b: y, at: on } => {
                c.active
                    && ((x == a && y == b) || (x == b && y == a))
                    && on.is_none_or(|p| at.contains(&p))
            }
            _ => false,
        })
    }

    /// Adds a tangent between the curves `a` and `b` only when the sketch
    /// still solves with it, no constraint more is redundant (the others
    /// already imply it) and none more conflicts; otherwise it is taken out
    /// again. Returns whether it stays.
    fn add_tangent_if_safe(&mut self, a: EntityUid, b: EntityUid) -> bool {
        self.add_if_nothing_repeats(ConstraintKind::tangent(a, b))
    }

    /// After a trim cut off the end `old` of the curve `id` and a new
    /// tangent took its place at the new end (mitcad#1220): a tangent
    /// between the curve and one that met it at `old` (or that applies at
    /// `old`) and no longer touches it (the two share no point) held the
    /// joint that is gone, and goes with it. A tangent that still
    /// constrains something real stays: one at a point the curve still
    /// has, one between curves that still share a point, and every tangent
    /// where no new one took the old one's place.
    fn drop_replaced_tangents(&mut self, id: EntityUid, old: EntityUid) {
        let points_of = |c: EntityUid| -> Vec<EntityUid> {
            self.def
                .entity(c)
                .map(|e| e.kind.points())
                .unwrap_or_default()
        };
        let own = points_of(id);
        let stale: BTreeSet<ConstraintUid> = self
            .def
            .constraints
            .iter()
            .filter_map(|c| {
                let ConstraintKind::Tangent { a, b, at } = c.kind else {
                    return None;
                };
                let other = match (a == id, b == id) {
                    (true, false) => b,
                    (false, true) => a,
                    _ => return None,
                };
                let theirs = points_of(other);
                let met_there = match at {
                    Some(p) => p == old,
                    None => theirs.contains(&old),
                };
                let apart = !theirs.iter().any(|p| own.contains(p));
                (met_there && apart).then_some(c.id)
            })
            .collect();
        self.drop_constraints(&stale);
    }

    /// A new point at a position on the curve `on` (point-on-curve).
    fn point_on(&mut self, at: P2, on: EntityUid) -> EntityUid {
        let p = self.add_point(at);
        self.add_constraint(ConstraintKind::Coincident {
            point: Ref::Point(p),
            entity: Ref::Curve(on),
        });
        p
    }

    /// A new point where a trim or an extension meets the curve `on`: held
    /// on it, unless a derived offset computes the curve, whose curves
    /// take no constraints (mitcad#361): then it is a plain point.
    fn point_on_crossing(&mut self, at: P2, on: EntityUid) -> EntityUid {
        if self.computing_offset(on).is_some() {
            self.add_point(at)
        } else {
            self.point_on(at, on)
        }
    }

    /// After the end of a curve moved, the dimensions on that point measure
    /// the new place (mitcad#362): a distance keeps its parameter and takes
    /// the new value, so that the end is not pulled back to what it
    /// measured before. A parameter that has an expression or is shared
    /// (with a dimension, an offset or an expression) keeps its value, and
    /// the dimension holds. An inactive one (mitcad#723) keeps its value:
    /// it holds nothing, and its value is what it asks for when activated
    /// (an imported one's value is the file's).
    fn remeasure_dimensions_on(&mut self, point: EntityUid, after: &Solved) {
        self.remeasure_dimensions(&[Ref::Point(point)], after);
    }

    /// As [`SketchEdit::remeasure_dimensions_on`], for the dimensions on
    /// any of `refs` (Extend to Meet, mitcad#2178: the corner and the two
    /// curves, whose length or arc length takes the new value). A value
    /// that is the same as before is left as it is.
    fn remeasure_dimensions(&mut self, refs: &[Ref], after: &Solved) {
        let ids: Vec<ConstraintUid> = self
            .def
            .dimensions
            .iter()
            .filter(|d| {
                d.kind.refs().iter().any(|r| refs.contains(r)) && self.def.dimension_applied(d)
            })
            .map(|d| d.id)
            .collect();
        for id in ids {
            let Some(d) = self.def.dimensions.iter().find(|d| d.id == id) else {
                continue;
            };
            let Some(param) = d.value else {
                continue;
            };
            let plain = self
                .params
                .get(param)
                .is_some_and(|p| p.dependencies().is_empty());
            let shared = self
                .def
                .dimensions
                .iter()
                .filter(|o| o.value == Some(param))
                .count()
                > 1
                || self.def.offsets.iter().any(|o| o.distance == param)
                || self
                    .params
                    .iter()
                    .any(|p| p.dependencies().contains(&param));
            if !plain || shared {
                continue;
            }
            let Some(value) = measure_in(&d.kind, after, &self.def.constraints) else {
                continue;
            };
            let unchanged = self
                .params
                .value(param)
                .is_some_and(|old| (old - value).abs() <= 1e-12 * old.abs().max(1.0));
            if unchanged {
                continue;
            }
            // A value the parameter cannot take leaves the dimension as it is.
            let _ = self.set_dimension(id, &ValueInput::Number(value));
        }
    }

    /// Removes the dimensions that measure a curve's extent and the
    /// midpoint constraints on it, which a trim or an extend changes.
    /// An inactive length stays (mitcad#723): it holds nothing back, a line
    /// stays a line, and an imported one keeps the file's value until it is
    /// activated or deleted.
    fn drop_extent_constraints(&mut self, curve: EntityUid) {
        let ids: BTreeSet<ConstraintUid> = self
            .def
            .dimensions
            .iter()
            .filter(|d| {
                matches!(d.kind, DimensionKind::Length { line } if line == curve && d.active)
                    || matches!(d.kind, DimensionKind::ArcLength { arc } if arc == curve)
                    || matches!(d.kind, DimensionKind::ArcAngle { arc } if arc == curve)
                    // From its midpoint (mitcad#4587).
                    || d.kind.holds_middle_of(curve)
            })
            .map(|d| d.id)
            .chain(
                self.def
                    .constraints
                    .iter()
                    // Constraints on its midpoint too (mitcad#3356).
                    .filter(|c| c.kind.holds_middle_of(curve))
                    .map(|c| c.id),
            )
            .collect();
        self.drop_constraints(&ids);
    }

    /// Removes a point no curve uses any more.
    fn drop_if_unused(&mut self, p: EntityUid) {
        if self.users(p).is_empty() {
            self.drop_entities(&BTreeSet::from([p]));
        }
    }

    /// After a spline whose own two ends met was cut as a closed one, its
    /// pieces ending at the cuts (mitcad#6888): `ends`, its old end points
    /// (one point, or two a Coincident may hold together; None for a spline
    /// without ends), go when nothing else names them, and that Coincident
    /// with them. A point that another curve, constraint or dimension names
    /// stays, fixed when the other one was and the Coincident held it there;
    /// where both are named, both stay held together. So does a point the
    /// model makes or moves itself ([`SketchEdit::mergeable_point`]). What
    /// held a tangent handle or a control polygon segment the spline had
    /// goes first: no piece has it.
    fn drop_met_ends(&mut self, ends: Option<(EntityUid, EntityUid)>) {
        let Some((start, end)) = ends else {
            return;
        };
        self.drop_lost_handles();
        self.drop_lost_segments();
        let between = |kind: &ConstraintKind| {
            matches!(*kind, ConstraintKind::Coincident { point: Ref::Point(a), entity: Ref::Point(b) }
                if (a, b) == (start, end) || (a, b) == (end, start))
        };
        for (gone, kept) in [(end, start), (start, end)] {
            let named = self
                .def
                .constraints
                .iter()
                .any(|c| !between(&c.kind) && c.kind.refs().iter().any(|r| r.uid() == gone))
                || self.referred_beside_constraints(gone, gone);
            // (A point already gone is not mergeable.)
            if named || !self.mergeable_point(gone) {
                continue;
            }
            let held = self
                .def
                .constraints
                .iter()
                .any(|c| c.active && between(&c.kind));
            if held
                && self.def.entity(gone).is_some_and(|e| e.fixed)
                && let Some(e) = self.def.entity_mut(kept)
            {
                e.fixed = true;
            }
            // (The Coincident names it, so it goes too.)
            self.drop_entities(&BTreeSet::from([gone]));
        }
    }

    /// Trims the piece of a curve around `at` between the cuts around it
    /// (Trim): the curves that cross it and the sketch points lying on it
    /// (mitcad#3681, see `crossings`). A curve with no cut (a closed one
    /// with fewer than two) is deleted. A cut end that lies on
    /// an existing point becomes that point, as an extended end does
    /// (mitcad#1191, see `cut_end`), so that both curves of a crossing
    /// trimmed there end in one point. A joined end that meets a curve
    /// there tangentially gets a tangent constraint to it, and a tangent
    /// that held the cut-off end to a curve no longer touching it goes
    /// (mitcad#1220, see `tangent_at_join` and `drop_replaced_tangents`).
    pub fn trim(&mut self, id: EntityUid, at: P2) -> Result<(), String> {
        // An offset's curve is first freed from its source (mitcad#1755),
        // a pattern's from its pattern (mitcad#2007), a linked Convert to
        // Curve's spline or piece from its record (mitcad#4153).
        self.free_offsets_of(&[id])?;
        self.free_curve_fits_of(&[id], true)?;
        self.free_patterns_of(&[id]);
        self.shape_editable(id)?;
        let solved = self.solved()?;
        // The positions as they are shown, which the stored ones may not be
        // after parameter changes (mitcad#2788): the solve after the trim
        // starts from them. From the stored ones, a circle made an arc (its
        // radius now its ends' distance from the centre) could solve to
        // another of the sketch's solutions: a chord's end held on the
        // circle went across to its other end, the piece clicked stayed.
        solved.store(&mut self.def.entities);
        let (curve, cuts) = self.crossings(id, &solved)?;
        let kind = self.curve(id)?.kind.clone();
        let (t_at, _) = curve.closest(at);
        let (lo, hi) = curve.domain();
        if curve.is_closed() {
            if cuts.len() < 2 {
                return self.remove(&[Item::Entity(Ref::Curve(id))]);
            }
            // The cuts around the pick; the rest becomes an arc.
            let after = cuts.iter().position(|c| c.t > t_at).unwrap_or(0);
            let before = (after + cuts.len() - 1) % cuts.len();
            let (t_end, t_start) = (cuts[before].t, cuts[after].t);
            let (start, joined_start) = self.cut_end(id, &curve, &cuts[after], &solved);
            let (mut end, mut joined_end) = self.cut_end(id, &curve, &cuts[before], &solved);
            if end == start {
                // A touching curve found as two cuts a little apart, both
                // at one point: the arc does not close on it.
                end = match cuts[before].by {
                    CutBy::Curve(c) => self.point_on_crossing(curve.point(t_end), c),
                    CutBy::Point(_) => self.add_point(curve.point(t_end)),
                };
                joined_end = None;
            }
            let joined: Vec<EntityUid> = joined_start.into_iter().chain(joined_end).collect();
            self.drop_extent_constraints(id);
            if let EntityKind::Circle { center, .. } = kind {
                self.circle_symmetries_to_centers(id, center);
            }
            if matches!(
                kind,
                EntityKind::Spline { .. } | EntityKind::FittedSpline { .. }
            ) {
                // A closed spline (mitcad#783): the rest from the start
                // round to the end, across its seam when it runs over it,
                // as a spline by control points. So is one whose own two
                // ends meet (mitcad#6888).
                self.reshape(id, &curve, t_start, t_end, Some(start), Some(end))?;
                self.drop_met_ends(kind.ends());
                self.drop_idle_after_trim(&joined, &[id]);
                self.tangent_at_join(id, &curve, &cuts[after], start, joined_start, &solved);
                self.tangent_at_join(id, &curve, &cuts[before], end, joined_end, &solved);
                return Ok(());
            }
            let e = self.def.entity_mut(id).expect("a curve");
            e.kind = match kind {
                EntityKind::Circle { center, .. } => EntityKind::Arc { center, start, end },
                EntityKind::Ellipse {
                    center,
                    major,
                    minor_radius,
                } => EntityKind::EllipticalArc {
                    center,
                    major,
                    minor_radius,
                    start,
                    end,
                },
                _ => return Err("this closed curve cannot be trimmed".to_owned()),
            };
            self.drop_idle_after_trim(&joined, &[id]);
            self.tangent_at_join(id, &curve, &cuts[after], start, joined_start, &solved);
            self.tangent_at_join(id, &curve, &cuts[before], end, joined_end, &solved);
            return Ok(());
        }
        let below = cuts.iter().rev().find(|c| c.t < t_at);
        let above = cuts.iter().find(|c| c.t > t_at);
        let (old_start, old_end) = kind.ends().expect("an open curve");
        self.drop_extent_constraints(id);
        // A symmetry of the whole line or arc, as Mirror's, keeps holding
        // its old extent (mitcad#4239).
        let side = if below.is_some() || above.is_some() {
            self.whole_full_side(id, kind.clone())
        } else {
            None
        };
        let is_line = matches!(kind, EntityKind::Line { .. });
        match (below, above) {
            (None, None) => return self.remove(&[Item::Entity(Ref::Curve(id))]),
            (None, Some(cut)) => {
                // Cut off the start.
                let (p, joined) = self.cut_end(id, &curve, cut, &solved);
                self.reshape(id, &curve, cut.t, hi, Some(p), None)?;
                self.drop_if_unused(old_start);
                if let Some(side) = side {
                    self.move_joint_tangents(id, side, old_start);
                }
                self.drop_idle_after_trim(joined.as_slice(), &[id]);
                if self.tangent_at_join(id, &curve, cut, p, joined, &solved) {
                    self.drop_replaced_tangents(id, old_start);
                }
                if side.is_some() && is_line {
                    self.hold_on_line(old_start, id);
                }
            }
            (Some(cut), None) => {
                let (p, joined) = self.cut_end(id, &curve, cut, &solved);
                self.reshape(id, &curve, lo, cut.t, None, Some(p))?;
                self.drop_if_unused(old_end);
                if let Some(side) = side {
                    self.move_joint_tangents(id, side, old_end);
                }
                self.drop_idle_after_trim(joined.as_slice(), &[id]);
                if self.tangent_at_join(id, &curve, cut, p, joined, &solved) {
                    self.drop_replaced_tangents(id, old_end);
                }
                if side.is_some() && is_line {
                    self.hold_on_line(old_end, id);
                }
            }
            (Some(cut0), Some(cut1)) => {
                // Keep both ends: this curve up to t0, a new one from t1.
                let (p0, joined0) = self.cut_end(id, &curve, cut0, &solved);
                let (p1, joined1) = self.cut_end(id, &curve, cut1, &solved);
                let copy = self.id();
                let mut second = self.curve(id)?.clone();
                second.id = copy;
                self.push(second);
                self.note_piece(id, copy);
                self.reshape(copy, &curve, cut1.t, hi, Some(p1), None)?;
                self.reshape(id, &curve, lo, cut0.t, None, Some(p0))?;
                if side.is_some() {
                    // The second piece keeps the old end and its joint.
                    self.move_joint_tangents(id, copy, old_end);
                }
                match kind {
                    EntityKind::Line { .. } => {
                        self.add_constraint(ConstraintKind::Collinear { a: id, b: copy });
                    }
                    // The pieces share the centre (and an ellipse's major
                    // point); Equal keeps them on one curve, their radius or
                    // minor radius as one (mitcad#1314). An arc's full side
                    // (mitcad#4239) has an end of each piece on its circle
                    // already.
                    EntityKind::Arc { .. } if side.is_some() => {}
                    EntityKind::Arc { .. } | EntityKind::EllipticalArc { .. } => {
                        self.add_constraint(ConstraintKind::Equal { a: id, b: copy });
                    }
                    _ => {}
                }
                let joined: Vec<EntityUid> = joined0.into_iter().chain(joined1).collect();
                self.drop_idle_after_trim(&joined, &[id, copy]);
                // Tangents at the cut ends; the curve's own constraints stay
                // as they were (no end of it is gone, only split off).
                self.tangent_at_join(id, &curve, cut0, p0, joined0, &solved);
                self.tangent_at_join(copy, &curve, cut1, p1, joined1, &solved);
            }
        }
        Ok(())
    }

    /// Gives an open curve the piece `[t0, t1]` of its solved geometry,
    /// with new start or end points where given. A spline's piece is a
    /// spline by control points, so what held a tangent handle of a fit
    /// point spline goes (mitcad#6891).
    fn reshape(
        &mut self,
        id: EntityUid,
        curve: &Curve2,
        t0: f64,
        t1: f64,
        start: Option<EntityUid>,
        end: Option<EntityUid>,
    ) -> Result<(), String> {
        let kind = self.curve(id)?.kind.clone();
        let new_kind = match kind {
            EntityKind::Line {
                start: s,
                end: e,
                centerline,
            } => EntityKind::Line {
                start: start.unwrap_or(s),
                end: end.unwrap_or(e),
                centerline,
            },
            EntityKind::Arc {
                center,
                start: s,
                end: e,
            } => EntityKind::Arc {
                center,
                start: start.unwrap_or(s),
                end: end.unwrap_or(e),
            },
            EntityKind::EllipticalArc {
                center,
                major,
                minor_radius,
                start: s,
                end: e,
            } => EntityKind::EllipticalArc {
                center,
                major,
                minor_radius,
                start: start.unwrap_or(s),
                end: end.unwrap_or(e),
            },
            EntityKind::Spline { .. } | EntityKind::FittedSpline { .. } => {
                // The piece as a B-spline by control points; the ends are
                // the given points (or the old end points).
                let Curve2::Nurbs(n) = curve else {
                    return Err("not a spline".to_owned());
                };
                // A closed spline's piece may run across its seam
                // (mitcad#783). One empty once its ends snap to the knots
                // is refused, the sketch left as it was (mitcad#3402).
                let piece = if t1 < t0 {
                    n.piece_around(t0, t1)
                } else {
                    n.piece(t0, t1)
                }
                .ok_or_else(|| {
                    let curve = format!("c{}", id.0);
                    crate::said("a piece of no length", format!("{curve} has no length"))
                })?;
                // A closed spline has no ends: both are given.
                let old = kind.ends();
                let last = piece.control.len() - 1;
                let mut control = Vec::with_capacity(piece.control.len());
                for (i, c) in piece.control.iter().enumerate() {
                    control.push(match (i, start, end, old) {
                        (0, Some(p), _, _) => p,
                        (0, None, _, Some((s, _))) => s,
                        (i, _, Some(p), _) if i == last => p,
                        (i, _, None, Some((_, e))) if i == last => e,
                        _ => self.add_point(*c),
                    });
                }
                // Old inner points no other curve uses go.
                let old_inner: Vec<EntityUid> = kind
                    .points()
                    .into_iter()
                    .filter(|p| old.is_none_or(|(s, e)| *p != s && *p != e))
                    .collect();
                let kind = EntityKind::Spline {
                    degree: piece.degree as u32,
                    control,
                    weights: piece.weights.clone(),
                    knots: piece.knots.clone(),
                };
                self.def.entity_mut(id).expect("a curve").kind = kind;
                // Before any solve of the edit, which refuses a handle its
                // curve does not have.
                self.drop_handles_of_cut(id);
                for p in old_inner {
                    self.drop_if_unused(p);
                }
                return Ok(());
            }
            EntityKind::Conic {
                start: s,
                end: e,
                apex,
                ..
            } => {
                // A piece of a conic is a conic on the same curve
                // (mitcad#2236): a new shoulder where the piece's end
                // tangents meet, a Rho of its own.
                let (lo, hi) = (t0.min(t1), t0.max(t1));
                let piece = crate::conic::ConicPiece::of_curve(curve)
                    .and_then(|c| c.piece(lo, hi))
                    .ok_or_else(|| {
                        crate::said(
                            "the piece of the conic has no shoulder: it would reach the \
                             curve's asymptote or turn through half an ellipse",
                            format!("c{}: no conic piece between {lo} and {hi}", id.0),
                        )
                    })?;
                let new_apex = self.add_point(piece.apex);
                self.def.entity_mut(id).expect("a curve").kind = EntityKind::Conic {
                    start: start.unwrap_or(s),
                    end: end.unwrap_or(e),
                    apex: new_apex,
                    rho: piece.rho,
                };
                // Its Rho is the piece's own now, no longer a parameter's.
                self.def.conic_rhos.retain(|r| r.curve != id);
                // Nor its mirror image's (mitcad#6468).
                self.def.conic_links.retain(|l| l.curve != id && l.of != id);
                self.drop_if_unused(apex);
                return Ok(());
            }
            _ => return Err(format!("c{} cannot be trimmed", id.0)),
        };
        self.def.entity_mut(id).expect("a curve").kind = new_kind;
        Ok(())
    }

    /// The constraints and dimensions on the tangent handles of the fit
    /// point spline `id` go once a cut made it a spline by control points
    /// (mitcad#6891), told in the notes.
    fn drop_handles_of_cut(&mut self, id: EntityUid) {
        let lost = self.drop_lost_handles();
        if lost.is_empty() {
            return;
        }
        let said = if lost.len() == 1 {
            "a constraint or dimension on a tangent handle of the cut spline was removed: its \
             pieces are splines by control points, which have no tangent handles"
                .to_owned()
        } else {
            format!(
                "{} constraints or dimensions on tangent handles of the cut spline were removed: \
                 its pieces are splines by control points, which have no tangent handles",
                lost.len()
            )
        };
        let names: Vec<String> = lost.iter().map(ToString::to_string).collect();
        self.report.notes.push(crate::said(
            said,
            format!(
                "{} removed: c{} has no tangent handles any more",
                names.join(", "),
                id.0
            ),
        ));
    }

    /// Extends the end of a line or arc nearest `at` to the nearest curve
    /// beyond it (Extend). An arc extended all the way round
    /// becomes a circle. An end that reaches an existing point joins it
    /// (mitcad#259): the point becomes the curve's end, or holds it with a
    /// point-to-point coincident constraint when it is projected or computed
    /// (see `points.rs`); returns that point. Elsewhere the end is a new
    /// point on the curve reached.
    pub fn extend(&mut self, id: EntityUid, at: P2) -> Result<Option<EntityUid>, String> {
        // An offset's curve is first freed from its source (mitcad#1755),
        // a pattern's from its pattern (mitcad#2007), a linked Convert to
        // Curve's spline from its record (mitcad#4153; an extended piece
        // refits it).
        self.free_offsets_of(&[id])?;
        self.free_curve_fits_of(&[id], false)?;
        self.free_patterns_of(&[id]);
        self.shape_editable(id)?;
        let solved = self.solved()?;
        // The solve after the extension starts where the sketch is shown,
        // as Trim's does (mitcad#2788).
        solved.store(&mut self.def.entities);
        let curve = solved
            .curves
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("curve c{} does not exist", id.0))?;
        let kind = self.curve(id)?.kind.clone();
        let (start, end) = curve
            .ends()
            .ok_or("only lines, arcs and conics can be extended")?;
        let at_end = dist(at, end) <= dist(at, start);
        let size = sketch_size(&solved.curves) * 10.0;
        let tol = 1e-9 * size;
        // A conic runs on along its own curve (mitcad#2236): the solved
        // conic and how far its continuation goes as a conic.
        let conic = match kind {
            EntityKind::Conic { .. } => Some(
                crate::conic::ConicPiece::of_curve(&curve)
                    .ok_or_else(|| format!("c{} is not solved as a conic", id.0))?,
            ),
            _ => None,
        };
        let conic_reach = conic
            .map(|c| conic_continuation(&c, at_end, size))
            .transpose()?;
        // The extension as a curve of its own.
        let (extension, from) = match &curve {
            _ if conic_reach.is_some() => {
                let (piece, _) = conic_reach.expect("a conic");
                (piece.curve(), if at_end { end } else { start })
            }
            Curve2::Line { a, b } => {
                let d = unit(sub(*b, *a));
                if at_end {
                    (
                        Curve2::Line {
                            a: *b,
                            b: add(*b, scale(d, size)),
                        },
                        *b,
                    )
                } else {
                    (
                        Curve2::Line {
                            a: *a,
                            b: sub(*a, scale(d, size)),
                        },
                        *a,
                    )
                }
            }
            Curve2::Arc {
                center,
                radius,
                start: a0,
                end: a1,
            } => {
                let gap = TAU - (a1 - a0);
                let (s, e) = if at_end {
                    (*a1, a1 + gap)
                } else {
                    (a0 - gap, *a0)
                };
                (
                    Curve2::Arc {
                        center: *center,
                        radius: *radius,
                        start: s,
                        end: e,
                    },
                    if at_end { end } else { start },
                )
            }
            _ => return Err("only lines, arcs and conics can be extended".to_owned()),
        };
        let mut best: Option<(f64, P2, EntityUid)> = None;
        for (other, c) in &solved.curves {
            if *other == id {
                continue;
            }
            for hit in intersections(&extension, c, tol) {
                let d = dist(hit.point, from);
                // Distance along the extension.
                let along = match &extension {
                    Curve2::Line { .. } => d,
                    Curve2::Arc {
                        start: s, end: e, ..
                    } => {
                        if at_end {
                            hit.ta - s
                        } else {
                            e - hit.ta
                        }
                    }
                    // A conic's continuation: its parameter away from the
                    // end (it may bend back toward it).
                    Curve2::Nurbs(_) if conic.is_some() => {
                        if at_end {
                            hit.ta
                        } else {
                            1.0 - hit.ta
                        }
                    }
                    _ => d,
                };
                if along > 1e-9 && best.is_none_or(|(b, ..)| along < b) {
                    best = Some((along, hit.point, *other));
                }
            }
        }
        let Some((_, point, target)) = best else {
            return Err("nothing to extend to".to_owned());
        };
        let (old_start, old_end) = kind.ends().expect("open");
        let moved = if at_end { old_end } else { old_start };
        // The conic's parameter range up to the curve reached.
        let conic_range = match (conic, conic_reach) {
            (Some(c), Some((_, far))) => {
                let t = if at_end {
                    crate::conic::parameter_of(c.start, c.apex, c.end, c.rho, point, 1.0, far)
                } else {
                    crate::conic::parameter_of(c.start, c.apex, c.end, c.rho, point, far, 0.0)
                };
                Some(if at_end { (0.0, t) } else { (t, 1.0) })
            }
            _ => None,
        };
        self.drop_extent_constraints(id);
        let is_line = matches!(kind, EntityKind::Line { .. });
        // A full turn closes the arc.
        if let (EntityKind::Arc { center, .. }, true) = (
            &kind,
            dist(point, if at_end { start } else { end }) <= tol * 10.0,
        ) {
            let radius = dist(self.at(*center)?, point);
            let center = *center;
            // A symmetry of the whole arc keeps holding the arc as it was
            // (mitcad#4239), the circle on its circle.
            let side = self.whole_full_side(id, kind.clone());
            self.def.entity_mut(id).expect("a curve").kind = EntityKind::Circle {
                center,
                radius,
                start: 0.0,
            };
            if let Some(side) = side {
                self.add_constraint(ConstraintKind::Equal { a: id, b: side });
                self.move_joint_tangents(id, side, old_start);
                self.move_joint_tangents(id, side, old_end);
            }
            self.drop_if_unused(old_start);
            self.drop_if_unused(old_end);
            return Ok(None);
        }
        let reached = self.point_reached(point, &solved.points, target, id, tol * 10.0);
        // The end point stays, with the constraints and dimensions on it
        // (mitcad#362), when this curve alone uses it and the extension
        // joins no existing point; only the extent constraints went above.
        let keeps = !matches!(reached, Some((_, true)))
            && self.users(moved) == [id]
            && self.mergeable_point(moved)
            && self.def.entity(moved).is_some_and(|e| !e.fixed);
        if keeps {
            // A symmetry of the whole line or arc keeps holding it as it was
            // (mitcad#4239): its full side ends at a new point where the
            // moved end was.
            let full_side = if self.whole_symmetries(id).is_empty() {
                None
            } else {
                let mut side = kind.clone();
                let q = self.add_point(if at_end { end } else { start });
                side.replace_point(moved, q);
                match self.whole_full_side(id, side) {
                    Some(_) => Some(q),
                    None => {
                        self.drop_if_unused(q);
                        None
                    }
                }
            };
            if let Some(e) = self.def.entity_mut(moved) {
                e.kind = EntityKind::Point { at: point };
            }
            // A conic gets the longer piece's shoulder and Rho.
            if let Some((t0, t1)) = conic_range {
                self.reshape(id, &curve, t0, t1, None, None)?;
            }
            let on = match reached {
                Some((q, _)) => self.computing_offset(q).is_none().then_some(Ref::Point(q)),
                None => (self.computing_offset(target).is_none()).then_some(Ref::Curve(target)),
            };
            if let Some(entity) = on {
                self.add_constraint(ConstraintKind::Coincident {
                    point: Ref::Point(moved),
                    entity,
                });
            }
            // Dimensions of the moved end measure the new place.
            let mut after = solved.clone();
            after.points.insert(moved, point);
            if let Some(Curve2::Line { a, b }) = after.curves.get_mut(&id) {
                *(if at_end { b } else { a }) = point;
            }
            self.remeasure_dimensions_on(moved, &after);
            if let Some(q) = full_side.filter(|_| is_line) {
                self.hold_on_line(q, id);
            }
            return Ok(reached.map(|(q, _)| q));
        }
        let p = match reached {
            Some((q, true)) => q,
            Some((q, false)) => {
                let p = self.add_point(point);
                if self.computing_offset(q).is_none() {
                    self.add_constraint(ConstraintKind::Coincident {
                        point: Ref::Point(p),
                        entity: Ref::Point(q),
                    });
                }
                p
            }
            None => self.point_on_crossing(point, target),
        };
        let (s, e) = if at_end {
            (None, Some(p))
        } else {
            (Some(p), None)
        };
        let (lo, hi) = conic_range.unwrap_or_else(|| curve.domain());
        // A symmetry of the whole line or arc keeps holding it as it was
        // (mitcad#4239).
        let side = self.whole_full_side(id, kind.clone());
        self.reshape(id, &curve, lo, hi, s, e)?;
        self.drop_if_unused(moved);
        if let Some(side) = side {
            self.move_joint_tangents(id, side, moved);
        }
        if side.is_some() && is_line {
            self.hold_on_line(moved, id);
        }
        Ok(reached.map(|(q, _)| q))
    }

    // Fillet and chamfer.

    /// The corner of two lines: their shared point, or where they meet; the
    /// end of each line at the corner and the direction from the corner
    /// along each line.
    fn corner(&self, a: EntityUid, b: EntityUid) -> Result<Corner, String> {
        let ends = |l: EntityUid| -> Result<(EntityUid, EntityUid), String> {
            match self.curve(l)?.kind {
                EntityKind::Line { start, end, .. } => Ok((start, end)),
                ref other => Err(crate::said(
                    not_a_line(other),
                    format!("c{} is not a line", l.0),
                )),
            }
        };
        let (a0, a1) = ends(a)?;
        let (b0, b1) = ends(b)?;
        let (pa0, pa1, pb0, pb1) = (self.at(a0)?, self.at(a1)?, self.at(b0)?, self.at(b1)?);
        let (da, db) = (sub(pa1, pa0), sub(pb1, pb0));
        let denom = cross(da, db);
        if denom.abs() <= 1e-12 * norm(da) * norm(db) {
            return Err("the lines are parallel".to_owned());
        }
        let s = cross(sub(pb0, pa0), db) / denom;
        let point = add(pa0, scale(da, s));
        // The end of each line nearer the corner.
        let near = |p0: EntityUid, p1: EntityUid, q0: P2, q1: P2| {
            if dist(q0, point) <= dist(q1, point) {
                (p0, q1)
            } else {
                (p1, q0)
            }
        };
        let (end_a, far_a) = near(a0, a1, pa0, pa1);
        let (end_b, far_b) = near(b0, b1, pb0, pb1);
        Ok(Corner {
            point,
            end_a,
            end_b,
            dir_a: unit(sub(far_a, point)),
            dir_b: unit(sub(far_b, point)),
            len_a: dist(far_a, point),
            len_b: dist(far_b, point),
        })
    }

    /// Keeps the sharp corner of a fillet or chamfer as a point on both
    /// lines (a virtual sharp): the lines' shared end point when they
    /// had one, else a new point. Constraints on it stay, and a length
    /// dimension of either line becomes the distance from its far end to
    /// the corner, so the dimensions mean what they did. Constraints that
    /// hold a line's middle or its length move to the line between its
    /// far end and the corner ([`SketchEdit::keep_full_side`],
    /// mitcad#4086).
    fn keep_corner(&mut self, corner: &Corner, a: EntityUid, b: EntityUid) -> EntityUid {
        let shared = corner.end_a == corner.end_b && self.def.entity(corner.end_a).is_some();
        let p = if shared {
            let p = corner.end_a;
            if let Some(EntityKind::Point { at }) = self.def.entity_mut(p).map(|e| &mut e.kind) {
                *at = corner.point;
            }
            p
        } else {
            let p = self.add_point(corner.point);
            for (line, old) in [(a, corner.end_a), (b, corner.end_b)] {
                // A full side kept at an earlier corner of the line ends
                // at this corner now (mitcad#4086).
                self.move_full_sides(line, old, p);
                self.drop_if_unused(old);
            }
            p
        };
        for line in [a, b] {
            self.add_constraint(ConstraintKind::Coincident {
                point: Ref::Point(p),
                entity: Ref::Curve(line),
            });
            let far = match self.def.entity(line).map(|e| &e.kind) {
                Some(EntityKind::Line { start, end, .. }) => {
                    let (s, e) = (*start, *end);
                    let near_end = self
                        .at(e)
                        .ok()
                        .zip(self.at(s).ok())
                        .is_some_and(|(pe, ps)| dist(pe, corner.point) < dist(ps, corner.point));
                    if near_end { s } else { e }
                }
                _ => continue,
            };
            for d in &mut self.def.dimensions {
                if d.kind == (DimensionKind::Length { line }) {
                    d.kind = DimensionKind::Distance {
                        a: Ref::Point(far),
                        b: Ref::Point(p),
                    };
                }
            }
            self.keep_full_side(line, far, p);
        }
        p
    }

    /// Keeps what constraints hold of a line's whole extent when a fillet
    /// or chamfer trims it at a corner (mitcad#4086): a Midpoint on it, its
    /// midpoint named by another constraint (`c4:mid`), an Equal length,
    /// a Symmetric of the line as a curve and an Equal Spacing anchor at
    /// its middle. They move to a new construction line from the line's
    /// `far` end to the kept `corner` (the full side), so that they hold
    /// what they held before the trim: the line's points and the points
    /// they hold stay where they were, and the sketch keeps its degrees of
    /// freedom (the full side's ends are points the sketch has). The full
    /// side is made only when a constraint needs it. A later fillet or
    /// chamfer at the line's other corner keeps that corner on the far end
    /// (the shared point stays, [`SketchEdit::move_full_sides`] otherwise),
    /// so the full side runs between the two kept corners.
    fn keep_full_side(&mut self, line: EntityUid, far: EntityUid, corner: EntityUid) {
        let held: Vec<usize> = (0..self.def.constraints.len())
            .filter(|&i| carry_extent(&mut self.def.constraints[i].kind.clone(), line, line))
            .collect();
        // A dimension from its midpoint (mitcad#4587) is carried the same
        // way.
        let measured: Vec<usize> = (0..self.def.dimensions.len())
            .filter(|&i| self.def.dimensions[i].kind.holds_middle_of(line))
            .collect();
        if held.is_empty() && measured.is_empty() {
            return;
        }
        let forward = matches!(
            self.def.entity(line).map(|e| &e.kind),
            Some(EntityKind::Line { start, .. }) if *start == far
        );
        let (start, end) = if forward {
            (far, corner)
        } else {
            (corner, far)
        };
        let side = self.id();
        let mut entity = Entity::new(
            side,
            EntityKind::Line {
                start,
                end,
                centerline: false,
            },
        );
        entity.construction = true;
        self.push(entity);
        self.note_piece(line, side);
        for i in held {
            carry_extent(&mut self.def.constraints[i].kind, line, side);
        }
        for i in measured {
            for r in self.def.dimensions[i].kind.positions_mut() {
                if *r == Ref::Mid(line) {
                    *r = Ref::Mid(side);
                }
            }
        }
    }

    /// Moves the full sides of `line` ([`SketchEdit::keep_full_side`])
    /// that end at its old end `old` to the new corner point `new`: a
    /// fillet or chamfer at a corner whose lines share no end replaces the
    /// ends there with one new point (mitcad#4086). A full side is a
    /// construction line from `old` to a point on `line` (its other end or
    /// a point held on it). A distance dimension from `old` to such a point
    /// (a length dimension an earlier corner of the line made a distance)
    /// moves with them, so it is not lost with the old end.
    fn move_full_sides(&mut self, line: EntityUid, old: EntityUid, new: EntityUid) {
        let line_ends = match self.def.entity(line).map(|e| &e.kind) {
            Some(EntityKind::Line { start, end, .. }) => [*start, *end],
            _ => return,
        };
        let on_line = |q: EntityUid| {
            line_ends.contains(&q)
                || self.def.constraints.iter().any(|c| {
                    c.kind
                        == ConstraintKind::Coincident {
                            point: Ref::Point(q),
                            entity: Ref::Curve(line),
                        }
                })
        };
        let sides: Vec<EntityUid> = self
            .def
            .entities
            .iter()
            .filter(|e| e.construction && e.id != line)
            .filter_map(|e| match e.kind {
                EntityKind::Line { start, end, .. } if start == old => Some((e.id, end)),
                EntityKind::Line { start, end, .. } if end == old => Some((e.id, start)),
                _ => None,
            })
            .filter(|&(_, other)| on_line(other))
            .map(|(id, _)| id)
            .collect();
        let distances: Vec<usize> = (0..self.def.dimensions.len())
            .filter(|&i| match self.def.dimensions[i].kind {
                DimensionKind::Distance {
                    a: Ref::Point(a),
                    b: Ref::Point(b),
                } if a == old => on_line(b),
                DimensionKind::Distance {
                    a: Ref::Point(a),
                    b: Ref::Point(b),
                } if b == old => on_line(a),
                _ => false,
            })
            .collect();
        for side in sides {
            self.move_end(side, old, new);
        }
        for i in distances {
            if let DimensionKind::Distance { a, b } = &mut self.def.dimensions[i].kind {
                for end in [a, b] {
                    if *end == Ref::Point(old) {
                        *end = Ref::Point(new);
                    }
                }
            }
        }
    }

    /// Replaces a line's end at a corner with a new point.
    fn move_end(&mut self, line: EntityUid, old: EntityUid, new: EntityUid) {
        let e = self.def.entity_mut(line).expect("a line");
        e.kind.replace_point(old, new);
    }

    /// The symmetries that hold the curve `id` whole: a Symmetric with the
    /// curve itself on one side, as Mirror holds a copied line, circle or
    /// arc (mitcad#3491). Their places in the constraints.
    fn whole_symmetries(&self, id: EntityUid) -> Vec<usize> {
        (0..self.def.constraints.len())
            .filter(|&i| {
                matches!(self.def.constraints[i].kind,
                    ConstraintKind::Symmetric { a, b, .. }
                        if a == Ref::Curve(id) || b == Ref::Curve(id))
            })
            .collect()
    }

    /// Keeps what a symmetry of the whole line or arc `id` holds when Trim
    /// or Extend changes its extent (mitcad#4239, GitHub
    /// mitcad/Mitcad#1469): the symmetry moves to a new construction curve
    /// `kind`, the line or arc as it was (its full side, as Sketch Fillet's
    /// of a line, mitcad#4086). So the mirrored copy stays where it was and
    /// stays held, and only the clicked curve changes. Made only when such
    /// a symmetry holds the curve; returns it.
    fn whole_full_side(&mut self, id: EntityUid, mut kind: EntityKind) -> Option<EntityUid> {
        match &mut kind {
            EntityKind::Line { centerline, .. } => *centerline = false,
            EntityKind::Arc { .. } => {}
            _ => return None,
        }
        let held = self.whole_symmetries(id);
        if held.is_empty() {
            return None;
        }
        let side = self.id();
        let mut entity = Entity::new(side, kind);
        entity.construction = true;
        self.push(entity);
        self.note_piece(id, side);
        for i in held {
            if let ConstraintKind::Symmetric { a, b, .. } = &mut self.def.constraints[i].kind {
                for r in [a, b] {
                    if *r == Ref::Curve(id) {
                        *r = Ref::Curve(side);
                    }
                }
            }
        }
        Some(side)
    }

    /// A circle that Trim makes an arc keeps what a symmetry of the whole
    /// circle held (mitcad#4239): its center's symmetry with the other
    /// curve's center, and an Equal of their radii where the symmetry held
    /// the radii. A symmetry of an arc and a circle holds nothing in the
    /// solve, which refuses it.
    fn circle_symmetries_to_centers(&mut self, id: EntityUid, center: EntityUid) {
        for i in self.whole_symmetries(id) {
            let ConstraintKind::Symmetric {
                a, b, axis, radii, ..
            } = self.def.constraints[i].kind
            else {
                continue;
            };
            let other = if a == Ref::Curve(id) {
                b.uid()
            } else {
                a.uid()
            };
            let other_center = match self.def.entity(other).map(|e| &e.kind) {
                Some(EntityKind::Circle { center, .. } | EntityKind::Arc { center, .. }) => *center,
                _ => continue,
            };
            let (a, b) = if a == Ref::Curve(id) {
                (center, other_center)
            } else {
                (other_center, center)
            };
            self.def.constraints[i].kind = ConstraintKind::Symmetric {
                a: Ref::Point(a),
                b: Ref::Point(b),
                axis,
                radii: true,
                centres: true,
            };
            if radii {
                self.add_constraint(ConstraintKind::Equal { a: id, b: other });
            }
        }
    }

    /// Moves a tangent or smooth between `id` and a curve that ends at
    /// `point`, an old end that `id` no longer has, to `to`, the curve that
    /// keeps that end (a full side or the second piece of a split,
    /// mitcad#4239): it held the joint there, which `to` still has. Left on
    /// `id`, it would hold the other curve tangent to a circle or line that
    /// passes through its end anyway, an equation the solve finds
    /// redundant.
    fn move_joint_tangents(&mut self, id: EntityUid, to: EntityUid, point: EntityUid) {
        let ends_at = |this: &Self, c: EntityUid| {
            this.def
                .entity(c)
                .is_some_and(|e| e.kind.points().contains(&point))
        };
        if ends_at(self, id) || !ends_at(self, to) {
            return;
        }
        let moved: Vec<usize> = (0..self.def.constraints.len())
            .filter(|&i| match self.def.constraints[i].kind {
                ConstraintKind::Tangent { a, b, .. } | ConstraintKind::Smooth { a, b, .. } => {
                    (a == id && ends_at(self, b)) || (b == id && ends_at(self, a))
                }
                _ => false,
            })
            .collect();
        for i in moved {
            if let ConstraintKind::Tangent { a, b, .. } | ConstraintKind::Smooth { a, b, .. } =
                &mut self.def.constraints[i].kind
            {
                for c in [a, b] {
                    if *c == id {
                        *c = to;
                    }
                }
            }
        }
    }

    /// Holds the old end `point` of a line whose full side Trim or Extend
    /// made ([`SketchEdit::whole_full_side`]) on the line, so that the
    /// line runs along its full side as before (the end at the other side
    /// is shared), unless the sketch holds it there already (a collinear
    /// curve ending at it).
    fn hold_on_line(&mut self, point: EntityUid, line: EntityUid) {
        self.add_if_nothing_repeats(ConstraintKind::coincident(point, Ref::Curve(line)));
    }

    /// Adds a constraint unless the sketch then has more conflicts or
    /// redundant items than before; whether it was added.
    fn add_if_nothing_repeats(&mut self, kind: ConstraintKind) -> bool {
        let Ok(before) = self.solved() else {
            return false;
        };
        let id = self.add_constraint(kind);
        let safe = self.solved().is_ok_and(|after| {
            after.status.conflicts.len() <= before.status.conflicts.len()
                && after.status.redundant.len() <= before.status.redundant.len()
        });
        if !safe {
            self.def.constraints.retain(|c| c.id != id);
            self.report.constraints.retain(|k| *k != id);
        }
        safe
    }

    /// The value (mm or rad) a command value has now.
    pub(crate) fn value_of(
        &self,
        value: &ValueInput,
        unit: crate::expr::Unit,
    ) -> Result<f64, String> {
        match value {
            ValueInput::Number(n) => Ok(*n),
            ValueInput::Name(text) => self
                .params
                .table()
                .evaluate(text, unit)
                .map(|q| q.value)
                .map_err(|e| e.to_string()),
        }
    }

    /// Rounds the corner of two lines with an arc of `radius` tangent to
    /// both (sketch Fillet), dimensioned by its radius. The corner
    /// stays as a point on both lines, as in [`SketchEdit::chamfer`].
    /// A pair with a circular arc, conic or elliptical arc is rounded at
    /// the point where the curves end together (mitcad#1192, mitcad#2255,
    /// mitcad#3233).
    pub fn fillet(
        &mut self,
        a: EntityUid,
        b: EntityUid,
        radius: &ValueInput,
    ) -> Result<EntityUid, String> {
        // Offsets' curves are first freed from their sources (mitcad#1755),
        // patterns' from their patterns (mitcad#2007), linked Convert to
        // Curve records unlinked (mitcad#4153).
        self.free_offsets_of(&[a, b])?;
        self.free_curve_fits_of(&[a, b], true)?;
        self.free_patterns_of(&[a, b]);
        self.shape_editable(a)?;
        self.shape_editable(b)?;
        let r = self.fillet_radius(radius)?;
        let arc = if self.is_line(a) && self.is_line(b) {
            self.fillet_arc(a, b, None, r)?
        } else {
            let at = self.corner_point_of(a, b)?;
            if !self.is_fillet_corner(a, b, at)? {
                return Err(format!(
                    "c{} and c{} are tangent at p{}: there is no corner to round",
                    a.0, b.0, at.0
                ));
            }
            self.check_fillets_fit(&[(a, b, Some(at))], r)?;
            self.fillet_arc(a, b, Some(at), r)?
        };
        self.add_dimension(
            DimensionKind::Radius { curve: arc },
            Some(radius),
            false,
            Some("fillet radius"),
        )?;
        Ok(arc)
    }

    /// The value of a fillet's radius, which must be positive.
    fn fillet_radius(&self, radius: &ValueInput) -> Result<f64, String> {
        let r = self.value_of(radius, crate::expr::Unit::MM)?;
        if !(r.is_finite() && r > 0.0) {
            return Err(format!("the fillet radius must be positive, got {r}"));
        }
        Ok(r)
    }

    /// Rounds several corners at once (mitcad#867): every corner where two
    /// of `curves` end at one point, and every one of `points` that ends
    /// exactly two lines (construction lines count only among
    /// construction lines, so a rectangle's diagonal does not spoil its
    /// corners). Circular arcs and conics count as lines do. Each
    /// corner gets an arc of `radius` as in [`SketchEdit::fillet`]; the
    /// first arc has the radius dimension and the others are Equal to it,
    /// so the one dimension drives them all. Two ends held
    /// together, as Trim leaves them, are a corner too, and both stay
    /// (mitcad#8174). Two lines alone whose ends are neither shared nor
    /// held are one corner where they meet. The arcs are returned in the
    /// order of the corners.
    pub fn fillet_corners(
        &mut self,
        curves: &[EntityUid],
        points: &[EntityUid],
        radius: &ValueInput,
    ) -> Result<Vec<EntityUid>, String> {
        let r = self.fillet_radius(radius)?;
        let corners = self.corners_of(curves, points, false)?;
        // Offsets' curves are first freed from their sources (mitcad#1755).
        let rounded: Vec<EntityUid> = corners.iter().flat_map(|&(a, b, _)| [a, b]).collect();
        self.free_offsets_of(&rounded)?;
        // Linked Convert to Curve records unlinked (mitcad#4153).
        self.free_curve_fits_of(&rounded, true)?;
        // Patterns' curves from their patterns (mitcad#2007).
        self.free_patterns_of(&rounded);
        for &(a, b, _) in &corners {
            self.shape_editable(a)?;
            self.shape_editable(b)?;
        }
        if let [(a, b, None)] = corners[..] {
            // Two lines that meet where they would cross.
            return Ok(vec![self.fillet(a, b, radius)?]);
        }
        self.check_fillets_fit(&corners, r)?;
        let mut arcs = Vec::with_capacity(corners.len());
        for &(a, b, at) in &corners {
            arcs.push(self.fillet_arc(a, b, at, r)?);
        }
        self.add_dimension(
            DimensionKind::Radius { curve: arcs[0] },
            Some(radius),
            false,
            Some("fillet radius"),
        )?;
        for &arc in &arcs[1..] {
            self.add_constraint(ConstraintKind::Equal { a: arcs[0], b: arc });
        }
        Ok(arcs)
    }

    /// A rectangle (as [`SketchEdit::rectangle`]) with its four corners
    /// rounded by `radius` (mitcad#867), as [`SketchEdit::fillet_corners`]
    /// rounds them: one radius dimension and the arcs Equal. Returns the
    /// four lines and the four arcs. A radius of half the shorter side or
    /// more is refused.
    pub fn rounded_rectangle(
        &mut self,
        mode: super::tools::RectangleMode,
        construction: bool,
        radius: &ValueInput,
    ) -> Result<(Vec<EntityUid>, Vec<EntityUid>), String> {
        let r = self.fillet_radius(radius)?;
        let lines = self.rectangle(mode, construction)?;
        let mut shorter = f64::INFINITY;
        for &l in &lines {
            let (s, e) = self.line_ends(l)?;
            shorter = shorter.min(dist(self.at(s)?, self.at(e)?));
        }
        if r >= shorter / 2.0 {
            return Err(format!(
                "the corner radius {} mm must be less than half the shorter side ({} mm)",
                short(r),
                short(shorter / 2.0)
            ));
        }
        let arcs = self.fillet_corners(&lines, &[], radius)?;
        Ok((lines, arcs))
    }

    /// The ends of a line, or why it is not one.
    fn line_ends(&self, id: EntityUid) -> Result<(EntityUid, EntityUid), String> {
        match self.curve(id)?.kind {
            EntityKind::Line { start, end, .. } => Ok((start, end)),
            _ => Err(format!(
                "c{} is not a line: Sketch Fillet rounds corners of lines",
                id.0
            )),
        }
    }

    /// Whether a curve is a line.
    fn is_line(&self, id: EntityUid) -> bool {
        matches!(
            self.def.entity(id).map(|e| &e.kind),
            Some(EntityKind::Line { .. })
        )
    }

    fn is_conic(&self, id: EntityUid) -> bool {
        self.def
            .entity(id)
            .is_some_and(|e| matches!(e.kind, EntityKind::Conic { .. }))
    }

    /// The ends of a curve whose corners Sketch Fillet rounds: a line, a
    /// circular arc (mitcad#1192), a conic (mitcad#2255) or an elliptical
    /// arc (mitcad#3233).
    fn fillet_ends(&self, id: EntityUid) -> Result<(EntityUid, EntityUid), String> {
        match &self.curve(id)?.kind {
            kind if can_fillet(kind) => Ok(kind.ends().expect("open curve")),
            _ => Err(not_filleted(id)),
        }
    }

    /// The point where two curves end together, the corner of an arc's
    /// fillet (mitcad#1192).
    fn corner_point_of(&self, a: EntityUid, b: EntityUid) -> Result<EntityUid, String> {
        let (a0, a1) = self.fillet_ends(a)?;
        let (b0, b1) = self.fillet_ends(b)?;
        let mut shared: Vec<EntityUid> = [a0, a1]
            .into_iter()
            .filter(|p| *p == b0 || *p == b1)
            .collect();
        shared.dedup();
        if shared.is_empty() {
            // Two ends held together at one place (mitcad#1192).
            shared = [a0, a1]
                .into_iter()
                .filter(|&p| [b0, b1].into_iter().any(|q| self.held_ends(p, q, a, b)))
                .collect();
        }
        match shared[..] {
            [p] => Ok(p),
            [] => Err(format!(
                "c{} and c{} do not end at one point: an arc is rounded where it ends \
                 together with the other curve",
                a.0, b.0
            )),
            _ => Err(format!(
                "c{} and c{} end together at p{} and p{}: pick the corner point to round",
                a.0, b.0, shared[0].0, shared[1].0
            )),
        }
    }

    /// Whether the end `p` of the curve `x` and the end `q` of the curve
    /// `y` are one corner although they are two points (mitcad#1192), as a
    /// Trim or an import leaves them: at the same place (within [`GAP`])
    /// and held together by a point-to-point coincident, or by a
    /// point-on-curve of one end on the other curve.
    fn held_ends(&self, p: EntityUid, q: EntityUid, x: EntityUid, y: EntityUid) -> bool {
        let near = matches!((self.at(p), self.at(q)), (Ok(a), Ok(b)) if dist(a, b) <= GAP);
        p != q
            && x != y
            && near
            && self.def.constraints.iter().any(|c| {
                c.active
                    && match c.kind {
                        ConstraintKind::Coincident {
                            point: Ref::Point(point),
                            entity: Ref::Point(other),
                        } => (point == p && other == q) || (point == q && other == p),
                        ConstraintKind::Coincident {
                            point: Ref::Point(point),
                            entity: Ref::Curve(on),
                        } => (point == p && on == y) || (point == q && on == x),
                        _ => false,
                    }
            })
    }

    /// The other side of a corner at the end `p` of `x` that no other
    /// curve shares (mitcad#1192): another fillet curve whose end is held
    /// to `p` ([`SketchEdit::held_ends`]), with that end. At least one
    /// is curved unless `lines` (Sketch Chamfer's corners, mitcad#3942,
    /// where two lines held together are a corner too), and both are
    /// drawn or both construction.
    fn held_partner(
        &self,
        p: EntityUid,
        x: EntityUid,
        lines: bool,
    ) -> Option<(EntityUid, EntityUid)> {
        let entity = self.def.entity(x)?;
        let curved_x = !self.is_line(x);
        self.def.entities.iter().find_map(|e| {
            if e.construction != entity.construction
                || !can_fillet(&e.kind)
                || (!curved_x && !lines && matches!(e.kind, EntityKind::Line { .. }))
            {
                return None;
            }
            let (s, t) = e.kind.ends()?;
            [s, t]
                .into_iter()
                .find(|&q| self.held_ends(p, q, x, e.id))
                .map(|q| (e.id, q))
        })
    }

    /// The other line of a corner of two lines at the end `p` of the line
    /// `x` that no other curve shares, with its end held to `p`
    /// ([`SketchEdit::held_ends`]), as Trim leaves it (mitcad#8174). With
    /// `among` only those curves count. None where a third curve ends too:
    /// that place is no corner of two.
    fn held_line(
        &self,
        p: EntityUid,
        x: EntityUid,
        among: Option<&[EntityUid]>,
    ) -> Option<(EntityUid, EntityUid)> {
        match self.ends_together(p, x, among)[..] {
            [_, (y, q)] if q != p && self.is_line(y) => Some((y, q)),
            _ => None,
        }
    }

    /// The curves, drawn or construction as `x` is, that end at one place
    /// with the end `p` of `x`, each with its end there and `x` first: those
    /// that share a point, and those whose ends are held to one of these
    /// ([`SketchEdit::held_ends`]). With `among` only those curves count.
    fn ends_together(
        &self,
        p: EntityUid,
        x: EntityUid,
        among: Option<&[EntityUid]>,
    ) -> Vec<(EntityUid, EntityUid)> {
        let mut found = vec![(x, p)];
        let Some(entity) = self.def.entity(x) else {
            return found;
        };
        let mut next = 0;
        while let Some(&(curve, at)) = found.get(next) {
            next += 1;
            for e in &self.def.entities {
                if e.construction != entity.construction
                    || among.is_some_and(|curves| !curves.contains(&e.id))
                    || found.iter().any(|&(f, _)| f == e.id)
                {
                    continue;
                }
                let Some((s, t)) = e.kind.ends() else {
                    continue;
                };
                if let Some(q) = [s, t]
                    .into_iter()
                    .find(|&q| q == at || self.held_ends(at, q, curve, e.id))
                {
                    found.push((e.id, q));
                }
            }
        }
        found
    }

    /// The end of `curve` at the corner `at` of `curve` and `other`: `at`
    /// itself, or the end of `curve` held to it ([`SketchEdit::held_ends`]).
    fn corner_end(
        &self,
        curve: EntityUid,
        other: EntityUid,
        at: EntityUid,
    ) -> Result<EntityUid, String> {
        let (s, e) = self.fillet_ends(curve)?;
        if s == at || e == at {
            return Ok(at);
        }
        [s, e]
            .into_iter()
            .find(|&q| self.held_ends(at, q, other, curve))
            .ok_or_else(|| {
                crate::said(
                    "the point is not an end of the curve",
                    format!("p{} is no end of c{}", at.0, curve.0),
                )
            })
    }

    /// The corner at `at` where the curves `a` and `b` (lines or circular
    /// arcs) end together, or where an end of one is held to `at`, the end
    /// of the other: its place and both curves as they leave it.
    fn fillet_legs(
        &self,
        a: EntityUid,
        b: EntityUid,
        at: EntityUid,
    ) -> Result<(P2, Leg, Leg), String> {
        let corner = self.at(at)?;
        let (end_a, end_b) = (self.corner_end(a, b, at)?, self.corner_end(b, a, at)?);
        Ok((
            corner,
            self.fillet_leg(a, end_a, corner)?,
            self.fillet_leg(b, end_b, corner)?,
        ))
    }

    /// A fillet leg as it leaves its end `at` (at `corner`).
    fn fillet_leg(&self, curve: EntityUid, at: EntityUid, corner: P2) -> Result<Leg, String> {
        let not_an_end = || {
            crate::said(
                "the point is not an end of the curve",
                format!("p{} is no end of c{}", at.0, curve.0),
            )
        };
        match self.curve(curve)?.kind {
            EntityKind::Line { start, end, .. } => {
                let far = match (start == at, end == at) {
                    (true, _) => end,
                    (_, true) => start,
                    _ => return Err(not_an_end()),
                };
                let far = self.at(far)?;
                Ok(Leg::Line {
                    dir: unit(sub(far, corner)),
                    len: dist(far, corner),
                })
            }
            EntityKind::Arc { center, start, end } => {
                // Counter-clockwise from its start, clockwise from its end.
                let ccw = match (start == at, end == at) {
                    (true, _) => true,
                    (_, true) => false,
                    _ => return Err(not_an_end()),
                };
                let c = self.at(center)?;
                let (s, e) = (sub(self.at(start)?, c), sub(self.at(end)?, c));
                let mut sweep = cross(s, e).atan2(dot(s, e));
                if sweep <= 0.0 {
                    sweep += TAU;
                }
                Ok(Leg::Arc {
                    center: c,
                    radius: dist(corner, c),
                    ccw,
                    sweep,
                })
            }
            EntityKind::Conic {
                start,
                end,
                apex,
                rho,
            } => {
                if at != start && at != end {
                    return Err(not_an_end());
                }
                let rho = self
                    .def
                    .conic_rho(curve)
                    .and_then(|id| self.params.value(id))
                    .unwrap_or(rho);
                Ok(Leg::Conic {
                    from_start: at == start,
                    piece: crate::conic::ConicPiece {
                        start: self.at(start)?,
                        apex: self.at(apex)?,
                        end: self.at(end)?,
                        rho,
                    },
                })
            }
            // On its ellipse, as the solve has it (mitcad#3233).
            EntityKind::EllipticalArc {
                center,
                major,
                minor_radius,
                start,
                end,
            } => {
                if at != start && at != end {
                    return Err(not_an_end());
                }
                let (c, axis) = (self.at(center)?, sub(self.at(major)?, self.at(center)?));
                let (a, u) = (norm(axis), unit(axis));
                let param = |p: P2| {
                    let d = sub(p, c);
                    (dot(d, perp(u)) / minor_radius).atan2(dot(d, u) / a)
                };
                let t0 = param(self.at(start)?);
                Ok(Leg::Ellipse {
                    center: c,
                    major: a,
                    minor: minor_radius,
                    rotation: axis[1].atan2(axis[0]),
                    start: t0,
                    end: super::geometry::angle_after(t0, param(self.at(end)?)),
                    from_start: at == start,
                })
            }
            _ => Err(not_filleted(curve)),
        }
    }

    /// Whether the curves `a` and `b` that end together at `at` make a
    /// corner to round: lines not in line, curves not tangent there.
    fn is_fillet_corner(&self, a: EntityUid, b: EntityUid, at: EntityUid) -> Result<bool, String> {
        if self.is_line(a) && self.is_line(b) {
            return Ok(self.corner(a, b).is_ok());
        }
        let (corner, leg_a, leg_b) = self.fillet_legs(a, b, at)?;
        Ok(is_corner(corner, &leg_a, &leg_b))
    }

    /// The corners (pairs of lines or circular arcs, with the point where
    /// they end together) that `curves` and `points` name for
    /// [`SketchEdit::fillet_corners`], each once. Two ends held together
    /// are a corner too ([`SketchEdit::held_partner`],
    /// [`SketchEdit::held_line`]). For a `chamfer` (mitcad#3942) a point's
    /// refusal names the corner of two lines.
    fn corners_of(
        &self,
        curves: &[EntityUid],
        points: &[EntityUid],
        chamfer: bool,
    ) -> Result<Vec<FilletCorner>, String> {
        let mut lines: Vec<EntityUid> = Vec::new();
        for &c in curves {
            self.fillet_ends(c)?;
            if !lines.contains(&c) {
                lines.push(c);
            }
        }
        let mut corners: Vec<FilletCorner> = Vec::new();
        let mut at: Vec<EntityUid> = Vec::new();
        // Where two of the curves of one kind end together (a construction
        // diagonal at a rectangle's corner is no part of the corner); a
        // point where three or more of them end is no corner of two.
        let construction = |l: EntityUid| self.def.entity(l).is_some_and(|e| e.construction);
        let mut ending: BTreeMap<(EntityUid, bool), Vec<EntityUid>> = BTreeMap::new();
        for &l in &lines {
            let (s, e) = self.fillet_ends(l)?;
            for p in [s, e] {
                let list = ending.entry((p, construction(l))).or_default();
                if !list.contains(&l) {
                    list.push(l);
                }
            }
        }
        for &l in &lines {
            let (s, e) = self.fillet_ends(l)?;
            for p in [s, e] {
                let list = &ending[&(p, construction(l))];
                if list.len() > 2 {
                    return Err(format!(
                        "{} of the curves end at p{}: pick the corners of two curves",
                        list.len(),
                        p.0
                    ));
                }
                if list.len() == 2 && list[0] == l && !at.contains(&p) {
                    // Lines in line (a line drawn in two) and curves
                    // tangent where they meet make no corner.
                    if self.is_fillet_corner(list[0], list[1], p)? {
                        at.push(p);
                        corners.push((list[0], list[1], Some(p)));
                    }
                }
            }
        }
        // Ends of two of the curves held together at one place, as a Trim
        // leaves them (mitcad#1192).
        for &x in &lines {
            let (s, e) = self.fillet_ends(x)?;
            for p in [s, e] {
                let Some((y, q)) = self.held_partner(p, x, chamfer) else {
                    continue;
                };
                let alone = |p: EntityUid, c: EntityUid| ending[&(p, construction(c))].len() == 1;
                if at.contains(&p)
                    || at.contains(&q)
                    || !lines.contains(&y)
                    || !alone(p, x)
                    || !alone(q, y)
                {
                    continue;
                }
                if self.is_fillet_corner(x, y, p)? {
                    at.extend([p, q]);
                    corners.push((x, y, Some(p)));
                }
            }
        }
        // Two of the lines held together the same way (mitcad#8174).
        if !chamfer {
            for &x in lines.iter().filter(|&&l| self.is_line(l)) {
                let (s, e) = self.fillet_ends(x)?;
                for p in [s, e] {
                    let Some((y, q)) = self.held_line(p, x, Some(&lines)) else {
                        continue;
                    };
                    if !at.contains(&p) && !at.contains(&q) && self.is_fillet_corner(x, y, p)? {
                        at.extend([p, q]);
                        corners.push((x, y, Some(p)));
                    }
                }
            }
        }
        for &p in points {
            match self.def.entity(p) {
                Some(e) if e.is_point() => {}
                _ => return Err(format!("point p{} does not exist", p.0)),
            }
            if at.contains(&p) {
                continue;
            }
            // The curves that end there, of one kind: the drawn ones, else
            // the construction ones.
            let ends_at = |kind: bool| {
                self.def
                    .entities
                    .iter()
                    .filter(|e| {
                        e.construction == kind
                            && e.kind.ends().is_some_and(|(s, t)| s == p || t == p)
                    })
                    .collect::<Vec<&Entity>>()
            };
            let drawn = ends_at(false);
            let ends_here = if drawn.is_empty() {
                ends_at(true)
            } else {
                drawn
            };
            let rounds = |e: &Entity| can_fillet(&e.kind);
            let no_corner = |e: String| {
                crate::said(
                    format!("the point is no corner: {}", notice_message(&e)),
                    format!("p{} is no corner: {e}", p.0),
                )
            };
            match ends_here[..] {
                [a, b] if rounds(a) && rounds(b) => {
                    if self.is_line(a.id) && self.is_line(b.id) {
                        self.corner(a.id, b.id).map_err(no_corner)?;
                    } else if !self.is_fillet_corner(a.id, b.id, p)? {
                        return Err(format!(
                            "p{} is no corner: c{} and c{} are tangent there",
                            p.0, a.id.0, b.id.0
                        ));
                    }
                    at.push(p);
                    corners.push((a.id, b.id, Some(p)));
                }
                // One curve ends there, held to the end of another
                // (mitcad#1192).
                [x] if rounds(x) && self.held_partner(p, x.id, chamfer).is_some() => {
                    let (y, q) = self.held_partner(p, x.id, chamfer).expect("a partner");
                    if at.contains(&q) {
                        continue;
                    }
                    if !self.is_fillet_corner(x.id, y, p)? {
                        return Err(format!(
                            "p{} is no corner: c{} and c{} are tangent there",
                            p.0, x.id.0, y.0
                        ));
                    }
                    at.extend([p, q]);
                    corners.push((x.id, y, Some(p)));
                }
                // One line ends there, held to the end of another
                // (mitcad#8174).
                [x] if !chamfer
                    && self.is_line(x.id)
                    && self.held_line(p, x.id, None).is_some() =>
                {
                    let (y, q) = self.held_line(p, x.id, None).expect("a line");
                    if at.contains(&q) {
                        continue;
                    }
                    self.corner(x.id, y).map_err(no_corner)?;
                    at.extend([p, q]);
                    corners.push((x.id, y, Some(p)));
                }
                // One whole message per count: no "(s)" (mitcad#1759).
                _ if chamfer => {
                    return Err(match ends_here.len() {
                        0 => format!(
                            "p{} is not the corner of two lines (no curve ends there)",
                            p.0
                        ),
                        1 => format!(
                            "p{} is not the corner of two lines (one curve ends there)",
                            p.0
                        ),
                        n => format!(
                            "p{} is not the corner of two lines ({n} curves end there)",
                            p.0
                        ),
                    });
                }
                _ => {
                    // The curves held to a single end there count with it.
                    let count = match ends_here[..] {
                        [x] => self.ends_together(p, x.id, None).len(),
                        _ => ends_here.len(),
                    };
                    return Err(match count {
                        0 => format!(
                            "p{} is not the corner of two lines, arcs or conics (no curve ends there)",
                            p.0
                        ),
                        1 => format!(
                            "p{} is not the corner of two lines, arcs or conics (one curve ends there)",
                            p.0
                        ),
                        n => format!(
                            "p{} is not the corner of two lines, arcs or conics ({n} curves end there)",
                            p.0
                        ),
                    });
                }
            }
        }
        if corners.is_empty() {
            if let ([a, b], []) = (&lines[..], points) {
                if self.is_line(*a) && self.is_line(*b) {
                    // Two lines that do not end together: where they meet.
                    return Ok(vec![(*a, *b, None)]);
                }
                // An arc that does not end with the other curve, is
                // tangent to it where it does, or is of the other kind.
                let at = self.corner_point_of(*a, *b)?;
                if self.is_fillet_corner(*a, *b, at)? {
                    return Err(format!(
                        "c{} and c{} are not both drawn or both construction curves",
                        a.0, b.0
                    ));
                }
                return Err(format!(
                    "c{} and c{} are tangent at p{}: there is no corner to round",
                    a.0, b.0, at.0
                ));
            }
            if chamfer {
                return Err("the selection has no corner where two lines end together".to_owned());
            }
            return Err(
                "the selection has no corner where two lines, arcs or conics end together"
                    .to_owned(),
            );
        }
        Ok(corners)
    }

    /// Refuses fillets of `r` at `corners` (of lines or arcs with shared
    /// ends) that would take more of a curve than it has, naming the curve
    /// and the largest radius that fits it.
    fn check_fillets_fit(&self, corners: &[FilletCorner], r: f64) -> Result<(), String> {
        // What the corners take of each curve, and its length.
        let mut taken: BTreeMap<EntityUid, (f64, f64)> = BTreeMap::new();
        for &corner in corners {
            let Some(takes) = self.fillet_takes(corner, r)? else {
                // No arc of r touches the curves ahead of the corner: an
                // arc's circle too small to hold it.
                let (a, b, _) = corner;
                if self.is_conic(a) || self.is_conic(b) {
                    return Err(conic_fillet_does_not_fit(r));
                }
                let (arc, other) = if self.is_line(a) { (b, a) } else { (a, b) };
                return Err(format!(
                    "the fillet radius {} mm does not fit on c{} at its corner with c{}, \
                     the radius must be less than {} mm",
                    short(r),
                    arc.0,
                    other.0,
                    short(self.largest_fillet(corners, arc, r)?)
                ));
            };
            for (curve, back, len) in takes {
                let entry = taken.entry(curve).or_insert((0.0, len));
                entry.0 += back;
                entry.1 = entry.1.max(len);
            }
        }
        for (curve, (need, len)) in taken {
            if need >= len {
                if self.is_conic(curve) {
                    return Err(conic_fillet_does_not_fit(r));
                }
                // A line's corners with lines take of it in proportion to
                // the radius.
                let linear = corners
                    .iter()
                    .filter(|(a, b, _)| *a == curve || *b == curve)
                    .all(|(a, b, _)| self.is_line(*a) && self.is_line(*b));
                let largest = if linear {
                    r * len / need
                } else {
                    self.largest_fillet(corners, curve, r)?
                };
                return Err(format!(
                    "the fillet radius {} mm does not fit on c{}: its corners take {} mm of its {} mm, \
                     the radius must be less than {} mm",
                    short(r),
                    curve.0,
                    short(need),
                    short(len),
                    short(largest)
                ));
            }
        }
        Ok(())
    }

    /// What a fillet of `r` takes of each of its two curves at a corner,
    /// from the corner along the curve (the parameter span for a conic),
    /// with the curve's extent: None where no arc of `r` touches both
    /// curves ahead of the corner.
    fn fillet_takes(
        &self,
        (a, b, at): FilletCorner,
        r: f64,
    ) -> Result<Option<[FilletTake; 2]>, String> {
        if self.is_line(a) && self.is_line(b) {
            let corner = self.corner(a, b)?;
            let half = dot(corner.dir_a, corner.dir_b).clamp(-1.0, 1.0).acos() / 2.0;
            let back = r / half.tan();
            return Ok(Some([(a, back, corner.len_a), (b, back, corner.len_b)]));
        }
        let at = match at {
            Some(p) => p,
            None => self.corner_point_of(a, b)?,
        };
        let (corner, leg_a, leg_b) = self.fillet_legs(a, b, at)?;
        Ok(fillet_at(corner, &leg_a, &leg_b, r).map(|f| {
            [
                (a, f.along[0], leg_a.length()),
                (b, f.along[1], leg_b.length()),
            ]
        }))
    }

    /// The largest radius below `r` whose fillets at the corners of
    /// `curve` among `corners` fit on it, by bisection (the bound, which a
    /// message rounds to a micrometre): an arc's fillets do not take of
    /// it in proportion to the radius.
    fn largest_fillet(
        &self,
        corners: &[FilletCorner],
        curve: EntityUid,
        r: f64,
    ) -> Result<f64, String> {
        let mine: Vec<FilletCorner> = corners
            .iter()
            .copied()
            .filter(|(a, b, _)| *a == curve || *b == curve)
            .collect();
        let fits = |s: f64| -> Result<bool, String> {
            let (mut need, mut len) = (0.0, 0.0_f64);
            for &corner in &mine {
                let Some(takes) = self.fillet_takes(corner, s)? else {
                    return Ok(false);
                };
                for (c, back, l) in takes {
                    if c == curve {
                        need += back;
                        len = len.max(l);
                    }
                }
            }
            Ok(need < len)
        };
        let (mut lo, mut hi) = (0.0_f64, r);
        for _ in 0..64 {
            let mid = 0.5 * (lo + hi);
            if fits(mid)? {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Ok(lo)
    }

    /// Rounds a corner with an arc of `r` tangent to both curves, without
    /// a dimension; the corner stays as a point on both. Two lines meet at
    /// their shared end or where they would cross; a corner with a
    /// circular arc is the point `at` where both end (mitcad#1192).
    fn fillet_arc(
        &mut self,
        a: EntityUid,
        b: EntityUid,
        at: Option<EntityUid>,
        r: f64,
    ) -> Result<EntityUid, String> {
        if !(self.is_line(a) && self.is_line(b)) {
            let at = match at {
                Some(p) => p,
                None => self.corner_point_of(a, b)?,
            };
            return self.fillet_curves(a, b, at, r);
        }
        let corner = self.corner(a, b)?;
        let half = dot(corner.dir_a, corner.dir_b).clamp(-1.0, 1.0).acos() / 2.0;
        let back = r / half.tan();
        if back >= corner.len_a || back >= corner.len_b {
            return Err("the fillet does not fit on the lines".to_owned());
        }
        let ta = add(corner.point, scale(corner.dir_a, back));
        let tb = add(corner.point, scale(corner.dir_b, back));
        let bisector = unit(add(corner.dir_a, corner.dir_b));
        let center = add(corner.point, scale(bisector, r / half.sin()));
        let held = self.held_ends(corner.end_a, corner.end_b, a, b);
        let arc = self.id();
        let pa = self.add_point(ta);
        let pb = self.add_point(tb);
        let c = self.add_point(center);
        self.move_end(a, corner.end_a, pa);
        self.move_end(b, corner.end_b, pb);
        let (start, end) = if cross(sub(ta, center), sub(tb, center)) > 0.0 {
            (pa, pb)
        } else {
            (pb, pa)
        };
        self.push(Entity::new(
            arc,
            EntityKind::Arc {
                center: c,
                start,
                end,
            },
        ));
        self.add_constraint(ConstraintKind::tangent(a, arc));
        self.add_constraint(ConstraintKind::tangent(b, arc));
        // Two ends held together stay, each on its own line (mitcad#8174).
        if held {
            self.keep_shared_corner(&[(a, corner.end_a, pa), (b, corner.end_b, pb)]);
            self.note_corner(a, b, &[arc, corner.end_a, corner.end_b]);
        } else {
            let kept = self.keep_corner(&corner, a, b);
            self.note_corner(a, b, &[arc, kept]);
        }
        Ok(arc)
    }

    /// Rounds the corner at `at` with an arc of `r` tangent to both
    /// legs, without a dimension. Of the circles of `r` tangent to both,
    /// the one on the side where the two curves bound the corner (between
    /// the directions in which they leave it), nearest to it. Both curves
    /// are trimmed back to where the arc touches them; an arc keeps its
    /// centre and radius (and their constraints and dimensions), and its
    /// arc length dimension and the midpoints on it, which measured the
    /// piece cut off, go. A conic keeps the exact piece beyond the join.
    /// An elliptical arc keeps its centre, major point and minor radius and
    /// ends at the join, tangent there (mitcad#3233).
    /// The original corner stays on the underlying lines and circles.
    fn fillet_curves(
        &mut self,
        a: EntityUid,
        b: EntityUid,
        at: EntityUid,
        r: f64,
    ) -> Result<EntityUid, String> {
        let (corner, leg_a, leg_b) = self.fillet_legs(a, b, at)?;
        let (end_a, end_b) = (self.corner_end(a, b, at)?, self.corner_end(b, a, at)?);
        let conic_corner = self.is_conic(a) || self.is_conic(b);
        let fillet = fillet_at(corner, &leg_a, &leg_b, r)
            .filter(|f| f.along[0] < leg_a.length() && f.along[1] < leg_b.length())
            .ok_or_else(|| {
                if conic_corner {
                    conic_fillet_does_not_fit(r)
                } else {
                    format!(
                        "the fillet radius {} mm does not fit at p{}",
                        short(r),
                        at.0
                    )
                }
            })?;
        let arc = self.id();
        let pa = self.add_point(fillet.touch[0]);
        let pb = self.add_point(fillet.touch[1]);
        let c = self.add_point(fillet.center);
        // A symmetry of the whole arc, as Mirror's, keeps holding the arc
        // as it was (mitcad#5730, as Trim's, mitcad#4239): it moves to a
        // construction arc along the old extent, so that the mirrored copy
        // stays joined where it was and only this corner is rounded. Its
        // strength (ends only, centres, radii) stays as it was.
        for curve in [a, b] {
            if let Some(kind @ EntityKind::Arc { .. }) =
                self.def.entity(curve).map(|e| e.kind.clone())
            {
                self.whole_full_side(curve, kind);
            }
        }
        let sides = [(a, end_a, pa, leg_a), (b, end_b, pb, leg_b)];
        let mut sharp = Vec::new();
        for (index, (curve, old, join, leg)) in sides.into_iter().enumerate() {
            if let Leg::Conic { piece, from_start } = leg {
                // The old sharp is outside the trimmed conic's domain.
                // A point-to-point Coincident holds the new arc and conic
                // together at the actual contact, where Tangent applies.
                let end = self.add_point(fillet.touch[index]);
                let t = fillet.along[index];
                let (lo, hi, start, finish) = if from_start {
                    (t, 1.0, Some(end), None)
                } else {
                    (0.0, 1.0 - t, None, Some(end))
                };
                self.reshape(curve, &piece.curve(), lo, hi, start, finish)?;
                self.drop_replaced_tangents(curve, old);
                self.add_constraint(ConstraintKind::Coincident {
                    point: Ref::Point(end),
                    entity: Ref::Point(join),
                });
                self.add_constraint(ConstraintKind::Tangent {
                    a: curve,
                    b: arc,
                    at: Some(join),
                });
            } else {
                // An elliptical arc ends at the join, where the solve holds
                // the arc tangent to it (mitcad#3233); its ellipse stays.
                self.move_end(curve, old, join);
                let elliptical = matches!(leg, Leg::Ellipse { .. });
                self.add_constraint(ConstraintKind::Tangent {
                    a: curve,
                    b: arc,
                    at: elliptical.then_some(join),
                });
                sharp.push((curve, old, join));
            }
            if !self.is_line(curve) {
                self.drop_extent_constraints(curve);
            }
        }
        if conic_corner {
            let stale = self
                .def
                .constraints
                .iter()
                .filter_map(|c| match c.kind {
                    ConstraintKind::Coincident {
                        point: Ref::Point(point),
                        entity: Ref::Curve(curve),
                    } if (curve == a || curve == b)
                        && self.is_conic(curve)
                        && (point == end_a || point == end_b) =>
                    {
                        Some(c.id)
                    }
                    _ => None,
                })
                .collect();
            self.drop_constraints(&stale);
        }
        // Counter-clockwise from one touch to the other over the side that
        // faces the corner.
        let angle = |p: P2| {
            let v = sub(p, fillet.center);
            v[1].atan2(v[0])
        };
        let turn = |from: P2, to: P2| (angle(to) - angle(from)).rem_euclid(TAU);
        let [ta, tb] = fillet.touch;
        let (start, end) = if turn(ta, corner) < turn(ta, tb) {
            (pa, pb)
        } else {
            (pb, pa)
        };
        self.push(Entity::new(
            arc,
            EntityKind::Arc {
                center: c,
                start,
                end,
            },
        ));
        self.keep_shared_corner(&sharp);
        self.note_corner(a, b, &[arc, at, end_a, end_b]);
        Ok(arc)
    }

    /// Keeps the shared end of two curves whose corner a fillet rounds as a
    /// point on both (mitcad#1192), as [`SketchEdit::keep_corner`] does for
    /// two lines: constraints on it stay, and a length dimension of a line
    /// becomes the distance from its other end to the corner; constraints
    /// that hold a line's middle or its length move to its full side
    /// ([`SketchEdit::keep_full_side`], mitcad#4086). `curves` are
    /// the two curves with their old ends at the corner and their new ends
    /// at the fillet. Two old ends held together (two points,
    /// [`SketchEdit::held_ends`]) stay so, each on its own curve.
    fn keep_shared_corner(&mut self, curves: &[(EntityUid, EntityUid, EntityUid)]) {
        for &(curve, p, new_end) in curves {
            // An arc's full side that still shares the arc's other end
            // holds the corner on its circle already (mitcad#5730).
            if !self.on_concentric_arc(curve, p) {
                self.add_constraint(ConstraintKind::Coincident {
                    point: Ref::Point(p),
                    entity: Ref::Curve(curve),
                });
            }
            let far = match self.def.entity(curve).map(|e| &e.kind) {
                Some(EntityKind::Line { start, end, .. }) => {
                    if *start == new_end {
                        *end
                    } else {
                        *start
                    }
                }
                _ => continue,
            };
            for d in &mut self.def.dimensions {
                if d.kind == (DimensionKind::Length { line: curve }) {
                    d.kind = DimensionKind::Distance {
                        a: Ref::Point(far),
                        b: Ref::Point(p),
                    };
                }
            }
            self.keep_full_side(curve, far, p);
        }
    }

    /// Whether the point `p` lies on the circle of the arc `curve` through
    /// another arc about the same centre that ends at `p` and at an end of
    /// `curve` (the arc's full side after a fillet at one of its corners,
    /// mitcad#5730): both arcs keep their ends at one radius from the
    /// centre, so a point-on-curve of `p` would repeat what they hold.
    fn on_concentric_arc(&self, curve: EntityUid, p: EntityUid) -> bool {
        let Some(&EntityKind::Arc { center, start, end }) = self.def.entity(curve).map(|e| &e.kind)
        else {
            return false;
        };
        self.def.entities.iter().any(|e| {
            e.id != curve
                && matches!(e.kind, EntityKind::Arc { center: c, start: s, end: f }
                    if c == center
                        && (s == p || f == p)
                        && [s, f].into_iter().any(|q| q != p && (q == start || q == end)))
        })
    }

    /// Sketch Chamfer at one corner: bevels where lines `a` and `b` meet:
    /// `distance` along the first line and `distance2` (or `distance`)
    /// along the second, or `distance` and an `angle` from the first line.
    /// The corner stays as a point on both lines, so that the distances
    /// are dimensions.
    pub fn chamfer(
        &mut self,
        a: EntityUid,
        b: EntityUid,
        distance: &ValueInput,
        second: Option<&ValueInput>,
        angle: Option<&ValueInput>,
    ) -> Result<EntityUid, String> {
        // Offsets' curves are first freed from their sources (mitcad#1755),
        // patterns' from their patterns (mitcad#2007), linked Convert to
        // Curve records unlinked (mitcad#4153).
        self.free_offsets_of(&[a, b])?;
        self.free_curve_fits_of(&[a, b], true)?;
        self.free_patterns_of(&[a, b]);
        self.shape_editable(a)?;
        self.shape_editable(b)?;
        let d1 = self.value_of(distance, crate::expr::Unit::MM)?;
        let corner = self.corner(a, b)?;
        if second.is_some() && angle.is_some() {
            return Err("give a second distance or an angle, not both".to_owned());
        }
        let second_value = second
            .map(|v| self.value_of(v, crate::expr::Unit::MM))
            .transpose()?;
        let angle_value = angle
            .map(|v| self.value_of(v, crate::expr::Unit::DEG))
            .transpose()?;
        let (d1, d2) = chamfers::chamfer_sides(&corner, d1, second_value, angle_value)?;
        if d1 >= corner.len_a || d2 >= corner.len_b {
            return Err("the chamfer does not fit on the lines".to_owned());
        }
        let made = self.bevel(a, b, &corner, d1, d2, false);
        self.chamfer_dimensions(a, &made, distance, second, angle)?;
        Ok(made.line)
    }

    // Offset.

    /// Offsets a chain of connected curves, or a closed curve, by
    /// `distance` to the right of the chain's direction (from the first
    /// curve to the next; circles and ellipses run counter-clockwise, so a
    /// positive distance goes out). The offset is a record
    /// (`k<n>`) whose parameter holds the distance (see `offset.rs`).
    ///
    /// Lines and arcs are offset exactly with constraints: corners of the
    /// copy meet, each copied line is parallel to its original at the
    /// distance, each arc shares its original's centre with a construction
    /// line of that length across the gap. A chain with an ellipse or a
    /// spline is derived: computed from its source after every solve. So is
    /// a chain with a curve such an offset computes (mitcad#6368), also a
    /// line or an arc of it: it follows that offset.
    pub fn offset(
        &mut self,
        curves: &[EntityUid],
        distance: &ValueInput,
    ) -> Result<(ConstraintUid, Vec<EntityUid>), String> {
        self.offset_cornered(curves, distance, false)
    }

    /// [`SketchEdit::offset`] with its outer corners `round` (mitcad#1774,
    /// Corners: Round): where two curves of an offset made by constraints
    /// (lines, a line and an arc or two arcs, mitcad#1786) meet at an angle
    /// at a corner the chain turns away from the offset at, an arc about the
    /// source's corner joins them, its radius the distance, tangent to both
    /// (see [`super::offset::SketchOffset::round`]).
    ///
    /// An offset outward around a whole closed loop of the face's outline
    /// that the sketch got when it was made makes that loop bound profiles
    /// ([`SketchEdit::set_profile_boundary`], mitcad#3184): the band between
    /// the loop and its offset is a profile, its inner boundary still
    /// linked to the face.
    pub fn offset_cornered(
        &mut self,
        curves: &[EntityUid],
        distance: &ValueInput,
        round: bool,
    ) -> Result<(ConstraintUid, Vec<EntityUid>), String> {
        self.offset_cornered_keeping(curves, distance, round, false)
    }

    /// [`SketchEdit::offset_cornered`] with Maintain Source Construction
    /// Mode (mitcad#3835) on with `keep_construction`: the results of
    /// construction curves are construction curves
    /// ([`super::offset::SketchOffset::keep_construction`]). An offset
    /// whose curves are all construction curves leaves the automatic face
    /// outline's profiles as they were (no band between the loop and its
    /// offset, mitcad#3184).
    pub fn offset_cornered_keeping(
        &mut self,
        curves: &[EntityUid],
        distance: &ValueInput,
        round: bool,
        keep_construction: bool,
    ) -> Result<(ConstraintUid, Vec<EntityUid>), String> {
        self.offset_cornered_as(curves, distance, round, keep_construction, false)
    }

    /// [`SketchEdit::offset_cornered_keeping`] with its curves
    /// `construction` geometry (mitcad#3860, Offset's Geometry Type:
    /// Construction): every result and corner arc gets the construction
    /// flag, whatever Maintain Source Construction Mode gives, so none of
    /// them bounds a profile, and an offset outward around the automatic
    /// face outline leaves the outline's profile participation as it was.
    /// Edit Offset and a source change that make the offset again keep the
    /// flag ([`super::offset`]'s `build_again`).
    pub fn offset_cornered_as(
        &mut self,
        curves: &[EntityUid],
        distance: &ValueInput,
        round: bool,
        keep_construction: bool,
        construction: bool,
    ) -> Result<(ConstraintUid, Vec<EntityUid>), String> {
        let d = self.value_of(distance, crate::expr::Unit::MM)?;
        if !(d.is_finite() && d != 0.0) {
            return Err("the offset distance must not be zero".to_owned());
        }
        let magnitude = match distance {
            ValueInput::Name(text) if d < 0.0 => ValueInput::Name(format!("-({text})")),
            other => other.clone(),
        };
        let band = self.automatic_loop_offset_outward(curves, d);
        let made = self.offset_with(curves, &magnitude, d, round)?;
        self.keep_source_construction(made.0, keep_construction);
        if construction {
            self.make_offset_construction(made.0);
        }
        if let Some(source) = band
            && !self.offset_all_construction(made.0)
        {
            self.set_profile_boundary(&source, true)?;
        }
        Ok(made)
    }

    /// Gives every curve offset `id` made (its results and corner arcs) the
    /// construction flag (mitcad#3860); its helper lines are construction
    /// lines already.
    pub(crate) fn make_offset_construction(&mut self, id: ConstraintUid) {
        let made = self
            .def
            .offsets
            .iter()
            .find(|o| o.id == id)
            .map(super::offset::SketchOffset::made)
            .unwrap_or_default();
        for c in made {
            if let Some(e) = self.def.entity_mut(c) {
                e.construction = true;
                if let EntityKind::Line { centerline, .. } = &mut e.kind {
                    *centerline = false;
                }
            }
        }
    }

    /// [`SketchEdit::offset_cornered`] to both sides of the chain at once
    /// (mitcad#3215, Offset's Direction): the offset by `distance` (its
    /// sign picks its side, as there) and one on the other side by
    /// `distance2` (Two Sides: a distance of its own, above zero) or, with
    /// None (Symmetric), by the first one's parameter, so that the two keep
    /// one distance. The two records name each other
    /// ([`super::offset::SketchOffset::pair`]); otherwise each is made,
    /// kept and made again as an offset of its own, with the same chain and
    /// corners. A side that cannot be made fails the whole, its message
    /// saying which side. The two offsets' ids, and the curves of both.
    pub fn offset_both_sides(
        &mut self,
        curves: &[EntityUid],
        distance: &ValueInput,
        distance2: Option<&ValueInput>,
        round: bool,
    ) -> Result<([ConstraintUid; 2], Vec<EntityUid>), String> {
        self.offset_both_sides_keeping(curves, distance, distance2, round, false)
    }

    /// [`SketchEdit::offset_both_sides`] with Maintain Source Construction
    /// Mode (mitcad#3835) on with `keep_construction`, for both sides.
    pub fn offset_both_sides_keeping(
        &mut self,
        curves: &[EntityUid],
        distance: &ValueInput,
        distance2: Option<&ValueInput>,
        round: bool,
        keep_construction: bool,
    ) -> Result<([ConstraintUid; 2], Vec<EntityUid>), String> {
        self.offset_both_sides_as(curves, distance, distance2, round, keep_construction, false)
    }

    /// [`SketchEdit::offset_both_sides_keeping`] with both sides' curves
    /// `construction` geometry (mitcad#3860,
    /// [`SketchEdit::offset_cornered_as`]).
    pub fn offset_both_sides_as(
        &mut self,
        curves: &[EntityUid],
        distance: &ValueInput,
        distance2: Option<&ValueInput>,
        round: bool,
        keep_construction: bool,
        construction: bool,
    ) -> Result<([ConstraintUid; 2], Vec<EntityUid>), String> {
        let (one, mut made) = self
            .offset_cornered_as(curves, distance, round, keep_construction, construction)
            .map_err(|e| super::offset::on_side(false, e))?;
        let (two, more) = self.add_other_side(one, distance2, distance2.is_none())?;
        made.extend(more);
        Ok(([one, two], made))
    }

    /// The other side of offset `id` (mitcad#3215; Edit Offset of an offset
    /// to one side, mitcad#3374): an offset of its chain on the other side
    /// of the source with the same corners, by `distance2` (Two Sides: a
    /// distance of its own, above zero) or, `symmetric`, by `id`'s
    /// parameter; the two name each other
    /// ([`super::offset::SketchOffset::pair`]). Its failure says it is the
    /// second side's. Its id and curves.
    pub(crate) fn add_other_side(
        &mut self,
        id: ConstraintUid,
        distance2: Option<&ValueInput>,
        symmetric: bool,
    ) -> Result<(ConstraintUid, Vec<EntityUid>), String> {
        let second = |e: String| super::offset::on_side(true, e);
        let offset = self
            .def
            .offsets
            .iter()
            .find(|o| o.id == id)
            .cloned()
            .ok_or("the offset was not made")?;
        let (magnitude, d2) = match (distance2, symmetric) {
            (Some(v), false) => {
                let d2 = self.value_of(v, crate::expr::Unit::MM).map_err(second)?;
                if !(d2.is_finite() && d2 > 0.0) {
                    return Err(second("the offset distance must be above zero".to_owned()));
                }
                (v.clone(), d2)
            }
            (None, true) => (
                ValueInput::Name(self.params.name(offset.distance)),
                self.params
                    .value(offset.distance)
                    .ok_or("the offset's parameter is gone")?,
            ),
            (None, false) => {
                return Err("two_sides needs distance2, the other side's distance".to_owned());
            }
            (Some(_), true) => {
                return Err(
                    "a symmetric offset has one distance for both sides; leave out the second"
                        .to_owned(),
                );
            }
        };
        // The other side: the first one's turned, construction geometry as
        // the first one is (mitcad#3860).
        let signed = if offset.left { d2 } else { -d2 };
        let construction = self.offset_all_construction(id);
        let band = self.automatic_loop_offset_outward(&offset.curves, signed);
        let (two, made) = self
            .offset_with(&offset.curves, &magnitude, signed, offset.round)
            .map_err(second)?;
        // The first side's Maintain Source Construction Mode (mitcad#3835).
        self.keep_source_construction(two, offset.keep_construction);
        if construction {
            self.make_offset_construction(two);
        }
        if let Some(source) = band
            && !self.offset_all_construction(two)
        {
            self.set_profile_boundary(&source, true)?;
        }
        for (i, k) in [(id, two), (two, id)] {
            if let Some(o) = self.def.offsets.iter_mut().find(|o| o.id == i) {
                o.pair = Some(k);
                o.symmetric = symmetric;
            }
        }
        Ok((two, made))
    }

    /// The curves of the loop an offset of `curves` by `d` runs outward
    /// around (mitcad#3184): every curve of the chain a curve of the
    /// automatic face outline, the chain closed, the offset outside it.
    /// None otherwise, also when the chain is not found (the offset says
    /// why).
    fn automatic_loop_offset_outward(
        &self,
        curves: &[EntityUid],
        d: f64,
    ) -> Option<Vec<EntityUid>> {
        if curves.is_empty() || !curves.iter().all(|c| self.automatic_outline_curve(*c)) {
            return None;
        }
        let solved = self.offset_solve().ok()?;
        let chain = self.chain(curves, &solved).ok()?;
        if !chain
            .curves
            .iter()
            .all(|(c, _)| self.automatic_outline_curve(*c))
        {
            return None;
        }
        super::boundary::outward_loop(&chain.curves, chain.closed, &solved, d)
    }

    /// An offset by `d` (signed, now) whose parameter `distance` gives (its
    /// magnitude), its outer corners `round` (mitcad#1774, mitcad#1786).
    pub(crate) fn offset_with(
        &mut self,
        curves: &[EntityUid],
        distance: &ValueInput,
        d: f64,
        round: bool,
    ) -> Result<(ConstraintUid, Vec<EntityUid>), String> {
        let solved = self.offset_solve()?;
        let chain = self.chain(curves, &solved)?;
        self.report.warnings.extend(chain.warnings.iter().cloned());
        let exact = match chain.curves.as_slice() {
            [(id, _)] if matches!(self.curve(*id)?.kind, EntityKind::Circle { .. }) => true,
            list => list.iter().all(|(id, _)| {
                self.def.entity(*id).is_some_and(|e| {
                    matches!(e.kind, EntityKind::Line { .. } | EntityKind::Arc { .. })
                })
            }),
        };
        // The solver knows no curve a derived offset computes, so nothing can
        // hold an exact offset to one: the offset of such a curve is computed
        // too, after the first (mitcad#6368).
        let computed = chain
            .curves
            .iter()
            .any(|(id, _)| self.computing_offset(*id).is_some());
        if computed || !exact {
            return self.derived_offset(&chain.curves, chain.closed, distance, d, false);
        }
        let mut sources: Vec<(Curve2, bool)> = Vec::new();
        for (id, forward) in &chain.curves {
            let c = solved
                .curves
                .get(id)
                .cloned()
                .ok_or("a curve without geometry")?;
            sources.push((c, *forward));
        }
        // What vanishes at the distance is left out, and the curves on
        // either side meet where their offsets cross (mitcad#1234); lines on
        // one line across it are one, and the outline may fall into several
        // (mitcad#1244). With round corners nothing runs on past an outer
        // corner to where the offsets cross (mitcad#1786).
        let vanishing = if sources.len() > 1 {
            let name = |i: usize| format!("c{}", chain.curves[i].0.0);
            super::offset::exact_vanishing(&sources, d, chain.closed, !round, &name).map_err(
                |refused| {
                    let text = super::offset::refused_text(&refused);
                    self.outlined(&text, sources.iter().map(|(c, _)| c))
                },
            )?
        } else {
            super::offset::Vanishing::none(1, false)
        };
        // Where a curve's offset ends at a corner across what vanished.
        let corner_at: BTreeMap<EntityUid, P2> = vanishing
            .across
            .iter()
            .map(|(i, p)| (chain.curves[*i].0, *p))
            .collect();
        let curves: Vec<(EntityUid, bool)> = chain
            .curves
            .iter()
            .enumerate()
            .filter(|(i, _)| !vanishing.dropped.contains(i))
            .map(|(_, c)| *c)
            .collect();
        let dropped: Vec<EntityUid> = vanishing
            .dropped
            .iter()
            .map(|i| chain.curves[*i].0)
            .collect();
        let merged: Vec<super::offset::OffsetMerge> = vanishing
            .merged
            .iter()
            .map(|&(curve, into)| super::offset::OffsetMerge {
                curve: chain.curves[curve].0,
                into: chain.curves[into].0,
            })
            .collect();
        // Left out as a part too small for the distance, and the arcs whose
        // offset runs round its whole circle (mitcad#1246).
        let small: Vec<EntityUid> = vanishing.left.iter().map(|i| chain.curves[*i].0).collect();
        let whole: BTreeSet<EntityUid> =
            vanishing.whole.iter().map(|i| chain.curves[*i].0).collect();
        // The curve after each along its outline, and where the last of an
        // open chain or outline ends when others run on along it.
        let next = vanishing.next;
        let reach: BTreeMap<EntityUid, P2> = vanishing
            .reach
            .iter()
            .map(|(i, p)| (chain.curves[*i].0, *p))
            .collect();
        let id = self.constraint_id();
        let first = self.report.constraints.len();
        let param = self.offset_param(id, distance, None)?;
        let parameter = Some(self.params.name(param));
        // The offset of each curve, in chain direction.
        let mut pieces: Vec<Offset> = Vec::new();
        for (id, forward) in &curves {
            let c = solved
                .curves
                .get(id)
                .cloned()
                .ok_or("a curve without geometry")?;
            pieces.push(match c {
                Curve2::Line { a, b } => {
                    let (a, b) = if *forward { (a, b) } else { (b, a) };
                    let right = scale(perp(unit(sub(b, a))), -d);
                    Offset::Line(add(a, right), add(b, right))
                }
                Curve2::Arc {
                    center,
                    radius,
                    start,
                    end,
                } => {
                    // Counter-clockwise travel has the centre on the left.
                    let r = if *forward { radius + d } else { radius - d };
                    if r <= 0.0 {
                        return Err("the offset is larger than an arc's radius".to_owned());
                    }
                    let (s, e) = if *forward { (start, end) } else { (end, start) };
                    if whole.contains(id) {
                        Offset::Circle(center, r)
                    } else {
                        Offset::Arc {
                            center,
                            radius: r,
                            start: s,
                            end: e,
                            ccw: *forward,
                        }
                    }
                }
                Curve2::Circle { center, radius, .. } if chain.curves.len() == 1 => {
                    let r = radius + d;
                    if r <= 0.0 {
                        return Err("the offset is larger than the circle's radius".to_owned());
                    }
                    Offset::Circle(center, r)
                }
                _ => {
                    return Err(crate::said(
                        "a curve cannot be offset exactly",
                        format!("c{} cannot be offset exactly", id.0),
                    ));
                }
            });
        }
        let n = pieces.len();
        let mut helpers = Vec::new();
        let ids = self.result_ids(&curves);
        // Corner points where offset curves that follow each other meet:
        // each curve's start and end.
        let mut starts: Vec<Option<EntityUid>> = vec![None; n];
        let mut ends: Vec<Option<EntityUid>> = vec![None; n];
        // A circle has no corners (a circle offset alone, or an arc's offset
        // round its whole circle, mitcad#1246).
        let circle = |i: usize| matches!(pieces[i], Offset::Circle(..));
        // The round corners (mitcad#1774): the curve before, the source's
        // corner point, and the two ends the arc joins.
        let mut rounded: Vec<(usize, EntityUid, EntityUid, EntityUid)> = Vec::new();
        let size = pieces.iter().map(Offset::extent).fold(1.0, f64::max);
        for i in 0..n {
            let Some(j) = next.get(i).copied().flatten() else {
                continue;
            };
            if circle(i) || circle(j) {
                continue;
            }
            // An outer corner is rounded before the offsets are met: those
            // of a line and an arc, or of two arcs, need not cross there
            // (mitcad#1786).
            if round && let Some(at) = self.outer_corner(&curves, &pieces, i, j, d, size) {
                let a = self.add_point(pieces[i].end());
                let b = self.add_point(pieces[j].start());
                ends[i] = Some(a);
                starts[j] = Some(b);
                rounded.push((i, at, a, b));
                continue;
            }
            // Across a curve that vanished, where the offsets cross.
            let near = corner_at
                .get(&curves[i].0)
                .copied()
                .unwrap_or_else(|| pieces[i].end());
            let p = meet(&pieces[i], &pieces[j], near).ok_or_else(|| {
                format!(
                    "the offsets of c{} and c{} do not meet at their corner",
                    curves[i].0.0, curves[j].0.0
                )
            })?;
            let corner = self.add_point(p);
            ends[i] = Some(corner);
            starts[j] = Some(corner);
        }
        for i in 0..n {
            if starts[i].is_none() && !circle(i) {
                starts[i] = Some(self.add_point(pieces[i].start()));
            }
        }
        for i in 0..n {
            if ends[i].is_none() && !circle(i) {
                let end = reach
                    .get(&curves[i].0)
                    .copied()
                    .unwrap_or_else(|| pieces[i].end());
                ends[i] = Some(self.add_point(end));
            }
        }
        for (i, piece) in pieces.iter().enumerate() {
            let (original, _) = curves[i];
            let kind = match piece {
                Offset::Line(..) => EntityKind::Line {
                    start: starts[i].expect("a corner"),
                    end: ends[i].expect("a corner"),
                    centerline: false,
                },
                Offset::Arc { ccw, .. } => {
                    let center = self.center_of(original)?;
                    let (start, end) = (starts[i].expect("a corner"), ends[i].expect("a corner"));
                    if *ccw {
                        EntityKind::Arc { center, start, end }
                    } else {
                        EntityKind::Arc {
                            center,
                            start: end,
                            end: start,
                        }
                    }
                }
                Offset::Circle(_, r) => EntityKind::Circle {
                    center: self.center_of(original)?,
                    radius: *r,
                    start: 0.0,
                },
            };
            self.push(Entity::new(ids[i], kind));
            let value = ValueInput::Name(parameter.clone().expect("made above"));
            match piece {
                Offset::Line(..) => {
                    self.add_constraint(ConstraintKind::Parallel {
                        a: original,
                        b: ids[i],
                    });
                    self.add_dimension(
                        DimensionKind::LineDistance {
                            a: original,
                            b: ids[i],
                        },
                        Some(&value),
                        false,
                        Some("offset"),
                    )?;
                }
                Offset::Arc { center, radius, .. } | Offset::Circle(center, radius) => {
                    // Across an arc's middle (that of an arc whose offset
                    // runs round its whole circle too), a circle's angle 0.
                    let (old_radius, angle) = match solved.curves.get(&original) {
                        Some(Curve2::Arc {
                            radius, start, end, ..
                        }) => (*radius, (start + end) / 2.0),
                        Some(Curve2::Circle { radius, .. }) => (*radius, 0.0),
                        _ => return Err("an arc without geometry".to_owned()),
                    };
                    // A construction line across the gap, along a radius.
                    let p0 = self.point_on(Offset::at(*center, old_radius, angle), original);
                    let p1 = self.point_on(Offset::at(*center, *radius, angle), ids[i]);
                    let across = self.id();
                    helpers.push(across);
                    let mut line = Entity::new(
                        across,
                        EntityKind::Line {
                            start: p0,
                            end: p1,
                            centerline: false,
                        },
                    );
                    line.construction = true;
                    self.push(line);
                    let c = self.center_of(original)?;
                    self.add_constraint(ConstraintKind::Coincident {
                        point: Ref::Point(c),
                        entity: Ref::Curve(across),
                    });
                    self.add_dimension(
                        DimensionKind::Length { line: across },
                        Some(&value),
                        false,
                        Some("offset"),
                    )?;
                }
            }
        }
        // The round corners' arcs (mitcad#1774): about the source's corner,
        // counter-clockwise from one curve's end to the other's. Their
        // tangencies are the offset's own (`offset::tangent_corners`), and
        // the curve after each is placed by its arc (`offset::independent`).
        let mut corners = Vec::new();
        for (i, at, a, b) in rounded {
            let c = self.at(at)?;
            let (pa, pb) = (self.at(a)?, self.at(b)?);
            let (start, end) = if cross(sub(pa, c), sub(pb, c)) >= 0.0 {
                (a, b)
            } else {
                (b, a)
            };
            let arc = self.add_curve(EntityKind::Arc {
                center: at,
                start,
                end,
            });
            corners.push(super::offset::OffsetCorner {
                join: i as u32,
                arc,
            });
        }
        let (outlines, open) = super::offset::outlines_of(&next, &ids, chain.closed);
        self.note_trimmed(&dropped, &merged, &small, outlines.len());
        self.def.offsets.push(super::offset::SketchOffset {
            id,
            curves: chain.curves.iter().map(|(c, _)| *c).collect(),
            distance: param,
            left: d < 0.0,
            results: ids.clone(),
            dropped,
            merged,
            outlines,
            ends: open,
            corners,
            helpers,
            derived: false,
            round,
            sharp: false,
            shifts: Vec::new(),
            pair: None,
            symmetric: false,
            keep_construction: false,
            point_aliases: self.offset_point_aliases.clone(),
        });
        // The offset's id first in the result, before its own constraints.
        self.report.constraints.insert(first, id);
        Ok((id, ids))
    }

    /// The source's corner point between the curves `i` and `j` of an
    /// offset's chain (in chain order, with their directions; lines or arcs)
    /// where the chain turns away from the offset there (mitcad#1774,
    /// mitcad#1786): the offsets of the two do not reach each other, the
    /// end of the first lies apart from the start of the second (by more
    /// than 1e-7 of `size`, as a derived offset's joins are judged,
    /// `offset::join_kind`) and the chain turns left there for an offset to
    /// its right (a positive `d`), or right for one to its left. None at a
    /// corner the chain turns toward the offset at (trimmed there, as
    /// always), at a tangent join (the offsets meet at their ends), or where
    /// the sources share no point.
    fn outer_corner(
        &self,
        curves: &[(EntityUid, bool)],
        pieces: &[Offset],
        i: usize,
        j: usize,
        d: f64,
        size: f64,
    ) -> Option<EntityUid> {
        if matches!(pieces[i], Offset::Circle(..)) || matches!(pieces[j], Offset::Circle(..)) {
            return None;
        }
        // The end of curve `k` along the chain (`last`), or its start.
        let end_of = |k: usize, last: bool| -> Option<EntityUid> {
            let (id, forward) = curves[k];
            let (s, e) = self.offset_ends(id)?;
            Some(if forward == last { e } else { s })
        };
        let at = end_of(i, true)?;
        if end_of(j, false)? != at {
            return None;
        }
        if dist(pieces[i].end(), pieces[j].start()) <= 1e-7 * size {
            return None;
        }
        let turn = cross(pieces[i].end_direction(), pieces[j].start_direction());
        (turn * d > 0.0).then_some(at)
    }

    /// The curves in the order of the chain they make, each with whether it
    /// runs from its start to its end along it, as [`SketchEdit::offset`]
    /// takes them.
    pub(crate) fn chain_order(
        &self,
        curves: &[EntityUid],
        solved: &Solved,
    ) -> Result<Vec<(EntityUid, bool)>, String> {
        Ok(self.chain(curves, solved)?.curves)
    }

    /// Whether `at` is to the right of the chain the curves make, where an
    /// offset by a distance above zero goes (mitcad#6979): seen from the
    /// nearest place on the chain, at a corner from both curves together.
    pub(crate) fn offset_side_is_right(
        &self,
        curves: &[EntityUid],
        at: P2,
    ) -> Result<bool, String> {
        let solved = self.offset_solve()?;
        let chain = self.chain(curves, &solved)?;
        let mut near: Vec<(f64, f64)> = Vec::new(); // the gap, how far left
        for (id, forward) in &chain.curves {
            let curve = solved.curves.get(id).ok_or("a curve without geometry")?;
            let (t, gap) = curve.closest(at);
            let [on, along, _] = curve.eval(t);
            let along = if *forward { along } else { scale(along, -1.0) };
            near.push((gap, cross(unit(along), sub(at, on))));
        }
        let nearest = near.iter().map(|(gap, _)| *gap).fold(f64::MAX, f64::min);
        let tied = 1e-9 * sketch_size(&solved.curves).max(1.0);
        let left: f64 = near
            .iter()
            .filter(|(gap, _)| *gap <= nearest + tied)
            .map(|(_, left)| left)
            .sum();
        Ok(left <= 0.0)
    }

    /// The centre point of a circle or an arc.
    fn center_of(&self, id: EntityUid) -> Result<EntityUid, String> {
        match self.curve(id)?.kind {
            EntityKind::Arc { center, .. } | EntityKind::Circle { center, .. } => Ok(center),
            ref other => Err(crate::said(
                not_round(other),
                format!("c{} is not a circle or an arc", id.0),
            )),
        }
    }

    pub(crate) fn offset_ends(&self, id: EntityUid) -> Option<(EntityUid, EntityUid)> {
        let (start, end) = self.def.entity(id)?.kind.ends()?;
        let canonical = |p| self.offset_point_aliases.get(&p).copied().unwrap_or(p);
        Some((canonical(start), canonical(end)))
    }

    /// Orders curves into a chain through shared end points. Curves that
    /// are the same (a curve projected twice, mitcad#741) count once: of
    /// such a pair the one that shares its ends with more of the others is
    /// taken, picked or not, and a warning says so. Fails with the reason
    /// when they are no chain; an open chain that ends where another curve
    /// ends without sharing its point warns.
    fn chain(&self, curves: &[EntityUid], solved: &Solved) -> Result<Chain, String> {
        if curves.is_empty() {
            return Err("no curves to offset".to_owned());
        }
        for id in curves {
            self.curve(*id)?;
        }
        let size = sketch_size(&solved.curves);
        let mut warnings = Vec::new();
        let (curves, twins) = self.without_twins(curves, solved, size, &mut warnings);
        let mut ends: Vec<(EntityUid, Option<(EntityUid, EntityUid)>)> = Vec::new();
        for id in &curves {
            ends.push((*id, self.offset_ends(*id)));
        }
        if ends.len() == 1 {
            let closed = ends[0].1.is_none_or(|(s, e)| s == e);
            if let (false, Some((s, e))) = (closed, ends[0].1) {
                warnings.extend(self.loose_ends(&[s, e], &curves, &twins, solved, size));
            }
            return Ok(Chain {
                curves: vec![(ends[0].0, true)],
                closed,
                warnings,
            });
        }
        if ends.iter().any(|(_, e)| e.is_none()) {
            return Err("a closed curve is offset on its own".to_owned());
        }
        // Start at a curve with a free end, if any.
        let degree = |p: EntityUid| {
            ends.iter()
                .filter(|(_, e)| matches!(e, Some((s, t)) if *s == p || *t == p))
                .count()
        };
        let first = ends
            .iter()
            .position(|(_, e)| {
                let (s, t) = e.expect("open");
                degree(s) == 1 || degree(t) == 1
            })
            .unwrap_or(0);
        let (s0, t0) = ends[first].1.expect("open");
        let forward = degree(s0) == 1 || ends.len() < 2 || {
            // Closed: go from the first curve toward the second.
            let (s1, t1) = ends[(first + 1) % ends.len()].1.expect("open");
            t0 == s1 || t0 == t1
        };
        let mut order = vec![(ends[first].0, forward)];
        let mut used = vec![false; ends.len()];
        used[first] = true;
        let mut at = if forward { t0 } else { s0 };
        while order.len() < ends.len() {
            let next = (0..ends.len())
                .find(|i| !used[*i] && matches!(ends[*i].1, Some((s, t)) if s == at || t == at));
            let Some(i) = next else {
                return Err(self.not_a_chain(&ends, &used, solved, size));
            };
            used[i] = true;
            let (s, t) = ends[i].1.expect("open");
            let fwd = s == at;
            at = if fwd { t } else { s };
            order.push((ends[i].0, fwd));
        }
        let start = if forward { s0 } else { t0 };
        let closed = at == start;
        if !closed {
            warnings.extend(self.loose_ends(&[start, at], &curves, &twins, solved, size));
        }
        Ok(Chain {
            curves: order,
            closed,
            warnings,
        })
    }

    /// The curves without repeats (mitcad#741): each curve the same as
    /// another of the sketch (within [`super::project::SAME`] of its size)
    /// is one of the pair, the one that shares its ends with more of the
    /// other curves; picked first when that is as good. Also the repeats
    /// that were not taken, picked or not.
    fn without_twins(
        &self,
        curves: &[EntityUid],
        solved: &Solved,
        size: f64,
        warnings: &mut Vec<String>,
    ) -> (Vec<EntityUid>, BTreeSet<EntityUid>) {
        let tol = super::project::SAME * size;
        let ends = |id: EntityUid| self.offset_ends(id);
        let construction = |id: EntityUid| self.def.entity(id).is_some_and(|e| e.construction);
        let twins_of = |id: EntityUid| -> Vec<EntityUid> {
            let Some(c) = solved.curves.get(&id) else {
                return Vec::new();
            };
            solved
                .curves
                .iter()
                .filter(|(other, o)| {
                    **other != id
                        && construction(**other) == construction(id)
                        && ends(**other).is_some() == ends(id).is_some()
                        && super::project::same_curve(c, o, tol)
                })
                .map(|(other, _)| *other)
                .filter(|other| {
                    self.def.entity(*other).is_some_and(|e| e.axis.is_none())
                        && self.editable(*other).is_ok()
                })
                .collect()
        };
        // How many of `others` a curve shares an end point with.
        let joins = |id: EntityUid, others: &[EntityUid]| -> usize {
            let Some((s, t)) = ends(id) else {
                return 0;
            };
            others
                .iter()
                .filter(|o| ends(**o).is_some_and(|(a, b)| a == s || a == t || b == s || b == t))
                .count()
        };
        let mut out: Vec<EntityUid> = Vec::new();
        let mut left: BTreeSet<EntityUid> = BTreeSet::new();
        let mut handled: BTreeSet<EntityUid> = BTreeSet::new();
        for id in curves {
            if !handled.insert(*id) {
                continue;
            }
            let group: Vec<EntityUid> = std::iter::once(*id).chain(twins_of(*id)).collect();
            if group.len() == 1 {
                out.push(*id);
                continue;
            }
            handled.extend(group.iter().copied());
            let others: Vec<EntityUid> = curves
                .iter()
                .copied()
                .filter(|c| !group.contains(c))
                .collect();
            let mut best = *id;
            let mut score = joins(best, &others);
            for g in &group[1..] {
                let s = joins(*g, &others);
                if s > score {
                    best = *g;
                    score = s;
                }
            }
            out.push(best);
            for g in group.iter().filter(|g| **g != best) {
                left.insert(*g);
                if curves.contains(g) {
                    let projected = |c: EntityUid| self.def.entity(c).is_some_and(|e| e.reference);
                    warnings.push(format!(
                        "c{} lies on c{} (the same curve twice): c{} is offset{}",
                        g.0,
                        best.0,
                        best.0,
                        if projected(*g) && projected(best) {
                            "; Clean Up Projections removes the repeat"
                        } else {
                            ""
                        }
                    ));
                }
            }
        }
        (out, left)
    }

    /// Why curves are no chain: where they branch, or the curve that does
    /// not join the others and how far its nearest end is from theirs.
    /// Its places are the branch point or the two ends it is about
    /// (mitcad#3907), painted while the pointer is over the message.
    fn not_a_chain(
        &self,
        ends: &[(EntityUid, Option<(EntityUid, EntityUid)>)],
        used: &[bool],
        solved: &Solved,
        size: f64,
    ) -> String {
        let all: Vec<EntityUid> = ends
            .iter()
            .filter_map(|(_, e)| *e)
            .flat_map(|(s, t)| [s, t])
            .collect();
        let degree = |p: EntityUid| {
            ends.iter()
                .filter(|(_, e)| matches!(e, Some((s, t)) if *s == p || *t == p))
                .count()
        };
        let at = |p: EntityUid| solved.points.get(&p).copied();
        // The places of these sketch points that the solve placed.
        let places = |points: &[EntityUid]| -> Vec<mitcad_model_base::notice::NoticePlace> {
            points
                .iter()
                .filter_map(|p| at(*p))
                .map(|x| self.point_place(x))
                .collect()
        };
        if let Some(p) = all.iter().find(|p| degree(**p) > 2) {
            return mitcad_model_base::notice::said_at(
                format!(
                    "the curves are not one connected chain: {} of them end at one point (it \
                     branches there)",
                    degree(*p)
                ),
                format!(
                    "the curves are not one connected chain: {} of them end at p{} (it branches \
                     there)",
                    degree(*p),
                    p.0
                ),
                places(&[*p]),
            );
        }
        // Ends an existing point-to-point Coincident holds but that is
        // inactive (mitcad#3873): the refusal says to turn it on rather
        // than to add another one.
        if let Some((u, p, v, q, k)) = self.inactive_coincident_end(ends, used) {
            return mitcad_model_base::notice::said_at(
                "the curves are not one connected chain: a curve's end is held at another curve's \
                 end by a Coincident constraint that is inactive; turn the constraint on to join \
                 them",
                format!(
                    "the curves are not one connected chain: p{} of c{} is held at p{} of c{} by \
                     the inactive Coincident {}; turn it on to join them",
                    p.0, u.0, q.0, v.0, k
                ),
                places(&[p, q]),
            );
        }
        // The nearest pair of ends of a curve left over and one taken.
        let mut nearest: Option<(f64, EntityUid, EntityUid, EntityUid, EntityUid)> = None;
        for (i, (u, e)) in ends.iter().enumerate() {
            let Some((s, t)) = e else { continue };
            if used[i] {
                continue;
            }
            for (j, (v, f)) in ends.iter().enumerate() {
                let Some((a, b)) = f else { continue };
                if !used[j] {
                    continue;
                }
                for p in [*s, *t] {
                    for q in [*a, *b] {
                        if let (Some(x), Some(y)) = (at(p), at(q)) {
                            let d = dist(x, y);
                            if nearest.is_none_or(|n| d < n.0) {
                                nearest = Some((d, *u, p, *v, q));
                            }
                        }
                    }
                }
            }
        }
        let Some((d, u, p, v, q)) = nearest else {
            return "the curves are not one connected chain".to_owned();
        };
        if d <= GAP {
            // Whole messages, each one template (mitcad#1626).
            let said = if d <= 1e-9 * size {
                "the curves are not one connected chain: a curve ends at another curve's end but \
                 on a point of its own; a Coincident constraint joins them"
                    .to_owned()
            } else {
                format!(
                    "the curves are not one connected chain: a curve ends {} mm from another \
                     curve's end but on a point of its own; a Coincident constraint joins them",
                    gap_text(d)
                )
            };
            mitcad_model_base::notice::said_at(
                said,
                format!(
                    "the curves are not one connected chain: c{} ends {} p{} of c{} but on a \
                     point of its own (p{}); a Coincident constraint joins them",
                    u.0,
                    apart(d, size),
                    q.0,
                    v.0,
                    p.0
                ),
                places(&[p, q]),
            )
        } else {
            mitcad_model_base::notice::said_at(
                format!(
                    "the curves are not one connected chain: a curve does not join the others \
                     (its nearest end is {} mm from another curve)",
                    gap_text(d)
                ),
                format!(
                    "the curves are not one connected chain: c{} does not join the others (its \
                     nearest end is {} mm from c{})",
                    u.0,
                    gap_text(d),
                    v.0
                ),
                places(&[p, q]),
            )
        }
    }

    /// An end of a curve left over (not `used`) and an end of a curve taken
    /// that an inactive point-to-point Coincident holds together
    /// (mitcad#3873): the left-over curve, its point, the taken curve, its
    /// point (each as Offset takes it, [`Self::offset_ends`]) and the
    /// constraint. An active one joins them already
    /// ([`crate::offset_joins::with_coincident_joins`]).
    fn inactive_coincident_end(
        &self,
        ends: &[(EntityUid, Option<(EntityUid, EntityUid)>)],
        used: &[bool],
    ) -> Option<(EntityUid, EntityUid, EntityUid, EntityUid, ConstraintUid)> {
        let canonical = |p: EntityUid| self.offset_point_aliases.get(&p).copied().unwrap_or(p);
        let end_of = |p: EntityUid, taken: bool| {
            ends.iter().zip(used).find_map(|((c, e), u)| {
                let (s, t) = (*e)?;
                (*u == taken && (s == p || t == p)).then_some(*c)
            })
        };
        self.def
            .constraints
            .iter()
            .filter(|c| !c.active)
            .find_map(|c| {
                let ConstraintKind::Coincident {
                    point: Ref::Point(a),
                    entity: Ref::Point(b),
                } = c.kind
                else {
                    return None;
                };
                let (a, b) = (canonical(a), canonical(b));
                if a == b {
                    return None;
                }
                [(a, b), (b, a)].into_iter().find_map(|(p, q)| {
                    let u = end_of(p, false)?;
                    let v = end_of(q, true)?;
                    Some((u, p, v, q, c.id))
                })
            })
    }

    /// Warnings for the free ends of an open chain (`points`) where a curve
    /// that is not in it (nor the same as one in it) ends within [`GAP`]
    /// without sharing the point: the chain stops there (mitcad#741).
    fn loose_ends(
        &self,
        points: &[EntityUid],
        chain: &[EntityUid],
        twins: &BTreeSet<EntityUid>,
        solved: &Solved,
        size: f64,
    ) -> Vec<String> {
        let mut out = Vec::new();
        // Chain Selection joins curves of the chain's kind only.
        let construction = chain
            .first()
            .and_then(|c| self.def.entity(*c))
            .is_some_and(|e| e.construction);
        for p in points {
            let Some(x) = solved.points.get(p).copied() else {
                continue;
            };
            let other = self.def.entities.iter().find_map(|e| {
                if chain.contains(&e.id) || twins.contains(&e.id) || e.construction != construction
                {
                    return None;
                }
                let (s, t) = self.offset_ends(e.id)?;
                [s, t].into_iter().find_map(|q| {
                    let y = solved.points.get(&q).copied()?;
                    (q != *p && dist(x, y) <= GAP).then_some((e.id, q, dist(x, y)))
                })
            });
            if let Some((c, q, d)) = other {
                let place = if d <= 1e-9 * size {
                    "at the same place".to_owned()
                } else {
                    format!("{} mm away", gap_text(d))
                };
                out.push(crate::said(
                    format!(
                        "the chain ends where another curve ends {place} on a point of its own; \
                         a Coincident constraint joins them"
                    ),
                    format!(
                        "the chain ends at p{}, where c{} ends {place} on a point of its own \
                         (p{}); a Coincident constraint joins them",
                        p.0, c.0, q.0
                    ),
                ));
            }
        }
        out
    }
}

/// How far apart, millimetres, curve ends may be for the reason of a chain
/// that stops or breaks to name them as meant to meet: the import's
/// geometric tolerance (mitcad#224).
const GAP: f64 = 0.01;

/// A length in a message: rounded to a micrometre, without trailing zeros.
fn short(v: f64) -> String {
    let rounded = (v * 1e6).round() / 1e6;
    format!("{}", rounded + 0.0)
}

/// A small distance for a message: `2.0e-5` or `0.012`.
fn gap_text(d: f64) -> String {
    if d < 1e-3 {
        format!("{d:.1e}")
    } else {
        format!("{d:.3}")
    }
}

/// "at" or "2.0e-5 mm from", for ends `d` apart in a sketch of `size`.
fn apart(d: f64, size: f64) -> String {
    if d <= 1e-9 * size {
        "at".to_owned()
    } else {
        format!("{} mm from", gap_text(d))
    }
}

/// How far a conic runs on past its end (`at_end`) or before its start as
/// a conic of its own (mitcad#2236), at most about `reach` away: the piece
/// of its continuation from the end (or up to the start) and the conic's
/// parameter where that piece stops. A hyperbola stops short of its
/// asymptote, an ellipse before it would turn through half of it.
fn conic_continuation(
    conic: &crate::conic::ConicPiece,
    at_end: bool,
    reach: f64,
) -> Result<(crate::conic::ConicPiece, f64), String> {
    let from = if at_end { conic.end } else { conic.start };
    let mut best = None;
    let mut step = 0.02;
    for _ in 0..64 {
        let t = if at_end { 1.0 + step } else { -step };
        let piece = if at_end {
            conic.piece(1.0, t)
        } else {
            conic.piece(t, 0.0)
        };
        let Some(piece) = piece else {
            break;
        };
        let far = if at_end { piece.end } else { piece.start };
        best = Some((piece, t));
        if dist(far, from) > reach {
            break;
        }
        step *= 2.0;
    }
    best.ok_or_else(|| {
        crate::said(
            "the conic does not run on as a conic past this end",
            "no conic continuation past the end",
        )
    })
}

/// Why a curve of `kind` is no line, a whole message for each kind
/// (mitcad#1626: a kind's name put into one message stays English).
fn not_a_line(kind: &EntityKind) -> &'static str {
    match kind {
        EntityKind::Point { .. } => "the curve is a point, not a line",
        // Not asked: the callers take a line first.
        EntityKind::Line { .. } => "the curve is a line",
        EntityKind::Circle { .. } => "the curve is a circle, not a line",
        EntityKind::Arc { .. } => "the curve is an arc, not a line",
        EntityKind::Ellipse { .. } => "the curve is an ellipse, not a line",
        EntityKind::EllipticalArc { .. } => "the curve is an elliptical arc, not a line",
        EntityKind::Spline { .. } => "the curve is a spline, not a line",
        EntityKind::FittedSpline { .. } => "the curve is a fitted spline, not a line",
        EntityKind::Conic { .. } => "the curve is a conic, not a line",
    }
}

/// Why a curve of `kind` is neither a circle nor an arc, a whole message
/// for each kind (mitcad#1626).
fn not_round(kind: &EntityKind) -> &'static str {
    match kind {
        EntityKind::Point { .. } => "the curve is a point, not a circle or an arc",
        EntityKind::Line { .. } => "the curve is a line, not a circle or an arc",
        // Not asked: the callers take circles and arcs first.
        EntityKind::Circle { .. } | EntityKind::Arc { .. } => "the curve is a circle or an arc",
        EntityKind::Ellipse { .. } => "the curve is an ellipse, not a circle or an arc",
        EntityKind::EllipticalArc { .. } => {
            "the curve is an elliptical arc, not a circle or an arc"
        }
        EntityKind::Spline { .. } => "the curve is a spline, not a circle or an arc",
        EntityKind::FittedSpline { .. } => "the curve is a fitted spline, not a circle or an arc",
        EntityKind::Conic { .. } => "the curve is a conic, not a circle or an arc",
    }
}

/// A corner Sketch Fillet rounds: two curves and the point where they end
/// together (none for two lines that meet where they would cross).
type FilletCorner = (EntityUid, EntityUid, Option<EntityUid>);

/// The curve, the part taken from its corner and its whole extent.
/// For a conic these are parameter spans, otherwise millimetres.
type FilletTake = (EntityUid, f64, f64);

/// Moves what a constraint holds of `line`'s whole extent onto `side`,
/// the line's full side ([`SketchEdit::keep_full_side`], mitcad#4086): a
/// Midpoint on it, its midpoint named anywhere (`c4:mid`), an Equal
/// length, a Symmetric of it as a curve (its ends mirrored) and an Equal
/// Spacing anchor at its middle. What holds the infinite line (a point on
/// it, an axis, a direction, Parallel, Horizontal) stays. Whether the
/// constraint held any (with `side` the same as `line`, a test that
/// changes nothing).
fn carry_extent(kind: &mut ConstraintKind, line: EntityUid, side: EntityUid) -> bool {
    fn swap(r: &mut Ref, from: Ref, to: Ref) -> bool {
        let hit = *r == from;
        if hit {
            *r = to;
        }
        hit
    }
    let mid = |r: &mut Ref| swap(r, Ref::Mid(line), Ref::Mid(side));
    // A curve that stands for the whole line: its ends, or its middle as
    // an anchor of an equal spacing.
    let whole = |r: &mut Ref| swap(r, Ref::Curve(line), Ref::Curve(side)) | mid(r);
    match kind {
        ConstraintKind::Midpoint { curve, .. } => {
            let hit = *curve == line;
            if hit {
                *curve = side;
            }
            hit
        }
        ConstraintKind::Equal { a, b } => {
            let mut hit = false;
            for c in [a, b] {
                if *c == line {
                    *c = side;
                    hit = true;
                }
            }
            hit
        }
        ConstraintKind::Symmetric { a, b, axis, .. } => whole(a) | whole(b) | mid(axis),
        ConstraintKind::EqualSpacing { anchors, .. } => {
            anchors.iter_mut().fold(false, |hit, r| whole(r) | hit)
        }
        ConstraintKind::Coincident { point, entity } => mid(point) | mid(entity),
        // On a control polygon segment (mitcad#6573).
        ConstraintKind::SegmentCoincident { point, .. } => mid(point),
        ConstraintKind::HorizontalPoints { a, b } | ConstraintKind::VerticalPoints { a, b } => {
            mid(a) | mid(b)
        }
        _ => false,
    }
}

fn can_fillet(kind: &EntityKind) -> bool {
    matches!(
        kind,
        EntityKind::Line { .. }
            | EntityKind::Arc { .. }
            | EntityKind::Conic { .. }
            | EntityKind::EllipticalArc { .. }
    )
}

fn conic_fillet_does_not_fit(radius: f64) -> String {
    format!(
        "the fillet radius {} mm does not fit at the conic corner",
        short(radius)
    )
}

/// Why Sketch Fillet does not round a corner of a curve: what it takes,
/// without the curve's kind as a value (mitcad#4840).
fn not_filleted(id: EntityUid) -> String {
    format!(
        "c{} is not a line, a circular arc, an elliptical arc or a conic, whose corners Sketch Fillet rounds",
        id.0
    )
}

struct Corner {
    point: P2,
    end_a: EntityUid,
    end_b: EntityUid,
    dir_a: P2,
    dir_b: P2,
    len_a: f64,
    len_b: f64,
}

/// Where Trim and Break cut a curve: where another curve crosses it, or at
/// a sketch point lying on it (mitcad#3681).
struct Cut {
    /// The parameter on the cut curve.
    t: f64,
    /// What cuts it there.
    by: CutBy,
    /// How far an existing point may lie from the cut and still become the
    /// end there (mitcad#1191).
    reach: f64,
}

/// What cuts a curve at a [`Cut`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CutBy {
    /// A curve crossing it.
    Curve(EntityUid),
    /// A sketch point lying on it, none of its own (mitcad#3681): the cut
    /// end there is that point.
    Point(EntityUid),
}

/// How far a sketch point may lie from a curve, relative to the sketch
/// size (at least 1 mm), and still cut it in Trim and Break (mitcad#3681).
/// The app's preview (`app/sketch/TrimPiece.cpp`, `kPointOn`) takes the
/// same.
const POINT_ON: f64 = 1e-6;

/// How far an existing point may lie from a trim's cut where the curves
/// touch (are tangent) and still become the end there (mitcad#1191),
/// relative to the sketch size. A point the solve holds on two touching
/// curves within its tolerance (1e-9 of the size) can lie off the contact
/// along them by about the square root of twice that, so the computed
/// contact is only that accurate: two arcs trimmed one after the other at
/// their contact were left with ends 2e-6 mm apart.
const TANGENT_REACH: f64 = 5e-5;

/// How far from parallel (the sine of the angle between them) the
/// directions of two curves may be where they meet and still count as
/// touching: a trim's cut where the curves touch, and a cut end joined to a
/// curve it meets tangentially (mitcad#1220).
const TANGENT_JOIN: f64 = 1e-3;

struct Chain {
    /// Curves in order, and whether each runs forward along the chain.
    curves: Vec<(EntityUid, bool)>,
    closed: bool,
    /// What the offset is to say (mitcad#741): a repeat left out, a loose
    /// end.
    warnings: Vec<String>,
}

/// An offset curve in chain direction.
enum Offset {
    Line(P2, P2),
    Arc {
        center: P2,
        radius: f64,
        /// Angles in chain direction.
        start: f64,
        end: f64,
        ccw: bool,
    },
    Circle(P2, f64),
}

impl Offset {
    fn at(center: P2, r: f64, a: f64) -> P2 {
        [center[0] + r * a.cos(), center[1] + r * a.sin()]
    }

    fn start(&self) -> P2 {
        match self {
            Self::Line(a, _) => *a,
            Self::Arc {
                center,
                radius,
                start,
                ..
            } => Self::at(*center, *radius, *start),
            Self::Circle(c, r) => Self::at(*c, *r, 0.0),
        }
    }

    fn end(&self) -> P2 {
        match self {
            Self::Line(_, b) => *b,
            Self::Arc {
                center,
                radius,
                end,
                ..
            } => Self::at(*center, *radius, *end),
            Self::Circle(c, r) => Self::at(*c, *r, 0.0),
        }
    }

    /// The direction of travel along the chain at an arc's angle `a`.
    fn along_arc(a: f64, ccw: bool) -> P2 {
        let t = [-a.sin(), a.cos()];
        if ccw { t } else { scale(t, -1.0) }
    }

    /// The direction of travel along the chain at the start.
    fn start_direction(&self) -> P2 {
        match self {
            Self::Line(a, b) => unit(sub(*b, *a)),
            Self::Arc { start, ccw, .. } => Self::along_arc(*start, *ccw),
            Self::Circle(..) => [0.0, 0.0],
        }
    }

    /// The direction of travel along the chain at the end.
    fn end_direction(&self) -> P2 {
        match self {
            Self::Line(a, b) => unit(sub(*b, *a)),
            Self::Arc { end, ccw, .. } => Self::along_arc(*end, *ccw),
            Self::Circle(..) => [0.0, 0.0],
        }
    }

    /// The size of the curve: a line's length, a circle's diameter.
    fn extent(&self) -> f64 {
        match self {
            Self::Line(a, b) => dist(*a, *b),
            Self::Arc { radius, .. } | Self::Circle(_, radius) => 2.0 * radius,
        }
    }

    fn as_curve(&self) -> Curve2 {
        match self {
            // Long enough to meet a neighbour beyond its end.
            Self::Line(a, b) => {
                let d = sub(*b, *a);
                Curve2::Line {
                    a: sub(*a, scale(d, 10.0)),
                    b: add(*b, scale(d, 10.0)),
                }
            }
            Self::Arc { center, radius, .. } | Self::Circle(center, radius) => Curve2::Circle {
                center: *center,
                radius: *radius,
                start: 0.0,
            },
        }
    }
}

/// Where two offset curves meet, nearest `near`.
fn meet(a: &Offset, b: &Offset, near: P2) -> Option<P2> {
    let (ca, cb) = (a.as_curve(), b.as_curve());
    let size = dist(a.start(), a.end())
        .max(dist(b.start(), b.end()))
        .max(1.0);
    let hits = intersections(&ca, &cb, 1e-9 * size * 100.0);
    if hits.is_empty() && dist(a.end(), b.start()) <= 1e-9 * size {
        return Some(a.end());
    }
    hits.into_iter()
        .map(|h| h.point)
        .min_by(|p, q| dist(*p, near).total_cmp(&dist(*q, near)))
}

/// The size of the sketch: the diagonal of all curves' bounds.
fn sketch_size(curves: &BTreeMap<EntityUid, Curve2>) -> f64 {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for c in curves.values() {
        let (lo, hi) = c.bounds();
        for k in 0..2 {
            min[k] = min[k].min(lo[k]);
            max[k] = max[k].max(hi[k]);
        }
    }
    if min[0].is_finite() {
        dist(min, max).max(1.0)
    } else {
        1.0
    }
}

/// Replaces entity references by their copies.
pub(super) fn remap(kind: &mut ConstraintKind, copies: &BTreeMap<EntityUid, EntityUid>) {
    let m = |u: &mut EntityUid| {
        if let Some(c) = copies.get(u) {
            *u = *c;
        }
    };
    // A midpoint is its curve's copy's (mitcad#3356), a handle's tip its
    // spline's and fit point's copies' (mitcad#6707).
    let mr = |r: &mut Ref| *r = r.remapped(|u| copies.get(&u).copied().unwrap_or(u));
    use ConstraintKind as K;
    match kind {
        K::Coincident { point, entity } => {
            mr(point);
            mr(entity);
        }
        K::Horizontal { line } | K::Vertical { line } => m(line),
        K::HorizontalPoints { a, b } | K::VerticalPoints { a, b } => {
            mr(a);
            mr(b);
        }
        K::Parallel { a, b }
        | K::Perpendicular { a, b, .. }
        | K::Collinear { a, b }
        | K::Equal { a, b }
        | K::Concentric { a, b } => {
            m(a);
            m(b);
        }
        K::Tangent { a, b, at } | K::Smooth { a, b, at } => {
            m(a);
            m(b);
            if let Some(p) = at {
                m(p);
            }
        }
        K::Midpoint { point, curve } => {
            m(point);
            m(curve);
        }
        K::Symmetric { a, b, axis, .. } => {
            mr(a);
            mr(b);
            mr(axis);
        }
        K::EqualSpacing {
            anchors, direction, ..
        } => {
            anchors.iter_mut().for_each(mr);
            if let Some(d) = direction {
                m(d);
            }
        }
        // Tangent handles: their copies' spline and fit point (mitcad#3619).
        K::HandleHorizontal { handle } | K::HandleVertical { handle } => {
            *handle = remapped_handle(*handle, copies);
        }
        K::HandleParallel { handle, to }
        | K::HandlePerpendicular { handle, to }
        | K::HandleCollinear { handle, to }
        | K::HandleEqual { a: handle, b: to } => {
            *handle = remapped_handle(*handle, copies);
            *to = to.remapped(|u| copies.get(&u).copied().unwrap_or(u));
        }
        K::HandleTangent { handle, curve } => {
            *handle = remapped_handle(*handle, copies);
            m(curve);
        }
        // Control polygon segments: their copies' spline and points
        // (mitcad#4706).
        K::SegmentHorizontal { segment } | K::SegmentVertical { segment } => {
            *segment = segment.remapped(|u| copies.get(&u).copied().unwrap_or(u));
        }
        K::SegmentParallel { segment, to }
        | K::SegmentPerpendicular { segment, to }
        | K::SegmentEqual { segment, to }
        | K::SegmentCollinear { segment, to } => {
            *segment = segment.remapped(|u| copies.get(&u).copied().unwrap_or(u));
            *to = to.remapped(|u| copies.get(&u).copied().unwrap_or(u));
        }
        // And the point held on one (mitcad#6573).
        K::SegmentCoincident { point, segment } => {
            mr(point);
            *segment = segment.remapped(|u| copies.get(&u).copied().unwrap_or(u));
        }
        K::SegmentMidpoint { point, segment } => {
            m(point);
            *segment = segment.remapped(|u| copies.get(&u).copied().unwrap_or(u));
        }
    }
}

/// A handle on the copies of its spline and fit point (mitcad#3619).
pub(super) fn remapped_handle(
    h: crate::spline_handles::HandleRef,
    copies: &BTreeMap<EntityUid, EntityUid>,
) -> crate::spline_handles::HandleRef {
    h.remapped(|u| copies.get(&u).copied().unwrap_or(u))
}

/// A point of a command: `[x, y]` or an existing point `"p3"`.
pub fn point_input(value: &serde_json::Value) -> Result<PointInput, String> {
    match value {
        serde_json::Value::String(text) => super::point_serde::parse(text)
            .map(PointInput::Existing)
            .map_err(|e| e.to_string()),
        serde_json::Value::Array(xy) if xy.len() == 2 => {
            let x = xy[0].as_f64().ok_or("a point is [x, y] or \"p<n>\"")?;
            let y = xy[1].as_f64().ok_or("a point is [x, y] or \"p<n>\"")?;
            Ok(PointInput::At([x, y]))
        }
        _ => Err("a point is [x, y] or \"p<n>\"".to_owned()),
    }
}

/// The message a person reads of an error's text (its tail left out).
fn notice_message(text: &str) -> String {
    mitcad_model_base::notice::user_message(text)
}

/// A level or plumb constraint after a quarter turn: a horizontal one is
/// vertical then and the other way round; None for one that means the same
/// in any direction. Also a 3D sketch's planar relations (mitcad#6144,
/// `crate::spatial_move`).
pub(crate) fn quarter_turned(kind: &ConstraintKind) -> Option<ConstraintKind> {
    use ConstraintKind as K;
    Some(match kind {
        K::Horizontal { line } => K::Vertical { line: *line },
        K::Vertical { line } => K::Horizontal { line: *line },
        K::HorizontalPoints { a, b } => K::VerticalPoints { a: *a, b: *b },
        K::VerticalPoints { a, b } => K::HorizontalPoints { a: *a, b: *b },
        K::EqualSpacing {
            anchors,
            mode: mode @ (SpacingMode::Horizontal | SpacingMode::Vertical),
            direction,
        } => K::EqualSpacing {
            anchors: anchors.clone(),
            mode: if *mode == SpacingMode::Horizontal {
                SpacingMode::Vertical
            } else {
                SpacingMode::Horizontal
            },
            direction: *direction,
        },
        // A level or plumb handle (mitcad#3619).
        K::HandleHorizontal { handle } => K::HandleVertical { handle: *handle },
        K::HandleVertical { handle } => K::HandleHorizontal { handle: *handle },
        // A level or plumb control polygon segment (mitcad#4706).
        K::SegmentHorizontal { segment } => K::SegmentVertical { segment: *segment },
        K::SegmentVertical { segment } => K::SegmentHorizontal { segment: *segment },
        _ => return None,
    })
}
