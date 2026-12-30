// SPDX-License-Identifier: MIT
//! Measured Parameter (mitcad#4708, GitHub #1590; `reference/construction-measure.md`,
//! "Measured Parameter"): one value of what Measure measures, kept at its
//! place in the timeline in the feature's own read-only parameter (kind
//! reference), which the features after it use by name. The picks are as
//! Measure takes them: faces, edges, vertices, bodies, construction
//! geometry and the origin's planes, axes and point, also of occurrences
//! (each placed in the feature's component through the placements at this
//! point of the timeline). One value of the picks: the Length of an edge,
//! the Total length of several, the Area of a face (a body's surface area),
//! the Total area of several faces, the Volume of a body, the Diameter or
//! Radius of a round edge or face; between a pick and a second one their
//! Distance (two parallel planes: across them; else the closest), their
//! Minimum distance or their Angle, and as Measure's Main Distance gives
//! them (mitcad#5597) their Axis distance or their Maximum distance (two
//! round picks' farthest points across their parallel axes). Of several
//! faces (mitcad#5629, as Measure's Selection 1 holds them) their
//! boundary's length, its outer loop's or its holes' loops' (`boundary.rs`);
//! of one face (mitcad#6005) the same three as Measure's Total boundary
//! length, Outer and Inner of the face give them (the kernel's `measure`);
//! of a sheet-metal body its Flat Pattern's boundary length, outer or
//! inner, the developed blank's at this point of the timeline. Of a point
//! (mitcad#6005: a vertex, a construction point or the origin) its X, Y or
//! Z; between a pick and a second one the Δx, Δy or Δz from the first to
//! the second of the points their distance is measured between (the
//! Distance's, or as Measure's Main Distance chose them, the Axis
//! distance's or the Maximum distance's). Instead of picks, a Wing or a Wing
//! Structure gives its span, areas, counts, mass and center of gravity
//! (mitcad#7785, `wing_values.rs`).
//!
//! A pick that is gone, or a value its picks do not give, fails the
//! feature, and the parameter keeps its last value (as a bound length's,
//! `bound_length.rs`, which this follows).

use mitcad_model_leaves::features::measured_parameter::boundary;

use serde::{Deserialize, Serialize};

use super::bound_length::path_placement;
use super::geom_ref::{GeomRef, Want};
use super::joint::OccurrencePath;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureDef, FeatureInfo,
    FeatureOutput, RecomputeRole, References, wing_values,
};
use crate::analysis::{Measurement, Selection};
use crate::constraints::ANGULAR;
use crate::datum::{
    CurveGeometry, Datum, DatumAxis, DatumKind, DatumPlane, DatumPoint, OriginDatum,
    SurfaceGeometry, Vec3,
};
use crate::expr::{Dims, ParamKind, Unit};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::measure_axes;
use crate::parameters::{ParamId, Parameters};
use crate::topo::{FaceName, TopoName};
use crate::transform::Transform;

/// The size of the shape a plane, axis or point is measured on, as the
/// `measure` query's (millimetres).
const DATUM_EXTENT: f64 = 1e5;

/// Directions closer than this (sine of their angle) are parallel.
const PARALLEL: f64 = 1e-9;

/// One pick: geometry, and the occurrence path from the feature's
/// component to the component it is of (empty: the feature's own).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeasuredPick {
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    pub geometry: GeomRef,
}

/// Which value of Measure's result the parameter keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasuredValue {
    /// One edge's length.
    Length,
    /// The lengths of the picked edges added together.
    TotalLength,
    /// One face's area, or a body's surface area.
    Area,
    /// The areas of the picked faces added together.
    TotalArea,
    /// One body's volume.
    Volume,
    /// A round edge's or face's diameter.
    Diameter,
    /// A round edge's or face's radius.
    Radius,
    /// Between the pick and the second one: across two parallel planes,
    /// else the closest distance.
    Distance,
    /// Between the pick and the second one: the closest distance.
    MinimumDistance,
    /// Between the pick and the second one: the angle of their planes,
    /// lines or axes.
    Angle,
    /// Between the pick and the second one, an axis on one side at least
    /// (a round face, a circular edge, an axis): the distance of that
    /// axis from the other side's axis, line, point or parallel plane, as
    /// Measure's Axis distance (mitcad#5597).
    AxisDistance,
    /// Between two round picks with parallel axes (cylindrical faces,
    /// circles or arcs): their farthest points across the axes, as
    /// Measure's Maximum distance (mitcad#5597).
    MaximumDistance,
    /// The boundary of the picked faces: the edges that bound one of them
    /// alone, added together, as Measure's Boundary length of several
    /// faces (mitcad#5629).
    BoundaryLength,
    /// That boundary's outer loop alone, as Measure's Outer of several
    /// faces.
    OuterBoundary,
    /// That boundary's other loops (the holes') added together, as
    /// Measure's Inner of several faces.
    InnerBoundary,
    /// A sheet-metal body's Flat Pattern: the developed blank's outer
    /// boundary and all its holes and cut-outs added together, as
    /// Measure's Total boundary length of the body's Flat Pattern
    /// (mitcad#5629).
    FlatTotal,
    /// The Flat Pattern's outer boundary alone, as Measure's Outer.
    FlatOuter,
    /// The Flat Pattern's holes and cut-outs added together, as Measure's
    /// Inner.
    FlatInner,
    /// A point's X in the feature's coordinates, as Measure's X of a
    /// vertex, a construction point or the origin (mitcad#6005).
    X,
    /// A point's Y, as Measure's Y.
    Y,
    /// A point's Z, as Measure's Z.
    Z,
    /// Between the pick and the second one: the X of the second of the
    /// points their distance is measured between minus the first's, as
    /// Measure's Δx (mitcad#6005); which distance, `along` says.
    Dx,
    /// The same along Y, as Measure's Δy.
    Dy,
    /// The same along Z, as Measure's Δz.
    Dz,
    // Of `wing`, a Wing or a Wing Structure (mitcad#7785); the conventions
    // are in `wing_values.rs`.
    /// The projected span with the wingtips, of the halves the wing has.
    Wingspan,
    /// The panels' area seen from above, of the halves the wing has.
    PlanformArea,
    /// Of the whole symmetric wing's panels: no unit.
    AspectRatio,
    /// Of the panels.
    MeanAerodynamicChord,
    // Of a Wing Structure alone.
    /// A plain number.
    RibCount,
    /// The spars' axes added together.
    SparLength,
    /// The structure's bodies' volume, each once.
    StructureVolume,
    /// Kilograms as a plain number.
    StructureMass,
    CenterOfGravityX,
    CenterOfGravityY,
    CenterOfGravityZ,
}

