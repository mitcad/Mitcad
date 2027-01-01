// SPDX-License-Identifier: MIT
//! The other operations of its setup an operation goes by: whose cut it
//! starts from, or what it clears for (docs/cam.md, "What puts a toolpath
//! out of date"). The one place that says it: an operation's fingerprint
//! takes theirs, a rest machining and a V-Carve Clearance are computed from
//! them, and the design's dependencies lead from them to it
//! ([`followed_operations`], mitcad#7223).

use super::engine::turning::TurnSide;
use super::{CamOperation, CamSetup, CamState, CamTool, OperationKind, RestSource};

/// The operations of `setup` before `op` that are not suppressed, in their
/// order.
pub fn operations_before<'a>(
    setup: &'a CamSetup,
    op: &CamOperation,
) -> impl Iterator<Item = &'a CamOperation> + use<'a> {
    let id = op.id;
    setup
        .operations
        .iter()
        .take_while(move |o| o.id != id)
        .filter(|o| !o.suppressed)
}

/// The operation before `op` in its setup that cut with the tool a rest
/// machining is left by (its `from_tool`), not suppressed: its stock to
/// leave is what the bigger tool left on the walls.
pub fn rest_previous<'a>(setup: &'a CamSetup, op: &CamOperation) -> Option<&'a CamOperation> {
    let OperationKind::Rest {
        from_tool: Some(from),
        source: RestSource::BiggerTool,
    } = op.kind
    else {
        return None;
    };
    setup
        .operations
        .iter()
        .take_while(|o| o.id != op.id)
        .filter(|o| o.tool == from && !o.suppressed)
        .last()
}

/// The operations whose cut a rest machining works from (mitcad#2821),
/// in their order: none for a bigger tool; every earlier operation of its
/// setup that is not suppressed (Previous Operations); or the one chosen,
/// which must be an earlier operation of the same setup that is not
/// suppressed. Refused in words, with no clearance assumed instead; an
/// adaptive clearing after no operation gets none (it clears its whole
/// area).
pub fn rest_upstream<'a>(
    cam: &'a CamState,
    setup: &'a CamSetup,
    op: &CamOperation,
) -> Result<Option<Vec<&'a CamOperation>>, String> {
    let Some(source) = op.kind.rest_source() else {
        return Ok(None);
    };
    let earlier = || setup.operations.iter().take_while(|o| o.id != op.id);
    match source {
        RestSource::BiggerTool => Ok(None),
        RestSource::PreviousOperations => {
            let found: Vec<&CamOperation> = earlier().filter(|o| !o.suppressed).collect();
            if found.is_empty() && matches!(op.kind, OperationKind::Rest { .. }) {
                return Err(
                    "The rest machining follows the earlier operations of its setup, and \
                            none comes before it: add the roughing before it, or choose another \
                            source."
                        .to_owned(),
                );
            }
            Ok(Some(found))
        }
        RestSource::Operation { operation: None } => {
            Err("Choose the operation the rest machining follows.".to_owned())
        }
        RestSource::Operation {
            operation: Some(id),
        } => {
            if id == op.id {
                return Err(
                    "The rest machining cannot follow itself: choose an earlier operation."
                        .to_owned(),
                );
            }
            if let Some(found) = earlier().find(|o| o.id == id) {
                if found.suppressed {
                    return Err("The operation the rest machining follows is suppressed: \
                                unsuppress it, or choose another."
                        .to_owned());
                }
                return Ok(Some(vec![found]));
            }
            if setup.operations.iter().any(|o| o.id == id) {
                return Err(
                    "The operation the rest machining follows comes after it: move \
                            the rest machining below it, or choose an earlier operation."
                        .to_owned(),
                );
            }
            if cam
                .setups
                .iter()
                .any(|s| s.operations.iter().any(|o| o.id == id))
            {
                return Err(
                    "The operation the rest machining follows is in another setup: \
                            choose one of its own setup."
                        .to_owned(),
                );
            }
            Err("The operation the rest machining follows was deleted: choose another.".to_owned())
        }
    }
}

/// The V-Carve (or Inlay) a V-Carve Clearance clears for: one of the same
/// setup after it. Refused in words.
pub fn v_carve_of<'a>(
    cam: &'a CamState,
    setup: &'a CamSetup,
    op: &CamOperation,
) -> Result<&'a CamOperation, String> {
    let OperationKind::VCarveClearance { v_carve } = op.kind else {
        return Err("The operation is not a V-Carve Clearance.".to_owned());
    };
    let Some(id) = v_carve else {
        return Err("Choose the V-Carve the clearance is for.".to_owned());
    };
    let at = |id: u32| setup.operations.iter().position(|o| o.id == id);
    match (at(op.id), at(id)) {
        (Some(me), Some(it)) => {
            let carve = &setup.operations[it];
            if !matches!(
                carve.kind,
                OperationKind::VCarve { .. } | OperationKind::Inlay { .. }
            ) {
                return Err(
                    "A V-Carve Clearance clears the floor of a V-Carve: choose one.".to_owned(),
                );
            }
            if it < me {
                return Err(
                    "A V-Carve Clearance runs before its V-Carve: move it above the V-Carve."
                        .to_owned(),
                );
            }
            Ok(carve)
        }
        _ if cam
            .setups
            .iter()
            .any(|s| s.operations.iter().any(|o| o.id == id)) =>
        {
            Err(
                "The V-Carve the clearance is for is in another setup: choose one of its own setup."
                    .to_owned(),
            )
        }
        _ => Err("The V-Carve the clearance is for was deleted: choose another.".to_owned()),
    }
}

