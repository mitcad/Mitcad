// SPDX-License-Identifier: MIT
//! Threads that mate (mitcad#6575): an external and an internal thread on
//! one line whose spans overlap, whether their nominal parameters agree,
//! and the ring in which their bodies overlap by design (a tapped hole is
//! bored at the thread's minor diameter while a cosmetic external thread
//! keeps its face at the major diameter). One of the two may be modelled
//! (mitcad#6703): it is compared by its nominal size, and its teeth lie in
//! the same ring; two modelled threads are left to their geometry. The
//! `interference` query excuses that ring and nothing else. Nominal
//! agreement only: tolerance classes, engagement and strength are not
//! assessed.
//!
//! The threads come from `document/cosmetic_threads.rs`.

use serde::{Deserialize, Serialize};

use crate::analysis::Ring;
use crate::datum::Vec3;
use crate::features::{NominalThread, ThreadStandard, thread_table};
use crate::topo::FaceName;
use crate::transform::Transform;
use mitcad_vec3::{add_scaled, cross, distance, dot, norm, sub, unit};

/// How far apart the axes of two threads may lie along their common span,
/// mm: the geometric tolerance by which a linked design's faces are found
/// again (`document/linked_faces.rs`).
pub const COAXIAL: f64 = 0.01;

/// How far the two axes may lean from each other, radians: over a common
/// span of ten millimetres as much as [`COAXIAL`].
pub const COAXIAL_ANGLE: f64 = 1e-3;

/// Diameters and pitches closer than this are the same, mm: less than the
/// rounding of an inch size written in millimetres to three places, and a
/// fifth of the least step between two standard pitches.
pub const SAME_SIZE: f64 = 1e-3;

/// The shortest common span that counts, mm: threads that only touch end to
/// end do not mate.
const LEAST_SPAN: f64 = 1e-3;

/// The profile of a modelled thread as it was cut (mitcad#6703).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModeledProfile {
    /// The diameters of its crest and its root, its radial clearance with
    /// them.
    pub crest: f64,
    pub root: f64,
    /// Diameters of its own leave more material than its size's basic
    /// profile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adds_material: bool,
}

/// A thread resolved on a body, in the body's coordinates (a
/// placed one in the design's).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedThread {
    /// The name of the feature that made it, in the design it is made in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub designation: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class: String,
    /// The standard whose profile it follows: its own, a custom thread's
    /// basis.
    pub basis: ThreadStandard,
    /// Its basic major and minor diameters and its pitch, mm.
    pub major: f64,
    pub minor: f64,
    pub pitch: f64,
    pub starts: u32,
    pub right_handed: bool,
    /// It tapers along its face.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tapers: bool,
    pub internal: bool,
    /// The ends of its threaded span on its axis.
    pub start: Vec3,
    pub end: Vec3,
    /// The span with the end chamfers its Thread feature made, and with
    /// what counts of other cones at its ends (`document/thread_ends.rs`).
    pub reach_start: Vec3,
    pub reach_end: Vec3,
    /// The diameter of the face it is on.
    #[serde(default)]
    pub face_diameter: f64,
    /// A modelled thread's profile; None for a cosmetic one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modeled: Option<ModeledProfile>,
    /// How far it runs into a cone at one of its ends could not be
    /// measured: that cone is not in its reach.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub end_unknown: bool,
    /// Its faces in a linked design's record: by their places in the
    /// body's face order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<u32>,
    /// The faces of a modelled thread's grooves, likewise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grooves: Vec<u32>,
    /// Its faces by name in the document it was resolved in: a tapering
    /// one's cone, which takes the place of the face it was cut from
    /// (mitcad#6756), and the face it threads; not kept.
    #[serde(skip)]
    pub on: Vec<FaceName>,
    /// The names of its grooves' faces there; not kept.
    #[serde(skip)]
    pub on_grooves: Vec<FaceName>,
}

// Its numbers are a design's, all finite.
impl Eq for ResolvedThread {}

impl ResolvedThread {
    /// The thread moved with its body; None where the body is scaled, its
    /// size then not the thread's any more. (A mirrored body's thread keeps
    /// its hand, as the threads query's copies do.)
    pub fn placed(&self, transform: &Transform) -> Option<Self> {
        if !transform.is_orthogonal() {
            return None;
        }
        let mut placed = self.clone();
        for point in placed.points_mut() {
            *point = transform.apply_point(*point);
        }
        Some(placed)
    }