/// Which of a pair's distances Δx, Δy and Δz are the components of
/// (mitcad#6005): Measure's Main Distance. The Distance (across two
/// parallel planes, else the closest one), the Axis distance or the
/// Maximum distance; each from its point on the first pick to its point on
/// the second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeltaAlong {
    #[default]
    Distance,
    AxisDistance,
    MaximumDistance,
}

impl DeltaAlong {
    pub fn is_distance(&self) -> bool {
        *self == Self::Distance
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Distance => "distance",
            Self::AxisDistance => "axis_distance",
            Self::MaximumDistance => "maximum_distance",
        }
    }
}

/// Which part of a boundary a value is: all its loops, the outer one or
/// the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoundaryPart {
    Total,
    Outer,
    Inner,
}

impl BoundaryPart {
    fn of(self, total: f64, outer: f64, inner: f64) -> f64 {
        match self {
            Self::Total => total,
            Self::Outer => outer,
            Self::Inner => inner,
        }
    }
}

impl MeasuredValue {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::TotalLength => "total_length",
            Self::Area => "area",
            Self::TotalArea => "total_area",
            Self::Volume => "volume",
            Self::Diameter => "diameter",
            Self::Radius => "radius",
            Self::Distance => "distance",
            Self::MinimumDistance => "minimum_distance",
            Self::Angle => "angle",
            Self::AxisDistance => "axis_distance",
            Self::MaximumDistance => "maximum_distance",
            Self::BoundaryLength => "boundary_length",
            Self::OuterBoundary => "outer_boundary",
            Self::InnerBoundary => "inner_boundary",
            Self::FlatTotal => "flat_total",
            Self::FlatOuter => "flat_outer",
            Self::FlatInner => "flat_inner",
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
            Self::Dx => "dx",
            Self::Dy => "dy",
            Self::Dz => "dz",
            Self::Wingspan => "wingspan",
            Self::PlanformArea => "planform_area",
            Self::AspectRatio => "aspect_ratio",
            Self::MeanAerodynamicChord => "mean_aerodynamic_chord",
            Self::RibCount => "rib_count",
            Self::SparLength => "spar_length",
            Self::StructureVolume => "structure_volume",
            Self::StructureMass => "structure_mass",
            Self::CenterOfGravityX => "center_of_gravity_x",
            Self::CenterOfGravityY => "center_of_gravity_y",
            Self::CenterOfGravityZ => "center_of_gravity_z",
        }
    }

    /// The values of a Wing or a Wing Structure (mitcad#7785), those that
    /// only a structure has last.
    pub const OF_WING: [Self; 11] = [
        Self::Wingspan,
        Self::PlanformArea,
        Self::AspectRatio,
        Self::MeanAerodynamicChord,
        Self::RibCount,
        Self::SparLength,
        Self::StructureVolume,
        Self::StructureMass,
        Self::CenterOfGravityX,
        Self::CenterOfGravityY,
        Self::CenterOfGravityZ,
    ];

    /// Whether it is a wing's instead of picked geometry's.
    pub fn of_wing(self) -> bool {
        Self::OF_WING.contains(&self)
    }

    /// Whether only a Wing Structure has it.
    pub fn of_structure(self) -> bool {
        Self::OF_WING[4..].contains(&self)
    }

    /// Why a Wing alone does not have it.
    pub(super) fn needs_structure(self) -> String {
        format!(
            "a wing alone has no {}: choose a Wing Structure",
            self.noun()
        )
    }

    /// The axis of a point's coordinate (mitcad#6005): 0, 1 or 2 for X, Y
    /// or Z; None for any other value.
    fn coordinate(self) -> Option<usize> {
        match self {
            Self::X => Some(0),
            Self::Y => Some(1),
            Self::Z => Some(2),
            _ => None,
        }
    }

    /// The axis of a pair's component (mitcad#6005): 0, 1 or 2 for Δx, Δy
    /// or Δz; None for any other value.
    fn delta(self) -> Option<usize> {
        match self {
            Self::Dx => Some(0),
            Self::Dy => Some(1),
            Self::Dz => Some(2),
            _ => None,
        }
    }

    /// The part of the picked faces' boundary it is (mitcad#5629); None
    /// for any other value.
    fn face_set_part(self) -> Option<BoundaryPart> {
        match self {
            Self::BoundaryLength => Some(BoundaryPart::Total),
            Self::OuterBoundary => Some(BoundaryPart::Outer),
            Self::InnerBoundary => Some(BoundaryPart::Inner),
            _ => None,
        }
    }

    /// The part of a sheet-metal body's Flat Pattern boundary it is
    /// (mitcad#5629); None for any other value.
    fn flat_part(self) -> Option<BoundaryPart> {
        match self {
            Self::FlatTotal => Some(BoundaryPart::Total),
            Self::FlatOuter => Some(BoundaryPart::Outer),
            Self::FlatInner => Some(BoundaryPart::Inner),
            _ => None,
        }
    }

    /// What it is: a length, an area, a volume or an angle; a ratio, a
    /// count and a mass are plain numbers.
    pub fn dims(self) -> Dims {
        match self {
            Self::Area | Self::TotalArea | Self::PlanformArea => Dims::AREA,
            Self::Volume | Self::StructureVolume => Dims::VOLUME,
            Self::AspectRatio | Self::RibCount | Self::StructureMass => Dims::NONE,
            Self::Angle => Dims::ANGLE,
            _ => Dims::LENGTH,
        }
    }

    /// Whether it is measured between the picks and a second pick.
    pub fn between(self) -> bool {
        matches!(
            self,
            Self::Distance
                | Self::MinimumDistance
                | Self::Angle
                | Self::AxisDistance
                | Self::MaximumDistance
                | Self::Dx
                | Self::Dy
                | Self::Dz
        )
    }

    /// Whether several picks are added together (a face set's boundary:
    /// several faces together).
    pub fn totals(self) -> bool {
        matches!(self, Self::TotalLength | Self::TotalArea) || self.face_set_part().is_some()
    }

    /// Its name without an article, for messages ("the face has no length").
    fn noun(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::TotalLength => "total length",
            Self::Area => "area",
            Self::TotalArea => "total area",
            Self::Volume => "volume",
            Self::Diameter => "diameter",
            Self::Radius => "radius",
            Self::Distance => "distance",
            Self::MinimumDistance => "minimum distance",
            Self::Angle => "angle",
            Self::AxisDistance => "axis distance",
            Self::MaximumDistance => "maximum distance",
            Self::BoundaryLength => "boundary length",
            Self::OuterBoundary => "outer boundary length",
            Self::InnerBoundary => "inner boundary length",
            Self::FlatTotal => "Flat Pattern boundary length",
            Self::FlatOuter => "Flat Pattern outer boundary length",
            Self::FlatInner => "Flat Pattern inner boundary length",
            Self::X => "X coordinate",
            Self::Y => "Y coordinate",
            Self::Z => "Z coordinate",
            Self::Dx => "Δx",
            Self::Dy => "Δy",
            Self::Dz => "Δz",
            Self::Wingspan => "span",
            Self::PlanformArea => "planform area",
            Self::AspectRatio => "aspect ratio",
            Self::MeanAerodynamicChord => "mean aerodynamic chord",
            Self::RibCount => "rib count",
            Self::SparLength => "spar length",
            Self::StructureVolume => "structure volume",
            Self::StructureMass => "structure mass",
            Self::CenterOfGravityX | Self::CenterOfGravityY | Self::CenterOfGravityZ => {
                "center of gravity"
            }
        }
    }

    /// Its words, for messages.
    fn words(self) -> &'static str {
        match self {
            Self::Length => "a length",
            Self::TotalLength => "a total length",
            Self::Area => "an area",
            Self::TotalArea => "a total area",
            Self::Volume => "a volume",
            Self::Diameter => "a diameter",
            Self::Radius => "a radius",
            Self::Distance => "a distance",
            Self::MinimumDistance => "a minimum distance",
            Self::Angle => "an angle",
            Self::AxisDistance => "an axis distance",
            Self::MaximumDistance => "a maximum distance",
            Self::BoundaryLength => "a boundary length",
            Self::OuterBoundary => "an outer boundary length",
            Self::InnerBoundary => "an inner boundary length",
            Self::FlatTotal => "a Flat Pattern boundary length",
            Self::FlatOuter => "a Flat Pattern outer boundary length",
            Self::FlatInner => "a Flat Pattern inner boundary length",
            Self::X => "an X coordinate",
            Self::Y => "a Y coordinate",
            Self::Z => "a Z coordinate",
            Self::Dx => "a Δx",
            Self::Dy => "a Δy",
            Self::Dz => "a Δz",
            Self::Wingspan => "a span",
            Self::PlanformArea => "a planform area",
            Self::AspectRatio => "an aspect ratio",
            Self::MeanAerodynamicChord => "a mean aerodynamic chord",
            Self::RibCount => "a rib count",
            Self::SparLength => "a spar length",
            Self::StructureVolume => "a structure volume",
            Self::StructureMass => "a structure mass",
            Self::CenterOfGravityX | Self::CenterOfGravityY | Self::CenterOfGravityZ => {
                "a center of gravity"
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeasuredParameterDef<P = ParamId> {
    /// The feature's own reference parameter, set to the value measured.
    pub parameter: P,
    pub value: MeasuredValue,
    /// Measure's Selection 1: one pick, or several edges or faces for a
    /// total. None for a value of a wing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<MeasuredPick>,
    /// Measure's Selection 2, for a distance or an angle.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub second: Vec<MeasuredPick>,
    /// Δx, Δy and Δz (mitcad#6005): the distance whose points they are
    /// the components of, as Measure's Main Distance chose it.
    #[serde(default, skip_serializing_if = "DeltaAlong::is_distance")]
    pub along: DeltaAlong,
    /// The Wing or the Wing Structure a value of a wing is measured of
    /// (mitcad#7785), a feature of the same component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing: Option<FeatureUid>,
}

impl<P> MeasuredParameterDef<P> {
    pub const TYPE: &'static str = "measured_parameter";
    pub const BASE_NAME: &'static str = "MeasuredParameter";

    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<MeasuredParameterDef<Q>, E> {
        Ok(MeasuredParameterDef {
            parameter: f("parameter", &self.parameter)?,
            value: self.value,
            picks: self.picks.clone(),
            second: self.second.clone(),
            along: self.along,
            wing: self.wing,
        })
    }

    /// Every pick, the second ones after the first.
    pub fn all_picks(&self) -> impl Iterator<Item = &MeasuredPick> {
        self.picks.iter().chain(&self.second)
    }

    /// Every pick, to follow occurrences and geometry that change.
    pub fn all_picks_mut(&mut self) -> impl Iterator<Item = &mut MeasuredPick> {
        self.picks.iter_mut().chain(&mut self.second)
    }
}

/// The unit the parameter of `value` shows: the document's length unit
/// (and its powers for an area and a volume), its angle unit for an angle.
pub(crate) fn value_unit(value: MeasuredValue, params: &Parameters) -> Unit {
    let context = params.context();
    Unit::in_defaults(
        value.dims(),
        context.default_length_unit,
        context.default_angle_unit,
    )
    .unwrap_or(Unit::MM)
}

/// A measured parameter's parameter is its own reference, as a bound
/// length's: the value a new one is given (`total_length1 = 389.1 mm`)
/// makes a dimension of the feature, which becomes the reference. A value
/// of another kind than before (an area instead of a length) takes the
/// unit of its kind; the recompute then sets its value.
pub(crate) fn settle_parameter(
    params: &mut Parameters,
    def: &MeasuredParameterDef,
    owner: FeatureUid,
) -> Result<(), String> {
    let id = def.parameter;
    if params.owner(id) != Some(owner) {
        return Err(format!(
            "parameter: a measured parameter sets a parameter of its own; give a new name and \
             its first value (“name = value”), not “{}”",
            params.name(id)
        ));
    }
    let unit = value_unit(def.value, params);
    let current = params.get(id).map(|p| p.unit());
    if current.is_some_and(|u| u.dims() != unit.dims()) {
        params.set_kind(id, ParamKind::Model);
        params
            .update(id, &crate::expr::value_to_expression(0.0, unit), unit)
            .map_err(|e| format!("parameter: {e}"))?;
    }
    params.set_kind(id, ParamKind::Reference);
    Ok(())
}

impl FeatureInfo for MeasuredParameterDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for pick in self.all_picks() {
            pick.geometry.add_to(&mut references);
        }
        references.features.extend(self.wing);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.value.of_wing() {
            return self.check_wing(ctx);
        }
        if self.wing.is_some() {
            return Err(format!(
                "wing: {} is measured on picks, not on a wing",
                self.value.words()
            ));
        }
        if self.picks.is_empty() {
            return Err("picks: pick what to measure".to_owned());
        }
        let several = self.picks.len() > 1;
        if self.value.between() {
            if several || self.second.len() != 1 {
                return Err(format!(
                    "{} is measured between one pick and one second pick",
                    self.value.words()
                ));
            }
        } else {
            if !self.second.is_empty() {
                return Err(format!(
                    "{} is measured on the picks alone, without a second pick",
                    self.value.words()
                ));
            }
            if several && !self.value.totals() {
                return Err(format!(
                    "{} is measured on one pick; several are added together as a total length, \
                     a total area or a boundary length",
                    self.value.words()
                ));
            }
        }
        // A face set's boundary of faces (mitcad#5629), a Flat Pattern's
        // of a body.
        let noun = self.value.noun();
        if self.value.face_set_part().is_some()
            && let Some(other) = self
                .picks
                .iter()
                .find(|p| !matches!(p.geometry, GeomRef::Face { .. }))
        {
            return Err(other
                .geometry
                .error(|what| format!("{what} has no {noun}: pick faces")));
        }
        // One Replace Component found no match for is marked on a face no
        // face is: the parameter stays and fails on it (mitcad#7062).
        let lost = self.picks[0].geometry.is_marked();
        if self.value.flat_part().is_some()
            && !lost
            && !matches!(self.picks[0].geometry, GeomRef::Body(_))
        {
            return Err(self.picks[0]
                .geometry
                .error(|what| format!("{what} has no {noun}: pick a sheet-metal body")));
        }
        // A point's X, Y or Z (mitcad#6005), and the distance Δx, Δy and Δz
        // follow.
        if self.value.coordinate().is_some() && !lost && !point_pick(ctx, &self.picks[0].geometry) {
            return Err(self.picks[0].geometry.error(|what| {
                format!("{what} has no {noun}: pick a vertex, a construction point or the origin")
            }));
        }
        if !self.along.is_distance() && self.value.delta().is_none() {
            return Err(format!(
                "along: {} is measured without the points of a distance; only Δx, Δy and Δz \
                 follow the axis distance or the maximum distance",
                self.value.words()
            ));
        }
        let picks: Vec<&MeasuredPick> = self.all_picks().collect();
        for (i, pick) in picks.iter().enumerate() {
            // Two lost picks are marked on the same face (mitcad#7062).
            if picks[..i].contains(pick) && !pick.geometry.is_marked() {
                return Err(pick
                    .geometry
                    .error(|what| format!("{what} is picked twice")));
            }
            check_pick(ctx, &pick.geometry)?;
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its value has no stored form.
        false
    }

    fn role(&self) -> RecomputeRole {
        RecomputeRole::Barrier
    }
}

impl MeasuredParameterDef {
    /// A value of a wing (mitcad#7785) names the wing and picks nothing.
    fn check_wing(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if !self.picks.is_empty() || !self.second.is_empty() || !self.along.is_distance() {
            return Err(format!(
                "{} is a wing's: it takes no picks",
                self.value.words()
            ));
        }
        let uid = self
            .wing
            .ok_or_else(|| format!("wing: {}", wing_values::NO_WING))?;
        match &ctx.feature(uid)?.def {
            FeatureDef::WingStructure(_) => Ok(()),
            FeatureDef::Wing(_) if self.value.of_structure() => Err(self.value.needs_structure()),
            FeatureDef::Wing(_) => Ok(()),
            _ => Err(format!("wing: {}", wing_values::NO_WING)),
        }
    }
}

/// Whether a pick is a point Measure shows the X, Y and Z of (mitcad#6005):
/// a vertex, a construction point or the origin.
fn point_pick(ctx: &CheckContext<'_>, geometry: &GeomRef) -> bool {
    match geometry {
        GeomRef::Vertex { .. } | GeomRef::Origin(OriginDatum::Origin) => true,
        GeomRef::Datum(uid) => ctx.feature(*uid).is_ok_and(|entry| {
            super::construction::datum_kind(&entry.def) == Some(DatumKind::Point)
        }),
        _ => false,
    }
}

/// What a pick may be: what Measure measures in the design.
fn check_pick(ctx: &CheckContext<'_>, geometry: &GeomRef) -> Result<(), String> {
    match geometry {
        GeomRef::Face { .. } => geometry.check(ctx, Want::Face),
        GeomRef::Edge { .. } => geometry.check(ctx, Want::EdgeOrFace),
        GeomRef::Vertex { .. } => geometry.check(ctx, Want::Point),
        GeomRef::Body(_) => geometry.check(ctx, Want::Tool),
        GeomRef::Origin(_) => Ok(()),
        GeomRef::Datum(uid) => {
            let entry = ctx.feature(*uid)?;
            if super::construction::datum_kind(&entry.def).is_some() {
                Ok(())
            } else {
                Err(format!(
                    "{} ({uid}) is not construction geometry",
                    entry.name
                ))
            }
        }
        _ => Err(geometry.error(|what| {
            format!(
                "{what} cannot be measured here: pick a face, an edge, a vertex, a body, or a \
                 plane, an axis or a point"
            )
        })),
    }
}

/// A pick's plane, line or point in the feature's coordinates: for the
/// distance across two parallel planes and for angles.
#[derive(Debug, Clone, Copy)]
enum Element {
    Plane { origin: Vec3, normal: Vec3 },
    Line { direction: Vec3 },
    Point,
}

/// A pick resolved: the shape it is measured on, its name there, and what
/// places that shape in the feature's coordinates.
struct Picked<S> {
    shape: S,
    name: Option<TopoName>,
    placement: Transform,
    element: Option<Element>,
    /// A datum's plane, axis or point as Measure's axes take it
    /// (mitcad#5597); a face's, edge's or vertex's is asked when needed
    /// ([`Picked::axes`]).
    datum: Option<measure_axes::Element>,
}

impl<S> Picked<S> {
    fn selection(&self) -> Selection<'_, S> {
        Selection {
            shape: &self.shape,
            name: self.name.as_ref(),
        }
    }

    /// Its plane, axis, line or point as the `measure` query takes it for
    /// the axis distance (mitcad#5597), in the feature's coordinates; None
    /// for a body or geometry with none.
    fn axes<K: Kernel<Shape = S>>(&self, kernel: &K) -> Option<measure_axes::Element> {
        match &self.name {
            Some(name) => measure_axes::element_of(kernel, &self.shape, name)
                .and_then(|element| measure_axes::moved_element(&element, &self.placement)),
            None => self.datum,
        }
    }

    /// Its cylinder or circle as the Maximum distance takes it
    /// (mitcad#5597); None for any other pick.
    fn round<K: Kernel<Shape = S>>(&self, kernel: &K) -> Option<measure_axes::RoundPick<S>> {
        measure_axes::round_pick(kernel, &self.shape, self.name.as_ref()?, &self.placement)
    }
}

