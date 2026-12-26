// SPDX-License-Identifier: MIT
//! Optional constraints (mitcad#4753): geometric and dimensional
//! constraints on the entities the user picks, solved by the sketch's
//! solver (`mitcad-solver`) through a drafting adapter of its own
//! ([`build`], modelled on the sketch's `core/sketch/src/solve.rs`).
//!
//! Constraints stay optional: only the entities they hold go into the
//! solver, and the solver works group by group (the entities joined by
//! constraints), so a drawing of a million entities with a few
//! constrained ones solves those few. There is no limit on the number of
//! constraints in a space or in one group.
//!
//! - **Where they are kept:** each constraint is an item of the drawing's
//!   constraint store ([`Drafting::constraints`], chunked as a space is,
//!   saved by chunk), with a handle of the drawing's seed and the space it
//!   is in. Each entity a constraint holds names it in
//!   [`Entity::constrained_by`] (not DXF's), so that an edit finds the
//!   constraints of the entities it changed without walking the store.
//! - **What they hold:** an entity's part ([`Ref`]: the whole of a line,
//!   circle, arc, ellipse or point, its start, end, middle or center, a
//!   polyline's vertex or segment). A polyline's vertices and segments are
//!   mapped one by one: each vertex a solver point, each straight segment
//!   a line and each bulged one an arc through them.
//! - **Dimensional constraints** are objects of their own, apart from
//!   dimensions ([`Dimensional`]): a name (`d1`, `ang1`, `rad1`, `dia1`)
//!   and an expression that drives the geometry, of the drawing's other
//!   constraints' names and the design's parameters ([`expression`]);
//!   shown at a fixed screen size and not plotted ([`Form::Dynamic`]) or
//!   styled like a dimension with a dimension style and plotted
//!   ([`Form::Annotational`]). An associative dimension converts into one
//!   ([`from_dimension`]).
//! - **Editing constrained entities** ([`follow`]): after an edit (a move,
//!   a stretch, a grip, a property typed), the groups of the entities it
//!   changed are solved again from the geometry before the edit, the
//!   changed entities dragged to where the edit put them as the sketch
//!   drags (the constraints hard, the edit's points soft goals), so the
//!   entities joined to them follow; a fixed entity stays. An edit that
//!   removes an entity (Erase, a Trim that takes it away) removes the
//!   constraints on it, counted for the command's message. A group that
//!   cannot follow is left as the edit made it, counted for the message,
//!   and its constraints are drawn as conflicting ([`marks`]).
//! - **What a view draws** ([`marks`]): the geometric constraints'
//!   symbols, the dynamic dimensional constraints, the fully constrained
//!   entities and the conflicting constraints; the annotational ones as
//!   dimensions, which the renderer draws and plots.

pub mod build;
// What a copied drawing's constraints read of the design (mitcad#6726).
pub mod copied;
pub mod expression;
pub mod marks;
// How the groups stand, kept between views (mitcad#5132).
pub mod standing;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use mitcad_expr::Lookup;
use mitcad_geom2d::geometry::P2;
use mitcad_solver::{SolveOptions, SolveStatus};

use crate::entity::{Entity, EntityKind, is_default};
use crate::handle::Handle;
use crate::rect::Extent;
use crate::space::{Drafting, SpaceId};
use crate::store::{ChunkToken, Store, StoreItem};

use build::Built;

// --- What a constraint holds ------------------------------------------------

/// The part of an entity a constraint holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    /// The entity itself: a line, a circle, an arc, an ellipse, a point (its
    /// point), a polyline (only to fix it).
    #[default]
    Whole,
    /// A line's, an arc's, an elliptical arc's or an open polyline's start.
    Start,
    /// Its end.
    End,
    /// A line's or an arc's middle.
    Middle,
    /// A circle's, an arc's or an ellipse's center.
    Center,
    /// A polyline's vertex, from 0.
    Vertex(u32),
    /// A polyline's segment from vertex `i` to the next (a closed
    /// polyline's last segment back to vertex 0), a line or an arc.
    Segment(u32),
}

impl Part {
    /// Whether it is a point (or, for a point entity, the whole is).
    pub fn is_position(self) -> bool {
        !matches!(self, Part::Whole | Part::Segment(_))
    }

    /// Its text in the JSON: `whole`, `start`, `end`, `middle`, `center`,
    /// `vertex N`, `segment N`.
    pub fn text(self) -> String {
        match self {
            Part::Whole => "whole".to_owned(),
            Part::Start => "start".to_owned(),
            Part::End => "end".to_owned(),
            Part::Middle => "middle".to_owned(),
            Part::Center => "center".to_owned(),
            Part::Vertex(i) => format!("vertex {i}"),
            Part::Segment(i) => format!("segment {i}"),
        }
    }

    /// A part from its text ([`Part::text`]), any case; None for anything
    /// else.
    pub fn parse(text: &str) -> Option<Part> {
        let lower = text.trim().to_ascii_lowercase();
        let mut words = lower.split_whitespace();
        let first = words.next().unwrap_or("whole");
        let index = words.next().map(str::parse::<u32>);
        if words.next().is_some() {
            return None;
        }
        Some(match (first, index) {
            ("whole", None) => Part::Whole,
            ("start", None) => Part::Start,
            ("end", None) => Part::End,
            ("middle", None) => Part::Middle,
            ("center", None) => Part::Center,
            ("vertex", Some(Ok(i))) => Part::Vertex(i),
            ("segment", Some(Ok(i))) => Part::Segment(i),
            _ => return None,
        })
    }
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text())
    }
}

impl Serialize for Part {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text())
    }
}

impl<'de> Deserialize<'de> for Part {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Part::parse(&text).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "“{text}” is no part of an entity (whole, start, end, middle, center, \
                 vertex N, segment N)"
            ))
        })
    }
}

/// An entity's part a constraint holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Ref {
    pub entity: Handle,
    #[serde(default, skip_serializing_if = "is_default")]
    pub part: Part,
}

impl Ref {
    pub fn new(entity: Handle, part: Part) -> Ref {
        Ref { entity, part }
    }

    pub fn whole(entity: Handle) -> Ref {
        Ref::new(entity, Part::Whole)
    }
}

// --- The constraints --------------------------------------------------------

