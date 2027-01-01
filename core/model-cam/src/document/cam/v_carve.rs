// SPDX-License-Identifier: MIT
//! V-Carve's clearance tools (VC4, mitcad#5834): the V-Carve a V-Carve
//! Clearance clears for, the clearances before a V-Carve (the end mills
//! that cleared its floor, for its V-bit's rings) and the stock the
//! earlier clearances leave (for a later one, which cuts only that). An
//! Inlay's areas and depths (mitcad#8015), which its clearances and the
//! check of its cut take as its own path does.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use mitcad_cam::geom::Region;
use mitcad_cam::ops::{ClearedBy, InlayFit, InlaySizes, InlayWalls, VCarveArea, inlay};
use mitcad_cam::playback::Meant;
use mitcad_cam::stock::{self as sim, HeightMap, MAX_NODES, MIN_STEP, NODES_ACROSS_TOOL};

use super::super::Document;
use super::{Computed, Outlines, SetupFrame};
pub(super) use crate::cam::earlier::{clearances_before, v_carve_of};
use crate::cam::engine::Program;
use crate::cam::engine::toolpath::Toolpath;
use crate::cam::{
    CamMachine, CamOperation, CamSetup, CamTool, InlayWallKind, OperationKind, ToolKind, ValueKind,
};
use crate::kernel::Kernel;

/// The lowest a `path`'s moves end inside `region`; infinity when none do.
fn lowest_inside(path: &Toolpath, region: &Region) -> f64 {
    let Some((lo, hi)) = region.outer.bounds() else {
        return f64::INFINITY;
    };
    let mut lowest = f64::INFINITY;
    for m in &path.moves {
        let [x, y, z] = m.to();
        // The outline is asked only where the move goes lower.
        if z < lowest
            && (lo[0]..=hi[0]).contains(&x)
            && (lo[1]..=hi[1]).contains(&y)
            && region.outer.contains([x, y])
            && !region.islands.iter().any(|i| i.contains([x, y]))
        {
            lowest = z;
        }
    }
    lowest
}

