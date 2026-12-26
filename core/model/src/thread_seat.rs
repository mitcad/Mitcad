// SPDX-License-Identifier: MIT
//! How deep two threaded ends stand in each other (mitcad#6756;
//! `reference/assemblies.md`, "Gap: joints of threaded ends"). A joint
//! whose origins are connection points on an outside and an inside thread
//! ([`crate::features::mount_thread`]) stands by both: its Gap is the
//! distance from the inside end's rim out to the outside end's shoulder.
//! An outside end without a shoulder (a pipe's cut thread) goes in by the
//! smaller of the two usable lengths; its Gap is what it stays out of that.
//!
//! The depth is worked out from the ends each time the joint is, so it
//! follows a size, a row or a component changed later. The joint's Z Offset
//! moves the part on from there, as it does without threads; measured from
//! picked geometry it gives the depth itself, and the ends then have none
//! to give.
//!
//! What the threads then are to each other is told, never refused
//! ([`SeatNote`]).
//!
//! Opposite a threaded end an ordinary body may stand, a hole or a pipe's
//! end (mitcad#6920): what it offers is read from the body
//! ([`crate::thread_bore`]) and has no thread where the hole is plain.

use std::sync::Arc;

use crate::assembly::inverse;
use crate::datum::Vec3;
use crate::features::geom_ref::GeomRef;
use crate::features::joint::{MountSpec, evaluated_mount_of};
use crate::features::{
    FeatureDef, FeatureEntry, MountThread, MountThreadSide, OffsetFrom, ThreadStandard,
};
use crate::joints::{OffsetGeo, plain_offset};
use crate::parameters::Parameters;
use crate::thread_mates::{ThreadParameter, differing};
use crate::transform::Transform;

/// Lengths closer than this are the same, mm.
const SAME: f64 = 1e-6;

/// One side of a joint that is on a threaded end.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadedEnd {
    pub thread: MountThread,
    /// The free end of an outside thread along the frame's z when the
    /// frame gives it (a shaft's height).
    tip: Option<f64>,
    /// The connection point's frame in its component.
    frame: Transform,
    /// The diameter of a hole or a round end of an ordinary body without a
    /// thread (mitcad#6920), mm.
    plain: Option<f64>,
}

/// The connection point a joint's origin is on, with its values: a joint
/// origin of the design, or the one on a derived part's frame of that name.
/// None for other geometry and for a point without a thread.
pub(crate) fn threaded_point(
    features: &[Arc<FeatureEntry>],
    params: &Parameters,
    geometry: &GeomRef,
) -> Option<MountSpec> {
    let entry = features.iter().find(|entry| match geometry {
        GeomRef::Datum(uid) => entry.uid == *uid,
        GeomRef::Mount { .. } => {
            matches!(&entry.def, FeatureDef::JointOrigin(def) if def.geometry == *geometry)
        }
        _ => false,
    })?;
    let FeatureDef::JointOrigin(def) = &entry.def else {
        return None;
    };
    def.mount.as_ref()?.thread.as_ref()?;
    evaluated_mount_of(&entry.name, def, params, features)?.ok()
}

impl ThreadedEnd {
    /// A connection point's threaded end, its frame at `frame`; None
    /// without a thread.
    pub fn of(spec: &MountSpec, frame: Transform) -> Option<Self> {
        Some(Self {
            thread: spec.thread.clone()?,
            tip: spec.height_mm(),
            frame,
            plain: None,
        })
    }

    /// What an ordinary body offers (mitcad#6920), its places along `frame`;
    /// `plain` its diameter where it has no thread.
    pub(crate) fn on_body(
        thread: MountThread,
        tip: Option<f64>,
        frame: Transform,
        plain: Option<f64>,
    ) -> Self {
        Self {
            thread,
            tip,
            frame,
            plain,
        }
    }

    fn length(&self) -> f64 {
        self.thread.length_mm().unwrap_or(0.0)
    }

    /// An inside end's rim along its frame's z.
    pub fn rim(&self) -> f64 {
        self.thread.rim_mm().unwrap_or(0.0)
    }

