// SPDX-License-Identifier: MIT
//! The document's parameters, as the Change Parameters dialog shows them: an
//! expression table ([`ParameterTable`]: names, expressions with units,
//! comments, evaluation in dependency order, cycle and unit checks, renames
//! that rewrite references) and the feature that owns each model parameter.
//! Values are millimetres and radians.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use crate::expr::{
    AngleUnit, Dims, EvalContext, Expr, LengthUnit, ParamKind, ParamSpec, ParameterTable,
    TableError, TableSource, Unit,
};
use crate::expr::{Bounds, ParamLimits};
pub use crate::expr::{ChangeSet, ParamId, Parameter};
use crate::fingerprint::Fingerprint;
use crate::ids::FeatureUid;

#[derive(Debug, Clone, PartialEq)]
pub enum ParameterError {
    Unknown(String),
    NotFinite {
        name: String,
        value: f64,
    },
    /// The parameter is still used by these features.
    InUse {
        name: String,
        users: Vec<String>,
    },
    /// A name, expression, unit or reference the table refuses.
    Table(TableError),
    /// Changing the unit would give a feature a value of another kind.
    UnitInUse {
        name: String,
        unit: Unit,
        user: String,
        /// The unit of the user's slot.
        expected: Unit,
    },
    /// A driven dimension's reference parameter: read-only (mitcad#231).
    ReadOnly(String),
    /// A linked skeleton design's user parameter: read-only here
    /// (mitcad#6566).
    Linked(String),
}

impl fmt::Display for ParameterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(name) => write!(f, "unknown parameter {name}"),
            Self::NotFinite { name, value } => {
                write!(f, "parameter {name} must be a finite number, got {value}")
            }
            Self::InUse { name, users } => {
                write!(f, "parameter {name} is used by {}", users.join(", "))
            }
            Self::ReadOnly(name) => write!(
                f,
                "parameter {name} is the value a driven dimension measures: it cannot be set \
                 (make the dimension driving to set it)"
            ),
            Self::Linked(name) => write!(
                f,
                "parameter {name} is a linked design's: change it in that design, then update \
                 the link"
            ),
            Self::Table(error) => error.fmt(f),
            Self::UnitInUse {
                name,
                unit,
                user,
                expected,
            } => write!(
                f,
                "parameter {name} cannot change to {unit}: {user} uses it as {}",
                describe(*expected)
            ),
        }
    }
}

impl std::error::Error for ParameterError {}

impl From<TableError> for ParameterError {
    fn from(error: TableError) -> Self {
        Self::Table(error)
    }
}

/// The unit a new parameter gets for a value of `dims`: the document's
/// length unit, degrees for angles, unitless, or millimetres and degrees
/// for other powers.
pub fn unit_for(dims: Dims, context: &EvalContext) -> Option<Unit> {
    if dims == Dims::LENGTH {
        Some(Unit::of_length(context.default_length_unit))
    } else if dims == Dims::ANGLE {
        Some(Unit::of_angle(context.default_angle_unit))
    } else {
        Unit::display_for(dims)
    }
}

/// A text's 64-bit FNV-1a hash, the same on every computer and in every
/// build (a recompute keeps it in stored results).
fn text_bits(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// How a parameter's value is worked out from other parameters
/// ([`Parameters::formula_from`], mitcad#6729): the parameters its
/// expression and limits name, and the fingerprint of the two without the
/// names ([`Parameter::formula`]), so that a rename changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula {
    pub named: Vec<ParamId>,
    pub text: u128,
}

/// Parameters in creation order, with their owners.
#[derive(Debug, Clone, Default)]
pub struct Parameters {
    table: ParameterTable,
    /// The feature whose dimension a model parameter is; it is deleted with
    /// the feature unless something else still uses it.
    owners: BTreeMap<ParamId, FeatureUid>,
}

impl PartialEq for Parameters {
    fn eq(&self, other: &Self) -> bool {
        self.table.context() == other.table.context()
            && self.owners == other.owners
            && self.table.iter().eq(other.table.iter())
    }
}

impl Parameters {
    /// No parameters; `context` gives the document's default units.
    pub fn new(context: EvalContext) -> Self {
        Self {
            table: ParameterTable::new(context),
            owners: BTreeMap::new(),
        }
    }

    /// Parameters loaded from a file, with their saved order and owners.
    pub fn build(
        context: EvalContext,
        specs: Vec<(ParamSpec, Option<FeatureUid>)>,
    ) -> Result<Self, TableError> {
        Self::build_with_tables(context, specs, None)
    }

    /// [`Parameters::build`] whose expressions look values up in the
    /// document's `tables` (mitcad#667).
    pub fn build_with_tables(
        context: EvalContext,
        specs: Vec<(ParamSpec, Option<FeatureUid>)>,
        tables: Option<Arc<dyn TableSource>>,
    ) -> Result<Self, TableError> {
        let mut owners = BTreeMap::new();
        let mut table_specs = Vec::with_capacity(specs.len());
        for (i, (mut spec, owner)) in specs.into_iter().enumerate() {
            let id = ParamId::from_raw(u32::try_from(i).expect("fewer than 2^32 parameters"));
            if let Some(owner) = owner {
                owners.insert(id, owner);
                spec.kind = ParamKind::Model;
            }
            table_specs.push((id, spec));
        }
        Ok(Self {
            table: ParameterTable::build_with_tables(context, table_specs, tables)?,
            owners,
        })
    }

    /// [`Parameters::build_with_tables`] with the ids a file keeps
    /// (mitcad#6566), which must increase; new parameters take ids from
    /// `next` on.
    pub fn build_saved(
        context: EvalContext,
        specs: Vec<(ParamId, ParamSpec, Option<FeatureUid>)>,
        next: u32,
        tables: Option<Arc<dyn TableSource>>,
    ) -> Result<Self, TableError> {
        let mut owners = BTreeMap::new();
        let mut table_specs = Vec::with_capacity(specs.len());
        for (id, mut spec, owner) in specs {
            if let Some(owner) = owner {
                owners.insert(id, owner);
                spec.kind = ParamKind::Model;
            }
            table_specs.push((id, spec));
        }
        let mut table = ParameterTable::build_with_tables(context, table_specs, tables)?;
        table.reserve_ids(next);
        Ok(Self { table, owners })
    }

