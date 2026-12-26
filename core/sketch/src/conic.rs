// SPDX-License-Identifier: MIT
//! Conic curves of a sketch (mitcad#2236): a curve from a start to an end
//! point whose end tangents meet at a shoulder point (the apex), shaped by
//! Rho.
//!
//! A conic is exactly the rational quadratic Bezier with the control points
//! start, apex and end and the weights 1, `w`, 1, where `w = rho / (1 -
//! rho)`: Rho 0.5 (`w` 1) is a parabola, less an elliptical arc, more a
//! hyperbolic one. Its end tangents are the lines to the apex, which is
//! an ordinary sketch point: constraints and dimensions hold it as any
//! other point. Rho stays a number of its own (not a solver unknown); a
//! sketch can let it follow a parameter
//! ([`crate::def::SketchDef::conic_rhos`]).
//!
//! A pattern's copies of a conic and its mirror image
//! ([`crate::def::SketchDef::conic_links`]) have their original's Rho
//! (mitcad#6468): set on any of them it is set on the original, and each
//! solve gives it to the copies.
//!
//! A piece of a conic is again a conic on the same curve: the piece's end
//! tangents meet at a new apex and it has a Rho of its own ([`piece`]).
//! That is how Trim, Break, Split and Extend keep a conic. The curve, its
//! pieces and its checks are in `mitcad-geom2d` (mitcad#4730), re-exported
//! here; the tool and Rho stay with the sketch.

use std::collections::{BTreeMap, BTreeSet};

use crate::def::SketchDef;
use crate::edit::{PointInput, SketchEdit};
use crate::ids::EntityUid;
use crate::parameters::Parameters;
use crate::values::ValueInput;
use crate::{ConicRho, ConstraintKind, ConstraintUid, Entity, EntityKind, Ref};
use mitcad_expr::Unit;
use mitcad_model_base::internal::values::resolve_value_as;

pub use mitcad_geom2d::conic::*;

// The Conic Curve tool and its Rho (`sketch.conic`, `sketch.set_rho`).
impl SketchEdit<'_> {
    /// A conic from `start` to `end` whose end tangents meet at `apex`
    /// (each an existing point or a new one), shaped by `rho` (0.5 when
    /// None): a number, or a parameter's name or an expression of
    /// parameters, which becomes the conic's own Rho parameter
    /// ([`SketchEdit::set_conic_rho`]). Refused in words for a Rho outside
    /// (0, 1), two of the points at one place and the apex on the line
    /// through the ends.
    pub fn conic(
        &mut self,
        start: PointInput,
        end: PointInput,
        apex: PointInput,
        rho: Option<&ValueInput>,
        construction: bool,
    ) -> Result<EntityUid, String> {
        let at = [
            self.input_position(start)?,
            self.input_position(end)?,
            self.input_position(apex)?,
        ];
        check_points(at[0], at[1], at[2])?;
        if let Some(ValueInput::Number(r)) = rho {
            check_rho(*r)?;
        }
        let id = self.id();
        let s = self.point(start)?;
        let e = self.point(end)?;
        let a = self.point(apex)?;
        if s == e || s == a || e == a {
            return Err("two of the conic's points are the same point".to_owned());
        }
        let mut entity = Entity::new(
            id,
            EntityKind::Conic {
                start: s,
                end: e,
                apex: a,
                rho: DEFAULT_RHO,
            },
        );
        entity.construction = construction;
        let id = self.push(entity);
        if let Some(rho) = rho {
            self.set_conic_rho(id, rho)?;
        }
        Ok(id)
    }

    /// Sets the Rho of conic `id` (mitcad#2236): a number, which the conic
    /// keeps (or its own Rho parameter takes, when it has one), or a
    /// parameter's name or an expression of parameters, which the conic
    /// then follows (as its own parameter, slot `conics[c5].rho`, for an
    /// expression). An empty name stops it following a parameter; it keeps
    /// the value it has. Refused in words for a value outside (0, 1). A
    /// pattern's or a mirror's copy has its original's Rho: the original's
    /// is set, and all of them take it (mitcad#6468).
    pub fn set_conic_rho(&mut self, id: EntityUid, rho: &ValueInput) -> Result<(), String> {
        let id = self.def.conic_original(id);
        let current = match self.def.entity(id).map(|e| &e.kind) {
            Some(EntityKind::Conic { rho, .. }) => *rho,
            Some(_) => {
                return Err(crate::said(
                    "only a conic has a Rho",
                    format!("c{} is not a conic", id.0),
                ));
            }
            None => return Err(format!("curve c{} does not exist", id.0)),
        };
        let old = self.def.conic_rho(id);
        let value = match rho {
            ValueInput::Name(name) if name.trim().is_empty() => {
                self.def.conic_rhos.retain(|r| r.curve != id);
                current
            }
            ValueInput::Number(r) if old.is_none() => {
                check_rho(*r)?;
                *r
            }
            _ => {
                let slot = format!("conics[c{}].rho", id.0);
                let comment = format!("{} c{} rho", self.owner_name(), id.0);
                let owner = self.owner();
                let (param, created) = resolve_value_as(
                    self.params,
                    &slot,
                    Some(Unit::NONE),
                    rho,
                    owner,
                    &comment,
                    old.as_ref(),
                )
                .map_err(|e| e.to_string())?;
                let v = self
                    .params
                    .value(param)
                    .ok_or_else(|| format!("{slot}: the parameter has no value"))?;
                check_rho(v)?;
                self.report.parameters.extend(created);
                match self.def.conic_rhos.iter_mut().find(|r| r.curve == id) {
                    Some(r) => r.value = param,
                    None => self.def.conic_rhos.push(ConicRho {
                        curve: id,
                        value: param,
                    }),
                }
                v
            }
        };
        if let Some(EntityKind::Conic { rho, .. }) = self.def.entity_mut(id).map(|e| &mut e.kind) {
            *rho = value;
        }
        let copied = self.def.conic_sources();
        follow_originals(&copied, &mut self.def.entities);
        Ok(())
    }

    /// Ends the links of the mirrored conics whose symmetry `gone` takes
    /// away (constraints about to be removed): a Symmetry between a point
    /// of the copy and a point of its original. The copy keeps its Rho.
    pub(crate) fn unlink_conics(&mut self, gone: &BTreeSet<ConstraintUid>) {
        if self.def.conic_links.is_empty() {
            return;
        }
        let pairs: Vec<(EntityUid, EntityUid)> = self
            .def
            .constraints
            .iter()
            .filter(|c| gone.contains(&c.id))
            .filter_map(|c| match &c.kind {
                ConstraintKind::Symmetric {
                    a: Ref::Point(a),
                    b: Ref::Point(b),
                    ..
                } => Some((*a, *b)),
                _ => None,
            })
            .collect();
        let mut links = std::mem::take(&mut self.def.conic_links);
        links.retain(|l| {
            let points = |id: EntityUid| {
                let e = self.def.entity(id);
                e.map(|e| e.kind.points()).unwrap_or_default()
            };
            let (copy, of) = (points(l.curve), points(l.of));
            !pairs.iter().any(|(a, b)| {
                (of.contains(a) && copy.contains(b)) || (of.contains(b) && copy.contains(a))
            })
        });
        self.def.conic_links = links;
    }
}

