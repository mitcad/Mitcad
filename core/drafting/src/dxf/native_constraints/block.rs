// SPDX-License-Identifier: MIT
//! A dynamic block's constraint parameters solved (mitcad#5230): the
//! block's own constraint group, read as mitcad#5117 reads a space's
//! ([`decode_group`]), its geometry the block's entities and the
//! dimensional constraint whose dimension is the parameter (a
//! `BLOCKHORIZONTALCONSTRAINTPARAMETER` or `BLOCKVERTICALCONSTRAINTPARAMETER`
//! node) set to the value, the drafting solver (mitcad#4753) moving the
//! entities. Every other dimensional constraint keeps what the entities
//! measure. A group holding what MitCad's constraints do not take (a rigid
//! set, an entity moved off where the group has it, a kind without a
//! form), or one that does not solve, is refused in words.
//!
//! The groups are found among the drawing's objects when a value is set
//! or a reference's values are asked, never per repaint.

use std::collections::{BTreeSet, HashMap};

use mitcad_solver::{SolveOptions, SolveStatus};

use super::{
    COINCIDENCE, COLINEAR, CONCENTRIC, DISTANCE, EQUAL_LENGTH, EQUAL_RADIUS, FIXED, Geometry,
    Group, HORIZONTAL, IMPLIED, Node, PARALLEL, PERPENDICULAR, POINT_CURVE, RADIUS_DIAMETER,
    TANGENT, VERTICAL, What, along, changed, decode_group, first_handle, stored,
};
use crate::constraint::build::{Built, has_part};
use crate::constraint::{Constraint, Dimensional, Form, Kind, Part, Ref};
use crate::dxf::constraints::{GROUP, object_class};
use crate::entity::{DimKind, Entity, EntityKind};
use crate::handle::Handle;
use crate::space::Drafting;
use crate::tables::BlockDef;

/// The refusal of a value the block's constraints cannot give.
fn cannot() -> String {
    "The block's constraints cannot be solved for this value.".to_string()
}

/// The constraint group holding the dimensional constraint whose
/// dimension is `parameter`, decoded.
fn group_of(d: &Drafting, parameter: Handle) -> Option<Group> {
    for o in d.objects.iter() {
        if !object_class(o, &d.tables.classes).eq_ignore_ascii_case(GROUP) {
            continue;
        }
        let Some(group) = stored(o).as_ref().and_then(decode_group) else {
            continue;
        };
        let names = group.nodes.iter().any(|n| match &n.what {
            What::Relation(r) => r
                .dependencies
                .is_some_and(|(_, dim)| first_handle(d, dim) == Some(parameter.0)),
            What::Geometry(_) => false,
        });
        if names {
            return Some(group);
        }
    }
    None
}

/// The entities a group's constraints hold, by handle, and the
/// constraints.
type Held = (Vec<(Handle, EntityKind)>, Vec<Constraint>);