/// A datum moved by `t`.
fn placed_datum(datum: Datum, t: &Transform) -> Datum {
    match datum {
        Datum::Plane(p) => Datum::Plane(DatumPlane {
            origin: t.apply_point(p.origin),
            x_axis: t.apply_vector(p.x_axis),
            y_axis: t.apply_vector(p.y_axis),
        }),
        Datum::Axis(a) => Datum::Axis(DatumAxis {
            origin: t.apply_point(a.origin),
            direction: t.apply_vector(a.direction),
        }),
        Datum::Point(p) => Datum::Point(DatumPoint {
            point: t.apply_point(p.point),
        }),
    }
}

/// That a pick is gone: the person reads its words, agents its name and
/// why, its place painted.
fn gone(geometry: &GeomRef, why: &str) -> String {
    let error =
        crate::notice::FeatureError::new(format!("{} to measure is gone", geometry.words()))
            .with_detail(format!("{geometry} to measure is gone: {why}"));
    match geometry.place() {
        Some(place) => error.at(place),
        None => error,
    }
    .text()
}

/// Resolves a pick at this point of the timeline.
fn pick<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    pick: &MeasuredPick,
) -> Result<Picked<K::Shape>, String> {
    let kernel = ctx.kernel;
    let geometry = &pick.geometry;
    let (at, placement) = path_placement(ctx, &pick.occurrence)?;
    let datum = |datum: Datum| -> Result<Picked<K::Shape>, String> {
        let datum = placed_datum(datum, &placement);
        let shape = kernel
            .datum_shape(&datum, DATUM_EXTENT)
            .map_err(|e| format!("{geometry}: {e}"))?;
        let element = match datum {
            Datum::Plane(p) => Element::Plane {
                origin: p.origin,
                normal: p.normal(),
            },
            Datum::Axis(a) => Element::Line {
                direction: a.direction,
            },
            Datum::Point(_) => Element::Point,
        };
        Ok(Picked {
            shape,
            name: None,
            placement: Transform::IDENTITY,
            element: Some(element),
            datum: measure_axes::datum_element(&datum),
        })
    };
    match geometry {
        GeomRef::Origin(origin) => datum(origin.datum()),
        GeomRef::Datum(uid) => {
            let found = ctx.datum(*uid).map_err(|e| gone(geometry, &e))?;
            datum(found)
        }
        GeomRef::Face { body, face } => {
            let shape = ctx.body_in(at, *body).map_err(|e| gone(geometry, &e))?;
            // A face a sketch change renamed is found by its likeness, as
            // the other features find theirs (`renamed.rs`).
            let face =
                match super::renamed::find_face_in(kernel, &shape, ctx.cut_walls_on(*body), face) {
                    Ok(Some(found)) => found,
                    Ok(None) => face.clone(),
                    Err(lost) => {
                        return Err(lost.message(|| gone(geometry, "no face is like it")));
                    }
                };
            let element = match kernel.face_geometry(&shape, &face) {
                Ok(SurfaceGeometry::Plane { origin, normal }) => Some(Element::Plane {
                    origin: placement.apply_point(origin),
                    normal: placement.apply_vector(normal),
                }),
                Ok(SurfaceGeometry::Cylinder { axis, .. } | SurfaceGeometry::Cone { axis, .. }) => {
                    Some(Element::Line {
                        direction: placement.apply_vector(axis),
                    })
                }
                _ => None,
            };
            Ok(Picked {
                shape,
                name: Some(TopoName::Face(face)),
                placement,
                element,
                datum: None,
            })
        }
        GeomRef::Edge { body, edge } => {
            let shape = ctx.body_in(at, *body).map_err(|e| gone(geometry, &e))?;
            let edge =
                match super::renamed::find_edge_in(kernel, &shape, ctx.cut_walls_on(*body), edge) {
                    Ok(Some(found)) => found,
                    Ok(None) => edge.clone(),
                    Err(lost) => {
                        return Err(lost.message(|| gone(geometry, "no edge is like it")));
                    }
                };
            let element = match kernel.edge_geometry(&shape, &edge) {
                Ok(CurveGeometry::Line { start, end }) => Some(Element::Line {
                    direction: placement.apply_vector(mitcad_vec3::sub(end, start)),
                }),
                Ok(CurveGeometry::Circle { normal, .. }) => Some(Element::Line {
                    direction: placement.apply_vector(normal),
                }),
                _ => None,
            };
            Ok(Picked {
                shape,
                name: Some(TopoName::Edge(edge)),
                placement,
                element,
                datum: None,
            })
        }
        GeomRef::Vertex { body, vertex } => {
            let shape = ctx.body_in(at, *body).map_err(|e| gone(geometry, &e))?;
            Ok(Picked {
                shape,
                name: Some(TopoName::Vertex(vertex.clone())),
                placement,
                element: Some(Element::Point),
                datum: None,
            })
        }
        GeomRef::Body(body) => {
            let shape = ctx.body_in(at, *body).map_err(|e| gone(geometry, &e))?;
            Ok(Picked {
                shape,
                name: None,
                placement,
                element: None,
                datum: None,
            })
        }
        other => Err(other.error(|what| {
            format!(
                "{what} cannot be measured here: pick a face, an edge, a vertex, a body, or a \
                 plane, an axis or a point"
            )
        })),
    }
}

