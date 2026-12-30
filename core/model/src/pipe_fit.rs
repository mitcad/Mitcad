// SPDX-License-Identifier: MIT
//! What two pipe ends are to each other (mitcad#7161;
//! `reference/linked-designs.md`, "Pipe ends"): whether the ends of two
//! piping components ([`crate::features::mount_port`]) go together, and
//! where a joint puts them.
//!
//! - Threads go together as `thread_mates` compares them.
//! - A plain pipe end goes into a socket of its outside diameter. A press,
//!   a solder, a compression and a push-fit socket all take a plain pipe, so
//!   the end that goes in does not have to be made for the socket's way of
//!   joining; a socket weld's takes a butt weld's end as well.
//! - Butt welds stand against each other by their outside diameter; walls
//!   that differ are told.
//! - Flanges go together by their size, pressure class and standard.
//!
//! The distance between the two ends has one field in the panel, whose name
//! follows the joint ([`DepthKind`]).

use std::f64::consts::TAU;

use crate::features::joint::MountSpec;
use crate::features::{
    MountPort, MountThread, MountThreadSide, NominalThread, PortJoint, ThreadStandard,
};
use crate::thread_bore::{plain_fits, plain_range};
use crate::thread_mates::differing;

/// Outside diameters closer than this are the same, mm: more than their
/// rounding to a tenth of a millimetre, less than the difference between two
/// series' pipes of one nominal size.
pub const SAME_DIAMETER: f64 = 0.06;

/// Walls closer than this are the same, mm.
pub const SAME_WALL: f64 = 0.05;

/// An end of a piping component, with its values as numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct PipeEnd {
    pub port: MountPort,
    /// A threaded end's thread, the size its features have read.
    pub thread: Option<MountThread>,
}

/// Why two ends do not go together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Misfit {
    /// The ways of joining are different ones.
    Joint,
    /// Both go in, or both take the other.
    BothOutside,
    BothInside,
    Diameter,
    Size,
    Class,
    Standard,
    Bolts,
    Thread,
}

impl Misfit {
    /// The reason in words.
    pub fn text(self) -> &'static str {
        match self {
            Self::Joint => "These two ends are joined in different ways. Choose another joint.",
            Self::BothOutside => {
                "Both ends go into a fitting. Put a coupling or another fitting between them."
            }
            Self::BothInside => {
                "Both ends take a pipe. Put a pipe or a nipple between them, or choose a \
                 component whose other end goes in."
            }
            Self::Diameter => "The pipes of these two ends have different outside diameters.",
            Self::Size => "These two flanges have different sizes.",
            Self::Class => "These two flanges have different pressure classes.",
            Self::Standard => "These two flanges are made to different standards.",
            Self::Bolts => "The bolt holes of these two flanges do not meet.",
            Self::Thread => "The threads of these two ends do not go together.",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Joint => "joint",
            Self::BothOutside => "both_outside",
            Self::BothInside => "both_inside",
            Self::Diameter => "diameter",
            Self::Size => "size",
            Self::Class => "class",
            Self::Standard => "standard",
            Self::Bolts => "bolts",
            Self::Thread => "thread",
        }
    }
}

/// What is told of two ends that go together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FitNote {
    /// The walls of a butt weld differ.
    Walls,
    /// A taper `R` thread goes into a parallel `G` one, which does not seal
    /// by itself.
    Sealant,
}

impl FitNote {
    pub fn text(self) -> &'static str {
        match self {
            Self::Walls => "The walls of the two welded ends have different thicknesses.",
            Self::Sealant => {
                "A taper thread goes into a parallel G thread here. Seal it with thread sealant."
            }
        }
    }

    /// Whether it asks the user to look at the joint. A taper thread in a
    /// parallel one is how such fittings are made: a fact, no warning.
    pub fn warns(self) -> bool {
        self != Self::Sealant
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Walls => "walls",
            Self::Sealant => "sealant",
        }
    }
}