    /// Its place `along` its frame's z, and that z, in the coordinates of
    /// the joint's origin frame `local`; None where the origin was moved off
    /// the thread's axis or tilted.
    fn in_origin(&self, local: &Transform, along: f64) -> Option<(f64, f64)> {
        let into = inverse(local).after(&self.frame);
        let [x, y, z] = into.apply_point([0.0, 0.0, along]);
        let way = into.apply_vector([0.0, 0.0, 1.0])[2];
        let on_axis = x.abs() <= SAME && y.abs() <= SAME && way.abs() >= 1.0 - SAME;
        on_axis.then_some((z, way.signum()))
    }

    /// The point `along` its frame's z, in its component.
    fn point(&self, along: f64) -> Vec3 {
        self.frame.apply_point([0.0, 0.0, along])
    }
}

/// What a joint's two threaded ends are to each other where it puts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatNote {
    /// The Gap is larger than the length the threads share.
    Apart,
    /// The outside thread begins past the end of the inside one.
    Beyond,
    /// The two ends point the same way.
    SameWay,
    /// The outside end reaches the bottom of the inside thread.
    Bottom,
    /// The threads are of different sizes or profiles.
    Size,
    /// Of one size, with different pitches.
    Pitch,
    /// One is right-handed, the other left-handed.
    Hand,
    /// Their numbers of starts differ.
    Starts,
    /// A plain hole or round end of another diameter than the thread is for
    /// (mitcad#6920).
    Diameter,
    /// The outside end reaches the bottom of a plain hole.
    Floor,
    /// The Gap holds the end out of a plain hole.
    Out,
}

impl SeatNote {
    /// The note as a person reads it.
    pub fn text(self) -> &'static str {
        match self {
            Self::Apart => {
                "The threads no longer meet: the gap is larger than the length they share. \
                 Give a smaller Gap."
            }
            Self::Beyond => {
                "The threads do not meet: the outside thread begins past the end of the inside \
                 thread. Give a larger Gap."
            }
            Self::SameWay => {
                "The threads do not meet: the two ends point the same way. Turn Flip on or off."
            }
            Self::Bottom => {
                "The outside end reaches the bottom of the inside thread. Give a larger Gap or \
                 use a shorter thread."
            }
            Self::Size => {
                "The two threads do not fit together: their sizes or profiles differ. Choose \
                 parts of the same thread size."
            }
            Self::Pitch => {
                "The two threads do not fit together: their pitches differ. Choose parts of the \
                 same pitch."
            }
            Self::Hand => {
                "The two threads do not fit together: one is right-handed and the other \
                 left-handed."
            }
            Self::Starts => "The two threads do not fit together: their numbers of starts differ.",
            Self::Diameter => {
                "The thread does not fit here: it is made for another diameter. Choose a size \
                 that fits."
            }
            Self::Floor => {
                "The threaded end reaches the bottom of the hole. Give a larger Gap or choose a \
                 deeper hole."
            }
            Self::Out => {
                "The threaded end no longer goes in: the gap is larger than its length. Give a \
                 smaller Gap."
            }
        }
    }

    /// Its name in the queries' answers.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Apart => "apart",
            Self::Beyond => "beyond",
            Self::SameWay => "same_way",
            Self::Bottom => "bottom",
            Self::Size => "size",
            Self::Pitch => "pitch",
            Self::Hand => "hand",
            Self::Starts => "starts",
            Self::Diameter => "diameter",
            Self::Floor => "floor",
            Self::Out => "out",
        }
    }
}

/// Where a joint's two threaded ends stand.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadSeat {
    /// Whether origin A is the outside end.
    pub outside_a: bool,
    /// The joint's Gap, or the ends' default without one, mm.
    pub gap: f64,
    /// The outside end's default gap, else the inside end's, else 0.
    pub default_gap: f64,
    /// What the seat adds to the joint's Z Offset along the joint's axis.
    pub shift: f64,
    /// From the rim out to the shoulder with the joint's Z Offset, mm.
    pub open: f64,
    /// The length the two threads share there, mm.
    pub engagement: f64,
    pub notes: Vec<SeatNote>,
}

/// The ends' default gap.
fn default_gap(outside: &ThreadedEnd, inside: &ThreadedEnd) -> f64 {
    outside
        .thread
        .gap_mm()
        .or(inside.thread.gap_mm())
        .unwrap_or(0.0)
}