/// What a constraint is: a geometric constraint or a dimensional one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    // Geometric.
    /// Two points at one place, or a point on a curve.
    Coincident,
    /// Two lines on one line.
    Collinear,
    /// Circles, arcs or ellipses with one center.
    Concentric,
    /// A point or an entity that does not move.
    Fix,
    /// Two lines in one direction.
    Parallel,
    /// Two lines at right angles.
    Perpendicular,
    /// A line, or two points, level.
    Horizontal,
    /// A line, or two points, plumb.
    Vertical,
    /// A curve touching a circle, an arc or an ellipse.
    Tangent,
    /// Two points or two curves mirrored about a line.
    Symmetric,
    /// Two lines of one length, or circles and arcs of one radius.
    Equal,
    // Dimensional.
    /// The distance between two points, the length of a line, the distance
    /// of a point from a line, or between two lines.
    Aligned,
    /// The horizontal distance between two points or a line's ends.
    HorizontalDistance,
    /// The vertical distance between two points or a line's ends.
    VerticalDistance,
    /// The angle between two lines, or an arc's sweep.
    Angular,
    /// A circle's or an arc's radius.
    Radius,
    /// A circle's or an arc's diameter.
    Diameter,
}

impl Kind {
    /// Every kind, the geometric ones first.
    pub const ALL: [Kind; 17] = [
        Kind::Coincident,
        Kind::Collinear,
        Kind::Concentric,
        Kind::Fix,
        Kind::Parallel,
        Kind::Perpendicular,
        Kind::Horizontal,
        Kind::Vertical,
        Kind::Tangent,
        Kind::Symmetric,
        Kind::Equal,
        Kind::Aligned,
        Kind::HorizontalDistance,
        Kind::VerticalDistance,
        Kind::Angular,
        Kind::Radius,
        Kind::Diameter,
    ];

    pub fn is_dimensional(self) -> bool {
        matches!(
            self,
            Kind::Aligned
                | Kind::HorizontalDistance
                | Kind::VerticalDistance
                | Kind::Angular
                | Kind::Radius
                | Kind::Diameter
        )
    }

    /// Whether its value is an angle (radians).
    pub fn is_angle(self) -> bool {
        self == Kind::Angular
    }

    /// Its id in the JSON (`horizontal_distance`).
    pub fn id(self) -> &'static str {
        match self {
            Kind::Coincident => "coincident",
            Kind::Collinear => "collinear",
            Kind::Concentric => "concentric",
            Kind::Fix => "fix",
            Kind::Parallel => "parallel",
            Kind::Perpendicular => "perpendicular",
            Kind::Horizontal => "horizontal",
            Kind::Vertical => "vertical",
            Kind::Tangent => "tangent",
            Kind::Symmetric => "symmetric",
            Kind::Equal => "equal",
            Kind::Aligned => "aligned",
            Kind::HorizontalDistance => "horizontal_distance",
            Kind::VerticalDistance => "vertical_distance",
            Kind::Angular => "angular",
            Kind::Radius => "radius",
            Kind::Diameter => "diameter",
        }
    }

    /// A kind by its id; None for anything else.
    pub fn of_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// Its name as the UI shows it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Coincident => "Coincident",
            Kind::Collinear => "Collinear",
            Kind::Concentric => "Concentric",
            Kind::Fix => "Fix",
            Kind::Parallel => "Parallel",
            Kind::Perpendicular => "Perpendicular",
            Kind::Horizontal => "Horizontal",
            Kind::Vertical => "Vertical",
            Kind::Tangent => "Tangent",
            Kind::Symmetric => "Symmetric",
            Kind::Equal => "Equal",
            Kind::Aligned => "Aligned",
            Kind::HorizontalDistance => "Horizontal",
            Kind::VerticalDistance => "Vertical",
            Kind::Angular => "Angular",
            Kind::Radius => "Radius",
            Kind::Diameter => "Diameter",
        }
    }

    /// The beginning of a dimensional constraint's name (`d`, `ang`,
    /// `rad`, `dia`); empty for a geometric one.
    pub fn name_prefix(self) -> &'static str {
        match self {
            Kind::Aligned | Kind::HorizontalDistance | Kind::VerticalDistance => "d",
            Kind::Angular => "ang",
            Kind::Radius => "rad",
            Kind::Diameter => "dia",
            _ => "",
        }
    }

    /// How many parts it holds: (at least, at most).
    pub fn arity(self) -> (usize, usize) {
        match self {
            Kind::Fix | Kind::Radius | Kind::Diameter => (1, 1),
            Kind::Horizontal | Kind::Vertical => (1, 2),
            Kind::HorizontalDistance | Kind::VerticalDistance | Kind::Aligned | Kind::Angular => {
                (1, 2)
            }
            Kind::Symmetric => (3, 3),
            _ => (2, 2),
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// How a dimensional constraint is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// At a fixed size on the screen, not plotted.
    #[default]
    Dynamic,
    /// Styled like a dimension with a dimension style, plotted.
    Annotational,
}

/// What a dimensional constraint has besides its parts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dimensional {
    /// Its name, unique among the drawing's constraints (`d1`, `ang2`).
    pub name: String,
    /// What drives it: a number (in the drawing's unit, or degrees) or an
    /// expression of the drawing's other constraints' names and the
    /// design's parameters.
    pub expression: String,
    /// The expression's value as last worked out: in the drawing's unit, or
    /// radians.
    pub value: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub form: Form,
    /// Where its label is, in the space's coordinates; None at its own
    /// place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_at: Option<P2>,
    /// An annotational one's dimension style; None the current one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Handle>,
}

/// A constraint of a drawing: what it is, the parts it holds, and the
/// space they are in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    pub handle: Handle,
    /// The sheet's key of the paper space it is in; None for the model
    /// space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    pub kind: Kind,
    pub refs: Vec<Ref>,
    /// A dimensional constraint's name, expression and value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensional: Option<Dimensional>,
}

impl StoreItem for Constraint {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn extent(&self) -> Extent {
        Extent::Empty
    }
}

impl Constraint {
    /// The space it is in.
    pub fn space(&self) -> SpaceId {
        match &self.paper {
            Some(key) => SpaceId::Paper(key.clone()),
            None => SpaceId::Model,
        }
    }

    /// Whether it is in this space.
    pub fn is_in(&self, space: &SpaceId) -> bool {
        match (space, &self.paper) {
            (SpaceId::Model, None) => true,
            (SpaceId::Paper(a), Some(b)) => a == b,
            _ => false,
        }
    }

