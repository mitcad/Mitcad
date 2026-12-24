// SPDX-License-Identifier: MIT
//! What a view draws of a space's constraints (mitcad#4753): the marks a
//! window shows, for the drafting view's answer ([`marks`]), and the
//! annotational dimensional constraints drawn as dimensions
//! ([`annotational`]), which the renderer draws and plots.
//!
//! - **Geometric constraint symbols:** each geometric constraint once
//!   beside each object (or point) it holds ([`SymbolMark`]): its kind, the
//!   point of the object it is drawn by, and whether it is conflicting or
//!   redundant. The view draws them at a fixed size on the screen as the
//!   sketch draws its own, a row per point, and never plots them.
//! - **Dynamic dimensional constraints** ([`DynamicMark`]): what each
//!   measures ([`MarkShape`]: two points along a direction, an angle about
//!   a center, a circle's radius or diameter) and its label, *name =
//!   expression*; the view draws them at a fixed size on the screen and
//!   never plots them.
//! - **Status as in the sketch:** the outlines of the fully constrained
//!   entities, which the view draws in the sketch's fully constrained
//!   color; a group whose constraints do not hold on its geometry as drawn
//!   (an edit or a parameter change it could not follow, a group that does
//!   not solve) has every one of its constraints marked conflicting.
//! - **Show and hide** ([`ConstraintDisplay`], the drawing's own setting,
//!   saved with it): Constraint Bar hides or shows every symbol, Dynamic
//!   Constraint Display every dynamic constraint; the status stays.
//!
//! Only the groups with an object in the window are looked into, found
//! through a spatial index of the constrained entities, each solved on its
//! own copy the first time a view looks into it: the drawing is not
//! changed. How each group stands is kept between views and worked out
//! again only when the group, or an entity it holds, changes
//! ([`super::standing`], mitcad#5132): a view of an unchanged drawing
//! solves nothing.

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use super::build::{self, bulge_center, part_circle, part_line, part_position};
use super::standing::KeptGroup;
use super::{Constraint, Form, Group, Kind, Part, Ref};
use crate::dimension::make;
use crate::entity::{Common, Entity, EntityKind, is_true, yes};
use crate::handle::Handle;
use crate::rect::{Extent, Rect};
use crate::space::{Drafting, SpaceId};
use crate::store::{Store, StoreItem};

// --- Showing and hiding -------------------------------------------------------

/// Which constraint marks a drawing shows (its own setting, not DXF's):
/// Constraint Bar's Show all and Hide all, Dynamic Constraint Display's
/// Show and Hide. Both shown in a new drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstraintDisplay {
    /// The geometric constraints' symbols.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub symbols: bool,
    /// The dynamic dimensional constraints.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub dynamic: bool,
}

impl Default for ConstraintDisplay {
    fn default() -> Self {
        ConstraintDisplay {
            symbols: true,
            dynamic: true,
        }
    }
}

impl ConstraintDisplay {
    pub fn is_default(&self) -> bool {
        *self == ConstraintDisplay::default()
    }
}

// --- The marks ----------------------------------------------------------------

/// How a constraint stands, when not well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkState {
    /// It cannot hold with the others, or its group does not hold on its
    /// geometry as drawn.
    Conflicting,
    /// It follows from the others.
    Redundant,
}

/// A geometric constraint's symbol beside one object it holds.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SymbolMark {
    pub constraint: Handle,
    pub kind: Kind,
    /// The object it is drawn beside.
    pub entity: Handle,
    /// The point of the object it is drawn by: the point it holds, or a
    /// curve's middle.
    pub at: P2,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<MarkState>,
}

/// What a dimensional constraint measures, as a view draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MarkShape {
    /// The distance from `a` to `b` along the direction `angle` (radians).
    Linear { a: P2, b: P2, angle: f64 },
    /// An angle about `center` from the direction `start` turning by
    /// `sweep` (radians, counter-clockwise when positive); `reach` how far
    /// from the center the objects measured lie.
    Angular {
        center: P2,
        start: f64,
        sweep: f64,
        reach: f64,
    },
    /// A circle's or an arc's radius or diameter.
    Round {
        center: P2,
        radius: f64,
        diameter: bool,
    },
}