    /// Keeps the ids below `next` from new parameters (mitcad#6876: those
    /// a saved file has had, after an undo).
    pub fn reserve_ids(&mut self, next: u32) {
        self.table.reserve_ids(next);
    }

    /// The expression table.
    pub fn table(&self) -> &ParameterTable {
        &self.table
    }

    /// The document's default units.
    pub fn context(&self) -> EvalContext {
        self.table.context()
    }

    pub fn find(&self, name: &str) -> Option<ParamId> {
        self.table.find(name)
    }

    pub fn get(&self, id: ParamId) -> Option<&Parameter> {
        self.table.get(id)
    }

    /// The value in millimetres or radians.
    pub fn value(&self, id: ParamId) -> Option<f64> {
        self.get(id).map(Parameter::value)
    }

    /// The value of a text parameter (mitcad#664); None for a number or a
    /// missing parameter.
    pub fn text(&self, id: ParamId) -> Option<&str> {
        self.get(id).and_then(Parameter::text)
    }

    /// The value as a feature's recompute records it (the model's `recompute`):
    /// a number's bits, or for a text parameter a hash of its text.
    pub fn read_bits(&self, id: ParamId) -> Option<u64> {
        let param = self.get(id)?;
        Some(match param.text() {
            Some(text) => text_bits(text),
            None => param.value().to_bits(),
        })
    }

    /// How `id` follows the parameters `set` when these are given other
    /// values (mitcad#6729: a pattern's copy sets them): its formula when it
    /// is one of them or depends on one, directly or through others; None
    /// when its value stays whatever theirs are, and for a missing
    /// parameter.
    pub fn formula_from(&self, id: ParamId, set: &[ParamId]) -> Option<Formula> {
        let param = self.get(id)?;
        let mut seen = BTreeSet::from([id]);
        let mut todo = vec![id];
        while let Some(next) = todo.pop() {
            if set.contains(&next) {
                return Some(Formula {
                    named: param.dependencies().to_vec(),
                    text: Fingerprint::new("formula").str(&param.formula()).finish(),
                });
            }
            let Some(next) = self.get(next) else {
                continue;
            };
            for named in next.dependencies() {
                if seen.insert(*named) {
                    todo.push(*named);
                }
            }
        }
        None
    }

    /// The name of a parameter, or a placeholder for a missing one.
    pub fn name(&self, id: ParamId) -> String {
        self.get(id).map_or_else(
            || format!("<parameter {}>", id.raw()),
            |p| p.name().to_owned(),
        )
    }

    /// The feature that owns a model parameter.
    pub fn owner(&self, id: ParamId) -> Option<FeatureUid> {
        self.owners.get(&id).copied()
    }