    /// The entities it holds, each once, in order.
    pub fn entities(&self) -> Vec<Handle> {
        let mut out: Vec<Handle> = Vec::with_capacity(self.refs.len());
        for r in &self.refs {
            if !out.contains(&r.entity) {
                out.push(r.entity);
            }
        }
        out
    }

    /// Whether it holds the entity.
    pub fn holds(&self, entity: Handle) -> bool {
        self.refs.iter().any(|r| r.entity == entity)
    }

    /// A dimensional constraint's name; None for a geometric one.
    pub fn name(&self) -> Option<&str> {
        self.dimensional.as_ref().map(|d| d.name.as_str())
    }
}

fn space_key(space: &SpaceId) -> Option<String> {
    match space {
        SpaceId::Model => None,
        SpaceId::Paper(key) => Some(key.clone()),
    }
}

// --- Finding constraints and groups -----------------------------------------

/// The constraints of a space, in the store's order (walks the
/// constraints, never the entities).
pub fn of_space<'a>(drafting: &'a Drafting, space: &SpaceId) -> Vec<&'a Constraint> {
    drafting
        .constraints
        .iter()
        .filter(|c| c.is_in(space))
        .map(|c| &**c)
        .collect()
}

/// The constraints that hold an entity of a space: those its
/// [`Entity::constrained_by`] names that do hold it.
pub fn on_entity(drafting: &Drafting, space: &SpaceId, entity: Handle) -> Vec<Handle> {
    let Some(e) = drafting.space(space).and_then(|s| s.get(entity)) else {
        return Vec::new();
    };
    valid_links(&drafting.constraints, e)
}

/// The constraints an entity names that hold it.
fn valid_links(constraints: &Store<Constraint>, e: &Entity) -> Vec<Handle> {
    e.constrained_by
        .iter()
        .copied()
        .filter(|h| constraints.get(*h).is_some_and(|c| c.holds(e.handle)))
        .collect()
}

/// A constraint by its handle or (a dimensional one) its name, in a
/// space.
pub fn find(drafting: &Drafting, space: &SpaceId, text: &str) -> Option<Handle> {
    if let Some(h) = Handle::parse_hex(text)
        && drafting.constraints.get(h).is_some_and(|c| c.is_in(space))
    {
        return Some(h);
    }
    drafting
        .constraints
        .iter()
        .find(|c| c.is_in(space) && c.name() == Some(text.trim()))
        .map(|c| c.handle)
}

/// A group of constraints and the entities they join.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// Its entities, ascending.
    pub entities: Vec<Handle>,
    /// Its constraints, ascending.
    pub constraints: Vec<Handle>,
}

/// The groups of the entities `seeds` of a space: each group the entities
/// joined to a seed through constraints, found from the seeds alone (the
/// entities' links and the constraints' parts). Seeds without constraints
/// are in no group.
pub fn groups_of(drafting: &Drafting, space: &SpaceId, seeds: &[Handle]) -> Vec<Group> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    let mut seen_entities: HashSet<Handle> = HashSet::new();
    let mut out = Vec::new();
    for seed in seeds {
        if seen_entities.contains(seed) {
            continue;
        }
        let mut entities = BTreeSet::new();
        let mut constraints = BTreeSet::new();
        let mut queue = VecDeque::from([*seed]);
        while let Some(h) = queue.pop_front() {
            if !seen_entities.insert(h) {
                continue;
            }
            let Some(e) = store.get(h) else {
                continue;
            };
            let links = valid_links(&drafting.constraints, e);
            if links.is_empty() {
                continue;
            }
            entities.insert(h);
            for c in links {
                if !constraints.insert(c) {
                    continue;
                }
                if let Some(constraint) = drafting.constraints.get(c) {
                    for other in constraint.entities() {
                        if !seen_entities.contains(&other) {
                            queue.push_back(other);
                        }
                    }
                }
            }
        }
        if !constraints.is_empty() {
            out.push(Group {
                entities: entities.into_iter().collect(),
                constraints: constraints.into_iter().collect(),
            });
        }
    }
    out
}

/// Every group of a space (walks the space's constraints).
pub fn all_groups(drafting: &Drafting, space: &SpaceId) -> Vec<Group> {
    let mut seeds: Vec<Handle> = Vec::new();
    let mut seen = HashSet::new();
    for c in of_space(drafting, space) {
        for e in c.entities() {
            if seen.insert(e) {
                seeds.push(e);
            }
        }
    }
    groups_of(drafting, space, &seeds)
}

// --- Solving a group ----------------------------------------------------------

/// How a group stands after a solve, as the sketch says it: its degrees of
/// freedom and its redundant and conflicting constraints.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct GroupStatus {
    pub entities: Vec<Handle>,
    pub constraints: Vec<Handle>,
    /// Degrees of freedom left (0: fully constrained).
    pub dof: usize,
    /// The entities whose every point is determined.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fully_constrained: Vec<Handle>,
    /// Constraints that follow from the others.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub redundant: Vec<Handle>,
    /// Constraints that cannot all hold.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conflicting: Vec<Handle>,
    /// Whether the constraints hold.
    pub solved: bool,
}

/// The entities of a group with their geometry, and the group's
/// constraints, cloned out of the drawing.
fn group_parts(
    drafting: &Drafting,
    space: &SpaceId,
    group: &Group,
) -> (Vec<(Handle, EntityKind)>, Vec<Constraint>) {
    let store = drafting.space(space);
    let entities = group
        .entities
        .iter()
        .filter_map(|h| store.and_then(|s| s.get(*h)).map(|e| (*h, e.kind.clone())))
        .collect();
    let constraints = group
        .constraints
        .iter()
        .filter_map(|h| drafting.constraints.get(*h).map(|c| (**c).clone()))
        .collect();
    (entities, constraints)
}

/// Writes a solved group's geometry into a space: the entities whose
/// geometry changed, their dimensions and hatches made to follow. The
/// handles of the entities changed.
fn write_back(
    drafting: &mut Drafting,
    space: &SpaceId,
    built: &Built,
    entities: &[(Handle, EntityKind)],
) -> Vec<Handle> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    let mut changed: Vec<(Handle, EntityKind)> = Vec::new();
    for (h, _) in entities {
        let Some(e) = store.get(*h) else {
            continue;
        };
        if let Some(kind) = built.read(*h, &e.kind)
            && build::moved(&e.kind, &kind)
        {
            changed.push((*h, kind));
        }
    }
    if changed.is_empty() {
        return Vec::new();
    }
    let handles: Vec<Handle> = changed.iter().map(|(h, _)| *h).collect();
    let mut by_handle: HashMap<Handle, EntityKind> = changed.into_iter().collect();
    if let Some(store) = drafting.space_mut(space) {
        store.modify_many(&handles, |e| {
            if let Some(kind) = by_handle.remove(&e.handle) {
                e.kind = kind;
            }
        });
    }
    crate::dimension::follow::follow_edited(drafting, space, &handles, &[]);
    crate::hatch::follow::follow_edited(drafting, space, &handles, &[]);
    handles
}

