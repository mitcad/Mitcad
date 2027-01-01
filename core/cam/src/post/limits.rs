// SPDX-License-Identifier: MIT
//! What some controllers do not take, refused in words before anything is
//! written (mitcad#8002): a tool changer, a dwell or one of that length, and
//! an end above the work zero that would not be where the program goes. And that way back to the
//! work zero as a program of its own, for the checks.

use super::PostProcessor;
use crate::CamError;
use crate::machine::{Machine, ToolChanger};
use crate::program::{Program, ProgramOp};
use crate::toolpath::{Move, Toolpath};

/// Refuses a program or a machine the dialect does not write for.
pub(super) fn check(
    program: &Program,
    dialect: &dyn PostProcessor,
    machine: Option<&Machine>,
) -> Result<(), CamError> {
    let label = dialect.label();
    if !dialect.takes_tool_changers()
        && machine.is_some_and(|m| m.tool_changer != ToolChanger::Manual)
    {
        return Err(CamError::new(format!(
            "{label} works without a tool changer: choose By hand as the machine's Tool Changer, \
             and post the operations of each tool as a program of their own."
        )));
    }
    if !dialect.takes_dwells()
        && let Some(op) = program
            .operations
            .iter()
            .find(|op| !op.toolpath.dwells.is_empty())
    {
        return Err(CamError::new(format!(
            "{}: {label} cannot write the wait at the bottom of the hole. Set the operation's \
             Dwelling Period to 0 or choose another cycle.",
            op.name
        )));
    }
    if dialect.takes_dwells()
        && let Some([least, most]) = dialect.dwell_limits()
    {
        let outside = |s: f64| s > 0.0 && !(least..=most).contains(&s);
        if let Some(op) = program.operations.iter().find(|op| {
            let path = &op.toolpath;
            path.dwells.iter().any(|d| outside(d.seconds))
                || path.cycles.iter().any(|c| outside(c.dwell))
        }) {
            return Err(CamError::new(format!(
                "{}: {label} waits {least} to {most} seconds at a time. Change the operation's \
                 Dwelling Period.",
                op.name
            )));
        }
        if !dialect.spindle_waits()
            && program.operations.iter().any(|op| op.spindle_rpm > 0.0)
            && machine.is_some_and(|m| outside(m.spindle.spin_up_seconds))
        {
            return Err(CamError::new(format!(
                "{label} waits {least} to {most} seconds at a time. Change the machine's Spin-Up \
                 Time."
            )));
        }
    }
    if dialect.ends_at_work_zero() {
        if machine.is_some_and(|m| m.park.is_some()) {
            return Err(CamError::new(format!(
                "{label} ends its program above the work zero, and the machine has a park \
                 position to end at: take the park position out of the machine."
            )));
        }
        if program
            .manual
            .iter()
            .any(|b| b.at >= program.operations.len())
        {
            return Err(CamError::new(format!(
                "{label} ends its program above the work zero, and where manual G-code leaves the \
                 tool is not known: take out the manual G-code after the last operation."
            )));
        }
    }
    Ok(())
}

/// The way back to the work zero's X0 Y0 that a post which ends there
/// ([`PostProcessor::ends_at_work_zero`]) writes after the program's last
/// move: across at the safe height with the last tool, as a program of one
/// operation called `name` for the checks. None for a program without moves.
pub fn work_zero_return(program: &Program, name: &str) -> Option<Program> {
    let (op, last) = program
        .operations
        .iter()
        .rev()
        .find_map(|op| Some((op, op.toolpath.moves.last()?.to())))?;
    let mut back = Program::new(name, program.safe_z);
    back.work_offset = program.work_offset;
    back.operations.push(ProgramOp {
        name: name.to_owned(),
        toolpath: Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [last[0], last[1], program.safe_z],
                },
                Move::Rapid {
                    to: [0.0, 0.0, program.safe_z],
                },
            ],
            ..Toolpath::default()
        },
        ..op.clone()
    });
    Some(back)
}