/// A dynamic dimensional constraint.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DynamicMark {
    pub constraint: Handle,
    pub kind: Kind,
    pub name: String,
    pub expression: String,
    /// Its label: *name=expression* (`d1=25`, `ang1=30°`, `d2=W/2`).
    pub text: String,
    pub shape: MarkShape,
    /// Where its label was moved to; None at its own place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_at: Option<P2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<MarkState>,
}

/// What a view of a window draws of a space's constraints.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Marks {
    /// Whether the symbols are shown (Constraint Bar).
    pub symbols_shown: bool,
    /// Whether the dynamic dimensional constraints are shown (Dynamic
    /// Constraint Display).
    pub dynamic_shown: bool,
    /// The symbols (none while hidden).
    pub symbols: Vec<SymbolMark>,
    /// The dynamic dimensional constraints (none while hidden).
    pub dynamic: Vec<DynamicMark>,
    /// The fully constrained entities' outlines: open polylines of flat
    /// points (`x0, y0, x1, y1, …`), a closed one repeating its first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fully_constrained: Vec<Vec<f64>>,
    /// The groups with an object in the window.
    pub groups: usize,
    /// Of them, those whose constraints do not hold on the geometry as
    /// drawn.
    pub unmet: usize,
    /// The fully constrained entities in the window.
    pub fully: usize,
    /// The annotational dimensional constraints' labels in the window
    /// (mitcad#5926): not drawn as marks (the renderer draws them as
    /// dimensions), where a view picks one and edits its value.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<LabelMark>,
}

/// Where an annotational dimensional constraint's label is (mitcad#5926).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LabelMark {
    pub constraint: Handle,
    pub kind: Kind,
    pub name: String,
    pub expression: String,
    /// The middle of its label as drawn, in the space's coordinates.
    pub at: P2,
}

// --- Geometry ---------------------------------------------------------------------

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