    /// Parameters in creation order.
    pub fn iter(&self) -> impl Iterator<Item = &Parameter> {
        self.table.iter().map(|(_, p)| p)
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    fn require(&self, id: ParamId) -> Result<&Parameter, ParameterError> {
        self.get(id)
            .ok_or_else(|| ParameterError::Unknown(format!("<parameter {}>", id.raw())))
    }

    /// [`Parameters::require`] of a parameter whose value may be set: not a
    /// driven dimension's reference nor a linked design's.
    fn require_settable(&self, id: ParamId) -> Result<&Parameter, ParameterError> {
        let param = self.require_own(id)?;
        if param.kind() == ParamKind::Reference {
            return Err(ParameterError::ReadOnly(param.name().to_owned()));
        }
        Ok(param)
    }

    /// [`Parameters::require`] of a parameter of this design: not a linked
    /// design's (mitcad#6566), which only its link changes.
    fn require_own(&self, id: ParamId) -> Result<&Parameter, ParameterError> {
        let param = self.require(id)?;
        if param.kind() == ParamKind::Linked {
            return Err(ParameterError::Linked(param.name().to_owned()));
        }
        Ok(param)
    }

    /// Whether a parameter is a linked design's (mitcad#6566).
    pub fn is_linked(&self, id: ParamId) -> bool {
        self.get(id).is_some_and(|p| p.kind() == ParamKind::Linked)
    }

    /// Gives linked designs' parameters (mitcad#6566) the values, units and
    /// comments they have there now, `(parameter, expression, unit,
    /// comment)`, together; returns the parameters whose values changed. On
    /// failure (a parameter that uses one refuses the value) nothing
    /// changes.
    pub fn follow_linked(
        &mut self,
        values: &[(ParamId, &str, Unit, &str)],
    ) -> Result<ChangeSet, ParameterError> {
        let updates: Vec<(ParamId, &str, Unit)> = values
            .iter()
            .map(|(id, expression, unit, _)| (*id, *expression, *unit))
            .collect();
        let changed = self.table.update_together(&updates)?;
        for (id, _, _, comment) in values {
            self.table.set_comment(*id, comment)?;
        }
        Ok(changed)
    }

    /// Renames a linked design's parameter (mitcad#6566) as
    /// [`Parameters::rename`] renames this design's own.
    pub fn rename_linked(
        &mut self,
        id: ParamId,
        name: &str,
    ) -> Result<Vec<ParamId>, ParameterError> {
        self.require(id)?;
        Ok(self.table.rename(id, name)?)
    }

    /// Whether a parameter is a driven dimension's reference.
    pub fn is_reference(&self, id: ParamId) -> bool {
        self.get(id)
            .is_some_and(|p| p.kind() == ParamKind::Reference)
    }

    /// Adds a driven dimension's reference parameter with the next free
    /// name (`d<n>`), owned by its sketch (mitcad#231). Its value is what
    /// the dimension measures, set by the recompute.
    pub fn add_reference(
        &mut self,
        value: f64,
        unit: Unit,
        comment: &str,
        owner: FeatureUid,
    ) -> Result<ParamId, ParameterError> {
        let name = self.table.unused_name("d");
        let spec =
            ParamSpec::from_value(ParamKind::Reference, &name, value, unit).with_comment(comment);
        self.add(spec, Some(owner))
    }

    /// Sets a reference parameter to the value its dimension measures;
    /// returns the parameters whose values changed.
    pub fn set_measured(&mut self, id: ParamId, value: f64) -> Result<ChangeSet, ParameterError> {
        let name = self.require(id)?.name().to_owned();
        if !value.is_finite() {
            return Err(ParameterError::NotFinite { name, value });
        }
        Ok(self.table.set_value(id, value)?)
    }

    /// Makes a parameter a reference or a model parameter again; its owner
    /// stays.
    pub fn set_kind(&mut self, id: ParamId, kind: ParamKind) {
        let _ = self.table.set_kind(id, kind);
    }

    /// Adds a parameter; a parameter with an owner is a model parameter.
    pub fn add(
        &mut self,
        mut spec: ParamSpec,
        owner: Option<FeatureUid>,
    ) -> Result<ParamId, ParameterError> {
        if owner.is_some() && spec.kind != ParamKind::Reference {
            spec.kind = ParamKind::Model;
        }
        let id = self.table.add(spec)?;
        if let Some(owner) = owner {
            self.owners.insert(id, owner);
        }
        Ok(id)
    }

    /// Adds a model parameter with the next free name (`d1`,
    /// `d2`, ...).
    pub fn add_dimension(
        &mut self,
        expression: &str,
        unit: Unit,
        comment: &str,
        owner: Option<FeatureUid>,
    ) -> Result<ParamId, ParameterError> {
        let name = self.table.unused_name("d");
        let spec = ParamSpec::model(&name, expression, unit).with_comment(comment);
        self.add(spec, owner)
    }

    /// Changes the expression; returns the parameters whose values changed.
    pub fn set_expression(
        &mut self,
        id: ParamId,
        expression: &str,
    ) -> Result<ChangeSet, ParameterError> {
        self.require_settable(id)?;
        Ok(self.table.set_expression(id, expression)?)
    }

    /// Changes expressions atomically, keeping their units and owners;
    /// returns the parameters whose final values changed.
    pub fn set_expressions(
        &mut self,
        expressions: &[(ParamId, &str)],
    ) -> Result<ChangeSet, ParameterError> {
        for &(id, _) in expressions {
            self.require_settable(id)?;
        }
        Ok(self.table.set_expressions(expressions)?)
    }

    /// Sets the expression to a plain value in millimetres or radians,
    /// written in the parameter's unit.
    pub fn set_value(&mut self, id: ParamId, value: f64) -> Result<ChangeSet, ParameterError> {
        let name = self.require_settable(id)?.name().to_owned();
        if !value.is_finite() {
            return Err(ParameterError::NotFinite { name, value });
        }
        Ok(self.table.set_value(id, value)?)
    }

    /// Changes the expression and the unit together.
    pub fn update(
        &mut self,
        id: ParamId,
        expression: &str,
        unit: Unit,
    ) -> Result<ChangeSet, ParameterError> {
        self.require_settable(id)?;
        Ok(self.table.update(id, expression, unit)?)
    }

    pub fn rename(&mut self, id: ParamId, name: &str) -> Result<Vec<ParamId>, ParameterError> {
        self.require_own(id)?;
        Ok(self.table.rename(id, name)?)
    }

    pub fn set_comment(&mut self, id: ParamId, comment: &str) -> Result<(), ParameterError> {
        self.require_own(id)?;
        Ok(self.table.set_comment(id, comment)?)
    }

    /// Sets a parameter's limits (mitcad#665); a driven dimension's
    /// reference has none. Returns the parameters whose values changed.
    pub fn set_limits(
        &mut self,
        id: ParamId,
        limits: ParamLimits,
    ) -> Result<ChangeSet, ParameterError> {
        self.require_settable(id)?;
        Ok(self.table.set_limits(id, limits)?)
    }

    /// Changes the expression, the unit and, when given, the limits in one
    /// step (mitcad#665); returns the parameters whose values changed.
    pub fn redefine(
        &mut self,
        id: ParamId,
        expression: &str,
        unit: Unit,
        limits: Option<ParamLimits>,
    ) -> Result<ChangeSet, ParameterError> {
        self.require_settable(id)?;
        Ok(self.table.redefine(id, expression, unit, limits)?)
    }

    /// Changes the document's default units; bare numbers in expressions
    /// are read in them.
    pub fn set_context(&mut self, context: EvalContext) -> Result<ChangeSet, ParameterError> {
        Ok(self.table.set_context(context)?)
    }

    pub fn set_owner(&mut self, id: ParamId, owner: Option<FeatureUid>) {
        let kind = match owner {
            Some(owner) => {
                self.owners.insert(id, owner);
                ParamKind::Model
            }
            None => {
                self.owners.remove(&id);
                ParamKind::User
            }
        };
        let _ = self.table.set_kind(id, kind);
    }

    /// Removes a parameter no other parameter references.
    pub fn remove(&mut self, id: ParamId) -> Result<Parameter, ParameterError> {
        let removed = self.table.remove(id)?;
        self.owners.remove(&id);
        Ok(removed)
    }

    /// Parameters `owner` owns, in creation order.
    pub fn owned_by(&self, owner: FeatureUid) -> Vec<ParamId> {
        self.owners
            .iter()
            .filter(|(_, o)| **o == owner)
            .map(|(id, _)| *id)
            .collect()
    }

    /// Every owned parameter with its feature, in creation order.
    pub fn owned(&self) -> Vec<(ParamId, FeatureUid)> {
        self.owners.iter().map(|(id, o)| (*id, *o)).collect()
    }

    /// Removes the parameters `owners` owned that neither a feature
    /// (`used`) nor another parameter uses, repeatedly, so a dimension only
    /// referenced by another removed one goes too, whichever of the owners
    /// had it (mitcad#6722). Used ones become user parameters when the
    /// owners are gone (`owners_exist` false).
    pub fn release(
        &mut self,
        owners: &BTreeSet<FeatureUid>,
        owners_exist: bool,
        used: &dyn Fn(ParamId) -> bool,
    ) {
        let mut left: Vec<ParamId> = self
            .owners
            .iter()
            .filter(|(id, owner)| owners.contains(*owner) && !used(**id))
            .map(|(id, _)| *id)
            .collect();
        // Mostly a later one uses an earlier one: the last first.
        left.reverse();
        loop {
            let before = left.len();
            left.retain(|id| !self.table.dependents(*id).is_empty() || self.remove(*id).is_err());
            if left.len() == before {
                break;
            }
        }
        if !owners_exist {
            for (id, owner) in self.owned() {
                if owners.contains(&owner) {
                    self.set_owner(id, None);
                }
            }
        }
    }

    // Tables (mitcad#667): the document's tables, which the expressions
    // look values up in. The model keeps them (`DocState::tables`); the
    // parameters evaluate with the same tables.

    /// The tables lookups read.
    pub fn tables(&self) -> Option<&Arc<dyn TableSource>> {
        self.table.tables()
    }

    /// Parameters whose expressions or limits name the table `name`, in
    /// creation order.
    pub fn table_users(&self, name: &str) -> Vec<ParamId> {
        self.table.table_users(name)
    }

    /// Replaces the tables and re-evaluates the parameters that use one of
    /// the tables `changed`, and their dependents, in one step; on failure
    /// nothing changes. Returns the parameters whose values changed.
    pub fn set_tables(
        &mut self,
        tables: Option<Arc<dyn TableSource>>,
        changed: &[&str],
    ) -> Result<ChangeSet, ParameterError> {
        Ok(self.table.set_tables(tables, changed)?)
    }

    /// Renames a table (`column` None) or one of its columns in every
    /// expression and limit; `tables` are the tables after the rename.
    /// Returns the parameters that were rewritten.
    pub fn rename_table_references(
        &mut self,
        tables: Option<Arc<dyn TableSource>>,
        table: &str,
        column: Option<&str>,
        new_name: &str,
    ) -> Result<Vec<ParamId>, ParameterError> {
        Ok(self
            .table
            .rename_table_references(tables, table, column, new_name)?)
    }
}

/// The unit of a feature value slot: slots whose name has `angle` in it
/// (`size.angle`, `extent.angle`, `extent.angle2`, `dimensions[k3].angle`)
/// or ends in `taper` (`extent.taper`, `side1.taper`), a Punch's `draft`
/// and a groove weld's `bevel1` and `bevel2`, hold angles; counts (a
/// Punch's `tabs` too),
/// factors and ratios (`helix.revolutions`, `extent.fraction`,
/// `start_condition.weight`, `tangency_weight`, `direction1.quantity`,
/// `scale.factor`, a thread's `starts`, a Flatten's `seam_position`) are
/// unitless; everything else
/// lengths.
pub fn slot_unit(slot: &str) -> Unit {
    let field = slot.rsplit('.').next().unwrap_or(slot);
    // A sketch text's text (`texts[t5].text`, mitcad#664).
    if field == "text" && slot.starts_with("texts[") {
        return Unit::TEXT;
    }
    // A sketch text's character spacing, percent (`texts[t5].spacing`,
    // mitcad#4328); its height, x and y are lengths, its angle an angle.
    if field == "spacing" && slot.starts_with("texts[") {
        return Unit::NONE;
    }
    // A mount frame's system and a foot's systems (mitcad#3997).
    // A threaded end's designation (mitcad#6756).
    // A pipe end's size, class and standard, its bolts' size (mitcad#7161).
    if slot == "mount.system"
        || slot.starts_with("mount.systems[")
        || slot == "mount.thread.designation"
        || matches!(
            slot,
            "mount.port.size"
                | "mount.port.class"
                | "mount.port.standard"
                | "mount.port.bolts.size"
        )
    {
        return Unit::TEXT;
    }
    // A triangulated sheet development's triangles (mitcad#2442): a count,
    // though its name has `angle` in it.
    if slot == "triangles" {
        return Unit::NONE;
    }
    // A Punch's dimple or collar draft (mitcad#3121, mitcad#3265), a groove
    // weld's bevel angles (mitcad#6571).
    if field.contains("angle")
        || field.ends_with("taper")
        || matches!(slot, "draft" | "bevel1" | "bevel2")
    {
        Unit::DEG
    } else if field == "revolutions"
        // A Punch's knockout tabs (mitcad#3121, mitcad#3265).
        || slot == "tabs"
        || field == "end_scale"
        || field.starts_with("fraction")
        || field.ends_with("weight")
        || slot == "allowance.k"
        // The Sheet Rules' sizes for the Manufacturing Check in thicknesses
        // (mitcad#7292).
        || (slot.starts_with("manufacturing.") && field == "times")
        // A motion link's ratio (mitcad#466).
        || slot == "coupling.ratio"
        // A gear's teeth and profile shift (mitcad#472).
        || field.ends_with("teeth")
        || field == "profile_shift"
        // A pulley's set screws (mitcad#562).
        || slot == "set_screws.count"
        // A printable bearing's elements (mitcad#577).
        || slot == "element_count"
        // A Kerf Cuts helix's turns.
        || slot == "turns"
        // A Bend Board's Amounts, per cent.
        || (slot.starts_with("bends.") && field == "amount")
        // A thread's or a tapped hole's starts (mitcad#893).
        || matches!(slot, "starts" | "thread.starts")
        // A press-fit hole's crush ribs (mitcad#1517).
        || slot == "press_fit.ribs"
        // A mortise and tenon's tenons (mitcad#1063).
        || slot == "count"
        // A cell grid's polygon sides (mitcad#2238).
        || slot == "sides"
        // Every count, factor and fraction (mitcad#662): pattern quantities,
        // a pattern's or mirror's scale factors and their runs, a scale's
        // factors, a boss's ribs (construction paths' fractions are
        // `definition.fraction`).
        || field == "quantity"
        || matches!(slot, "scale" | "scale_groups" | "scale_copies" | "ribs")
        || (slot.starts_with("scales[") && matches!(field, "scale" | "groups" | "copies"))
        || matches!(slot, "scale.factor" | "scale.x" | "scale.y" | "scale.z")
        // A mount frame's cells and footprint (mitcad#2691).
        || matches!(
            slot,
            "mount.cells_x" | "mount.cells_y" | "mount.footprint_x" | "mount.footprint_y"
        )
        // How many bolts a flange's pipe end has (mitcad#7161).
        || slot == "mount.port.bolts.count"
        // Decimate Mesh's share of the triangles to keep, in percent
        // (mitcad#3528).
        || slot == "keep"
        // A pattern's Size per Step, in percent (mitcad#5440).
        || field == "size_step"
        // Where Flatten's seam runs through its edge, a share of the edge's
        // length (mitcad#6260).
        || slot == "seam_position"
        // An airfoil's shares of its chord (shown as percentages,
        // `crate::ratio`) and a family's coefficients and index
        // (mitcad#6183).
        || field.ends_with("_ratio")
        || field.ends_with("_coefficient")
        || field.ends_with("_index")
        // A wing structure's rib count and a rib's share of its stretch
        // (mitcad#7196).
        || (slot.starts_with("ribs[") && matches!(field, "count" | "ratio"))
        // Where on the chord a wing structure's skin ends, and the hinges of a
        // control surface (mitcad#7785).
        || (slot.starts_with("skins[") && field == "ratio")
        || (slot.starts_with("controls[") && field == "count")
        // How many a fan has of its screw holes, struts, stator blades and
        // ears (mitcad#8138).
        || matches!(
            slot,
            "screws.count" | "mount.struts" | "stator.count" | "ears.count"
        )
    {
        Unit::NONE
    } else {
        Unit::MM
    }
}

/// Whether an angle slot of a feature of type `feature` means nothing more
/// beyond one turn (mitcad#714): a move's or move face's rotation
/// (`transform.angle`), a revolve's angles, a draft's, a chamfer's angle, an
/// extrusion's tapers, a hole's taper, countersink and tip angles, a
/// construction plane's angle, a sketch's rotation on its plane and an
/// emboss's Around, Rotation and Taper Angle. Helices, coils, sweeps'
/// twists and other slots that take several turns are not such slots.
#[doc(hidden)]
pub fn one_turn_slot(feature: &str, slot: &str) -> bool {
    let field = slot.rsplit('.').next().unwrap_or(slot);
    match feature {
        // A rotation, and a Move/Copy frame's turn about its Z axis
        // (mitcad#3432).
        "move" | "move_face" => matches!(
            slot,
            "transform.angle" | "transform.from_angle" | "transform.to_angle"
        ),
        "revolve" => matches!(slot, "extent.angle" | "extent.angle1" | "extent.angle2"),
        "draft" => matches!(slot, "angle" | "angle2"),
        "chamfer" => field == "angle",
        "extrude" => field == "taper",
        "hole" => matches!(
            slot,
            "taper" | "kind.angle" | "tip_angle" | "press_fit.angle"
        ),
        "construction_plane" => slot == "definition.angle",
        // A sketch's rotation on its plane (mitcad#787).
        // and its airfoils' incidence (mitcad#6184).
        "sketch" => slot == "placement.angle" || field == "incidence_angle",
        // An emboss's wrap turned about the axis and on the face (mitcad#1259)
        // and its taper (mitcad#1547).
        "emboss" => matches!(slot, "around_angle" | "rotation_angle" | "taper_angle"),
        // A coordinate system's turn about its Z axis (mitcad#1775).
        "coordinate_system" => slot == "angle",
        // A press pull's draft taper (mitcad#1850).
        "press_pull" => slot == "taper_angle",
        // A wing's sweep, dihedral, incidence and twist (mitcad#6185).
        "wing" => field.ends_with("_angle"),
        // A silhouette curve's draft angle (mitcad#7003).
        "silhouette_curve" => slot == "angle",
        // A propeller's start angle, blade angles and rake (mitcad#7254).
        "propeller" => field.ends_with("_angle"),
        // A fan's too, with its struts', stator's, wheel's and outlet's
        // (mitcad#8138).
        "fan" => field.ends_with("_angle"),
        // A cell grid's turn about its anchor (mitcad#2238).
        "cell_grid" => slot == "angle",
        // The direction of a living hinge's slits (mitcad#7214).
        "living_hinge" => slot == "angle",
        // A wing structure's rib planes and spar rotations (mitcad#7196).
        "wing_structure" => field.ends_with("angle"),
        _ => false,
    }
}

/// Whether a parameter in `unit` can give a slot of `slot_unit` its value:
/// the same dimensions, or a unitless parameter (its number is used as is).
/// A text slot takes only a text parameter, and a text parameter fits only
/// a text slot (mitcad#664).
pub fn fits_slot(unit: Unit, slot_unit: Unit) -> bool {
    if unit.is_text() || slot_unit.is_text() {
        return unit.is_text() && slot_unit.is_text();
    }
    unit.is_unitless() || unit.dims() == slot_unit.dims()
}

/// `message` about a count, with a hint when `value` is a finite number
/// that is not whole (mitcad#662): counts are never rounded silently.
#[doc(hidden)]
pub fn count_error(message: String, value: f64) -> String {
    if value.is_finite() && (value - value.round()).abs() > 1e-9 {
        format!("{message}: use floor(…) or round(…) for a whole number")
    } else {
        message
    }
}

/// What kind of value a unit measures, for messages.
pub fn describe(unit: Unit) -> &'static str {
    let dims = unit.dims();
    if unit.is_text() {
        "a text"
    } else if dims == Dims::LENGTH {
        "a length"
    } else if dims == Dims::ANGLE {
        "an angle"
    } else if dims.is_dimensionless() {
        "a unitless value"
    } else {
        "a derived quantity"
    }
}

