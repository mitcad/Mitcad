// SPDX-License-Identifier: MIT
//! Stock that stands in a Slope Finishing's way (mitcad#6938): nothing
//! before it roughed the surfaces, or a roughing stopped too high. The
//! finishing cuts everywhere all the same, as whoever programs the part
//! sees to its roughing: `cam_generate` says it as a finding of the kind
//! `stock` and `cam_post` among its `warnings`. It changes no toolpath,
//! puts none out of date and holds no program.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeMap;

use mitcad_cam as engine;
use mitcad_cam::ops::{Leftover, MOST_STOCK, runs_into};
use mitcad_cam::stock::{self as sim, MAX_NODES, MIN_STEP, NODES_ACROSS_TOOL};
use serde_json::{Value, json};

use super::{SetupFrame, SetupRun};
use crate::cam::{CamMachine, CamOperation, CamSetup, OperationKind, Stock, ValueKind};
use crate::document::Document;
use crate::fingerprint::Fingerprint;
use crate::kernel::Kernel;

/// The stock an operation runs into.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NotRoughed {
    /// Whether an operation before it clears stock, only not enough.
    roughed: bool,
    /// The pattern it is in, when operations outside that came before it.
    pattern: Option<String>,
    /// More than this stands over the tool, the highest `high` (mm).
    most: f64,
    high: f64,
    /// Where that is, in the work coordinates.
    at: [f64; 3],
}

impl NotRoughed {
    /// The warning in words, of the operation `name`.
    fn said_of(&self, name: &str) -> String {
        let [x, y, high, most] = [self.at[0], self.at[1], self.high, self.most].map(short);
        match &self.pattern {
            _ if self.roughed => format!(
                "{name}: the roughing before it leaves more than {most} mm of stock over the tool, \
                 the most at X{x} Y{y} ({high} mm). It is cut all the same."
            ),
            None => format!(
                "{name}: not roughed before it: more than {most} mm of stock stands over the tool, \
                 the most at X{x} Y{y} ({high} mm). It is cut all the same."
            ),
            Some(pattern) => format!(
                "{name}: not roughed before it in the pattern {pattern}: more than {most} mm of stock \
                 stands over the tool, the most at X{x} Y{y} ({high} mm). It is cut all the same."
            ),
        }
    }
}

/// A length to a hundredth, without zeros at its end.
fn short(mm: f64) -> String {
    let rounded = (mm * 100.0).round() / 100.0;
    // No -0.
    format!("{}", rounded + 0.0)
}

/// Whether an operation of `kind` clears stock off the surfaces: a drill, a
/// contour or a facing before the finishing roughs nothing.
fn clears(kind: &OperationKind) -> bool {
    matches!(
        kind,
        OperationKind::Roughing3d { .. }
            | OperationKind::Adaptive { .. }
            | OperationKind::Pocket
            | OperationKind::Rest { .. }
    )
}

/// By an operation's setup and id: what was found, and the fingerprint of
/// all it was found from.
type FoundOf = BTreeMap<(u32, u32), (u128, Option<NotRoughed>)>;

/// What was found for each operation: the stock is cut again only when
/// something it was found from changed.
#[derive(Default)]
struct Found(std::sync::Mutex<FoundOf>);

