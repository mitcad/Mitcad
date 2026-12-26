// SPDX-License-Identifier: MIT
//! Airfoils of a sketch (mitcad#6184): a section of the shared model
//! ([`crate::airfoil`], `docs/airfoils.md`) drawn in the sketch and kept as
//! one object.
//!
//! - **The record** (`airfoils` of the sketch, [`SketchAirfoil`], `k<n>` as
//!   constraints) holds the definition with its parameters
//!   ([`AirfoilDef`]) and the ids of what it draws: the upper and the lower
//!   surface (splines by control points from the leading edge to the
//!   trailing edge), the line that closes a trailing edge that is not
//!   sharp, the chord (a construction line from the leading edge to its
//!   end), the pivot and the quarter chord (points).
//! - **Regeneration.** The curves follow the definition: every solve starts
//!   from the section the parameters give now ([`follow`]), all of its
//!   points fixed there. The solver then sees ordinary fixed geometry, which
//!   constraints and dimensions of the sketch may name. A definition with no
//!   valid section fails the sketch in words and stays as it is.
//! - **Identity.** Every curve, end point and reference point keeps its id
//!   whatever the values are, and so do the profile and the faces made from
//!   it. The number of control points between the ends follows from the
//!   shape; these inner points are the airfoil's own: nothing may name them.
//!   Only a trailing edge changed between sharp and not sharp
//!   ([`SketchEdit::edit_airfoil`]) removes or adds its line and the lower
//!   surface's own end point.
//! - **Protection.** An edit that would change the drawn geometry (a trim,
//!   a move, Construction) is refused; the definition's values change it.
//!   Deleting one of its curves deletes the airfoil whole. Convert to
//!   Unlinked Sketch Geometry ([`SketchEdit::unlink_airfoil`]) makes it
//!   ordinary geometry without a definition.
//!
//! Insert Points (`crate::point_file`, mitcad#2232) draws an airfoil file
//! once and keeps no definition; it is not concerned.

use std::collections::BTreeSet;

use mitcad_model_base::internal::ids::curve_serde;
use serde::{Deserialize, Serialize};

use super::curve_fits::inner_points;
use super::edit::SketchEdit;
use super::{
    Constraint, ConstraintUid, Dimension, Entity, EntityIndex, EntityKind, Ref, curve_opt_serde,
    point_serde,
};
use crate::airfoil::{AirfoilDef, AirfoilSection};
use crate::def::SketchDef;
use crate::geometry::{Nurbs, P2};
use crate::ids::EntityUid;
use crate::parameters::ParamId;
use crate::values::ValueInput;

/// The refusal of an edit of what an airfoil draws.
pub const FOLLOWS: &str = "the curve or point belongs to an airfoil, which follows its values: \
                           edit the airfoil, or make it ordinary geometry first (Convert to \
                           Unlinked Sketch Geometry)";

/// The refusal of a constraint or dimension on an inner control point.
pub const INNER: &str = "the control points inside an airfoil's curves come and go with its \
                         shape: use the curves, their ends, the chord, the pivot or the quarter \
                         chord";

/// The refusal of an airfoil whose geometry is not what its record says.
const BROKEN: &str = "an airfoil has lost some of its curves or points";

/// The note of an airfoil made ordinary geometry.
pub const UNLINKED: &str = "the airfoil is ordinary sketch geometry now and no longer follows its \
                            values";

/// An airfoil of a sketch: see the module documentation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchAirfoil<P = ParamId> {
    pub id: ConstraintUid,
    /// The upper surface, from the leading edge to the trailing edge.
    #[serde(with = "curve_serde")]
    pub upper: EntityUid,
    /// The lower surface, from the leading edge to the trailing edge.
    #[serde(with = "curve_serde")]
    pub lower: EntityUid,
    /// The line from the lower surface's end to the upper one's; none for a
    /// sharp trailing edge, where they are one point.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "curve_opt_serde"
    )]
    pub trailing_edge: Option<EntityUid>,
    /// The chord, a construction line from the leading edge.
    #[serde(with = "curve_serde")]
    pub chord: EntityUid,
    /// The point of the chord the incidence turns about.
    #[serde(with = "point_serde")]
    pub pivot: EntityUid,
    #[serde(with = "point_serde")]
    pub quarter_chord: EntityUid,
    /// The values it is drawn from.
    pub section: AirfoilDef<P>,
}