    /// Its points, to move them.
    pub(crate) fn points_mut(&mut self) -> [&mut Vec3; 4] {
        [
            &mut self.start,
            &mut self.end,
            &mut self.reach_start,
            &mut self.reach_end,
        ]
    }

    /// Whether its nominal parameters can be compared: the standard whose
    /// profile it follows is known.
    pub fn is_comparable(&self) -> bool {
        self.basis != ThreadStandard::Custom
    }

    /// What its fit is judged by.
    pub fn nominal(&self) -> NominalThread {
        NominalThread {
            basis: self.basis,
            major: self.major,
            pitch: self.pitch,
            starts: self.starts,
            right_handed: self.right_handed,
        }
    }

    /// The radius its body reaches to where it is widest (an external
    /// thread's major), or is bored to where it is narrowest (an internal
    /// one's minor): along a taper pipe thread's cone (mitcad#6756) at its
    /// large or its deep end.
    fn limit_radius(&self) -> f64 {
        let straight = self.facing(if self.internal {
            self.minor
        } else {
            self.major
        }) / 2.0;
        if !self.tapers {
            return straight;
        }
        let Ok(data) = thread_table::lookup(self.basis, &self.designation) else {
            return straight;
        };
        let (Some((major, minor, _)), Some(taper)) = (data.taper_start(self.internal), data.taper)
        else {
            return straight;
        };
        let grown = distance(self.reach_start, self.reach_end) * taper.per_length / 2.0;
        if self.internal {
            minor / 2.0 - grown
        } else {
            major / 2.0 + grown
        }
    }

    /// The diameter of the thread where its material is nearest its mate's:
    /// `nominal`, or the one it was made at where that is the same size
    /// ([`SAME_SIZE`]: a bore given to four places). A diameter made
    /// further off does not count.
    fn facing(&self, nominal: f64) -> f64 {
        let made = [
            Some(self.face_diameter),
            self.modeled.map(|modeled| modeled.crest),
        ];
        made.into_iter()
            .flatten()
            .filter(|made| (made - nominal).abs() <= SAME_SIZE)
            .fold(nominal, |facing, made| {
                if self.internal {
                    facing.min(made)
                } else {
                    facing.max(made)
                }
            })
    }

    /// Its designation with its hand and starts where they are not the
    /// usual ones: `M10x1.5`, `M10x1.5 LH`, `10x4 2-start`.
    pub fn text(&self) -> String {
        let mut text = self.designation.clone();
        // (A multi-start trapezoidal designation says its starts.)
        if self.starts > 1 && !text.contains('(') {
            text.push_str(&format!(" {}-start", self.starts));
        }
        if !self.right_handed {
            text.push_str(" LH");
        }
        text
    }

    /// [`ResolvedThread::text`] with its class: `M10x1.5 6g`.
    pub fn text_with_class(&self) -> String {
        let class = self.class.trim();
        if class.is_empty() {
            return self.text();
        }
        let mut text = self.designation.clone();
        text.push(' ');
        text.push_str(class);
        text.push_str(
            self.text()
                .strip_prefix(&self.designation)
                .unwrap_or_default(),
        );
        text
    }
}

/// Why a thread of a body could not be compared (mitcad#6575).
///
/// A modelled thread's only counts beside a cosmetic one (mitcad#6703).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadProblem {
    /// Its feature could not be built.
    Failed,
    /// Its face is no longer on the body, or no cylinder any more.
    FaceGone,
    /// A linked design whose threads are not known: linked before they were
    /// recorded.
    NotRead,
    /// The design of a part made with options could not be read for its
    /// threads.
    PartNotRead,
    /// Its body is placed scaled.
    Scaled,
    /// A modelled thread that is there and cannot be measured, or is no
    /// longer where it was made.
    ModeledGone,
    /// A pattern's copy of a modelled thread, at another size.
    Resized,
}

impl ThreadProblem {
    /// The problem in words, with the way out.
    pub fn text(self) -> &'static str {
        match self {
            Self::Failed => {
                "Threads were not compared: a thread of these bodies could not be built. \
                 Repair it in the timeline."
            }
            Self::FaceGone => {
                "Threads were not compared: the face of a thread of these bodies cannot be found. \
                 Choose the thread's face again."
            }
            Self::NotRead => {
                "Threads were not compared: the threads of a linked design are not known yet. \
                 Use Update Link."
            }
            Self::PartNotRead => {
                "Threads were not compared: the threads of a part made with options could not \
                 be read."
            }
            Self::Scaled => "Threads were not compared: a body with a thread is placed scaled.",
            Self::ModeledGone => {
                "Threads were not compared: a modeled thread of these bodies could not be measured."
            }
            Self::Resized => {
                "Threads were not compared: a pattern made a modeled thread of these bodies at \
                 another size."
            }
        }
    }
}