/// Solves a group as it is now and analyses it.
fn solve_now(drafting: &Drafting, space: &SpaceId, group: &Group) -> (Option<Built>, GroupStatus) {
    let (entities, constraints) = group_parts(drafting, space, group);
    let mut status = GroupStatus {
        entities: group.entities.clone(),
        constraints: group.constraints.clone(),
        ..GroupStatus::default()
    };
    let refs: Vec<&Constraint> = constraints.iter().collect();
    let Ok(mut built) = Built::new(&entities, &refs) else {
        return (None, status);
    };
    let result = built.system.solve(&SolveOptions::default());
    status.solved = result.status == SolveStatus::Converged;
    built.analyze_into(&mut status, &result);
    (Some(built), status)
}

/// The status of a space's groups: of the groups of `entities` when given,
/// else of every group. The drawing is not changed: each group is solved
/// on its own copy.
pub fn status(
    drafting: &Drafting,
    space: &SpaceId,
    entities: Option<&[Handle]>,
) -> Vec<GroupStatus> {
    let groups = match entities {
        Some(seeds) => groups_of(drafting, space, seeds),
        None => all_groups(drafting, space),
    };
    groups
        .iter()
        .map(|g| solve_now(drafting, space, g).1)
        .collect()
}

/// Solves the groups of `entities` of a space as they are, writing what
/// moved; the groups that do not solve are left as they are. The status
/// of each group.
pub fn solve_groups(
    drafting: &mut Drafting,
    space: &SpaceId,
    entities: &[Handle],
) -> Vec<GroupStatus> {
    let groups = groups_of(drafting, space, entities);
    let mut out = Vec::new();
    for g in &groups {
        let (built, status) = solve_now(drafting, space, g);
        if status.solved
            && let Some(built) = built
        {
            let (entities, _) = group_parts(drafting, space, g);
            write_back(drafting, space, &built, &entities);
        }
        out.push(status);
    }
    out
}

// --- Adding, changing and removing constraints ------------------------------

/// A constraint to add.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewConstraint {
    pub kind: Kind,
    pub refs: Vec<Ref>,
    /// A dimensional constraint's expression; None: its measured value
    /// (the geometry does not move).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    /// A dimensional constraint's name; None: the next free one of its
    /// kind's beginning (`d3`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub form: Form,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Handle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_at: Option<P2>,
}

impl NewConstraint {
    pub fn new(kind: Kind, refs: Vec<Ref>) -> NewConstraint {
        NewConstraint {
            kind,
            refs,
            expression: None,
            name: None,
            form: Form::Dynamic,
            style: None,
            text_at: None,
        }
    }
}

/// Names the constraint among the links of the entities it holds.
fn link(drafting: &mut Drafting, space: &SpaceId, c: &Constraint) {
    let handle = c.handle;
    let entities = c.entities();
    if let Some(store) = drafting.space_mut(space) {
        store.modify_many(&entities, |e| {
            if !e.constrained_by.contains(&handle) {
                e.constrained_by.push(handle);
            }
        });
    }
}

/// Takes the constraints out of the links of the entities they hold.
fn unlink(drafting: &mut Drafting, space: &SpaceId, constraints: &[Constraint]) {
    let mut by_entity: BTreeMap<Handle, Vec<Handle>> = BTreeMap::new();
    for c in constraints {
        for e in c.entities() {
            by_entity.entry(e).or_default().push(c.handle);
        }
    }
    let entities: Vec<Handle> = by_entity.keys().copied().collect();
    let Some(store) = drafting.space_mut(space) else {
        return;
    };
    let present: Vec<Handle> = entities
        .into_iter()
        .filter(|h| store.contains(*h))
        .collect();
    store.modify_many(&present, |e| {
        if let Some(gone) = by_entity.get(&e.handle) {
            e.constrained_by.retain(|h| !gone.contains(h));
        }
    });
}

/// The next free name of a beginning among the drawing's constraints
/// (`d1`, `d2`, …).
pub fn next_name(drafting: &Drafting, prefix: &str) -> String {
    let taken: HashSet<String> = drafting
        .constraints
        .iter()
        .filter_map(|c| c.name().map(str::to_owned))
        .collect();
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|n| !taken.contains(n))
        .unwrap_or_else(|| format!("{prefix}1"))
}

/// Whether a name is free for a dimensional constraint: a valid
/// expression name no other constraint of the drawing has.
fn check_name(drafting: &Drafting, name: &str, own: Option<Handle>) -> Result<(), String> {
    if !mitcad_expr::is_valid_name(name) {
        return Err(format!(
            "“{name}” cannot name a constraint: use letters, digits and underscores, a letter \
             first."
        ));
    }
    if drafting
        .constraints
        .iter()
        .any(|c| Some(c.handle) != own && c.name() == Some(name))
    {
        return Err(format!("Another constraint is named “{name}”."));
    }
    Ok(())
}

/// Checks the parts a constraint is to hold: entities of the space, parts
/// they have, as many as its kind takes.
fn check_refs(
    drafting: &Drafting,
    space: &SpaceId,
    kind: Kind,
    refs: &[Ref],
) -> Result<(), String> {
    let (least, most) = kind.arity();
    if refs.len() < least || refs.len() > most {
        return Err(match (least, most) {
            (1, 1) => format!("{} holds one object.", kind.name()),
            (l, m) if l == m => format!("{} holds {l} objects or points.", kind.name()),
            (l, m) => format!("{} holds {l} to {m} objects or points.", kind.name()),
        });
    }
    let store = drafting
        .space(space)
        .ok_or_else(|| "There is no such space in the drawing.".to_owned())?;
    for r in refs {
        let e = store
            .get(r.entity)
            .ok_or_else(|| "An object the constraint is to hold is not in the space.".to_owned())?;
        if !build::has_part(&e.kind, r.part) {
            return Err(format!(
                "A {} has no such part to constrain.",
                build::kind_words(&e.kind)
            ));
        }
    }
    Ok(())
}