/// One pick measured alone, as the `measure` query measures it: on its
/// body's own shape when a rigid motion places it (sizes stay), else on a
/// placed copy.
fn measure_alone<K: Kernel>(
    kernel: &K,
    picked: &Picked<K::Shape>,
    geometry: &GeomRef,
) -> Result<Measurement, String> {
    let failed = |e: crate::kernel::KernelError| {
        geometry.error(|what| format!("{what} could not be measured ({e})"))
    };
    if picked.placement.is_rigid() {
        return kernel.measure(&picked.selection()).map_err(failed);
    }
    let placed = kernel
        .transform_shape(&picked.shape, &picked.placement, None)
        .map_err(failed)?;
    kernel
        .measure(&Selection {
            shape: &placed,
            name: picked.name.as_ref(),
        })
        .map_err(failed)
}

/// The angle of two directions as Measure gives it: of two planes their
/// normals' (0 to π); of two lines, or a line and a plane, the acute one.
fn angle_between(a: Element, b: Element) -> Option<f64> {
    use mitcad_vec3::{dot, unit};
    let acute = |u: Vec3, v: Vec3| {
        let (u, v) = (unit(u)?, unit(v)?);
        Some(dot(u, v).abs().clamp(0.0, 1.0).acos())
    };
    match (a, b) {
        (Element::Plane { normal: n, .. }, Element::Plane { normal: m, .. }) => {
            let (n, m) = (unit(n)?, unit(m)?);
            Some(dot(n, m).clamp(-1.0, 1.0).acos())
        }
        (Element::Line { direction: u }, Element::Line { direction: v }) => acute(u, v),
        (Element::Line { direction }, Element::Plane { normal, .. })
        | (Element::Plane { normal, .. }, Element::Line { direction }) => {
            Some(std::f64::consts::FRAC_PI_2 - acute(direction, normal)?)
        }
        _ => None,
    }
}