/// The field for the distance between two joined ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DepthKind {
    /// A thread: from the rim to the shoulder.
    Gap,
    /// How far the pipe goes into the socket.
    InsertionDepth,
    /// Between the two ends of a butt weld.
    RootGap,
    /// Between two flanges.
    Gasket,
}

impl DepthKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gap => "gap",
            Self::InsertionDepth => "insertion_depth",
            Self::RootGap => "root_gap",
            Self::Gasket => "gasket",
        }
    }

    /// How far the joint's own Z Offset lifts the placed end off the other
    /// for the depth `value`: a pipe goes in, the others stand apart. A
    /// thread's gap is the joint's Gap, not its offset.
    pub fn offset(self, value: f64) -> f64 {
        match self {
            Self::Gap => 0.0,
            Self::InsertionDepth => -value,
            Self::RootGap | Self::Gasket => value,
        }
    }

    /// The depth a joint's Z Offset gives ([`DepthKind::offset`] back).
    pub fn of_offset(self, offset: f64) -> f64 {
        match self {
            Self::Gap => 0.0,
            Self::InsertionDepth => -offset,
            Self::RootGap | Self::Gasket => offset,
        }
    }
}

/// Where two ends that go together stand by default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndDepth {
    pub kind: DepthKind,
    /// The components' own value, mm; a thread's is its joint's to work out
    /// ([`crate::thread_seat`]), here the gap it asks for.
    pub default: f64,
}

/// Whether two texts name the same size or class: without regard to case
/// and spaces (`DN 50`, `dn50`).
pub fn same_name(a: &str, b: &str) -> bool {
    let plain = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    plain(a) == plain(b)
}

/// The nominal bore (DN) that a size's text names, `28 (DN 25)` or
/// `DN 25 (1")`; None where it names none.
pub fn nominal_bore(name: &str) -> Option<f64> {
    let at = name.to_ascii_uppercase().find("DN")?;
    let after = name[at + 2..].trim_start();
    let end = after
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(after.len());
    after[..end].parse().ok().filter(|dn: &f64| *dn > 0.0)
}

/// Whether a size of a standard is a pipe thread's.
pub(crate) fn is_pipe_thread(standard: ThreadStandard, designation: &str) -> bool {
    match standard {
        ThreadStandard::Npt | ThreadStandard::IsoTaper | ThreadStandard::IsoParallel => true,
        ThreadStandard::Whitworth => designation.trim_start().starts_with(['G', 'g']),
        _ => false,
    }
}

/// Whether two outside diameters are the same pipe's.
pub fn same_diameter(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME_DIAMETER
}

impl PipeEnd {
    /// The pipe end of an evaluated mount frame; None for a frame that is
    /// none. A frame with a pipe thread is a threaded end also without a
    /// `port`: fittings of a library's version made before ports are placed
    /// in designs.
    pub fn of(spec: &MountSpec) -> Option<Self> {
        let port = spec.port.clone().or_else(|| {
            let thread = spec.thread.as_ref()?;
            let named = thread.designation_name()?;
            is_pipe_thread(thread.nominal()?.basis, named).then_some(MountPort {
                joint: PortJoint::Thread,
                side: Some(thread.side),
                size: None,
                diameter: None,
                wall: None,
                depth: None,
                gap: None,
                class: None,
                standard: None,
                bolts: None,
            })
        });
        Some(Self {
            port: port?,
            thread: spec.thread.clone(),
        })
    }

    pub fn joint(&self) -> PortJoint {
        self.port.joint
    }

    pub fn side(&self) -> Option<MountThreadSide> {
        self.port.side
    }

    /// Its thread's nominal size.
    pub fn nominal(&self) -> Option<NominalThread> {
        self.thread.as_ref()?.nominal()
    }

