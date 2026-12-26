// SPDX-License-Identifier: MIT
//! Toolpath patterns in a setup's program (PT1, docs/cam.md "Toolpath
//! patterns", `crate::cam::pattern`): the program of a setup with
//! patterns has every copy of their operations ([`Document::cam_program`]),
//! each program operation's place says which operation and which copy it
//! is ([`ProgramPlace`]), and the stock the simulation starts from has a
//! copy of the setup's stock at every copy ([`Document::cam_stock_shifts`]),
//! so the post, the simulation, the run-alone check (LK0) and the machine
//! check all see the copies. A setup without patterns: as before.

#[allow(unused_imports)]
use crate::ops::*;

use super::super::Document;
use super::simulate::mesh_deviation;
use super::{SetupFrame, SetupRun};
use crate::cam::Stock;
use crate::cam::engine::TriMesh;
use crate::cam::engine::stock::{Grid, HeightMap};
use crate::cam::pattern::{CamPattern, CamPatternKind, auto_spacing};
use crate::cam::{CamOperation, CamSetup, ValueKind, engine};
use crate::kernel::Kernel;

/// Where an operation of a setup's program comes from: the setup's
/// operation (`id`) and, for a pattern's, its copy (1: as it is).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProgramPlace {
    pub id: u32,
    pub copy: Option<u32>,
}

/// Shifts within this (mm) are one place.
const SAME_PLACE: f64 = 1e-6;

/// A patterned stock's map has at most this many times the nodes a single
/// stock's has: more copies spread them thinner.
const MORE_NODES: usize = 4;