/// The distance across two parallel planes; None for anything else.
fn plane_offset(a: Element, b: Element) -> Option<f64> {
    use mitcad_vec3::{cross, dot, norm, sub, unit};
    let (
        Element::Plane {
            origin: pa,
            normal: na,
        },
        Element::Plane {
            origin: pb,
            normal: nb,
        },
    ) = (a, b)
    else {
        return None;
    };
    let (na, nb) = (unit(na)?, unit(nb)?);
    (norm(cross(na, nb)) <= PARALLEL).then(|| dot(sub(pb, pa), na).abs())
}

/// The points of the distance across two parallel planes as the `measure`
/// query gives them as its `main_points` (mitcad#6005, for Δx, Δy and Δz):
/// where the finite faces overlap (their closest distance `minimum` is the
/// gap) from the closest point on the first, `on_a`, else from the first
/// plane's middle, to its foot on the second plane. None unless both are
/// planes parallel within the query's angle.
fn plane_gap_points(
    a: &measure_axes::Element,
    b: &measure_axes::Element,
    minimum: f64,
    on_a: Vec3,
) -> Option<[Vec3; 2]> {
    use mitcad_vec3::{add_scaled, cross, dot, norm, sub, unit};
    let (
        measure_axes::Element::Plane {
            origin: pa,
            normal: na,
        },
        measure_axes::Element::Plane {
            origin: pb,
            normal: nb,
        },
    ) = (a, b)
    else {
        return None;
    };
    let (na, nb) = (unit(*na)?, unit(*nb)?);
    if norm(cross(na, nb)) > ANGULAR.sin() {
        return None;
    }
    let offset = dot(sub(*pb, *pa), na).abs();
    let from = if (minimum - offset).abs() <= 1e-6 {
        on_a
    } else {
        *pa
    };
    let foot = add_scaled(from, nb, -dot(sub(from, *pb), nb));
    Some([from, foot])
}

