// SPDX-License-Identifier: MIT
//! A dynamic block reference's own grips (mitcad#5230): where each
//! parameter whose value can be set is grabbed, in the established shapes,
//! and what dragging or clicking one sets.
//!
//! | Parameter | Grip | Where |
//! |---|---|---|
//! | linear, horizontal or vertical constraint | an arrow pair along it | its end (its base too when a change is taken from its middle) |
//! | XY | an arrow pair along its diagonal | its end |
//! | flip | an arrow across its line, turned when flipped | its label's point |
//! | lookup, visibility | a triangle | its point |
//! | base point | a square | its point (none where the insertion grip is) |
//!
//! The points are the parameters' as the reference's values build them
//! (`values.rs`), placed by the reference. A parameter of a visibility
//! state the reference does not show has no grip. Dragging a distance's
//! grip gives the distance from the parameter's base (from its middle,
//! doubled, when a change is taken from there) along the parameter,
//! snapped as Dynamic Value takes a value: to the nearest listed value, else
//! to the increment from the minimum and within the range when the block
//! gives them. A flip's grip gives its other state; a lookup's or
//! visibility's grip offers its rows or states.

use std::collections::{BTreeMap, BTreeSet};

use mitcad_geom2d::geometry::P2;
use serde::Serialize;

use super::layout::{Parameter, ParameterKind, ValueSet};
use super::values::{build, current_values, flip_states, lookup_rows};
use super::{DynamicBlock, DynamicValue, ReferenceValue, dynamic_block, reference};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::space::Drafting;
use crate::transform::Placement;

/// A dynamic grip's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GripShape {
    /// A point or base point.
    Square,
    /// A linear or XY distance: two arrows pointing away from each other.
    ArrowPair,
    /// A rotation.
    Circle,
    /// A flip: one arrow across its line.
    Arrow,
    /// A lookup or visibility parameter: its choices.
    Triangle,
}

/// A grip of a dynamic block's reference.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DynamicGrip {
    /// Where it is, in the reference's space.
    pub at: P2,
    pub shape: GripShape,
    /// Its parameter, by name.
    pub parameter: String,
    /// Its parameter as a person sees it.
    pub label: String,
    pub kind: ParameterKind,
    /// Which of the parameter's points it is on: 0 its base, 1 its end.
    pub point: usize,
    /// Where its arrows point, in the space (a unit vector); none for a
    /// square or a triangle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<P2>,
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn plus(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(v: P2) -> Option<P2> {
    let l = v[0].hypot(v[1]);
    (l > 0.0 && l.is_finite()).then(|| [v[0] / l, v[1] / l])
}

/// What a reference shows: its block, its values and their parameters'
/// points as built, its placement.
struct Shown {
    def: DynamicBlock,
    state: Option<String>,
    current: Vec<ReferenceValue>,
    points: BTreeMap<u32, Vec<P2>>,
    place: Placement,
    insertion: P2,
}

impl Shown {
    fn of(d: &Drafting, e: &Entity) -> Option<Shown> {
        let EntityKind::Insert(insert) = &e.kind else {
            return None;
        };
        let r = reference(d, e)?;
        let def = dynamic_block(d, r.block)?;
        let base = d.tables.blocks.get(r.block)?.base;
        let values = current_values(d, e, &def, r.visibility_state.as_deref());
        let points = match build(d, &def, &values) {
            Ok(built) => built.points,
            Err(_) => def
                .parameters
                .iter()
                .map(|p| (p.id, p.points.clone()))
                .collect(),
        };
        Some(Shown {
            def,
            state: r.visibility_state,
            current: r.values,
            points,
            place: Placement::of_insert(insert, base, 0, 0),
            insertion: insert.at,
        })
    }

    fn parameter(&self, name: &str) -> Option<&Parameter> {
        self.def.parameters.iter().find(|p| p.name == name)
    }

    fn settable(&self, p: &Parameter) -> bool {
        self.current
            .iter()
            .any(|v| v.parameter == p.name && v.settable)
    }

    fn text(&self, p: &Parameter) -> Option<String> {
        self.current
            .iter()
            .find(|v| v.parameter == p.name)
            .and_then(|v| match &v.value {
                DynamicValue::Text(t) => Some(t.clone()),
                _ => None,
            })
    }

    /// A parameter's points as built.
    fn points_of(&self, p: &Parameter) -> Vec<P2> {
        self.points
            .get(&p.id)
            .cloned()
            .unwrap_or_else(|| p.points.clone())
    }

    /// A direction of the block's coordinates in the space.
    fn direction(&self, v: P2) -> Option<P2> {
        unit(self.place.vector(v))
    }

    /// The nodes of visibility states other than the one shown.
    fn hidden(&self) -> BTreeSet<Handle> {
        let Some(v) = &self.def.visibility else {
            return BTreeSet::new();
        };
        let governed: BTreeSet<Handle> = v
            .states
            .iter()
            .flat_map(|s| s.nodes.iter().copied())
            .collect();
        let chosen = self
            .state
            .as_deref()
            .and_then(|n| v.states.iter().find(|s| s.name == n))
            .or(v.states.first());
        let shown: BTreeSet<Handle> = chosen
            .map(|s| s.nodes.iter().copied().collect())
            .unwrap_or_default();
        governed.difference(&shown).copied().collect()
    }
}

/// A reference's dynamic grips, in its block's order of parameters; none
/// for another entity.
pub fn dynamic_grips(d: &Drafting, e: &Entity) -> Vec<DynamicGrip> {
    let Some(s) = Shown::of(d, e) else {
        return Vec::new();
    };
    let hidden = s.hidden();
    let mut out = Vec::new();
    for p in &s.def.parameters {
        if hidden.contains(&p.node) {
            continue;
        }
        let pts = s.points_of(p);
        let (Some(b), end) = (pts.first().copied(), pts.get(1).copied()) else {
            continue;
        };
        let grip = |at: P2, shape: GripShape, point: usize, direction: Option<P2>| DynamicGrip {
            at: s.place.apply(at),
            shape,
            parameter: p.name.clone(),
            label: super::label_of(p).to_string(),
            kind: p.kind,
            point,
            direction,
        };
        let settable = s.settable(p);
        match p.kind {
            ParameterKind::Linear
            | ParameterKind::HorizontalConstraint
            | ParameterKind::VerticalConstraint
            | ParameterKind::Xy
                if settable =>
            {
                let Some(end) = end else {
                    continue;
                };
                out.push(grip(end, GripShape::ArrowPair, 1, s.direction(sub(end, b))));
                if p.base_location == 1 && p.kind != ParameterKind::Xy {
                    out.push(grip(b, GripShape::ArrowPair, 0, s.direction(sub(b, end))));
                }
            }
            ParameterKind::Flip if settable => {
                let Some(end) = end else {
                    continue;
                };
                // The label's point moved with the line's base; across the
                // line, the other way when flipped.
                let at = match (p.label_at, p.points.first()) {
                    (Some(label), Some(own)) => plus(label, sub(b, *own)),
                    _ => [(b[0] + end[0]) / 2.0, (b[1] + end[1]) / 2.0],
                };
                let along = sub(end, b);
                let mut across = [-along[1], along[0]];
                if s.text(p).as_deref() == Some(flip_states(p)[1].as_str()) {
                    across = [-across[0], -across[1]];
                }
                out.push(grip(at, GripShape::Arrow, 0, s.direction(across)));
            }
            ParameterKind::Lookup | ParameterKind::Visibility if settable => {
                out.push(grip(b, GripShape::Triangle, 0, None));
            }
            ParameterKind::BasePoint => {
                let at = s.place.apply(b);
                let apart = (at[0] - s.insertion[0]).hypot(at[1] - s.insertion[1]);
                if apart > 1e-9 * (1.0 + at[0].abs().max(at[1].abs())) {
                    out.push(grip(b, GripShape::Square, 0, None));
                }
            }
            _ => {}
        }
    }
    out
}

/// A distance snapped to what a value set takes: its nearest listed
/// value, else its increment from its minimum and its range when it gives
/// them; None for no distance above zero.
pub(super) fn snapped(v: f64, set: Option<&ValueSet>) -> Option<f64> {
    if !v.is_finite() {
        return None;
    }
    let v = match set {
        Some(s) => match s.allowed() {
            Some(list) => list
                .iter()
                .copied()
                .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))?,
            None => {
                let mut x = v;
                if s.increment > 0.0 {
                    let from = s.min.max(0.0);
                    x = from + ((x - from) / s.increment).round() * s.increment;
                }
                if s.max > s.min && s.max > 0.0 {
                    x = x.clamp(s.min, s.max);
                }
                x
            }
        },
        None => v,
    };
    (v > 0.0).then_some(v)
}