/// The group's constraints on the block's entities as built (`entities`):
/// the entities they hold and the constraints, the one whose dimension is
/// `parameter` at `value` (None: at what it measures). None when the group
/// holds what MitCad's constraints do not take.
fn constraints_of(
    d: &Drafting,
    group: &Group,
    parameter: Handle,
    value: Option<f64>,
    block: &BlockDef,
    entities: &[Entity],
) -> Option<Held> {
    let by_id: HashMap<i32, &Node> = group.nodes.iter().map(|n| (n.id, n)).collect();
    let built_of = |h: Handle| entities.iter().find(|e| e.handle == h);
    let mut entity_of: HashMap<i32, Handle> = HashMap::new();
    for n in &group.nodes {
        let What::Geometry(g) = &n.what else {
            continue;
        };
        let dependency = match g {
            Geometry::Line { dependency, .. }
            | Geometry::Circle { dependency, .. }
            | Geometry::Arc { dependency, .. } => *dependency,
            Geometry::Point { .. } | Geometry::Datum => continue,
            Geometry::RigidSet => return None,
        };
        let h = Handle(first_handle(d, dependency)?);
        // The block's own entity is where the node has it, so that its
        // points are the node's (a start is a start).
        let own = block.entities.get(h)?;
        let fits = matches!(
            (g, &own.kind),
            (Geometry::Line { .. }, EntityKind::Line(_))
                | (Geometry::Circle { .. }, EntityKind::Circle(_))
                | (Geometry::Arc { .. }, EntityKind::Arc(_))
        );
        if !fits || changed(g, &own.kind) || built_of(h).is_none() {
            return None;
        }
        entity_of.insert(n.id, h);
    }
    let kinds: Vec<(Handle, EntityKind)> = entity_of
        .values()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|h| built_of(h).map(|e| (h, e.kind.clone())))
        .collect();
    if kinds.is_empty() {
        return None;
    }
    let probe = Built::new(&kinds, &[]).ok()?;
    let kind_of = |h: Handle| kinds.iter().find(|(x, _)| *x == h).map(|(_, k)| k);
    let ref_of = |id: i32| -> Option<Ref> {
        match &by_id.get(&id)?.what {
            What::Geometry(Geometry::Point { at, curve }) => {
                let part = match at {
                    0 => Part::Start,
                    1 => Part::End,
                    2 => Part::Middle,
                    3 => Part::Center,
                    _ => return None,
                };
                Some(Ref::new(*entity_of.get(curve)?, part))
            }
            What::Geometry(
                Geometry::Line { .. } | Geometry::Circle { .. } | Geometry::Arc { .. },
            ) => Some(Ref::whole(*entity_of.get(&id)?)),
            _ => None,
        }
    };
    let mut out = Vec::new();
    for n in &group.nodes {
        let What::Relation(r) = &n.what else {
            continue;
        };
        let class = r.class.as_str();
        if r.implied {
            if IMPLIED.contains(&class) {
                continue;
            }
            return None;
        }
        let refs: Vec<Ref> = n
            .links
            .iter()
            .filter(|id| {
                !matches!(
                    by_id.get(*id).map(|x| &x.what),
                    Some(What::Geometry(Geometry::Datum))
                )
            })
            .map(|id| ref_of(*id))
            .collect::<Option<_>>()?;
        let mut kind = match class {
            COINCIDENCE | POINT_CURVE => Kind::Coincident,
            COLINEAR => Kind::Collinear,
            CONCENTRIC => Kind::Concentric,
            EQUAL_LENGTH | EQUAL_RADIUS => Kind::Equal,
            FIXED => Kind::Fix,
            PARALLEL => Kind::Parallel,
            PERPENDICULAR => Kind::Perpendicular,
            TANGENT => Kind::Tangent,
            HORIZONTAL => Kind::Horizontal,
            VERTICAL => Kind::Vertical,
            DISTANCE => match r.direction {
                Some(x) if along(x, [1.0, 0.0, 0.0]) => Kind::HorizontalDistance,
                Some(x) if along(x, [0.0, 1.0, 0.0]) => Kind::VerticalDistance,
                _ => return None,
            },
            RADIUS_DIAMETER => Kind::Diameter,
            _ => return None,
        };
        let mut set = None;
        if let Some((_, dimension)) = r.dependencies {
            let target = Handle(first_handle(d, dimension)?);
            if target == parameter {
                set = value;
            } else if class == RADIUS_DIAMETER {
                // Radius or diameter by its dimension, an entity of the
                // block.
                let EntityKind::Dimension(dim) = &built_of(target)?.kind else {
                    return None;
                };
                kind = match dim.kind {
                    DimKind::Diameter => Kind::Diameter,
                    DimKind::Radius => Kind::Radius,
                    _ => return None,
                };
            }
        }
        let (least, most) = kind.arity();
        if refs.len() < least
            || refs.len() > most
            || refs
                .iter()
                .any(|x| kind_of(x.entity).is_none_or(|k| !has_part(k, x.part)))
        {
            return None;
        }
        let dimensional = if kind.is_dimensional() {
            let value = match set {
                Some(v) => v,
                None => probe.measure(kind, &refs).ok()?,
            };
            if !value.is_finite() || value < 0.0 {
                return None;
            }
            Some(Dimensional {
                name: String::new(),
                expression: String::new(),
                value,
                form: Form::Dynamic,
                text_at: None,
                style: None,
            })
        } else {
            None
        };
        out.push(Constraint {
            handle: Handle::NONE,
            paper: None,
            kind,
            refs,
            dimensional,
        });
    }
    // The solver takes them all on this geometry.
    let refs: Vec<&Constraint> = out.iter().collect();
    Built::new(&kinds, &refs).ok()?;
    Some((kinds, out))
}

/// Whether the block's constraints drive a constraint parameter (its node
/// `parameter`) in a form MitCad solves: its group reads and holds only
/// what MitCad's constraints take.
pub(crate) fn drives(d: &Drafting, block: Handle, parameter: Handle) -> bool {
    let Some(b) = d.tables.blocks.get(block) else {
        return false;
    };
    let Some(group) = group_of(d, parameter) else {
        return false;
    };
    let entities: Vec<Entity> = b.entities.iter().map(|x| (**x).clone()).collect();
    constraints_of(d, &group, parameter, None, b, &entities).is_some()
}

/// Solves the block's constraints with a constraint parameter (its node
/// `parameter`) at `value`, moving `entities` (the block's entities as
/// built). Refused in words, with `entities` unchanged, when the group does
/// not read or does not solve.
pub(crate) fn solve_parameter(
    d: &Drafting,
    block: Handle,
    parameter: Handle,
    entities: &mut [Entity],
    value: f64,
) -> Result<(), String> {
    let b = d.tables.blocks.get(block).ok_or_else(cannot)?;
    let group = group_of(d, parameter).ok_or_else(cannot)?;
    let (kinds, constraints) =
        constraints_of(d, &group, parameter, Some(value), b, entities).ok_or_else(cannot)?;
    let refs: Vec<&Constraint> = constraints.iter().collect();
    let mut built = Built::new(&kinds, &refs)?;
    let result = built.system.solve(&SolveOptions::default());
    if result.status != SolveStatus::Converged || !result.degenerate.is_empty() {
        return Err(cannot());
    }
    for (h, kind) in &kinds {
        let Some(now) = built.read(*h, kind) else {
            continue;
        };
        if let Some(e) = entities.iter_mut().find(|e| e.handle == *h) {
            e.kind = now;
        }
    }
    Ok(())
}