/// What a dimension measures in the geometry as it is now, in the
/// drawing's unit or radians: the value a new dimensional constraint
/// starts with.
pub fn measure(
    drafting: &Drafting,
    space: &SpaceId,
    kind: Kind,
    refs: &[Ref],
) -> Result<f64, String> {
    check_refs(drafting, space, kind, refs)?;
    let store = drafting
        .space(space)
        .ok_or_else(|| "There is no such space in the drawing.".to_owned())?;
    let entities: Vec<(Handle, EntityKind)> = refs
        .iter()
        .map(|r| r.entity)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|h| store.get(h).map(|e| (h, e.kind.clone())))
        .collect();
    let built = Built::new(&entities, &[])?;
    built.measure(kind, refs)
}

/// Adds a constraint to a space and solves its group. Refused in words
/// (nothing changed) when it holds what it cannot, cannot hold with the
/// constraints there are, or follows from them. Its handle.
pub fn add(
    drafting: &mut Drafting,
    space: &SpaceId,
    new: NewConstraint,
    parameters: &dyn Lookup,
) -> Result<Handle, String> {
    check_refs(drafting, space, new.kind, &new.refs)?;
    let mut d = drafting.clone();
    let dimensional = if new.kind.is_dimensional() {
        let name = match &new.name {
            Some(n) => {
                check_name(&d, n.trim(), None)?;
                n.trim().to_owned()
            }
            None => next_name(&d, new.kind.name_prefix()),
        };
        let measured = measure(&d, space, new.kind, &new.refs)?;
        let (expression, value) = match &new.expression {
            Some(text) if !text.trim().is_empty() => {
                let value = expression::evaluate(
                    &d,
                    text,
                    new.kind.is_angle(),
                    parameters,
                    Some(name.as_str()),
                )?;
                (text.trim().to_owned(), value)
            }
            _ => (
                expression::number_text(measured, new.kind.is_angle()),
                measured,
            ),
        };
        check_value(new.kind, value)?;
        Some(Dimensional {
            name,
            expression,
            value,
            form: new.form,
            text_at: new.text_at,
            style: new.style,
        })
    } else {
        None
    };
    let handle = d.next_handle();
    let constraint = Constraint {
        handle,
        paper: space_key(space),
        kind: new.kind,
        refs: new.refs.clone(),
        dimensional,
    };
    // Can its group's entities take it at all?
    {
        let store = d
            .space(space)
            .ok_or("There is no such space in the drawing.")?;
        let entities: Vec<(Handle, EntityKind)> = constraint
            .entities()
            .into_iter()
            .filter_map(|h| store.get(h).map(|e| (h, e.kind.clone())))
            .collect();
        Built::new(&entities, &[&constraint])?;
    }
    link(&mut d, space, &constraint);
    d.constraints.push(constraint);
    let groups = groups_of(&d, space, &[new.refs[0].entity]);
    let Some(group) = groups.first() else {
        return Err("The constraint holds nothing.".to_owned());
    };
    let (entities, constraints) = group_parts(&d, space, group);
    let refs: Vec<&Constraint> = constraints.iter().collect();
    let mut built = Built::new(&entities, &refs)?;
    let result = built.system.solve(&SolveOptions::default());
    let ours = built.solver_ids_of(handle);
    if result.status == SolveStatus::Conflicting
        && result.conflicting().iter().any(|id| ours.contains(id))
    {
        return Err(refusal_conflict(&built, &result.conflicting(), handle));
    }
    if result.status != SolveStatus::Converged {
        return Err(
            "The constraint cannot be met: the objects cannot reach it from where they are."
                .to_owned(),
        );
    }
    if !result.degenerate.is_empty() {
        return Err("The constraint would shrink an object to nothing.".to_owned());
    }
    let analysis = built.system.analyze();
    if analysis
        .redundant
        .iter()
        .any(|dep| ours.contains(&dep.constraint))
    {
        return Err("The constraint is held already by the constraints there are.".to_owned());
    }
    write_back(&mut d, space, &built, &entities);
    *drafting = d;
    Ok(handle)
}

/// The refusal of a constraint that cannot hold with others, counting
/// them.
fn refusal_conflict(
    built: &Built,
    conflicting: &[mitcad_solver::ConstraintId],
    own: Handle,
) -> String {
    let others: BTreeSet<Handle> = conflicting
        .iter()
        .filter_map(|id| built.owner(*id))
        .filter(|h| *h != own)
        .collect();
    match others.len() {
        0 => "The constraint cannot hold on these objects.".to_owned(),
        1 => "The constraint cannot hold with another constraint there.".to_owned(),
        n => format!("The constraint cannot hold with {n} constraints there."),
    }
}

/// Refuses a value a dimension cannot have.
fn check_value(kind: Kind, value: f64) -> Result<(), String> {
    if !value.is_finite() {
        return Err("The value is not a finite number.".to_owned());
    }
    match kind {
        Kind::Radius | Kind::Diameter | Kind::Aligned if value <= 0.0 => {
            Err("The value must be more than zero.".to_owned())
        }
        Kind::HorizontalDistance | Kind::VerticalDistance if value < 0.0 => {
            Err("The value must not be less than zero.".to_owned())
        }
        _ => Ok(()),
    }
}

/// Removes constraints by handle, from the store and from the links of
/// the entities they hold. How many were removed.
pub fn remove(drafting: &mut Drafting, handles: &[Handle]) -> usize {
    let removed: Vec<Constraint> = drafting
        .constraints
        .remove_many(handles)
        .into_iter()
        .map(|c| (*c).clone())
        .collect();
    let mut by_space: BTreeMap<SpaceId, Vec<Constraint>> = BTreeMap::new();
    for c in &removed {
        by_space.entry(c.space()).or_default().push(c.clone());
    }
    for (space, list) in by_space {
        unlink(drafting, &space, &list);
    }
    removed.len()
}

/// Removes every constraint that holds one of the entities of a space.
/// How many were removed.
pub fn remove_on(drafting: &mut Drafting, space: &SpaceId, entities: &[Handle]) -> usize {
    let mut handles: BTreeSet<Handle> = BTreeSet::new();
    for h in entities {
        handles.extend(on_entity(drafting, space, *h));
    }
    let handles: Vec<Handle> = handles.into_iter().collect();
    remove(drafting, &handles)
}