/// One face's Total boundary length, Outer or Inner (mitcad#6005), as
/// Measure's rows of the face give them: the kernel's `measure` of the face
/// (its outer boundary and its holes' apart where it has holes, planar or
/// curved, `Measurement::outer_boundary_length`); a face without holes is
/// all outer boundary, its Inner 0.
fn one_face_length<K: Kernel>(
    kernel: &K,
    picked: &Picked<K::Shape>,
    geometry: &GeomRef,
    part: BoundaryPart,
    noun: &str,
) -> Result<f64, String> {
    let not_given = || geometry.error(|what| format!("{what} has no {noun}"));
    if !matches!(geometry, GeomRef::Face { .. }) {
        return Err(not_given());
    }
    let measured = measure_alone(kernel, picked, geometry)?;
    let Some(total) = measured.boundary_length.filter(|v| v.is_finite()) else {
        return Err(not_given());
    };
    let (outer, inner) = measured
        .outer_boundary_length
        .zip(measured.inner_boundary_length)
        .unwrap_or((total, 0.0));
    Ok(part.of(total, outer, inner))
}

impl MeasuredParameterDef {
    /// The value its picks give at this point of the timeline.
    fn measure<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<f64, String> {
        if self.value.of_wing() {
            let wing = self.wing.ok_or(wing_values::NO_WING)?;
            return wing_values::measure(ctx, wing, self.value);
        }
        let kernel = ctx.kernel;
        let mut picked = Vec::with_capacity(self.picks.len());
        for p in &self.picks {
            picked.push(pick(ctx, p)?);
        }
        let not_given = |geometry: &GeomRef| {
            geometry.error(|what| format!("{what} has no {}", self.value.noun()))
        };
        if self.value.between() {
            let second = self
                .second
                .first()
                .ok_or("a distance or an angle needs a second pick")?;
            let other = pick(ctx, second)?;
            let first = &picked[0];
            // Measure's Axis and Maximum distances (mitcad#5597): worked
            // out as the `measure` query works them out (`measure_axes`),
            // each pick placed in the feature's coordinates; their points
            // for Δx, Δy and Δz along them (mitcad#6005).
            let axes_between = || {
                first
                    .axes(kernel)
                    .zip(other.axes(kernel))
                    .map(|(a, b)| measure_axes::between(&a, &b, ANGULAR))
            };
            let no_axis = || {
                "the picks have no axis distance: pick a round face, a circular edge or an axis, \
                 and an axis, a straight edge, a point or a plane along it"
                    .to_owned()
            };
            let farthest_points = || {
                first
                    .round(kernel)
                    .zip(other.round(kernel))
                    .and_then(|(a, b)| measure_axes::farthest_on_picks(kernel, &a, &b, ANGULAR))
                    .ok_or_else(|| {
                        "the picks have no maximum distance: pick two round faces or circular \
                         edges with parallel axes whose farthest points lie on them"
                            .to_owned()
                    })
            };
            match (self.value, self.value.delta(), self.along) {
                (MeasuredValue::AxisDistance, ..) => {
                    return axes_between()
                        .and_then(|found| found.axis_distance)
                        .ok_or_else(no_axis);
                }
                (MeasuredValue::MaximumDistance, ..) => {
                    return farthest_points().map(|[p, q]| mitcad_vec3::distance(p, q));
                }
                (_, Some(axis), DeltaAlong::AxisDistance) => {
                    return axes_between()
                        .and_then(|found| found.axis_points)
                        .map(|[p, q]| q[axis] - p[axis] + 0.0)
                        .ok_or_else(no_axis);
                }
                (_, Some(axis), DeltaAlong::MaximumDistance) => {
                    return farthest_points().map(|[p, q]| q[axis] - p[axis] + 0.0);
                }
                _ => {}
            }
            // In one frame: their bodies' own shapes when one rigid motion
            // places both, else each placed in the feature's coordinates.
            let failed = |e: crate::kernel::KernelError| {
                format!("the picks could not be measured against each other ({e})")
            };
            let same_frame = first.placement == other.placement && first.placement.is_rigid();
            let separation = if same_frame {
                kernel.measure_between(&first.selection(), &other.selection())
            } else {
                let place = |p: &Picked<K::Shape>| {
                    if p.placement.is_identity() {
                        Ok(p.shape.clone())
                    } else {
                        kernel.transform_shape(&p.shape, &p.placement, None)
                    }
                };
                let a = place(first).map_err(failed)?;
                let b = place(&other).map_err(failed)?;
                kernel.measure_between(
                    &Selection {
                        shape: &a,
                        name: first.name.as_ref(),
                    },
                    &Selection {
                        shape: &b,
                        name: other.name.as_ref(),
                    },
                )
            };
            let separation = separation.map_err(failed)?;
            // Δx, Δy and Δz along the Distance (mitcad#6005): between the
            // points the `measure` query gives as its `main_points`, in the
            // feature's coordinates.
            if let Some(axis) = self.value.delta() {
                let (on_a, on_b) = if same_frame {
                    (
                        first.placement.apply_point(separation.on_a),
                        first.placement.apply_point(separation.on_b),
                    )
                } else {
                    (separation.on_a, separation.on_b)
                };
                let [p, q] = first
                    .axes(kernel)
                    .zip(other.axes(kernel))
                    .and_then(|(a, b)| plane_gap_points(&a, &b, separation.distance, on_a))
                    .unwrap_or([on_a, on_b]);
                return Ok(q[axis] - p[axis] + 0.0);
            }
            let elements = first.element.zip(other.element);
            return match self.value {
                MeasuredValue::MinimumDistance => Ok(separation.distance),
                MeasuredValue::Distance => Ok(elements
                    .and_then(|(a, b)| plane_offset(a, b))
                    .unwrap_or(separation.distance)),
                _ => separation
                    .angle
                    .or_else(|| elements.and_then(|(a, b)| angle_between(a, b)))
                    .ok_or_else(|| {
                        "the picks have no angle between them: pick planes, flat faces, \
                         straight edges or axes"
                            .to_owned()
                    }),
            };
        }
        // A point's X, Y or Z (mitcad#6005): the vertex's or the datum's
        // point as the `measure` query gives it, placed in the feature's
        // coordinates.
        if let Some(axis) = self.value.coordinate() {
            let geometry = &self.picks[0].geometry;
            return match picked[0].axes(kernel) {
                Some(measure_axes::Element::Point(p))
                    if matches!(
                        geometry,
                        GeomRef::Vertex { .. } | GeomRef::Datum(_) | GeomRef::Origin(_)
                    ) && p[axis].is_finite() =>
                {
                    Ok(p[axis] + 0.0)
                }
                _ => Err(not_given(geometry)),
            };
        }
        // One face's Total boundary length, Outer and Inner (mitcad#6005)
        // as Measure's rows of the face give them; the boundary of several
        // faces (mitcad#5629), a sheet's Flat Pattern boundary.
        if let Some(part) = self.value.face_set_part() {
            if let [one] = self.picks.as_slice() {
                return one_face_length(kernel, &picked[0], &one.geometry, part, self.value.noun());
            }
            return self.face_set_length(kernel, &picked, part);
        }
        if let Some(part) = self.value.flat_part() {
            return flat_length(ctx, &self.picks[0].geometry, part);
        }
        let mut total = 0.0;
        for (p, found) in self.picks.iter().zip(&picked) {
            let measured = measure_alone(kernel, found, &p.geometry)?;
            let value = match self.value {
                MeasuredValue::Length | MeasuredValue::TotalLength => {
                    // A face's length is no edge's: its boundary's is not
                    // what a total of edges adds.
                    if !matches!(p.geometry, GeomRef::Edge { .. }) {
                        return Err(not_given(&p.geometry));
                    }
                    measured.length
                }
                MeasuredValue::Area | MeasuredValue::TotalArea => measured.area,
                MeasuredValue::Volume => measured.volume,
                MeasuredValue::Diameter => measured.circle.map(|c| 2.0 * c.radius),
                MeasuredValue::Radius => measured.circle.map(|c| c.radius),
                MeasuredValue::Distance
                | MeasuredValue::MinimumDistance
                | MeasuredValue::Angle
                | MeasuredValue::AxisDistance
                | MeasuredValue::MaximumDistance
                | MeasuredValue::BoundaryLength
                | MeasuredValue::OuterBoundary
                | MeasuredValue::InnerBoundary
                | MeasuredValue::FlatTotal
                | MeasuredValue::FlatOuter
                | MeasuredValue::FlatInner
                | MeasuredValue::X
                | MeasuredValue::Y
                | MeasuredValue::Z
                | MeasuredValue::Dx
                | MeasuredValue::Dy
                | MeasuredValue::Dz
                // (Measured above.)
                | MeasuredValue::Wingspan
                | MeasuredValue::PlanformArea
                | MeasuredValue::AspectRatio
                | MeasuredValue::MeanAerodynamicChord
                | MeasuredValue::RibCount
                | MeasuredValue::SparLength
                | MeasuredValue::StructureVolume
                | MeasuredValue::StructureMass
                | MeasuredValue::CenterOfGravityX
                | MeasuredValue::CenterOfGravityY
                | MeasuredValue::CenterOfGravityZ => None,
            };
            match value {
                Some(value) if value.is_finite() => total += value,
                _ => return Err(not_given(&p.geometry)),
            }
        }
        Ok(total)
    }
}