/// The value a distance's grip dragged to `to` (in the space) gives its
/// parameter, snapped to what it takes; None for another grip or no
/// value above zero.
pub fn grip_value(d: &Drafting, e: &Entity, grip: &DynamicGrip, to: P2) -> Option<DynamicValue> {
    let s = Shown::of(d, e)?;
    let p = s.parameter(&grip.parameter)?;
    let local = s.place.inverse()?.apply(to);
    let pts = s.points_of(p);
    let (b, end) = (*pts.first()?, *pts.get(1)?);
    match p.kind {
        ParameterKind::Linear
        | ParameterKind::HorizontalConstraint
        | ParameterKind::VerticalConstraint => {
            let u = unit(sub(end, b))?;
            let v = if p.base_location == 1 {
                let mid = [(b[0] + end[0]) / 2.0, (b[1] + end[1]) / 2.0];
                let along = dot(sub(local, mid), u);
                2.0 * if grip.point == 0 { -along } else { along }
            } else {
                dot(sub(local, b), u)
            };
            snapped(v, p.values.as_ref()).map(DynamicValue::Number)
        }
        ParameterKind::Xy => {
            let x = snapped((local[0] - b[0]).abs(), p.values.as_ref())?;
            let y = snapped((local[1] - b[1]).abs(), p.y_values.as_ref())?;
            Some(DynamicValue::Pair([x, y]))
        }
        _ => None,
    }
}

/// What a click on a flip grip sets: the flip's other state.
pub fn flipped_value(d: &Drafting, e: &Entity, grip: &DynamicGrip) -> Option<DynamicValue> {
    let s = Shown::of(d, e)?;
    let p = s
        .parameter(&grip.parameter)
        .filter(|p| p.kind == ParameterKind::Flip)?;
    let states = flip_states(p);
    let flipped = s.text(p).as_deref() == Some(states[1].as_str());
    let [first, second] = states;
    Some(DynamicValue::Text(if flipped { first } else { second }))
}

/// What a lookup or visibility grip offers: its rows or states, and the
/// one the reference holds.
pub fn grip_choices(
    d: &Drafting,
    e: &Entity,
    grip: &DynamicGrip,
) -> Option<(Vec<String>, Option<String>)> {
    let s = Shown::of(d, e)?;
    let p = s.parameter(&grip.parameter)?;
    let choices = match p.kind {
        ParameterKind::Lookup => lookup_rows(&s.def, p),
        ParameterKind::Visibility => p.states.clone(),
        _ => return None,
    };
    Some((choices, s.text(p)))
}
