// SPDX-License-Identifier: MIT
//! V-Carve's clearance tools (VC4, mitcad#5834): the V-Carve a V-Carve
//! Clearance clears for, the clearances before a V-Carve (the end mills
//! that cleared its floor, for its V-bit's rings) and the stock the
//! earlier clearances leave (for a later one, which cuts only that).

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_cam::geom::Region;
use mitcad_cam::ops::ClearedBy;
use mitcad_cam::playback::Meant;
use mitcad_cam::stock::{self as sim, HeightMap, MAX_NODES, MIN_STEP, NODES_ACROSS_TOOL};

use super::super::Document;
use super::{Computed, SetupFrame};
pub(super) use crate::cam::earlier::{clearances_before, v_carve_of};
use crate::cam::engine::Program;
use crate::cam::engine::toolpath::Toolpath;
use crate::cam::{CamMachine, CamOperation, CamSetup, OperationKind, ValueKind};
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

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamVCarveOps<K: Kernel> {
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
        let OperationKind::VCarve {
            start_depth,
            flat_depth,
            ..
        } = &carve.kind
        else {
            return Vec::new();
        };
        let (Ok(start), Ok(flat), Ok(outlines), Ok(levels)) = (
            self.cam_value(start_depth, ValueKind::Length),
            self.cam_value(flat_depth, ValueKind::Length),
            self.cam_outlines(carve, sf),
            self.cam_op_levels(carve, sf),
        ) else {
            return Vec::new();
        };
        let top_given = carve.depths.top.is_some();
        let floor = start.unwrap_or(0.0) + flat.unwrap_or(f64::INFINITY);
        let meant = outlines.regions.iter().map(|(region, z)| {
            let top = if top_given { levels.top } else { *z };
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