// The copies of a conic and their originals (mitcad#6468).

impl<P> SketchDef<P> {
    /// The original of each conic that is a pattern's copy or a mirror
    /// image, by the copy; empty for a sketch without such conics.
    pub fn conic_sources(&self) -> BTreeMap<EntityUid, EntityUid> {
        let conics: BTreeSet<EntityUid> = self
            .entities
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Conic { .. }))
            .map(|e| e.id)
            .collect();
        if conics.len() < 2 {
            return BTreeMap::new();
        }
        let mirrored = self.conic_links.iter().map(|l| (l.curve, l.of));
        let patterned = self
            .patterns
            .iter()
            .flat_map(|p| &p.copies)
            .flat_map(|c| &c.entities)
            .map(|(original, copy)| (copy.uid(), original.uid()));
        mirrored
            .chain(patterned)
            .filter(|(copy, of)| copy != of && conics.contains(copy) && conics.contains(of))
            .collect()
    }

    /// The conic whose Rho a conic has: a copy's original, through copies
    /// of copies; any other curve itself.
    pub fn conic_original(&self, curve: EntityUid) -> EntityUid {
        original_of(&self.conic_sources(), curve)
    }
}

impl SketchDef {
    /// The conics' stored Rho as their parameters have it now, where that
    /// is valid, and their copies': a changed parameter runs no edit of the
    /// sketch, which stores it.
    pub fn refresh_conic_rhos(&mut self, params: &Parameters) {
        for i in 0..self.conic_rhos.len() {
            let (curve, param) = (self.conic_rhos[i].curve, self.conic_rhos[i].value);
            let Some(value) = params.value(param).filter(|v| check_rho(*v).is_ok()) else {
                continue;
            };
            if let Some(EntityKind::Conic { rho, .. }) = self.entity_mut(curve).map(|e| &mut e.kind)
            {
                *rho = value;
            }
        }
        let copied = self.conic_sources();
        follow_originals(&copied, &mut self.entities);
    }
}

/// The original at the end of a copy's chain in `sources` (copy to
/// original).
fn original_of(sources: &BTreeMap<EntityUid, EntityUid>, curve: EntityUid) -> EntityUid {
    let mut at = curve;
    // No longer than the copies there are, should a file's go in a circle.
    for _ in 0..sources.len() {
        match sources.get(&at) {
            Some(of) => at = *of,
            None => break,
        }
    }
    at
}

/// Gives each copy in `sources` ([`SketchDef::conic_sources`]) its
/// original's Rho.
pub(crate) fn follow_originals(sources: &BTreeMap<EntityUid, EntityUid>, entities: &mut [Entity]) {
    if sources.is_empty() {
        return;
    }
    let rhos: BTreeMap<EntityUid, f64> = entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Conic { rho, .. } => Some((e.id, rho)),
            _ => None,
        })
        .collect();
    for e in entities.iter_mut().filter(|e| sources.contains_key(&e.id)) {
        if let EntityKind::Conic { rho, .. } = &mut e.kind
            && let Some(own) = rhos.get(&original_of(sources, e.id))
        {
            *rho = *own;
        }
    }
}