/// Parses an expression and returns its dimensions with the document's
/// values, for a parameter whose unit is not given.
#[doc(hidden)]
pub fn expression_dims(parameters: &Parameters, expression: &str) -> Result<Dims, ParameterError> {
    let expr = Expr::parse(expression).map_err(|error| {
        ParameterError::Table(TableError::Parse {
            parameter: String::new(),
            error,
        })
    })?;
    let context = parameters.context();
    let value = expr.eval(parameters.table(), &context).map_err(|error| {
        ParameterError::Table(TableError::Eval {
            parameter: String::new(),
            error,
        })
    })?;
    Ok(value.dims)
}

/// Whether an expression gives a text with the document's values
/// (mitcad#664): a parameter without a unit given is then a text
/// parameter.
#[doc(hidden)]
pub fn expression_is_text(parameters: &Parameters, expression: &str) -> bool {
    parameters
        .table()
        .evaluate_value(expression)
        .is_ok_and(|value| matches!(value, crate::expr::Value::Text(_)))
}

/// The default evaluation context of new documents: millimetres and
/// degrees.
pub fn default_context() -> EvalContext {
    EvalContext::new(LengthUnit::Millimetre, AngleUnit::Degree)
}

/// A feature's own limits of a value slot (mitcad#665), in canonical units
/// (millimetres, radians): what the feature refuses outside them, reported
/// with the parameter that gives the slot its value (the `parameters`
/// query's `intrinsic`) so that a client can show them before an error.
/// They are fixed: a parameter's own limits are set separately.
/// `feature_type` is the definition's `type` (`rectangular_pattern`).
pub fn slot_limits(feature_type: &str, slot: &str) -> Option<Bounds> {
    let field = slot.rsplit('.').next().unwrap_or(slot);
    let whole = |min: f64, max: Option<f64>| {
        Some(Bounds {
            min: Some(min),
            max,
            step: Some(1.0),
        })
    };
    let is_pattern = feature_type.ends_with("pattern") || feature_type == "mirror";
    match (feature_type, field) {
        // Elements of a pattern, the original included (`pattern.rs`,
        // `quantity`: 1 to 10 000).
        (_, "quantity") if is_pattern => whole(1.0, Some(10_000.0)),
        (_, "scale_copies" | "copies") if is_pattern => whole(1.0, Some(10_000.0)),
        // A gear's teeth (`gear_profile.rs`: at least 5, whole), pressure
        // angle (10 to 35 degrees) and profile shift (-1 to 0.8).
        ("gear", "teeth") if slot == "teeth" => whole(5.0, None),
        ("gear", "pressure_angle") => Some(Bounds {
            min: Some(10f64.to_radians()),
            max: Some(35f64.to_radians()),
            step: None,
        }),
        ("gear", "profile_shift") => Some(Bounds {
            min: Some(-1.0),
            max: Some(0.8),
            step: None,
        }),
        // A mortise and tenon's tenons (`mortise_tenon.rs`, `MAX_TENONS`).
        ("mortise_tenon", "count") if slot == "count" => whole(1.0, Some(100.0)),
        // A wood joint's loose pieces (1 to 100) or box joint fingers (2 to 1000;
        // `wood_joint.rs`, mitcad#2604).
        ("wood_joint", "count") if slot == "count" => whole(1.0, Some(1000.0)),
        // A triangulated sheet development's triangles (`sheet_convert.rs`,
        // mitcad#2442).
        ("sheet_convert", "triangles") if slot == "triangles" => whole(2.0, Some(4000.0)),
        // A shaft spline's teeth (`shaft_spline/profile.rs`, 6 to 100,
        // mitcad#2646).
        ("shaft_spline", "teeth") if slot == "teeth" => whole(6.0, Some(100.0)),
        // An airfoil profile's camber and thickness, shares of its chord
        // (`mitcad-sketch`'s `airfoil/four_digit.rs`, mitcad#6184).
        (_, "camber_ratio") => Some(Bounds {
            min: Some(0.0),
            max: Some(0.5),
            step: None,
        }),
        (_, "thickness_ratio") => Some(Bounds {
            min: Some(0.001),
            max: None,
            step: None,
        }),
        // The other families' values (`airfoil/five_digit.rs`,
        // `four_digit_modified.rs`, `six_series.rs`, mitcad#6187).
        (_, "design_lift_coefficient") => Some(Bounds {
            min: Some(0.0),
            max: Some(2.0),
            step: None,
        }),
        (_, "leading_edge_index") => Some(Bounds {
            min: Some(0.1),
            max: Some(10.0),
            step: None,
        }),
        (_, "thickness_position_ratio") => Some(Bounds {
            min: Some(0.2),
            max: Some(0.6),
            step: None,
        }),
        (_, "uniform_load_ratio") => Some(Bounds {
            min: Some(0.0),
            max: Some(1.0),
            step: None,
        }),
        // A wing's angles up to a right one, its twist axis and the line that has a
        // section's sweep on the chord, the part of the ellipse a panel's chord
        // follows and the point a wingtip is aligned to (`features/wing/`,
        // mitcad#6185, mitcad#7196); a winglet's cant and toe (mitcad#7785).
        (
            "wing",
            "sweep_angle" | "dihedral_angle" | "incidence_angle" | "cant_angle" | "toe_angle",
        ) => Some(Bounds {
            min: Some(-std::f64::consts::FRAC_PI_2),
            max: Some(std::f64::consts::FRAC_PI_2),
            step: None,
        }),
        ("wing", "twist_axis_ratio" | "sweep_reference_ratio" | "start_ratio" | "end_ratio") => {
            Some(Bounds {
                min: Some(0.0),
                max: Some(1.0),
                step: None,
            })
        }
        ("wing", "chord_ratio") if slot == "wingtip.alignment.chord_ratio" => Some(Bounds {
            min: Some(0.0),
            max: Some(1.0),
            step: None,
        }),
        // A wing structure's ribs in a stretch, both ends counted, and its
        // places on a panel and on the chord
        // (`features/wing_structure/settings.rs`, mitcad#7196).
        ("wing_structure", "count") if slot.starts_with("controls[") => whole(1.0, Some(24.0)),
        ("wing_structure", "count") => whole(2.0, Some(401.0)),
        (
            "wing_structure",
            "ratio" | "at_ratio" | "chord_ratio" | "chord_start_ratio" | "chord_end_ratio"
            | "start_ratio" | "end_ratio" | "hinge_ratio" | "hinge_end_ratio",
        ) => Some(Bounds {
            min: Some(0.0),
            max: Some(1.0),
            step: None,
        }),
        // A propeller's blades (`features/propeller/blade.rs`, `MAX_BLADES`),
        // its stations' angles and places, the points on its chords, the
        // rake and the growth at its hub (mitcad#7254).
        ("propeller", "count") if slot == "count" => whole(1.0, Some(60.0)),
        ("propeller", "blade_angle") => Some(Bounds {
            min: Some(-std::f64::consts::FRAC_PI_2),
            max: Some(std::f64::consts::FRAC_PI_2),
            step: None,
        }),
        ("propeller", "rake_angle") => Some(Bounds {
            min: Some((-75f64).to_radians()),
            max: Some(75f64.to_radians()),
            step: None,
        }),
        ("propeller", "twist_axis_ratio" | "chord_reference_ratio" | "radius_ratio") => {
            Some(Bounds {
                min: Some(0.0),
                max: Some(1.0),
                step: None,
            })
        }
        // A fan's blades are a propeller's; its parts' counts and angles
        // (`features/fan/`, mitcad#8138).
        ("fan", "count") => match slot {
            "count" => whole(1.0, Some(60.0)),
            "stator.count" => whole(1.0, Some(60.0)),
            "screws.count" => whole(1.0, Some(24.0)),
            "ears.count" => whole(1.0, Some(12.0)),
            _ => None,
        },
        ("fan", "struts") => whole(1.0, Some(24.0)),
        ("fan", "strut_angle") => Some(Bounds {
            min: Some((-75f64).to_radians()),
            max: Some(75f64.to_radians()),
            step: None,
        }),
        ("fan", "inlet_angle") => Some(Bounds {
            min: Some(5f64.to_radians()),
            max: Some(175f64.to_radians()),
            step: None,
        }),
        ("fan", "outlet_angle") if slot == "wheel.outlet_angle" => Some(Bounds {
            min: Some(5f64.to_radians()),
            max: Some(175f64.to_radians()),
            step: None,
        }),
        ("fan", "splitter_ratio") => Some(Bounds {
            min: Some(0.0),
            max: Some(0.95),
            step: None,
        }),
        (
            "fan",
            "blade_angle"
            | "rake_angle"
            | "twist_axis_ratio"
            | "chord_reference_ratio"
            | "radius_ratio"
            | "end_chord_ratio",
        ) => slot_limits("propeller", slot),
        ("propeller", "end_chord_ratio") => Some(Bounds {
            min: Some(0.05),
            max: Some(1.0),
            step: None,
        }),
        ("propeller", "growth_ratio") => Some(Bounds {
            min: Some(1.0),
            max: Some(3.0),
            step: None,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_stay_stable_when_parameters_are_removed_or_renamed() {
        let mut params = Parameters::default();
        let d1 = params
            .add_dimension("60", Unit::MM, "Sketch1 width", Some(FeatureUid(1)))
            .unwrap();
        let d2 = params.add_dimension("40", Unit::MM, "", None).unwrap();
        params.remove(d1).unwrap();
        // The freed name is reused, the id is not.
        let d1_again = params.add_dimension("5", Unit::MM, "", None).unwrap();
        assert_ne!(d1_again, d1);
        assert_eq!(params.name(d1_again), "d1");
        assert_eq!(params.value(d2), Some(40.0));
        params.rename(d2, "height").unwrap();
        assert_eq!(params.find("height"), Some(d2));
        assert_eq!(params.value(d1), None);
        assert_eq!(params.owner(d2), None);
        assert_eq!(params.owner(d1_again), None);
    }

    #[test]
    fn a_formula_tells_how_a_parameter_follows_others() {
        let mut params = Parameters::default();
        let mut add = |name: &str, expression: &str| {
            let spec = ParamSpec::user(name, expression, Unit::MM);
            params.add(spec, None).unwrap()
        };
        let size = add("Size", "10 mm");
        let other = add("Other", "10 mm");
        let width = add("Width", "Size * 2 + Size");
        let outer = add("Outer", "Width + Other");
        // The one set, and those that depend on it through others.
        let formula = |params: &Parameters, id| params.formula_from(id, &[size]);
        assert!(formula(&params, size).is_some());
        assert_eq!(formula(&params, other), None);
        let before = formula(&params, width).expect("it follows Size");
        assert_eq!(before.named, [size]);
        let through = formula(&params, outer).expect("it follows Size through Width");
        assert_eq!(through.named, [width, other]);
        assert_eq!(params.formula_from(outer, &[]), None);

        // Another value of what it names and a rename change nothing.
        params.set_value(size, 15.0).unwrap();
        params.rename(size, "Diameter").unwrap();
        assert_eq!(
            params.get(width).unwrap().expression(),
            "Diameter * 2 + Diameter"
        );
        assert_eq!(formula(&params, width).as_ref(), Some(&before));
        assert_eq!(formula(&params, outer), Some(through));

        // Another expression of the same value does, also the same words of
        // another parameter; so does a limit.
        params.set_expression(width, "Other * 2 + Other").unwrap();
        assert_eq!(formula(&params, width), None);
        let other_s = params.formula_from(width, &[other]).unwrap();
        assert_eq!(other_s.text, before.text);
        assert_ne!(other_s, before);
        params.set_expression(width, "Diameter * 3").unwrap();
        let tripled = formula(&params, width).unwrap();
        assert_ne!(tripled, before);
        let limits = ParamLimits {
            max: Some("Other * 9".to_owned()),
            ..ParamLimits::default()
        };
        params.set_limits(width, limits).unwrap();
        let limited = formula(&params, width).unwrap();
        assert_eq!(limited.named, [size, other]);
        assert_ne!(limited.text, tripled.text);
    }

    #[test]
    fn expressions_follow_their_references() {
        let mut params = Parameters::default();
        let d1 = params
            .add_dimension("60", Unit::MM, "", Some(FeatureUid(1)))
            .unwrap();
        let d2 = params
            .add_dimension("d1 * 2 + 5 mm", Unit::MM, "", Some(FeatureUid(1)))
            .unwrap();
        assert_eq!(params.value(d2), Some(125.0));
        let changed = params.set_value(d1, 10.0).unwrap();
        assert_eq!(changed.into_iter().collect::<Vec<_>>(), vec![d1, d2]);
        assert_eq!(params.value(d2), Some(25.0));
        assert_eq!(params.get(d1).unwrap().expression(), "10 mm");
        // Renaming rewrites the reference; removing a referenced one fails.
        params.rename(d1, "width").unwrap();
        assert_eq!(params.get(d2).unwrap().expression(), "width * 2 + 5 mm");
        assert!(matches!(
            params.remove(d1),
            Err(ParameterError::Table(TableError::InUse { .. }))
        ));
        // A cycle is refused and changes nothing.
        let error = params.set_expression(d1, "d2 / 2").unwrap_err();
        assert_eq!(
            error.to_string(),
            "circular reference: width -> d2 -> width"
        );
        assert_eq!(params.value(d1), Some(10.0));
        assert!(params.set_value(d1, f64::NAN).is_err());
    }

    #[test]
    fn releasing_removes_unused_dimensions_in_order() {
        let mut params = Parameters::default();
        let owner = FeatureUid(3);
        let a = params
            .add_dimension("10", Unit::MM, "", Some(owner))
            .unwrap();
        let b = params
            .add_dimension("d1 * 2", Unit::MM, "", Some(owner))
            .unwrap();
        let c = params
            .add_dimension("5", Unit::MM, "", Some(owner))
            .unwrap();
        // c is still used by a feature; a only by b, which goes first.
        params.release(&BTreeSet::from([owner]), false, &|id| id == c);
        assert!(params.get(a).is_none() && params.get(b).is_none());
        assert_eq!(params.owner(c), None);
        assert_eq!(params.get(c).unwrap().kind(), ParamKind::User);
    }

    #[test]
    fn owners_released_together_take_what_they_use_of_each_other() {
        // mitcad#6722: each uses one of the other's, so neither order of
        // releasing them one by one would do.
        let (first, second) = (FeatureUid(3), FeatureUid(4));
        let owners = BTreeSet::from([first, second]);
        let mut params = Parameters::default();
        let mut add = |text: &str, owner: FeatureUid| {
            params
                .add_dimension(text, Unit::MM, "", Some(owner))
                .unwrap()
        };
        let a = add("10", first);
        let b = add("d1 / 2", second);
        let c = add("d2 + 1 mm", first);
        let mut kept = params.clone();
        params.release(&owners, false, &|_| false);
        assert_eq!(params.iter().count(), 0);

        // One that something else uses stays, with what it uses.
        kept.release(&owners, false, &|id| id == b);
        assert!(kept.get(c).is_none());
        for (id, value) in [(a, 10.0), (b, 5.0)] {
            assert_eq!(kept.owner(id), None);
            assert_eq!(kept.get(id).unwrap().kind(), ParamKind::User);
            assert_eq!(kept.value(id), Some(value));
        }
    }

    #[test]
    fn text_slots_take_text_parameters_only() {
        // mitcad#664.
        assert_eq!(slot_unit("texts[t5].text"), Unit::TEXT);
        assert_eq!(slot_unit("text"), Unit::MM);
        // A pipe end's texts; its bolts are a count, the rest of it lengths
        // (mitcad#7161).
        for slot in ["size", "class", "standard", "bolts.size"] {
            assert_eq!(slot_unit(&format!("mount.port.{slot}")), Unit::TEXT);
        }
        assert_eq!(slot_unit("mount.port.bolts.count"), Unit::NONE);
        for slot in ["diameter", "depth", "gap", "bolts.circle", "bolts.hole"] {
            assert_eq!(slot_unit(&format!("mount.port.{slot}")), Unit::MM);
        }
        assert!(fits_slot(Unit::TEXT, Unit::TEXT));
        assert!(!fits_slot(Unit::TEXT, Unit::NONE));
        assert!(!fits_slot(Unit::TEXT, Unit::MM));
        assert!(!fits_slot(Unit::NONE, Unit::TEXT));
        assert!(!fits_slot(Unit::MM, Unit::TEXT));
        assert_eq!(describe(Unit::TEXT), "a text");
        let mut params = Parameters::default();
        let label = params
            .add(ParamSpec::user("Label", "'6qt'", Unit::TEXT), None)
            .unwrap();
        let width = params.add_dimension("10", Unit::MM, "", None).unwrap();
        assert_eq!(params.text(label), Some("6qt"));
        assert_eq!(params.text(width), None);
        assert_ne!(params.read_bits(label), params.read_bits(width));
        assert_eq!(params.read_bits(width), Some(10f64.to_bits()));
        let before = params.read_bits(label);
        params.set_expression(label, "'8qt'").unwrap();
        assert_ne!(params.read_bits(label), before);
        assert!(expression_is_text(&params, "Label & 'x'"));
        assert!(!expression_is_text(&params, "d1 * 2"));
    }

    #[test]
    fn a_wing_structures_slots_have_their_units() {
        // Its slots by the ids of what they are in (mitcad#7196).
        for (slot, unit) in [
            ("ribs[r1].distribution.count", Unit::NONE),
            ("ribs[r1].distribution.spacing", Unit::MM),
            ("ribs[r1].distribution.positions[x1].ratio", Unit::NONE),
            ("ribs[r1].extra[x2].ratio", Unit::NONE),
            ("ribs[r1].extra[x2].distance", Unit::MM),
            ("ribs[r1].thickness", Unit::MM),
            ("ribs[r1].orientation.angle", Unit::DEG),
            ("ribs[r1].chord_start_ratio", Unit::NONE),
            ("overrides[r1:root].thickness", Unit::MM),
            ("overrides[r1:p1.3/6/root-p1].thickness", Unit::MM),
            ("overrides[r1:p1.3/6/root-p1].chord_end_ratio", Unit::NONE),
            (
                "overrides[r1:p1.3/6/root-p1].cutouts[s1].clearance",
                Unit::MM,
            ),
            ("spars[s1].section.diameter", Unit::MM),
            ("spars[s1].start.at_ratio", Unit::NONE),
            ("spars[s1].start.chord_distance", Unit::MM),
            ("spars[s1].rotation_angle", Unit::DEG),
            ("skin.upper_allowance", Unit::MM),
            ("edges[e1].section.width", Unit::MM),
            ("edges[e1].start.at_ratio", Unit::NONE),
            ("skins[k1].end.ratio", Unit::NONE),
            ("skins[k1].thickness", Unit::MM),
            ("lightening[l1].kept[x1].end_ratio", Unit::NONE),
            ("joints[j1].pins[x1].chord_ratio", Unit::NONE),
            ("controls[c1].hinges.count", Unit::NONE),
            ("controls[c1].up_angle", Unit::DEG),
            ("minimum_material", Unit::MM),
        ] {
            assert_eq!(slot_unit(slot), unit, "{slot}");
        }
        let count = slot_limits("wing_structure", "ribs[r1].distribution.count").expect("limits");
        assert_eq!(
            (count.min, count.max, count.step),
            (Some(2.0), Some(401.0), Some(1.0))
        );
        assert!(one_turn_slot("wing_structure", "spars[s1].rotation_angle"));
    }
}