    /// The outside diameter of its pipe: its own, else its thread's.
    pub fn diameter(&self) -> Option<f64> {
        self.port
            .diameter_mm()
            .or_else(|| self.nominal().map(|n| n.major))
    }

    /// Whether it is a plain pipe end that a socket takes.
    fn is_plain_pipe(&self) -> bool {
        self.joint().takes_plain_pipe() && self.side() == Some(MountThreadSide::Outside)
    }
}

/// Whether the end `a` goes into the socket `b` as far as the way of
/// joining says; the diameters are compared apart.
fn goes_into(a: &PipeEnd, b: &PipeEnd) -> bool {
    if b.side() != Some(MountThreadSide::Inside) {
        return false;
    }
    match b.joint() {
        PortJoint::Thread => false,
        PortJoint::SocketWeld => {
            a.joint() == PortJoint::ButtWeld
                || (a.joint() == PortJoint::SocketWeld
                    && a.side() == Some(MountThreadSide::Outside))
        }
        joint if joint.takes_plain_pipe() => a.is_plain_pipe(),
        joint => a.joint() == joint && a.side() == Some(MountThreadSide::Outside),
    }
}

/// Whether the ends `a` and `b` go together, and what is told of them; else
/// why not.
pub fn fit(a: &PipeEnd, b: &PipeEnd) -> Result<Vec<FitNote>, Misfit> {
    let same_pipe = || match (a.diameter(), b.diameter()) {
        (Some(x), Some(y)) if !same_diameter(x, y) => Err(Misfit::Diameter),
        _ => Ok(()),
    };
    if goes_into(a, b) || goes_into(b, a) {
        return same_pipe().map(|()| Vec::new());
    }
    let plain = |end: &PipeEnd| end.joint().takes_plain_pipe();
    if a.joint() != b.joint() && !(plain(a) && plain(b)) {
        return Err(Misfit::Joint);
    }
    match a.joint() {
        PortJoint::Thread => {
            let (outside, inside) = match (a.side(), b.side()) {
                (Some(MountThreadSide::Outside), Some(MountThreadSide::Inside)) => (a, b),
                (Some(MountThreadSide::Inside), Some(MountThreadSide::Outside)) => (b, a),
                (Some(MountThreadSide::Inside), _) => return Err(Misfit::BothInside),
                _ => return Err(Misfit::BothOutside),
            };
            match (outside.nominal(), inside.nominal()) {
                (Some(outside), Some(inside)) if !differing(&outside, &inside).is_empty() => {
                    Err(Misfit::Thread)
                }
                (Some(outside), Some(inside))
                    if outside.basis == ThreadStandard::IsoTaper
                        && inside.basis == ThreadStandard::Whitworth =>
                {
                    Ok(vec![FitNote::Sealant])
                }
                _ => Ok(Vec::new()),
            }
        }
        PortJoint::ButtWeld => {
            same_pipe()?;
            Ok(match (a.port.wall_mm(), b.port.wall_mm()) {
                (Some(x), Some(y)) if (x - y).abs() > SAME_WALL => vec![FitNote::Walls],
                _ => Vec::new(),
            })
        }
        PortJoint::Flange => {
            let differ = |x: Option<&str>, y: Option<&str>| match (x, y) {
                (Some(x), Some(y)) => !same_name(x, y),
                _ => false,
            };
            if differ(a.port.standard_name(), b.port.standard_name()) {
                return Err(Misfit::Standard);
            }
            if differ(a.port.size_name(), b.port.size_name()) {
                return Err(Misfit::Size);
            }
            if differ(a.port.class_name(), b.port.class_name()) {
                return Err(Misfit::Class);
            }
            if let (Some(x), Some(y)) = (&a.port.bolts, &b.port.bolts)
                && (x.count_number() != y.count_number()
                    || matches!((x.circle_mm(), y.circle_mm()),
                        (Some(x), Some(y)) if (x - y).abs() > SAME_WALL))
            {
                return Err(Misfit::Bolts);
            }
            Ok(Vec::new())
        }
        _ if a.side() == Some(MountThreadSide::Inside) => Err(Misfit::BothInside),
        _ => Err(Misfit::BothOutside),
    }
}