impl MeasuredParameterDef {
    /// The boundary of the picked faces (mitcad#5629): of the faces of each
    /// body placement their boundary (`boundary.rs`), as Measure's rows of
    /// several faces give it, the placements' added together.
    fn face_set_length<K: Kernel>(
        &self,
        kernel: &K,
        picked: &[Picked<K::Shape>],
        part: BoundaryPart,
    ) -> Result<f64, String> {
        // The faces by the body placement they lie on: the first pick on
        // it, and its faces.
        let mut sets: Vec<(usize, Vec<FaceName>)> = Vec::new();
        for (i, (p, found)) in self.picks.iter().zip(picked).enumerate() {
            let (GeomRef::Face { body, .. }, Some(TopoName::Face(face))) =
                (&p.geometry, &found.name)
            else {
                return Err(p
                    .geometry
                    .error(|what| format!("{what} has no {}", self.value.noun())));
            };
            let same = sets.iter_mut().find(|(first, _)| {
                let q = &self.picks[*first];
                q.occurrence == p.occurrence
                    && matches!(&q.geometry, GeomRef::Face { body: other, .. } if other == body)
            });
            match same {
                Some((_, faces)) => faces.push(face.clone()),
                None => sets.push((i, vec![face.clone()])),
            }
        }
        let failed = |e: crate::kernel::KernelError| {
            crate::notice::FeatureError::new(
                "the boundary of the picked faces could not be measured",
            )
            .with_detail(format!(
                "the boundary of the picked faces could not be measured: {e}"
            ))
            .text()
        };
        let (mut total, mut outer, mut inner) = (0.0, 0.0, 0.0);
        for (first, faces) in &sets {
            let found = &picked[*first];
            // On the body's own shape when a rigid motion places it (its
            // lengths stay), else on a placed copy, as `measure_alone`.
            let placed;
            let shape = if found.placement.is_rigid() {
                &found.shape
            } else {
                placed = kernel
                    .transform_shape(&found.shape, &found.placement, None)
                    .map_err(failed)?;
                &placed
            };
            let edges = kernel.face_set_edges(shape, faces).map_err(failed)?;
            let boundary = boundary::face_set_boundary(&edges.edges, &edges.faces);
            total += boundary.total;
            outer += boundary.outer_length;
            inner += boundary.inner_length;
        }
        Ok(part.of(total, outer, inner))
    }
}

