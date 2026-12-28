// SPDX-License-Identifier: MIT
//! How far a thread reaches past the ends of its threaded span
//! (mitcad#6703), for the `interference` query: along a cone that adjoins
//! the span's end on the same axis and opens away from the thread (a
//! countersink, a chamfer), read on the body itself, whatever feature made
//! it. All of a chamfer its own Thread feature made counts (the span's
//! `reach_start` and `reach_end` have it already, `document/threads.rs`);
//! of any other cone the part within a pitch. On a modelled thread a cone
//! counts only as far as the grooves run into it: a flat end does not, and
//! a run-out stopped short by material ends there. How far they run is read
//! on the grooves' faces, so it is what was cut, not what was asked for.

use crate::analysis::EndCone;
use crate::kernel::{Axis, Cylinder, Kernel};
use crate::thread_mates::ResolvedThread;
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;
use mitcad_vec3::{add_scaled, distance, dot, sub, unit};

/// How far two places along an axis may be apart and still be one, mm.
pub(super) const NEAR: f64 = 1e-3;

/// An end of a threaded span, by places along the thread's axis.
#[derive(Debug, Clone, Copy)]
struct End {
    /// Where the span ends here, and at its other end.
    at: f64,
    other: f64,
    /// Out of the thread: 1 up the axis, -1 down it.
    side: f64,
    radius: f64,
    pitch: f64,
    /// Of a modelled thread.
    grooves: Option<Grooves>,
}

/// A modelled thread's grooves at an end.
#[derive(Debug, Clone, Copy)]
struct Grooves {
    /// The radii of its crest and root.
    crest: f64,
    root: f64,
    /// How far they go towards that end; None where that is not known.
    to: Option<f64>,
}

/// Where a span ends, and how far the thread reaches there.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reach {
    end: f64,
    reach: f64,
    /// A cone adjoins, and how far the grooves run into it is not known.
    unknown: bool,
}

impl End {
    /// The end settled with the `cones` on the thread's axis.
    fn settled(&self, cones: &[EndCone]) -> Reach {
        // Out of the thread from a place.
        let out = |from: f64, to: f64| (to - from) * self.side;
        let to = self.grooves.and_then(|grooves| grooves.to);
        let adjoins = |cone: &&EndCone| {
            // A crest off its face meets the cone that far from where the
            // face did.
            let off = self
                .grooves
                .map_or(0.0, |grooves| (grooves.crest - self.radius).abs());
            let near = out(cone.junction, cone.near);
            out(cone.junction, cone.far) > 0.0
                && near >= -NEAR
                && near <= off / cone.slope + NEAR
                // At the end; or a cone that took the thread's end after it
                // was modelled, nothing of its grooves past it.
                && (out(self.at, cone.junction).abs() <= NEAR
                    || (out(cone.junction, self.at) > 0.0
                        && out(self.other, cone.junction) > 0.0
                        && to.is_some_and(|to| out(cone.far, to) <= NEAR)))
        };
        let cone = cones
            .iter()
            .filter(adjoins)
            .min_by(|a, b| out(self.at, a.junction).total_cmp(&out(self.at, b.junction)));
        let Some(cone) = cone else {
            // The body ends sooner than the thread was cut.
            let end = match to {
                Some(to) if out(to, self.at) > NEAR && out(self.other, to) > 0.0 => to,
                _ => self.at,
            };
            return Reach {
                end,
                reach: end,
                unknown: false,
            };
        };
        let most = out(cone.junction, cone.far).min(self.pitch);
        let covered = match self.grooves {
            None => Some(most),
            Some(Grooves { to: None, .. }) => None,
            Some(Grooves {
                root, to: Some(to), ..
            }) => {
                // Where the grooves' roots leave the cone they are through
                // it: past that nothing of it lies in the thread.
                let through = (root - self.radius).abs() / cone.slope;
                let run = out(cone.junction, to);
                Some(if run + NEAR >= most.min(through) {
                    most
                } else {
                    run.max(0.0)
                })
            }
        };
        Reach {
            end: cone.junction,
            reach: cone.junction + self.side * covered.unwrap_or(0.0),
            unknown: covered.is_none(),
        }
    }
}

