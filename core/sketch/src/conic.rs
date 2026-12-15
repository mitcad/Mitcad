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
//! A piece of a conic is again a conic on the same curve: the piece's end
//! tangents meet at a new apex and it has a Rho of its own ([`piece`]).
//! That is how Trim, Break, Split and Extend keep a conic. The curve, its
//! pieces and its checks are in `mitcad-geom2d` (mitcad#4730), re-exported
//! here; the tool and Rho stay with the sketch.

use crate::edit::{PointInput, SketchEdit};
use crate::ids::EntityUid;
use crate::values::ValueInput;
use crate::{ConicRho, Entity, EntityKind};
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
    /// the value it has. Refused in words for a value outside (0, 1).
    pub fn set_conic_rho(&mut self, id: EntityUid, rho: &ValueInput) -> Result<(), String> {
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
        Ok(())
    }
}
