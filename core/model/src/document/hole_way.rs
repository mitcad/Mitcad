// SPDX-License-Identifier: MIT
//! What a hole asks of what is placed in it (mitcad#6920;
//! `reference/linked-designs.md`, "The size by the hole"): the thread it
//! has, else its diameter, for [`Document::size_by_hole`].
//!
//! The hole is the bore, not a counterbore's or a countersink's rim: a click
//! on either finds the wall after it on the hole's axis.
//!
//! - A **pin** asks for the diameter alone, and so does a **bore** (a press
//!   end) of the round end it goes onto.
//! - A **pipe's end** asks for the thread of the hole it goes in, or of the
//!   round end it goes onto, else for that wall's diameter.
//! - A **screw** goes on past the part it was placed on. Its way is followed
//!   along the axis from the side its head is on, through the holes in line
//!   in every shown body: the first thread whose outside diameter goes
//!   through the holes before it is the screw's; without one the narrowest
//!   hole says how large it may be.
//!
//! The way ends where the next hole does not count as behind the last: where
//! solid material lies between them, or where they are further apart than
//! the narrowest hole so far is wide. What a screw clamps lies closer: a
//! gasket or the clearance a weld nut or a clip is held with is thinner than
//! the screw. A washer or a spacer is a hole in line itself. A thread that
//! happens to be on the same axis elsewhere in a machine is a frame's width
//! away.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::Document;
use super::ModelError;
use super::components::InstanceView;
use super::mount_ends::RoundEdge;
use super::mount_setup::MOUNT_TOLERANCE;
use super::mounts::MountInput;
use crate::assembly::inverse;
use crate::features::joint::MountKind;
use crate::features::{MountThread, MountThreadSide};
use crate::ids::BodyUid;
use crate::kernel::{BoundingBox, Kernel};
use crate::thread_bore::{
    Design, Line, NEAR, RoundFace, SEAT_DEPTH, Wall, bore, round_faces, run_from, walls_among,
};

/// A counterbore is shallower than it is wide, for a pin and a screw: what
/// is deeper is the hole itself.
const COUNTERBORE_DEPTH: f64 = 1.0;

/// What is placed in the hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Goes {
    Pin,
    /// A bore without a thread, onto a round end.
    Bore,
    /// A pipe's end: an outside one into a hole, an inside one onto a round
    /// end.
    Pipe(MountThreadSide),
    Screw,
}

impl Goes {
    /// Whether it goes into a hole, not onto a round end.
    pub fn into_hole(self) -> bool {
        !matches!(self, Self::Bore | Self::Pipe(MountThreadSide::Inside))
    }

    /// Whether the diameter alone counts, no thread.
    fn plain(self) -> bool {
        matches!(self, Self::Pin | Self::Bore)
    }
}

/// What the hole asks for.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum HoleIs {
    /// Its thread, and the diameter of the wall it is on when known.
    Threaded(Box<MountThread>, Option<f64>),
    Plain(f64),
}

/// Where the hole that set the size is: its occurrence's path name (empty:
/// the design's own body) and its body's name, or its mount frame's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoleFrom {
    pub occurrence: String,
    pub name: String,
}

/// A hole read for a placement.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HoleFound {
    pub hole: HoleIs,
    pub from: Option<HoleFrom>,
}

/// A body's box, its round faces and its round edges, for its shape's
/// version.
pub(super) struct Rounds {
    version: u128,
    bounds: Option<BoundingBox>,
    pub faces: OnceLock<Vec<RoundFace>>,
    pub edges: OnceLock<Vec<RoundEdge>>,
}

/// The [`Rounds`] of the bodies asked about: a side cache, so that a pointer
/// moving over holes measures no body twice.
#[derive(Default)]
struct RoundBodies(Mutex<HashMap<BodyUid, Arc<Rounds>>>);

/// A wall in the way, by its depth along the axis from where the component
/// goes in.
struct Step {
    from: f64,
    to: f64,
    diameter: f64,
    thread: Option<MountThread>,
    /// The instance it is on, by its place in the list looked through.
    on: usize,
}