impl Found {
    fn lock(&self) -> std::sync::MutexGuard<'_, FoundOf> {
        match self.0.lock() {
            Ok(found) => found,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamNotRoughedOps<K: Kernel> {
    /// The warnings of the setup's computed Slope Finishings, each with the
    /// index of its operation among those computed and the place.
    fn cam_not_roughed(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> Vec<(usize, String, [f64; 3])>;

    /// `findings` with them before the checks' own: Generate's status says
    /// the first (`{kind: stock, message, operation, at}`).
    fn cam_with_not_roughed(&self, findings: Value, setup: &CamSetup, run: &SetupRun<'_>) -> Value;

    /// The stock `op` runs into, computed as `milled` in `run`; none when it
    /// runs into none. An error when that is not known: an operation before
    /// it fails, or a Cancel.
    fn cam_runs_into_stock(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        milled: &engine::ProgramOp,
        run: &SetupRun<'_>,
    ) -> Result<Option<NotRoughed>, String>;
}

impl<K: Kernel> CamNotRoughedOps<K> for Document<K> {
    fn cam_not_roughed(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> Vec<(usize, String, [f64; 3])> {
        let (Ok(sf), Some(machine)) = (&run.frame, run.machine) else {
            return Vec::new();
        };
        if machine.machine.lathe.is_some() {
            return Vec::new();
        }
        let computed = run.operations.iter().filter_map(|c| match &c.result {
            Some(Ok(milled)) => Some((c, milled)),
            _ => None,
        });
        let mut out = Vec::new();
        for (index, (c, milled)) in computed.enumerate() {
            let Some(op) = setup.operations.iter().find(|o| o.id == c.id) else {
                continue;
            };
            if !matches!(op.kind, OperationKind::SlopeFinish { .. }) {
                continue;
            }
            // All it depends on: its own toolpath and stock, the toolpaths
            // before it and a stock body's shape.
            let mut print = Fingerprint::new("mitcad-cam-not-roughed");
            print.u128(c.fingerprint);
            for earlier in setup.operations.iter().take_while(|o| o.id != op.id) {
                print.u8(u8::from(earlier.suppressed));
                print.u128(self.cam_fingerprint(setup, &run.frame, run.machine, earlier));
            }
            if let Stock::Body { body, .. } = &setup.stock {
                print.option(self.body_version(*body), |f, v| {
                    f.u128(v);
                });
            }
            let print = print.finish();
            let kept = self.side_cache::<Found>();
            let known = kept
                .lock()
                .get(&(setup.id, op.id))
                .filter(|(at, _)| *at == print)
                .map(|(_, found)| found.clone());
            let found = match known {
                Some(found) => found,
                None => {
                    let found =
                        self.cam_runs_into_stock(setup, sf, machine, op, &milled.program, run);
                    // Not known: nothing to say, and asked again.
                    let Ok(found) = found else { continue };
                    kept.lock()
                        .insert((setup.id, op.id), (print, found.clone()));
                    found
                }
            };
            out.extend(found.map(|f| (index, f.said_of(&c.name), f.at)));
        }
        out
    }

    fn cam_with_not_roughed(
        &self,
        mut findings: Value,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> Value {
        if let Some(list) = findings.as_array_mut() {
            let said = self.cam_not_roughed(setup, run).into_iter();
            let mut first: Vec<Value> = said
                .map(|(operation, message, at)| {
                    json!({"kind": "stock", "message": message, "operation": operation, "at": at})
                })
                .collect();
            first.append(list);
            *list = first;
        }
        findings
    }

    fn cam_runs_into_stock(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        milled: &engine::ProgramOp,
        run: &SetupRun<'_>,
    ) -> Result<Option<NotRoughed>, String> {
        let asking = self.monitor().cloned().map(|monitor| {
            std::sync::Arc::new(move || monitor.is_cancelled()) as engine::stop::Asking
        });
        let _stop = engine::stop::stop_when(asking);
        // In a pattern only its own operations cut at every copy.
        let pattern = setup.copied_with(op.id);
        let there = |o: &&CamOperation| pattern.is_none_or(|p| p.operations.contains(&o.id));
        let before = setup.operations.iter().take_while(|o| o.id != op.id);
        let (inside, outside): (Vec<_>, Vec<_>) = before.filter(|o| !o.suppressed).partition(there);
        let program =
            self.cam_program_upstream(setup, sf, machine, op, &inside, &run.operations)?;
        let across = (milled.tool.end_diameter() / NODES_ACROSS_TOOL).max(MIN_STEP);
        let finest = sim::finest_step(&program).min(across);
        let initial = self.cam_stock_map(setup, sf, finest, MAX_NODES)?;
        let stock = sim::simulate(&program, initial, None, |_, _| {}).stock;
        let most = MOST_STOCK * milled.tool.diameter;
        let lift = self
            .cam_value(&op.stock_to_leave, ValueKind::Length)?
            .unwrap_or(0.0);
        let surface = self.cam_surface(setup, sf, op)?;
        let met = Leftover::new(&stock, &surface, lift, most)
            .and_then(|left| runs_into(&milled.toolpath, &left, &milled.tool))
            .map_err(|e| e.message)?;
        Ok(met.filter(|met| met.high > most).map(|met| NotRoughed {
            roughed: inside.iter().any(|o| clears(&o.kind)),
            pattern: pattern
                .filter(|_| !outside.is_empty())
                .map(|p| p.name.clone()),
            most,
            high: met.high,
            at: met.at,
        }))
    }
}