/// The points of an airfoil's curves, read from the sketch and checked
/// against its record ([`SketchAirfoil::parts`]).
#[derive(Debug, Clone, PartialEq)]
pub struct AirfoilParts {
    pub leading_edge: EntityUid,
    /// The surfaces' control points, from the leading edge.
    pub upper: Vec<EntityUid>,
    pub lower: Vec<EntityUid>,
    pub chord_end: EntityUid,
}

impl AirfoilParts {
    /// The upper surface's end at the trailing edge.
    pub fn upper_end(&self) -> EntityUid {
        self.upper[self.upper.len() - 1]
    }

    /// The lower surface's end at the trailing edge; the upper one's when
    /// it is sharp.
    pub fn lower_end(&self) -> EntityUid {
        self.lower[self.lower.len() - 1]
    }

    /// The control points between the ends of both surfaces.
    pub fn inner(&self) -> impl Iterator<Item = EntityUid> + '_ {
        [&self.upper, &self.lower]
            .into_iter()
            .flat_map(|c| c[1..c.len() - 1].iter().copied())
    }
}

impl<P> SketchAirfoil<P> {
    /// The slot its values' slots start with: `airfoils[k7]`.
    pub fn slot(id: ConstraintUid) -> String {
        format!("airfoils[{id}]")
    }

    /// The same airfoil with its values converted; `f` gets each one's slot
    /// (`airfoils[k7].placement.chord`) and value.
    pub fn map_value<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SketchAirfoil<Q>, E> {
        Ok(SketchAirfoil {
            id: self.id,
            upper: self.upper,
            lower: self.lower,
            trailing_edge: self.trailing_edge,
            chord: self.chord,
            pivot: self.pivot,
            quarter_chord: self.quarter_chord,
            section: self.section.map_params(&Self::slot(self.id), f)?,
        })
    }

    /// Gives `f` each value with its slot: those of
    /// [`SketchAirfoil::map_value`], in its order.
    pub fn visit_value(&self, f: &mut dyn FnMut(&str, &P)) {
        let _ = self.map_value(&mut |slot, value| {
            f(slot, value);
            Ok::<(), std::convert::Infallible>(())
        });
    }

    /// Its curves: the surfaces, the trailing edge's line, the chord.
    pub fn curves(&self) -> Vec<EntityUid> {
        let mut curves = vec![self.upper, self.lower];
        curves.extend(self.trailing_edge);
        curves.push(self.chord);
        curves
    }

    /// The curves and points it draws, as far as the sketch has them.
    pub fn members(&self, index: &EntityIndex<'_>) -> BTreeSet<EntityUid> {
        let curves = self.curves();
        let mut members: BTreeSet<EntityUid> = curves
            .iter()
            .filter_map(|c| index.get(*c))
            .flat_map(|e| e.kind.points())
            .collect();
        members.extend(curves);
        members.extend([self.pivot, self.quarter_chord]);
        members
    }

    /// Its points, checked: the sketch has every curve and point of the
    /// record, joined and of the kind the airfoil made.
    pub fn parts(&self, index: &EntityIndex<'_>) -> Result<AirfoilParts, String> {
        let broken = |why: &str| Err(crate::said(BROKEN, format!("airfoil {}: {why}", self.id)));
        let surface = |id: EntityUid| match index.get(id) {
            Some(Entity {
                kind:
                    EntityKind::Spline {
                        degree: 3,
                        control,
                        weights,
                        knots,
                    },
                construction: false,
                ..
            }) if weights.is_empty() && control.len() >= 4 && knots.len() == control.len() + 4 => {
                Some(control.clone())
            }
            _ => None,
        };
        let line = |id: EntityUid| match index.get(id) {
            Some(Entity {
                kind:
                    EntityKind::Line {
                        start,
                        end,
                        centerline: false,
                    },
                construction,
                ..
            }) => Some((*start, *end, *construction)),
            _ => None,
        };
        let (Some(upper), Some(lower)) = (surface(self.upper), surface(self.lower)) else {
            return broken("a surface is not a cubic spline by control points");
        };
        let Some((leading_edge, chord_end, true)) = line(self.chord) else {
            return broken("the chord is not a construction line");
        };
        let parts = AirfoilParts {
            leading_edge,
            upper,
            lower,
            chord_end,
        };
        if parts.upper[0] != leading_edge || parts.lower[0] != leading_edge {
            return broken("the surfaces and the chord do not start at one point");
        }
        let ends = (parts.lower_end(), parts.upper_end());
        match self.trailing_edge {
            Some(edge) if line(edge) != Some((ends.0, ends.1, false)) || ends.0 == ends.1 => {
                return broken("the trailing edge does not close the surfaces");
            }
            None if ends.0 != ends.1 => {
                return broken("the surfaces do not meet at the trailing edge");
            }
            _ => {}
        }
        if [self.pivot, self.quarter_chord]
            .iter()
            .any(|p| index.point(*p).is_none())
        {
            return broken("a reference point is gone");
        }
        Ok(parts)
    }
}

