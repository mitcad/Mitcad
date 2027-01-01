// SPDX-License-Identifier: MIT
//! Sketch blocks (mitcad#2110): sketch geometry saved as a named block of
//! the design, and instances of it in sketches that follow the block.
//!
//! - A block ([`SketchBlock`]) keeps its points, curves, constraints and
//!   dimensions as a [`Fragment`] in its own frame: the base point at the
//!   origin, the base direction along +x. A block may hold instances of
//!   other blocks ([`SketchBlock::instances`], in the content's ids). The
//!   design keeps its blocks (the model's `DocState::sketch_blocks`).
//! - An instance ([`BlockInstance`], in a sketch's `blocks`) is the block's
//!   geometry as ordinary sketch entities, with a base point and a base
//!   direction of its own: a construction line from the base point to its
//!   tip. It keeps a copy of the block's entities ([`BlockInstance::shape`]),
//!   so the sketch solves on its own: every solve binds the instance's
//!   points rigidly to its base point and direction ([`bindings`]), so it
//!   moves and turns as one, with three degrees of freedom, and the block's
//!   own constraints and dimensions are not in the sketch. Constraints and
//!   dimensions of the sketch place it; one between its own points and
//!   curves is refused ([`SketchEdit::check_blocks`]): explode it first.
//! - [`SketchEdit::make_block`] turns a selection into a block and its
//!   instance in place; [`SketchEdit::insert_block`] adds an instance;
//!   [`SketchEdit::explode_block`] turns one into plain geometry with the
//!   block's constraints and dimensions; [`SketchEdit::open_block`] and
//!   [`SketchEdit::close_block`] edit a block in place (its geometry free,
//!   its constraints and dimensions in the sketch while it is open);
//!   [`SketchEdit::sync_block`] remakes the instances of an edited block
//!   where each is, and keeps what a constraint on removed geometry lost
//!   ([`BlockInstance::lost`]).
//! - An equation curve that goes into a block is the block's plain spline,
//!   in the sketch too: its formulas go and its points are free once the
//!   instance is closed (`crate::equation::follow_formulas`, mitcad#6907).
//! - A curve drawn in an open block from a point that the sketch has
//!   outside it goes into the block with a point of its own at that place
//!   (mitcad#6912); the sketch's point stays with the sketch's geometry on
//!   it, and a Coincident holds the instance's point to it.
//! - A block of a turned instance opened or exploded has the block's
//!   horizontal and vertical lines parallel and perpendicular to the
//!   instance's base direction; its horizontal and vertical point
//!   alignments and distances have no direction there and are left out.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::cleanup::remap_dimension;
use super::clipboard::{FRAGMENT_VERSION, Fragment, FragmentValue, mapped, value_of};
use super::edit::SketchEdit;
use super::geometry::{P2, add, norm, sub};
use super::modify::{Item, remap};
use super::pattern::{Binding, BindingKind, kept_ends};
use super::polygon_segments::{SegmentRef, SegmentTo};
use super::spline_handles::{HandleRef, HandleTo};
use super::{
    Constraint, ConstraintKind, ConstraintUid, Dimension, DimensionKind, Entity, EntityIndex,
    EntityKind, Ref, axes, point_serde,
};
use crate::def::SketchDef;
use crate::ids::EntityUid;
use mitcad_model_base::internal::ids::curve_serde;

/// Lengths and angles closer than this are the same.
const TINY: f64 = 1e-9;

/// A block of a design: its name and its geometry in its own frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchBlock {
    /// Unique in the design; instances name their block by it.
    pub id: u32,
    pub name: String,
    /// The block's points, curves, constraints and dimensions, base point
    /// at the origin and base direction along +x (`base` is the origin;
    /// no references, no texts).
    pub content: Fragment,
    /// Instances of other blocks in it, in the content's ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<BlockInstance>,
    /// The library's symbol it was placed from (mitcad#6225); None for a
    /// block of the design's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<SymbolOrigin>,
}

/// Which symbol of which library a block was placed from (mitcad#6225), for
/// Update from Library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SymbolOrigin {
    /// The library's key (`design`, `my`, `mitcad`).
    pub library: String,
    pub id: String,
    pub version: u32,
}

impl SketchBlock {
    /// The blocks it holds instances of, directly.
    pub fn holds(&self) -> BTreeSet<u32> {
        self.instances.iter().map(|i| i.block).collect()
    }
}

/// Whether block `outer` holds `inner`, directly or through other blocks,
/// or is it.
pub fn holds(blocks: &[SketchBlock], outer: u32, inner: u32) -> bool {
    let mut seen = BTreeSet::new();
    let mut todo = vec![outer];
    while let Some(b) = todo.pop() {
        if b == inner {
            return true;
        }
        if !seen.insert(b) {
            continue;
        }
        if let Some(block) = blocks.iter().find(|x| x.id == b) {
            todo.extend(block.holds());
        }
    }
    false
}

/// The consistency of a design's blocks: ids and names unique, their
/// nested instances of blocks there are, none holding itself.
pub fn check_blocks(blocks: &[SketchBlock]) -> Result<(), String> {
    for (i, b) in blocks.iter().enumerate() {
        if b.name.trim().is_empty() {
            return Err(format!("block {} has no name", b.id));
        }
        if blocks[..i].iter().any(|o| o.id == b.id) {
            return Err(format!("block {} is listed more than once", b.id));
        }
        if blocks[..i].iter().any(|o| o.name == b.name) {
            return Err(format!("two blocks are named {}", b.name));
        }
        for n in &b.instances {
            if !blocks.iter().any(|o| o.id == n.block) {
                return Err(format!(
                    "block {} holds block {}, which is not there",
                    b.name, n.block
                ));
            }
        }
    }
    for b in blocks {
        if b.holds().iter().any(|n| holds(blocks, *n, b.id)) {
            return Err(format!("block {} holds itself", b.name));
        }
    }
    Ok(())
}

/// An instance of a block opened for an edit in place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenEdit {
    /// The entities numbered from this on were made during the edit: they
    /// go into the block when it closes, but for those of the sketch beside
    /// it ([`SketchDef::left_beside_block`]).
    pub since: u32,
    /// The constraints, dimensions and patterns numbered from this on were
    /// made during the edit (mitcad#6916). None in a design saved with a
    /// block open before the number was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints_since: Option<u32>,
    /// The points and curves numbered from `since` on that are the
    /// sketch's, as the geometry beside the block that they were made of:
    /// the pieces of a curve (a trim in its middle, a break, mitcad#6916),
    /// the arc of a fillet or the line of a chamfer between two curves with
    /// the corner it keeps, what a pattern or an offset older than the
    /// opening had made when its record went (mitcad#6919), and the base
    /// point and direction line of an instance that Create Block made of
    /// such geometry, with all it holds (mitcad#6928).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "super::uids_serde"
    )]
    pub beside: Vec<Ref>,
    /// The sketch was made for the edit (Edit Block from the Browser): the
    /// model removes it when the edit ends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub temporary: bool,
}

/// A constraint or dimension of the sketch on an instance's geometry that
/// an edit of the block removed: what it was and where.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LostItem {
    /// The constraint's or dimension's type (`coincident`, `distance`).
    pub what: String,
    /// Where its geometry was, sketch coordinates.
    pub at: P2,
}

/// An instance of a block in a sketch (`k<n>`: constraints, dimensions,
/// patterns, offsets and instances share the numbers), or in a block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockInstance {
    pub id: ConstraintUid,
    pub block: u32,
    /// Its base point: where the block's origin is.
    #[serde(with = "point_serde")]
    pub base: EntityUid,
    /// The construction line from the base point along its base direction.
    #[serde(with = "curve_serde")]
    pub direction: EntityUid,
    /// The block's points and curves (its content's ids) to the sketch's.
    pub entities: BTreeMap<Ref, Ref>,
    /// The block's entities as the instance was last made from it.
    pub shape: Vec<Entity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<OpenEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<LostItem>,
}

impl BlockInstance {
    /// The direction line's tip point.
    pub fn tip(&self, index: &EntityIndex<'_>) -> Option<EntityUid> {
        match index.get(self.direction)?.kind {
            EntityKind::Line { start, end, .. } if start == self.base => Some(end),
            _ => None,
        }
    }

    /// Where its base point is, its turn and its direction line's length.
    pub fn pose(&self, index: &EntityIndex<'_>) -> Option<(P2, f64, f64)> {
        let base = index.point(self.base)?;
        let tip = index.point(self.tip(index)?)?;
        let d = sub(tip, base);
        Some((base, d[1].atan2(d[0]), norm(d)))
    }

    /// Its points and curves in the sketch: the block's, the base point,
    /// the direction line and its tip.
    pub fn members(&self, index: &EntityIndex<'_>) -> BTreeSet<EntityUid> {
        let mut out: BTreeSet<EntityUid> = self.entities.values().map(|r| r.uid()).collect();
        out.insert(self.base);
        out.insert(self.direction);
        out.extend(self.tip(index));
        out
    }

    fn sketch_of(&self, block_id: EntityUid) -> Option<EntityUid> {
        self.entities
            .get(&Ref::Point(block_id))
            .or_else(|| self.entities.get(&Ref::Curve(block_id)))
            .map(|r| r.uid())
    }
}

/// `p` turned by `angle` about the origin.
fn turn(p: P2, angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

/// A block point placed at `at`, turned by `angle`.
fn place(q: P2, at: P2, angle: f64) -> P2 {
    add(at, turn(q, angle))
}

/// A sketch point in the frame of an instance at `at` turned by `angle`.
fn unplace(p: P2, at: P2, angle: f64) -> P2 {
    turn(sub(p, at), -angle)
}

/// Whether an angle is a whole number of turns.
fn unturned(angle: f64) -> bool {
    let a = angle.rem_euclid(TAU);
    a < 1e-9 || TAU - a < 1e-9
}

/// The length of an instance's direction line: half the block's size, at
/// least 1 mm.
fn tip_length(content: &Fragment) -> f64 {
    let far = content
        .entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some(norm(at)),
            _ => None,
        })
        .fold(0.0, f64::max);
    if far > TINY {
        (far / 2.0).max(1.0)
    } else {
        10.0
    }
}