/// What a V-Carve or an Inlay cuts, for its own path, its clearances' and
/// the check of its cut: the areas with their tops and the depths; for half
/// of an inlay what it keeps to, and what to say of it.
#[derive(Debug)]
pub(crate) struct CarveShape {
    pub(super) areas: Vec<VCarveArea>,
    pub(super) start_depth: Option<f64>,
    pub(super) flat_depth: Option<f64>,
    pub(super) inlay: Option<InlayFit>,
    pub(super) notes: Vec<String>,
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamVCarveOps<K: Kernel> {
    /// The areas and depths the V-Carve or Inlay `carve` cuts with `tool`,
    /// from its `outlines` ([`CarveShape`]). Refused in words.
    fn cam_carve_shape(
        &self,
        carve: &CamOperation,
        sf: &SetupFrame,
        tool: &CamTool,
        outlines: &Outlines,
    ) -> Result<CarveShape, String>;

    /// An Inlay's lengths, those left out by default.
    fn cam_inlay_sizes(&self, kind: &OperationKind) -> Result<InlaySizes, String>;

    /// What is wrong with an Inlay's values, in words.
    fn cam_check_inlay(&self, op: &CamOperation) -> Result<(), String>;

    /// What the clearances before an Inlay with straight walls leave
    /// depends on: each one's tool and values.
    fn cam_clearances_read(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        op: &CamOperation,
    ) -> Vec<Value>;

    /// The clearance tools that cleared a V-Carve's floor before it (the
    /// engine's `cleared_by`): its V-Carve Clearances before it, each its
    /// tool's radius and its Stock to Leave (the Allowance). One whose tool
    /// the library lacks or whose Allowance cannot be worked out is left
    /// out: it fails itself, and the V-bit then clears that floor.
    fn cam_v_carve_cleared_by(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        op: &CamOperation,
    ) -> Vec<ClearedBy>;

    /// What a V-Carve, or a V-Carve Clearance before it, cuts out of the
    /// part on purpose: each area from its top, or from the part's where it
    /// lies over it, as deep as the `path` goes inside it (as computed, at
    /// a pattern's copy 1), at most to its Flat Depth. An area on the part's
    /// top does not get the depth of one on a pocket's floor: the wall
    /// between them is neither's to cut. Never through the stock: the
    /// outlines' width alone may take the V-bit that deep.
    fn cam_v_carve_meant(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        path: &Toolpath,
        tolerance: f64,
    ) -> Vec<Meant>;

    /// The stock as the V-Carve Clearances `earlier` cut it, in order: the
    /// setup's stock on the stock simulation's grid (an eighth of the
    /// smallest tool's diameter, `diameter` this one's), their toolpaths
    /// cut into it as Rest Machining's earlier operations are. Refused
    /// when one of them fails: what it leaves is not known.
    fn cam_clearance_stock(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        earlier: &[&CamOperation],
        diameter: f64,
        done: &[Computed],
    ) -> Result<HeightMap, String>;
}

impl<K: Kernel> CamVCarveOps<K> for Document<K> {
    fn cam_carve_shape(
        &self,
        carve: &CamOperation,
        sf: &SetupFrame,
        tool: &CamTool,
        outlines: &Outlines,
    ) -> Result<CarveShape, String> {
        let inlay = matches!(carve.kind, OperationKind::Inlay { .. });
        if outlines.regions.is_empty() {
            // Every curve picked was left out (mitcad#5917): why.
            if let Some(why) = outlines.left_out.first() {
                return Err(why.clone());
            }
            return Err(if inlay {
                "The Inlay has no closed outlines to cut: pick faces, sketch profiles, sketch curves or a text."
            } else {
                "The V-Carve has no closed outlines to carve: pick faces, sketch profiles, sketch curves or a text."
            }
            .to_owned());
        }
        let top_given = carve.depths.top.is_some();
        let top = self.cam_op_levels(carve, sf)?.top;
        let areas: Vec<VCarveArea> = outlines
            .regions
            .iter()
            .enumerate()
            .map(|(k, (region, z))| VCarveArea {
                region: region.clone(),
                top: if top_given { top } else { *z },
                letter: outlines.letters.get(&k).cloned(),
            })
            .collect();
        match &carve.kind {
            OperationKind::VCarve {
                start_depth,
                flat_depth,
                ..
            } => Ok(CarveShape {
                areas,
                start_depth: self.cam_value(start_depth, ValueKind::Length)?,
                flat_depth: self.cam_value(flat_depth, ValueKind::Length)?,
                inlay: None,
                notes: Vec::new(),
            }),
            OperationKind::Inlay {
                half,
                walls,
                side_clearance,
                ..
            } => {
                let sizes = self.cam_inlay_sizes(&carve.kind)?;
                let walls = match walls {
                    InlayWallKind::Sloping => {
                        if !matches!(
                            tool.shape,
                            ToolKind::Engraver { .. } | ToolKind::Chamfer { .. }
                        ) {
                            return Err("An Inlay with sloping walls needs an engraving cutter or a chamfer mill (a V-bit).".to_owned());
                        }
                        InlayWalls::Sloping
                    }
                    InlayWallKind::Straight => {
                        if !matches!(tool.shape, ToolKind::Flat) {
                            return Err(
                                "Straight walls of an Inlay need a flat end mill.".to_owned()
                            );
                        }
                        InlayWalls::Straight {
                            radius: tool.diameter / 2.0,
                            clearance: self
                                .cam_value(side_clearance, ValueKind::Length)?
                                .unwrap_or(inlay::DEFAULT_SIDE_CLEARANCE),
                        }
                    }
                };
                let shape =
                    inlay::inlay_shape(&areas, *half, &sizes, walls).map_err(|e| e.message)?;
                Ok(CarveShape {
                    areas: shape.areas,
                    start_depth: Some(shape.start_depth),
                    flat_depth: Some(shape.flat_depth),
                    inlay: Some(shape.fit),
                    notes: shape.notes,
                })
            }
            _ => Err("The operation is not a V-Carve or an Inlay.".to_owned()),
        }
    }

    fn cam_inlay_sizes(&self, kind: &OperationKind) -> Result<InlaySizes, String> {
        let OperationKind::Inlay {
            pocket_depth,
            bottom_gap,
            surface_gap,
            border_width,
            ..
        } = kind
        else {
            return Err("The operation is not an Inlay.".to_owned());
        };
        let length = |v| self.cam_value(v, ValueKind::Length);
        Ok(InlaySizes {
            pocket_depth: length(pocket_depth)?
                .ok_or_else(|| "Set the Inlay's Pocket Depth.".to_owned())?,
            bottom_gap: length(bottom_gap)?.unwrap_or(inlay::DEFAULT_BOTTOM_GAP),
            surface_gap: length(surface_gap)?.unwrap_or(inlay::DEFAULT_SURFACE_GAP),
            border_width: length(border_width)?.unwrap_or(inlay::DEFAULT_BORDER_WIDTH),
        })
    }