impl SketchAirfoil<ParamId> {
    /// The section its values give now.
    pub fn section_now(
        &self,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    ) -> Result<AirfoilSection, String> {
        let values = self.section.map_params("", &mut |_, id| value(*id))?;
        AirfoilSection::new(&values)
    }

    /// The definition as inputs of a command: each value its parameter's
    /// name.
    pub fn inputs(
        &self,
        name: &dyn Fn(ParamId) -> String,
    ) -> Result<AirfoilDef<ValueInput>, String> {
        self.section
            .map_params("", &mut |_, id| Ok(ValueInput::Name(name(*id))))
    }
}

/// The control points between the ends of the airfoils' surfaces: theirs
/// alone, more or fewer as the shape needs them.
pub fn inner_control_points<P>(
    airfoils: &[SketchAirfoil<P>],
    index: &EntityIndex<'_>,
) -> BTreeSet<EntityUid> {
    airfoils
        .iter()
        .flat_map(|a| [a.upper, a.lower])
        .filter_map(|c| index.get(c))
        .flat_map(|e| inner_points(&e.kind))
        .collect()
}

/// Refuses a constraint or a dimension on an inner control point of an
/// airfoil (`inner`, [`inner_control_points`]).
pub fn check_named<P>(
    constraints: &[Constraint],
    dimensions: &[Dimension<P>],
    inner: &BTreeSet<EntityUid>,
) -> Result<(), String> {
    if inner.is_empty() {
        return Ok(());
    }
    let named = constraints
        .iter()
        .map(|c| (c.id, c.kind.refs()))
        .chain(dimensions.iter().map(|d| (d.id, d.kind.refs())));
    for (id, refs) in named {
        if let Some(r) = refs.into_iter().find(|r| inner.contains(&r.uid())) {
            return Err(crate::said(
                INNER,
                format!("{id} names {r}, an inner control point of an airfoil"),
            ));
        }
    }
    Ok(())
}