fn norm(a: P2) -> f64 {
    a[0].hypot(a[1])
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn mid(a: P2, b: P2) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn polar(center: P2, radius: f64, angle: f64) -> P2 {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

fn angle_of(v: P2) -> f64 {
    v[1].atan2(v[0])
}

fn turned(v: P2, angle: f64) -> P2 {
    let (s, c) = angle.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// An arc's sweep counter-clockwise from its start angle to its end
/// angle, a whole turn for equal ones.
fn arc_sweep(start: f64, end: f64) -> f64 {
    let s = (end - start).rem_euclid(TAU);
    if s == 0.0 { TAU } else { s }
}

/// A point of an ellipse at parameter `t`.
fn ellipse_at(center: P2, major: P2, ratio: f64, t: f64) -> P2 {
    let minor = [-major[1] * ratio, major[0] * ratio];
    add(center, add(scale(major, t.cos()), scale(minor, t.sin())))
}

/// The middle of a polyline's segment from `p` to `q` (an arc's middle
/// for a bulged one).
fn segment_middle(p: P2, q: P2, bulge: f64) -> P2 {
    if bulge == 0.0 {
        return mid(p, q);
    }
    let c = bulge_center(p, q, bulge);
    add(c, turned(sub(p, c), 2.0 * bulge.atan()))
}

/// The point of an object a constraint's symbol is drawn by: the point it
/// holds, or a curve's middle.
pub fn anchor(kind: &EntityKind, part: Part) -> Option<P2> {
    if let Some(at) = part_position(kind, part) {
        return Some(at);
    }
    match (kind, part) {
        (EntityKind::Line(l), Part::Whole) => Some(mid(l.start, l.end)),
        (EntityKind::Arc(_), Part::Whole) => part_position(kind, Part::Middle),
        (EntityKind::Circle(c), Part::Whole) => Some(polar(c.center, c.radius, FRAC_PI_4)),
        (EntityKind::Ellipse(e), Part::Whole) => {
            let sweep = arc_sweep(e.start, e.end);
            let t = if sweep >= TAU {
                FRAC_PI_4
            } else {
                e.start + sweep / 2.0
            };
            Some(ellipse_at(e.center, e.major_axis, e.ratio, t))
        }
        (EntityKind::Polyline(p), Part::Whole) => p.vertices.first().map(|v| v.at),
        (EntityKind::Polyline(p), Part::Segment(i)) => {
            let i = i as usize;
            let n = p.vertices.len();
            let v = p.vertices.get(i)?;
            Some(segment_middle(v.at, p.vertices[(i + 1) % n].at, v.bulge))
        }
        _ => None,
    }
}

/// The outline of an entity a constraint can hold, as open polylines of
/// flat points, its curves within `tolerance`.
pub fn outline(kind: &EntityKind, tolerance: f64) -> Vec<Vec<f64>> {
    let tolerance = if tolerance.is_finite() && tolerance > 0.0 {
        tolerance
    } else {
        1e-3
    };
    let steps = |radius: f64, sweep: f64| -> usize {
        let r = radius.abs().max(tolerance);
        let step = 2.0 * (1.0 - (tolerance / r).min(1.0)).acos();
        let n = if step > 0.0 {
            (sweep.abs() / step).ceil()
        } else {
            4.0
        };
        (n as usize).clamp(4, 512)
    };
    let flat = |points: &[P2]| -> Vec<f64> { points.iter().flat_map(|p| [p[0], p[1]]).collect() };
    let arc = |c: P2, r: f64, start: f64, sweep: f64| -> Vec<P2> {
        let n = steps(r, sweep);
        (0..=n)
            .map(|k| polar(c, r, start + sweep * k as f64 / n as f64))
            .collect()
    };
    match kind {
        EntityKind::Line(l) => vec![flat(&[l.start, l.end])],
        EntityKind::Circle(c) => vec![flat(&arc(c.center, c.radius, 0.0, TAU))],
        EntityKind::Arc(a) => vec![flat(&arc(
            a.center,
            a.radius,
            a.start_angle,
            arc_sweep(a.start_angle, a.end_angle),
        ))],
        EntityKind::Ellipse(e) => {
            let sweep = arc_sweep(e.start, e.end);
            let n = steps(norm(e.major_axis), sweep);
            let points: Vec<P2> = (0..=n)
                .map(|k| {
                    ellipse_at(
                        e.center,
                        e.major_axis,
                        e.ratio,
                        e.start + sweep * k as f64 / n as f64,
                    )
                })
                .collect();
            vec![flat(&points)]
        }
        EntityKind::Polyline(p) => {
            let n = p.vertices.len();
            if n < 2 {
                return Vec::new();
            }
            let count = if p.closed { n } else { n - 1 };
            let mut points: Vec<P2> = vec![p.vertices[0].at];
            for i in 0..count {
                let v = &p.vertices[i];
                let q = p.vertices[(i + 1) % n].at;
                if v.bulge == 0.0 {
                    points.push(q);
                } else {
                    let c = bulge_center(v.at, q, v.bulge);
                    let r = norm(sub(v.at, c));
                    let sweep = 4.0 * v.bulge.atan();
                    points.extend(arc(c, r, angle_of(sub(v.at, c)), sweep).into_iter().skip(1));
                }
            }
            vec![flat(&points)]
        }
        // A point: a small cross, so that its status shows.
        EntityKind::Point(p) => {
            let d = 3.0 * tolerance;
            vec![
                flat(&[[p.at[0] - d, p.at[1]], [p.at[0] + d, p.at[1]]]),
                flat(&[[p.at[0], p.at[1] - d], [p.at[0], p.at[1] + d]]),
            ]
        }
        _ => Vec::new(),
    }
}

/// What a dimensional constraint of this kind on these parts measures, as
/// a view draws it; None when its objects no longer give it.
pub fn shape(
    kind_of: &dyn Fn(Handle) -> Option<EntityKind>,
    kind: Kind,
    refs: &[Ref],
) -> Option<MarkShape> {
    let position = |r: &Ref| kind_of(r.entity).and_then(|k| part_position(&k, r.part));
    let line = |r: &Ref| kind_of(r.entity).and_then(|k| part_line(&k, r.part));
    let circle = |r: &Ref| kind_of(r.entity).and_then(|k| part_circle(&k, r.part));
    let foot = |p: P2, (a, b): (P2, P2)| -> P2 {
        let d = sub(b, a);
        let l = dot(d, d);
        if l == 0.0 {
            a
        } else {
            add(a, scale(d, dot(sub(p, a), d) / l))
        }
    };
    let along = |a: P2, b: P2| -> MarkShape {
        let d = sub(b, a);
        let angle = if norm(d) > 0.0 { angle_of(d) } else { 0.0 };
        MarkShape::Linear { a, b, angle }
    };
    match (kind, refs) {
        (Kind::Aligned, [a]) => line(a).map(|(p, q)| along(p, q)),
        (Kind::Aligned, [a, b]) => match (position(a), position(b)) {
            (Some(p), Some(q)) => Some(along(p, q)),
            (Some(p), None) => line(b).map(|l| along(p, foot(p, l))),
            (None, Some(q)) => line(a).map(|l| along(foot(q, l), q)),
            (None, None) => {
                let (la, lb) = (line(a)?, line(b)?);
                let m = mid(lb.0, lb.1);
                Some(along(foot(m, la), m))
            }
        },
        (Kind::HorizontalDistance | Kind::VerticalDistance, refs) => {
            let (a, b) = match refs {
                [r] => line(r)?,
                [r, s] => (position(r)?, position(s)?),
                _ => return None,
            };
            let angle = if kind == Kind::HorizontalDistance {
                0.0
            } else {
                FRAC_PI_2
            };
            Some(MarkShape::Linear { a, b, angle })
        }
        (Kind::Angular, [a]) => {
            let k = kind_of(a.entity)?;
            match (&k, a.part) {
                (EntityKind::Arc(arc), Part::Whole) => Some(MarkShape::Angular {
                    center: arc.center,
                    start: arc.start_angle,
                    sweep: arc_sweep(arc.start_angle, arc.end_angle),
                    reach: arc.radius,
                }),
                (EntityKind::Polyline(p), Part::Segment(i)) => {
                    let i = i as usize;
                    let n = p.vertices.len();
                    let v = p.vertices.get(i)?;
                    if v.bulge == 0.0 {
                        return None;
                    }
                    let q = p.vertices[(i + 1) % n].at;
                    let c = bulge_center(v.at, q, v.bulge);
                    Some(MarkShape::Angular {
                        center: c,
                        start: angle_of(sub(v.at, c)),
                        sweep: 4.0 * v.bulge.atan(),
                        reach: norm(sub(v.at, c)),
                    })
                }
                _ => None,
            }
        }
        (Kind::Angular, [a, b]) => {
            let ((p, q), (r, s)) = (line(a)?, line(b)?);
            let (u, v) = (sub(q, p), sub(s, r));
            if norm(u) == 0.0 || norm(v) == 0.0 {
                return None;
            }
            let sweep = cross(u, v).atan2(dot(u, v));
            let denominator = cross(u, v);
            let center = if denominator.abs() > 1e-12 * norm(u) * norm(v) {
                // p + t u = r + w v.
                let t = cross(sub(r, p), v) / denominator;
                add(p, scale(u, t))
            } else {
                mid(mid(p, q), mid(r, s))
            };
            let reach = norm(sub(mid(p, q), center))
                .min(norm(sub(mid(r, s), center)))
                .max(norm(u).min(norm(v)) / 4.0);
            Some(MarkShape::Angular {
                center,
                start: angle_of(u),
                sweep,
                reach,
            })
        }
        (Kind::Radius | Kind::Diameter, [a]) => {
            circle(a).map(|(center, radius, _)| MarkShape::Round {
                center,
                radius,
                diameter: kind == Kind::Diameter,
            })
        }
        _ => None,
    }
}

/// A dimensional constraint's label: *name=expression*, a plain angle
/// with its degree sign.
pub fn label(c: &Constraint) -> Option<String> {
    let d = c.dimensional.as_ref()?;
    let plain = d.expression.trim().parse::<f64>().is_ok();
    Some(if plain && c.kind.is_angle() {
        format!("{}={}\u{b0}", d.name, d.expression.trim())
    } else {
        format!("{}={}", d.name, d.expression.trim())
    })
}

// --- How the groups stand -----------------------------------------------------------

/// A group's status, and whether its constraints hold on its geometry as
/// drawn (it solves, and a solve from it moves nothing).
pub(crate) fn holds_as_drawn(
    drafting: &Drafting,
    space: &SpaceId,
    group: &Group,
) -> (super::GroupStatus, bool) {
    let (built, status) = super::solve_now(drafting, space, group);
    let Some(store) = drafting.space(space) else {
        return (status, false);
    };
    let holds = status.solved
        && built.as_ref().is_some_and(|b| {
            group.entities.iter().all(|h| {
                store.get(*h).is_none_or(|e| {
                    b.read(*h, &e.kind)
                        .is_none_or(|solved| !build::moved_beyond(&e.kind, &solved, 1e-7))
                })
            })
        });
    (status, holds)
}

/// Whether an entity's extent reaches into the window.
fn in_window(e: &Entity, window: &Rect) -> bool {
    match e.extent() {
        Extent::Rect(r) => r.intersects(window),
        Extent::Unbounded => true,
        Extent::Empty => false,
    }
}

/// An entity a kept group's constraint holds: the group's own, else the
/// space's.
fn entity_in<'a>(kept: &'a KeptGroup, store: &'a Store<Entity>, h: Handle) -> Option<&'a Entity> {
    kept.entity(h).or_else(|| store.get(h).map(|e| &**e))
}

/// What a view of `window` of a space at `pixel` draws of its
/// constraints; None when the space has none. How each group stands is
/// kept ([`super::standing`]): only a group that changed since, or that
/// no view looked into yet, is solved.
pub fn marks(drafting: &Drafting, space: &SpaceId, window: &Rect, pixel: f64) -> Option<Marks> {
    if drafting.constraints.is_empty() {
        return None;
    }
    let store = drafting.space(space)?;
    let display = drafting.header.constraint_display;
    drafting.standing.with(drafting, space, |standing, counts| {
        if !standing.has_groups() {
            return None;
        }
        let mut out = Marks {
            symbols_shown: display.symbols,
            dynamic_shown: display.dynamic,
            ..Marks::default()
        };
        for g in standing.look_into(drafting, space, window, counts) {
            let Some(kept) = standing.group(g) else {
                continue;
            };
            let Some((status, holds)) = &kept.standing else {
                continue;
            };
            let holds = *holds;
            out.groups += 1;
            if !holds {
                out.unmet += 1;
            }
            let conflicting: BTreeSet<Handle> = if holds {
                status.conflicting.iter().copied().collect()
            } else {
                kept.group.constraints.iter().copied().collect()
            };
            let redundant: BTreeSet<Handle> = status.redundant.iter().copied().collect();
            let state_of = |h: Handle| {
                if conflicting.contains(&h) {
                    Some(MarkState::Conflicting)
                } else if redundant.contains(&h) {
                    Some(MarkState::Redundant)
                } else {
                    None
                }
            };
            let kind_of = |h: Handle| entity_in(kept, store, h).map(|e| e.kind.clone());
            if holds {
                for h in &status.fully_constrained {
                    if let Some(e) = entity_in(kept, store, *h).filter(|e| in_window(e, window)) {
                        out.fully += 1;
                        out.fully_constrained.extend(outline(&e.kind, pixel / 2.0));
                    }
                }
            }
            for c in kept.constraints() {
                match &c.dimensional {
                    None if display.symbols => {
                        // Once beside each object (or point) it holds.
                        let mut drawn: BTreeSet<(Handle, Part)> = BTreeSet::new();
                        for r in &c.refs {
                            if !drawn.insert((r.entity, r.part)) {
                                continue;
                            }
                            let Some(at) = entity_in(kept, store, r.entity)
                                .and_then(|e| anchor(&e.kind, r.part))
                            else {
                                continue;
                            };
                            if window.contains(at) {
                                out.symbols.push(SymbolMark {
                                    constraint: c.handle,
                                    kind: c.kind,
                                    entity: r.entity,
                                    at,
                                    state: state_of(c.handle),
                                });
                            }
                        }
                    }
                    Some(d) if d.form == Form::Dynamic && display.dynamic => {
                        let Some(shape) = shape(&kind_of, c.kind, &c.refs) else {
                            continue;
                        };
                        out.dynamic.push(DynamicMark {
                            constraint: c.handle,
                            kind: c.kind,
                            name: d.name.clone(),
                            expression: d.expression.clone(),
                            text: label(c).unwrap_or_default(),
                            shape,
                            text_at: d.text_at,
                            state: state_of(c.handle),
                        });
                    }
                    Some(d) if d.form == Form::Annotational => {
                        // Drawn by the renderer as a dimension; its label
                        // is where the view picks and edits it
                        // (mitcad#5926).
                        if let Some(e) = dimension_entity(drafting, space, c)
                            && let EntityKind::Dimension(dim) = &e.kind
                            && window.contains(dim.text_at)
                        {
                            out.labels.push(LabelMark {
                                constraint: c.handle,
                                kind: c.kind,
                                name: d.name.clone(),
                                expression: d.expression.clone(),
                                at: dim.text_at,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(out)
    })
}

// --- Annotational dimensional constraints -----------------------------------------

/// How far from what it measures an annotational constraint's line is
/// drawn when its label was not moved: three of its style's text heights.
fn offset_of(drafting: &Drafting, style: Handle) -> f64 {
    let s = drafting.tables.dim_styles.get(style);
    let height = s.map_or(2.5, |s| {
        let scale = if s.scale > 0.0 { s.scale } else { 1.0 };
        s.text_height * scale
    });
    let height = if height.is_finite() && height > 0.0 {
        height
    } else {
        2.5
    };
    3.0 * height
}

/// An annotational dimensional constraint as the dimension it is drawn
/// as: of its style (the current one when it has none), measuring its
/// objects as they are, its label *name=value* where it was placed; its
/// handle the constraint's, on layer 0. None for another constraint, or
/// one whose objects no longer give it.
pub fn dimension_entity(drafting: &Drafting, space: &SpaceId, c: &Constraint) -> Option<Entity> {
    let d = c
        .dimensional
        .as_ref()
        .filter(|d| d.form == Form::Annotational)?;
    let store = drafting.space(space)?;
    let kind_of = |h: Handle| store.get(h).map(|e| e.kind.clone());
    let style = d
        .style
        .filter(|s| drafting.tables.dim_styles.get(*s).is_some())
        .unwrap_or(drafting.tables.current_dim_style);
    let gap = offset_of(drafting, style);
    let mut dim = match shape(&kind_of, c.kind, &c.refs)? {
        MarkShape::Linear { a, b, angle } => {
            let n = [-angle.sin(), angle.cos()];
            let line_at = d.text_at.unwrap_or_else(|| add(mid(a, b), scale(n, gap)));
            let rotation = match c.kind {
                Kind::HorizontalDistance => Some(0.0),
                Kind::VerticalDistance => Some(FRAC_PI_2),
                _ => None,
            };
            if norm(sub(b, a)) == 0.0 {
                return None;
            }
            make::linear(a, b, line_at, rotation, style)
        }
        MarkShape::Angular {
            center,
            start,
            sweep,
            reach,
        } => {
            let reach = if reach > 0.0 { reach } else { gap };
            let arc_at = d
                .text_at
                .unwrap_or_else(|| polar(center, reach + gap, start + sweep / 2.0));
            let from = polar(center, reach, start);
            let to = polar(center, reach, start + sweep);
            if sweep >= 0.0 {
                make::angular_3(center, from, to, arc_at, style)
            } else {
                make::angular_3(center, to, from, arc_at, style)
            }
        }
        MarkShape::Round {
            center,
            radius,
            diameter,
        } => {
            let text_at = d
                .text_at
                .unwrap_or_else(|| polar(center, radius + gap, FRAC_PI_4));
            make::round(center, radius, text_at, diameter, style)
        }
    };
    // The value in the style's format after the name; an expression as
    // typed.
    dim.text = if d.expression.trim().parse::<f64>().is_ok() {
        format!("{}=<>", d.name)
    } else {
        format!("{}={}", d.name, d.expression.trim())
    };
    let layer = drafting
        .tables
        .layers
        .by_name("0")
        .map_or(Handle::NONE, |l| l.handle);
    Some(Entity::new(
        c.handle,
        Common::on(layer),
        EntityKind::Dimension(Box::new(dim)),
    ))
}

/// The annotational dimensional constraints of a space the window shows,
/// as the dimensions they are drawn as ([`dimension_entity`]), ascending
/// by handle; kept between views with the groups ([`super::standing`]).
pub fn annotational(drafting: &Drafting, space: &SpaceId, window: &Rect) -> Vec<Entity> {
    drawn_annotational(drafting, space, window).1
}

/// [`annotational`] with the number of their tile (mitcad#5132): the same
/// for as long as the space's annotational constraints and what they
/// measure do not change, so that a view holding their tile is not sent
/// it again.
pub fn drawn_annotational(
    drafting: &Drafting,
    space: &SpaceId,
    window: &Rect,
) -> (u64, Vec<Entity>) {
    if drafting.constraints.is_empty() || drafting.space(space).is_none() {
        return (0, Vec::new());
    }
    drafting.standing.with(drafting, space, |standing, _| {
        standing.dimensions_in(window)
    })
}

#[cfg(test)]
#[path = "marks_tests.rs"]
mod tests;