/// A mesh with a copy at every shift (work X and Y).
pub(super) fn shifted_mesh(mesh: &TriMesh, shifts: &[[f64; 2]]) -> TriMesh {
    // No pattern: the mesh as it is.
    if shifts == [[0.0, 0.0]] {
        return mesh.clone();
    }
    let mut out = TriMesh {
        vertices: Vec::with_capacity(mesh.vertices.len() * shifts.len()),
        triangles: Vec::with_capacity(mesh.triangles.len() * shifts.len()),
    };
    for s in shifts {
        let base = out.vertices.len() as u32;
        out.vertices.extend(
            mesh.vertices
                .iter()
                .map(|p| [p[0] + s[0], p[1] + s[1], p[2]]),
        );
        out.triangles
            .extend(mesh.triangles.iter().map(|t| t.map(|i| i + base)));
    }
    out
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamPatternsOps<K: Kernel> {
    /// A pattern as the engine takes it: its spacings evaluated, a spacing
    /// left out the stock along the direction plus 10 mm (1 mm while the
    /// setup's frame is not known: only for checking the rest).
    fn cam_engine_pattern(
        &self,
        pattern: &CamPattern,
        sf: Option<&SetupFrame>,
    ) -> Result<engine::pattern::Pattern, String>;

    /// The pattern that cuts `earlier` at places `op` after it is not cut
    /// at: `op` itself is outside it.
    fn cam_pattern_before<'a>(
        setup: &'a CamSetup,
        op: &CamOperation,
        earlier: &CamOperation,
    ) -> Option<&'a CamPattern>;

    /// What `earlier`, computed as `made`, has cut when `op` starts: at
    /// every copy of the pattern it is in without `op`; once, for each copy
    /// of `op` its own, where both are in it (mitcad#6616).
    fn cam_cut_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        earlier: &CamOperation,
        made: engine::ProgramOp,
    ) -> Result<Vec<engine::ProgramOp>, String>;

    /// Where the copies of [`Self::cam_cut_before`] are, for the
    /// fingerprint of `op`: None for one cut once.
    fn cam_shifts_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        earlier: &CamOperation,
    ) -> Option<Result<Vec<[f64; 2]>, String>>;

    /// Where the setup's stock is on the table: at its own place, and
    /// shifted to every copy its patterns cut (suppressed patterns and
    /// skipped copies have none). One `[0, 0]` without patterns.
    fn cam_stock_shifts(&self, setup: &CamSetup, sf: &SetupFrame) -> Result<Vec<[f64; 2]>, String>;

    /// The setup's stock before the cut as the simulation starts from it
    /// (S4, LK0, the player): [`Self::cam_stock_map`] with a copy of the
    /// stock at every copy of its patterns, on a grid over them all.
    fn cam_stock_map_placed(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        finest: f64,
        max_nodes: usize,
    ) -> Result<HeightMap, String>;

    /// The program of a computed setup with each operation's place;
    /// refused when an operation failed. A pattern's operations (those
    /// of the run: Post Process of some posts their copies) are written
    /// as the pattern orders them, copy after copy.
    fn cam_program_placed(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> Result<(engine::Program, Vec<ProgramPlace>), String>;

    /// The program Generate's and `cam_toolpaths`' checks see
    /// (mitcad#5405): the operations that computed, a failed one left out
    /// as a suppressed one is (its place kept for the manual G-code after
    /// it), and whether the checks see part of the setup's program only
    /// (`partial`: an operation failed, or the program cannot be built for
    /// another reason, such as a pattern's refusal). A setup's own failure
    /// (its work frame, no machine) is the setup's error, not partial
    /// checks; no program to build when no operation computed and none
    /// failed (all suppressed, none at all) is not either.
    fn cam_checks_program(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> (Option<(engine::Program, Vec<ProgramPlace>)>, bool);

    /// [`Self::cam_program_placed`], or with a failed operation left out
    /// (`leave_failed`, [`Self::cam_checks_program`]).
    fn cam_program_built(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        leave_failed: bool,
    ) -> Result<(engine::Program, Vec<ProgramPlace>), String>;

    /// The machine check's and run-alone check's findings of a setup with
    /// patterns (PT1) told by the setup's operations as without them: a
    /// finding's `operation` (its program index) becomes the operation's
    /// index among those computed, with `copy`. Without copies: as they are.
    fn cam_findings_of_copies(
        findings: &mut serde_json::Value,
        places: &[ProgramPlace],
        run: &SetupRun<'_>,
    );

    /// The program of a computed setup ([`Self::cam_program_placed`]).
    fn cam_program(&self, setup: &CamSetup, run: &SetupRun<'_>) -> Result<engine::Program, String>;
}

impl<K: Kernel> CamPatternsOps<K> for Document<K> {
    fn cam_engine_pattern(
        &self,
        pattern: &CamPattern,
        sf: Option<&SetupFrame>,
    ) -> Result<engine::pattern::Pattern, String> {
        let spacing = |value: &Option<crate::cam::CamValue>, direction: [f64; 2]| {
            Ok::<f64, String>(match self.cam_value(value, ValueKind::Length)? {
                Some(v) => v,
                None => sf.map_or(1.0, |sf| {
                    auto_spacing(direction, sf.stock_min, sf.stock_max)
                }),
            })
        };
        let kind = match &pattern.kind {
            CamPatternKind::Linear {
                direction,
                count,
                spacing: s,
            } => engine::pattern::PatternKind::Linear {
                direction: *direction,
                count: *count,
                spacing: spacing(s, *direction)?,
            },
            CamPatternKind::Grid {
                direction,
                count,
                spacing: s,
                direction2,
                count2,
                spacing2,
            } => engine::pattern::PatternKind::Grid {
                direction: *direction,
                count: *count,
                spacing: spacing(s, *direction)?,
                direction2: *direction2,
                count2: *count2,
                spacing2: spacing(spacing2, *direction2)?,
            },
        };
        Ok(engine::pattern::Pattern {
            kind,
            order: pattern.order,
            skipped: pattern.skipped.clone(),
            work_offsets: pattern.work_offsets,
        })
    }

    fn cam_pattern_before<'a>(
        setup: &'a CamSetup,
        op: &CamOperation,
        earlier: &CamOperation,
    ) -> Option<&'a CamPattern> {
        setup
            .copied_with(earlier.id)
            .filter(|p| !p.operations.contains(&op.id))
    }

    fn cam_cut_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        earlier: &CamOperation,
        made: engine::ProgramOp,
    ) -> Result<Vec<engine::ProgramOp>, String> {
        let Some(pattern) = Self::cam_pattern_before(setup, op, earlier) else {
            return Ok(vec![made]);
        };
        let copies = self
            .cam_engine_pattern(pattern, Some(sf))?
            .copies()
            .map_err(|e| format!("{}: {}", pattern.name, e.message))?;
        Ok(copies
            .iter()
            .map(|copy| engine::ProgramOp {
                toolpath: engine::pattern::shifted(&made.toolpath, copy.shift),
                ..made.clone()
            })
            .collect())
    }

    fn cam_shifts_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        earlier: &CamOperation,
    ) -> Option<Result<Vec<[f64; 2]>, String>> {
        let pattern = Self::cam_pattern_before(setup, op, earlier)?;
        Some(
            self.cam_engine_pattern(pattern, Some(sf))
                .and_then(|p| p.copies().map_err(|e| e.message))
                .map(|copies| copies.iter().map(|c| c.shift).collect()),
        )
    }

    fn cam_stock_shifts(&self, setup: &CamSetup, sf: &SetupFrame) -> Result<Vec<[f64; 2]>, String> {
        let mut shifts = vec![[0.0, 0.0]];
        for pattern in setup.patterns.iter().filter(|p| !p.suppressed) {
            let copies = self
                .cam_engine_pattern(pattern, Some(sf))?
                .copies()
                .map_err(|e| format!("{}: {}", pattern.name, e.message))?;
            for copy in copies {
                let s = copy.shift;
                if !shifts
                    .iter()
                    .any(|t| (t[0] - s[0]).abs() <= SAME_PLACE && (t[1] - s[1]).abs() <= SAME_PLACE)
                {
                    shifts.push(s);
                }
            }
        }
        Ok(shifts)
    }

    fn cam_stock_map_placed(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        finest: f64,
        max_nodes: usize,
    ) -> Result<HeightMap, String> {
        let shifts = self.cam_stock_shifts(setup, sf)?;
        if shifts.len() == 1 {
            return self.cam_stock_map(setup, sf, finest, max_nodes);
        }
        let (lo, hi) = (sf.stock_min, sf.stock_max);
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for s in &shifts {
            for k in 0..2 {
                min[k] = min[k].min(lo[k] + s[k]);
                max[k] = max[k].max(hi[k] + s[k]);
            }
        }
        let grid = Grid::for_stock(
            min,
            max,
            finest,
            max_nodes.saturating_mul(shifts.len().min(MORE_NODES)),
        );
        Ok(match &setup.stock {
            Stock::Body { body, occurrence } => {
                let placed = self.cam_body_placed(&crate::cam::CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })?;
                let mesh = self.cam_work_mesh(&[placed], sf, mesh_deviation(&grid))?;
                HeightMap::top_of_mesh(grid, lo[2], &shifted_mesh(&mesh, &shifts))
            }
            _ => {
                // A box at every copy.
                let mut map = HeightMap::flat(grid, lo[2], lo[2]);
                for s in &shifts {
                    let (Some((i0, i1)), Some((j0, j1))) = (
                        grid.span(0, lo[0] + s[0], hi[0] + s[0]),
                        grid.span(1, lo[1] + s[1], hi[1] + s[1]),
                    ) else {
                        continue;
                    };
                    for j in j0..=j1 {
                        for i in i0..=i1 {
                            let k = grid.index(i, j);
                            map.z[k] = map.z[k].max(hi[2]);
                        }
                    }
                }
                map
            }
        })
    }

    fn cam_program_placed(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> Result<(engine::Program, Vec<ProgramPlace>), String> {
        self.cam_program_built(setup, run, false)
    }

    fn cam_checks_program(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> (Option<(engine::Program, Vec<ProgramPlace>)>, bool) {
        if run.frame.is_err() || run.machine.is_none() {
            return (self.cam_program_placed(setup, run).ok(), false);
        }
        let failed = run
            .operations
            .iter()
            .any(|c| matches!(c.result, Some(Err(_))));
        match self.cam_program_built(setup, run, true) {
            Ok(built) => (Some(built), failed),
            Err(_) => {
                let computed = run
                    .operations
                    .iter()
                    .any(|c| matches!(c.result, Some(Ok(_))));
                (None, failed || computed)
            }
        }
    }

    fn cam_program_built(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        leave_failed: bool,
    ) -> Result<(engine::Program, Vec<ProgramPlace>), String> {
        let sf = run.frame.as_ref().map_err(Clone::clone)?;
        let mut program = engine::Program::new(&setup.name, sf.safe_z);
        program.notes.clone_from(&setup.notes);
        program.work_offset = setup.work_offset;
        let mut places: Vec<ProgramPlace> = Vec::new();
        if !setup.patterns.is_empty() {
            setup.check_patterns_together()?;
            rest_within_patterns(&self.state().cam, setup)?;
        }
        // Where each operation's end is in the program: the operations
        // written by then (a suppressed one where it would be; a pattern's
        // after its last copy).
        let mut written_after: Vec<(u32, usize)> = Vec::new();
        let ops = &run.operations;
        let mut i = 0;
        while i < ops.len() {
            let pattern = setup
                .pattern_of(ops[i].id)
                .map(|p| &setup.patterns[p])
                .filter(|p| !p.suppressed);
            let Some(pattern) = pattern else {
                let computed = &ops[i];
                match &computed.result {
                    None => {}
                    Some(Err(_)) if leave_failed => {}
                    Some(Ok(op)) => {
                        program.operations.push(op.program.clone());
                        places.push(ProgramPlace {
                            id: computed.id,
                            copy: None,
                        });
                    }
                    Some(Err(e)) => return Err(format!("{}: {e}", computed.name)),
                }
                written_after.push((computed.id, program.operations.len()));
                i += 1;
                continue;
            };
            // The pattern's operations of the run, in the setup's order.
            let mut members: Vec<(u32, engine::ProgramOp)> = Vec::new();
            let mut ids: Vec<u32> = Vec::new();
            while i < ops.len() && pattern.operations.contains(&ops[i].id) {
                let computed = &ops[i];
                match &computed.result {
                    None => {}
                    Some(Err(_)) if leave_failed => {}
                    Some(Ok(op)) => members.push((computed.id, op.program.clone())),
                    Some(Err(e)) => return Err(format!("{}: {e}", computed.name)),
                }
                ids.push(computed.id);
                i += 1;
            }
            // Ordered by tool (PT3): the members sorted first.
            if pattern.order == engine::pattern::PatternOrder::ByTool {
                members = super::sort::members_by_tool(setup, members);
            }
            if !members.is_empty() {
                let engine_pattern = self.cam_engine_pattern(pattern, Some(sf))?;
                let member_ops: Vec<engine::ProgramOp> =
                    members.iter().map(|(_, op)| op.clone()).collect();
                let expanded = engine::pattern::expand(
                    &member_ops,
                    &engine_pattern,
                    sf.safe_z,
                    setup.work_offset,
                )
                .map_err(|e| format!("{}: {}", pattern.name, e.message))?;
                for patterned in expanded {
                    program.operations.push(patterned.op);
                    places.push(ProgramPlace {
                        id: members[patterned.member].0,
                        copy: Some(patterned.copy),
                    });
                }
            }
            for id in ids {
                // After the last of its copies (preserve order: the pattern's end).
                let last = places
                    .iter()
                    .rposition(|p| p.id == id)
                    .map_or(program.operations.len(), |k| k + 1);
                written_after.push((id, last));
            }
        }
        if program.operations.is_empty() {
            return Err("The setup has no operations to write.".to_owned());
        }
        // A mill setup's manual G-code (PT4), as a lathe setup's.
        for block in &setup.manual_code {
            let at = match block.after {
                None => 0,
                Some(after) => match written_after.iter().find(|(id, _)| *id == after) {
                    Some(&(_, at)) => at,
                    // Some of the setup's operations posted: a block after
                    // one left out is left out with it.
                    None if setup.operations.iter().any(|o| o.id == after) => continue,
                    None => {
                        return Err(format!(
                            "The manual G-code {} follows an operation the setup does not have.",
                            block.name
                        ));
                    }
                },
            };
            program.manual.push(engine::turning::ManualBlock {
                name: block.name.clone(),
                at,
                lines: block.lines(),
            });
        }
        // In the order they are written: by place, the setup's order at one.
        program.manual.sort_by_key(|b| b.at);
        if let Some(machine) = run.machine {
            super::thread_mill::same_thread_mills(&mut program, machine);
        }
        Ok((program, places))
    }

    fn cam_findings_of_copies(
        findings: &mut serde_json::Value,
        places: &[ProgramPlace],
        run: &SetupRun<'_>,
    ) {
        if places.iter().all(|p| p.copy.is_none()) {
            return;
        }
        let computed: Vec<u32> = run
            .operations
            .iter()
            .filter(|c| matches!(c.result, Some(Ok(_))))
            .map(|c| c.id)
            .collect();
        for finding in findings.as_array_mut().into_iter().flatten() {
            let Some(place) = finding
                .get("operation")
                .and_then(serde_json::Value::as_u64)
                .and_then(|k| places.get(k as usize))
            else {
                continue;
            };
            if let Some(index) = computed.iter().position(|id| *id == place.id) {
                finding["operation"] = serde_json::json!(index);
            }
            if let Some(copy) = place.copy {
                finding["copy"] = serde_json::json!(copy);
            }
        }
    }

    fn cam_program(&self, setup: &CamSetup, run: &SetupRun<'_>) -> Result<engine::Program, String> {
        self.cam_program_placed(setup, run).map(|(p, _)| p)
    }
}

/// A rest machining in a pattern (PT1) works from what the operations it
/// follows left on copy 1: refused unless they are in the same pattern
/// too, so that every copy is cut by them first (never down into a copy's
/// uncut stock). Suppressed patterns, and operations, are not cut.
fn rest_within_patterns(cam: &crate::cam::CamState, setup: &CamSetup) -> Result<(), String> {
    for pattern in setup.patterns.iter().filter(|p| !p.suppressed) {
        for id in &pattern.operations {
            let Some(op) = setup
                .operations
                .iter()
                .find(|o| o.id == *id && !o.suppressed)
            else {
                continue;
            };
            let follows: Vec<&crate::cam::CamOperation> = match super::rest_upstream(cam, setup, op)
            {
                Ok(Some(found)) => found,
                // Its own error comes when it is computed.
                Err(_) => continue,
                Ok(None) => super::rest_previous(setup, op).into_iter().collect(),
            };
            if let Some(outside) = follows
                .iter()
                .find(|o| !o.suppressed && !pattern.operations.contains(&o.id))
            {
                return Err(format!(
                    "{} follows {}, which is not in the pattern {}: its copies would cut into \
                     uncut stock. Add {} to the pattern, or take {} out of it.",
                    op.name, outside.name, pattern.name, outside.name, op.name
                ));
            }
        }
    }
    Ok(())
}