/// The sketch's airfoils drawn where their values put them now, before a
/// solve. Fails in words, with nothing lost, when a value is missing or the
/// values give no valid section.
pub fn follow(
    def: &mut SketchDef,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> Result<(), String> {
    let mut next = def.next_entity().0;
    follow_from(def, &mut next, value)
}

/// [`follow`] with the first entity id that is free, of an edit under way.
pub(crate) fn follow_from(
    def: &mut SketchDef,
    next: &mut u32,
    value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
) -> Result<(), String> {
    for i in 0..def.airfoils.len() {
        let airfoil = def.airfoils[i].clone();
        let section = airfoil.section_now(value)?;
        place(def, &airfoil, &section, next)?;
    }
    Ok(())
}

/// Draws `airfoil` as `section` has it: its points where they belong and
/// fixed there, each surface with the section's control points, the inner
/// ones used again in order, added or removed.
fn place(
    def: &mut SketchDef,
    airfoil: &SketchAirfoil,
    section: &AirfoilSection,
    next: &mut u32,
) -> Result<(), String> {
    let parts = airfoil.parts(&EntityIndex::new(&def.entities))?;
    if airfoil.trailing_edge.is_some() != section.trailing_edge.is_some() {
        return Err(crate::said(
            "the trailing edge of an airfoil has become sharp or is no longer sharp: edit the \
             airfoil to draw it again",
            format!("airfoil {}", airfoil.id),
        ));
    }
    for (surface, control, spline) in [
        (airfoil.upper, &parts.upper, &section.upper),
        (airfoil.lower, &parts.lower, &section.lower),
    ] {
        place_surface(def, surface, control, spline, next);
    }
    for (point, at) in [
        (parts.chord_end, section.chord_end),
        (airfoil.pivot, section.pivot),
        (airfoil.quarter_chord, section.quarter_chord),
    ] {
        set_point(def, point, at);
    }
    Ok(())
}

fn place_surface(
    def: &mut SketchDef,
    surface: EntityUid,
    control: &[EntityUid],
    spline: &Nurbs,
    next: &mut u32,
) {
    let (first, last) = (control[0], control[control.len() - 1]);
    let mut spare = control[1..control.len() - 1].iter().copied();
    let count = spline.control.len();
    let mut placed = Vec::with_capacity(count);
    for (i, at) in spline.control.iter().enumerate() {
        let id = if i == 0 {
            first
        } else if i == count - 1 {
            last
        } else if let Some(id) = spare.next() {
            id
        } else {
            let id = EntityUid(*next);
            *next += 1;
            def.entities.push(Entity::point(id, *at));
            id
        };
        set_point(def, id, *at);
        placed.push(id);
    }
    let surplus: BTreeSet<EntityUid> = spare.collect();
    if !surplus.is_empty() {
        def.entities.retain(|e| !surplus.contains(&e.id));
    }
    if let Some(e) = def.entity_mut(surface) {
        e.kind = kind_of(spline, placed);
    }
}

/// A surface of the sketch through control points of its own.
fn kind_of(spline: &Nurbs, control: Vec<EntityUid>) -> EntityKind {
    EntityKind::Spline {
        degree: spline.degree as u32,
        control,
        weights: Vec::new(),
        knots: spline.knots.clone(),
    }
}

/// Puts point `id` at `at`, fixed.
fn set_point(def: &mut SketchDef, id: EntityUid, at: P2) {
    if let Some(e) = def.entity_mut(id) {
        e.kind = EntityKind::Point { at };
        e.fixed = true;
    }
}

/// What a new or edited airfoil is.
#[derive(Debug, Clone, PartialEq)]
pub struct AirfoilMade {
    pub airfoil: SketchAirfoil,
    pub parts: AirfoilParts,
    /// The largest distance of the exact surfaces from the curves, mm.
    pub deviation: f64,
}

impl SketchEdit<'_> {
    /// The airfoil that draws `id`, one of its curves or points.
    pub fn airfoil_of(&self, id: EntityUid) -> Option<&SketchAirfoil> {
        if self.def.airfoils.is_empty() {
            return None;
        }
        let index = EntityIndex::new(&self.def.entities);
        self.def
            .airfoils
            .iter()
            .find(|a| a.members(&index).contains(&id))
    }

    /// Refuses an edit of the shape, the place or the flags of what an
    /// airfoil draws.
    pub(crate) fn airfoil_editable(&self, id: EntityUid) -> Result<(), String> {
        match self.airfoil_of(id) {
            Some(airfoil) => Err(crate::said(
                FOLLOWS,
                format!(
                    "{} belongs to airfoil {}: change it with sketch.edit_airfoil",
                    self.def
                        .entity(id)
                        .map_or_else(|| id.0.to_string(), |e| e.as_ref().to_string()),
                    airfoil.id
                ),
            )),
            None => Ok(()),
        }
    }

    /// [`SketchEdit::airfoil_editable`] of each of `entities`.
    pub(crate) fn airfoils_editable(&self, entities: &[Ref]) -> Result<(), String> {
        if self.def.airfoils.is_empty() {
            return Ok(());
        }
        entities
            .iter()
            .try_for_each(|r| self.airfoil_editable(r.uid()))
    }

    /// Draws the airfoils where their values put them now.
    pub(crate) fn follow_airfoils(&mut self) -> Result<(), String> {
        if self.def.airfoils.is_empty() {
            return Ok(());
        }
        let params = &*self.params;
        follow_from(&mut self.def, &mut self.next_entity, &mut |id| {
            params
                .value(id)
                .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
        })
    }

    /// Adds an airfoil (`sketch.airfoil`, mitcad#6184): its values become
    /// parameters of the sketch and its curves are drawn from them. Refused
    /// with nothing made when a value is or the section is not valid.
    pub fn airfoil(&mut self, input: &AirfoilDef<ValueInput>) -> Result<AirfoilMade, String> {
        let id = self.constraint_id();
        let owner = self.owner();
        let owner_name = self.owner_name().to_owned();
        let resolved = input
            .resolve(
                self.params,
                owner,
                &owner_name,
                &SketchAirfoil::<ParamId>::slot(id),
                None,
            )
            .map_err(|e| e.to_string())?;
        self.report.parameters.extend(resolved.created);
        let section = resolved.section;
        let leading = self.fixed_point(section.leading_edge);
        let end = |spline: &Nurbs| spline.control[spline.control.len() - 1];
        let upper_end = self.fixed_point(end(&section.upper));
        let lower_end = match section.trailing_edge {
            Some([lower, _]) => self.fixed_point(lower),
            None => upper_end,
        };
        let chord_end = self.fixed_point(section.chord_end);
        let pivot = self.fixed_point(section.pivot);
        let quarter_chord = self.fixed_point(section.quarter_chord);
        // Marks to measure from, not places of the sketch's own: a hole on
        // every point of the sketch leaves them out.
        for mark in [pivot, quarter_chord] {
            if let Some(e) = self.def.entity_mut(mark) {
                e.construction = true;
            }
        }
        let upper = self.surface(&section.upper, leading, upper_end);
        let lower = self.surface(&section.lower, leading, lower_end);
        let trailing_edge = section
            .trailing_edge
            .map(|_| self.add_curve(line(lower_end, upper_end)));
        let chord = self.add_curve(line(leading, chord_end));
        if let Some(e) = self.def.entity_mut(chord) {
            e.construction = true;
        }
        let airfoil = SketchAirfoil {
            id,
            upper,
            lower,
            trailing_edge,
            chord,
            pivot,
            quarter_chord,
            section: resolved.def,
        };
        self.def.airfoils.push(airfoil.clone());
        self.made(airfoil, section.deviation)
    }

    /// Changes an airfoil (`sketch.edit_airfoil`) to the values of `input`:
    /// each keeps its own parameter, and every curve and point its id. Only
    /// a trailing edge that becomes sharp loses its line and the lower
    /// surface's own end, with the constraints and dimensions on them; one
    /// that no longer is sharp gets new ones.
    pub fn edit_airfoil(
        &mut self,
        id: ConstraintUid,
        input: &AirfoilDef<ValueInput>,
    ) -> Result<AirfoilMade, String> {
        let at = self.airfoil_index(id)?;
        let mut airfoil = self.def.airfoils[at].clone();
        let owner = self.owner();
        let owner_name = self.owner_name().to_owned();
        let resolved = input
            .resolve(
                self.params,
                owner,
                &owner_name,
                &SketchAirfoil::<ParamId>::slot(id),
                Some(&airfoil.section),
            )
            .map_err(|e| e.to_string())?;
        self.report.parameters.extend(resolved.created);
        airfoil.section = resolved.def;
        let section = resolved.section;
        let parts = airfoil.parts(&EntityIndex::new(&self.def.entities))?;
        let (upper_end, lower_end) = (parts.upper_end(), parts.lower_end());
        match (airfoil.trailing_edge, section.trailing_edge) {
            (Some(edge), None) => {
                self.end_surface(airfoil.lower, upper_end);
                airfoil.trailing_edge = None;
                self.def.airfoils[at] = airfoil.clone();
                // The point stays, freed, for a curve of the sketch's own
                // drawn from it.
                let mut gone = BTreeSet::from([edge]);
                if self.used_outside(lower_end, &gone) {
                    if let Some(e) = self.def.entity_mut(lower_end) {
                        e.fixed = false;
                    }
                } else {
                    gone.insert(lower_end);
                }
                self.drop_entities(&gone);
            }
            (None, Some([lower, _])) => {
                let end = self.fixed_point(lower);
                self.end_surface(airfoil.lower, end);
                airfoil.trailing_edge = Some(self.add_curve(line(end, upper_end)));
            }
            _ => {}
        }
        self.def.airfoils[at] = airfoil.clone();
        place(&mut self.def, &airfoil, &section, &mut self.next_entity)?;
        self.made(airfoil, section.deviation)
    }

    /// Makes an airfoil ordinary sketch geometry (Convert to Unlinked
    /// Sketch Geometry): its curves and points stay where they are with
    /// their ids, no longer fixed, and its record goes with a note. Its
    /// curves.
    pub fn unlink_airfoil(&mut self, id: ConstraintUid) -> Result<Vec<EntityUid>, String> {
        let at = self.airfoil_index(id)?;
        let airfoil = self.def.airfoils.remove(at);
        let members = airfoil.members(&EntityIndex::new(&self.def.entities));
        for e in &mut self.def.entities {
            if members.contains(&e.id) {
                e.fixed = false;
            }
        }
        self.report
            .notes
            .push(crate::said(UNLINKED, format!("airfoil {id} is unlinked")));
        Ok(airfoil.curves())
    }

    /// Whole airfoils for any of their curves in `entities` (a delete takes
    /// an airfoil whole); their records go. A point a curve of the sketch's
    /// own uses stays with that curve, freed. A point of an airfoil picked
    /// without a curve of it is refused.
    pub(crate) fn whole_airfoils(
        &mut self,
        entities: &mut BTreeSet<EntityUid>,
    ) -> Result<(), String> {
        for airfoil in self.def.airfoils.clone() {
            let members = airfoil.members(&EntityIndex::new(&self.def.entities));
            let Some(picked) = members.iter().find(|m| entities.contains(m)) else {
                continue;
            };
            if !airfoil.curves().iter().any(|c| entities.contains(c)) {
                return Err(crate::said(
                    "the point belongs to an airfoil: delete one of its curves to delete the \
                     airfoil",
                    format!("p{} belongs to airfoil {}", picked.0, airfoil.id),
                ));
            }
            self.take_airfoil(&airfoil, &members, entities);
        }
        Ok(())
    }

    /// [`SketchEdit::whole_airfoils`] when an edit has already decided what
    /// goes: a curve or a point of an airfoil takes it along.
    pub(crate) fn forget_in_airfoils(&mut self, entities: &mut BTreeSet<EntityUid>) {
        for airfoil in self.def.airfoils.clone() {
            let members = airfoil.members(&EntityIndex::new(&self.def.entities));
            if members.iter().any(|m| entities.contains(m)) {
                self.take_airfoil(&airfoil, &members, entities);
            }
        }
    }

    /// Adds what goes with a deleted airfoil to `entities` and drops its
    /// record.
    fn take_airfoil(
        &mut self,
        airfoil: &SketchAirfoil,
        members: &BTreeSet<EntityUid>,
        entities: &mut BTreeSet<EntityUid>,
    ) {
        let curves: BTreeSet<EntityUid> = airfoil.curves().into_iter().collect();
        for m in members {
            if curves.contains(m) || entities.contains(m) || !self.used_outside(*m, &curves) {
                entities.insert(*m);
            } else if let Some(e) = self.def.entity_mut(*m) {
                e.fixed = false;
            }
        }
        self.def.airfoils.retain(|a| a.id != airfoil.id);
        self.report.removed.push(airfoil.id.to_string());
    }

    /// Whether a curve that is not one of `curves` has the point `point`.
    fn used_outside(&self, point: EntityUid, curves: &BTreeSet<EntityUid>) -> bool {
        self.def
            .entities
            .iter()
            .any(|e| !curves.contains(&e.id) && e.kind.points().contains(&point))
    }

    fn airfoil_index(&self, id: ConstraintUid) -> Result<usize, String> {
        self.def
            .airfoils
            .iter()
            .position(|a| a.id == id)
            .ok_or_else(|| {
                crate::said(
                    "the airfoil is no longer in the sketch",
                    format!("airfoil {id} does not exist"),
                )
            })
    }

    fn fixed_point(&mut self, at: P2) -> EntityUid {
        let id = self.id();
        let mut point = Entity::point(id, at);
        point.fixed = true;
        self.push(point)
    }

    /// A surface from `first` to `last`, its inner control points fixed.
    fn surface(&mut self, spline: &Nurbs, first: EntityUid, last: EntityUid) -> EntityUid {
        let mut control = vec![first];
        for at in &spline.control[1..spline.control.len() - 1] {
            // Its own, so not among what the edit reports.
            let mut point = Entity::point(self.id(), *at);
            point.fixed = true;
            control.push(point.id);
            self.def.entities.push(point);
        }
        control.push(last);
        self.add_curve(kind_of(spline, control))
    }

    /// Ends a surface at the point `end`.
    fn end_surface(&mut self, surface: EntityUid, end: EntityUid) {
        if let Some(EntityKind::Spline { control, .. }) =
            self.def.entity_mut(surface).map(|e| &mut e.kind)
            && let Some(last) = control.last_mut()
        {
            *last = end;
        }
    }

    fn made(&self, airfoil: SketchAirfoil, deviation: f64) -> Result<AirfoilMade, String> {
        let parts = airfoil.parts(&EntityIndex::new(&self.def.entities))?;
        Ok(AirfoilMade {
            airfoil,
            parts,
            deviation,
        })
    }
}

fn line(start: EntityUid, end: EntityUid) -> EntityKind {
    EntityKind::Line {
        start,
        end,
        centerline: false,
    }
}