/// Sets a dimensional constraint's expression and solves its group with
/// the new value. Refused in words (nothing changed) when the expression
/// does not give a value or the geometry cannot reach it.
pub fn set_expression(
    drafting: &mut Drafting,
    handle: Handle,
    text: &str,
    parameters: &dyn Lookup,
) -> Result<(), String> {
    let c = drafting
        .constraints
        .get(handle)
        .map(|c| (**c).clone())
        .ok_or("There is no such constraint.")?;
    let Some(dim) = &c.dimensional else {
        return Err("A geometric constraint has no value.".to_owned());
    };
    let value = expression::evaluate(
        drafting,
        text,
        c.kind.is_angle(),
        parameters,
        Some(dim.name.as_str()),
    )?;
    check_value(c.kind, value)?;
    let mut d = drafting.clone();
    d.constraints.modify(handle, |c| {
        if let Some(dim) = c.dimensional.as_mut() {
            dim.expression = text.trim().to_owned();
            dim.value = value;
        }
    });
    // The constraints whose expressions use its name follow it.
    expression::refresh(&mut d, parameters);
    let space = c.space();
    let seeds = c.entities();
    for g in groups_of(&d, &space, &seeds) {
        let (built, status) = solve_now(&d, &space, &g);
        if !status.solved {
            return Err(
                "The objects cannot reach the value with the other constraints.".to_owned(),
            );
        }
        if let Some(built) = built {
            let (entities, _) = group_parts(&d, &space, &g);
            write_back(&mut d, &space, &built, &entities);
        }
    }
    *drafting = d;
    Ok(())
}

/// Renames a dimensional constraint; the expressions that use its name
/// follow.
pub fn rename(drafting: &mut Drafting, handle: Handle, name: &str) -> Result<(), String> {
    let name = name.trim();
    let old = drafting
        .constraints
        .get(handle)
        .and_then(|c| c.name().map(str::to_owned))
        .ok_or("Only a dimensional constraint has a name.")?;
    if old == name {
        return Ok(());
    }
    check_name(drafting, name, Some(handle))?;
    drafting.constraints.modify(handle, |c| {
        if let Some(dim) = c.dimensional.as_mut() {
            dim.name = name.to_owned();
        }
    });
    expression::rename_in(drafting, &old, name);
    Ok(())
}

/// Sets how a dimensional constraint is shown, an annotational one's
/// dimension style and where its label is.
pub fn set_form(
    drafting: &mut Drafting,
    handle: Handle,
    form: Form,
    style: Option<Handle>,
    text_at: Option<P2>,
) -> Result<(), String> {
    if drafting
        .constraints
        .get(handle)
        .is_none_or(|c| c.dimensional.is_none())
    {
        return Err("Only a dimensional constraint is shown with a value.".to_owned());
    }
    if let Some(s) = style
        && drafting.tables.dim_styles.get(s).is_none()
    {
        return Err("There is no such dimension style.".to_owned());
    }
    drafting.constraints.modify(handle, |c| {
        if let Some(dim) = c.dimensional.as_mut() {
            dim.form = form;
            if style.is_some() {
                dim.style = style;
            }
            if text_at.is_some() {
                dim.text_at = text_at;
            }
        }
    });
    Ok(())
}

/// Converts an associative dimension (mitcad#4745) into an annotational
/// dimensional constraint of its value, its style and its text's place;
/// the dimension goes. Refused in words when it is not tied to the
/// objects it measures in a way a constraint can hold.
pub fn from_dimension(
    drafting: &mut Drafting,
    space: &SpaceId,
    dimension: Handle,
    parameters: &dyn Lookup,
) -> Result<Handle, String> {
    let e = drafting
        .space(space)
        .and_then(|s| s.get(dimension))
        .ok_or("There is no such dimension in the space.")?;
    let EntityKind::Dimension(dim) = &e.kind else {
        return Err("Only a dimension converts into a dimensional constraint.".to_owned());
    };
    let (kind, refs) = build::dimension_refs(dim).ok_or(
        "Only a dimension tied to the objects it measures converts into a dimensional \
         constraint.",
    )?;
    let mut new = NewConstraint::new(kind, refs);
    new.form = Form::Annotational;
    new.style = Some(dim.style);
    new.text_at = Some(dim.text_at);
    let mut d = drafting.clone();
    if let Some(store) = d.space_mut(space) {
        store.remove(dimension);
    }
    // The entities it was tied to no longer name it among their reactors.
    let tied: Vec<Handle> = dim.links.iter().map(|l| l.entity).collect();
    if let Some(store) = d.space_mut(space) {
        store.modify_many(&tied, |e| {
            e.common.attached.reactors.retain(|r| *r != dimension);
        });
    }
    let handle = add(&mut d, space, new, parameters)?;
    *drafting = d;
    Ok(handle)
}

// --- Following edits ----------------------------------------------------------

/// What an edit makes of the constraints of a drawing ([`follow`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Followed {
    /// The constraints to remove: they held entities the edit removed, or
    /// parts those entities no longer have.
    pub removed: Vec<Handle>,
    /// The entities their groups' solves moved, each with its space.
    pub updates: Vec<(SpaceId, Entity)>,
    /// How many groups of the entities the edit changed could not follow
    /// it: they are left as the edit made them, their constraints not
    /// holding.
    pub unsolved: usize,
}

impl Followed {
    /// Whether it changes nothing in the drawing (a group that could not
    /// follow changes nothing either).
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.updates.is_empty()
    }
}

/// The handles of the entities in the chunks an edit changed whose
/// geometry it changed (`edited`) or that it removed (`gone`), with the
/// constraints the old ones named.
fn changed_entities(
    old: &Store<Entity>,
    new: &Store<Entity>,
) -> (Vec<Handle>, Vec<(Handle, Vec<Handle>)>) {
    let old_tokens: HashSet<ChunkToken> = old.chunk_tokens().into_iter().collect();
    let new_tokens: HashSet<ChunkToken> = new.chunk_tokens().into_iter().collect();
    let mut edited = Vec::new();
    for chunk in new.chunks() {
        if old_tokens.contains(&chunk.token()) {
            continue;
        }
        for e in chunk.items() {
            if let Some(b) = old.get(e.handle)
                && !Arc::ptr_eq(b, e)
                && b.kind != e.kind
                && (!b.constrained_by.is_empty() || !e.constrained_by.is_empty())
            {
                edited.push(e.handle);
            }
        }
    }
    let mut gone = Vec::new();
    for chunk in old.chunks() {
        if new_tokens.contains(&chunk.token()) {
            continue;
        }
        for b in chunk.items() {
            if !b.constrained_by.is_empty() && !new.contains(b.handle) {
                gone.push((b.handle, b.constrained_by.clone()));
            }
        }
    }
    (edited, gone)
}