/// A shown body the axis runs through, with the axis in its coordinates.
struct OnAxis<'a, S> {
    view: &'a InstanceView,
    shape: &'a S,
    line: Line,
    walls: Vec<Wall>,
}

/// Whether a line passes through a box, `slack` wider on every side.
fn meets(line: &Line, bounds: &BoundingBox, slack: f64) -> bool {
    let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
    for i in 0..3 {
        let (min, max) = (bounds.min[i] - slack, bounds.max[i] + slack);
        let (at, along) = (line.origin[i], line.along[i]);
        if along.abs() < 1e-12 {
            if at < min || at > max {
                return false;
            }
            continue;
        }
        let (a, b) = ((min - at) / along, (max - at) / along);
        low = low.max(a.min(b));
        high = high.min(a.max(b));
    }
    low <= high
}

/// A screw's way through the walls `steps`, those before others first:
/// the thread it goes to, else the narrowest hole, each with its step.
/// `closed` tells whether solid material lies between two depths; `narrow`
/// is the diameter of the hole's mount frame when it gives one.
fn screw_way(
    steps: &[Step],
    narrow: Option<f64>,
    closed: impl Fn(f64, f64) -> bool,
) -> Option<(usize, HoleIs)> {
    let mut narrowest = narrow.unwrap_or(f64::INFINITY);
    let mut found: Option<(usize, HoleIs)> = None;
    let mut reached = 0.0;
    for (i, step) in steps.iter().enumerate() {
        let gap = step.from - reached;
        if gap > narrowest.min(step.diameter) + NEAR || (gap > NEAR && closed(reached, step.from)) {
            break;
        }
        if let Some(thread) = &step.thread
            && let Some(size) = thread.nominal()
            && size.major <= narrowest + MOUNT_TOLERANCE
        {
            return Some((
                i,
                HoleIs::Threaded(Box::new(thread.clone()), Some(step.diameter)),
            ));
        }
        if step.diameter < narrowest || found.is_none() {
            narrowest = narrowest.min(step.diameter);
            found = Some((i, HoleIs::Plain(narrowest)));
        }
        reached = reached.max(step.to);
    }
    found
}

impl<K: Kernel> Document<K> {
    /// A body's box and round faces, measured once for its shape.
    pub(super) fn rounds(&self, body: BodyUid, shape: &K::Shape) -> Arc<Rounds> {
        let version = self.body_version(body).unwrap_or_default();
        let cache = self.side_cache::<RoundBodies>();
        let mut kept = cache
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(known) = kept.get(&body).filter(|known| known.version == version) {
            return Arc::clone(known);
        }
        let rounds = Arc::new(Rounds {
            version,
            bounds: self.kernel().bounding_box(shape).ok().flatten(),
            faces: OnceLock::new(),
            edges: OnceLock::new(),
        });
        kept.insert(body, Arc::clone(&rounds));
        rounds
    }

