// SPDX-License-Identifier: MIT
//! The speeds and feeds calculator's query (`cam_cutting_calculate`,
//! docs/cam.md "Speeds and feeds calculator"): starting values for a tool
//! in a work material on a machine, from `mitcad_cam::cutting_data`.
//!
//! Two questions:
//! - **A tool's row**: the tool (as `cam_tool_put` takes it), the work
//!   material and the machine (a design machine's id, or its limits). The
//!   answer's `row` is what the tool keeps for the material: rpm, feed and
//!   plunge feed worked out for a full-width cut, so safe in every
//!   operation that uses the tool.
//! - **An operation's values**: the operation (or a new one's setup and
//!   fields); the setup's machine, the operation's tool and the setup's
//!   stock material. The answer's `changes` are the operation's own fields
//!   (`cam_operation_edit`): the speeds for its kind of cut and, where it
//!   has them, its stepover and step down.
//!
//! Nothing is changed: the app writes what the user accepts.

use serde_json::{Value, json};

use mitcad_cam::cutting_data::{
    CalcMachine, CalcRequest, CalcTool, CalcToolKind, CutKind, CutterMaterial, WorkMaterial,
    calculate,
};

use super::{Document, ModelError, invalid};
use crate::cam::cutting_data_file::{
    CUTTING_DATA_FILE, CuttingData, read_cutting_data, write_cutting_data,
};
use crate::cam::cutting_query::{CalcMachineRef, CuttingCalculate};
use crate::cam::{
    CamOperation, CamTool, CamValue, OperationKind, ToolKind, ToolMaterial, ValueKind,
};
use crate::kernel::Kernel;

/// The calculator's tool for a MitCad tool, or why it has none.
/// The shop's cutting data from the user's library folder (calculator
/// C1): the defaults without a folder or a file; a damaged file gives the
/// defaults and a note saying so.
fn shop_cutting_data() -> (CuttingData, Option<String>) {
    let Some(folder) = crate::cam::library::user_cam_library() else {
        return (CuttingData::default(), None);
    };
    match read_cutting_data(&folder) {
        Ok(data) => (data, None),
        Err(e) => (
            CuttingData::default(),
            Some(format!("{e} MitCad's own numbers are used.")),
        ),
    }
}

fn calc_tool(tool: &CamTool) -> Result<CalcTool, String> {
    let kind = match &tool.shape {
        ToolKind::Flat | ToolKind::Ball | ToolKind::Bull { .. } | ToolKind::Router { .. } => {
            CalcToolKind::EndMill
        }
        ToolKind::FaceMill { .. } => CalcToolKind::FaceMill,
        ToolKind::Chamfer { .. }
        | ToolKind::Engraver { .. }
        | ToolKind::Countersink { .. }
        | ToolKind::Tapered { .. } => CalcToolKind::Chamfer,
        ToolKind::Drill { .. } => CalcToolKind::Drill,
        ToolKind::SpotDrill { .. } => CalcToolKind::SpotDrill,
        ToolKind::Tap { pitch, .. } => CalcToolKind::Tap { pitch: *pitch },
        ToolKind::Reamer => CalcToolKind::Reamer,
        other => {
            return Err(format!(
                "The calculator does not work out speeds for a {}: give them by hand.",
                other.words()
            ));
        }
    };
    let material = tool.tool_material.map(|m| match m {
        ToolMaterial::Hss => CutterMaterial::Hss,
        ToolMaterial::Cobalt => CutterMaterial::Cobalt,
        ToolMaterial::Carbide => CutterMaterial::Carbide,
        ToolMaterial::Insert => CutterMaterial::Insert,
    });
    Ok(CalcTool {
        kind,
        diameter: tool.diameter,
        flutes: tool.flutes,
        flute_length: tool.flute_length,
        material,
    })
}

/// The cut a tool's row is worked out for: one that is safe in any
/// operation (a full-width cut for a milling tool).
fn row_cut(tool: &CalcTool) -> CutKind {
    match tool.kind {
        CalcToolKind::Drill
        | CalcToolKind::SpotDrill
        | CalcToolKind::Tap { .. }
        | CalcToolKind::Reamer => CutKind::Hole,
        CalcToolKind::FaceMill => CutKind::Face,
        CalcToolKind::Chamfer => CutKind::Finish,
        CalcToolKind::EndMill => CutKind::Slot,
    }
}

/// The cut an operation makes. A Contour may meet a full width of stock
/// round the part, so it is worked out as a slot; Rest and 3D Roughing as
/// a pocket.
fn op_cut(kind: &OperationKind) -> Result<CutKind, String> {
    Ok(match kind {
        OperationKind::Facing { .. } => CutKind::Face,
        OperationKind::Contour { .. } => CutKind::Slot,
        OperationKind::Pocket | OperationKind::Rest { .. } | OperationKind::Roughing3d { .. } => {
            CutKind::Pocket
        }
        OperationKind::Adaptive { .. } => CutKind::Adaptive,
        OperationKind::Chamfer2d { .. }
        | OperationKind::RasterFinish { .. }
        | OperationKind::WaterlineFinish { .. } => CutKind::Finish,
        OperationKind::Drill { .. } => CutKind::Hole,
        other => {
            return Err(format!(
                "The calculator does not work out a {}: give its speeds by hand.",
                other.words()
            ));
        }
    })
}