    fn cam_check_inlay(&self, op: &CamOperation) -> Result<(), String> {
        let OperationKind::Inlay {
            half,
            pocket_depth,
            walls,
            side_clearance,
            sharp_corner_angle,
            tolerance,
            flat_stepover,
            ..
        } = &op.kind
        else {
            return Ok(());
        };
        let length = |v| self.cam_value(v, ValueKind::Length);
        if pocket_depth.is_some() {
            self.cam_inlay_sizes(&op.kind)?
                .validate(*half)
                .map_err(|e| e.message)?;
        }
        if length(side_clearance)?.is_some_and(|c| !(c.is_finite() && c >= 0.0)) {
            return Err("The Side Clearance must be 0 or more.".to_owned());
        }
        if self
            .cam_value(sharp_corner_angle, ValueKind::Angle)?
            .is_some_and(|a| !(a.is_finite() && a > 0.0 && a <= 180.0))
        {
            return Err(
                "The Sharp Corner Angle must be more than 0 and at most 180 degrees.".to_owned(),
            );
        }
        if let Some(why) = length(tolerance)?.and_then(mitcad_cam::ops::vcarve::tolerance_refusal) {
            return Err(why);
        }
        if length(flat_stepover)?.is_some_and(|s| !(s.is_finite() && s > 0.0)) {
            return Err("The Flat Stepover must be more than 0.".to_owned());
        }
        if op.depths.bottom.is_some() || op.stock_to_leave.is_some() {
            return Err(
                "An Inlay has no Bottom or Stock to Leave: its Pocket Depth and gaps set how deep it goes."
                    .to_owned(),
            );
        }
        if op.stepover.is_some() && *walls == InlayWallKind::Sloping {
            return Err(
                "An Inlay with sloping walls has no Stepover: its Flat Stepover spaces the V-bit's passes."
                    .to_owned(),
            );
        }
        Ok(())
    }

    fn cam_clearances_read(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        op: &CamOperation,
    ) -> Vec<Value> {
        clearances_before(setup, op.id, op.id)
            .into_iter()
            .map(|c| {
                let length = |v| self.cam_value(v, ValueKind::Length).ok().flatten();
                json!({
                    "tool": machine.and_then(|m| m.tools.get(c.tool)).and_then(|t| t.engine().ok()),
                    "allowance": length(&c.stock_to_leave),
                    "stepover": length(&c.stepover),
                    "step_down": length(&c.depths.step_down),
                    "direction": c.direction,
                })
            })
            .collect()
    }

    fn cam_v_carve_cleared_by(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        op: &CamOperation,
    ) -> Vec<ClearedBy> {
        let Some(machine) = machine else {
            return Vec::new();
        };
        clearances_before(setup, op.id, op.id)
            .into_iter()
            .filter_map(|c| {
                let tool = machine.tools.get(c.tool)?;
                let allowance = self
                    .cam_value(&c.stock_to_leave, ValueKind::Length)
                    .ok()?
                    .unwrap_or(0.0);
                Some(ClearedBy {
                    radius: tool.diameter / 2.0,
                    allowance,
                })
            })
            .collect()
    }

    fn cam_v_carve_meant(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        path: &Toolpath,
        tolerance: f64,
    ) -> Vec<Meant> {
        let carve = match op.kind {
            OperationKind::VCarveClearance { .. } => match v_carve_of(&self.state().cam, setup, op)
            {
                Ok(carve) => carve,
                Err(_) => return Vec::new(),
            },
            _ => op,
        };
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        let Some(tool) = machine.and_then(|m| m.tools.get(carve.tool)) else {
            return Vec::new();
        };
        let shape = self
            .cam_outlines(carve, sf)
            .and_then(|outlines| self.cam_carve_shape(carve, sf, tool, &outlines));
        let Ok(shape) = shape else {
            return Vec::new();
        };
        let floor = shape.start_depth.unwrap_or(0.0) + shape.flat_depth.unwrap_or(f64::INFINITY);
        let meant = shape.areas.iter().map(|VCarveArea { region, top, .. }| {
            let top = *top;
            let bottom = lowest_inside(path, region)
                .max(top - floor)
                .max(sf.over_the_bottom(tolerance));
            Meant {
                depth: top.min(sf.bodies_top) - bottom,
                top,
            }
        });
        Meant::widest(meant.collect())
    }

    fn cam_clearance_stock(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        earlier: &[&CamOperation],
        diameter: f64,
        done: &[Computed],
    ) -> Result<HeightMap, String> {
        let mut program = Program::new(&setup.name, sf.safe_z);
        for e in earlier {
            let computed = done
                .iter()
                .find(|c| c.id == e.id)
                .and_then(|c| c.result.clone());
            let result = match computed {
                Some(result) => result,
                None => self.cam_compute_operation(setup, sf, machine, e, done),
            };
            let milled = result.map_err(|_| {
                "An earlier clearance tool of the V-Carve fails, so the material it leaves is not \
                 known."
                    .to_owned()
            })?;
            program.operations.push(milled.program);
        }
        let finest = sim::finest_step(&program).min((diameter / NODES_ACROSS_TOOL).max(MIN_STEP));
        let initial = self.cam_stock_map(setup, sf, finest, MAX_NODES)?;
        Ok(sim::simulate(&program, initial, None, |_, _| {}).stock)
    }
}
