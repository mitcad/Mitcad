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

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Map, Value, json};

use super::{
    Document, ModelError, NO_KIND, OpLevels, Outlines, ResolvedBottom, SetupFrame, ToolShare,
    contour_outlines, default_helix_radius, default_min_ramp, default_step_down, default_stepover,
    facing_auto_bottom, invalid, mill_bottom, region_auto_bottom,
};
use crate::cam::{
    AdaptiveSettings, CamMachine, CamOperation, CamOperationInput, CamSetup, CamTool, CamValue,
    Entry, OperationKind, RAMP_SHARE, SetupRef, ToolKind, ValueKind,
};
use crate::kernel::Kernel;
use mitcad_cam::cutting_data::Limit;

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

/// Commands and queries of this file, on a document.
pub trait CamAutoValuesCommands<K: Kernel> {
    /// The `cam_operation_auto` query: the values an operation of `setup`
    /// takes with the fields of `input` (as `cam_operation_add` or
    /// `cam_operation_edit` takes them; those of the saved `operation`
    /// when it is edited), as `{values: {field: entry}}`. The design is
    /// unchanged.
    fn cam_operation_auto_json(
        &self,
        setup: &SetupRef,
        operation: Option<u32>,
        input: CamOperationInput,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamAutoValuesCommands<K> for Document<K> {
    fn cam_operation_auto_json(
        &self,
        setup: &SetupRef,
        operation: Option<u32>,
        input: CamOperationInput,
    ) -> Result<Value, ModelError> {
        let setup = &self.state().cam.setups[self.cam_setup_index(setup)?];
        let op = self.cam_operation_with(setup, operation, input)?;
        Ok(json!({"values": self.cam_auto_values(setup, &op)}))
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamAutoValuesOps<K: Kernel> {
    /// The operation `operation` of `setup` with `input`'s fields, or a
    /// new one made of them (its kind and tool), as a panel has it.
    fn cam_operation_with(
        &self,
        setup: &CamSetup,
        operation: Option<u32>,
        input: CamOperationInput,
    ) -> Result<CamOperation, ModelError>;

    /// The values of `op` in `setup` that can be worked out now.
    fn cam_auto_values(&self, setup: &CamSetup, op: &CamOperation) -> Map<String, Value>;

    /// The values of `op` that come from its tool and the calculator: the
    /// step down and the cutting values (for the setup's stock and
    /// `machine`, else the tool's own, with why), the stepover and a helix's
    /// radius.
    fn cam_tool_values(
        &self,
        setup: &CamSetup,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        values: &mut Map<String, Value>,
    );

    /// A 2D Chamfer's Chamfer Width, Chamfer Tip Offset and Chamfer
    /// Clearance (`chamfer_width`, `chamfer_tip_offset`,
    /// `chamfer_clearance`): set, or by default (`default`; the tip offset
    /// `sharp_tip` or `flat_tip` by the chamfer mill's tip).
    fn cam_chamfer_auto(&self, op: &CamOperation, tool: &CamTool, values: &mut Map<String, Value>);

    /// A V-Carve's Start Depth, Sharp Corner Angle, Tolerance and Flat
    /// Stepover (`vcarve_start_depth`, `vcarve_sharp_corner_angle`,
    /// `vcarve_tolerance`, `vcarve_flat_stepover`, mitcad#5828): set, or by
    /// default (`default`). The Flat Stepover's default is 40 % of the
    /// width the V-bit cuts at the Flat Depth (where its cone or flutes
    /// end without one), at most its flat tip's width.
    fn cam_vcarve_auto(&self, op: &CamOperation, tool: &CamTool, values: &mut Map<String, Value>);

    /// The end mill offered for a pointed V-bit's flat floor (mitcad#5834,
    /// `vcarve_clearance_tool`, source `offered`): with a Flat Depth set, a
    /// V-bit without a flat tip and no V-Carve Clearance before the
    /// V-Carve yet, the largest flat end mill of the setup's machine that is
    /// not wider than the V-bit; none when the machine has none.
    fn cam_vcarve_clearance_offer(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        values: &mut Map<String, Value>,
    );

    /// A Helical Bore's Pitch, Ramping Angle and Finishing Stock
    /// (`bore_pitch`, `bore_angle`, `bore_finish_stock`, mitcad#6014): set,
    /// or by default; the pitch left out is what the angle gives in the
    /// widest hole's wall pass (`angle`), the angle left out beside a Pitch
    /// `none`, the stock the least of its holes'.
    fn cam_bore_auto(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &super::SetupFrame,
        tool: &CamTool,
        values: &mut Map<String, Value>,
    );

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
    ) -> Option<Value>;
}

impl<K: Kernel> CamAutoValuesOps<K> for Document<K> {
    fn cam_operation_with(
        &self,
        setup: &CamSetup,
        operation: Option<u32>,
        input: CamOperationInput,
    ) -> Result<CamOperation, ModelError> {
        let mut op = match operation {
            Some(id) => {
                let (s, o) = self.cam_operation_index(id)?;
                self.state().cam.setups[s].operations[o].clone()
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

    fn cam_auto_values(&self, setup: &CamSetup, op: &CamOperation) -> Map<String, Value> {
        let mut values = Map::new();
        // Where its thread is not the model's (mitcad#7221).
        if let Some(notice) = self.cam_thread_notice(setup, op) {
            values.insert("thread_notice".into(), notice);
        }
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
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        let tool = machine.and_then(|m| m.tools.get(op.tool));
        let length = |v| self.cam_value(v, ValueKind::Length);
        if let Ok(levels) = self.cam_op_levels_with(op, &sf, tool) {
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
            // Raised to the Clamp Height: said so,
            // given or not.
            let clamped = sf.clamp_z.is_some_and(|c| {
                (clearance - c).abs() < 1e-9 && {
                    match length(&op.heights.clearance) {
                        Ok(Some(own)) => own < c - 1e-9,
                        // Auto: the Safe Height, raised to the clamp.
                        Ok(None) => sf.safe_z <= c + 1e-9,
                        Err(_) => false,
                    }
                }
            });
            // The setup's Clamp Height, for the panel's plane.
            if let Some(c) = sf.clamp_z {
                values.insert("clamp_height".into(), entry(c, "setup"));
            }
            values.insert(
                "clearance".into(),
                if clamped {
                    entry(clearance, "clamp")
                } else {
                    set(op.heights.clearance.is_some(), clearance, "safe_height")
                },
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
                        let auto = crate::cam::DrillCycleType::auto_for(
                            &tool.shape,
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
            self.cam_thread_auto(setup, op, &sf, tool, top, &mut values);
        }
        if let (Some(machine), Some(tool)) = (machine, tool) {
            self.cam_tool_values(setup, machine, op, tool, &mut values);
            self.cam_chamfer_auto(op, tool, &mut values);
            self.cam_vcarve_auto(op, tool, &mut values);
            self.cam_trace_auto(op, tool, &mut values);
            self.cam_texture_auto(op, &mut values);
            self.cam_deburr_auto(op, tool, &mut values);
            self.cam_slope_auto(op, tool, &mut values);
            self.cam_vcarve_clearance_offer(setup, op, &mut values);
            self.cam_bore_auto(setup, op, &sf, tool, &mut values);
        }
        // Adaptive Clearing's No-Engagement Feedrate: its own, else the
        // machine's maximum feed.
        let adaptive = op.kind.adaptive_settings();
        if let Some(AdaptiveSettings {
            no_engagement_feed, ..
        }) = &adaptive
            && let Some(machine) = setup
                .machine
                .as_deref()
                .and_then(|m| self.state().cam.machine(m))
        {
            match length(no_engagement_feed) {
                Ok(Some(v)) => {
                    values.insert("no_engagement_feed".into(), entry(v, "set"));
                }
                // Never slower than the cutting feed.
                Ok(None) => {
                    let max = machine.machine.max_feed;
                    let feed = values
                        .get("feed")
                        .and_then(|f| f["value"].as_f64())
                        .unwrap_or(0.0);
                    let auto = if feed > max {
                        entry(feed, "cutting_feed")
                    } else {
                        entry(max, "machine_max_feed")
                    };
                    values.insert("no_engagement_feed".into(), auto);
                }
                Err(_) => {}
            }
        }
        // 3D Roughing's Fine Stepdown: its own, else a quarter of the step
        // down.
        if let OperationKind::Roughing3d {
            adaptive: true,
            fine_step_down,
            ..
        } = &op.kind
        {
            let step = values.get("step_down").and_then(|v| v["value"].as_f64());
            match (length(fine_step_down), step) {
                (Ok(Some(v)), _) => {
                    values.insert("fine_step_down".into(), entry(v, "set"));
                }
                (Ok(None), Some(step)) => {
                    values.insert("fine_step_down".into(), entry(step / 4.0, "step_down"));
                }
                _ => {}
            }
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
                | OperationKind::VCarveClearance { .. }
                | OperationKind::HorizontalFinish
                | OperationKind::HelicalBore { .. }
                | OperationKind::ThreadMill { .. }
                | OperationKind::RoundFinish { .. }
                | OperationKind::SlopeFinish { .. }
        );
        if uses_stock_to_leave && let Ok(left) = length(&op.stock_to_leave) {
            let source = if left.is_some() { "set" } else { "none" };
            values.insert("stock_to_leave".into(), entry(left.unwrap_or(0.0), source));
        }
        values
    }

    fn cam_tool_values(
        &self,
        setup: &CamSetup,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        values: &mut Map<String, Value>,
    ) {
        let material = self.stock_found(setup).material();
        // What the empty fields take (mitcad#8008): the calculator's values,
        // else the tool's own with why.
        let auto = self.cam_auto_cutting(setup, machine, op, tool);
        let limits = auto.calculated.as_ref().map(|(_, limits)| limits);
        let calculated = |value: f64, limit: Option<Limit>| {
            let mut entry = json!({"value": value, "source": "calculator"});
            if let Some(m) = material {
                entry["material"] = json!(m.id);
                entry["material_name"] = json!(m.name);
            }
            if let Some(limit) = limit {
                entry["limit"] = json!(limit);
            }
            entry
        };
        let uncalculated = |mut entry: Value| {
            if let Some(why) = auto.uncalculated {
                entry["uncalculated"] = json!(why);
            }
            entry
        };
        let length = |v| self.cam_value(v, ValueKind::Length);
        let given = |value: f64| entry(value, "set");
        // A V-Carve without a Maximum Stepdown cuts in one pass
        // (mitcad#5828).
        let uses_levels = !matches!(
            op.kind,
            OperationKind::RasterFinish { .. }
                | OperationKind::HorizontalFinish
                | OperationKind::Chamfer2d { .. }
                | OperationKind::VCarve { .. }
                | OperationKind::Inlay {
                    walls: crate::cam::InlayWallKind::Sloping,
                    ..
                }
                | OperationKind::HelicalBore { .. }
                | OperationKind::ThreadMill { .. }
                | OperationKind::Deburr { .. }
                | OperationKind::RoundFinish { .. }
                | OperationKind::SlopeFinish { .. }
        );
        match length(&op.depths.step_down) {
            Ok(Some(v)) => {
                values.insert("step_down".into(), given(v));
            }
            Ok(None) if uses_levels => {
                values.insert(
                    "step_down".into(),
                    match auto.step_down() {
                        Some(step) => calculated(step, limits.and_then(|l| l.stepdown)),
                        None => uncalculated(tool_entry(default_step_down(&op.kind, tool))),
                    },
                );
            }
            _ => {}
        }
        let row = tool.row_for(&self.stock_cut(setup));
        let cutting = auto.speeds;
        // Where the tool's speeds come from: its row for the stock's
        // material, or its plain speeds (and the material it has none for).
        // The material's own name (mitcad#7215), not its cutting group's.
        let from = match (row, material) {
            (Some(_), Some(m)) => json!({"source": "tool", "of": "cutting_data",
                "material": m.id, "material_name": m.name}),
            (None, Some(m)) => json!({"source": "tool", "of": "cutting",
                "missing_material": m.id, "missing_material_name": m.name}),
            _ => json!({"source": "tool", "of": "cutting"}),
        };
        for (key, value, kind, taken, limit) in [
            (
                "spindle_rpm",
                &op.cutting.spindle_rpm,
                ValueKind::Number,
                cutting.map(|c| c.spindle_rpm),
                limits.and_then(|l| l.spindle_rpm),
            ),
            (
                "feed",
                &op.cutting.feed,
                ValueKind::Length,
                cutting.map(|c| c.feed),
                limits.and_then(|l| l.feed),
            ),
            (
                "plunge_feed",
                &op.cutting.plunge_feed,
                ValueKind::Length,
                cutting.map(|c| c.plunge_feed),
                limits.and_then(|l| l.plunge_feed),
            ),
        ] {
            match self.cam_value(value, kind) {
                Ok(Some(v)) => {
                    values.insert(key.into(), given(v));
                }
                Ok(None) => {
                    if let Some(v) = taken {
                        // The tool's row holds it, or it has its own.
                        let of_tool = limits.is_none() || limit == Some(Limit::ToolRow);
                        let entry = if of_tool {
                            let mut entry = from.clone();
                            entry["value"] = json!(v);
                            uncalculated(entry)
                        } else {
                            calculated(v, limit)
                        };
                        values.insert(key.into(), entry);
                    }
                }
                Err(_) => {}
            }
        }
        // The Ramp Feedrate (RF1): its own; else a share of the feed, or in
        // an operation from before it the plunge feed.
        let worked = |value: &Option<CamValue>, tool: Option<f64>| match self
            .cam_value(value, ValueKind::Length)
        {
            Ok(Some(v)) => Some(v),
            Ok(None) => tool,
            Err(_) => None,
        };
        match length(&op.cutting.ramp_feed) {
            Ok(Some(v)) => {
                values.insert("ramp_feed".into(), given(v));
            }
            Ok(None) if op.cutting.ramp_from_feed => {
                if let Some(f) = worked(&op.cutting.feed, cutting.map(|c| c.feed)) {
                    // Steep, no faster down than the plunge feed.
                    let plunge = worked(&op.cutting.plunge_feed, cutting.map(|c| c.plunge_feed));
                    let (value, steep) =
                        self.cam_ramp_share(op, f, plunge.unwrap_or(f64::INFINITY));
                    values.insert(
                        "ramp_feed".into(),
                        if steep {
                            entry(value, "ramp_angle")
                        } else {
                            json!({"value": value, "source": "feed", "share": RAMP_SHARE})
                        },
                    );
                }
            }
            Ok(None) => {
                if let Some(p) = worked(&op.cutting.plunge_feed, cutting.map(|c| c.plunge_feed)) {
                    values.insert("ramp_feed".into(), entry(p, "plunge_feed"));
                }
            }
            Err(_) => {}
        }
        let engine_tool = tool.engine_for(&op.kind).ok();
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
                    let (end, of) = tool.end_size();
                    let share = ToolShare {
                        of,
                        ..default_helix_radius(end)
                    };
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
        // Adaptive Clearing's Minimum Ramp Diameter: a fifth of the tool,
        // no more than the helix (3D Roughing's, not the levels from the
        // top, which shrink the helix to fit).
        let least = match &op.kind {
            OperationKind::Adaptive { .. } => true,
            OperationKind::Roughing3d {
                fine_steps,
                deep_first,
                ..
            } => *fine_steps || *deep_first,
            _ => false,
        };
        let helix = values
            .get("helix_diameter")
            .and_then(|h| h["value"].as_f64());
        if let (true, Some(helix), Some(a)) = (least, helix, op.kind.adaptive_settings()) {
            match length(&a.min_ramp_diameter) {
                Ok(Some(v)) => {
                    values.insert("min_ramp_diameter".into(), given(v));
                }
                Ok(None) => {
                    let (end, of) = tool.end_size();
                    let share = ToolShare {
                        of,
                        ..default_min_ramp(end)
                    };
                    let auto = match share.value <= helix {
                        true => tool_entry(share),
                        false => entry(helix, "helix_diameter"),
                    };
                    values.insert("min_ramp_diameter".into(), auto);
                }
                Err(_) => {}
            }
        }
    }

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

    fn cam_vcarve_auto(&self, op: &CamOperation, tool: &CamTool, values: &mut Map<String, Value>) {
        use mitcad_cam::ops::inlay;
        use mitcad_cam::ops::vcarve::{
            DEFAULT_FLAT_STEPOVER_SHARE, DEFAULT_SHARP_CORNER_ANGLE, DEFAULT_TOLERANCE,
        };
        let length = |v: &Option<crate::cam::CamValue>| self.cam_value(v, ValueKind::Length);
        let mut put = |key: &str, given: Result<Option<f64>, String>, default: f64| {
            if let Ok(v) = given {
                let source = if v.is_some() { "set" } else { "default" };
                values.insert(key.into(), entry(v.unwrap_or(default), source));
            }
        };
        // The gap over an inlay's flat floor, which its ridges keep to.
        let mut gap = None;
        let (flat_depth, sharp_corner_angle, tolerance, flat_stepover, sharp) = match &op.kind {
            OperationKind::VCarve {
                start_depth,
                flat_depth,
                sharp_corner_angle,
                tolerance,
                flat_stepover,
                ..
            } => {
                put("vcarve_start_depth", length(start_depth), 0.0);
                (
                    length(flat_depth),
                    sharp_corner_angle,
                    tolerance,
                    flat_stepover,
                    DEFAULT_SHARP_CORNER_ANGLE,
                )
            }
            // An Inlay's lengths (mitcad#8015).
            OperationKind::Inlay {
                half,
                bottom_gap,
                surface_gap,
                border_width,
                walls,
                side_clearance,
                sharp_corner_angle,
                tolerance,
                flat_stepover,
                ..
            } => {
                put(
                    "inlay_bottom_gap",
                    length(bottom_gap),
                    inlay::DEFAULT_BOTTOM_GAP,
                );
                put(
                    "inlay_surface_gap",
                    length(surface_gap),
                    inlay::DEFAULT_SURFACE_GAP,
                );
                put(
                    "inlay_border_width",
                    length(border_width),
                    inlay::DEFAULT_BORDER_WIDTH,
                );
                put(
                    "inlay_side_clearance",
                    length(side_clearance),
                    inlay::DEFAULT_SIDE_CLEARANCE,
                );
                if *walls == crate::cam::InlayWallKind::Straight {
                    return;
                }
                let sizes = self.cam_inlay_sizes(&op.kind);
                gap = sizes.as_ref().ok().map(|s| match half {
                    crate::cam::InlayHalf::Pocket => s.bottom_gap,
                    crate::cam::InlayHalf::Piece => s.surface_gap,
                });
                (
                    sizes.map(|s| Some(s.flat_depth(*half))),
                    sharp_corner_angle,
                    tolerance,
                    flat_stepover,
                    inlay::DEFAULT_SHARP_CORNER_ANGLE,
                )
            }
            _ => return,
        };
        put(
            "vcarve_sharp_corner_angle",
            self.cam_value(sharp_corner_angle, ValueKind::Angle),
            sharp,
        );
        put("vcarve_tolerance", length(tolerance), DEFAULT_TOLERANCE);
        let Ok(engine_tool) = tool.engine() else {
            return;
        };
        let mitcad_cam::tool::ToolShape::VBit {
            angle,
            tip_diameter,
        } = engine_tool.shape
        else {
            return;
        };
        if !(angle > 0.0 && angle < 180.0) {
            return;
        }
        let tan = (angle / 2.0).to_radians().tan();
        let cone = (engine_tool.diameter - tip_diameter).max(0.0) / 2.0 / tan;
        let by_tool = cone.min(engine_tool.flute_length);
        let Ok(flat) = flat_depth else {
            return;
        };
        let deepest = flat.map_or(by_tool, |d| d.min(by_tool));
        let mut step = (tip_diameter + 2.0 * deepest * tan) * DEFAULT_FLAT_STEPOVER_SHARE;
        if let Some(gap) = gap {
            step = step.min(tip_diameter + gap * tan);
        }
        if tip_diameter > 0.0 {
            step = step.min(tip_diameter);
        }
        put("vcarve_flat_stepover", length(flat_stepover), step);
    }

    fn cam_vcarve_clearance_offer(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        values: &mut Map<String, Value>,
    ) {
        let flat_depth = match &op.kind {
            OperationKind::VCarve { flat_depth, .. } => flat_depth,
            OperationKind::Inlay { pocket_depth, .. } => pocket_depth,
            _ => return,
        };
        if !matches!(self.cam_value(flat_depth, ValueKind::Length), Ok(Some(_))) {
            return;
        }
        let Some(machine) = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
        else {
            return;
        };
        let Some(v_bit) = machine.tools.get(op.tool) else {
            return;
        };
        let pointed = match v_bit.shape {
            ToolKind::Engraver { tip_diameter, .. } | ToolKind::Chamfer { tip_diameter, .. } => {
                tip_diameter <= 0.0
            }
            _ => false,
        };
        let cleared = setup.operations.iter().any(
            |o| matches!(o.kind, OperationKind::VCarveClearance { v_carve: Some(v) } if v == op.id),
        );
        if !pointed || cleared {
            return;
        }
        let offered = machine
            .tools
            .tools
            .iter()
            .filter(|t| matches!(t.shape, ToolKind::Flat) && t.diameter <= v_bit.diameter + 1e-9)
            .max_by(|a, b| a.diameter.total_cmp(&b.diameter));
        if let Some(t) = offered {
            values.insert(
                "vcarve_clearance_tool".into(),
                json!({"value": t.number, "source": "offered"}),
            );
        }
    }

    fn cam_bore_auto(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &super::SetupFrame,
        tool: &CamTool,
        values: &mut Map<String, Value>,
    ) {
        let OperationKind::HelicalBore {
            pitch,
            angle,
            finish,
            ..
        } = &op.kind
        else {
            return;
        };
        let Ok((most, steepest)) = self.cam_bore_descent(op, tool) else {
            return;
        };
        match steepest {
            Some(a) => {
                let source = if angle.is_some() { "set" } else { "default" };
                values.insert("bore_angle".into(), entry(a, source));
            }
            None => {
                values.insert("bore_angle".into(), json!({"source": "none"}));
            }
        }
        if pitch.is_some() {
            values.insert("bore_pitch".into(), entry(most, "set"));
        }
        let Ok(left) = self.cam_value(&op.stock_to_leave, ValueKind::Length) else {
            return;
        };
        let Ok(holes) = self.cam_bore_holes(setup, sf, op, Some(sf.stock_min[2])) else {
            return;
        };
        // The room from each hole's middle to its wall pass.
        let rooms = holes
            .iter()
            .map(|(h, _)| (h.diameter - tool.diameter) / 2.0 - left.unwrap_or(0.0));
        let (least, widest) =
            rooms.fold((f64::INFINITY, 0.0_f64), |(a, b), r| (a.min(r), b.max(r)));
        if least <= 0.0 || !least.is_finite() {
            return;
        }
        if pitch.is_none()
            && let Some(a) = steepest
        {
            let turn = std::f64::consts::TAU * widest * a.to_radians().tan();
            values.insert("bore_pitch".into(), entry(most.min(turn), "angle"));
        }
        if let Some(f) = finish {
            let stock = match self.cam_value(&f.stock, ValueKind::Length) {
                Ok(Some(v)) => entry(v, "set"),
                Ok(None) => entry(
                    mitcad_cam::ops::helical_bore::DEFAULT_FINISH_STOCK.min(least / 4.0),
                    "default",
                ),
                Err(_) => return,
            };
            values.insert("bore_finish_stock".into(), stock);
        }
    }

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
            OperationKind::Contour { side, .. } => {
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
                mill_bottom(op, sf, None, &|| self.cam_drill_bottom(setup, op, sf, top))
                    .ok()
                    .map(resolved)
            }
            OperationKind::Roughing3d { .. }
            | OperationKind::RasterFinish { .. }
            | OperationKind::WaterlineFinish { .. }
            | OperationKind::HorizontalFinish
            | OperationKind::RoundFinish { .. }
            | OperationKind::SlopeFinish { .. } => Some(entry(sf.stock_min[2], "stock_bottom")),
            OperationKind::Trace { .. } => self.cam_trace_bottom_entry(setup, op, sf),
            OperationKind::HelicalBore { .. } => {
                let holes = self.cam_bore_holes(setup, sf, op, None).ok()?;
                if let Some(shared) = super::bore::shared_bore_bottom(&holes) {
                    return Some(resolved(shared));
                }
                let bottoms = holes.iter().map(|(h, _)| h.bottom);
                let low = bottoms.clone().reduce(f64::min)?;
                let high = bottoms.reduce(f64::max)?;
                Some(json!({"min": low, "max": high, "source": "picks_by_hole"}))
            }
            _ => None,
        }
    }
}
