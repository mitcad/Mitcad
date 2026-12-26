// SPDX-License-Identifier: MIT
//! How long each stage of a study's solve took, on standard error as it
//! ends, when `MITCAD_SOLVE_STAGES` is set (mitcad#6544): which part of a
//! slow solve to look at. The mesher's own parts are `MITCAD_MESH_STAGES`'.

use std::sync::Mutex;
use std::time::Instant;

use mitcad_fea::{IncrementEnd, Stage};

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

/// The times of one solve's stages; nothing without the variable.
pub(crate) struct StageTimes(Option<Mutex<UnderWay>>);

impl StageTimes {
    pub(crate) fn from_environment() -> Self {
        let wanted = std::env::var_os("MITCAD_SOLVE_STAGES").is_some_and(|v| !v.is_empty());
        Self(wanted.then(|| Mutex::new(UnderWay::new())))
    }

    /// The solve reports `fraction` of `stage` done.
    pub(crate) fn reached(&self, stage: Stage, fraction: f64) {
        if let Some(Ok(mut under_way)) = self.0.as_ref().map(Mutex::lock)
            && let Some(label) = under_way.ended(stage, fraction)
        {
            under_way.say(&label);
        }
    }

    /// An increment of a nonlinear solve has ended: what its time went into
    /// (mitcad#7009).
    pub(crate) fn increment(&self, ended: &IncrementEnd) {
        if self.0.is_some() {
            eprintln!(
                "solve stage: increment to {:.4} % of the load, {} iterations: elements {:.1} s, linear solver {:.1} s",
                100.0 * ended.to,
                ended.iterations,
                ended.elements.as_secs_f64(),
                ended.solver.as_secs_f64(),
            );
        }
    }
}

impl Drop for StageTimes {
    /// What came after the last stage: the results kept.
    fn drop(&mut self) {
        if let Some(Ok(mut under_way)) = self.0.as_ref().map(Mutex::lock)
            && let Some(last) = under_way.stage
        {
            under_way.say(&format!("after {last:?}"));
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