/// Whether the end `own` goes into the hole (`side` inside) or onto the
/// round end of an ordinary body, and how far its size is from the body's,
/// mm: of several that go there the least is the one for it. A thread goes
/// where its size does ([`crate::thread_bore`]), a pipe into a hole at least
/// as wide, a socket onto a round end of its pipe's diameter; a weld and a
/// flange stand against anything.
pub fn round_fit(
    own: &PipeEnd,
    side: MountThreadSide,
    diameter: Option<f64>,
    thread: Option<&NominalThread>,
) -> Result<f64, Misfit> {
    match (own.side(), side) {
        (Some(MountThreadSide::Outside), MountThreadSide::Outside) => {
            return Err(Misfit::BothOutside);
        }
        (Some(MountThreadSide::Inside), MountThreadSide::Inside) => return Err(Misfit::BothInside),
        _ => {}
    }
    let off = own
        .diameter()
        .zip(diameter)
        .map_or(0.0, |(own, other)| other - own);
    if own.joint() == PortJoint::Thread {
        let Some(nominal) = own.nominal() else {
            return Ok(0.0);
        };
        let into = own.side() == Some(MountThreadSide::Outside);
        if let Some(thread) = thread {
            let (outside, inside) = if into {
                (&nominal, thread)
            } else {
                (thread, &nominal)
            };
            return if differing(outside, inside).is_empty() {
                Ok(0.0)
            } else {
                Err(Misfit::Thread)
            };
        }
        let range = plain_range(nominal.basis, nominal.major, nominal.pitch);
        return match diameter {
            Some(d) if !plain_fits(range, d, into) => Err(Misfit::Thread),
            Some(d) => Ok((d - if into { range.0 } else { range.1 }).abs()),
            None => Ok(0.0),
        };
    }
    match own.side() {
        None => Ok(off.abs()),
        _ if thread.is_some() => Err(Misfit::Joint),
        Some(MountThreadSide::Outside) if off < -SAME_DIAMETER => Err(Misfit::Diameter),
        Some(MountThreadSide::Inside) if off.abs() > SAME_DIAMETER => Err(Misfit::Diameter),
        Some(_) => Ok(off.abs()),
    }
}

/// The least wall round a thread cut into a tube, mm.
const LEAST_WALL: f64 = 1.5;

/// Whether `own` is made for the round outside `diameter` of an ordinary
/// body: a socket or a butt weld of a pipe just as wide.
pub fn fits_outside(own: &PipeEnd, diameter: f64) -> bool {
    own.joint() != PortJoint::Thread
        && own.joint() != PortJoint::Flange
        && own.side() != Some(MountThreadSide::Outside)
        && own.diameter().is_some_and(|d| same_diameter(d, diameter))
}

/// Whether `own` is a pipe just as wide as the hole `diameter`.
pub fn fits_hole(own: &PipeEnd, diameter: f64) -> bool {
    own.is_plain_pipe() && own.diameter().is_some_and(|d| same_diameter(d, diameter))
}

/// Whether the hole `diameter` in a tube `outside` wide is one drilled for
/// the thread of `own`: nearer to the thread's minor diameter than to its
/// major one, and the tube has a wall left round the thread. (The bore of a
/// thin pipe is between the two as well, of some thread.)
pub fn drilled_for(own: &PipeEnd, diameter: f64, outside: f64) -> bool {
    if own.joint() != PortJoint::Thread || own.side() != Some(MountThreadSide::Outside) {
        return false;
    }
    let Some(nominal) = own.nominal() else {
        return false;
    };
    let range = plain_range(nominal.basis, nominal.major, nominal.pitch);
    plain_fits(range, diameter, true)
        && diameter - range.0 <= range.1 - diameter
        && (outside - nominal.major) / 2.0 >= LEAST_WALL
}

