// SPDX-License-Identifier: MIT
//! Parametric sketches under a drawing view (mitcad#5811;
//! reference/drawing-annotations.md, "Drawing sketches"): what a view
//! keeps of them.
//!
//! A drawing sketch is the design sketch's own data ([`Entity`],
//! [`Constraint`], [`Dimension`]) solved by the sketch solver
//! ([`crate::sketch::solve::solve`]), kept under one view of a sheet and
//! never in the design's timeline: nothing in it drives the model.
//!
//! - Its coordinates are true size: model millimetres in the view's plane,
//!   so a 10 mm driving length is 10 mm of the model and the view's scale
//!   is applied once, when the view is drawn on the sheet. They are the
//!   view's own coordinates turned back by [`ViewSketch::turn`]: when the
//!   view is turned on the sheet the turn grows, so the sketch turns with
//!   the view and its Horizontal and Vertical stay as they were drawn.
//! - Driving dimensions keep their value as written (`10 mm`, `0.5 in`, an
//!   expression of the design's parameters): evaluated in model units on
//!   every solve, so a new view scale changes nothing of them. They follow
//!   renames and copies of what they name (`design_names.rs`).
//! - Projected lines ([`SketchLink`]) are fixed reference curves linked to
//!   an edge the view shows (its [`ViewPick`]): found again on every draw,
//!   moved where the view sees the edge now before the solve, kept where
//!   they were (and named broken) when it is gone.
//! - On a model space view a link names a drafted line, arc, circle or
//!   polyline segment instead ([`LinkSource::Drafted`], mitcad#6831), by
//!   its handle and the block references it is seen through: found again
//!   and followed in the same way.
//! - Each own curve draws with its own width and pattern
//!   ([`SketchLinePen`]); Hidden curves ([`ViewSketch::hidden`]) are not
//!   drawn on the sheet but still bound hatches and hold constraints;
//!   construction curves are neither drawn nor bound hatches.
//! - Its hatches ([`SketchHatch`]) fill the closed area around their point
//!   that the view's visible edges, its own lines and arcs and the
//!   sketch's curves (hidden ones too) bound.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use mitcad_drafting::DraftedItem;

use super::P2;
use super::annotate_def::{PenPattern, PenWidth, ViewPick};
use super::hatch_def::{HATCH_SPACING_MAX, HATCH_SPACING_MIN, HatchAngle};
use crate::expr::Expr;
use crate::ids::EntityUid;
use crate::sketch::solve::{DimensionInput, Solved, solve};
use crate::sketch::{
    Constraint, ConstraintKind, ConstraintUid, Dimension, DimensionKind, Entity, EntityKind, Ref,
};

/// The spacing of a drawing sketch's hatch when none is given, paper mm:
/// a drawn hatch's (mitcad#3323).
pub const SKETCH_HATCH_SPACING: f64 = 2.5;

fn hatch_spacing() -> f64 {
    SKETCH_HATCH_SPACING
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// What evaluates a driving dimension's value as written (mm, radians).
pub type DimensionValue<'a> = dyn Fn(&Dimension<String>, &str) -> Result<f64, String> + 'a;

/// The message of an edit whose sketch no longer solves.
pub const NOT_SOLVED: &str =
    "the sketch cannot be solved with this change: its constraints and dimensions cannot all hold";
/// The message of an edit whose constraints contradict one another.
pub const CONFLICT: &str =
    "this contradicts the sketch's other constraints and dimensions, so it was not made";
/// The message of a constraint or dimension the others already hold.
pub const REDUNDANT: &str =
    "the sketch's other constraints and dimensions already hold this, so it was not added";

/// A parametric sketch under a drawing view (mitcad#5811).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewSketch {
    /// Unique in its view, from 1.
    pub id: u32,
    /// `Sketch1`, as the Drawings panel lists it under its view.
    pub name: String,
    /// How far its coordinates are turned in the view's, degrees
    /// counter-clockwise: the view's own turns since it was made
    /// (mitcad#729's turn of a view on the sheet).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
    /// Not drawn on the sheet (its eye in the Drawings panel); kept with
    /// everything in it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<Entity>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
    /// Driving dimensions with their values as written (`"10 mm"`),
    /// driven ones without.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<Dimension<String>>,
    /// Its curves projected from the view's edges.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<SketchLink>,
    /// The widths and patterns of its own curves; thin and continuous
    /// where none is given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pens: Vec<SketchLinePen>,
    /// Its curves hidden outside the sketch: not drawn on the sheet, still
    /// a hatch's boundary and a constraint's reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<Ref>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hatches: Vec<SketchHatch>,
}

