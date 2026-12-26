// SPDX-License-Identifier: MIT
//! A hub's Shaft Spline that mates with the spline of a shaft in another
//! component (`mate`, `mate_link`: mitcad#2708), when the hub is saved as a
//! design of its own or its design is edited in place (mitcad#6486). The
//! mating spline takes only its standard, sizes and angle from its mate, so
//! these are written into it as its own values and the mate goes: the sizes
//! are the values of the shaft's spline now, the angle is the one the hub's
//! spline has where the two are assembled, in the hub's coordinates.
//!
//! A hub's keyway (Shaft Groove) that mates the keyway of a shaft in
//! another component (mitcad#6397) is frozen alike (mitcad#6886): the
//! shaft's standard, the size its keyway found, a width typed there and the
//! angle.
//!
//! Replace Component finds the mate again through the places of links in
//! `replace_component/picks.rs`.

use mitcad_model_base::internal::values::resolve_value_as;

use super::save_component::{CutKind, CutReference, note_left_out};
use super::{DocState, Document, ModelError};
use crate::datum::Vec3;
use crate::features::shaft_groove::{self, GrooveKind, GrooveStandard, ShaftGrooveDef};
use crate::features::shaft_spline::{self, ShaftSplineDef, tooth_angle};
use crate::features::{FeatureDef, FeatureEntry, ValueInput, slot_label};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::transform::Transform;

/// Why a mate outside could not be frozen, for the person saving.
const NO_RESULT: &str = "the shaft's spline has no result to freeze";
const NO_KEYWAY: &str = "the shaft's keyway has no result to freeze";
const KEYWAY_ACROSS: &str = "the shaft's keyway lies across the bore where the two are assembled: place the hub on the shaft";

/// What a hub's keyway takes from the shaft's: the standard, the key's
/// width and a typed width of the keyway.
struct KeywaySizes {
    standard: GrooveStandard,
    size: f64,
    width: Option<f64>,
}

/// A value of its own for the field `slot` of `entry`, as one typed into
/// the feature's field is.
fn own_value(
    state: &mut DocState,
    entry: &FeatureEntry,
    slot: &str,
    value: f64,
) -> Result<ParamId, ModelError> {
    let comment = format!("{} {}", entry.name, slot_label(slot));
    let (id, _) = resolve_value_as(
        &mut state.parameters,
        slot,
        None,
        &ValueInput::Number(value),
        entry.uid,
        &comment,
        None,
    )?;
    Ok(id)
}

impl<K: Kernel> Document<K> {
    /// Freezes the mate outside of `def` (the definition of `entry`, a
    /// feature of a saved component), when it is a Shaft Spline or a keyway
    /// with one: the mate's standard and sizes and the angle become its own,
    /// their parameters added to `state`; noted in `references`. A mate
    /// without a result stays and is listed as left out.
    pub(super) fn freeze_mate(
        &self,
        state: &mut DocState,
        entry: &FeatureEntry,
        def: &mut FeatureDef,
        outside: &dyn Fn(&OccurrenceLink) -> bool,
        references: &mut Vec<CutReference>,
    ) -> Result<(), ModelError> {
        let (mate, link) = match def {
            FeatureDef::ShaftSpline(spline) => (spline.mate, spline.mate_link.clone()),
            FeatureDef::ShaftGroove(groove) => (groove.mate, groove.mate_link.clone()),
            _ => return Ok(()),
        };
        let (Some(mate), Some(link)) = (mate, link) else {
            return Ok(());
        };
        if !outside(&link) {
            return Ok(());
        }
        let left = match def {
            FeatureDef::ShaftSpline(spline) => {
                self.freeze_spline(state, entry, spline, mate, &link)?
            }
            FeatureDef::ShaftGroove(groove) => {
                self.freeze_keyway(state, entry, groove, mate, &link)?
            }
            _ => None,
        };
        note_left_out(
            references,
            entry,
            CutKind::Mate,
            self.state.assembly.path_name(&link.source.0),
            left,
        );
        Ok(())
    }