/// A nominal parameter in which two threads differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadParameter {
    Profile,
    MajorDiameter,
    Pitch,
    Starts,
    Hand,
}

impl ThreadParameter {
    /// The parameter in a message.
    pub fn word(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::MajorDiameter => "diameter",
            Self::Pitch => "pitch",
            Self::Starts => "starts",
            Self::Hand => "hand",
        }
    }
}

/// What two mating threads are to each other.
#[derive(Debug, Clone, PartialEq)]
pub enum MateStatus {
    /// Their nominal parameters agree: the ring their bodies overlap in by
    /// design.
    Matching(Ring),
    /// They differ in these.
    Mismatching(Vec<ThreadParameter>),
    /// They cannot be compared.
    Unsupported(Unsupported),
}

/// Why two threads that mate are not compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsupported {
    /// The standard whose profile one of them follows is not known.
    UnknownProfile,
    /// A modelled thread whose own diameters add material (mitcad#6703).
    OwnDiameters,
}

impl Unsupported {
    /// The reason in words.
    pub fn text(self) -> &'static str {
        match self {
            Self::UnknownProfile => "The profile of one of these threads is not known.",
            Self::OwnDiameters => {
                "The modeled thread's own diameters leave more material than its size has, so \
                 its overlap is not excused."
            }
        }
    }
}

/// What a threaded joint says when a cone at the end of one of its threads
/// could not be counted (mitcad#6703, [`ResolvedThread::end_unknown`]).
pub const END_UNKNOWN: &str = "The overlap at the countersink or chamfer of a thread is listed: how \
                               far the thread runs into it could not be measured.";

/// Whether an outside thread's profile goes into an inside one's: the
/// same, or, as pipe practice has it (mitcad#6756), a taper `R` or a
/// parallel `G` in the parallel `Rp`.
fn profile_fits(outside: ThreadStandard, inside: ThreadStandard) -> bool {
    outside == inside
        || (inside == ThreadStandard::IsoParallel
            && matches!(
                outside,
                ThreadStandard::IsoTaper | ThreadStandard::Whitworth
            ))
}

/// The nominal parameters in which an outside and an inside thread do not
/// fit; none when they do. Classes and designations are labels only.
pub fn differing(a: &NominalThread, b: &NominalThread) -> Vec<ThreadParameter> {
    let apart = |a: f64, b: f64| (a - b).abs() > SAME_SIZE;
    [
        (ThreadParameter::Profile, !profile_fits(a.basis, b.basis)),
        (ThreadParameter::MajorDiameter, apart(a.major, b.major)),
        (ThreadParameter::Pitch, apart(a.pitch, b.pitch)),
        (ThreadParameter::Starts, a.starts != b.starts),
        (ThreadParameter::Hand, a.right_handed != b.right_handed),
    ]
    .into_iter()
    .filter_map(|(parameter, differs)| differs.then_some(parameter))
    .collect()
}