fn cut_word(cut: CutKind) -> Value {
    serde_json::to_value(cut).unwrap_or(Value::Null)
}

fn machine_limits(machine: &mitcad_cam::Machine) -> CalcMachine {
    CalcMachine {
        min_rpm: machine.spindle.min_rpm,
        max_rpm: machine.spindle.max_rpm,
        max_feed: machine.max_feed,
        power_kw: machine.spindle.power_kw,
        rigidity: machine.rigidity,
    }
}

impl<K: Kernel> Document<K> {
    /// The `cam_cutting_calculate` query (module docs).
    pub fn cam_cutting_calculate_json(
        &self,
        query: &CuttingCalculate,
    ) -> Result<Value, ModelError> {
        if query.tool.is_some() {
            return self.cam_tool_row(query);
        }
        let Some(setup_ref) = &query.setup else {
            return Err(invalid(
                "Give a tool and a machine, or an operation's setup.",
            ));
        };
        let setup = &self.state.cam.setups[self.cam_setup_index(setup_ref)?];
        let mut op: CamOperation = match query.operation {
            Some(id) => {
                let (s, o) = self.cam_operation_index(id)?;
                self.state.cam.setups[s].operations[o].clone()
            }
            None => {
                let changes = query.changes.as_deref().cloned().unwrap_or_default();
                let kind = changes
                    .kind
                    .clone()
                    .ok_or_else(|| invalid("A new operation needs its kind."))?;
                let tool = changes
                    .tool
                    .ok_or_else(|| invalid("An operation needs its tool's number."))?;
                self.new_cam_operation(setup, 0, String::new(), kind, tool)
            }
        };
        if let Some(changes) = query.changes.as_deref() {
            changes.clone().apply(&mut op);
        }
        let material = query.material.or(setup.stock_material).ok_or_else(|| {
            invalid("Choose the setup's Stock Material first (the setup's Stock tab).")
        })?;
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state.cam.machine(m))
            .ok_or_else(|| invalid("The setup has no machine."))?;
        if machine.machine.lathe.is_some() || op.kind.is_turning() {
            return Err(invalid(
                "The calculator works for milling: give a lathe's speeds by hand.",
            ));
        }
        let tool = machine
            .tools
            .get(op.tool)
            .ok_or_else(|| invalid("The operation's tool is not in the machine's tool library."))?;
        let cut = op_cut(&op.kind).map_err(invalid)?;
        let calc_tool = calc_tool(tool).map_err(invalid)?;
        let (shop, shop_note) = shop_cutting_data();
        let given = |v: &Option<CamValue>| -> Result<Option<f64>, ModelError> {
            self.cam_value(v, ValueKind::Length).map_err(invalid)
        };
        let has_stepover = matches!(
            op.kind,
            OperationKind::Facing { .. }
                | OperationKind::Pocket
                | OperationKind::Adaptive { .. }
                | OperationKind::Rest { .. }
                | OperationKind::Roughing3d { .. }
        );
        let has_levels = !matches!(
            op.kind,
            OperationKind::RasterFinish { .. }
                | OperationKind::Chamfer2d { .. }
                | OperationKind::Drill { .. }
        );
        let request = CalcRequest {
            material,
            tool: calc_tool,
            machine: machine_limits(&machine.machine),
            cut,
            stepover: if has_stepover {
                given(&op.stepover)?
            } else {
                None
            },
            stepdown: if has_levels {
                given(&op.depths.step_down)?
            } else {
                None
            },
            // The shop's numbers (the cutting-data file) and the
            // operation's own coolant (calculator C1).
            shop: shop.shop_numbers(material),
            coolant: op.coolant,
        };
        let mut result = calculate(&request).map_err(invalid)?;
        result.notes.extend(shop_note);
        let mut changes = json!({"cutting": {
            "spindle_rpm": result.spindle_rpm,
            "feed": result.feed,
            "plunge_feed": result.plunge_feed,
        }});
        if has_stepover && let Some(stepover) = result.stepover {
            changes["stepover"] = json!(stepover);
        }
        if has_levels && let Some(step_down) = result.stepdown {
            // The whole depths, so that an edit keeps the top and bottom.
            let mut depths = serde_json::to_value(&op.depths).unwrap_or_else(|_| json!({}));
            depths["step_down"] = json!(step_down);
            changes["depths"] = depths;
        }
        let mut answer = serde_json::to_value(&result).unwrap_or_else(|_| json!({}));
        answer["material"] = json!(material);
        answer["cut"] = cut_word(cut);
        answer["changes"] = changes;
        Ok(answer)
    }

    /// A tool's row for a work material (module docs).
    fn cam_tool_row(&self, query: &CuttingCalculate) -> Result<Value, ModelError> {
        let input = query
            .tool
            .as_deref()
            .expect("a tool's question has its tool");
        let mut numbered = input.clone();
        numbered.number = numbered.number.max(1);
        let tool = numbered.resolve(self.parameters()).map_err(invalid)?;
        if tool.shape.is_turning() {
            return Err(invalid(
                "The calculator works for milling: give a lathe tool's speeds by hand.",
            ));
        }
        let material = query
            .material
            .ok_or_else(|| invalid("Choose the work material."))?;
        let limits = match &query.machine {
            Some(CalcMachineRef::Id(id)) => {
                let machine = self
                    .state
                    .cam
                    .machine(id)
                    .ok_or_else(|| invalid(format!("The design has no machine {id}.")))?;
                machine_limits(&machine.machine)
            }
            Some(CalcMachineRef::Limits(l)) => CalcMachine {
                min_rpm: l.min_rpm,
                max_rpm: l.max_rpm,
                max_feed: l.max_feed,
                power_kw: l.power_kw,
                rigidity: l.rigidity,
            },
            None => return Err(invalid("Choose the machine the tool runs on.")),
        };
        let calc_tool = calc_tool(&tool).map_err(invalid)?;
        let cut = row_cut(&calc_tool);
        let (shop, shop_note) = shop_cutting_data();
        let mut result = calculate(&CalcRequest {
            material,
            tool: calc_tool,
            machine: limits,
            cut,
            stepover: None,
            stepdown: None,
            // A tool's row is good in every operation: flood, the shop's
            // numbers where it has them.
            shop: shop.shop_numbers(material),
            coolant: mitcad_cam::Coolant::Flood,
        })
        .map_err(invalid)?;
        result.notes.extend(shop_note);
        let mut answer = serde_json::to_value(&result).unwrap_or_else(|_| json!({}));
        answer["material"] = json!(material);
        answer["cut"] = cut_word(cut);
        answer["row"] = json!({
            "material": material,
            "spindle_rpm": result.spindle_rpm,
            "feed": result.feed,
            "plunge_feed": result.plunge_feed,
        });
        Ok(answer)
    }

    /// The shop's cutting data (`cam_cutting_data`, calculator C1): the
    /// file's version and path, the mill and router material lists, the
    /// shop's numbers, every material with its label and MitCad's own
    /// numbers for each cell (what an empty cell stands for). Without a
    /// user library folder: the defaults, `folder` null (nothing to save
    /// to). A damaged file is refused in words.
    pub fn cam_cutting_data_json(&self) -> Result<Value, ModelError> {
        let folder = crate::cam::library::user_cam_library();
        let data = match &folder {
            Some(folder) => read_cutting_data(folder).map_err(invalid)?,
            None => CuttingData::default(),
        };
        let materials: Vec<Value> = WorkMaterial::ALL
            .iter()
            .map(|m| {
                let row = m.row();
                let (carbide_f10, hss_f10) = row.drill_f10.unzip();
                json!({
                    "material": m,
                    "label": m.label(),
                    "wood": m.wood(),
                    "defaults": {
                        "carbide_vc": row.carbide.vc,
                        "carbide_fz10": row.carbide.fz10,
                        "hss_vc": row.hss.vc,
                        "hss_fz10": row.hss.fz10,
                        "carbide_drill_vc": 0.7 * row.carbide.vc,
                        "carbide_drill_f10": carbide_f10,
                        "hss_drill_vc": row.hss_drill_vc,
                        "hss_drill_f10": hss_f10,
                        "tap_vc": row.tap_vc,
                    },
                })
            })
            .collect();
        Ok(json!({
            "folder": folder.as_ref().map(|f| f.display().to_string()),
            "path": folder.as_ref().map(|f| f.join(CUTTING_DATA_FILE).display().to_string()),
            "version": data.version,
            "mill_materials": data.mill_materials,
            "router_materials": data.router_materials,
            "shop": data.shop,
            "materials": materials,
        }))
    }

    /// Saves the shop's cutting data (`cam_cutting_data_put`) as the next
    /// version of the user library's file, refused when another save came
    /// in since `expected_version` was read. The design does not change.
    pub fn put_cam_cutting_data(
        &self,
        data: &CuttingData,
        expected_version: Option<u32>,
    ) -> Result<Value, ModelError> {
        let folder = crate::cam::library::user_cam_library().ok_or_else(|| {
            invalid("There is no user library folder to keep the cutting data in.")
        })?;
        let (path, version) =
            write_cutting_data(&folder, data, expected_version).map_err(invalid)?;
        Ok(json!({"path": path.display().to_string(), "version": version}))
    }
}