/// The V-Carve Clearances of the V-Carve `carve` in `setup` before the
/// operation `until` (the V-Carve itself, or a clearance), not suppressed,
/// in their order.
pub fn clearances_before(setup: &CamSetup, carve: u32, until: u32) -> Vec<&CamOperation> {
    setup
        .operations
        .iter()
        .take_while(|o| o.id != until)
        .filter(|o| {
            !o.suppressed
                && matches!(o.kind, OperationKind::VCarveClearance { v_carve: Some(v) } if v == carve)
        })
        .collect()
}

/// Whether a drilling goes by what the operations before it cut: its tool
/// can't cut from solid (a tap, a reamer, a boring head), or its Top and
/// Retract Height are Auto, so that it starts where they cut the stock down.
pub fn drills_what_is_cut(op: &CamOperation, tool: Option<&CamTool>) -> bool {
    let auto_top = op.depths.top.is_none() && op.heights.retract.is_none();
    matches!(op.kind, OperationKind::Drill { .. })
        && (auto_top || tool.is_some_and(|t| t.pre_hole_diameter().is_some()))
}

/// The roughings a Turn Finishing into undercuts goes by: those of its side
/// and its spindle before it, whose leavings decide whether an undercut is
/// cut. None for another operation.
pub fn undercut_roughings<'a>(setup: &'a CamSetup, op: &CamOperation) -> Vec<&'a CamOperation> {
    let OperationKind::TurnFinish { side, plunge } = &op.kind else {
        return Vec::new();
    };
    if plunge.is_none() {
        return Vec::new();
    }
    operations_before(setup, op)
        .filter(|o| {
            o.sub_spindle == op.sub_spindle
                && matches!(&o.kind, OperationKind::TurnRough { side: s, .. } if s == side)
        })
        .collect()
}

/// The Turn Drills whose hole a boring starts in: those of its spindle
/// before it. None for another operation.
pub fn bored_drillings<'a>(setup: &'a CamSetup, op: &CamOperation) -> Vec<&'a CamOperation> {
    let bores = matches!(
        &op.kind,
        OperationKind::TurnRough { side, .. } | OperationKind::TurnFinish { side, .. }
            if *side == TurnSide::Inside
    );
    if !bores {
        return Vec::new();
    }
    operations_before(setup, op)
        .filter(|o| {
            o.sub_spindle == op.sub_spindle && matches!(&o.kind, OperationKind::TurnDrill { .. })
        })
        .collect()
}

/// Every operation `op` goes by, each once, for the design's dependencies.
///
/// They come before it in the setup, but for the V-Carve a V-Carve
/// Clearance clears for, which comes after its clearances; a V-Carve's
/// clearances are left out of what it goes by, so nothing leads back to an
/// operation. A chosen operation that is suppressed is still the one it
/// goes by; one that cannot be followed (deleted, after it, in another
/// setup) is none.
pub fn followed_operations<'a>(
    cam: &'a CamState,
    setup: &'a CamSetup,
    op: &CamOperation,
) -> Vec<&'a CamOperation> {
    let mut found: Vec<&CamOperation> = Vec::new();
    match &op.kind {
        OperationKind::VCarveClearance { .. } => {
            if let Ok(carve) = v_carve_of(cam, setup, op) {
                found.push(carve);
                found.extend(clearances_before(setup, carve.id, op.id));
            }
        }
        OperationKind::Deburr { .. } => found.extend(operations_before(setup, op)),
        OperationKind::Drill { .. } => {
            let machine = setup.machine.as_deref().and_then(|id| cam.machine(id));
            let tool = machine.and_then(|m| m.tools.get(op.tool));
            if drills_what_is_cut(op, tool) {
                found.extend(operations_before(setup, op));
            }
        }
        _ => {}
    }
    match op.kind.rest_source() {
        Some(RestSource::Operation {
            operation: Some(id),
        }) => {
            let earlier = setup.operations.iter().take_while(|o| o.id != op.id);
            found.extend(earlier.filter(|o| o.id == id));
        }
        Some(RestSource::PreviousOperations) => found.extend(operations_before(setup, op)),
        Some(RestSource::BiggerTool) => found.extend(rest_previous(setup, op)),
        Some(RestSource::Operation { operation: None }) | None => {}
    }
    found.extend(undercut_roughings(setup, op));
    found.extend(bored_drillings(setup, op));
    found
}