/// What an external and an internal thread, both in the same coordinates,
/// are to each other; None when they do not mate: not one external and one
/// internal, not on one line (either way along it, from any origin on it),
/// with no common threaded span, or both modelled, whose overlap is their
/// geometry's.
pub fn mate(external: &ResolvedThread, internal: &ResolvedThread) -> Option<MateStatus> {
    if external.internal
        || !internal.internal
        || (external.modeled.is_some() && internal.modeled.is_some())
    {
        return None;
    }
    let axis = unit(sub(internal.end, internal.start))?;
    let other = unit(sub(external.end, external.start))?;
    let lean = norm(cross(axis, other));
    if lean > COAXIAL_ANGLE {
        return None;
    }
    let along = |point: Vec3| dot(sub(point, internal.start), axis);
    let length = distance(internal.start, internal.end);
    // A span of the external thread within the internal one's.
    let within = |a: Vec3, b: Vec3| {
        let (a, b) = (along(a), along(b));
        (a.min(b).max(0.0), a.max(b).min(length))
    };
    let (from, to) = within(external.start, external.end);
    if to - from <= LEAST_SPAN {
        return None;
    }
    // How far the external axis lies off the internal one at a place along
    // it.
    let off = |t: f64| {
        let on_other = (t - along(external.start)) / dot(other, axis);
        distance(
            add_scaled(external.start, other, on_other),
            add_scaled(internal.start, axis, t),
        )
    };
    if off(from).max(off(to)) > COAXIAL {
        return None;
    }
    if !external.is_comparable() || !internal.is_comparable() {
        return Some(MateStatus::Unsupported(Unsupported::UnknownProfile));
    }
    let differs = differing(&external.nominal(), &internal.nominal());
    if !differs.is_empty() {
        return Some(MateStatus::Mismatching(differs));
    }
    let adds = |thread: &ResolvedThread| thread.modeled.is_some_and(|own| own.adds_material);
    if adds(external) || adds(internal) {
        return Some(MateStatus::Unsupported(Unsupported::OwnDiameters));
    }
    // The ring from the internal minor to the external major diameter over
    // what both threads cover, the cones at their ends that count with it
    // (mitcad#6703). The axes' distance and lean widen it, each by no more
    // than it is. Taper threads overlap between their cones, whose limits
    // the ring takes: no part has material between its cone and the ring's
    // wall there.
    let covers = |thread: &ResolvedThread| {
        let (a, b) = (along(thread.reach_start), along(thread.reach_end));
        (a.min(b), a.max(b))
    };
    let (outside, inside) = (covers(external), covers(internal));
    let (from, to) = (outside.0.max(inside.0), outside.1.min(inside.1));
    let apart = off(from).max(off(to));
    let outer = external.limit_radius();
    let tilt = outer * lean;
    Some(MateStatus::Matching(Ring {
        origin: add_scaled(internal.start, axis, from - tilt),
        axis,
        length: to - from + 2.0 * tilt,
        inner: (internal.limit_radius() - apart).max(0.0),
        outer: outer + apart,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m10(internal: bool, from: f64, to: f64) -> ResolvedThread {
        ResolvedThread {
            name: "Thread1".to_owned(),
            designation: "M10x1.5".to_owned(),
            class: if internal { "6H" } else { "6g" }.to_owned(),
            basis: ThreadStandard::IsoMetric,
            major: 10.0,
            minor: 8.3762,
            pitch: 1.5,
            starts: 1,
            right_handed: true,
            tapers: false,
            internal,
            start: [0.0, 0.0, from],
            end: [0.0, 0.0, to],
            reach_start: [0.0, 0.0, from],
            reach_end: [0.0, 0.0, to],
            face_diameter: if internal { 8.3762 } else { 10.0 },
            modeled: None,
            end_unknown: false,
            faces: Vec::new(),
            grooves: Vec::new(),
            on: Vec::new(),
            on_grooves: Vec::new(),
        }
    }

    fn ring(status: Option<MateStatus>) -> Ring {
        match status {
            Some(MateStatus::Matching(ring)) => ring,
            other => panic!("not matching: {other:?}"),
        }
    }

    fn mismatch(status: Option<MateStatus>) -> Vec<ThreadParameter> {
        match status {
            Some(MateStatus::Mismatching(differs)) => differs,
            other => panic!("not mismatching: {other:?}"),
        }
    }

    #[test]
    fn matching_threads_share_the_ring_over_their_common_span() {
        let hole = m10(true, 0.0, 5.0);
        for rod in [m10(false, -15.0, 2.0), m10(false, 2.0, -15.0)] {
            let ring = ring(mate(&rod, &hole));
            assert!((ring.length - 2.0).abs() < 1e-9 && ring.origin[2].abs() < 1e-9);
            assert!((ring.inner - 4.1881).abs() < 1e-9 && (ring.outer - 5.0).abs() < 1e-9);
        }
    }

    #[test]
    fn the_external_end_chamfer_counts_within_the_internal_span_only() {
        let mut rod = m10(false, -10.613, 7.613);
        rod.reach_start = [0.0, 0.0, -11.5];
        rod.reach_end = [0.0, 0.0, 8.5];
        let ring = ring(mate(&rod, &m10(true, 0.0, 8.0)));
        assert!((ring.length - 8.0).abs() < 1e-9);
        // A chamfer alone in the hole is no engaged thread.
        assert_eq!(mate(&rod, &m10(true, 7.7, 20.0)), None);
    }

    #[test]
    fn threads_apart_do_not_mate() {
        let hole = m10(true, 0.0, 5.0);
        // The rod beside the line, tilted by a degree, past the hole, and
        // two of a kind.
        let mut beside = m10(false, -15.0, 5.0);
        for point in beside.points_mut() {
            point[0] += 0.5;
        }
        assert_eq!(mate(&beside, &hole), None);
        let turn = Transform::rotation([0.0, 0.0, 2.5], [1.0, 0.0, 0.0], 1f64.to_radians());
        let tilted = m10(false, -15.0, 5.0).placed(&turn.unwrap()).unwrap();
        assert_eq!(mate(&tilted, &hole), None);
        assert_eq!(mate(&m10(false, 5.0, 25.0), &hole), None);
        assert_eq!(mate(&hole, &hole), None);
        assert_eq!(mate(&m10(false, 0.0, 5.0), &m10(false, 0.0, 5.0)), None);
    }

    #[test]
    fn a_small_offset_widens_the_ring_by_no_more_than_it_is() {
        let mut rod = m10(false, -15.0, 5.0);
        for point in rod.points_mut() {
            point[0] += 0.004;
        }
        let ring = ring(mate(&rod, &m10(true, 0.0, 5.0)));
        assert!((ring.outer - 5.004).abs() < 1e-9 && (ring.inner - 4.1841).abs() < 1e-9);
    }

    #[test]
    fn differing_parameters_are_named_and_labels_are_not() {
        let hole = m10(true, 0.0, 5.0);
        let rod = m10(false, -15.0, 5.0);
        let fine = ResolvedThread {
            designation: "M10x1".to_owned(),
            pitch: 1.0,
            ..rod.clone()
        };
        assert_eq!(mismatch(mate(&fine, &hole)), [ThreadParameter::Pitch]);
        let left = ResolvedThread {
            right_handed: false,
            ..rod.clone()
        };
        assert_eq!(mismatch(mate(&left, &hole)), [ThreadParameter::Hand]);
        let other = ResolvedThread {
            basis: ThreadStandard::Unified,
            major: 9.525,
            starts: 2,
            ..rod.clone()
        };
        assert_eq!(
            mismatch(mate(&other, &hole)),
            [
                ThreadParameter::Profile,
                ThreadParameter::MajorDiameter,
                ThreadParameter::Starts
            ]
        );
        // Another designation and class, and an inch size's rounding.
        let named = ResolvedThread {
            designation: "ROD-A".to_owned(),
            class: "4h".to_owned(),
            major: 10.0004,
            ..rod
        };
        ring(mate(&named, &hole));
    }

    #[test]
    fn a_profile_that_is_not_known_is_not_compared() {
        let own = ResolvedThread {
            basis: ThreadStandard::Custom,
            ..m10(false, -15.0, 5.0)
        };
        assert_eq!(
            mate(&own, &m10(true, 0.0, 5.0)),
            Some(MateStatus::Unsupported(Unsupported::UnknownProfile))
        );
    }

    fn modelled(mut thread: ResolvedThread, adds_material: bool) -> ResolvedThread {
        let (crest, root) = if thread.internal {
            (thread.minor, thread.major)
        } else {
            (thread.major, thread.minor)
        };
        thread.modeled = Some(ModeledProfile {
            crest,
            root,
            adds_material,
        });
        thread
    }

    #[test]
    fn one_modelled_thread_mates_as_a_cosmetic_one_and_two_do_not() {
        let (rod, hole) = (m10(false, -15.0, 5.0), m10(true, 0.0, 5.0));
        let plain = ring(mate(&rod, &hole));
        assert_eq!(ring(mate(&modelled(rod.clone(), false), &hole)), plain);
        assert_eq!(ring(mate(&rod, &modelled(hole.clone(), false))), plain);
        assert_eq!(mate(&modelled(rod, false), &modelled(hole, false)), None);
    }

    #[test]
    fn own_diameters_that_add_material_are_not_excused_and_differences_still_told() {
        let hole = m10(true, 0.0, 5.0);
        let rod = modelled(m10(false, -15.0, 5.0), true);
        assert_eq!(
            mate(&rod, &hole),
            Some(MateStatus::Unsupported(Unsupported::OwnDiameters))
        );
        let fine = ResolvedThread { pitch: 1.0, ..rod };
        assert_eq!(mismatch(mate(&fine, &hole)), [ThreadParameter::Pitch]);
    }

    #[test]
    fn the_ring_runs_over_what_both_threads_reach() {
        // A countersink up to 5 past a thread to 3.688: with a rod through
        // it all, and with one that ends before the cone does.
        let mut hole = m10(true, 0.0, 3.688);
        hole.reach_end = [0.0, 0.0, 5.0];
        let through = ring(mate(&m10(false, -15.0, 5.0), &hole));
        assert!((through.length - 5.0).abs() < 1e-9);
        let short = ring(mate(&m10(false, -15.0, 4.0), &hole));
        assert!((short.length - 4.0).abs() < 1e-9);
        // The cones alone are no engaged thread.
        assert_eq!(mate(&m10(false, 4.0, 20.0), &hole), None);
    }

    #[test]
    fn a_bore_given_to_four_places_is_the_threads_own() {
        let mut hole = m10(true, 0.0, 5.0);
        hole.minor = 8.376_202_4;
        let found = ring(mate(&m10(false, 0.0, 5.0), &hole));
        assert!((found.inner - 4.1881).abs() < 1e-12);
        // A bore a tenth wider does not move the ring.
        hole.face_diameter = 8.5;
        let found = ring(mate(&m10(false, 0.0, 5.0), &hole));
        assert!((found.inner - 4.188_101_2).abs() < 1e-12);
    }

    /// A pipe thread of 1/2 in (mitcad#6756).
    fn half_inch(basis: ThreadStandard, internal: bool, from: f64, to: f64) -> ResolvedThread {
        let letter = match basis {
            ThreadStandard::IsoTaper => "R",
            ThreadStandard::IsoParallel => "Rp",
            _ => "G",
        };
        let designation = format!("{letter} 1/2");
        let data = thread_table::lookup(basis, &designation).unwrap();
        ResolvedThread {
            designation,
            basis,
            major: data.major,
            minor: data.minor,
            pitch: data.pitch,
            ..m10(internal, from, to)
        }
    }

    #[test]
    fn a_taper_and_a_parallel_pipe_thread_go_into_the_parallel_inside_one() {
        let inside = half_inch(ThreadStandard::IsoParallel, true, 0.0, 15.0);
        let parallel = half_inch(ThreadStandard::Whitworth, false, -5.0, 13.0);
        let ring_of = ring(mate(&parallel, &inside));
        assert!((ring_of.length - 13.0).abs() < 1e-9);
        assert!((ring_of.outer - parallel.major / 2.0).abs() < 1e-9);
        // A taper one's body widens towards its shoulder: the ring reaches
        // to where it is widest.
        let taper = ResolvedThread {
            tapers: true,
            ..half_inch(ThreadStandard::IsoTaper, false, 0.0, 16.0)
        };
        let wide = ring(mate(&taper, &inside)).outer;
        let data = thread_table::lookup(ThreadStandard::IsoTaper, "R 1/2").unwrap();
        let (start, _, _) = data.taper_start(false).unwrap();
        assert!((wide - (start / 2.0 + 16.0 / 32.0)).abs() < 1e-9);
        // Another size, and a metric thread, do not.
        assert_eq!(
            mismatch(mate(&m10(false, -5.0, 13.0), &inside))[0],
            ThreadParameter::Profile
        );
        let wrong = half_inch(ThreadStandard::IsoTaper, true, 0.0, 15.0);
        assert_eq!(
            mismatch(mate(&parallel, &wrong)),
            [ThreadParameter::Profile]
        );
    }

    #[test]
    fn a_thread_is_named_with_its_class_hand_and_starts() {
        let mut thread = m10(false, 0.0, 5.0);
        assert_eq!(thread.text_with_class(), "M10x1.5 6g");
        thread.right_handed = false;
        assert_eq!(thread.text(), "M10x1.5 LH");
        assert_eq!(thread.text_with_class(), "M10x1.5 6g LH");
        thread.class.clear();
        thread.starts = 2;
        assert_eq!(thread.text_with_class(), "M10x1.5 2-start LH");
    }

    #[test]
    fn a_scaled_body_has_no_placed_thread() {
        let thread = m10(false, 0.0, 5.0);
        assert!(
            thread
                .placed(&Transform::scale([0.0; 3], [2.0; 3]))
                .is_none()
        );
        let moved = thread
            .placed(&Transform::translation([1.0, 0.0, 0.0]))
            .unwrap();
        assert_eq!(moved.reach_end, [1.0, 0.0, 5.0]);
    }
}