/// What the nominal sizes of the two threads say of their fit; none when
/// they fit or one is not known.
fn fit(outside: &MountThread, inside: &MountThread) -> Option<SeatNote> {
    let (outside, inside) = (outside.nominal()?, inside.nominal()?);
    // (Without a basis there is no profile to compare.)
    if [outside.basis, inside.basis].contains(&ThreadStandard::Custom) {
        return None;
    }
    let differs = differing(&outside, &inside);
    let has = |parameter| differs.contains(&parameter);
    if has(ThreadParameter::Profile) || has(ThreadParameter::MajorDiameter) {
        Some(SeatNote::Size)
    } else if has(ThreadParameter::Pitch) {
        Some(SeatNote::Pitch)
    } else if has(ThreadParameter::Hand) {
        Some(SeatNote::Hand)
    } else if has(ThreadParameter::Starts) {
        Some(SeatNote::Starts)
    } else {
        None
    }
}

/// What a plain hole or round end of a body says of its fit with the
/// thread of the other end (mitcad#6920); none when it fits or is not
/// known.
fn plain_fit(outside: &ThreadedEnd, inside: &ThreadedEnd) -> Option<SeatNote> {
    let (thread, diameter, internal) = match (outside.plain, inside.plain) {
        (_, Some(d)) => (&outside.thread, d, true),
        (Some(d), None) => (&inside.thread, d, false),
        (None, None) => return None,
    };
    (crate::thread_bore::thread_goes(thread, diameter, internal) == Some(false))
        .then_some(SeatNote::Diameter)
}

/// Where a joint between the ends `a` and `b` stands, whose origin frames
/// (in their components) are `local_a` and `local_b`: with the joint's Flip,
/// its own `gap` and its Z Offset. None unless one end is outside and the
/// other inside, both along the joint's axis.
pub fn seat(
    (a, local_a): (&ThreadedEnd, &Transform),
    (b, local_b): (&ThreadedEnd, &Transform),
    flip: bool,
    gap: Option<f64>,
    offset: f64,
) -> Option<ThreadSeat> {
    let outside_a = match (a.thread.side, b.thread.side) {
        (MountThreadSide::Outside, MountThreadSide::Inside) => true,
        (MountThreadSide::Inside, MountThreadSide::Outside) => false,
        _ => return None,
    };
    let (outside, inside) = if outside_a { (a, b) } else { (b, a) };
    let gap_default = default_gap(outside, inside);
    let gap = gap.unwrap_or(gap_default);
    // Along the outside end's z: where its thread ends, and what comes
    // against the rim (without a shoulder, the place that lets the thread
    // in by the smaller usable length).
    let (long, deep) = (outside.length(), inside.length());
    let (stop, tip) = match outside.thread.shoulder_mm() {
        Some(shoulder) => (shoulder, outside.tip.unwrap_or(shoulder + long)),
        None => {
            let tip = outside.tip.unwrap_or(0.0);
            // (A plain hole that goes through has no thread to end it.)
            let open = inside.plain.is_some() && inside.thread.through;
            (tip - if open { long } else { long.min(deep) }, tip)
        }
    };
    let rim = inside.rim();
    let (place_a, place_b) = if outside_a { (stop, rim) } else { (rim, stop) };
    let (_, way_a) = a.in_origin(local_a, place_a)?;
    let (_, way_b) = b.in_origin(local_b, place_b)?;
    // The way each end points along the joint's axis (side b's z).
    let way_a = if flip { -way_a } else { way_a };
    let (out_of_inside, out_of_outside) = if outside_a {
        (way_b, way_a)
    } else {
        (way_a, way_b)
    };
    // How a move of side a along the joint's axis opens the joint: towards
    // where the inside end points, or away from it when that end is a.
    let opens = if outside_a {
        out_of_inside
    } else {
        -out_of_inside
    };
    let point = |point: Vec3| OffsetGeo {
        point,
        normal: None,
        axis: None,
    };
    // The distance from b's stop to a's along the axis is the gap; on the
    // axis itself Angle turns nothing.
    let shift = plain_offset(
        opens * gap,
        2,
        &point(a.point(place_a)),
        local_a,
        &point(b.point(place_b)),
        local_b,
        0.0,
        flip,
    )
    .ok()?;
    let open = gap + opens * offset;
    // Into the inside end from its rim: where the outside thread is.
    let end = tip - stop - open;
    let begin = end - long;
    let engagement = (end.min(deep) - begin.max(0.0)).max(0.0);
    let mut notes = Vec::new();
    let mut engagement_now = engagement;
    // A plain hole or round end has no thread to meet.
    let plain = outside.plain.is_some() || inside.plain.is_some();
    if out_of_inside * out_of_outside > 0.0 {
        engagement_now = 0.0;
        notes.push(SeatNote::SameWay);
    } else if plain {
        if end <= SAME {
            notes.push(SeatNote::Out);
        } else if !inside.thread.through && end > deep + SAME {
            notes.push(SeatNote::Floor);
        }
    } else if begin >= deep - SAME {
        notes.push(SeatNote::Beyond);
    } else if engagement <= SAME {
        notes.push(SeatNote::Apart);
    } else if !inside.thread.through && end > deep + SAME {
        notes.push(SeatNote::Bottom);
    }
    notes.extend(fit(&outside.thread, &inside.thread));
    notes.extend(plain_fit(outside, inside));
    Some(ThreadSeat {
        outside_a,
        gap,
        default_gap: gap_default,
        shift,
        open,
        engagement: engagement_now,
        notes,
    })
}