/// Settles the ends of `thread`, on a body of shape `shape`. A tapering
/// thread, which is compared with none, stays as it is.
pub(super) fn settle<K: Kernel>(kernel: &K, shape: &K::Shape, thread: &mut ResolvedThread) {
    let Some(direction) = unit(sub(thread.end, thread.start)).filter(|_| !thread.tapers) else {
        return;
    };
    let axis = Axis {
        origin: thread.start,
        direction,
    };
    let cylinder = Cylinder {
        axis,
        radius: thread.face_diameter / 2.0,
        length: distance(thread.start, thread.end),
        internal: thread.internal,
    };
    let Ok(cones) = kernel.end_cones(shape, &cylinder) else {
        thread.end_unknown = true;
        return;
    };
    let span = thread.modeled.as_ref().and_then(|_| {
        let grooves = pieces_on(kernel, shape, &thread.on_grooves);
        kernel.faces_along(shape, &grooves, &axis).ok().flatten()
    });
    for high in [false, true] {
        let (end, reach) = if high {
            (thread.end, thread.reach_end)
        } else {
            (thread.start, thread.reach_start)
        };
        // Its own chamfer, all of it.
        if distance(end, reach) > NEAR {
            continue;
        }
        let place = End {
            at: if high { cylinder.length } else { 0.0 },
            other: if high { 0.0 } else { cylinder.length },
            side: if high { 1.0 } else { -1.0 },
            radius: cylinder.radius,
            pitch: thread.pitch,
            grooves: thread.modeled.as_ref().map(|modeled| Grooves {
                crest: modeled.crest / 2.0,
                root: modeled.root / 2.0,
                to: span.map(|[low, high_end]| if high { high_end } else { low }),
            }),
        };
        let settled = place.settled(&cones);
        thread.end_unknown |= settled.unknown;
        let end = add_scaled(axis.origin, direction, settled.end);
        let reach = add_scaled(axis.origin, direction, settled.reach);
        if high {
            (thread.end, thread.reach_end) = (end, reach);
        } else {
            (thread.start, thread.reach_start) = (end, reach);
        }
    }
}

/// Ends a cosmetic thread a design elsewhere gave where a feature after it
/// cut its face shorter: from the body as it came in, `made`, with the thread
/// `before`, to `now`, where `moved` took it since.
pub(super) fn cut_short<K: Kernel>(
    kernel: &K,
    (made, now): (&K::Shape, &K::Shape),
    (before, moved): (&ResolvedThread, &Transform),
    thread: &mut ResolvedThread,
) {
    let Some(direction) = unit(sub(thread.end, thread.start)).filter(|_| !thread.tapers) else {
        return;
    };
    let Some(direction_before) = unit(sub(before.end, before.start)) else {
        return;
    };
    let axis = Axis {
        origin: thread.start,
        direction,
    };
    let axis_before = Axis {
        origin: before.start,
        direction: direction_before,
    };
    let along = |shape: &K::Shape, faces: &[FaceName], axis: &Axis| {
        let faces = pieces_on(kernel, shape, faces);
        kernel.faces_along(shape, &faces, axis).ok().flatten()
    };
    let (Some(was), Some(is)) = (
        along(made, &before.on, &axis_before),
        along(now, &thread.on, &axis),
    ) else {
        return;
    };
    let place = |point: [f64; 3]| dot(sub(point, axis.origin), direction);
    // Where the ends of the face as it was are now.
    let was = was.map(|at| {
        let end = add_scaled(axis_before.origin, direction_before, at);
        place(moved.apply_point(end))
    });
    let (low, high) = (is[0], is[1]);
    if low > was[0] + NEAR && low > place(thread.reach_start) + NEAR && low < place(thread.end) {
        let start = low.max(0.0);
        thread.reach_start = add_scaled(axis.origin, direction, start);
        thread.start = thread.reach_start;
    }
    let length = distance(axis.origin, thread.end);
    if high < was[1] - NEAR && high < place(thread.reach_end) - NEAR && high > 0.0 {
        thread.reach_end = add_scaled(axis.origin, direction, high.min(length));
        thread.end = thread.reach_end;
    }
}