/// A sheet-metal body's Flat Pattern boundary at this point of the
/// timeline (mitcad#5629): its sheet there developed as the `measure`
/// query's `flat_pattern` develops it (`Document::flat_pattern_boundary`),
/// the blank's loops measured as the Flat Pattern DXF cuts them. A body
/// that is no sheet here, or whose Flat Pattern cannot be developed, gives
/// none: the Flat Pattern's reason in words.
fn flat_length<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    geometry: &GeomRef,
    part: BoundaryPart,
) -> Result<f64, String> {
    use crate::notice::FeatureError;
    let GeomRef::Body(body) = *geometry else {
        return Err(
            geometry.error(|what| format!("{what} has no Flat Pattern: pick a sheet-metal body"))
        );
    };
    let Some(state) = ctx.sheet(body) else {
        return Err(FeatureError::new(
            "the body is not a sheet-metal body at this point of the timeline: it has no Flat \
             Pattern",
        )
        .with_detail(format!(
            "body {body} is not a sheet-metal body at this point of the timeline"
        ))
        .text());
    };
    let refused = |shown: &str, detail: &str| {
        FeatureError::new(format!(
            "the Flat Pattern of the body cannot be developed: {shown}"
        ))
        .with_detail(format!(
            "the Flat Pattern of {body} cannot be developed: {detail}"
        ))
        .text()
    };
    if state.value.status() != "valid" {
        let why = ctx.sheet_refusal(&state.value);
        return Err(refused(&why, &why));
    }
    ctx.require_sheet(body)
        .map_err(|e| refused("the sheet does not match the body's geometry", &e))?;
    let rules = ctx.sheet_rules(state.value.rules).ok();
    let env = ctx.env;
    let name = |feature: FeatureUid| {
        env.feature(feature)
            .map_or_else(|| feature.to_string(), |f| f.name.clone())
    };
    let edges = |feature: FeatureUid| {
        env.feature(feature)
            .map_or(crate::sheet::EdgeChange::Other, |f| {
                crate::sheet::EdgeChange::of(&f.def)
            })
    };
    let noted = |_: FeatureUid| -> Option<String> { None };
    let words = crate::sheet::FeatureWords {
        name: &name,
        edges: &edges,
        noted: &noted,
    };
    let pattern =
        crate::sheet::flat::evaluate_state(ctx.kernel, body, &state, rules.as_ref(), &words)
            .map_err(|failure| {
                refused(&failure.diagnostics.join("; "), &failure.agent_reasons())
            })?;
    let lengths = crate::sheet::flat_dxf::boundary_lengths(&pattern.regions).map_err(|e| {
        FeatureError::new("the outline of the Flat Pattern could not be measured")
            .with_detail(format!("the outline of the Flat Pattern of {body}: {e}"))
            .text()
    })?;
    Ok(part.of(lengths.outer + lengths.inner, lengths.outer, lengths.inner))
}

impl<K: Kernel> Evaluate<K> for MeasuredParameterDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let value = self.measure(ctx)?;
        Ok(FeatureOutput {
            extras: Extras::of_measured(vec![(self.parameter, value)]),
            ..FeatureOutput::default()
        })
    }
}
