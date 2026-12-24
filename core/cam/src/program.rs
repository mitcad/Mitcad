// SPDX-License-Identifier: MIT
//! A machining program: the operations' toolpaths in order with their
//! tools, spindle and coolant, ready for a post-processor.

use serde::{Deserialize, Serialize};

use crate::CamError;
use crate::tool::Tool;
use crate::toolpath::{Move, Toolpath};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpindleDirection {
    /// Clockwise seen from above (M3), the usual one.
    #[default]
    Cw,
    /// Counter-clockwise (M4).
    Ccw,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coolant {
    #[default]
    Off,
    /// Flood coolant (M8).
    Flood,
    /// Mist coolant (M7).
    Mist,
    /// Air blast, where the controller has an output for it.
    Air,
}

/// One operation of a program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgramOp {
    /// The operation's name, written as a comment.
    pub name: String,
    pub tool: Tool,
    pub spindle_rpm: f64,
    #[serde(default)]
    pub spindle: SpindleDirection,
    #[serde(default)]
    pub coolant: Coolant,
    pub toolpath: Toolpath,
    /// A pattern's copy written in a work offset of its own (PT1,
    /// [`crate::pattern::ProgramCopy`]); none: in the program's, as its
    /// moves are. Written only when there is one, so that the program of a
    /// setup without patterns keeps its fingerprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<crate::pattern::ProgramCopy>,
    /// The user's notes on the operation (B4), written as comment lines
    /// after its name; written into the program's JSON only when some,
    /// so that a program without notes keeps its fingerprint.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

fn g54() -> u8 {
    1
}

/// A program: what one setup of the stock cuts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    /// The work offset the program runs in: 1 to 6 for G54 to G59.
    #[serde(default = "g54")]
    pub work_offset: u8,
    /// Z (work coordinates) clear of everything: tool changes, the start
    /// and the end go here.
    pub safe_z: f64,
    pub operations: Vec<ProgramOp>,
    /// Blocks of manual G-code (PT4, as a lathe program's,
    /// [`crate::turning::ManualBlock`]): each written as it is before the
    /// operation `at` (after the last at the operations' count), in their
    /// order at one place. Written only when there are some, so that a
    /// program without them keeps its fingerprint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual: Vec<crate::turning::ManualBlock>,
    /// The safety checks the program failed when the user writes it
    /// anyway (the post gate): each a line in words, written after the
    /// notice that CAM is highly experimental ([`crate::post::checks_notice`]).
    /// Kept only when there are some, so that a program without them keeps
    /// its fingerprint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed_checks: Vec<String>,
    /// The program's code (setup sheets, SS1d): a few letters the setup
    /// sheet prints, written as a comment line at the program's start, so
    /// that the operator matches the paper with the program. Worked out
    /// from the program's fingerprint; none: no line (a lathe's program,
    /// a post of the user's own). Kept only when there is one, so that a
    /// program without it keeps its fingerprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The setup's notes for the operator (setup sheets SS2), a comment
    /// line each after the program's name. Kept only when some, so that a
    /// program without them keeps its fingerprint.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// The own diameters (mm) of tools by number that the program's checks
    /// see narrower than they are (a thread mill without its teeth), for
    /// the list of tools the program starts with. Kept only when there are
    /// some, so that a program without them keeps its fingerprint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own_diameters: Vec<(u32, f64)>,
}

impl Program {
    pub fn new(name: &str, safe_z: f64) -> Self {
        Program {
            name: name.to_string(),
            work_offset: 1,
            safe_z,
            operations: Vec::new(),
            manual: Vec::new(),
            failed_checks: Vec::new(),
            code: None,
            notes: String::new(),
            own_diameters: Vec::new(),
        }
    }

    /// The diameter to print for a tool of the program (mm): its own.
    pub fn printed_diameter(&self, tool: &Tool) -> f64 {
        self.own_diameters
            .iter()
            .find(|(number, _)| *number == tool.number)
            .map_or(tool.diameter, |(_, d)| *d)
    }

    /// The tools in the order they are first used, each once.
    pub fn tools(&self) -> Vec<&Tool> {
        let mut out: Vec<&Tool> = Vec::new();
        for op in &self.operations {
            if !out.iter().any(|t| t.number == op.tool.number) {
                out.push(&op.tool);
            }
        }
        out
    }

    pub fn validate(&self) -> Result<(), CamError> {
        if !(1..=6).contains(&self.work_offset) {
            return Err(CamError::new("The work offset must be one of G54 to G59."));
        }
        if !self.safe_z.is_finite() {
            return Err(CamError::new("The safe height must be a number."));
        }
        for op in &self.operations {
            op.tool.validate().map_err(CamError::new)?;
            if let Some(copy) = &op.copy
                && !((1..=6).contains(&copy.work_offset)
                    && copy.shift.iter().all(|v| v.is_finite()))
            {
                return Err(CamError::new(format!(
                    "{} must be written in one of G54 to G59.",
                    op.name
                )));
            }
            if !(op.spindle_rpm.is_finite() && op.spindle_rpm >= 0.0) {
                return Err(CamError::new(format!(
                    "The spindle speed of {} must be zero or more.",
                    op.name
                )));
            }
            if !matches!(op.toolpath.moves.first(), None | Some(Move::Rapid { .. })) {
                return Err(CamError::new(format!(
                    "The toolpath of {} must start with a rapid.",
                    op.name
                )));
            }
            for m in &op.toolpath.moves {
                let finite = m.to().iter().all(|v| v.is_finite());
                let feed_ok = match *m {
                    Move::Rapid { .. } => true,
                    Move::Line { feed, .. } | Move::Arc { feed, .. } => {
                        feed.is_finite() && feed > 0.0
                    }
                };
                if !finite || !feed_ok {
                    return Err(CamError::new(format!(
                        "The toolpath of {} has a move that is not valid.",
                        op.name
                    )));
                }
            }
        }
        for t in self.tools() {
            let other = self
                .operations
                .iter()
                .find(|o| o.tool.number == t.number && o.tool != *t)
                .map(|o| o.name.clone());
            if let Some(name) = other {
                return Err(CamError::new(format!(
                    "Tool {} is a different tool in {} than before; give it its own number.",
                    t.number, name
                )));
            }
        }
        for block in &self.manual {
            if block.at > self.operations.len() {
                return Err(CamError::new(format!(
                    "The manual G-code {} is after the program's end.",
                    block.name
                )));
            }
            if block.lines.iter().all(|l| l.trim().is_empty()) {
                return Err(CamError::new(format!(
                    "The manual G-code {} has no code.",
                    block.name
                )));
            }
        }
        Ok(())
    }
}