/// The names on a shape of the faces `faces` and of their pieces, by their
/// full names: a copy of a piece has the piece's number inside its own name
/// (`F7:inst1(F3:thread(F3:hole0.wall)#2)`). A face given by a piece's
/// number is that piece ([`is_piece_of`]).
pub(super) fn pieces_on<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    faces: &[FaceName],
) -> Vec<FaceName> {
    if faces.is_empty() {
        return Vec::new();
    }
    let mut names = names_on(kernel, shape);
    names.retain(|name| faces.iter().any(|face| is_piece_of(name, face)));
    names
}

/// The names of all the faces of a shape.
pub(super) fn names_on<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<FaceName> {
    let names = kernel.face_name_lists(shape).or_else(|_| {
        kernel
            .faces(shape)
            .map(|faces| faces.into_iter().map(|face| face.names).collect())
    });
    names
        .unwrap_or_default()
        .iter()
        .flatten()
        .filter_map(|name| name.parse::<FaceName>().ok())
        .collect()
}

/// Whether `name` is the face `face` or a piece of it: the same names from
/// the outside in, each a piece of the other's where that has a number. (Two
/// threads on two pieces of one face, `F4:thread(F2:side(c1)#0)` and
/// `F4:thread(F2:side(c1)#1)`, stay apart.)
pub(super) fn is_piece_of(name: &FaceName, face: &FaceName) -> bool {
    name.feature == face.feature
        && name.role == face.role
        && name.split.starts_with(&face.split)
        && match (&name.key, &face.key) {
            (Some(RoleKey::Face(name)), Some(RoleKey::Face(face))) => is_piece_of(name, face),
            (name, face) => name == face,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M10x1.5's bore from 0 to 3.688 with a countersink of 11 mm at 90
    /// degrees past it.
    const BORE: f64 = 4.1881;
    const JUNCTION: f64 = 5.0 - (5.5 - BORE);

    fn sink() -> EndCone {
        EndCone {
            junction: JUNCTION,
            near: JUNCTION,
            far: 5.0,
            slope: 1.0,
        }
    }

    fn bore_end(to: Option<Option<f64>>) -> End {
        End {
            at: JUNCTION,
            other: 0.0,
            side: 1.0,
            radius: BORE,
            pitch: 1.5,
            grooves: to.map(|to| Grooves {
                crest: BORE,
                root: 5.0,
                to,
            }),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_countersink_counts_within_a_pitch() {
        let whole = bore_end(None).settled(&[sink()]);
        assert!(close(whole.end, JUNCTION) && close(whole.reach, 5.0));
        // A long shallow one, down the axis: 6.5 of 8 to 0.
        let shaft = End {
            at: 8.0,
            other: 20.0,
            side: -1.0,
            radius: 5.0,
            pitch: 1.5,
            grooves: None,
        };
        let taper = EndCone {
            junction: 8.0,
            near: 8.0,
            far: 0.0,
            slope: 0.0125,
        };
        assert!(close(shaft.settled(&[taper]).reach, 6.5));
    }

    #[test]
    fn a_cone_away_from_the_end_does_not_count() {
        // The thread ends before the bore does.
        let mut end = bore_end(None);
        end.at = 2.0;
        let settled = end.settled(&[sink()]);
        assert!(close(settled.end, 2.0) && close(settled.reach, 2.0));
        // A step between the bore and the cone.
        let mut apart = sink();
        apart.near = JUNCTION + 0.5;
        assert!(close(bore_end(None).settled(&[apart]).reach, JUNCTION));
        // The cone of the other end.
        let other = EndCone {
            junction: JUNCTION,
            near: JUNCTION,
            far: 1.0,
            slope: 1.0,
        };
        assert!(close(bore_end(None).settled(&[other]).reach, JUNCTION));
    }

    #[test]
    fn grooves_count_as_far_as_they_run_into_the_cone() {
        // Out through it: their roots leave it at 4.5.
        let through = JUNCTION + 5.0 - BORE;
        let settled = bore_end(Some(Some(through))).settled(&[sink()]);
        assert!(close(settled.reach, 5.0) && !settled.unknown);
        // Flat at the junction, and stopped after 0.3 mm.
        assert!(close(
            bore_end(Some(Some(JUNCTION))).settled(&[sink()]).reach,
            JUNCTION
        ));
        assert!(close(
            bore_end(Some(Some(JUNCTION + 0.3)))
                .settled(&[sink()])
                .reach,
            JUNCTION + 0.3
        ));
        // Not known: none of it, and said.
        let unknown = bore_end(Some(None)).settled(&[sink()]);
        assert!(unknown.unknown && close(unknown.reach, JUNCTION));
        // Without a cone nothing needs to be known.
        assert!(!bore_end(Some(None)).settled(&[]).unknown);
    }

    #[test]
    fn a_modelled_thread_ends_where_it_was_cut_off() {
        // Cut square at 3, and by a cone after it was modelled over 5 mm.
        assert!(close(bore_end(Some(Some(3.0))).settled(&[]).end, 3.0));
        let mut end = bore_end(Some(Some(JUNCTION + 5.0 - BORE)));
        end.at = 5.0;
        let settled = end.settled(&[sink()]);
        assert!(close(settled.end, JUNCTION) && close(settled.reach, 5.0));
        // A cone inside a thread that goes on past it ends nothing.
        let mut long = bore_end(Some(Some(20.0)));
        long.at = 20.0;
        assert!(close(long.settled(&[sink()]).end, 20.0));
        // A run-out past the end of the span does not extend it.
        assert!(close(
            bore_end(Some(Some(JUNCTION + 1.0))).settled(&[]).reach,
            JUNCTION
        ));
    }

    #[test]
    fn a_piece_of_a_face_is_known_by_its_name() {
        let is =
            |name: &str, face: &str| is_piece_of(&name.parse().unwrap(), &face.parse().unwrap());
        assert!(is("F4:thread(F2:side(c1))#3", "F4:thread(F2:side(c1))"));
        assert!(is(
            "F7:inst1(F4:thread(F2:side(c1)#1)#3)",
            "F7:inst1(F4:thread(F2:side(c1)))"
        ));
        assert!(is("F4:thread(F2:side(c1)#1)#3", "F4:thread(F2:side(c1)#1)"));
        assert!(!is(
            "F4:thread(F2:side(c1)#0)#3",
            "F4:thread(F2:side(c1)#1)"
        ));
        assert!(!is("F4:thread(F2:side(c2))", "F4:thread(F2:side(c1))"));
        assert!(!is("F4:low_thread(F2:side(c1))", "F4:thread(F2:side(c1))"));
    }

    #[test]
    fn a_crest_off_its_face_meets_the_cone_further_out() {
        // 0.1 mm of radial clearance: the crest is wider than the bore was.
        let mut end = bore_end(Some(Some(JUNCTION + 5.1 - BORE)));
        end.grooves = Some(Grooves {
            crest: BORE + 0.1,
            root: 5.1,
            to: Some(JUNCTION + 5.1 - BORE),
        });
        let mut cone = sink();
        cone.near = JUNCTION + 0.1;
        assert!(close(end.settled(&[cone]).reach, 5.0));
    }
}