    /// Gives the hub's `spline` its mate's standard, sizes and angle as its
    /// own; why it could not, when it is left as it is.
    fn freeze_spline(
        &self,
        state: &mut DocState,
        entry: &FeatureEntry,
        spline: &mut ShaftSplineDef,
        mate: FeatureUid,
        link: &OccurrenceLink,
    ) -> Result<Option<&'static str>, ModelError> {
        let sizes = self
            .mate_sizes(mate)
            .zip(self.mated_angle(entry, spline, mate, link)?);
        let Some((sizes, angle)) = sizes else {
            return Ok(Some(NO_RESULT));
        };
        let mut own = |slot: &str, value: Option<f64>| {
            value
                .map(|value| own_value(state, entry, slot, value))
                .transpose()
        };
        spline.module = own("module", sizes.module)?;
        spline.teeth = own("teeth", sizes.teeth)?;
        spline.reference_diameter = own("reference_diameter", sizes.reference_diameter)?;
        spline.pressure_angle = own("pressure_angle", sizes.pressure_angle)?;
        spline.angle = own("angle", Some(angle))?;
        spline.standard = sizes.standard;
        spline.root = sizes.root;
        spline.size = sizes.size;
        spline.mate = None;
        spline.mate_link = None;
        Ok(None)
    }

    /// [`Self::freeze_spline`] of a hub's keyway `groove`: a width of its
    /// own stays, its depth, length and fit are its own already.
    fn freeze_keyway(
        &self,
        state: &mut DocState,
        entry: &FeatureEntry,
        groove: &mut ShaftGrooveDef,
        mate: FeatureUid,
        link: &OccurrenceLink,
    ) -> Result<Option<&'static str>, ModelError> {
        let Some(sizes) = self.keyway_sizes(mate) else {
            return Ok(Some(NO_KEYWAY));
        };
        let angle = match self.keyway_angle(entry, groove, mate, link)? {
            Ok(angle) => angle,
            Err(reason) => return Ok(Some(reason)),
        };
        groove.size = Some(own_value(state, entry, "size", sizes.size)?);
        if groove.width.is_none()
            && let Some(width) = sizes.width
        {
            groove.width = Some(own_value(state, entry, "width", width)?);
        }
        groove.angle = Some(own_value(state, entry, "angle", angle)?);
        groove.standard = Some(sizes.standard);
        groove.mate = None;
        groove.mate_link = None;
        Ok(None)
    }

    /// The definition of the shaft's spline `mate` with its values now; None
    /// when it is gone, is no spline, or mates itself.
    fn mate_sizes(&self, mate: FeatureUid) -> Option<ShaftSplineDef<f64>> {
        let FeatureDef::ShaftSpline(def) = &self.state.entry(mate)?.def else {
            return None;
        };
        if def.mate.is_some() {
            return None;
        }
        def.map_params(&mut |_, id: &ParamId| self.state.parameters.value(*id).ok_or(()))
            .ok()
    }

    /// The angle of the spaces of `spline` (the hub's, `entry`) about its
    /// bore: its result's, else (a suppressed one) where `link` shows tooth 1
    /// of the shaft's spline now, measured about the bore's axis.
    fn mated_angle(
        &self,
        entry: &FeatureEntry,
        spline: &ShaftSplineDef,
        mate: FeatureUid,
        link: &OccurrenceLink,
    ) -> Result<Option<f64>, ModelError> {
        if let Some(own) = self.kept_frame(entry.uid, shaft_spline::MOUNT) {
            let axis = std::array::from_fn(|r| own.linear[r][2]);
            return Ok(tooth_angle(axis, &own));
        }
        let Some(shaft) = self.kept_frame(mate, shaft_spline::MOUNT) else {
            return Ok(None);
        };
        let Some(bore) = self
            .body_shape(spline.body)
            .and_then(|shape| self.kernel().face_cylinder(shape, &spline.face).ok())
        else {
            return Ok(None);
        };
        let shaft = self.frozen_transform(entry.component, link)?.after(&shaft);
        Ok(tooth_angle(bore.axis.direction, &shaft))
    }

    /// What a hub's keyway takes from the shaft's keyway `mate`, with its
    /// values now; None when that is gone, is no keyway, or mates itself.
    fn keyway_sizes(&self, mate: FeatureUid) -> Option<KeywaySizes> {
        let FeatureDef::ShaftGroove(def) = &self.state.entry(mate)?.def else {
            return None;
        };
        if def.kind != GrooveKind::Keyway || def.mate.is_some() {
            return None;
        }
        let value = |id: ParamId| self.state.parameters.value(id);
        let width = match def.width {
            Some(id) => Some(value(id)?),
            None => None,
        };
        Some(KeywaySizes {
            standard: def.standard.unwrap_or(GrooveStandard::Din6885),
            size: value(def.size_parameter?)?,
            width,
        })
    }

    /// The angle of the hub's keyway `groove` (of `entry`) about its bore:
    /// its result's, else (a suppressed one) where `link` shows the shaft's
    /// keyway now; or why there is none.
    fn keyway_angle(
        &self,
        entry: &FeatureEntry,
        groove: &ShaftGrooveDef,
        mate: FeatureUid,
        link: &OccurrenceLink,
    ) -> Result<Result<f64, &'static str>, ModelError> {
        let column =
            |frame: &Transform, c: usize| -> Vec3 { std::array::from_fn(|r| frame.linear[r][c]) };
        // Its frame: x along the bore, z out of the hub's material, so
        // towards the axis.
        if let Some(own) = self.kept_frame(entry.uid, shaft_groove::MOUNT) {
            let out = column(&own, 2).map(|v| -v);
            return Ok(shaft_groove::angle_of(column(&own, 0), out).ok_or(KEYWAY_ACROSS));
        }
        let Some(shaft) = self.kept_frame(mate, shaft_groove::MOUNT) else {
            return Ok(Err(NO_KEYWAY));
        };
        let Some(bore) = self
            .body_shape(groove.body)
            .and_then(|shape| self.kernel().face_cylinder(shape, &groove.face).ok())
        else {
            return Ok(Err(NO_KEYWAY));
        };
        let shaft = self.frozen_transform(entry.component, link)?.after(&shaft);
        Ok(shaft_groove::angle_of(bore.axis.direction, column(&shaft, 2)).ok_or(KEYWAY_ACROSS))
    }

    /// The frame `name` the last result of a feature keeps; None without a
    /// result.
    fn kept_frame(&self, uid: FeatureUid, name: &str) -> Option<Transform> {
        let position = self.state.position(uid)?;
        self.result
            .results
            .get(position)
            .filter(|r| r.uid == uid && r.status.is_ok())
            .and_then(|r| r.output.as_ref())
            .and_then(|o| o.extras.mounts.as_ref())
            .and_then(|m| m.get(name).copied())
    }
}
