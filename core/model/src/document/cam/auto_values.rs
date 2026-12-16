// SPDX-License-Identifier: MIT
//! What a milling operation's empty fields work out to
//! (`cam_operation_auto`, mitcad#2813): the operation panels show them as
//! their Auto values before anything is generated. Each value is the one
//! the toolpath takes ([`Document::cam_compute_operation`]), through the
//! same helpers: the heights ([`Document::cam_op_levels`]), the step
//! down, stepover and helix radius from the tool ([`super::ToolShare`]),
//! the tool's cutting values and the Bottom its picks resolve.
//!
//! A value that cannot be worked out (nothing picked yet, no tool, a
//! floor not below the top) is left out: the panel says plain Auto. A
//! clearing whose regions lie at different depths gives `min` and `max`,
//! no `value`: each region is cut to its own floor. Turning setups and
//! live tools on a lathe give none.

use serde_json::{Map, Value, json};

use super::{
    Document, ModelError, NO_KIND, OpLevels, Outlines, ResolvedBottom, SetupFrame, ToolShare,
    contour_outlines, default_helix_radius, default_step_down, default_stepover,
    facing_auto_bottom, invalid, mill_bottom, region_auto_bottom,
};
use crate::cam::{
    CamOperation, CamOperationInput, CamSetup, CamTool, Entry, OperationKind, SetupRef, ValueKind,
    WorkMaterial,
};
use crate::kernel::Kernel;

/// Regions whose floors are this close share one depth (mm).
const SAME_DEPTH: f64 = 1e-6;

/// An entry `{value, source}`.
fn entry(value: f64, source: &str) -> Value {
    json!({"value": value, "source": source})
}

/// An entry of a value taken from the tool: `{value, source: "tool", of,
/// share}`.
fn tool_entry(share: ToolShare) -> Value {
    json!({"value": share.value, "source": "tool", "of": share.of, "share": share.share})
}

impl<K: Kernel> Document<K> {
    /// The `cam_operation_auto` query: the values an operation of `setup`
    /// takes with the fields of `input` (as `cam_operation_add` or
    /// `cam_operation_edit` takes them; those of the saved `operation`
    /// when it is edited), as `{values: {field: entry}}`. The design is
    /// unchanged.
    pub fn cam_operation_auto_json(
        &self,
        setup: &SetupRef,
        operation: Option<u32>,
        input: CamOperationInput,
    ) -> Result<Value, ModelError> {
        let setup = &self.state.cam.setups[self.cam_setup_index(setup)?];
        let op = self.cam_operation_with(setup, operation, input)?;
        Ok(json!({"values": self.cam_auto_values(setup, &op)}))
    }

    /// The operation `operation` of `setup` with `input`'s fields, or a
    /// new one made of them (its kind and tool), as a panel has it.
    pub(super) fn cam_operation_with(
        &self,
        setup: &CamSetup,
        operation: Option<u32>,
        input: CamOperationInput,
    ) -> Result<CamOperation, ModelError> {
        let mut op = match operation {
            Some(id) => {
                let (s, o) = self.cam_operation_index(id)?;
                self.state.cam.setups[s].operations[o].clone()
            }
            None => {
                let kind = input.kind.clone().ok_or_else(|| invalid(NO_KIND))?;
                let tool = input
                    .tool
                    .ok_or_else(|| invalid("An operation needs its tool's number."))?;
                self.new_cam_operation(setup, 0, String::new(), kind, tool)
            }
        };
        input.apply(&mut op);
        Ok(op)
    }