/// The spaces of a drawing an edit changed, with their stores before and
/// after it.
fn changed_spaces<'a>(
    before: &'a Drafting,
    after: &'a Drafting,
) -> Vec<(SpaceId, &'a Store<Entity>, &'a Store<Entity>)> {
    let mut spaces = vec![SpaceId::Model];
    spaces.extend(after.papers.keys().map(|k| SpaceId::Paper(k.clone())));
    spaces
        .into_iter()
        .filter_map(|space| {
            let old = before.space(&space)?;
            let new = after.space(&space)?;
            (!old.same_as(new)).then_some((space, old, new))
        })
        .collect()
}

/// The constraints of `after` an edit from `before` leaves without what
/// they hold: on the entities it removed, or on parts those it changed no
/// longer have (a polyline's vertex taken away). Looks only into the
/// chunks the edit changed; nothing when the drawing has no constraints.
pub fn removed_by(before: &Drafting, after: &Drafting) -> Vec<Handle> {
    let mut removed: BTreeSet<Handle> = BTreeSet::new();
    if after.constraints.is_empty() {
        return Vec::new();
    }
    for (_, old, new) in changed_spaces(before, after) {
        let (edited, gone) = changed_entities(old, new);
        for (h, links) in &gone {
            for c in links {
                if after.constraints.get(*c).is_some_and(|c| c.holds(*h)) {
                    removed.insert(*c);
                }
            }
        }
        for h in &edited {
            let Some(e) = new.get(*h) else {
                continue;
            };
            for c in valid_links(&after.constraints, e) {
                let lost = after.constraints.get(c).is_some_and(|c| {
                    c.refs
                        .iter()
                        .any(|r| r.entity == *h && !build::has_part(&e.kind, r.part))
                });
                if lost {
                    removed.insert(c);
                }
            }
        }
    }
    removed.into_iter().collect()
}

/// What an edit from `before` to `after` makes of the constraints: those
/// on the entities it removed (or on parts they lost) go
/// ([`removed_by`]), and the groups of the entities whose geometry it
/// changed are solved again from `before`, those entities dragged to
/// where `after` has them, so that the entities joined to them follow (a
/// fixed one stays). Looks only into the chunks the edit changed and
/// solves only the groups of the entities it changed; nothing when the
/// drawing has no constraints.
pub fn follow(before: &Drafting, after: &Drafting) -> Followed {
    let mut out = Followed::default();
    if after.constraints.is_empty() {
        return out;
    }
    out.removed = removed_by(before, after);
    // The groups without the constraints that go.
    let trimmed: Option<Drafting> = (!out.removed.is_empty()).then(|| {
        let mut d = after.clone();
        remove(&mut d, &out.removed);
        d
    });
    let view: &Drafting = trimmed.as_ref().unwrap_or(after);
    for (space, old, new) in changed_spaces(before, after) {
        let (edited, _) = changed_entities(old, new);
        if edited.is_empty() {
            continue;
        }
        let edited_set: HashSet<Handle> = edited.iter().copied().collect();
        let Some(store_after) = view.space(&space) else {
            continue;
        };
        let options = SolveOptions::default();
        for group in groups_of(view, &space, &edited) {
            let constraints: Vec<Constraint> = group
                .constraints
                .iter()
                .filter_map(|c| view.constraints.get(*c).map(|c| (**c).clone()))
                .collect();
            let refs: Vec<&Constraint> = constraints.iter().collect();
            if holds_already(old, store_after, &group, &refs, &options) {
                continue;
            }
            let mut entities: Vec<(Handle, EntityKind)> = Vec::new();
            let mut goals_of: Vec<(Handle, EntityKind)> = Vec::new();
            for h in &group.entities {
                let Some(now) = store_after.get(*h) else {
                    continue;
                };
                match old.get(*h).map(|b| &b.kind) {
                    Some(was) if build::same_shape(was, &now.kind) => {
                        entities.push((*h, was.clone()));
                        if edited_set.contains(h) {
                            goals_of.push((*h, now.kind.clone()));
                        }
                    }
                    _ => entities.push((*h, now.kind.clone())),
                }
            }
            let Ok(mut built) = Built::new(&entities, &refs) else {
                out.unsolved += 1;
                continue;
            };
            built.system.solve(&options);
            let goals = built.goals(&goals_of);
            built.system.drag(&goals, &options);
            let result = built.system.solve(&options);
            if result.status != SolveStatus::Converged {
                out.unsolved += 1;
                continue;
            }
            for (h, _) in &entities {
                let Some(now) = store_after.get(*h) else {
                    continue;
                };
                if let Some(kind) = built.read(*h, &now.kind)
                    && build::moved(&now.kind, &kind)
                {
                    let mut e = (**now).clone();
                    e.kind = kind;
                    out.updates.push((space.clone(), e));
                }
            }
        }
    }
    out
}

/// Whether a group's constraints hold on its geometry as it is (an edit
/// that kept them, or one already followed): no fixed entity of it was
/// moved and a solve from it moves nothing.
fn holds_already(
    old: &Store<Entity>,
    store: &Store<Entity>,
    group: &Group,
    constraints: &[&Constraint],
    options: &SolveOptions,
) -> bool {
    // A fix holds an entity where it was, which the geometry after the
    // edit no longer tells.
    let fixed_moved = constraints
        .iter()
        .filter(|c| c.kind == Kind::Fix)
        .flat_map(|c| c.refs.iter())
        .any(|r| match (old.get(r.entity), store.get(r.entity)) {
            (Some(a), Some(b)) => a.kind != b.kind,
            _ => false,
        });
    if fixed_moved {
        return false;
    }
    let entities: Vec<(Handle, EntityKind)> = group
        .entities
        .iter()
        .filter_map(|h| store.get(*h).map(|e| (*h, e.kind.clone())))
        .collect();
    let Ok(mut built) = Built::new(&entities, constraints) else {
        return false;
    };
    if built.system.solve(options).status != SolveStatus::Converged {
        return false;
    }
    entities.iter().all(|(h, kind)| {
        built
            .read(*h, kind)
            .is_none_or(|solved| !build::moved(kind, &solved))
    })
}