/// Where an end stands by default on an ordinary body's hole, round end or
/// flat face: a socket on a round end as deep as it is, anything else at the
/// rim or on the face, a flange its gasket off.
pub fn body_depth(own: &PipeEnd, flat: bool) -> EndDepth {
    let kind = match own.joint() {
        PortJoint::Thread => DepthKind::Gap,
        PortJoint::ButtWeld => DepthKind::RootGap,
        PortJoint::Flange => DepthKind::Gasket,
        _ => DepthKind::InsertionDepth,
    };
    let default = match kind {
        DepthKind::InsertionDepth if !flat && own.side() == Some(MountThreadSide::Inside) => {
            own.port.depth_mm().unwrap_or(0.0)
        }
        DepthKind::Gasket if !flat => own.port.gap_mm().unwrap_or(0.0),
        DepthKind::Gap if !flat => own
            .thread
            .as_ref()
            .and_then(MountThread::gap_mm)
            .unwrap_or(0.0),
        _ => 0.0,
    };
    EndDepth { kind, default }
}

/// Where two ends that go together stand by default. A pipe goes in as far
/// as the socket is deep, or as far as the end that goes in can where that
/// is less; the placed end `own` gives a gap before the other.
pub fn depth(own: &PipeEnd, other: &PipeEnd) -> EndDepth {
    let kind = if own.joint() == PortJoint::Thread {
        DepthKind::Gap
    } else if own.joint() == PortJoint::Flange {
        DepthKind::Gasket
    } else if goes_into(own, other) || goes_into(other, own) {
        DepthKind::InsertionDepth
    } else {
        DepthKind::RootGap
    };
    let default = match kind {
        DepthKind::Gap => {
            let gap = |end: &PipeEnd| end.thread.as_ref().and_then(MountThread::gap_mm);
            let (first, second) = if own.side() == Some(MountThreadSide::Outside) {
                (own, other)
            } else {
                (other, own)
            };
            gap(first).or(gap(second)).unwrap_or(0.0)
        }
        DepthKind::InsertionDepth => [own, other]
            .into_iter()
            .filter_map(|end| end.port.depth_mm())
            .reduce(f64::min)
            .unwrap_or(0.0),
        DepthKind::RootGap | DepthKind::Gasket => {
            own.port.gap_mm().or(other.port.gap_mm()).unwrap_or(0.0)
        }
    };
    EndDepth { kind, default }
}

/// The step of a placement's angle, radians, and its fine one: 45° and 5°;
/// between two flanges one bolt hole for both, so that the holes always
/// meet.
pub fn angle_steps(own: &PipeEnd, other: Option<&PipeEnd>) -> (f64, f64) {
    let between_flanges = own.joint() == PortJoint::Flange
        && other.is_some_and(|other| other.joint() == PortJoint::Flange);
    let holes = own
        .port
        .bolts
        .as_ref()
        .and_then(|bolts| bolts.count_number());
    match holes {
        Some(count) if between_flanges => {
            let step = TAU / f64::from(count);
            (step, step)
        }
        _ => (TAU / 8.0, TAU / 72.0),
    }
}