/// A block entity's kind placed at `at` turned by `angle`, its points
/// renamed by `map`.
fn placed_kind(
    kind: &EntityKind,
    map: &BTreeMap<EntityUid, EntityUid>,
    at: P2,
    angle: f64,
) -> EntityKind {
    match kind {
        EntityKind::Point { at: q } => EntityKind::Point {
            at: place(*q, at, angle),
        },
        EntityKind::Circle {
            center,
            radius,
            start,
        } => EntityKind::Circle {
            center: map.get(center).copied().unwrap_or(*center),
            radius: *radius,
            start: *start + angle,
        },
        kind => mapped(kind, map),
    }
}

/// The solver bindings of a closed instance: its direction line keeps its
/// length; every point of the block is held at its distance and direction
/// from the base point (by its direction from its curve's centre for an end
/// its arc keeps on its circle, as a pattern's copies are), and circles and
/// ellipses keep their sizes. So the instance has the three degrees of
/// freedom of its base point and turn.
pub fn bindings(instance: &BlockInstance, index: &EntityIndex<'_>) -> Vec<Binding> {
    let mut out = Vec::new();
    if instance.open.is_some() {
        return out;
    }
    let (Some(tip), Some((_, _, length))) = (instance.tip(index), instance.pose(index)) else {
        return out;
    };
    let bind = |kind| Binding {
        owner: instance.id,
        kind,
    };
    let base = instance.base;
    out.push(bind(BindingKind::Distance {
        a: base,
        b: tip,
        value: length,
    }));
    let shape: Vec<&Entity> = instance.shape.iter().collect();
    let kept = kept_ends(&shape);
    let local: BTreeMap<EntityUid, P2> = instance
        .shape
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    let map = |u: EntityUid| instance.sketch_of(u).filter(|s| index.get(*s).is_some());
    let direction = |v: P2| v[1].atan2(v[0]);
    for e in &instance.shape {
        let Some(s) = map(e.id) else {
            continue;
        };
        match e.kind {
            EntityKind::Point { at: q } => {
                if s == base {
                    continue;
                }
                match kept.get(&e.id).map(Vec::as_slice) {
                    Some([c]) => {
                        if let (Some(sc), Some(qc)) = (map(*c), local.get(c)) {
                            out.push(bind(BindingKind::TurnedDirection {
                                a_center: base,
                                a: tip,
                                b_center: sc,
                                b: s,
                                angle: direction(sub(q, *qc)),
                            }));
                        }
                    }
                    // On two curves: their intersection fixes it.
                    Some([_, _, ..]) => {}
                    _ => {
                        let r = norm(q);
                        if r < TINY {
                            out.push(bind(BindingKind::Translated {
                                a: base,
                                b: s,
                                by: [0.0, 0.0],
                            }));
                        } else {
                            out.push(bind(BindingKind::Distance {
                                a: base,
                                b: s,
                                value: r,
                            }));
                            out.push(bind(BindingKind::TurnedDirection {
                                a_center: base,
                                a: tip,
                                b_center: base,
                                b: s,
                                angle: direction(q),
                            }));
                        }
                    }
                }
            }
            EntityKind::Circle { radius, .. } => out.push(bind(BindingKind::Radius {
                curve: s,
                value: radius,
            })),
            EntityKind::Ellipse { minor_radius, .. }
            | EntityKind::EllipticalArc { minor_radius, .. } => {
                out.push(bind(BindingKind::MinorRadius {
                    curve: s,
                    value: minor_radius,
                }))
            }
            _ => {}
        }
    }
    out
}

/// What [`remake`] does to a container's entities.
struct Remade {
    /// Existing entities with their new kinds.
    changed: Vec<(EntityUid, EntityKind, bool)>,
    /// New entities.
    made: Vec<Entity>,
    /// The instance's entities the block no longer has.
    gone: BTreeSet<EntityUid>,
}

/// An instance made again from `block` where it is: the entities it keeps
/// (by the block's ids) get their new shapes, new ones new ids from
/// `next`, and those the block lost are listed. The instance's map and
/// shape are updated.
fn remake(
    entities: &[Entity],
    instance: &mut BlockInstance,
    block: &SketchBlock,
    next: &mut dyn FnMut() -> EntityUid,
) -> Result<Remade, String> {
    let index = EntityIndex::new(entities);
    let (at, angle, _) = instance
        .pose(&index)
        .ok_or("a block instance lacks its base point or direction")?;
    let mut map: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
    let mut fresh: BTreeSet<EntityUid> = BTreeSet::new();
    for e in &block.content.entities {
        let kept = instance
            .entities
            .get(&e.as_ref())
            .map(|r| r.uid())
            .filter(|s| index.get(*s).is_some_and(|x| x.is_point() == e.is_point()));
        let id = match kept {
            Some(s) => s,
            None => {
                let s = next();
                fresh.insert(s);
                s
            }
        };
        map.insert(e.id, id);
    }
    let mut out = Remade {
        changed: Vec::new(),
        made: Vec::new(),
        gone: BTreeSet::new(),
    };
    for e in &block.content.entities {
        let id = map[&e.id];
        let kind = placed_kind(&e.kind, &map, at, angle);
        if fresh.contains(&id) {
            let mut made = Entity::new(id, kind);
            made.construction = e.construction;
            out.made.push(made);
        } else {
            out.changed.push((id, kind, e.construction));
        }
    }
    let kept: BTreeSet<EntityUid> = map.values().copied().collect();
    out.gone = instance
        .entities
        .values()
        .map(|r| r.uid())
        .filter(|s| !kept.contains(s) && *s != instance.base)
        .collect();
    instance.entities = block
        .content
        .entities
        .iter()
        .map(|e| {
            let s = map[&e.id];
            (
                e.as_ref(),
                if e.is_point() {
                    Ref::Point(s)
                } else {
                    Ref::Curve(s)
                },
            )
        })
        .collect();
    instance.shape = block.content.entities.clone();
    Ok(out)
}

/// The nested instances of `edited` in block `outer`'s content made again:
/// whether anything changed. What the edit removed goes from the content
/// with the constraints and dimensions on it.
pub fn sync_nested(outer: &mut SketchBlock, edited: &SketchBlock) -> Result<bool, String> {
    let mut changed = false;
    let mut instances = std::mem::take(&mut outer.instances);
    let result = (|| -> Result<(), String> {
        for instance in instances.iter_mut().filter(|i| i.block == edited.id) {
            let mut top = outer
                .content
                .entities
                .iter()
                .map(|e| e.id.0)
                .max()
                .unwrap_or(0);
            let mut next = || {
                top += 1;
                EntityUid(top)
            };
            let remade = remake(&outer.content.entities, instance, edited, &mut next)?;
            let content = &mut outer.content;
            for (id, kind, construction) in remade.changed {
                if let Some(e) = content.entities.iter_mut().find(|e| e.id == id) {
                    e.kind = kind;
                    e.construction = construction;
                }
            }
            content.entities.extend(remade.made);
            let mut gone = remade.gone;
            loop {
                let before = gone.len();
                for e in &content.entities {
                    if e.kind.points().iter().any(|p| gone.contains(p)) {
                        gone.insert(e.id);
                    }
                }
                if gone.len() == before {
                    break;
                }
            }
            let on_gone = |refs: Vec<Ref>| refs.iter().any(|r| gone.contains(&r.uid()));
            content.entities.retain(|e| !gone.contains(&e.id));
            content.constraints.retain(|c| !on_gone(c.kind.refs()));
            content.dimensions.retain(|d| {
                matches!(d.kind, DimensionKind::Spacing { .. }) || !on_gone(d.kind.refs())
            });
            changed = true;
        }
        Ok(())
    })();
    outer.instances = instances;
    result.map(|()| changed)
}

/// What [`SketchEdit::close_block`] made of an instance edited in place.
#[derive(Debug, Clone, PartialEq)]
pub struct ClosedBlock {
    /// The block's new content and the instances of other blocks in it.
    pub content: Fragment,
    pub instances: Vec<BlockInstance>,
    /// The sketch was made for the edit.
    pub temporary: bool,
}

/// The points of their own that the curves of a block got in place of the
/// sketch's ([`SketchEdit::own_points_of`]). A tangent handle and a control
/// polygon segment name a point of their spline, so in a constraint or
/// dimension that stays in the sketch those of the block's curves are
/// renamed; the other points it names stay the sketch's.
struct OwnPoints {
    /// The block's curves.
    curves: BTreeSet<EntityUid>,
    /// The sketch's points to the block's.
    points: BTreeMap<EntityUid, EntityUid>,
}

impl OwnPoints {
    fn point(&self, curve: EntityUid, point: &mut EntityUid) {
        if self.curves.contains(&curve)
            && let Some(own) = self.points.get(point)
        {
            *point = *own;
        }
    }

    fn handle(&self, h: &mut HandleRef) {
        self.point(h.curve, &mut h.point);
    }

    fn handle_to(&self, to: &mut HandleTo) {
        if let HandleTo::Handle(h) = to {
            self.handle(h);
        }
    }

    fn segment(&self, s: &mut SegmentRef) {
        self.point(s.curve, &mut s.a);
        self.point(s.curve, &mut s.b);
    }

    fn segment_to(&self, to: &mut SegmentTo) {
        if let SegmentTo::Segment(s) = to {
            self.segment(s);
        }
    }

    fn tip(&self, r: &mut Ref) {
        if let Ref::Tip(h) = r {
            self.handle(h);
        }
    }