/// Puts what [`follow`] gave into the drawing: the constraints removed,
/// the moved entities written, their dimensions and hatches made to
/// follow. How many constraints were removed.
pub fn apply(drafting: &mut Drafting, followed: Followed) -> usize {
    let removed = remove(drafting, &followed.removed);
    let mut by_space: BTreeMap<SpaceId, Vec<Entity>> = BTreeMap::new();
    for (space, mut e) in followed.updates {
        // The links as the drawing has them now.
        if let Some(now) = drafting.space(&space).and_then(|s| s.get(e.handle)) {
            e.constrained_by = now.constrained_by.clone();
            by_space.entry(space).or_default().push(e);
        }
    }
    for (space, entities) in by_space {
        let handles: Vec<Handle> = entities.iter().map(|e| e.handle).collect();
        if let Some(store) = drafting.space_mut(&space) {
            for e in entities {
                store.replace(e);
            }
        }
        crate::dimension::follow::follow_edited(drafting, &space, &handles, &[]);
        crate::hatch::follow::follow_edited(drafting, &space, &handles, &[]);
    }
    removed
}

/// [`follow`] and [`apply`]: the constraints kept through an edit from
/// `before` to `drafting`. How many constraints the edit removed.
pub fn keep(before: &Drafting, drafting: &mut Drafting) -> usize {
    keep_counted(before, drafting).removed
}

/// What keeping the constraints through an edit counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// The constraints the edit removed with what they held.
    pub removed: usize,
    /// The groups that could not follow the edit ([`Followed::unsolved`]).
    pub unsolved: usize,
}

/// [`keep`], counting the groups that could not follow too.
pub fn keep_counted(before: &Drafting, drafting: &mut Drafting) -> Kept {
    if drafting.constraints.is_empty() {
        return Kept::default();
    }
    let followed = follow(before, drafting);
    let unsolved = followed.unsolved;
    if followed.is_empty() {
        return Kept {
            removed: 0,
            unsolved,
        };
    }
    Kept {
        removed: apply(drafting, followed),
        unsolved,
    }
}

/// The message of an edit some groups of constraints could not follow;
/// None when every one followed.
pub fn unsolved_message(groups: usize) -> Option<String> {
    match groups {
        0 => None,
        1 => Some(
            "The constrained objects joined to what changed cannot follow the edit: their \
             constraints are marked as conflicting."
                .to_owned(),
        ),
        n => Some(format!(
            "{n} groups of constrained objects cannot follow the edit: their constraints are \
             marked as conflicting."
        )),
    }
}

/// The message of an edit that removed constraints with what they held;
/// None when it removed none.
pub fn removed_message(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 constraint was removed with what it held.".to_owned()),
        n => Some(format!("{n} constraints were removed with what they held.")),
    }
}

// --- The design's parameters --------------------------------------------------

/// The drawing with its dimensional constraints' expressions worked out
/// again with the design's parameters as they are now and the groups whose
/// values changed solved again; None when no value changed. A group that
/// cannot reach its new values is left as it was (its constraints show
/// the conflict).
pub fn follow_parameters(drafting: &Drafting, parameters: &dyn Lookup) -> Option<Drafting> {
    if drafting.constraints.is_empty() {
        return None;
    }
    let mut d = drafting.clone();
    let changed = expression::refresh(&mut d, parameters);
    if changed.is_empty() {
        return None;
    }
    let mut by_space: BTreeMap<SpaceId, Vec<Handle>> = BTreeMap::new();
    for h in &changed {
        if let Some(c) = d.constraints.get(*h) {
            by_space.entry(c.space()).or_default().extend(c.entities());
        }
    }
    for (space, seeds) in by_space {
        solve_groups(&mut d, &space, &seeds);
    }
    Some(d)
}

/// Whether a dimensional constraint's expression looks a value up in a
/// table of the design that `table` picks by its name (mitcad#6715): such
/// a drawing follows an edit of the table ([`follow_parameters`]).
pub fn reads_table(drafting: &Drafting, table: &dyn Fn(&str) -> bool) -> bool {
    drafting.constraints.iter().any(|c| {
        c.dimensional
            .as_ref()
            .is_some_and(|d| expression::reads_table(&d.expression, table))
    })
}

/// A design parameter renamed: the dimensional constraints' expressions
/// that use it follow. Whether any changed.
pub fn rename_parameter(drafting: &mut Drafting, old: &str, new: &str) -> bool {
    // A constraint of that name is what the drawing's expressions mean by
    // it.
    if drafting.constraints.iter().any(|c| c.name() == Some(old)) {
        return false;
    }
    let uses = drafting.constraints.iter().any(|c| {
        c.dimensional
            .as_ref()
            .is_some_and(|d| expression::uses(&d.expression, old))
    });
    if !uses {
        return false;
    }
    expression::rename_in(drafting, old, new);
    true
}

/// Whether a dimensional constraint's expression reads the design's
/// parameter `name` (mitcad#6738). A constraint of that name is what the
/// drawing's expressions mean by it: then none does.
pub fn uses_parameter(drafting: &Drafting, name: &str) -> bool {
    let named = drafting.constraints.iter().any(|c| {
        c.dimensional.as_ref().is_some_and(|d| {
            // Only a text with the name in it is read token by token.
            d.expression.contains(name) && expression::uses(&d.expression, name)
        })
    });
    named && !drafting.constraints.iter().any(|c| c.name() == Some(name))
}

/// Whether a dimensional constraint's expression looks a value up in the
/// design's table `table`, in its column `column` when given (mitcad#6720).
/// A constraint named as the table hides nothing: a column is always the
/// design's.
pub fn looks_up(drafting: &Drafting, table: &str, column: Option<&str>) -> bool {
    drafting.constraints.iter().any(|c| {
        c.dimensional
            .as_ref()
            .is_some_and(|d| expression::looks_up(&d.expression, table, column))
    })
}

/// A table of the design (`column` None) or one of its columns renamed: the
/// dimensional constraints' expressions that read it follow (mitcad#6720).
/// Whether any changed.
pub fn rename_table(drafting: &mut Drafting, table: &str, column: Option<&str>, new: &str) -> bool {
    expression::rename_table_in(drafting, table, column, new)
}

#[cfg(test)]
mod tests;