    /// The values of `op` in `setup` that can be worked out now.
    fn cam_auto_values(&self, setup: &CamSetup, op: &CamOperation) -> Map<String, Value> {
        let mut values = Map::new();
        if op.kind.is_turning() || self.cam_on_lathe(setup) {
            return values;
        }
        let Ok(sf) = self.cam_setup_frame(setup) else {
            return values;
        };
        // The holes a Hole Selection finds count as picked (H1b).
        let Ok(op) = self.cam_op_with_holes(setup, &sf, op) else {
            return values;
        };
        let op = op.as_ref();
        let tool = setup
            .machine
            .as_deref()
            .and_then(|m| self.state.cam.machine(m))
            .and_then(|m| m.tools.get(op.tool));
        let length = |v| self.cam_value(v, ValueKind::Length);
        if let Ok(levels) = self.cam_op_levels(op, &sf) {
            let OpLevels {
                top,
                clearance,
                retract,
                feed,
            } = levels;
            let set = |given: bool, value: f64, source: &str| {
                entry(value, if given { "set" } else { source })
            };
            values.insert("top".into(), set(op.depths.top.is_some(), top, "stock_top"));
            values.insert(
                "clearance".into(),
                set(op.heights.clearance.is_some(), clearance, "safe_height"),
            );
            let retract_entry = if op.heights.retract.is_some() {
                entry(retract, "set")
            } else if retract < clearance {
                json!({"value": retract, "source": "above_top", "above": retract - top})
            } else {
                entry(retract, "clearance")
            };
            values.insert("retract".into(), retract_entry);
            // Feed Height (LK4a): the retract height when not set.
            values.insert(
                "feed_height".into(),
                match feed {
                    Some(f) => entry(f, "set"),
                    None => entry(retract, "retract"),
                },
            );
            if let Some(bottom) = self.cam_auto_bottom_entry(setup, op, &sf, top) {
                // The cycle Auto takes (H2a): by the tool and the hole's
                // depth (the bottom as given or worked out).
                if let (OperationKind::Drill { .. }, Some(tool)) = (&op.kind, tool) {
                    let low = length(&op.depths.bottom)
                        .ok()
                        .flatten()
                        .or_else(|| bottom.get("value").and_then(Value::as_f64));
                    if let Some(low) = low {
                        let auto = crate::cam::DrillCycleType::auto(
                            matches!(tool.shape, crate::cam::ToolKind::SpotDrill { .. }),
                            top - low,
                            tool.diameter,
                        );
                        values.insert(
                            "drill_cycle".into(),
                            json!({"value": auto.word(), "source": "auto"}),
                        );
                    }
                }
                values.insert("bottom".into(), bottom);
            }
        }
        if let Some(tool) = tool {
            self.cam_tool_values(op, tool, setup.stock_material, &mut values);
            self.cam_chamfer_auto(op, tool, &mut values);
        }
        let uses_stock_to_leave = matches!(
            op.kind,
            OperationKind::Contour { .. }
                | OperationKind::Pocket
                | OperationKind::Adaptive { .. }
                | OperationKind::Rest { .. }
                | OperationKind::Roughing3d { .. }
                | OperationKind::RasterFinish { .. }
                | OperationKind::WaterlineFinish { .. }
        );
        if uses_stock_to_leave && let Ok(left) = length(&op.stock_to_leave) {
            let source = if left.is_some() { "set" } else { "none" };
            values.insert("stock_to_leave".into(), entry(left.unwrap_or(0.0), source));
        }
        values
    }

    /// The values of `op` that come from its tool: the step down, the
    /// cutting values (its row for the setup's stock `material` when it
    /// has one), the stepover and a helix's radius.
    fn cam_tool_values(
        &self,
        op: &CamOperation,
        tool: &CamTool,
        material: Option<WorkMaterial>,
        values: &mut Map<String, Value>,
    ) {
        let length = |v| self.cam_value(v, ValueKind::Length);
        let given = |value: f64| entry(value, "set");
        let uses_levels = !matches!(
            op.kind,
            OperationKind::RasterFinish { .. } | OperationKind::Chamfer2d { .. }
        );
        match length(&op.depths.step_down) {
            Ok(Some(v)) => {
                values.insert("step_down".into(), given(v));
            }
            Ok(None) if uses_levels => {
                values.insert(
                    "step_down".into(),
                    tool_entry(default_step_down(&op.kind, tool)),
                );
            }
            _ => {}
        }
        let row = tool.material_row(material);
        let cutting = tool.speeds_for(material);
        // Where the tool's speeds come from: its row for the stock's
        // material, or its plain speeds (and the material it has none for).
        let from = match (row, material) {
            (Some(row), _) => {
                json!({"source": "tool", "of": "cutting_data", "material": row.material})
            }
            (None, Some(m)) => json!({"source": "tool", "of": "cutting", "missing_material": m}),
            (None, None) => json!({"source": "tool", "of": "cutting"}),
        };
        for (key, value, kind, from_tool) in [
            (
                "spindle_rpm",
                &op.cutting.spindle_rpm,
                ValueKind::Number,
                cutting.map(|c| c.spindle_rpm),
            ),
            (
                "feed",
                &op.cutting.feed,
                ValueKind::Length,
                cutting.map(|c| c.feed),
            ),
            (
                "plunge_feed",
                &op.cutting.plunge_feed,
                ValueKind::Length,
                cutting.map(|c| c.plunge_feed),
            ),
        ] {
            match self.cam_value(value, kind) {
                Ok(Some(v)) => {
                    values.insert(key.into(), given(v));
                }
                Ok(None) => {
                    if let Some(v) = from_tool {
                        let mut auto = from.clone();
                        auto["value"] = json!(v);
                        values.insert(key.into(), auto);
                    }
                }
                Err(_) => {}
            }
        }
        let engine_tool = tool.engine().ok();
        match length(&op.stepover) {
            Ok(Some(v)) => {
                values.insert("stepover".into(), given(v));
            }
            Ok(None) => {
                if let Some(share) = engine_tool
                    .as_ref()
                    .and_then(|t| default_stepover(&op.kind, t))
                {
                    values.insert("stepover".into(), tool_entry(share));
                }
            }
            Err(_) => {}
        }
        if let Some(Entry::Helix { diameter, .. }) = &op.entry
            && diameter.is_some()
            && let Ok(Some(v)) = length(diameter)
        {
            values.insert("helix_diameter".into(), given(v));
            values.insert("helix_radius".into(), given(v / 2.0));
        } else if let Some(Entry::Helix { radius, .. }) = &op.entry {
            match length(radius) {
                Ok(Some(v)) => {
                    values.insert("helix_radius".into(), given(v));
                    values.insert("helix_diameter".into(), given(2.0 * v));
                }
                Ok(None) => {
                    let share = default_helix_radius(tool.diameter);
                    values.insert(
                        "helix_diameter".into(),
                        tool_entry(ToolShare {
                            value: 2.0 * share.value,
                            share: 2.0 * share.share,
                            ..share
                        }),
                    );
                    values.insert("helix_radius".into(), tool_entry(share));
                }
                Err(_) => {}
            }
        }
    }