    fn constraint(&self, kind: &mut ConstraintKind) {
        use ConstraintKind as K;
        match kind {
            K::Coincident { point, entity } => {
                self.tip(point);
                self.tip(entity);
            }
            K::HorizontalPoints { a, b } | K::VerticalPoints { a, b } => {
                self.tip(a);
                self.tip(b);
            }
            K::Symmetric { a, b, axis, .. } => {
                self.tip(a);
                self.tip(b);
                self.tip(axis);
            }
            K::EqualSpacing { anchors, .. } => anchors.iter_mut().for_each(|r| self.tip(r)),
            K::HandleHorizontal { handle }
            | K::HandleVertical { handle }
            | K::HandleTangent { handle, .. } => self.handle(handle),
            K::HandleParallel { handle, to }
            | K::HandlePerpendicular { handle, to }
            | K::HandleCollinear { handle, to }
            | K::HandleEqual { a: handle, b: to } => {
                self.handle(handle);
                self.handle_to(to);
            }
            K::SegmentHorizontal { segment }
            | K::SegmentVertical { segment }
            | K::SegmentMidpoint { segment, .. } => self.segment(segment),
            K::SegmentCoincident { point, segment } => {
                self.tip(point);
                self.segment(segment);
            }
            K::SegmentParallel { segment, to }
            | K::SegmentPerpendicular { segment, to }
            | K::SegmentEqual { segment, to }
            | K::SegmentCollinear { segment, to } => {
                self.segment(segment);
                self.segment_to(to);
            }
            K::Horizontal { .. }
            | K::Vertical { .. }
            | K::Parallel { .. }
            | K::Perpendicular { .. }
            | K::Collinear { .. }
            | K::Tangent { .. }
            | K::Smooth { .. }
            | K::Equal { .. }
            | K::Concentric { .. }
            | K::Midpoint { .. } => {}
        }
    }

    fn dimension(&self, kind: &mut DimensionKind) {
        use DimensionKind as D;
        match kind {
            D::HandleLength { handle } => self.handle(handle),
            D::HandleAngle { handle, to, .. } => {
                self.handle(handle);
                self.handle_to(to);
            }
            D::SegmentLength { segment } => self.segment(segment),
            D::SegmentAngle { segment, to, .. } => {
                self.segment(segment);
                self.segment_to(to);
            }
            D::LinearDiameter { entity, .. } => self.tip(entity),
            kind => {
                for r in kind.positions_mut() {
                    self.tip(r);
                }
            }
        }
    }
}

/// Why a selection or an edit cannot go into a block, in words.
fn projected_refusal() -> String {
    "projected or intersected geometry cannot go into a block: use Convert to Unlinked Sketch \
     Geometry first"
        .to_owned()
}

impl SketchDef {
    /// The solver bindings of the block instances (mitcad#2110).
    pub fn block_bindings(&self) -> Vec<Binding> {
        if self.blocks.is_empty() {
            return Vec::new();
        }
        let index = EntityIndex::new(&self.entities);
        self.blocks
            .iter()
            .flat_map(|b| bindings(b, &index))
            .collect()
    }

    /// The closed instance whose points and curves include `id`.
    pub fn instance_of(&self, id: EntityUid) -> Option<&BlockInstance> {
        let index = EntityIndex::new(&self.entities);
        self.blocks
            .iter()
            .filter(|b| b.open.is_none())
            .find(|b| b.members(&index).contains(&id))
    }

    /// Whether an entity is projected or intersected geometry.
    fn is_projected(&self, id: EntityUid) -> bool {
        self.entity(id).is_some_and(|e| e.reference)
            || self.projections.iter().any(|p| {
                p.entities.contains(&Ref::Curve(id)) || p.entities.contains(&Ref::Point(id))
            })
    }
}

impl<P> SketchDef<P> {
    /// The instance opened for an edit in place.
    fn open_instance(&self) -> Option<(&BlockInstance, &OpenEdit)> {
        self.blocks.iter().find_map(|b| Some((b, b.open.as_ref()?)))
    }

    /// What edits of the sketch beside the open block made while it is open
    /// (mitcad#6914, mitcad#6916): the pieces split off its curves and the
    /// arcs and lines at its corners ([`OpenEdit::beside`]), the copies a
    /// pattern older than the opening got, the curves such an offset was
    /// made again with (mitcad#6919), and the new points of its curves (a
    /// trim's new end), also those that the block's geometry shares.
    pub(crate) fn made_beside_block(&self) -> BTreeSet<EntityUid> {
        let Some((instance, open)) = self.open_instance() else {
            return BTreeSet::new();
        };
        let content: BTreeSet<EntityUid> = instance.entities.values().map(|r| r.uid()).collect();
        let new = |id: EntityUid| id.0 >= open.since && !content.contains(&id);
        let mut made: BTreeSet<EntityUid> = open.beside.iter().map(|r| r.uid()).collect();
        if let Some(since) = open.constraints_since {
            for pattern in self.patterns.iter().filter(|p| p.id.0 < since) {
                made.extend(pattern.copy_ids());
            }
            // An offset's helpers and round corners are made again with it;
            // the other side an older one got meanwhile is the sketch's too.
            let older = |k: ConstraintUid| k.0 < since;
            for offset in &self.offsets {
                if !(older(offset.id) || offset.pair.is_some_and(older)) {
                    continue;
                }
                let mut curves = offset.made();
                curves.extend(offset.helpers.iter().copied());
                // One whose curves are the block's goes on with the block.
                if curves.iter().all(|c| !content.contains(c)) {
                    made.extend(curves);
                }
            }
        }
        made.retain(|id| new(*id));
        let mut points = BTreeSet::new();
        for e in &self.entities {
            let beside = made.contains(&e.id) || (e.id.0 < open.since && !content.contains(&e.id));
            if beside {
                points.extend(e.kind.points().into_iter().filter(|p| new(*p)));
            }
        }
        made.extend(points);
        made
    }

    /// What was made while a block is open in place and stays the sketch's
    /// when the block is finished (mitcad#6916): what edits of the sketch
    /// beside the block made, but for the points that a curve or an instance
    /// of the block uses too, which go into the block with it. An instance
    /// that Create Block made of the sketch's geometry stays whole, also
    /// where a curve of the block uses a point of it (mitcad#6928).
    pub fn left_beside_block(&self) -> BTreeSet<EntityUid> {
        let mut left = self.made_beside_block();
        let Some((instance, open)) = self.open_instance() else {
            return left;
        };
        if left.is_empty() {
            return left;
        }
        let content: BTreeSet<EntityUid> = instance.entities.values().map(|r| r.uid()).collect();
        let mut shared = BTreeSet::new();
        for e in &self.entities {
            let in_block =
                content.contains(&e.id) || (e.id.0 >= open.since && !left.contains(&e.id));
            if in_block {
                shared.extend(e.kind.points());
            }
        }
        // An instance of another block inserted meanwhile goes in whole; one
        // made of the sketch's geometry stays whole.
        let index = EntityIndex::new(&self.entities);
        let mut whole = BTreeSet::new();
        for b in &self.blocks {
            if b.open.is_none() && b.base.0 >= open.since {
                if left.contains(&b.direction) {
                    whole.extend(b.members(&index));
                } else {
                    shared.extend(b.members(&index));
                }
            }
        }
        left.retain(|id| whole.contains(id) || !shared.contains(id));
        left
    }

    /// The consistency of the instances: their base points, directions and
    /// entities exist, each entity in one instance.
    pub(crate) fn check_instances(&self) -> Result<(), String> {
        let index = EntityIndex::new(&self.entities);
        let mut owner: BTreeMap<EntityUid, ConstraintUid> = BTreeMap::new();
        for b in &self.blocks {
            if index.point(b.base).is_none() {
                return Err(format!(
                    "block instance {}: its base point is missing",
                    b.id
                ));
            }
            if b.tip(&index).is_none() {
                return Err(format!(
                    "block instance {}: its direction is not a line from its base point",
                    b.id
                ));
            }
            for (from, to) in &b.entities {
                match index.get(to.uid()) {
                    Some(e)
                        if e.is_point() == to.is_point() && from.is_point() == to.is_point() => {}
                    _ => {
                        return Err(format!(
                            "block instance {}: {to} is not in the sketch",
                            b.id
                        ));
                    }
                }
            }
            // An open instance's geometry holds the instances nested in
            // its block: only closed ones own their entities.
            if b.open.is_some() {
                continue;
            }
            for m in b.members(&index) {
                if let Some(other) = owner.insert(m, b.id) {
                    return Err(format!(
                        "block instances {other} and {} share an entity",
                        b.id
                    ));
                }
            }
        }
        Ok(())
    }
}

/// A constraint or dimension between a point of the sketch beside the open
/// block and the block's geometry ([`SketchEdit::cancel_block`]).
struct Tie {
    id: ConstraintUid,
    /// The point beside the block.
    point: EntityUid,
    /// The block's entities it names, as they were when it was read.
    on: Vec<(EntityUid, Shape)>,
}

/// An entity and where its points are.
struct Shape {
    kind: EntityKind,
    points: Vec<P2>,
}

impl Shape {
    fn of(id: EntityUid, index: &EntityIndex<'_>) -> Option<Self> {
        let kind = index.get(id)?.kind.clone();
        let points: Vec<P2> = match &kind {
            EntityKind::Point { at } => vec![*at],
            kind => kind
                .points()
                .into_iter()
                .map(|p| index.point(p))
                .collect::<Option<Vec<P2>>>()?,
        };
        Some(Self { kind, points })
    }

    /// Whether both are one shape at one place, to a solve's accuracy.
    fn same(&self, other: &Self) -> bool {
        const NEAR: f64 = 1e-6;
        let sizes = match (&self.kind, &other.kind) {
            (EntityKind::Point { .. }, EntityKind::Point { .. }) => true,
            (EntityKind::Circle { radius: a, .. }, EntityKind::Circle { radius: b, .. })
            | (
                EntityKind::Ellipse {
                    minor_radius: a, ..
                },
                EntityKind::Ellipse {
                    minor_radius: b, ..
                },
            )
            | (
                EntityKind::EllipticalArc {
                    minor_radius: a, ..
                },
                EntityKind::EllipticalArc {
                    minor_radius: b, ..
                },
            ) => (a - b).abs() <= NEAR,
            // Its points place it; the rest of it no solve changes.
            (a, b) => a == b,
        };
        sizes
            && self.points.len() == other.points.len()
            && self
                .points
                .iter()
                .zip(&other.points)
                .all(|(a, b)| norm(sub(*a, *b)) <= NEAR)
    }
}