/// Whether the ends give a joint its depth: not when its Z Offset is
/// measured from picked geometry, which then does.
pub(crate) fn gives_depth(offset_from: &OffsetFrom) -> bool {
    offset_from.offset.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::joint::{MountKind, MountText, MountValue};

    fn end(side: MountThreadSide, designation: &str, length: f64, stop: Option<f64>) -> MountSpec {
        let (name, kind) = match side {
            MountThreadSide::Outside => ("out", MountKind::Shaft),
            MountThreadSide::Inside => ("in", MountKind::Hole),
        };
        let mut spec = MountSpec::new(name, kind);
        let place = stop.map(MountValue::Number);
        let (shoulder, rim) = match side {
            MountThreadSide::Outside => (place, None),
            MountThreadSide::Inside => (None, place),
        };
        spec.thread = Some(MountThread {
            side,
            features: Vec::new(),
            standard: None,
            designation: Some(MountText::Name(designation.to_owned())),
            major: None,
            pitch: None,
            right_handed: true,
            starts: 1,
            length: MountValue::Number(length),
            shoulder,
            rim,
            through: false,
            gap: None,
        });
        spec.check().unwrap();
        spec
    }

    fn outside(designation: &str, length: f64, shoulder: Option<f64>) -> ThreadedEnd {
        let spec = end(MountThreadSide::Outside, designation, length, shoulder);
        ThreadedEnd::of(&spec, Transform::IDENTITY).unwrap()
    }

    fn inside(designation: &str, length: f64, rim: f64) -> ThreadedEnd {
        let spec = end(MountThreadSide::Inside, designation, length, Some(rim));
        ThreadedEnd::of(&spec, Transform::IDENTITY).unwrap()
    }

    fn stand(a: &ThreadedEnd, b: &ThreadedEnd, gap: Option<f64>, offset: f64) -> ThreadSeat {
        let at = Transform::IDENTITY;
        seat((a, &at), (b, &at), true, gap, offset).unwrap()
    }

    #[test]
    fn the_shoulder_stands_the_gap_off_the_rim_whichever_side_it_is_on() {
        // The outside end's frame at its tip, the inside one's at its floor.
        let plug = outside("R 1/2", 10.0, Some(-10.0));
        for deep in [10.0, 13.0] {
            let socket = inside("Rp 1/2", deep, deep);
            for gap in [0.0, 2.5] {
                // The shoulder in the socket's frame: shift + 10 (flipped).
                let on = stand(&plug, &socket, Some(gap), 0.0);
                assert!((on.shift + 10.0 - (deep + gap)).abs() < 1e-9, "{on:?}");
                assert!(on.outside_a && on.notes.is_empty(), "{on:?}");
                assert!((on.engagement - (10.0 - gap)).abs() < 1e-9);
                // The socket put onto the plug: its rim at shift - deep, the
                // plug's shoulder at -10.
                let onto = stand(&socket, &plug, Some(gap), 0.0);
                assert!((onto.shift - deep + 10.0 - gap).abs() < 1e-9, "{onto:?}");
                assert!(!onto.outside_a && onto.notes.is_empty());
            }
        }
    }

    #[test]
    fn an_end_without_a_shoulder_goes_in_by_the_smaller_length() {
        let pipe = outside("R 1/2", 13.0, None);
        for (deep, goes_in) in [(10.0, 10.0), (13.0, 13.0), (16.0, 13.0)] {
            let on = stand(&pipe, &inside("Rp 1/2", deep, 0.0), None, 0.0);
            // The tip's depth below the rim.
            assert!((-on.shift - goes_in).abs() < 1e-9, "{deep}: {on:?}");
            assert!((on.engagement - goes_in).abs() < 1e-9);
            assert!(on.notes.is_empty(), "{on:?}");
        }
    }

    #[test]
    fn the_default_gap_is_the_outside_ends_then_the_inside_ones() {
        let mut plug = outside("R 1/2", 10.0, Some(-10.0));
        let mut socket = inside("Rp 1/2", 13.0, 0.0);
        assert_eq!(stand(&plug, &socket, None, 0.0).gap, 0.0);
        socket.thread.gap = Some(MountValue::Number(1.0));
        assert_eq!(stand(&plug, &socket, None, 0.0).gap, 1.0);
        plug.thread.gap = Some(MountValue::Number(2.0));
        assert_eq!(stand(&plug, &socket, None, 0.0).gap, 2.0);
        let given = stand(&plug, &socket, Some(0.0), 0.0);
        assert_eq!((given.gap, given.default_gap), (0.0, 2.0));
        // Z Offset moves on from there.
        assert_eq!(stand(&plug, &socket, None, 1.5).open, 3.5);
    }

    #[test]
    fn the_notes_say_what_the_threads_are_to_each_other() {
        let notes = |a: &ThreadedEnd, b: &ThreadedEnd, gap| stand(a, b, Some(gap), 0.0).notes;
        let plug = outside("R 1/2", 10.0, Some(0.0));
        let socket = inside("Rp 1/2", 13.0, 0.0);
        assert!(notes(&plug, &socket, 9.0).is_empty());
        assert_eq!(notes(&plug, &socket, 10.0), [SeatNote::Apart]);
        // Past the bottom, but not in a thread that goes through.
        let long = outside("R 1/2", 13.0, Some(0.0));
        let mut shallow = inside("Rp 1/2", 10.0, 0.0);
        assert_eq!(notes(&long, &shallow, 0.0), [SeatNote::Bottom]);
        assert!(notes(&long, &shallow, 3.0).is_empty());
        shallow.thread.through = true;
        assert!(notes(&long, &shallow, 0.0).is_empty());
        // The fit: G and R in Rp, not another size, pitch or hand.
        assert!(notes(&outside("G 1/2", 10.0, Some(0.0)), &socket, 0.0).is_empty());
        assert_eq!(
            notes(&outside("R 3/4", 10.0, Some(0.0)), &socket, 0.0),
            [SeatNote::Size]
        );
        let nut = inside("M10x1.5", 13.0, 0.0);
        assert_eq!(
            notes(&outside("M10x1", 10.0, Some(0.0)), &nut, 0.0),
            [SeatNote::Pitch]
        );
        let mut left = outside("M10x1.5", 10.0, Some(0.0));
        left.thread.right_handed = false;
        assert_eq!(notes(&left, &nut, 0.0), [SeatNote::Hand]);
        // Unflipped, both point the same way.
        let at = Transform::IDENTITY;
        let same = seat((&plug, &at), (&socket, &at), false, None, 0.0).unwrap();
        assert_eq!(same.notes, [SeatNote::SameWay]);
    }

    #[test]
    fn two_outside_ends_and_an_origin_off_the_axis_have_no_gap() {
        let plug = outside("R 1/2", 10.0, Some(0.0));
        let socket = inside("Rp 1/2", 13.0, 0.0);
        let at = Transform::IDENTITY;
        assert_eq!(seat((&plug, &at), (&plug, &at), true, None, 0.0), None);
        let aside = Transform::translation([1.0, 0.0, 0.0]);
        assert_eq!(seat((&plug, &aside), (&socket, &at), true, None, 0.0), None);
        // An origin turned over on the thread (Place Component's Flip)
        // still stands by its shoulder.
        let over = crate::joints::shifted_alignment(0.0, [0.0; 3], true);
        let turned = seat((&plug, &over), (&socket, &at), false, None, 0.0).unwrap();
        assert!(
            turned.shift.abs() < 1e-9 && turned.notes.is_empty(),
            "{turned:?}"
        );
    }
}