/// An angle kept to where two flanges' holes meet; as it is for any other
/// ends.
pub fn kept_angle(own: &PipeEnd, other: Option<&PipeEnd>, angle: f64) -> f64 {
    let (step, fine) = angle_steps(own, other);
    if step == fine {
        (angle / step).round() * step
    } else {
        angle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn end(spec: Value) -> PipeEnd {
        let spec: MountSpec = serde_json::from_value(spec).unwrap();
        spec.check().unwrap();
        PipeEnd::of(&spec).unwrap()
    }

    fn plain(joint: &str, side: &str, diameter: f64) -> PipeEnd {
        let kind = if side == "outside" { "shaft" } else { "hole" };
        let mut port = json!({"joint": joint, "side": side, "diameter": diameter});
        if side == "inside" {
            port["depth"] = json!(20);
        }
        end(json!({"name": "end", "kind": kind, "port": port}))
    }

    fn thread(side: &str, designation: &str) -> PipeEnd {
        let kind = if side == "outside" { "shaft" } else { "hole" };
        end(json!({"name": "end", "kind": kind,
            "thread": {"side": side, "designation": designation, "length": 13},
            "port": {"joint": "thread", "side": side, "size": "1/2"}}))
    }

    fn weld(diameter: f64, wall: f64) -> PipeEnd {
        end(
            json!({"name": "end", "port": {"joint": "butt_weld", "diameter": diameter,
                   "wall": wall, "gap": 2}}),
        )
    }

    fn flange(size: &str, class: &str, standard: &str) -> PipeEnd {
        end(
            json!({"name": "end", "port": {"joint": "flange", "size": size, "class": class,
            "standard": standard, "gap": 3,
            "bolts": {"count": 8, "circle": 160, "size": "M16", "thickness": 20}}}),
        )
    }

    #[test]
    fn plain_pipes_go_into_sockets_of_their_diameter() {
        let pipe = plain("press", "outside", 22.0);
        assert_eq!(fit(&pipe, &plain("press", "inside", 22.0)), Ok(vec![]));
        assert_eq!(fit(&plain("press", "inside", 22.0), &pipe), Ok(vec![]));
        // Of another way of joining that takes a plain pipe.
        assert_eq!(fit(&pipe, &plain("solder", "inside", 22.0)), Ok(vec![]));
        assert_eq!(
            fit(&pipe, &plain("press", "inside", 28.0)),
            Err(Misfit::Diameter)
        );
        assert_eq!(fit(&pipe, &pipe), Err(Misfit::BothOutside));
        let socket = plain("press", "inside", 22.0);
        assert_eq!(fit(&socket, &socket), Err(Misfit::BothInside));
        // Glue is no plain pipe's.
        assert_eq!(
            fit(&pipe, &plain("glue", "inside", 22.0)),
            Err(Misfit::Joint)
        );
        let depth = depth(&pipe, &socket);
        assert_eq!(depth.kind, DepthKind::InsertionDepth);
        assert_eq!(depth.default, 20.0);
        assert_eq!(depth.kind.offset(depth.default), -20.0);
        assert_eq!(depth.kind.of_offset(-20.0), 20.0);
    }

    #[test]
    fn a_sizes_text_names_its_nominal_bore() {
        assert_eq!(nominal_bore("28 (DN 25)"), Some(25.0));
        assert_eq!(nominal_bore("DN 32 (1 1/4\")"), Some(32.0));
        assert_eq!(nominal_bore("dn50"), Some(50.0));
        for none in ["22", "1/2", "DN", ""] {
            assert_eq!(nominal_bore(none), None, "{none}");
        }
    }

    #[test]
    fn a_frame_with_a_pipe_thread_alone_is_a_threaded_end() {
        let of = |designation: &str| {
            let spec: MountSpec = serde_json::from_value(json!({"name": "end", "kind": "hole",
                "thread": {"side": "inside", "designation": designation, "length": 13}}))
            .unwrap();
            PipeEnd::of(&spec)
        };
        let old = of("G 1").unwrap();
        assert_eq!(old.joint(), PortJoint::Thread);
        assert_eq!(old.side(), Some(MountThreadSide::Inside));
        assert_eq!(fit(&thread("outside", "G 1"), &old), Ok(vec![]));
        assert_eq!(fit(&thread("outside", "G 3/4"), &old), Err(Misfit::Thread));
        assert_eq!(of("M20x1.5"), None);
    }

    #[test]
    fn threads_go_together_as_threads_mate() {
        let outside = thread("outside", "R 1/2");
        assert_eq!(fit(&outside, &thread("inside", "Rp 1/2")), Ok(vec![]));
        assert_eq!(fit(&thread("inside", "Rp 1/2"), &outside), Ok(vec![]));
        assert_eq!(
            fit(&outside, &thread("inside", "Rp 3/4")),
            Err(Misfit::Thread)
        );
        // A taper thread seals in a parallel G thread with sealant only; a
        // parallel one does not go into a taper one.
        let g = thread("inside", "G 1/2");
        assert_eq!(fit(&outside, &g), Ok(vec![FitNote::Sealant]));
        assert!(!FitNote::Sealant.warns() && FitNote::Walls.warns());
        assert_eq!(
            fit(&outside, &thread("inside", "G 3/4")),
            Err(Misfit::Thread)
        );
        assert_eq!(fit(&outside, &outside), Err(Misfit::BothOutside));
        assert_eq!(
            fit(&outside, &plain("press", "inside", 21.3)),
            Err(Misfit::Joint)
        );
        assert_eq!(depth(&outside, &outside).kind, DepthKind::Gap);
    }

    #[test]
    fn welds_go_by_the_diameter_and_tell_walls_that_differ() {
        assert_eq!(fit(&weld(60.3, 2.9), &weld(60.3, 2.9)), Ok(vec![]));
        assert_eq!(
            fit(&weld(60.3, 2.9), &weld(60.3, 3.6)),
            Ok(vec![FitNote::Walls])
        );
        assert_eq!(
            fit(&weld(60.3, 2.9), &weld(76.1, 2.9)),
            Err(Misfit::Diameter)
        );
        let root = depth(&weld(60.3, 2.9), &weld(60.3, 2.9));
        assert_eq!((root.kind, root.default), (DepthKind::RootGap, 2.0));
        // A pipe cut for a butt weld goes into a socket weld too.
        let socket = plain("socket_weld", "inside", 60.3);
        assert_eq!(fit(&weld(60.3, 2.9), &socket), Ok(vec![]));
        assert_eq!(
            depth(&weld(60.3, 2.9), &socket).kind,
            DepthKind::InsertionDepth
        );
    }

    #[test]
    fn flanges_go_by_size_class_and_standard() {
        let own = flange("DN 80", "PN 16", "EN 1092-1");
        assert_eq!(fit(&own, &flange("dn80", "PN16", "EN 1092-1")), Ok(vec![]));
        for (other, why) in [
            (flange("DN 100", "PN 16", "EN 1092-1"), Misfit::Size),
            (flange("DN 80", "PN 40", "EN 1092-1"), Misfit::Class),
            (flange("DN 80", "PN 16", "ASME B16.5"), Misfit::Standard),
        ] {
            assert_eq!(fit(&own, &other), Err(why));
        }
        assert_eq!(depth(&own, &own).kind, DepthKind::Gasket);
    }

    #[test]
    fn the_angle_steps_are_45_and_5_degrees_and_a_bolt_hole_between_flanges() {
        let own = flange("DN 80", "PN 16", "EN 1092-1");
        let pipe = weld(60.3, 2.9);
        let (step, fine) = angle_steps(&pipe, Some(&pipe));
        assert!((step.to_degrees() - 45.0).abs() < 1e-9);
        assert!((fine.to_degrees() - 5.0).abs() < 1e-9);
        // A flange alone, or at its welded end, turns freely.
        assert_eq!(angle_steps(&own, None), (step, fine));
        let (step, fine) = angle_steps(&own, Some(&own));
        assert!((step.to_degrees() - 45.0).abs() < 1e-9 && step == fine);
        let kept = kept_angle(&own, Some(&own), 50f64.to_radians());
        assert!((kept.to_degrees() - 45.0).abs() < 1e-9);
        assert_eq!(kept_angle(&pipe, Some(&pipe), 0.3), 0.3);
    }
}