/// A curve of a drawing sketch projected from what its view shows: a fixed
/// reference curve where the view sees it. In files `{"curve", "pick"}`
/// for an edge of the model and `{"curve", "drafted"}` for an item of the
/// 2D drafting (mitcad#6831).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "SketchLinkForm", into = "SketchLinkForm")]
pub struct SketchLink {
    pub curve: Ref,
    pub source: LinkSource,
}

/// What a projected curve was projected from.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkSource {
    /// An edge of a body a design view shows.
    Edge(Box<ViewPick>),
    /// A drafted line, arc, circle or polyline segment a model space view
    /// shows.
    Drafted(DraftedItem),
}

impl SketchLink {
    /// The edge it follows, when it follows one.
    pub fn edge(&self) -> Option<&ViewPick> {
        match &self.source {
            LinkSource::Edge(pick) => Some(pick),
            LinkSource::Drafted(_) => None,
        }
    }

    /// [`SketchLink::edge`], to change.
    pub fn edge_mut(&mut self) -> Option<&mut ViewPick> {
        match &mut self.source {
            LinkSource::Edge(pick) => Some(pick),
            LinkSource::Drafted(_) => None,
        }
    }

    /// The drafted item it follows, when it follows one.
    pub fn drafted(&self) -> Option<&DraftedItem> {
        match &self.source {
            LinkSource::Edge(_) => None,
            LinkSource::Drafted(item) => Some(item),
        }
    }
}

/// A [`SketchLink`] as files keep it.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SketchLinkForm {
    curve: Ref,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pick: Option<Box<ViewPick>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drafted: Option<DraftedItem>,
}

impl TryFrom<SketchLinkForm> for SketchLink {
    type Error = String;

    fn try_from(form: SketchLinkForm) -> Result<Self, String> {
        let source = match (form.pick, form.drafted) {
            (Some(pick), None) => LinkSource::Edge(pick),
            (None, Some(item)) => LinkSource::Drafted(item),
            _ => {
                return Err(
                    "a projected curve follows either an edge of the model or a drafted item"
                        .to_owned(),
                );
            }
        };
        Ok(Self {
            curve: form.curve,
            source,
        })
    }
}

impl From<SketchLink> for SketchLinkForm {
    fn from(link: SketchLink) -> Self {
        let (pick, drafted) = match link.source {
            LinkSource::Edge(pick) => (Some(pick), None),
            LinkSource::Drafted(item) => (None, Some(item)),
        };
        Self {
            curve: link.curve,
            pick,
            drafted,
        }
    }
}

/// The width and the pattern of a drawing sketch's own curve.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchLinePen {
    pub curve: Ref,
    #[serde(default)]
    pub width: PenWidth,
    #[serde(default)]
    pub pattern: PenPattern,
}

/// A hatch of a drawing sketch: the closed area around `at` (the sketch's
/// coordinates) filled with lines `spacing` paper mm apart.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchHatch {
    /// Unique in its sketch, from 1: `h1`.
    pub id: u32,
    pub at: P2,
    #[serde(default)]
    pub angle: HatchAngle,
    #[serde(default = "hatch_spacing")]
    pub spacing: f64,
}

/// `p` turned `degrees` counter-clockwise about the origin.
fn turned(p: P2, degrees: f64) -> P2 {
    if degrees == 0.0 {
        return p;
    }
    let (s, c) = degrees.to_radians().sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

/// Checks a hatch's spacing, paper mm.
pub fn check_hatch_spacing(spacing: f64) -> Result<(), String> {
    if spacing.is_finite() && (HATCH_SPACING_MIN..=HATCH_SPACING_MAX).contains(&spacing) {
        Ok(())
    } else {
        Err(format!(
            "a hatch's spacing is from {HATCH_SPACING_MIN} to {HATCH_SPACING_MAX} mm of paper"
        ))
    }
}

/// What a drawing sketch's item id names (`c3`, `p2`, `k4`, `h1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SketchItemId {
    Entity(Ref),
    Constraint(ConstraintUid),
    Hatch(u32),
}

