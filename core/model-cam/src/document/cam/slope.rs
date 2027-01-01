// SPDX-License-Identifier: MIT
//! Slope Finishing in the model: the bodies' surfaces and the boundaries
//! picked, given to the engine ([`mitcad_cam::ops::slope`]), and the
//! spacings its cusp height gives.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde_json::{Map, Value, json};

use super::boundary::Areas;
use super::{GONE_BODY, SetupFrame, cam_surface_tolerance, run};
use crate::cam::{CamInput, CamOperation, CamSetup, CamTool, OperationKind, ValueKind};
use crate::document::Document;
use crate::kernel::Kernel;
use crate::topo::FaceName;
use mitcad_cam as engine;
use mitcad_cam::collision::TriMesh;
use mitcad_cam::ops::{Avoid, SlopeOp, Surface};
use mitcad_cam::toolpath::Toolpath;

/// Said on an operation that left the level floors out.
const FLOORS_LEFT: &str = "The level floors are left out: finish them with Horizontal Finishing, or untick Exclude Flat Areas.";

/// Said when the Avoid Clearance is below 0.
const CLEARANCE_WRONG: &str = "The Avoid Clearance must be 0 or more.";

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamSlopeOps<K: Kernel> {
    /// The engine's values of a Slope Finishing's kind.
    fn cam_slope_kind(&self, op: &CamOperation) -> Result<Value, String>;

    /// The toolpath of a Slope Finishing within each of `boundaries` (all
    /// over the bodies for none): `value` the engine's operation but for
    /// its boundary and its kind's values; what it left goes to `notes`.
    /// The stock the operations before it left is not looked at.
    #[allow(clippy::too_many_arguments)]
    fn cam_slope(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        boundaries: &[Value],
        value: &Value,
        extra: &Map<String, Value>,
        tool: &engine::Tool,
        notes: &mut Vec<String>,
    ) -> Result<Toolpath, String>;

    /// The faces the operation keeps away from, in the work coordinates;
    /// none when it has none.
    fn cam_faces_to_avoid(
        &self,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Option<Surface>, String>;

    /// The split angle, the cusp height, the spacings and the overlap a
    /// Slope Finishing works with, for its panel.
    fn cam_slope_auto(&self, op: &CamOperation, tool: &CamTool, values: &mut Map<String, Value>);
}

impl<K: Kernel> CamSlopeOps<K> for Document<K> {
    fn cam_slope_kind(&self, op: &CamOperation) -> Result<Value, String> {
        let OperationKind::SlopeFinish {
            angle,
            slope,
            cusp,
            overlap,
            exclude_flats,
            contact_only,
            shallow,
            areas,
            slope_from,
            slope_to,
            order,
            by_depth,
            spiral_steep,
            spiral_shallow,
            both_ways,
            no_engagement_feed,
            avoid_clearance: _,
        } = &op.kind
        else {
            unreachable!("a slope finishing")
        };
        let degrees = |v| self.cam_value(v, ValueKind::Angle);
        let length = |v| self.cam_value(v, ValueKind::Length);
        Ok(
            json!({"angle": degrees(angle)?.unwrap_or(0.0), "split": degrees(slope)?,
                  "cusp": length(cusp)?, "overlap": length(overlap)?,
                  "stepover": length(&op.stepover)?,
                  "step_down": length(&op.depths.step_down)?,
                  "floors": !exclude_flats, "contact_only": contact_only,
                  "shallow": shallow, "areas": areas,
                  "slope_from": degrees(slope_from)?, "slope_to": degrees(slope_to)?,
                  "order": order, "by_depth": by_depth,
                  "spiral_steep": spiral_steep, "spiral_shallow": spiral_shallow,
                  "both_ways": both_ways, "no_engagement_feed": length(no_engagement_feed)?}),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn cam_slope(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        boundaries: &[Value],
        value: &Value,
        extra: &Map<String, Value>,
        tool: &engine::Tool,
        notes: &mut Vec<String>,
    ) -> Result<Toolpath, String> {
        let surface = self.cam_surface(setup, sf, op)?;
        let faces = self.cam_faces_to_avoid(sf, op)?;
        let avoid = match (&faces, &op.kind) {
            (
                Some(faces),
                OperationKind::SlopeFinish {
                    avoid_clearance, ..
                },
            ) => {
                let clearance = self
                    .cam_value(avoid_clearance, ValueKind::Length)?
                    .unwrap_or(0.0);
                if clearance < 0.0 {
                    return Err(CLEARANCE_WRONG.to_owned());
                }
                Some(Avoid { faces, clearance })
            }
            _ => None,
        };
        let mut value = value.clone();
        if let (Some(into), Value::Object(from)) = (value.as_object_mut(), self.cam_slope_kind(op)?)
        {
            into.extend(from);
        }
        let everywhere = [Value::Null];
        let boundaries = if boundaries.is_empty() {
            &everywhere
        } else {
            boundaries
        };
        let mut all = Toolpath::default();
        let mut left = false;
        let mut areas = Areas::default();
        for boundary in boundaries {
            value["boundary"] = boundary.clone();
            let path = run::<SlopeOp>(value.clone(), extra, |o| {
                areas.take(
                    engine::ops::slope_finish_clear_of(o, &surface, tool, avoid).map(|done| {
                        left |= done.floors_left;
                        done.toolpath
                    }),
                )
            })?;
            all.moves.extend(path.moves);
        }
        notes.extend(areas.done()?);
        if left {
            notes.push(FLOORS_LEFT.to_owned());
        }
        let lift = value["stock_to_leave"].as_f64().unwrap_or(0.0);
        notes.extend(super::held_by_the_shank(
            &surface,
            tool,
            [lift, lift],
            &all,
        )?);
        Ok(all)
    }

    fn cam_faces_to_avoid(
        &self,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Option<Surface>, String> {
        let mut mesh = TriMesh::default();
        let mut read = BTreeMap::new();
        for input in &op.inputs {
            let CamInput::Avoid { body, face, .. } = input else {
                continue;
            };
            let (listed, part) = &*match read.entry(*body) {
                Entry::Occupied(read) => read.into_mut(),
                Entry::Vacant(place) => {
                    let shape = self.body_shape(*body).ok_or_else(|| GONE_BODY.to_owned())?;
                    let listed = self
                        .kernel()
                        .faces(shape)
                        .map_err(|_| "A face of the operation cannot be read.".to_owned())?;
                    let part = self
                        .kernel()
                        .measured_triangle_mesh_faces(shape, &cam_surface_tolerance())
                        .map_err(|_| "A face of the operation cannot be meshed.".to_owned())?;
                    place.insert((listed, part))
                }
            };
            let is_it: Vec<bool> = listed
                .iter()
                .map(|info| {
                    let mut names = info.names.iter().filter_map(|n| n.parse::<FaceName>().ok());
                    names.any(|n| n.matches(face))
                })
                .collect();
            if !is_it.contains(&true) {
                return Err("A face of the operation is gone.".to_owned());
            }
            let picked = self.cam_input_placement(input)?;
            for moved in self.cam_nest_moves(sf, input)? {
                let placement = moved.after(&picked);
                let mirrored = placement.determinant() < 0.0;
                let base = mesh.vertices.len() as u32;
                let points = part.mesh.vertices.iter();
                mesh.vertices
                    .extend(points.map(|p| sf.frame.to_work(placement.apply_point(*p))));
                for (t, on) in part.mesh.triangles.iter().zip(&part.faces) {
                    if is_it.get(*on as usize) == Some(&true) {
                        let [a, b, c] = t.map(|i| i + base);
                        mesh.triangles
                            .push(if mirrored { [a, c, b] } else { [a, b, c] });
                    }
                }
            }
        }
        if mesh.triangles.is_empty() {
            return Ok(None);
        }
        Surface::new(&mesh).map(Some).map_err(|e| e.message)
    }

    fn cam_slope_auto(&self, op: &CamOperation, tool: &CamTool, values: &mut Map<String, Value>) {
        let OperationKind::SlopeFinish {
            slope,
            cusp,
            overlap,
            ..
        } = &op.kind
        else {
            return;
        };
        let (Ok(mut kind), Ok(tool)) = (self.cam_slope_kind(op), tool.engine()) else {
            return;
        };
        if let Some(kind) = kind.as_object_mut() {
            kind.extend(
                [
                    ("top", json!(0.0)),
                    ("bottom", json!(-1.0)),
                    ("heights", json!({"clearance": 1.0, "retract": 1.0})),
                    (
                        "cutting",
                        json!({"spindle_rpm": 1.0, "feed": 1.0, "plunge_feed": 1.0}),
                    ),
                ]
                .map(|(k, v)| (k.to_owned(), v)),
            );
        }
        let Ok(engine_op) = serde_json::from_value::<SlopeOp>(kind) else {
            return;
        };
        let source = |set: bool, auto: &'static str| if set { "set" } else { auto };
        let mut put = |key: &str, value: f64, source: &str| {
            values.insert(key.into(), json!({"value": value, "source": source}));
        };
        put(
            "slope",
            engine_op.split_angle(),
            source(slope.is_some(), "default"),
        );
        put(
            "cusp",
            engine_op.cusp_height(),
            source(cusp.is_some(), "default"),
        );
        if let Ok(spacing) = engine_op.spacing(&tool) {
            put(
                "stepover",
                spacing.stepover,
                source(op.stepover.is_some(), "cusp"),
            );
            put(
                "step_down",
                spacing.step_down,
                source(op.depths.step_down.is_some(), "cusp"),
            );
            put(
                "overlap",
                engine_op.overlap_for(spacing),
                source(overlap.is_some(), "spacing"),
            );
        }
    }
}