impl SketchEdit<'_> {
    fn instance_index(&self, id: ConstraintUid) -> Result<usize, String> {
        self.def
            .blocks
            .iter()
            .position(|b| b.id == id)
            .ok_or_else(|| {
                super::said(
                    "the block instance is not in the sketch",
                    format!("block instance {id} does not exist"),
                )
            })
    }

    /// Refuses a constraint or dimension between a closed instance's own
    /// points and curves: the instance keeps its block's shape. Horizontal
    /// and vertical constraints and distances turn or place it, so they
    /// are not its own.
    pub(crate) fn check_blocks(&self) -> Result<(), String> {
        if self.def.blocks.is_empty() {
            return Ok(());
        }
        let index = EntityIndex::new(&self.def.entities);
        let refusal = |id: ConstraintUid| {
            super::said(
                "a block instance keeps the shape of its block: a constraint or dimension \
                 between its own points and curves cannot be added; explode it first (Explode \
                 Block) or edit the block (Edit Block)",
                format!("{id} is inside a block instance"),
            )
        };
        for instance in self.def.blocks.iter().filter(|b| b.open.is_none()) {
            let members = instance.members(&index);
            let inside =
                |refs: &[Ref]| !refs.is_empty() && refs.iter().all(|r| members.contains(&r.uid()));
            for c in self.def.constraints.iter().filter(|c| c.active) {
                let framed = matches!(
                    c.kind,
                    ConstraintKind::Horizontal { .. }
                        | ConstraintKind::Vertical { .. }
                        | ConstraintKind::HorizontalPoints { .. }
                        | ConstraintKind::VerticalPoints { .. }
                );
                if !framed && inside(&c.kind.refs()) {
                    return Err(refusal(c.id));
                }
            }
            for d in self.def.dimensions.iter().filter(|d| d.active) {
                let framed = matches!(
                    d.kind,
                    DimensionKind::HorizontalDistance { .. }
                        | DimensionKind::VerticalDistance { .. }
                );
                if !framed && inside(&d.kind.refs()) {
                    return Err(refusal(d.id));
                }
            }
        }
        Ok(())
    }

    /// Refuses a change of shape (trim, extend, fillet, chamfer) of a
    /// closed instance's curve.
    pub(crate) fn block_editable(&self, id: EntityUid) -> Result<(), String> {
        match self.def.instance_of(id) {
            Some(instance) => Err(super::said(
                "the curve is part of a block instance, which keeps the shape of its block: \
                 explode it first (Explode Block) or edit the block (Edit Block)",
                format!("c{} is part of block instance {}", id.0, instance.id),
            )),
            None => Ok(()),
        }
    }

    /// Whole closed instances for any of their entities in `entities`
    /// (a delete takes an instance whole); their records go.
    pub(crate) fn whole_instances(&mut self, entities: &mut BTreeSet<EntityUid>) {
        let index = EntityIndex::new(&self.def.entities);
        let mut gone = Vec::new();
        for b in self.def.blocks.iter().filter(|b| b.open.is_none()) {
            let members = b.members(&index);
            if members.iter().any(|m| entities.contains(m)) {
                entities.extend(members);
                gone.push(b.id);
            }
        }
        if !gone.is_empty() {
            for id in &gone {
                self.report.removed.push(id.to_string());
            }
            self.def.blocks.retain(|b| !gone.contains(&b.id));
        }
    }

    /// The instances forget removed entities; one whose base point or
    /// direction is gone leaves its geometry as plain sketch geometry.
    pub(crate) fn forget_in_blocks(&mut self, entities: &BTreeSet<EntityUid>) {
        if self.def.blocks.is_empty() {
            return;
        }
        for b in &mut self.def.blocks {
            b.entities.retain(|_, s| !entities.contains(&s.uid()));
            if let Some(open) = &mut b.open {
                open.beside.retain(|r| !entities.contains(&r.uid()));
            }
        }
        let gone: Vec<ConstraintUid> = self
            .def
            .blocks
            .iter()
            .filter(|b| entities.contains(&b.base) || entities.contains(&b.direction))
            .map(|b| b.id)
            .collect();
        for id in &gone {
            self.report.removed.push(id.to_string());
        }
        self.def.blocks.retain(|b| !gone.contains(&b.id));
    }

    /// Notes that an edit split `piece` off the curve `of`, or made it to
    /// hold what `of` held: while a block is open in place, the piece of a
    /// curve of the sketch beside the block is the sketch's too, not drawn
    /// in the block (mitcad#6916).
    pub(crate) fn note_piece(&mut self, of: EntityUid, piece: EntityUid) {
        if self.is_beside_block(of) {
            self.add_beside([piece]);
        }
    }

    /// Notes that a fillet or a chamfer joined the curves `a` and `b` with
    /// `made`, its arc or line and the corner points it kept: the sketch's
    /// too when both curves are the sketch's beside the open block
    /// (mitcad#6919). Of a curve of the block and one beside it, the arc or
    /// line is the block's, as what is drawn there.
    pub(crate) fn note_corner(&mut self, a: EntityUid, b: EntityUid, made: &[EntityUid]) {
        if self.is_beside_block(a) && self.is_beside_block(b) {
            self.add_beside(made.iter().copied());
        }
    }

    /// Notes what edits beside the open block made so far, before a record
    /// that tells some of it goes: the copies of an older pattern that is
    /// freed stay the sketch's (mitcad#6919). The points of curves are told
    /// by their curves, as long as these are there.
    pub(crate) fn note_beside(&mut self) {
        let mut made = self.def.made_beside_block();
        if made.is_empty() {
            return;
        }
        for e in &self.def.entities {
            for p in e.kind.points() {
                made.remove(&p);
            }
        }
        self.add_beside(made);
    }

    /// Whether a block is open in place and the entity `id` is the sketch's
    /// beside it.
    fn is_beside_block(&self, id: EntityUid) -> bool {
        let Some((instance, open)) = self.def.open_instance() else {
            return false;
        };
        if id.0 >= open.since {
            self.def.made_beside_block().contains(&id)
        } else {
            !instance.entities.values().any(|r| r.uid() == id)
        }
    }

    /// Whether a block is open in place and any of `ids` stays the sketch's
    /// when it is finished ([`SketchDef::left_beside_block`]).
    fn any_left_beside_block(&self, ids: &BTreeSet<EntityUid>) -> bool {
        let Some((instance, open)) = self.def.open_instance() else {
            return false;
        };
        let content: BTreeSet<EntityUid> = instance.entities.values().map(|r| r.uid()).collect();
        let left = self.def.left_beside_block();
        ids.iter()
            .any(|id| left.contains(id) || (id.0 < open.since && !content.contains(id)))
    }

    /// Adds the entities `ids` that were made while the block is open to
    /// [`OpenEdit::beside`].
    fn add_beside(&mut self, ids: impl IntoIterator<Item = EntityUid>) {
        let refs: Vec<Ref> = ids
            .into_iter()
            .filter_map(|id| self.def.entity(id).map(Entity::as_ref))
            .collect();
        let Some(open) = self.def.blocks.iter_mut().find_map(|b| b.open.as_mut()) else {
            return;
        };
        for r in refs {
            if r.uid().0 >= open.since && !open.beside.contains(&r) {
                open.beside.push(r);
            }
        }
    }

    /// Adds an instance of `block` with its base point at `at`, turned by
    /// `angle` (radians, counter-clockwise).
    pub fn insert_block(
        &mut self,
        block: &SketchBlock,
        at: P2,
        angle: f64,
    ) -> Result<ConstraintUid, String> {
        if !(at.iter().all(|v| v.is_finite()) && angle.is_finite()) {
            return Err(format!("the place must be finite, got {at:?} at {angle}"));
        }
        if block.content.entities.is_empty() {
            return Err(super::said(
                "the block has no geometry",
                format!("block {} has no entities", block.id),
            ));
        }
        let ids = self.ids(block.content.entities.len());
        let map: BTreeMap<EntityUid, EntityUid> = block
            .content
            .entities
            .iter()
            .map(|e| e.id)
            .zip(ids.iter().copied())
            .collect();
        let mut entities = BTreeMap::new();
        for (e, id) in block.content.entities.iter().zip(ids) {
            let mut made = Entity::new(id, placed_kind(&e.kind, &map, at, angle));
            made.construction = e.construction;
            entities.insert(e.as_ref(), made.as_ref());
            self.push(made);
        }
        let base = self.add_point(at);
        let tip = self.add_point(place([tip_length(&block.content), 0.0], at, angle));
        let direction = self.add_curve(EntityKind::Line {
            start: base,
            end: tip,
            centerline: false,
        });
        if let Some(line) = self.def.entity_mut(direction) {
            line.construction = true;
        }
        let id = self.constraint_id();
        self.def.blocks.push(BlockInstance {
            id,
            block: block.id,
            base,
            direction,
            entities,
            shape: block.content.entities.clone(),
            open: None,
            lost: Vec::new(),
        });
        Ok(id)
    }

    /// The block's constraints and dimensions on instance `index`'s
    /// geometry and its nested instances as instances of this sketch:
    /// the start of an explode and of an edit in place. Returns how many it
    /// left out (a horizontal or vertical alignment or distance of a turned
    /// instance).
    fn unfold(&mut self, index: usize, block: &SketchBlock) -> Result<usize, String> {
        let instance = self.def.blocks[index].clone();
        let at_index = EntityIndex::new(&self.def.entities);
        let (at, angle, _) = instance
            .pose(&at_index)
            .ok_or("a block instance lacks its base point or direction")?;
        let turned = !unturned(angle);
        let map: BTreeMap<EntityUid, EntityUid> = instance
            .entities
            .iter()
            .map(|(b, s)| (b.uid(), s.uid()))
            .collect();
        let mapped_all = |refs: &[Ref]| refs.iter().all(|r| map.contains_key(&r.uid()));
        let mut left_out = 0;
        let mut constraints: BTreeMap<ConstraintUid, ConstraintUid> = BTreeMap::new();
        for c in &block.content.constraints {
            if !mapped_all(&c.kind.refs()) {
                left_out += 1;
                continue;
            }
            let mut kind = c.kind.clone();
            remap(&mut kind, &map);
            if turned {
                kind = match kind {
                    ConstraintKind::Horizontal { line } => ConstraintKind::Parallel {
                        a: line,
                        b: instance.direction,
                    },
                    ConstraintKind::Vertical { line } => {
                        ConstraintKind::perpendicular(line, instance.direction)
                    }
                    ConstraintKind::HorizontalPoints { .. }
                    | ConstraintKind::VerticalPoints { .. } => {
                        left_out += 1;
                        continue;
                    }
                    kind => kind,
                };
            }
            let id = self.add_constraint(kind);
            if !c.active
                && let Some(made) = self.def.constraints.iter_mut().find(|k| k.id == id)
            {
                made.active = false;
                made.inactive_reason = c.inactive_reason.clone();
            }
            constraints.insert(c.id, id);
        }
        let mut values = Vec::new();
        for d in &block.content.dimensions {
            let mut kind = d.kind.clone();
            if let DimensionKind::Spacing { constraint } = &mut kind {
                let Some(made) = constraints.get(constraint) else {
                    left_out += 1;
                    continue;
                };
                *constraint = *made;
            } else if !mapped_all(&kind.refs())
                || (turned
                    && matches!(
                        kind,
                        DimensionKind::HorizontalDistance { .. }
                            | DimensionKind::VerticalDistance { .. }
                    ))
            {
                left_out += 1;
                continue;
            } else {
                remap_dimension(&mut kind, &map);
            }
            let id = match &d.value {
                None => self.add_dimension(kind, None, true, None)?,
                Some(v) => self.paste_value(kind, v, d.id, &mut values)?,
            };
            if let Some(text) = d.text {
                self.set_text_position(id, place(text, at, angle))?;
            }
            if !d.active
                && let Some(made) = self.def.dimensions.iter_mut().find(|k| k.id == id)
            {
                made.active = false;
                made.inactive_reason = d.inactive_reason.clone();
            }
            if d.tolerance.is_some() {
                self.set_tolerance(id, d.tolerance.clone())?;
            }
        }
        for nested in &block.instances {
            let m = |u: EntityUid| map.get(&u).copied();
            let (Some(base), Some(direction)) = (m(nested.base), m(nested.direction)) else {
                continue;
            };
            let entities = nested
                .entities
                .iter()
                .filter_map(|(b, s)| {
                    let to = m(s.uid())?;
                    Some((
                        *b,
                        if s.is_point() {
                            Ref::Point(to)
                        } else {
                            Ref::Curve(to)
                        },
                    ))
                })
                .collect();
            let id = self.constraint_id();
            self.def.blocks.push(BlockInstance {
                id,
                block: nested.block,
                base,
                direction,
                entities,
                shape: nested.shape.clone(),
                open: None,
                lost: Vec::new(),
            });
        }
        Ok(left_out)
    }

    /// Turns instance `id` into plain sketch geometry with its block's
    /// constraints and dimensions (Explode Block). Its base point and
    /// direction go unless a constraint or dimension of the sketch uses
    /// them. Returns how many of the block's it left out.
    pub fn explode_block(
        &mut self,
        id: ConstraintUid,
        block: &SketchBlock,
    ) -> Result<usize, String> {
        let index = self.instance_index(id)?;
        if self.def.blocks[index].open.is_some() {
            return Err(super::said(
                "the block instance is being edited: finish the block first",
                format!("block instance {id} is open"),
            ));
        }
        let left_out = self.unfold(index, block)?;
        let instance = self.def.blocks.remove(index);
        // The helpers go when nothing holds them.
        let used: BTreeSet<EntityUid> = self
            .def
            .constraints
            .iter()
            .flat_map(|c| c.kind.refs())
            .chain(self.def.dimensions.iter().flat_map(|d| d.kind.refs()))
            .map(|r| r.uid())
            .collect();
        let at_index = EntityIndex::new(&self.def.entities);
        let tip = instance.tip(&at_index);
        let block_points: BTreeSet<EntityUid> =
            instance.entities.values().map(|r| r.uid()).collect();
        let helpers = [Some(instance.direction), tip, Some(instance.base)];
        if !helpers
            .iter()
            .flatten()
            .any(|h| used.contains(h) || block_points.contains(h))
        {
            let gone: BTreeSet<EntityUid> = helpers.into_iter().flatten().collect();
            self.drop_entities(&gone);
        }
        self.report.removed.push(id.to_string());
        Ok(left_out)
    }

    /// Opens instance `id` for an edit of its block in place: its geometry
    /// free, with the block's constraints and dimensions. Returns how many
    /// of them it left out.
    pub fn open_block(
        &mut self,
        id: ConstraintUid,
        block: &SketchBlock,
        temporary: bool,
    ) -> Result<usize, String> {
        if self.def.blocks.iter().any(|b| b.open.is_some()) {
            return Err(super::said(
                "a block is being edited in this sketch: finish it first",
                "the sketch has an open block instance",
            ));
        }
        let index = self.instance_index(id)?;
        let left_out = self.unfold(index, block)?;
        let since = self.next_entity_number();
        let constraints_since = Some(self.next_constraint_number());
        self.def.blocks[index].open = Some(OpenEdit {
            since,
            constraints_since,
            beside: Vec::new(),
            temporary,
        });
        Ok(left_out)
    }

    /// Gives the curves among `members`, what goes into the block of the
    /// open `instance`, points of their own where they use points that the
    /// sketch has outside it (mitcad#6912): a new point at the same place in
    /// place of each. The sketch's point keeps the sketch's own geometry and
    /// what the sketch holds it with; the constraints and dimensions between
    /// it and the block's geometry go to the new one, as Create Block takes
    /// those of its curves' points. The instance's base point goes into the
    /// block itself. The new points join `members`. Returns each outside
    /// point with the new one that is to be held to it.
    fn own_points_of(
        &mut self,
        instance: &BlockInstance,
        members: &mut BTreeSet<EntityUid>,
    ) -> Result<Vec<(EntityUid, EntityUid)>, String> {
        let tip = instance.tip(&EntityIndex::new(&self.def.entities));
        let mut curves = BTreeSet::new();
        let mut outside = BTreeSet::new();
        for e in &self.def.entities {
            if members.contains(&e.id) && !e.is_point() {
                curves.insert(e.id);
                outside.extend(e.kind.points());
            }
        }
        outside.retain(|p| !members.contains(p));
        if outside.remove(&instance.base) {
            members.insert(instance.base);
        }
        if outside.is_empty() {
            return Ok(Vec::new());
        }
        let mut points = BTreeMap::new();
        for p in outside {
            let at = self.at(p)?;
            points.insert(p, self.add_point(at));
        }
        let renamed = |r: Ref| r.remapped(|u| points.get(&u).copied().unwrap_or(u));
        for e in &mut self.def.entities {
            if curves.contains(&e.id) {
                for (p, own) in &points {
                    e.kind.replace_point(*p, *own);
                }
            }
        }
        let own = OwnPoints {
            curves,
            points: points.clone(),
        };
        let goes = |refs: &[Ref]| {
            refs.iter().any(|r| members.contains(&r.uid()))
                && refs.iter().all(|r| {
                    let id = r.uid();
                    members.contains(&id) || points.contains_key(&id) || id == instance.base
                })
        };
        for c in &mut self.def.constraints {
            if goes(&c.kind.refs()) {
                remap(&mut c.kind, &points);
            } else {
                own.constraint(&mut c.kind);
            }
        }
        for d in &mut self.def.dimensions {
            if goes(&d.kind.refs()) {
                remap_dimension(&mut d.kind, &points);
            } else {
                own.dimension(&mut d.kind);
            }
        }
        // A pattern of the block's curves keeps the copies of their points
        // under the new ones, so that it does not make the copies again.
        for pattern in &mut self.def.patterns {
            if !goes(&pattern.entities) {
                continue;
            }
            for r in &mut pattern.entities {
                *r = renamed(*r);
            }
            for copy in &mut pattern.copies {
                copy.entities = std::mem::take(&mut copy.entities)
                    .into_iter()
                    .map(|(original, made)| (renamed(original), made))
                    .collect();
            }
        }
        members.extend(points.values().copied());
        // The tip is a point of the instance, which keeps the new one there.
        Ok(points
            .into_iter()
            .filter(|(p, _)| Some(*p) != tip)
            .collect())
    }

    /// Holds each point that a block's curve got to the sketch's point it
    /// was drawn on by a Coincident, so that the closed instance stays
    /// joined to the sketch there (mitcad#6912); not where the sketch's
    /// other constraints hold the two together already.
    fn hold_own_points(&mut self, points: &[(EntityUid, EntityUid)]) {
        if points.is_empty() {
            return;
        }
        let mut before = self.redundancy().ok();
        for (point, own) in points {
            let id = self.add_constraint(ConstraintKind::coincident(*own, Ref::Point(*point)));
            let after = self.redundancy().ok();
            if matches!((before, after), (Some(b), Some(a)) if a.implied_in_full(b)) {
                self.def.constraints.retain(|c| c.id != id);
                self.report.constraints.retain(|k| *k != id);
            } else {
                before = after;
            }
        }
    }

    /// The points and curves that go into the block of the open `instance`
    /// when it closes: what the instance had, and what the edit made, but
    /// the sketch's origin and axes and what is the sketch's beside the
    /// block ([`SketchDef::left_beside_block`]), as is what an older airfoil
    /// there got since.
    fn block_members(&self, instance: &BlockInstance, open: &OpenEdit) -> BTreeSet<EntityUid> {
        let at_index = EntityIndex::new(&self.def.entities);
        let origin = axes::origin_point(&self.def);
        let special = |e: &Entity| e.axis.is_some() || Some(e.id) == origin;
        let mut members: BTreeSet<EntityUid> = instance
            .entities
            .values()
            .map(|r| r.uid())
            .filter(|s| at_index.get(*s).is_some())
            .collect();
        for e in &self.def.entities {
            if e.id.0 >= open.since && !special(e) {
                members.insert(e.id);
            }
        }
        // A trim's new end or second piece beside the block is the sketch's.
        for left in self.def.left_beside_block() {
            members.remove(&left);
        }
        // An airfoil beside the block: the control points and the trailing
        // edge that a change of its values made since are its own.
        for airfoil in &self.def.airfoils {
            if !members.contains(&airfoil.upper) {
                for m in airfoil.members(&at_index) {
                    if m.0 >= open.since {
                        members.remove(&m);
                    }
                }
            }
        }
        members.remove(&instance.direction);
        if let Some(tip) = instance.tip(&at_index) {
            members.remove(&tip);
        }
        members
    }

    /// Ends what patterns and offsets of the sketch compute of `members`,
    /// what goes into a block (mitcad#6919): the closed instance holds it,
    /// and a record left would hold it to its originals as well. Copies of a
    /// pattern stay as plain geometry where they are. An offset whose source
    /// goes into the block with it keeps its distance there, by constraints
    /// and dimensions ([`SketchEdit::settle_offset`]), also when the source
    /// uses a point that the sketch has outside the block: the block's
    /// curves, and those constraints, get a point of their own for it
    /// ([`SketchEdit::own_points_of`], mitcad#7073). A derived one has no
    /// such constraints: its curves become plain ones, with a note. An
    /// offset of a source beside the block is freed. So is one that made only
    /// a point of it, the end a curve of the block shares (mitcad#6921); the
    /// corners of its source that its round corners turn about are not its
    /// own.
    fn free_for_block(&mut self, members: &BTreeSet<EntityUid>) -> Result<(), String> {
        self.free_copies_in(members);
        let index = EntityIndex::new(&self.def.entities);
        let mut whole = Vec::new();
        let mut parted = Vec::new();
        let mut untied = Vec::new();
        let points = |c: &EntityUid| index.get(*c).map(|e| e.kind.points()).unwrap_or_default();
        for offset in &self.def.offsets {
            let mut curves = offset.made();
            let sources: BTreeSet<EntityUid> = offset.curves.iter().flat_map(points).collect();
            let shares_point = curves
                .iter()
                .flat_map(points)
                .any(|p| members.contains(&p) && !sources.contains(&p));
            curves.extend(offset.helpers.iter().copied());
            if !shares_point && !curves.iter().any(|c| members.contains(c)) {
                continue;
            }
            curves.extend(offset.curves.iter().copied());
            if curves.iter().all(|c| members.contains(c)) {
                whole.push(offset.id);
                if offset.derived {
                    untied.push(offset.id);
                }
            } else {
                parted.push(offset.id);
                untied.push(offset.id);
            }
        }
        for id in whole {
            self.settle_offset(id);
        }
        for id in &parted {
            self.free_offset(*id)?;
        }
        self.note_freed(&untied);
        Ok(())
    }

    /// The geometry of the open instance `id` as its block's new content:
    /// the block's points and curves it still has and every one made since
    /// it opened, but those an edit of the sketch beside the block made
    /// ([`SketchDef::left_beside_block`]), with the constraints and
    /// dimensions between them, in the block's frame. They leave the sketch;
    /// the instance closes, keeping its geometry, and the instances of other
    /// blocks among it become the block's. The sketch's patterns and offsets
    /// no longer compute any of it (mitcad#6919). Refused while an airfoil or
    /// a text is among it. A curve on a point of the sketch outside the block
    /// gets a point of its own there, held to the sketch's.
    pub fn close_block(&mut self, id: ConstraintUid) -> Result<ClosedBlock, String> {
        let index = self.instance_index(id)?;
        let instance = self.def.blocks[index].clone();
        let open = instance.open.clone().ok_or_else(|| {
            super::said(
                "the block instance is not being edited",
                format!("block instance {id} is not open"),
            )
        })?;
        let members = self.block_members(&instance, &open);
        self.free_for_block(&members)?;
        // The block's entities, with the centres that freed arcs got.
        let mut members = self.block_members(&instance, &open);
        let at_index = EntityIndex::new(&self.def.entities);
        let (at, angle, _) = instance
            .pose(&at_index)
            .ok_or("a block instance lacks its base point or direction")?;
        let turned = !unturned(angle);
        if self.def.texts.iter().any(|t| t.id.0 >= open.since) {
            return Err(super::said(
                "a text cannot go into a block: delete it, or finish the block without it",
                "a text was made while the block was open",
            ));
        }
        for airfoil in &self.def.airfoils {
            // A block keeps no values of an airfoil (mitcad#6184), whose
            // record would go on placing the instance's points (mitcad#6909).
            if members.contains(&airfoil.upper) {
                return Err(super::said(
                    "an airfoil cannot go into a block: delete it, or make it ordinary geometry \
                     first (Convert to Unlinked Sketch Geometry)",
                    format!("airfoil {} was made while the block was open", airfoil.id),
                ));
            }
        }
        if members.iter().any(|m| self.def.is_projected(*m)) {
            return Err(projected_refusal());
        }
        let own_points = self.own_points_of(&instance, &mut members)?;
        let at_index = EntityIndex::new(&self.def.entities);
        // The base point goes into the block when the block's own
        // constraints hold its geometry to it.
        let base_used = self.def.constraints.iter().any(|c| {
            let refs = c.kind.refs();
            refs.iter().any(|r| r.uid() == instance.base)
                && refs
                    .iter()
                    .all(|r| r.uid() == instance.base || members.contains(&r.uid()))
        });
        if base_used {
            members.insert(instance.base);
        }
        // The block's ids: kept for its entities, new ones for the rest.
        let mut ids: BTreeMap<EntityUid, EntityUid> = instance
            .entities
            .iter()
            .filter(|(_, s)| members.contains(&s.uid()))
            .map(|(b, s)| (s.uid(), b.uid()))
            .collect();
        let mut top = instance.shape.iter().map(|e| e.id.0).max().unwrap_or(0);
        for e in &self.def.entities {
            if members.contains(&e.id) && !ids.contains_key(&e.id) {
                top += 1;
                ids.insert(e.id, EntityUid(top));
            }
        }
        let mut entities = Vec::new();
        for e in self.def.entities.iter().filter(|e| members.contains(&e.id)) {
            let kind = match e.kind {
                EntityKind::Point { at: p } => EntityKind::Point {
                    at: unplace(p, at, angle),
                },
                EntityKind::Circle {
                    center,
                    radius,
                    start,
                } => EntityKind::Circle {
                    center: ids.get(&center).copied().unwrap_or(center),
                    radius,
                    start: start - angle,
                },
                ref kind => mapped(kind, &ids),
            };
            let mut made = Entity::new(ids[&e.id], kind);
            made.construction = e.construction;
            entities.push(made);
        }
        let inside =
            |refs: &[Ref]| !refs.is_empty() && refs.iter().all(|r| members.contains(&r.uid()));
        let along = |a: EntityUid, b: EntityUid| -> Option<EntityUid> {
            if b == instance.direction && members.contains(&a) {
                Some(a)
            } else if a == instance.direction && members.contains(&b) {
                Some(b)
            } else {
                None
            }
        };
        let mut moved: BTreeSet<ConstraintUid> = BTreeSet::new();
        let mut constraints = Vec::new();
        for c in &self.def.constraints {
            let kind = match c.kind {
                // The block's horizontals and verticals of a turned instance.
                ConstraintKind::Parallel { a, b } if along(a, b).is_some() => {
                    ConstraintKind::Horizontal {
                        line: along(a, b).unwrap_or(a),
                    }
                }
                ConstraintKind::Perpendicular { a, b, .. } if along(a, b).is_some() => {
                    ConstraintKind::Vertical {
                        line: along(a, b).unwrap_or(a),
                    }
                }
                ref kind if inside(&kind.refs()) => {
                    let framed = matches!(
                        kind,
                        ConstraintKind::Horizontal { .. }
                            | ConstraintKind::Vertical { .. }
                            | ConstraintKind::HorizontalPoints { .. }
                            | ConstraintKind::VerticalPoints { .. }
                    );
                    // A turned instance's horizontals place it: they stay.
                    if turned && framed {
                        continue;
                    }
                    kind.clone()
                }
                _ => continue,
            };
            let mut kind = kind;
            remap(&mut kind, &ids);
            moved.insert(c.id);
            constraints.push(Constraint { kind, ..c.clone() });
        }
        let params = &*self.params;
        let owner = self.owner();
        let mut dimensions = Vec::new();
        for d in &self.def.dimensions {
            let keep = match d.kind {
                DimensionKind::Spacing { constraint } => moved.contains(&constraint),
                DimensionKind::HorizontalDistance { .. }
                | DimensionKind::VerticalDistance { .. }
                    if turned =>
                {
                    false
                }
                ref kind => inside(&kind.refs()),
            };
            if !keep {
                continue;
            }
            let mut kind = d.kind.clone();
            remap_dimension(&mut kind, &ids);
            let value = d.value.map(|p| {
                let (expression, parameters) = value_of(params, owner, p);
                FragmentValue {
                    value: params.value(p).unwrap_or(f64::NAN),
                    expression,
                    parameters,
                }
            });
            moved.insert(d.id);
            dimensions.push(Dimension {
                id: d.id,
                kind,
                value,
                reference: None,
                text: d.text.map(|t| unplace(t, at, angle)),
                active: d.active,
                inactive_reason: d.inactive_reason.clone(),
                switched: d.switched,
                tolerance: d.tolerance.clone(),
            });
        }
        // The instances of other blocks among its geometry become the
        // block's.
        let mut nested = Vec::new();
        let mut taken = Vec::new();
        for b in self.def.blocks.iter().filter(|b| b.id != id) {
            let parts = b.members(&at_index);
            let within = parts.iter().filter(|p| members.contains(p)).count();
            if within == 0 {
                continue;
            }
            if within < parts.len() {
                return Err(super::said(
                    "an instance of another block is only partly in the block: take all of it \
                     or none",
                    format!("block instance {} is partly in the block", b.id),
                ));
            }
            let m = |u: EntityUid| ids.get(&u).copied();
            let (Some(base), Some(direction)) = (m(b.base), m(b.direction)) else {
                continue;
            };
            nested.push(BlockInstance {
                id: b.id,
                block: b.block,
                base,
                direction,
                entities: b
                    .entities
                    .iter()
                    .filter_map(|(k, s)| {
                        let to = m(s.uid())?;
                        Some((
                            *k,
                            if s.is_point() {
                                Ref::Point(to)
                            } else {
                                Ref::Curve(to)
                            },
                        ))
                    })
                    .collect(),
                shape: b.shape.clone(),
                open: None,
                lost: Vec::new(),
            });
            taken.push(b.id);
        }
        self.drop_constraints(&moved);
        self.def.blocks.retain(|b| !taken.contains(&b.id));
        let index = self.instance_index(id)?;
        let record = &mut self.def.blocks[index];
        record.entities = ids
            .iter()
            .filter_map(|(s, b)| {
                let e = entities.iter().find(|e| e.id == *b)?;
                Some((
                    e.as_ref(),
                    if e.is_point() {
                        Ref::Point(*s)
                    } else {
                        Ref::Curve(*s)
                    },
                ))
            })
            .collect();
        record.shape = entities.clone();
        record.open = None;
        let content = Fragment {
            version: FRAGMENT_VERSION,
            base: [0.0, 0.0],
            entities,
            texts: Vec::new(),
            constraints,
            dimensions,
            text_values: Vec::new(),
            references: Vec::new(),
            left_out: 0,
            instances: Vec::new(),
            blocks: Vec::new(),
        };
        if content.entities.is_empty() {
            return Err(super::said(
                "the block would have no geometry: delete the instance instead",
                format!("block instance {id} has no geometry left"),
            ));
        }
        self.hold_own_points(&own_points);
        Ok(ClosedBlock {
            content,
            instances: nested,
            temporary: open.temporary,
        })
    }

    /// Ends the edit in place of instance `id` without changing its block:
    /// what it made goes, and the instance is made again from `block`. An
    /// airfoil of the sketch beside the block stays as it is now.
    pub fn cancel_block(&mut self, id: ConstraintUid, block: &SketchBlock) -> Result<(), String> {
        let index = self.instance_index(id)?;
        let Some(open) = self.def.blocks[index].open.clone() else {
            return Ok(());
        };
        let at_index = EntityIndex::new(&self.def.entities);
        let members = self.def.blocks[index].members(&at_index);
        let origin = axes::origin_point(&self.def);
        // The control points and the trailing edge that an older airfoil
        // got from a change of its values meanwhile are its own: without one
        // of them it would go whole (mitcad#6910).
        let beside: BTreeSet<EntityUid> = self
            .def
            .airfoils
            .iter()
            .filter(|a| a.upper.0 < open.since)
            .flat_map(|a| a.members(&at_index))
            .collect();
        let made: BTreeSet<EntityUid> = self
            .def
            .entities
            .iter()
            .filter(|e| e.id.0 >= open.since && e.axis.is_none() && Some(e.id) != origin)
            .filter(|e| !beside.contains(&e.id))
            .map(|e| e.id)
            .collect();
        // A curve of the sketch beside the block that an edit gave new
        // points meanwhile (a trim's new end) keeps them: without one of
        // them it would go too (mitcad#6914). The second piece of one
        // trimmed in its middle stays as well (mitcad#6916).
        let kept: BTreeSet<EntityUid> = self
            .def
            .made_beside_block()
            .into_iter()
            .filter(|e| made.contains(e))
            .collect();
        let content: BTreeSet<EntityUid> = self.def.blocks[index]
            .entities
            .values()
            .map(|r| r.uid())
            .collect();
        let made: BTreeSet<EntityUid> = made.difference(&kept).copied().collect();
        let own: BTreeSet<ConstraintUid> = self
            .def
            .constraints
            .iter()
            .map(|c| (c.id, c.kind.refs()))
            .chain(self.def.dimensions.iter().map(|d| (d.id, d.kind.refs())))
            .filter(|(_, refs)| {
                !refs.is_empty()
                    && refs
                        .iter()
                        .all(|r| members.contains(&r.uid()) || made.contains(&r.uid()))
            })
            .map(|(k, _)| k)
            .collect();
        // The nested instances the edit unfolded.
        let nested: Vec<ConstraintUid> = self
            .def
            .blocks
            .iter()
            .filter(|b| b.id != id && b.members(&at_index).iter().all(|m| members.contains(m)))
            .map(|b| b.id)
            .collect();
        self.drop_constraints(&own);
        // The patterns made meanwhile: a record left would make its copies
        // again (mitcad#6916).
        let patterns: BTreeSet<ConstraintUid> = self
            .def
            .patterns
            .iter()
            .map(|p| p.id)
            .filter(|p| open.constraints_since.is_some_and(|since| p.0 >= since))
            .collect();
        self.drop_constraints(&patterns);
        self.def.blocks.retain(|b| !nested.contains(&b.id));
        // The texts made meanwhile: they share the entities' numbers.
        let texts: BTreeSet<EntityUid> = self
            .def
            .texts
            .iter()
            .map(|t| t.id)
            .filter(|t| t.0 >= open.since)
            .collect();
        self.drop_texts(&texts);
        // The block's geometry is put back first, so that its curves are on
        // their own points again when those the edit made go: what the
        // sketch holds on such a curve stays.
        let points: BTreeSet<EntityUid> = kept
            .iter()
            .copied()
            .filter(|p| self.def.entity(*p).is_some_and(|e| e.is_point()))
            .collect();
        let ties = self.block_ties(&points, &content);
        let index = self.instance_index(id)?;
        self.def.blocks[index].open = None;
        self.remake_instance(index, block)?;
        self.drop_loose_ties(&ties);
        self.drop_entities(&made);
        Ok(())
    }

    /// The constraints and dimensions between the points `kept` and the
    /// open block's geometry `content`, each with the block's entities it
    /// names as they are now.
    fn block_ties(&self, kept: &BTreeSet<EntityUid>, content: &BTreeSet<EntityUid>) -> Vec<Tie> {
        let index = EntityIndex::new(&self.def.entities);
        self.def
            .constraints
            .iter()
            .map(|c| (c.id, c.kind.refs()))
            .chain(self.def.dimensions.iter().map(|d| (d.id, d.kind.refs())))
            .filter_map(|(id, refs)| {
                let point = refs.iter().map(|r| r.uid()).find(|p| kept.contains(p))?;
                let on: Vec<(EntityUid, Shape)> = refs
                    .iter()
                    .map(|r| r.uid())
                    .filter(|e| content.contains(e))
                    .filter_map(|e| Some((e, Shape::of(e, &index)?)))
                    .collect();
                (!on.is_empty()).then_some(Tie { id, point, on })
            })
            .collect()
    }

    /// Drops the `ties` to geometry that is not where it was when they were
    /// read: the curve beside the block stays as it is, not pulled after
    /// the block that was put back. A tangent that a trim added where the
    /// curve met the block goes with the tie that held its end there.
    fn drop_loose_ties(&mut self, ties: &[Tie]) {
        let index = EntityIndex::new(&self.def.entities);
        let mut loose = BTreeSet::new();
        for tie in ties {
            for (on, was) in &tie.on {
                if Shape::of(*on, &index).is_some_and(|now| now.same(was)) {
                    continue;
                }
                loose.insert(tie.id);
                let ends_there = |c: EntityUid| {
                    index
                        .get(c)
                        .is_some_and(|e| e.kind.points().contains(&tie.point))
                };
                loose.extend(
                    self.def
                        .constraints
                        .iter()
                        .filter(|c| c.id > tie.id)
                        .filter(|c| match c.kind {
                            ConstraintKind::Tangent { a, b, .. } => {
                                (a == *on && ends_there(b)) || (b == *on && ends_there(a))
                            }
                            _ => false,
                        })
                        .map(|c| c.id),
                );
            }
        }
        self.drop_constraints(&loose);
    }

    /// Makes every closed instance of `block` again from it, where each is
    /// (an edited block). A constraint or dimension of the sketch on what
    /// the block no longer has goes, kept as the instance's lost item.
    /// Returns how many were lost.
    pub fn sync_block(&mut self, block: &SketchBlock) -> Result<usize, String> {
        let mut lost = 0;
        let indices: Vec<usize> = (0..self.def.blocks.len())
            .filter(|i| {
                let b = &self.def.blocks[*i];
                b.block == block.id && b.open.is_none()
            })
            .collect();
        for index in indices {
            lost += self.remake_instance(index, block)?;
        }
        Ok(lost)
    }

    fn remake_instance(&mut self, index: usize, block: &SketchBlock) -> Result<usize, String> {
        let mut instance = self.def.blocks[index].clone();
        let mut top = self.next_entity_number();
        let first = top;
        let mut next = || {
            top += 1;
            EntityUid(top - 1)
        };
        let remade = remake(&self.def.entities, &mut instance, block, &mut next)?;
        // Reserve the ids it took.
        let taken = (top - first) as usize;
        let _ = self.ids(taken);
        for (id, kind, construction) in remade.changed {
            if let Some(e) = self.def.entity_mut(id) {
                e.kind = kind;
                e.construction = construction;
            }
        }
        for made in remade.made {
            self.push(made);
        }
        // What the sketch held on removed geometry, with where it was.
        let index_now = EntityIndex::new(&self.def.entities);
        let at = |id: EntityUid| -> Option<P2> {
            let e = index_now.get(id)?;
            match &e.kind {
                EntityKind::Point { at } => Some(*at),
                kind => kind.points().first().and_then(|p| index_now.point(*p)),
            }
        };
        let gone = &remade.gone;
        let mut lost = Vec::new();
        let items = self
            .def
            .constraints
            .iter()
            .map(|c| (c.kind.type_name(), c.kind.refs()))
            .chain(
                self.def
                    .dimensions
                    .iter()
                    .map(|d| (d.kind.type_name().to_owned(), d.kind.refs())),
            );
        for (what, refs) in items {
            if let Some(r) = refs.iter().find(|r| gone.contains(&r.uid())) {
                lost.push(LostItem {
                    what,
                    at: at(r.uid()).unwrap_or_default(),
                });
            }
        }
        let count = lost.len();
        instance.lost.extend(lost);
        self.def.blocks[index] = instance;
        self.drop_entities(gone);
        Ok(count)
    }

    /// The points and curves that Create Block takes for the selection
    /// `items`: those selected with the points of the curves, but the
    /// sketch's origin and axes, and whole the instances of other blocks
    /// among them, whose ids it returns too.
    fn selected_for_block(
        &self,
        items: &[Item],
    ) -> Result<(BTreeSet<EntityUid>, Vec<ConstraintUid>), String> {
        let index = EntityIndex::new(&self.def.entities);
        let origin = axes::origin_point(&self.def);
        let mut members: BTreeSet<EntityUid> = BTreeSet::new();
        for item in items {
            match item {
                Item::Entity(r) => {
                    let e = self
                        .def
                        .entity(r.uid())
                        .ok_or_else(|| format!("{r} does not exist"))?;
                    // A block keeps no values of an airfoil (mitcad#6184).
                    self.airfoil_editable(r.uid())?;
                    if e.axis.is_some() || Some(e.id) == origin {
                        continue;
                    }
                    members.insert(e.id);
                    members.extend(e.kind.points());
                }
                Item::Text(_) => {
                    return Err(super::said(
                        "a text cannot go into a block",
                        "texts are not block geometry",
                    ));
                }
                Item::Constraint(_) => {}
            }
        }
        // Instances in the selection: whole ones nest, open ones refuse.
        let mut nested = Vec::new();
        for b in &self.def.blocks {
            let parts = b.members(&index);
            if !parts.iter().any(|p| members.contains(p)) {
                continue;
            }
            if b.open.is_some() {
                return Err(super::said(
                    "a block being edited cannot go into another block: finish it first",
                    format!("block instance {} is open", b.id),
                ));
            }
            nested.push(b.id);
            members.extend(parts);
        }
        // Points of the curves taken, again for the nested helpers.
        for e in &self.def.entities {
            if members.contains(&e.id) {
                members.extend(e.kind.points());
            }
        }
        if let Some(o) = origin {
            members.remove(&o);
        }
        Ok((members, nested))
    }

    /// Ends what patterns and offsets compute of the selection `items`
    /// before Create Block takes it (mitcad#6921,
    /// [`SketchEdit::free_for_block`]), and returns the selection as it is
    /// then. The helper lines of an offset that is selected with its source
    /// come with it, as they hold its distance in the block; those of an
    /// offset freed from its source are gone, and a circle or arc of it has
    /// a centre of its own, which is taken for the source's.
    fn free_selection(&mut self, items: &[Item]) -> Result<Vec<Item>, String> {
        let mut items = items.to_vec();
        let (members, _) = self.selected_for_block(&items)?;
        for offset in &self.def.offsets {
            let made = offset.made();
            if !made.is_empty()
                && made
                    .iter()
                    .chain(&offset.curves)
                    .all(|c| members.contains(c))
            {
                items.extend(
                    offset
                        .helpers
                        .iter()
                        .filter(|h| self.def.entity(**h).is_some())
                        .map(|h| Item::Entity(Ref::Curve(*h))),
                );
            }
        }
        let (members, _) = self.selected_for_block(&items)?;
        let centers = |def: &SketchDef| -> BTreeMap<EntityUid, EntityUid> {
            def.entities
                .iter()
                .filter(|e| members.contains(&e.id))
                .filter_map(|e| match e.kind {
                    EntityKind::Arc { center, .. } | EntityKind::Circle { center, .. } => {
                        Some((e.id, center))
                    }
                    _ => None,
                })
                .collect()
        };
        let before = centers(&self.def);
        self.free_for_block(&members)?;
        let after = centers(&self.def);
        let left: BTreeSet<EntityUid> = before
            .iter()
            .filter(|(curve, center)| after.get(curve).is_some_and(|now| now != *center))
            .map(|(_, center)| *center)
            .collect();
        items.retain(|item| match item {
            // Points and curves share their numbers: one that is gone can have
            // given its number to a new centre.
            Item::Entity(r) => {
                self.def.entity(r.uid()).is_some_and(|e| e.as_ref() == *r)
                    && !left.contains(&r.uid())
            }
            _ => true,
        });
        Ok(items)
    }

    /// Turns `items` of this sketch into block `id` named `name`, its base
    /// point at `base` and its base direction at `angle`: the block's
    /// content, and the selection becomes an instance of it in place,
    /// keeping its ids and the sketch's constraints and dimensions that
    /// place it (with `keep_placing`; without, those go). The block's own
    /// constraints and dimensions leave the sketch, and its patterns and
    /// offsets no longer compute any of the selection (mitcad#6921). While
    /// another block is open in place, the instance is the sketch's, whole,
    /// when any of the selection is the sketch's beside that block, and the
    /// open block's when all of it was drawn there (mitcad#6928).
    pub fn make_block(
        &mut self,
        id: u32,
        name: &str,
        items: &[Item],
        base: P2,
        angle: f64,
        keep_placing: bool,
    ) -> Result<(SketchBlock, ConstraintUid), String> {
        if !(base.iter().all(|v| v.is_finite()) && angle.is_finite()) {
            return Err(format!("the base point must be finite, got {base:?}"));
        }
        // Read before the patterns and offsets that tell some of it go.
        let beside = self.def.open_instance().is_some() && {
            let (selected, _) = self.selected_for_block(items)?;
            self.any_left_beside_block(&selected)
        };
        let items = self.free_selection(items)?;
        let (members, nested_ids) = self.selected_for_block(&items)?;
        // The sketch's origin as a point of a curve becomes the block's own.
        if let Some(o) = axes::origin_point(&self.def)
            && self
                .def
                .entities
                .iter()
                .any(|e| members.contains(&e.id) && e.kind.points().contains(&o))
        {
            return Err(super::said(
                "a curve of the selection ends on the sketch's origin, which cannot go into a \
                 block: move it off the origin first",
                "the selection uses the origin point",
            ));
        }
        if members.is_empty() {
            return Err(super::said(
                "nothing to make a block of: select sketch points and curves",
                "no entities selected",
            ));
        }
        if members.iter().any(|m| self.def.is_projected(*m)) {
            return Err(projected_refusal());
        }
        let inside =
            |refs: &[Ref]| !refs.is_empty() && refs.iter().all(|r| members.contains(&r.uid()));
        let mut constraints = Vec::new();
        let mut own: BTreeSet<ConstraintUid> = BTreeSet::new();
        let mut placing: BTreeSet<ConstraintUid> = BTreeSet::new();
        let turned = !unturned(angle);
        for c in &self.def.constraints {
            let refs = c.kind.refs();
            if inside(&refs) {
                let framed = matches!(
                    c.kind,
                    ConstraintKind::Horizontal { .. }
                        | ConstraintKind::Vertical { .. }
                        | ConstraintKind::HorizontalPoints { .. }
                        | ConstraintKind::VerticalPoints { .. }
                );
                if turned && framed {
                    // In a turned frame it places the instance.
                    placing.insert(c.id);
                    continue;
                }
                own.insert(c.id);
                constraints.push(c.clone());
            } else if refs.iter().any(|r| members.contains(&r.uid())) {
                placing.insert(c.id);
            }
        }
        let params = &*self.params;
        let owner = self.owner();
        let mut dimensions = Vec::new();
        for d in &self.def.dimensions {
            let refs = d.kind.refs();
            let keep = match d.kind {
                DimensionKind::Spacing { constraint } => own.contains(&constraint),
                DimensionKind::HorizontalDistance { .. }
                | DimensionKind::VerticalDistance { .. }
                    if turned =>
                {
                    false
                }
                _ => inside(&refs),
            };
            if !keep {
                if refs.iter().any(|r| members.contains(&r.uid())) {
                    placing.insert(d.id);
                }
                continue;
            }
            own.insert(d.id);
            let value = d.value.map(|p| {
                let (expression, parameters) = value_of(params, owner, p);
                FragmentValue {
                    value: params.value(p).unwrap_or(f64::NAN),
                    expression,
                    parameters,
                }
            });
            dimensions.push(Dimension {
                id: d.id,
                kind: d.kind.clone(),
                value,
                reference: None,
                text: d.text.map(|t| unplace(t, base, angle)),
                active: d.active,
                inactive_reason: d.inactive_reason.clone(),
                switched: d.switched,
                tolerance: d.tolerance.clone(),
            });
        }
        // The block's frame: the selection's ids, positions from the base.
        let entities: Vec<Entity> = self
            .def
            .entities
            .iter()
            .filter(|e| members.contains(&e.id))
            .map(|e| {
                let kind = match e.kind {
                    EntityKind::Point { at } => EntityKind::Point {
                        at: unplace(at, base, angle),
                    },
                    EntityKind::Circle {
                        center,
                        radius,
                        start,
                    } => EntityKind::Circle {
                        center,
                        radius,
                        start: start - angle,
                    },
                    ref kind => kind.clone(),
                };
                let mut made = Entity::new(e.id, kind);
                made.construction = e.construction;
                made
            })
            .collect();
        let nested: Vec<BlockInstance> = self
            .def
            .blocks
            .iter()
            .filter(|b| nested_ids.contains(&b.id))
            .cloned()
            .collect();
        let block = SketchBlock {
            id,
            name: name.to_owned(),
            content: Fragment {
                version: FRAGMENT_VERSION,
                base: [0.0, 0.0],
                entities,
                texts: Vec::new(),
                constraints,
                dimensions,
                text_values: Vec::new(),
                references: Vec::new(),
                left_out: 0,
                instances: Vec::new(),
                blocks: Vec::new(),
            },
            instances: nested,
            symbol: None,
        };
        // The selection becomes the instance: its own constraints and
        // dimensions and the nested records leave the sketch.
        if !keep_placing {
            own.extend(placing);
        }
        self.drop_constraints(&own);
        self.def.blocks.retain(|b| !nested_ids.contains(&b.id));
        let tip = self.add_point(place([tip_length(&block.content), 0.0], base, angle));
        let base_point = self.add_point(base);
        let direction = self.add_curve(EntityKind::Line {
            start: base_point,
            end: tip,
            centerline: false,
        });
        if let Some(line) = self.def.entity_mut(direction) {
            line.construction = true;
        }
        if beside {
            self.add_beside(members.into_iter().chain([base_point, tip, direction]));
        }
        let instance = self.constraint_id();
        self.def.blocks.push(BlockInstance {
            id: instance,
            block: id,
            base: base_point,
            direction,
            entities: block
                .content
                .entities
                .iter()
                .map(|e| (e.as_ref(), e.as_ref()))
                .collect(),
            shape: block.content.entities.clone(),
            open: None,
            lost: Vec::new(),
        });
        Ok((block, instance))
    }
}