impl std::str::FromStr for SketchItemId {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if let Some(n) = text.strip_prefix('h') {
            return n
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .map(Self::Hatch)
                .ok_or_else(|| format!("“{text}” names no hatch: a hatch is h<number>"));
        }
        if text.starts_with('k') {
            return text
                .parse::<ConstraintUid>()
                .map(Self::Constraint)
                .map_err(|e| e.to_string());
        }
        text.parse::<Ref>()
            .map(Self::Entity)
            .map_err(|_| format!("“{text}” names nothing of a sketch: p<n>, c<n>, k<n> or h<n>"))
    }
}

impl ViewSketch {
    pub fn new(id: u32, name: String) -> Self {
        Self {
            id,
            name,
            turn: 0.0,
            off: false,
            entities: Vec::new(),
            constraints: Vec::new(),
            dimensions: Vec::new(),
            links: Vec::new(),
            pens: Vec::new(),
            hidden: Vec::new(),
            hatches: Vec::new(),
        }
    }

    /// A point of the sketch in its view's coordinates.
    pub fn to_view(&self, p: P2) -> P2 {
        turned(p, self.turn)
    }

    /// A point of its view in the sketch's coordinates.
    pub fn from_view(&self, p: P2) -> P2 {
        turned(p, -self.turn)
    }

    /// An angle of the sketch (radians) in its view's coordinates.
    pub fn angle_to_view(&self, angle: f64) -> f64 {
        angle + self.turn.to_radians()
    }

