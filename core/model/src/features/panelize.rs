// SPDX-License-Identifier: MIT
//! Panelize (mitcad#2005): the chosen planar faces of a body split off as
//! panels of one thickness, for cabinetry. Each face's slab, the face
//! extruded `thickness` into the body and intersected with it, becomes a
//! body of its own, `<feature>.b<i>` for the i-th face; what is left of
//! the body stays the body (its id), so the next Panelize works on it.
//! With `split_remainder` (mitcad#7514) each loose solid of what is left is
//! a body, named and remembered as a cut's pieces are (`pieces.rs`): one
//! keeps the body's id, the others are bodies of the feature numbered from
//! [`PIECE_BASE`] up, clear of the panels'. Without it, as in designs saved
//! before it, what is left stays one body, in however many solids.
//! Panels made first run through the corners: the order of the steps
//! decides the joints. With `remove_remainder` the body left after this
//! step goes (the block inside a cabinet, on the last step).
//!
//! The slabs of one step must not overlap (faces that meet at an edge go
//! in separate steps), else the feature fails in words, the faces painted.
//! With `result` `components` each panel goes into a component of its own:
//! the document adds a `component_from_bodies` feature after the Panelize
//! for each (`document/panelize.rs`), which keeps that in step with edits.
//! The panels are named after their face's outward normal in the
//! component's axes (−X Left, +X Right, −Y Front, +Y Back, −Z Bottom, +Z
//! Top; otherwise `Panel <n>`) and take the body's material.
//!
//! With `sheet_parts` (mitcad#3337) each panel is a sheet part of one
//! panel: rebuilt from its face as a sheet of the `rules` the document adds
//! before the Panelize (thickness the Panelize's, the process left to the
//! material), with its sheet state, so that the sheet list, cut sheets and
//! nesting take it with its flat size along its own edges. A panel that is
//! no flat plate of the thickness behind its face (a slanted wall) stays a
//! plain body, with a warning in words.
//!
//! The slabs are the geometry kernel's: an extrusion of a body face
//! ([`Kernel::extrude_face`]) and booleans, so no kernel family of its own.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::mapping::map_params;
use super::sheet_contour::rules_of;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::ComponentUid;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{BooleanOp, FaceExtrudeSpec, Kernel, PlacedPair};
use crate::notice::NoticePlace;
use crate::parameters::ParamId;
use crate::sheet::SheetChange;
use crate::sheet::folded::{PanelPlate, panel_plate};
use crate::topo::FaceName;
use crate::transform::Transform;

/// Where the panels go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelResult {
    /// Bodies in the feature's component.
    #[default]
    Bodies,
    /// Each panel in a component of its own.
    Components,
}

