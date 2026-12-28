// SPDX-License-Identifier: MIT
//! How long each stage of a study's solve took, on standard error as it
//! ends, when `MITCAD_SOLVE_STAGES` is set (mitcad#6544): which part of a
//! slow solve to look at. The mesher's own parts are `MITCAD_MESH_STAGES`'.

use std::sync::Mutex;
use std::time::Instant;

use mitcad_fea::{DirectTimes, IncrementEnd, Stage};

use super::topology::TriedBody;

/// The stage under way and since when; what comes between two stages (the
/// loads, the choice of the solver) counts as before the second.
struct UnderWay {
    stage: Option<Stage>,
    done: bool,
    since: Instant,
}

impl UnderWay {
    fn new() -> Self {
        Self {
            stage: None,
            done: false,
            since: Instant::now(),
        }
    }

    /// What ended with this report of a stage's fraction done, if anything.
    fn ended(&mut self, stage: Stage, fraction: f64) -> Option<String> {
        let whole = fraction >= 1.0;
        if self.stage != Some(stage) {
            let label = match self.stage {
                Some(last) if !self.done => format!("{last:?}"),
                _ => format!("before {stage:?}"),
            };
            self.stage = Some(stage);
            self.done = whole;
            Some(label)
        } else if whole && !self.done {
            self.done = true;
            Some(format!("{stage:?}"))
        } else {
            None
        }
    }

    fn say(&mut self, label: &str) {
        let seconds = self.since.elapsed().as_secs_f64();
        eprintln!("solve stage: {label} {seconds:.1} s");
        self.since = Instant::now();
    }
}

/// Whether the times are wanted.
fn wanted() -> bool {
    std::env::var_os("MITCAD_SOLVE_STAGES").is_some_and(|v| !v.is_empty())
}

/// Says what the `number`th body gave that a search for the lightest shape
/// analysed (mitcad#6645), and how long it took.
pub(crate) fn body(number: usize, body: &TriedBody) {
    if wanted() {
        eprintln!("solve stage: body {number}, {body}");
    }
}

/// The times of one solve's stages; nothing without the variable.
pub(crate) struct StageTimes {
    under_way: Option<Mutex<UnderWay>>,
    direct: DirectTimes,
}

impl StageTimes {
    pub(crate) fn from_environment() -> Self {
        Self {
            under_way: wanted().then(|| Mutex::new(UnderWay::new())),
            direct: DirectTimes::default(),
        }
    }

    /// Where the direct solver's times are added up, when they are told.
    pub(crate) fn direct(&self) -> Option<&DirectTimes> {
        self.under_way.as_ref().map(|_| &self.direct)
    }

    /// The solve reports `fraction` of `stage` done.
    pub(crate) fn reached(&self, stage: Stage, fraction: f64) {
        if let Some(Ok(mut under_way)) = self.under_way.as_ref().map(Mutex::lock)
            && let Some(label) = under_way.ended(stage, fraction)
        {
            under_way.say(&label);
        }
    }

    /// An increment of a nonlinear solve has ended: what its time went into
    /// (mitcad#7009), and why when it was given up (mitcad#7040). The linear
    /// solver's part is told as the stiffnesses it made ready and the
    /// iterations of its own (mitcad#7338).
    pub(crate) fn increment(&self, ended: &IncrementEnd) {
        if self.under_way.is_some() {
            eprintln!(
                "solve stage: increment to {:.4} % of the load, {} iterations: elements {:.1} s, linear solver {:.1} s (stiffnesses {} in {:.1} s, inner iterations {})",
                100.0 * ended.to,
                ended.iterations,
                ended.elements.as_secs_f64(),
                ended.solver.as_secs_f64(),
                ended.stiffnesses,
                ended.preparing.as_secs_f64(),
                ended.linear_iterations,
            );
            if let Some(why) = &ended.failed {
                eprintln!("solve stage: increment given up: {why}");
            }
        }
    }
}

impl Drop for StageTimes {
    /// What came after the last stage: the results kept. Then the direct
    /// solver's part of the whole.
    fn drop(&mut self) {
        if let Some(Ok(mut under_way)) = self.under_way.as_ref().map(Mutex::lock)
            && let Some(last) = under_way.stage
        {
            under_way.say(&format!("after {last:?}"));
        }
        // (A stage holds more than the solver: an eigen analysis' products
        // and orthogonalisation are between its solves; mitcad#7084.)
        let (factorisations, factorising) = self.direct.factorisations();
        let (solves, solving) = self.direct.solves();
        if self.under_way.is_some() && factorisations > 0 {
            eprintln!(
                "solve stage: direct solver: factorisations {factorisations} in {:.2} s, solves {solves} in {:.2} s",
                factorising.as_secs_f64(),
                solving.as_secs_f64(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_stage_ends_once() {
        let mut times = UnderWay::new();
        let mut ended = Vec::new();
        for (stage, fraction) in [
            (Stage::Mesh, 0.0),
            (Stage::Mesh, 0.5),
            (Stage::Mesh, 1.0),
            (Stage::Mesh, 1.0),
            (Stage::Assembly, 0.0),
            (Stage::Assembly, 0.3),
            // Left without its last report.
            (Stage::Factorisation, 0.0),
            (Stage::Factorisation, 1.0),
            // Whole at its first one.
            (Stage::Solve, 1.0),
            (Stage::Recovery, 0.0),
        ] {
            ended.extend(times.ended(stage, fraction));
        }
        assert_eq!(
            ended,
            [
                "before Mesh",
                "Mesh",
                "before Assembly",
                "Assembly",
                "Factorisation",
                "before Solve",
                "before Recovery",
            ]
        );
    }
}