    pub fn entity(&self, id: EntityUid) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id)
    }

    fn entity_mut(&mut self, id: EntityUid) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|e| e.id == id)
    }

    /// A curve of it, or why there is none.
    pub fn curve(&self, id: EntityUid) -> Result<&Entity, String> {
        match self.entity(id) {
            Some(e) if !e.is_point() => Ok(e),
            Some(_) => Err(format!(
                "{} is a point, not a line or a curve",
                Ref::Point(id)
            )),
            None => Err(format!("the sketch has no curve {}", Ref::Curve(id))),
        }
    }

    /// The link of a projected curve.
    pub fn link(&self, curve: EntityUid) -> Option<&SketchLink> {
        self.links.iter().find(|l| l.curve.uid() == curve)
    }

    /// Whether a curve of it follows the 2D drafting (mitcad#6831).
    pub fn follows_drafting(&self) -> bool {
        self.links.iter().any(|l| l.drafted().is_some())
    }

    /// Forgets the drafted items its curves follow (mitcad#6831: pasted
    /// into another drawing, whose drafting is another one): the curves
    /// stay where they are as fixed reference lines.
    pub fn leave_drafting(&mut self) {
        self.links.retain(|l| l.drafted().is_none());
    }

    /// Moves everything in it by `by` of its view's coordinates.
    pub fn moved_in_view(&mut self, by: P2) {
        let by = self.from_view(by);
        let moved = |p: &mut P2| *p = [p[0] + by[0], p[1] + by[1]];
        for e in &mut self.entities {
            if let EntityKind::Point { at } = &mut e.kind {
                moved(at);
            }
        }
        for d in &mut self.dimensions {
            if let Some(at) = &mut d.text {
                moved(at);
            }
        }
        for h in &mut self.hatches {
            moved(&mut h.at);
        }
    }

    /// The width and pattern its own curve draws with.
    pub fn pen(&self, curve: EntityUid) -> (PenWidth, PenPattern) {
        self.pens
            .iter()
            .find(|p| p.curve.uid() == curve)
            .map_or((PenWidth::Thin, PenPattern::Continuous), |p| {
                (p.width, p.pattern)
            })
    }

    /// Sets its own curve's width and pattern, each where given.
    pub fn set_pen(
        &mut self,
        curve: EntityUid,
        width: Option<PenWidth>,
        pattern: Option<PenPattern>,
    ) {
        let (w, p) = self.pen(curve);
        let pen = SketchLinePen {
            curve: Ref::Curve(curve),
            width: width.unwrap_or(w),
            pattern: pattern.unwrap_or(p),
        };
        self.pens.retain(|p| p.curve.uid() != curve);
        if (pen.width, pen.pattern) != (PenWidth::Thin, PenPattern::Continuous) {
            self.pens.push(pen);
        }
    }

    pub fn is_hidden(&self, curve: EntityUid) -> bool {
        self.hidden.iter().any(|r| r.uid() == curve)
    }

    /// Hides its own curve outside the sketch, or shows it again.
    pub fn set_hidden(&mut self, curve: EntityUid, hidden: bool) {
        self.hidden.retain(|r| r.uid() != curve);
        if hidden {
            self.hidden.push(Ref::Curve(curve));
        }
    }

    /// The number of the next new point or curve.
    pub fn next_entity(&self) -> u32 {
        self.entities.iter().map(|e| e.id.0).max().unwrap_or(0) + 1
    }

    /// The number of the next new constraint or dimension.
    pub fn next_constraint(&self) -> u32 {
        let constraints = self.constraints.iter().map(|c| c.id.0);
        let dimensions = self.dimensions.iter().map(|d| d.id.0);
        constraints.chain(dimensions).max().unwrap_or(0) + 1
    }

    /// The number of the next new hatch.
    pub fn next_hatch(&self) -> u32 {
        self.hatches.iter().map(|h| h.id).max().unwrap_or(0) + 1
    }

    pub fn add_point(&mut self, at: P2) -> EntityUid {
        let id = EntityUid(self.next_entity());
        self.entities.push(Entity::point(id, at));
        id
    }

    pub fn add_curve(&mut self, kind: EntityKind) -> EntityUid {
        let id = EntityUid(self.next_entity());
        self.entities.push(Entity::new(id, kind));
        id
    }

    pub fn add_constraint(&mut self, kind: ConstraintKind) -> ConstraintUid {
        let id = ConstraintUid(self.next_constraint());
        self.constraints.push(Constraint {
            id,
            kind,
            active: true,
            inactive_reason: None,
        });
        id
    }

    /// A driving dimension with its value as written, or (None) a driven
    /// one.
    pub fn add_dimension(&mut self, kind: DimensionKind, value: Option<String>) -> ConstraintUid {
        let id = ConstraintUid(self.next_constraint());
        self.dimensions.push(Dimension::new(id, kind, value));
        id
    }

    /// Whether the value of a driving dimension reads the design's
    /// parameter `name` (mitcad#6734).
    pub fn uses_parameter(&self, name: &str) -> bool {
        self.a_value_reads(name, &|expr| expr.references().contains(&name))
    }

    /// Whether the value of a driving dimension looks something up in the
    /// design's table `table`, in its column `column` when given
    /// (mitcad#6734).
    pub fn uses_table(&self, table: &str, column: Option<&str>) -> bool {
        self.a_value_reads(table, &|expr| {
            expr.table_references()
                .into_iter()
                .any(|(t, c)| t == table && column.is_none_or(|column| column == c))
        })
    }

    /// Whether `reads` holds for a driving dimension's value; only values
    /// with `name` in their text are parsed.
    fn a_value_reads(&self, name: &str, reads: &dyn Fn(&Expr) -> bool) -> bool {
        self.dimensions
            .iter()
            .filter_map(|d| d.value.as_deref())
            .filter(|text| text.contains(name))
            .any(|text| Expr::parse(text).is_ok_and(|expr| reads(&expr)))
    }

    /// Marks a curve and its points as fixed reference geometry: a
    /// projected curve, which the solver does not move.
    pub fn make_reference(&mut self, curve: EntityUid) {
        let points = self
            .entity(curve)
            .map(|e| e.kind.points())
            .unwrap_or_default();
        for id in points.into_iter().chain([curve]) {
            if let Some(e) = self.entity_mut(id) {
                e.reference = true;
                e.fixed = true;
            }
        }
    }

    /// Whether a curve is construction geometry.
    pub fn is_construction(&self, curve: EntityUid) -> bool {
        self.entity(curve).is_some_and(|e| e.construction)
    }

    /// Makes its own curve construction geometry or a normal one again.
    pub fn set_construction(&mut self, curve: EntityUid, construction: bool) -> Result<(), String> {
        let entity = self
            .entity_mut(curve)
            .ok_or_else(|| format!("the sketch has no curve {}", Ref::Curve(curve)))?;
        if entity.reference {
            return Err("a projected line stays a reference line".to_owned());
        }
        entity.construction = construction;
        Ok(())
    }

    /// Solves it from its stored positions, each driving dimension's value
    /// as `value` evaluates it (mm, radians), and stores the solution.
    /// Refused, and nothing changed, when it does not solve or its
    /// constraints contradict one another.
    pub fn solve(&mut self, value: &DimensionValue<'_>) -> Result<Solved, String> {
        let mut values: Vec<Option<f64>> = Vec::with_capacity(self.dimensions.len());
        for d in &self.dimensions {
            values.push(match &d.value {
                Some(text) => Some(value(d, text)?),
                None => None,
            });
        }
        let inputs: Vec<DimensionInput<'_>> = self
            .dimensions
            .iter()
            .zip(&values)
            .filter(|(d, _)| d.active)
            .map(|(d, v)| DimensionInput {
                id: d.id,
                kind: &d.kind,
                value: *v,
            })
            .collect();
        let constraints: Vec<Constraint> = self
            .constraints
            .iter()
            .filter(|c| c.active)
            .cloned()
            .collect();
        let solved = solve(&self.entities, &constraints, &inputs).map_err(|e| {
            if e.status.conflicts.is_empty() {
                NOT_SOLVED.to_owned()
            } else {
                CONFLICT.to_owned()
            }
        })?;
        if !solved.status.conflicts.is_empty() {
            return Err(CONFLICT.to_owned());
        }
        solved.store(&mut self.entities);
        Ok(solved)
    }

    /// Removes items by their ids (`c3`, `p2`, `k4`, `h1`) with what goes
    /// with them: a curve's points no other curve uses, the curves on a
    /// removed point, the constraints and dimensions of what is removed,
    /// and a removed curve's link, pen and hidden mark. The removed ids.
    pub fn remove(&mut self, items: &[SketchItemId]) -> Result<Vec<String>, String> {
        let mut entities: BTreeSet<EntityUid> = BTreeSet::new();
        let mut constraints: BTreeSet<ConstraintUid> = BTreeSet::new();
        let mut hatches: BTreeSet<u32> = BTreeSet::new();
        for item in items {
            match *item {
                SketchItemId::Entity(r) => {
                    if self.entity(r.uid()).is_none() {
                        return Err(format!("the sketch has nothing called {r}"));
                    }
                    entities.insert(r.uid());
                }
                SketchItemId::Constraint(k) => {
                    if !self.constraints.iter().any(|c| c.id == k)
                        && !self.dimensions.iter().any(|d| d.id == k)
                    {
                        return Err(format!("the sketch has no constraint or dimension {k}"));
                    }
                    constraints.insert(k);
                }
                SketchItemId::Hatch(h) => {
                    if !self.hatches.iter().any(|x| x.id == h) {
                        return Err(format!("the sketch has no hatch h{h}"));
                    }
                    hatches.insert(h);
                }
            }
        }
        // The curves on a removed point go with it.
        let curves_on: Vec<EntityUid> = self
            .entities
            .iter()
            .filter(|e| !e.is_point() && e.kind.points().iter().any(|p| entities.contains(p)))
            .map(|e| e.id)
            .collect();
        entities.extend(curves_on);
        // A removed curve's points no curve left uses.
        let kept_points: BTreeSet<EntityUid> = self
            .entities
            .iter()
            .filter(|e| !e.is_point() && !entities.contains(&e.id))
            .flat_map(|e| e.kind.points())
            .collect();
        let lone: Vec<EntityUid> = self
            .entities
            .iter()
            .filter(|e| !e.is_point() && entities.contains(&e.id))
            .flat_map(|e| e.kind.points())
            .filter(|p| !kept_points.contains(p))
            .collect();
        entities.extend(lone);
        let mut removed: Vec<String> = Vec::new();
        for e in &self.entities {
            if entities.contains(&e.id) {
                removed.push(if e.is_point() {
                    Ref::Point(e.id).to_string()
                } else {
                    Ref::Curve(e.id).to_string()
                });
            }
        }
        self.entities.retain(|e| !entities.contains(&e.id));
        let gone = |refs: Vec<Ref>| refs.iter().any(|r| entities.contains(&r.uid()));
        for c in &self.constraints {
            if constraints.contains(&c.id) || gone(c.kind.refs()) {
                removed.push(c.id.to_string());
            }
        }
        self.constraints
            .retain(|c| !constraints.contains(&c.id) && !gone(c.kind.refs()));
        for d in &self.dimensions {
            if constraints.contains(&d.id) || gone(d.kind.refs()) {
                removed.push(d.id.to_string());
            }
        }
        self.dimensions
            .retain(|d| !constraints.contains(&d.id) && !gone(d.kind.refs()));
        self.links.retain(|l| !entities.contains(&l.curve.uid()));
        self.pens.retain(|p| !entities.contains(&p.curve.uid()));
        self.hidden.retain(|r| !entities.contains(&r.uid()));
        for h in &hatches {
            removed.push(format!("h{h}"));
        }
        self.hatches.retain(|h| !hatches.contains(&h.id));
        Ok(removed)
    }

    /// Checks what a file or a command gave it: unique ids, curves on
    /// points it has, links, pens and hidden marks on its curves, hatches'
    /// spacings.
    pub fn check(&self) -> Result<(), String> {
        let mut seen: BTreeSet<EntityUid> = BTreeSet::new();
        for e in &self.entities {
            if !seen.insert(e.id) {
                return Err(format!(
                    "{}: two of its items are numbered {}",
                    self.name, e.id.0
                ));
            }
        }
        for e in self.entities.iter().filter(|e| !e.is_point()) {
            for p in e.kind.points() {
                if !self.entity(p).is_some_and(Entity::is_point) {
                    return Err(format!(
                        "{}: a curve of it runs to a point it does not have",
                        self.name
                    ));
                }
            }
        }
        let curve = |r: &Ref| self.entity(r.uid()).is_some_and(|e| !e.is_point());
        if !self.links.iter().all(|l| curve(&l.curve))
            || !self.pens.iter().all(|p| curve(&p.curve))
            || !self.hidden.iter().all(curve)
        {
            return Err(format!(
                "{}: a projection, a line style or a hidden mark names no curve of it",
                self.name
            ));
        }
        for h in &self.hatches {
            check_hatch_spacing(h.spacing)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_sketch() -> ViewSketch {
        let mut s = ViewSketch::new(1, "Sketch1".to_owned());
        let a = s.add_point([0.0, 0.0]);
        let b = s.add_point([7.0, 1.0]);
        s.add_curve(EntityKind::Line {
            start: a,
            end: b,
            centerline: false,
        });
        s
    }

    fn values(_: &Dimension<String>, text: &str) -> Result<f64, String> {
        text.trim_end_matches(" mm")
            .parse::<f64>()
            .map_err(|e| e.to_string())
    }

    #[test]
    fn a_driving_length_holds_in_true_size() {
        let mut s = line_sketch();
        let line = EntityUid(3);
        let a = EntityUid(1);
        s.entity_mut(a).unwrap().fixed = true;
        s.add_constraint(ConstraintKind::Horizontal { line });
        s.add_dimension(DimensionKind::Length { line }, Some("10 mm".to_owned()));
        let solved = s.solve(&values).unwrap();
        match solved.curves.get(&line) {
            Some(crate::sketch::geometry::Curve2::Line { a, b }) => {
                assert!(((b[0] - a[0]).hypot(b[1] - a[1]) - 10.0).abs() < 1e-6);
                assert!((b[1] - a[1]).abs() < 1e-6);
            }
            other => panic!("{other:?}"),
        }
        // The value stays as written.
        assert_eq!(s.dimensions[0].value.as_deref(), Some("10 mm"));
        // Saved and read again: the same.
        let text = serde_json::to_string(&s).unwrap();
        let back: ViewSketch = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
        back.check().unwrap();
    }

    #[test]
    fn a_contradiction_is_refused_in_words() {
        let mut s = line_sketch();
        let line = EntityUid(3);
        s.add_constraint(ConstraintKind::Horizontal { line });
        s.add_constraint(ConstraintKind::Vertical { line });
        s.add_dimension(DimensionKind::Length { line }, Some("10".to_owned()));
        let error = s.solve(&values).unwrap_err();
        assert!(error == CONFLICT || error == NOT_SOLVED, "{error}");
        assert!(!error.contains('k') || !error.chars().any(|c| c.is_ascii_digit()));
    }

    #[test]
    fn removing_a_line_takes_its_points_constraints_and_styles() {
        let mut s = line_sketch();
        let line = EntityUid(3);
        s.add_constraint(ConstraintKind::Horizontal { line });
        s.set_pen(line, Some(PenWidth::Thick), None);
        s.set_hidden(line, true);
        s.hatches.push(SketchHatch {
            id: 1,
            at: [1.0, 1.0],
            angle: HatchAngle::Deg45,
            spacing: SKETCH_HATCH_SPACING,
        });
        assert_eq!(s.pen(line), (PenWidth::Thick, PenPattern::Continuous));
        s.set_pen(line, None, Some(PenPattern::Dotted));
        assert_eq!(s.pen(line), (PenWidth::Thick, PenPattern::Dotted));
        let removed = s
            .remove(&["c3".parse().unwrap(), "h1".parse().unwrap()])
            .unwrap();
        assert_eq!(removed, ["p1", "p2", "c3", "k1", "h1"]);
        assert!(s.entities.is_empty() && s.constraints.is_empty());
        assert!(s.pens.is_empty() && s.hidden.is_empty() && s.hatches.is_empty());
    }

    /// A link to the drafting beside one to an edge (mitcad#6831): each in
    /// its own form in the file, an edge's as before, and neither or both
    /// refused.
    #[test]
    fn a_link_names_an_edge_or_a_drafted_item() {
        let edge = serde_json::json!({"curve": "c3",
            "pick": {"body": "F2.b0", "edge": "E{F2:side(c5)|F2:side(c5)}"}});
        let read: SketchLink = serde_json::from_value(edge.clone()).unwrap();
        assert!(read.edge().is_some_and(|p| p.edge.is_some()) && read.drafted().is_none());
        assert_eq!(serde_json::to_value(&read).unwrap(), edge);
        let drafted = serde_json::json!({"curve": "c3", "drafted": {"entity": "2F", "segment": 1,
            "references": [{"reference": "31"}, {"reference": "3A", "column": 2}]}});
        let read: SketchLink = serde_json::from_value(drafted.clone()).unwrap();
        let item = read.drafted().unwrap();
        assert_eq!((item.entity.0, item.segment), (0x2F, Some(1)));
        assert_eq!((item.references[1].column, item.references[1].row), (2, 0));
        assert_eq!(serde_json::to_value(&read).unwrap(), drafted);
        for wrong in [
            serde_json::json!({"curve": "c3"}),
            serde_json::json!({"curve": "c3", "pick": edge["pick"], "drafted": drafted["drafted"]}),
        ] {
            let error = serde_json::from_value::<SketchLink>(wrong).unwrap_err();
            assert!(error.to_string().contains("either an edge"), "{error}");
        }
    }

    #[test]
    fn the_sketch_moves_as_a_whole_in_its_turned_view() {
        let mut s = line_sketch();
        s.turn = 90.0;
        let before = s.to_view([7.0, 1.0]);
        s.moved_in_view([3.0, 4.0]);
        let Some(EntityKind::Point { at }) = s.entity(EntityUid(2)).map(|e| e.kind.clone()) else {
            panic!("the line's end is gone");
        };
        let after = s.to_view(at);
        assert!((after[0] - before[0] - 3.0).abs() < 1e-9, "{after:?}");
        assert!((after[1] - before[1] - 4.0).abs() < 1e-9, "{after:?}");
    }

    #[test]
    fn the_sketch_turns_with_its_view() {
        let mut s = ViewSketch::new(1, "Sketch1".to_owned());
        s.turn = 90.0;
        let v = s.to_view([10.0, 0.0]);
        assert!((v[0]).abs() < 1e-9 && (v[1] - 10.0).abs() < 1e-9, "{v:?}");
        let back = s.from_view(v);
        assert!((back[0] - 10.0).abs() < 1e-9 && back[1].abs() < 1e-9);
    }
}