impl PanelResult {
    fn is_bodies(&self) -> bool {
        *self == Self::Bodies
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct PanelizeDef<P = ParamId> {
    pub body: BodyUid,
    /// The planar faces split off, one panel each, in this order.
    pub faces: Vec<FaceName>,
    /// The panels' thickness (mm, > 0), into the body from each face.
    pub thickness: P,
    #[serde(default, skip_serializing_if = "PanelResult::is_bodies")]
    pub result: PanelResult,
    /// The body left after this step is removed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub remove_remainder: bool,
    /// Each loose solid left of the body a body of its own (mitcad#7514).
    /// Off when left out, so that saved designs keep the one body their
    /// later features name.
    #[serde(default, skip_serializing_if = "is_false")]
    pub split_remainder: bool,
    /// Each panel a sheet part of one panel (mitcad#3337): listed with its
    /// dimensions in the sheet list, on cut sheets and in nesting. Off
    /// when left out, so that saved designs stay as they were.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sheet_parts: bool,
    /// The sheet rules of the panels with `sheet_parts`: a `sheet_rules`
    /// feature the document adds right before the Panelize, its thickness
    /// the Panelize's (`document/panelize.rs`); kept by an edit that
    /// leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<FeatureUid>,
}

impl<P> PanelizeDef<P> {
    pub const TYPE: &'static str = "panelize";
    pub const BASE_NAME: &'static str = "Panelize";

    map_params! {
        PanelizeDef {
            body: copy,
            faces: clone,
            thickness: param,
            result: copy,
            remove_remainder: copy,
            split_remainder: copy,
            sheet_parts: copy,
            rules: copy,
        }
    }
}

/// The number of the first body a Panelize makes of a loose piece left of
/// its body (mitcad#7514): past every panel's, whatever faces an edit adds.
pub const PIECE_BASE: u32 = 100_000;

/// The body of the i-th face's panel.
pub fn panel_body(feature: FeatureUid, index: usize) -> BodyUid {
    BodyUid::new(feature, index as u32)
}

/// A panel's name by its face's outward normal (unit) in the component's
/// axes: Left, Right, Front, Back, Bottom or Top along an axis, else
/// `Panel <index + 1>`.
pub fn panel_name(normal: Option<[f64; 3]>, index: usize) -> String {
    const NAMES: [[&str; 2]; 3] = [["Left", "Right"], ["Front", "Back"], ["Bottom", "Top"]];
    normal
        .and_then(|n| {
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            (0..3).find_map(|k| {
                let along = n[k] / length;
                (length > 1e-12 && along.abs() > 1.0 - 1e-6)
                    .then(|| NAMES[k][usize::from(along > 0.0)].to_owned())
            })
        })
        .unwrap_or_else(|| format!("Panel {}", index + 1))
}

/// Whether a sheet state is a valid sheet part of a Panelize (mitcad#3337):
/// its panel is one a feature `is_panelize` names made.
pub(crate) fn is_panel_sheet(
    state: &crate::sheet::SheetState,
    is_panelize: &dyn Fn(FeatureUid) -> bool,
) -> bool {
    state.status() == "valid"
        && state.charts.iter().any(|chart| match chart.domain {
            crate::sheet::SheetDomainRef::Panel(id) => is_panelize(id.feature),
            crate::sheet::SheetDomainRef::Bend(_) => false,
        })
}

/// The warning of a feature after which a Panelize's sheet part `body` is
/// no longer one (mitcad#3337), `after` its sheet state then: none while
/// it is still valid (a hole cut through it keeps it a sheet part).
pub(crate) fn left_sheet_list(
    body: BodyUid,
    after: Option<&crate::sheet::SheetState>,
) -> Option<String> {
    let raw = match after {
        None => "its sheet state was removed".to_owned(),
        Some(state) => state.invalidated.as_ref()?.message.clone(),
    };
    let reason = crate::sheet::user_reason(&raw);
    Some(crate::notice::said(
        format!(
            "a panel made as a sheet part is no longer one and has left the sheet list: {reason}"
        ),
        format!("sheet part {body} has left the sheet list: {raw}"),
    ))
}

/// Why a Panelize's sheet rules give its sheet parts nothing (mitcad#3471),
/// in words: the rules failed (with their own reason) or are suppressed;
/// the rules' id only in the detail. `raw`: what reading them said. The
/// rules' result is a read, so that the cache does not give a failure of
/// one cause for another (failed rules then suppressed ones read no rules
/// either way).
fn rules_unavailable<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    rules: FeatureUid,
    raw: &str,
) -> String {
    let result = ctx.env.result_of(rules);
    let version = result.and_then(|r| r.output.as_ref()).map(|o| o.version);
    ctx.reads
        .push(crate::recompute::Read::Output(rules, version));
    match result.map(|r| &r.status) {
        Some(crate::recompute::FeatureStatus::Failed(error)) => crate::notice::said_around(
            |reason| format!("the sheet rules of its sheet parts failed: {reason}"),
            &format!("sheet rules {rules} failed: "),
            &error.text(),
        ),
        Some(crate::recompute::FeatureStatus::Suppressed) => crate::notice::said(
            "the sheet rules of its sheet parts are suppressed: unsuppress them, or turn Sheet \
             Parts off",
            format!("sheet rules {rules} are suppressed"),
        ),
        _ => crate::notice::said(
            "the sheet rules of its sheet parts are not available before it in the timeline",
            raw,
        ),
    }
}

fn check_thickness(thickness: f64) -> Result<(), String> {
    if thickness > 0.0 && thickness.is_finite() {
        Ok(())
    } else {
        Err(crate::notice::said(
            "the panel thickness must be greater than zero",
            format!("the panel thickness must be greater than zero, got {thickness}"),
        ))
    }
}

impl FeatureInfo for PanelizeDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        if let Some(rules) = self.rules {
            references.features.insert(rules);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        if let Some(rules) = self.rules
            && !matches!(ctx.feature(rules)?.def, super::FeatureDef::SheetRules(_))
        {
            return Err(format!("{rules} is not a sheet rules feature"));
        }
        check_faces(ctx, &self.faces, "faces to panelize")
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        check_thickness(value(self.thickness))
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body]).making_own_bodies()
    }

    fn stored(&self) -> bool {
        true
    }
}

