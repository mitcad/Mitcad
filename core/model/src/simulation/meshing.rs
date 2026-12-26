// SPDX-License-Identifier: MIT
//! How far a job is with meshing its bodies (mitcad#6747), for the user who
//! waits: the bodies done, and what the mesher is doing to the one under
//! way. A single body may take minutes, so the count of finished bodies
//! alone would say nothing until the end. Read from any thread while
//! others mesh.

use std::sync::{Mutex, MutexGuard, PoisonError};

use mitcad_tetmesh::MeshControl;
pub use mitcad_tetmesh::MeshStep;

/// A body being meshed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyMeshing {
    /// Its name in the study.
    pub name: String,
    /// What the mesher is doing to it; none in a stage without words.
    pub step: Option<MeshStep>,
    /// The step's round from 1, 0 where it does not count.
    pub round: u32,
}

/// How far a job's meshing is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshingProgress {
    /// The bodies to mesh; 0 before it is known.
    pub bodies: usize,
    /// How many of them are done.
    pub done: usize,
    /// The first in the study's order of those being meshed.
    pub body: Option<BodyMeshing>,
}

impl MeshingProgress {
    /// The bodies done of all, 0 to 1.
    pub fn fraction(&self) -> f64 {
        if self.bodies == 0 {
            0.0
        } else {
            self.done as f64 / self.bodies as f64
        }
    }
}

#[derive(Debug, Default)]
struct State {
    bodies: usize,
    done: usize,
    /// The bodies being meshed by their places in the job, in that order.
    running: Vec<(usize, String, MeshControl)>,
}

/// The bodies a job meshes, each with its own control under the job's.
#[derive(Debug, Default)]
pub struct Meshing {
    control: MeshControl,
    state: Mutex<State>,
}

impl Meshing {
    pub fn new() -> Self {
        Self::default()
    }

    /// The control every body's comes from.
    pub fn control(&self) -> &MeshControl {
        &self.control
    }

    /// Stops the bodies being meshed soon after, and those not begun.
    pub fn cancel(&self) {
        self.control.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.control.is_cancelled()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// So many bodies are to be meshed now, none of them done.
    pub fn begin(&self, bodies: usize) {
        *self.state() = State {
            bodies,
            ..State::default()
        };
    }

    /// The body at `place` is meshed from here on: with the control given.
    pub fn start(&self, place: usize, name: &str) -> MeshControl {
        let control = self.control.for_body();
        let mut state = self.state();
        let at = state.running.partition_point(|(p, _, _)| *p < place);
        state
            .running
            .insert(at, (place, name.to_owned(), control.clone()));
        control
    }

    /// The body at `place` is done, meshed or refused; said again, it
    /// counts once.
    pub fn finish(&self, place: usize) {
        let mut state = self.state();
        let before = state.running.len();
        state.running.retain(|(p, _, _)| *p != place);
        let finished = before - state.running.len();
        state.done += finished;
    }

    pub fn progress(&self) -> MeshingProgress {
        let state = self.state();
        MeshingProgress {
            bodies: state.bodies,
            done: state.done,
            body: state.running.first().map(|(_, name, control)| {
                let step = control.step();
                BodyMeshing {
                    name: name.clone(),
                    step: step.map(|(step, _)| step),
                    round: step.map_or(0, |(_, round)| round),
                }
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_bodies_count_and_the_first_under_way_is_named() {
        let meshing = Meshing::new();
        assert_eq!(meshing.progress(), MeshingProgress::default());
        assert_eq!(meshing.progress().fraction(), 0.0);
        meshing.begin(3);
        let names = |meshing: &Meshing| meshing.progress().body.map(|b| b.name);
        assert_eq!(names(&meshing), None);
        meshing.start(4, "Lid");
        meshing.start(1, "Base");
        assert_eq!(names(&meshing).as_deref(), Some("Base"));
        let body = meshing.progress().body.unwrap();
        assert_eq!((body.step, body.round), (Some(MeshStep::Surface), 0));
        // The second done before the first, and said twice.
        meshing.finish(4);
        meshing.finish(4);
        assert_eq!(meshing.progress().done, 1);
        assert_eq!(names(&meshing).as_deref(), Some("Base"));
        meshing.finish(1);
        meshing.start(5, "Pin");
        meshing.finish(5);
        assert_eq!(
            meshing.progress(),
            MeshingProgress {
                bodies: 3,
                done: 3,
                body: None
            }
        );
        assert_eq!(meshing.progress().fraction(), 1.0);
        // Meshed again, as a converging study does.
        meshing.begin(1);
        assert_eq!(meshing.progress().fraction(), 0.0);
    }

    #[test]
    fn a_cancel_stops_the_bodies_under_way_and_those_after() {
        let meshing = Meshing::new();
        meshing.begin(2);
        let first = meshing.start(0, "Base");
        meshing.cancel();
        assert!(meshing.is_cancelled() && first.is_cancelled());
        assert!(meshing.start(1, "Lid").is_cancelled());
    }
}