    /// A 2D Chamfer's Chamfer Width, Chamfer Tip Offset and Chamfer
    /// Clearance (`chamfer_width`, `chamfer_tip_offset`,
    /// `chamfer_clearance`): set, or by default (`default`; the tip offset
    /// `sharp_tip` or `flat_tip` by the chamfer mill's tip).
    fn cam_chamfer_auto(&self, op: &CamOperation, tool: &CamTool, values: &mut Map<String, Value>) {
        let OperationKind::Chamfer2d {
            width,
            tip_offset,
            clearance,
            ..
        } = &op.kind
        else {
            return;
        };
        let Ok(engine_tool) = tool.engine() else {
            return;
        };
        let Ok((w, t, c)) = self.cam_chamfer_values(op, &engine_tool) else {
            return;
        };
        let source = |given: &Option<crate::cam::CamValue>, default: &str| {
            if given.is_some() { "set" } else { default }.to_owned()
        };
        values.insert("chamfer_width".into(), entry(w, &source(width, "default")));
        let tip = if t > 0.0 { "sharp_tip" } else { "flat_tip" };
        values.insert(
            "chamfer_tip_offset".into(),
            entry(t, &source(tip_offset, tip)),
        );
        values.insert(
            "chamfer_clearance".into(),
            entry(c, &source(clearance, "default")),
        );
    }

    /// Bottom as the toolpath resolves it on a mill: `{value, source}`, or
    /// `{min, max, source: "picks_by_region"}` for regions cut to floors at
    /// different depths; none when it cannot be resolved now. A rest
    /// machining that follows a chosen operation and has no areas of its
    /// own takes that operation's, as its toolpath does (mitcad#2915):
    /// `followed_picks` and `followed_picks_by_region`.
    fn cam_auto_bottom_entry(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &SetupFrame,
        top: f64,
    ) -> Option<Value> {
        let given = self.cam_value(&op.depths.bottom, ValueKind::Length).ok()?;
        if let Some(z) = given {
            return Some(entry(z, "set"));
        }
        let areas = || -> Option<(Outlines, bool)> { self.cam_area_outlines(setup, op, sf).ok() };
        let outlines = || -> Option<Outlines> { areas().map(|(outlines, _)| outlines) };
        let resolved = |r: ResolvedBottom| json!({"value": r.z, "source": r.source()});
        match &op.kind {
            OperationKind::Facing { .. } => {
                facing_auto_bottom(sf, top).map(|z| entry(z, "bodies_top"))
            }
            OperationKind::Contour { side } => {
                let outlines = outlines()?;
                let source = contour_outlines(&outlines, *side);
                if source.is_empty() {
                    return None;
                }
                mill_bottom(op, sf, None, &|| {
                    self.cam_contour_bottom(op, sf, source, *side, top)
                })
                .ok()
                .map(resolved)
            }
            OperationKind::Pocket | OperationKind::Adaptive { .. } | OperationKind::Rest { .. } => {
                let (outlines, followed) = areas()?;
                let depths = outlines
                    .regions
                    .iter()
                    .map(|(_, z)| region_auto_bottom(*z, top))
                    .collect::<Option<Vec<f64>>>()?;
                let low = depths.iter().copied().reduce(f64::min)?;
                let high = depths.iter().copied().reduce(f64::max)?;
                let (one, by_region) = if followed {
                    ("followed_picks", "followed_picks_by_region")
                } else {
                    ("picks", "picks_by_region")
                };
                Some(if high - low <= SAME_DEPTH {
                    entry(high, one)
                } else {
                    json!({"min": low, "max": high, "source": by_region})
                })
            }
            OperationKind::Drill { .. } => {
                if outlines()?.points.is_empty() {
                    return None;
                }
                mill_bottom(op, sf, None, &|| self.cam_drill_bottom(op, sf, top))
                    .ok()
                    .map(resolved)
            }
            OperationKind::Roughing3d { .. }
            | OperationKind::RasterFinish { .. }
            | OperationKind::WaterlineFinish { .. } => Some(entry(sf.stock_min[2], "stock_bottom")),
            _ => None,
        }
    }
}