    /// What the hole (or the round end) picked by `input` asks of what
    /// `goes` there; None where the pick gives no diameter. Refused as
    /// [`Document::plan_mount`] refuses the pick.
    pub(super) fn hole_for(
        &self,
        input: &MountInput,
        label: &str,
        goes: Goes,
    ) -> Result<Option<HoleFound>, ModelError> {
        let internal = goes.into_hole();
        let kind = if internal {
            MountKind::Shaft
        } else {
            MountKind::Hole
        };
        let picked = self.hole_picked(input, label, kind)?;
        let of_frame = picked.frame.as_ref().map(|name| HoleFrom {
            occurrence: self.assembly().path_name(&picked.path),
            name: name.clone(),
        });
        // A mount frame says what its hole is: its thread, a pin's diameter.
        let frame_diameter = picked.diameter.filter(|_| picked.frame.is_some());
        if !goes.plain()
            && let Some(thread) = picked.thread
            && thread.nominal().is_some()
        {
            return Ok(Some(HoleFound {
                hole: HoleIs::Threaded(Box::new(thread), frame_diameter),
                from: of_frame,
            }));
        }
        if goes.plain()
            && let Some(diameter) = frame_diameter
        {
            return Ok(Some(HoleFound {
                hole: HoleIs::Plain(diameter),
                from: of_frame,
            }));
        }
        let views = self.instances();
        let here = |view: &InstanceView| match picked.body {
            Some(body) => view.body == body && view.path == picked.path,
            None => view.path == picked.path,
        };
        let kernel = self.kernel();
        let moves = self.body_steps();
        let mut bodies: Vec<OnAxis<'_, K::Shape>> = Vec::new();
        for view in views
            .iter()
            .filter(|view| here(view) || (goes == Goes::Screw && view.visible))
        {
            let Some(shape) = self.body_shape(view.body) else {
                continue;
            };
            if !view.transform.is_orthogonal() {
                continue;
            }
            let back = inverse(&view.transform);
            let Some(line) = Line::new(
                back.apply_point(picked.axis.origin),
                back.apply_vector(picked.axis.along),
            ) else {
                continue;
            };
            let rounds = self.rounds(view.body, shape);
            if rounds
                .bounds
                .as_ref()
                .is_some_and(|bounds| !meets(&line, bounds, MOUNT_TOLERANCE))
            {
                continue;
            }
            let faces = rounds
                .faces
                .get_or_init(|| round_faces(kernel, shape, moves.uneven(view.body)));
            bodies.push(OnAxis {
                view,
                shape,
                line,
                walls: walls_among(kernel, shape, faces, &line, internal),
            });
        }
        let design = Design {
            features: self.marker_features(),
            params: self.parameters(),
            sources: &self.state.library_sources,
            history: Some(self.body_history(&moves)),
        };
        let side = if internal {
            MountThreadSide::Inside
        } else {
            MountThreadSide::Outside
        };
        let named = |body: &OnAxis<'_, K::Shape>| HoleFrom {
            occurrence: body.view.path_name.clone(),
            name: body.view.name.clone(),
        };
        let found = match goes {
            Goes::Screw => {
                let mut steps: Vec<Step> = Vec::new();
                for (on, body) in bodies.iter().enumerate() {
                    // (Behind where the head is; what is in front is not in
                    // the way.)
                    for wall in body.walls.iter().filter(|wall| wall.from < -NEAR) {
                        let of = (kernel, body.shape, body.view.body);
                        steps.push(Step {
                            from: (-wall.to).max(0.0),
                            to: -wall.from,
                            diameter: wall.diameter(),
                            thread: design.thread_of(of, side, wall).map(|t| t.thread),
                            on,
                        });
                    }
                }
                steps.sort_by(|a, b| a.from.total_cmp(&b.from).then(a.to.total_cmp(&b.to)));
                let closed = |from: f64, to: f64| {
                    bodies.iter().any(|body| {
                        kernel
                            .segment_crossings(
                                body.shape,
                                body.line.point(-(from + NEAR / 2.0)),
                                body.line.point(-(to - NEAR / 2.0)),
                            )
                            .is_ok_and(|crossings| crossings.iter().any(|(_, enters)| *enters))
                    })
                };
                screw_way(&steps, frame_diameter, closed).map(|(i, hole)| HoleFound {
                    hole,
                    from: Some(named(&bodies[steps[i].on])),
                })
            }
            Goes::Pin | Goes::Bore | Goes::Pipe(_) => {
                let shallow = match goes {
                    Goes::Pipe(_) => SEAT_DEPTH,
                    _ => COUNTERBORE_DEPTH,
                };
                let mut threaded = None;
                let mut plain = None;
                for body in &bodies {
                    let run = run_from(&body.walls, NEAR);
                    let of = (kernel, body.shape, body.view.body);
                    if !goes.plain() && threaded.is_none() {
                        threaded = run.iter().find_map(|wall| {
                            let thread = design.thread_of(of, side, wall)?.thread;
                            thread.nominal()?;
                            Some(HoleFound {
                                hole: HoleIs::Threaded(Box::new(thread), Some(wall.diameter())),
                                from: Some(named(body)),
                            })
                        });
                    }
                    let wall = if internal {
                        bore(&run, shallow)
                    } else {
                        run.first()
                    };
                    if plain.is_none()
                        && let Some(wall) = wall
                    {
                        plain = Some(HoleFound {
                            hole: HoleIs::Plain(wall.diameter()),
                            from: Some(named(body)),
                        });
                    }
                }
                threaded.or_else(|| {
                    let framed = frame_diameter.map(|diameter| HoleFound {
                        hole: HoleIs::Plain(diameter),
                        from: of_frame.clone(),
                    });
                    framed.or(plain)
                })
            }
        };
        // Where the bodies tell nothing, what the pick itself is.
        Ok(found.or_else(|| {
            let diameter = picked.diameter?;
            let body = bodies.iter().find(|body| here(body.view)).map(named);
            Some(HoleFound {
                hole: HoleIs::Plain(diameter),
                from: of_frame.or(body),
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::joint::{MountText, MountValue};

    fn thread(designation: &str) -> MountThread {
        MountThread {
            side: MountThreadSide::Inside,
            features: Vec::new(),
            standard: None,
            designation: Some(MountText::Name(designation.to_owned())),
            major: None,
            pitch: None,
            right_handed: true,
            starts: 1,
            length: MountValue::Number(10.0),
            shoulder: None,
            rim: None,
            through: false,
            gap: None,
        }
    }

    fn step(from: f64, to: f64, diameter: f64, designation: Option<&str>) -> Step {
        Step {
            from,
            to,
            diameter,
            thread: designation.map(thread),
            on: 0,
        }
    }

    fn way(steps: &[Step]) -> (usize, Option<String>, f64) {
        let (i, hole) = screw_way(steps, None, |_, _| false).unwrap();
        match hole {
            HoleIs::Threaded(thread, d) => (
                i,
                thread.designation_name().map(str::to_owned),
                d.unwrap_or(0.0),
            ),
            HoleIs::Plain(d) => (i, None, d),
        }
    }

    #[test]
    fn a_screw_goes_to_the_first_thread_its_way_lets_it_reach() {
        let plate = || step(0.0, 10.0, 9.0, None);
        assert_eq!(way(&[plate()]), (0, None, 9.0));
        let into = |designation, bore| way(&[plate(), step(10.0, 25.0, bore, Some(designation))]);
        assert_eq!(into("M6", 5.0), (1, Some("M6".to_owned()), 5.0));
        // Larger than the hole before it: a hole like others.
        assert_eq!(into("M10", 8.5), (1, None, 8.5));
        // The picked hole's own.
        assert_eq!(
            way(&[step(0.0, 12.0, 6.8, Some("M8"))]),
            (0, Some("M8".to_owned()), 6.8)
        );
        // Through a counterbore.
        assert_eq!(
            way(&[step(0.0, 5.0, 15.0, None), step(5.0, 20.0, 9.0, None)]).2,
            9.0
        );
    }

    #[test]
    fn a_thread_far_off_or_behind_material_is_not_in_the_way() {
        let steps = |gap: f64| {
            [
                step(0.0, 10.0, 9.0, None),
                step(10.0 + gap, 30.0 + gap, 5.0, Some("M6")),
            ]
        };
        // A gasket's gap; more than the hole is wide.
        assert_eq!(way(&steps(2.0)).0, 1);
        assert_eq!(way(&steps(5.0)).0, 1);
        assert_eq!(way(&steps(40.0)), (0, None, 9.0));
        let (i, _) = screw_way(&steps(2.0), None, |from, to| from < 11.0 && to > 11.0).unwrap();
        assert_eq!(i, 0);
    }

    #[test]
    fn a_line_meets_a_box_it_runs_through() {
        let bounds = BoundingBox {
            min: [0.0, 0.0, 0.0],
            max: [10.0, 10.0, 5.0],
        };
        let line = |origin, along| Line::new(origin, along).unwrap();
        assert!(meets(
            &line([5.0, 5.0, 90.0], [0.0, 0.0, 1.0]),
            &bounds,
            0.01
        ));
        assert!(!meets(
            &line([15.0, 5.0, 90.0], [0.0, 0.0, 1.0]),
            &bounds,
            0.01
        ));
        assert!(meets(
            &line([-10.0, -10.0, 2.0], [1.0, 1.0, 0.0]),
            &bounds,
            0.01
        ));
        assert!(!meets(
            &line([-10.0, 2.0, 2.0], [1.0, 1.0, 0.0]),
            &bounds,
            0.01
        ));
    }
}