/// One shape of a boolean's pieces: None when there are none.
fn one_shape<K: Kernel>(kernel: &K, pieces: Vec<K::Shape>) -> Result<Option<K::Shape>, String> {
    match pieces.len() {
        0 => Ok(None),
        1 => Ok(pieces.into_iter().next()),
        _ => kernel.compound(&pieces).map(Some).map_err(kernel_error),
    }
}

impl<K: Kernel> Evaluate<K> for PanelizeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let thickness = ctx.param(self.thickness)?;
        check_thickness(thickness)?;
        // The panels' numbers end where the loose pieces' begin.
        if self.faces.len() > PIECE_BASE as usize {
            return Err("too many panels in one step".to_owned());
        }
        let shape = ctx.surface_body(self.body)?;
        let faces = require_faces(ctx, self.body, &shape, &self.faces)?;
        let body = self.body.to_string();
        let place = |face: &FaceName| NoticePlace::face(face.to_string()).in_body(&body);
        let mut tools = Vec::with_capacity(faces.len());
        let mut panels = Vec::with_capacity(faces.len());
        for (found, key) in faces.iter().zip(&self.faces) {
            // Planar faces only: the face's plane is the panel's.
            if ctx.kernel.face_plane(&shape, found).is_err() {
                return Err(crate::notice::placed(
                    "a face to panelize is not planar: panels are made of planar faces",
                    place(key),
                    format!("face {key} is not planar: panels are made of planar faces"),
                ));
            }
            let spec = FaceExtrudeSpec {
                feature: ctx.uid,
                body: &shape,
                face: found,
                key,
                reversed: true,
                start: 0.0,
                side1: crate::kernel::SideEnd::Distance(thickness),
                side2: None,
                direction: None,
                taper1: 0.0,
                taper2: 0.0,
                walls1: None,
                walls2: None,
                profile_offset: 0.0,
            };
            let slab = ctx
                .kernel
                .extrude_face(&spec)
                .map_err(|e| crate::notice::about_place(place(key), &kernel_error(e)))?;
            let common = ctx
                .kernel
                .boolean(BooleanOp::Intersect, &[&shape], &slab)
                .map_err(|e| crate::notice::about_place(place(key), &kernel_error(e)))?;
            let pieces = common.pieces.into_iter().map(|p| p.shape).collect();
            let Some(panel) = one_shape(ctx.kernel, pieces)? else {
                return Err(crate::notice::placed(
                    "a face's panel holds no material of the body",
                    place(key),
                    format!("the panel of face {key} holds no material of body {body}"),
                ));
            };
            tools.push(slab);
            panels.push(panel);
        }
        // Panels of one step must not overlap: faces that meet at an edge
        // go in separate steps, so that the order decides the joint.
        let mut pairs = Vec::new();
        let mut which = Vec::new();
        for i in 0..panels.len() {
            for j in i + 1..panels.len() {
                pairs.push(PlacedPair {
                    a: &panels[i],
                    a_placement: Transform::IDENTITY,
                    b: &panels[j],
                    b_placement: Transform::IDENTITY,
                });
                which.push((i, j));
            }
        }
        if !pairs.is_empty() {
            let volumes = ctx
                .kernel
                .overlap_volumes(&pairs, 1e-6)
                .map_err(kernel_error)?;
            if let Some(&(i, j)) = which
                .iter()
                .zip(&volumes)
                .find(|(_, volume)| **volume > 1e-6)
                .map(|(pair, _)| pair)
            {
                let (a, b) = (&self.faces[i], &self.faces[j]);
                return Err(crate::notice::said_at(
                    "the panels of two faces overlap: faces that meet at an edge are \
                     panelized in separate steps, the first one running through the corner",
                    format!(
                        "the panels of faces {a} and {b} overlap: faces that meet at an edge \
                         are panelized in separate steps"
                    ),
                    [place(a), place(b)],
                ));
            }
        }
        // Each panel a sheet part of one panel (mitcad#3337) with its sheet
        // state; one that cannot be stays a plain body, and says why.
        let mut sheets = BTreeMap::new();
        if self.sheet_parts
            && let Some(rules_uid) = self.rules
        {
            let (rules, rules_version) =
                rules_of(ctx, rules_uid).map_err(|raw| rules_unavailable(ctx, rules_uid, &raw))?;
            let owner = ctx
                .env
                .owners
                .get(&self.body)
                .copied()
                .unwrap_or(ComponentUid::ROOT);
            for (i, panel) in panels.iter_mut().enumerate() {
                let body = panel_body(ctx.uid, i);
                let plate = PanelPlate {
                    source: &shape,
                    face: &faces[i],
                    slab: &*panel,
                    panel: body,
                    slot: u32::try_from(i).map_err(|_| "too many panels in one step")?,
                    owner,
                    rules: rules_uid,
                    rules_version: rules_version.clone(),
                };
                match panel_plate(ctx, plate, &rules) {
                    Ok((sheet, state)) => {
                        *panel = sheet;
                        sheets.insert(body, SheetChange::Set(state));
                    }
                    Err(error) => {
                        let key = &self.faces[i];
                        let message = crate::notice::said_around(
                            |reason| {
                                format!("a panel stays a plain body, not a sheet part: {reason}")
                            },
                            &format!("panel {body} of face {key} stays a plain body: "),
                            &error,
                        );
                        ctx.warn_at(message, vec![place(key)]);
                    }
                }
            }
        }
        let mut changes = Vec::with_capacity(panels.len() + 1);
        if self.remove_remainder {
            changes.push(BodyChange::Remove(self.body));
        } else {
            let mut remainder = Some(shape);
            for tool in &tools {
                let Some(left) = remainder else { break };
                let cut = ctx
                    .kernel
                    .boolean(BooleanOp::Cut, &[&left], tool)
                    .map_err(kernel_error)?;
                remainder = if cut.touched.first().copied().unwrap_or(true) {
                    one_shape(
                        ctx.kernel,
                        cut.pieces.into_iter().map(|p| p.shape).collect(),
                    )?
                } else {
                    Some(left)
                };
            }
            let pieces = match remainder {
                Some(left) if self.split_remainder => {
                    let solids = ctx.kernel.solids(&left).map_err(kernel_error)?;
                    if solids.len() > 1 { solids } else { vec![left] }
                }
                left => left.into_iter().collect(),
            };
            let named = if self.split_remainder {
                ctx.next_body = PIECE_BASE;
                ctx.piece_ids(self.body, pieces)
            } else {
                pieces.into_iter().map(|left| (self.body, left)).collect()
            };
            // Nothing is left for it: the panels took the whole body, or
            // the piece that had its id.
            if !named.iter().any(|(id, _)| *id == self.body) {
                changes.push(BodyChange::Remove(self.body));
            }
            changes.extend(
                named
                    .into_iter()
                    .map(|(id, left)| BodyChange::Set(id, left)),
            );
        }
        for (i, panel) in panels.into_iter().enumerate() {
            changes.push(BodyChange::Set(panel_body(ctx.uid, i), panel));
        }
        Ok(FeatureOutput {
            changes,
            sheets,
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::panel_name;

    #[test]
    fn panels_are_named_by_their_normal() {
        assert_eq!(panel_name(Some([-1.0, 0.0, 0.0]), 0), "Left");
        assert_eq!(panel_name(Some([1.0, 0.0, 0.0]), 0), "Right");
        assert_eq!(panel_name(Some([0.0, -1.0, 0.0]), 0), "Front");
        assert_eq!(panel_name(Some([0.0, 2.0, 0.0]), 0), "Back");
        assert_eq!(panel_name(Some([0.0, 0.0, -1.0]), 0), "Bottom");
        assert_eq!(panel_name(Some([0.0, 0.0, 1.0]), 0), "Top");
        assert_eq!(panel_name(Some([0.6, 0.8, 0.0]), 2), "Panel 3");
        assert_eq!(panel_name(None, 0), "Panel 1");
    }
}
