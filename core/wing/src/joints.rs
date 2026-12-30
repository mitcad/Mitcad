// SPDX-License-Identifier: MIT
//! Detachable joints (`docs/wings.md`, "Joints"): where the wing comes apart
//! at the root or between two panels, the joiner that holds it together, its
//! sleeves and the pins beside it.
//!
//! The parts are members as a spar's are, so the ribs get their openings and
//! the checks see them the same way. The outer panel comes off along the
//! joiner's outer part; the pins lie along that too, so they never hold it.

use mitcad_vec3::{Vec3, add, add_scaled, cross, dot, scale, sub, unit};

use crate::checks::{Finding, FindingKind, clash, excursion};
use crate::layout::{Half, Plane};
use crate::level::level;
use crate::refusal::Refusal;
use crate::spars::{
    Against, Allowances, Corners, Member, Run, RunSection, Solid, chain, corner_run, corners_at,
};
use crate::spec::{Along, Boundary, SparSection, VerticalReference};
use crate::wing::Wing;

/// The members of joints have numbers above every spar's.
const FIRST: u32 = 1000;
/// The most pins a joint has.
pub const MAX_PINS: usize = 8;
/// A joiner goes this many times its own height into each side at least,
/// where the definition does not say.
const DEEP: f64 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JoinerForm {
    /// One line through both sides.
    #[default]
    Straight,
    /// Bent at the joint: along the panel on each side.
    Angled,
}

/// A pin beside the joiner that keeps the two sides from turning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PinSpec {
    pub chord: Along,
    pub diameter: f64,
    /// Into each side.
    pub depth: f64,
    pub clearance: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JointSpec {
    pub number: u32,
    /// The root, or the outer end of a panel.
    pub at: Boundary,
    pub form: JoinerForm,
    /// A rod, a tube, a bar or a rectangular tube.
    pub section: SparSection,
    pub chord: Along,
    pub reference: VerticalReference,
    pub offset: f64,
    /// Along the joiner, into the inner and the outer side.
    pub depth: [f64; 2],
    /// What the joiner must go in at least; None: one and a half times its
    /// height.
    pub least_depth: Option<f64>,
    /// Round the joiner in its sockets.
    pub clearance: f64,
    /// The wall of a sleeve in each side; None: the sockets are in the parts
    /// themselves.
    pub sleeve: Option<f64>,
    pub pins: Vec<PinSpec>,
}

/// Which body of a joint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JointPart {
    Joiner,
    InnerSleeve,
    OuterSleeve,
    /// From 1.
    Pin(u32),
}

impl JointPart {
    /// Its place among the joint's bodies.
    pub fn piece(self) -> u32 {
        match self {
            Self::Joiner => 0,
            Self::InnerSleeve => 1,
            Self::OuterSleeve => 2,
            Self::Pin(n) => 2 + n,
        }
    }
}

/// A joint worked out on one half.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub number: u32,
    /// Along z.
    pub station: f64,
    /// At the root of a wing with both halves: its bodies are one for both.
    pub shared: bool,
    pub parts: Vec<(JointPart, Member)>,
    /// What goes through the ribs, with the clearance its openings have.
    pub sockets: Vec<(Member, f64)>,
    /// How the outer side comes off, of length 1.
    pub off: Vec3,
}

/// The place of a joint along z.
pub fn station(wing: &Wing, at: Boundary) -> Result<f64, String> {
    match at {
        Boundary::Root => Ok(0.0),
        Boundary::Tip => Err("a joint is at the root or between two panels".to_owned()),
        Boundary::Panel(number) => {
            let panels = wing.panels();
            let i = panels
                .iter()
                .position(|p| p.number == number)
                .ok_or_else(|| {
                    "a joint is at the end of a wing panel that is no longer there: choose its \
                     place again"
                        .to_owned()
                })?;
            if i + 1 == panels.len() {
                return Err(
                    "a joint is at the outer end of the last panel, where nothing follows: \
                     choose the root or the end of another panel"
                        .to_owned(),
                );
            }
            Ok(panels[i].end)
        }
    }
}

fn check(spec: &JointSpec) -> Result<(), String> {
    let above = |v: f64| v.is_finite() && v > 0.0;
    let least = |v: f64| v.is_finite() && v >= 0.0;
    let fits = |wall: f64, side: f64| above(wall) && 2.0 * wall < side;
    let section = match spec.section {
        SparSection::Rod { diameter } => above(diameter),
        SparSection::Tube { diameter, wall } => above(diameter) && fits(wall, diameter),
        SparSection::Rectangle { width, height } => above(width) && above(height),
        SparSection::RectangularTube {
            width,
            height,
            wall,
        } => above(width) && above(height) && fits(wall, width.min(height)),
        SparSection::Cap { .. } | SparSection::Web { .. } => {
            return Err("a joiner is a rod, a tube or a bar".to_owned());
        }
    };
    if !section {
        return Err(
            "the sizes of a joiner must be greater than zero, and its wall less than half of it"
                .to_owned(),
        );
    }
    if !spec.depth.iter().all(|d| above(*d)) {
        return Err("a joiner must go into both sides of its joint".to_owned());
    }
    if !(least(spec.clearance) && spec.sleeve.is_none_or(above) && spec.offset.is_finite()) {
        return Err(
            "the clearance of a joiner must not be negative, and its sleeve's wall must be \
             greater than zero"
                .to_owned(),
        );
    }
    if spec.pins.len() > MAX_PINS {
        return Err("a joint has at most 8 pins".to_owned());
    }
    let pins = spec
        .pins
        .iter()
        .all(|p| above(p.diameter) && above(p.depth) && least(p.clearance));
    if !pins {
        return Err(
            "the diameter and the depth of a joint's pins must be greater than zero".to_owned(),
        );
    }
    Ok(())
}

/// The point at a place on the chord, halfway between the surfaces or where
/// `reference` says.
fn point(
    wing: &Wing,
    z: f64,
    chord: Along,
    reference: VerticalReference,
    offset: f64,
) -> Result<Vec3, String> {
    let length = wing.placement(z).chord;
    let ratio = match chord {
        Along::Ratio(ratio) => ratio,
        Along::Distance(distance) => distance / length,
    };
    if !(0.0..=1.0).contains(&ratio) {
        return Err("a joiner or a pin of a joint lies outside the chord".to_owned());
    }
    let at = wing.at(z, ratio);
    let mut p = match reference {
        VerticalReference::Chord => at.chord_line,
        VerticalReference::Camber => at.camber,
        VerticalReference::Middle => scale(add(at.upper, at.lower), 0.5),
        VerticalReference::Upper => at.upper,
        VerticalReference::Lower => at.lower,
    };
    p[1] += offset;
    Ok(p)
}

/// Half the width and half the height of a section, its wall, and whether it
/// is round.
type Sizes = ([f64; 2], Option<f64>, bool);

fn sizes(section: SparSection) -> Sizes {
    match section {
        SparSection::Rod { diameter } => ([0.5 * diameter; 2], None, true),
        SparSection::Tube { diameter, wall } => ([0.5 * diameter; 2], Some(wall), true),
        SparSection::Rectangle { width, height } => ([0.5 * width, 0.5 * height], None, false),
        SparSection::RectangularTube {
            width,
            height,
            wall,
        } => ([0.5 * width, 0.5 * height], Some(wall), false),
        SparSection::Cap { .. } | SparSection::Web { .. } => ([0.0; 2], None, false),
    }
}

/// A straight piece from one point to another between two planes, its width
/// along `chord`.
fn run(
    [from, to]: [Vec3; 2],
    ends: [Plane; 2],
    chord: Vec3,
    ([half_width, half_height], wall, round): Sizes,
) -> Option<Run> {
    let axis = unit(sub(to, from))?;
    if round {
        return Some(Run {
            from,
            to,
            ends,
            section: RunSection::Round {
                radius: half_width,
                bore: wall.map(|wall| half_width - wall),
            },
            seam: None,
        });
    }
    let across = unit(add_scaled(chord, axis, -dot(chord, axis)))?;
    let mut up = cross(axis, across);
    if up[1] < 0.0 {
        up = scale(up, -1.0);
    }
    let corners = |less: f64| -> Option<[Corners; 2]> {
        let (w, h) = (half_width - less, half_height - less);
        let lines = [(-w, h), (w, h), (w, -h), (-w, -h)]
            .map(|(x, y)| add_scaled(add_scaled(from, across, x), up, y));
        let long = [lines, lines.map(|p| add_scaled(p, axis, 1.0))];
        Some([corners_at(&long, &ends[0])?, corners_at(&long, &ends[1])?])
    };
    let bore = match wall {
        Some(wall) => Some(corners(wall)?),
        None => None,
    };
    Some(corner_run(ends, corners(0.0)?, bore))
}

/// A joiner bent at `points[1]`. Its two pieces meet in the plane halfway
/// between their directions, where both have the same section: in any other
/// plane one would stand out past the other's end.
fn bent(points: [Vec3; 3], chord: Vec3, ([w, h], wall, round): Sizes) -> Option<Vec<Run>> {
    let solid = if round {
        Solid::Round(w, wall.map(|wall| w - wall))
    } else {
        Solid::Box([w, h], wall.map(|wall| [w - wall, h - wall]))
    };
    chain(&solid, &points, [None, None], &[chord; 3], 0.0).ok()
}

fn member(number: u32, runs: Vec<Run>) -> Member {
    Member {
        spar: number,
        panel: 0,
        runs,
        swept: false,
        profile: Vec::new(),
        frame: level(0.0),
        against: Against::Nothing,
    }
}

const NO_LINE: &str = "a joiner runs along the joint instead of through it: use less sweep or \
     dihedral in the panels beside it";

/// A joint on one half of the wing.
pub fn joint(wing: &Wing, spec: &JointSpec, half: Half) -> Result<Joint, Refusal> {
    made(wing, spec, half).map_err(|why| Refusal::part(why, 'j', spec.number))
}

fn made(wing: &Wing, spec: &JointSpec, half: Half) -> Result<Joint, String> {
    check(spec)?;
    let z = station(wing, spec.at)?;
    let panels = wing.panels();
    let outer = panels
        .iter()
        .position(|p| (p.start - z).abs() < 1e-9)
        .ok_or(NO_LINE)?;
    let at = |z: f64| point(wing, z, spec.chord, spec.reference, spec.offset);
    let here = at(z)?;
    let outwards = unit(sub(at(panels[outer].end)?, here)).ok_or(NO_LINE)?;
    let root = spec.at == Boundary::Root;
    // From the joint into the inner side. At the root that is the other
    // half, the mirror image, or a body the wing is put on: straight in.
    let inwards = if !root {
        unit(sub(at(panels[outer - 1].start)?, here)).ok_or(NO_LINE)?
    } else if half.paired {
        [outwards[0], outwards[1], -outwards[2]]
    } else {
        scale(outwards, -1.0)
    };
    let [inwards, outwards] = match spec.form {
        JoinerForm::Angled => [inwards, outwards],
        JoinerForm::Straight => {
            let way = unit(sub(outwards, inwards)).ok_or(NO_LINE)?;
            [scale(way, -1.0), way]
        }
    };
    if outwards[2] < 0.1 || inwards[2] > -0.1 {
        return Err(NO_LINE.to_owned());
    }
    let farthest = here[2] + spec.depth[1] * outwards[2];
    if farthest > wing.half_span() + 1e-6 || (!root && here[2] + spec.depth[0] * inwards[2] < -1e-6)
    {
        return Err(
            "a joiner goes past the end of the wing: let it go less deep into its panels"
                .to_owned(),
        );
    }
    let chord = sub(wing.chord_point(z, 1.0), wing.chord_point(z, 0.0));
    let size = sizes(spec.section);
    let square = |way: Vec3, p: Vec3| Plane::across(way, p).ok_or_else(|| NO_LINE.to_owned());
    let is_bent = distance_from_line(inwards, outwards) > 1e-9;
    let far_ends = |depth: [f64; 2], [inwards, outwards]: [Vec3; 2], p: Vec3| {
        [
            add_scaled(p, inwards, depth[0]),
            add_scaled(p, outwards, depth[1]),
        ]
    };
    // From the inner end to the outer one, the two sides parted at the joint.
    let through = |depth: [f64; 2], [inwards, outwards]: [Vec3; 2], p: Vec3, size| {
        let far = far_ends(depth, [inwards, outwards], p);
        let ends = [
            square(scale(inwards, -1.0), far[0])?,
            square(outwards, far[1])?,
        ];
        let middle = level(p[2]);
        let runs = if distance_from_line(inwards, outwards) > 1e-9 {
            vec![
                run([far[0], p], [ends[0], middle], chord, size),
                run([p, far[1]], [middle, ends[1]], chord, size),
            ]
        } else {
            vec![run([far[0], far[1]], ends, chord, size)]
        };
        runs.into_iter()
            .collect::<Option<Vec<Run>>>()
            .ok_or_else(|| NO_LINE.to_owned())
    };
    let first = FIRST + 16 * spec.number;
    let ways = [inwards, outwards];
    let joiner = if is_bent {
        let [a, b] = far_ends(spec.depth, ways, here);
        bent([a, here, b], chord, size).ok_or_else(|| NO_LINE.to_owned())?
    } else {
        through(spec.depth, ways, here, size)?
    };
    let joiner = member(first, joiner);
    let mut parts = vec![(JointPart::Joiner, joiner.clone())];
    let mut sockets = Vec::new();
    if let Some(wall) = spec.sleeve {
        let ([w, h], _, round) = size;
        let more = spec.clearance + wall;
        let size = ([w + more, h + more], Some(wall), round);
        // A sleeve ends at the joint, so its bore is parted there too.
        let whole = through(spec.depth, ways, here, size)?;
        let plane = level(z);
        for (part, side) in [(JointPart::InnerSleeve, 0), (JointPart::OuterSleeve, 1)] {
            let runs: Vec<Run> = whole.iter().filter_map(|r| r.side(&plane, side)).collect();
            let sleeve = member(first + 1 + side as u32, runs);
            sockets.push((sleeve.clone(), 0.0));
            // At the root of a pair the inner one is the other half's.
            if !(root && side == 0) {
                parts.push((part, sleeve));
            }
        }
    } else {
        sockets.push((joiner, spec.clearance));
    }
    for (i, pin) in spec.pins.iter().enumerate() {
        let p = point(wing, z, pin.chord, VerticalReference::Middle, 0.0)?;
        let size = ([0.5 * pin.diameter; 2], None, true);
        let along = [scale(outwards, -1.0), outwards];
        let runs = through([pin.depth; 2], along, p, size)?;
        let made = member(first + 3 + i as u32, runs);
        parts.push((JointPart::Pin(i as u32 + 1), made.clone()));
        sockets.push((made, pin.clearance));
    }
    Ok(Joint {
        number: spec.number,
        station: z,
        shared: root && half.paired,
        parts,
        sockets,
        off: outwards,
    })
}

/// How far two directions are from being opposite.
fn distance_from_line(a: Vec3, b: Vec3) -> f64 {
    mitcad_vec3::norm(add(a, b))
}

/// Whether a number is a joint's member's, and which joint's.
pub fn joint_of(member: u32) -> Option<u32> {
    member.checked_sub(FIRST).map(|n| n / 16)
}

/// A spar's members parted where the wing comes apart at the places
/// `stations`. The first piece keeps its number, each other one has that of
/// the panel it starts in.
pub fn parted(wing: &Wing, members: Vec<Member>, stations: &[f64]) -> Result<Vec<Member>, Refusal> {
    let mut out = Vec::with_capacity(members.len());
    for member in members {
        let mut rest = vec![member];
        for z in stations {
            let plane = level(*z);
            let mut next = Vec::with_capacity(rest.len() + 1);
            for piece in rest {
                let runs = |side: usize| -> Vec<Run> {
                    piece
                        .runs
                        .iter()
                        .filter_map(|r| r.side(&plane, side))
                        .collect()
                };
                let (inner, outer) = (runs(0), runs(1));
                if inner.is_empty() || outer.is_empty() {
                    next.push(piece);
                    continue;
                }
                if piece.swept {
                    return Err(Refusal::spar(
                        "a spar with a path of its own runs through a detachable joint: end it \
                         there, or give it another path"
                            .to_owned(),
                        piece.spar,
                    ));
                }
                let number = wing
                    .panels()
                    .iter()
                    .find(|p| (p.start - z).abs() < 1e-6)
                    .map_or(piece.panel, |p| p.number);
                next.push(Member {
                    runs: inner,
                    ..piece.clone()
                });
                next.push(Member {
                    runs: outer,
                    panel: number,
                    ..piece
                });
            }
            rest = next;
        }
        out.extend(rest);
    }
    Ok(out)
}

/// What does not fit about a joint: a part out of the wing, one that is not
/// deep enough, and what lies in its way.
pub fn joint_findings(
    wing: &Wing,
    skin: Allowances,
    spec: &JointSpec,
    joint: &Joint,
    members: &[Member],
    others: &[Joint],
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut tell =
        |kind, message: &str, spars: Vec<u32>, other: Option<u32>, at: Vec3, amount: f64| {
            findings.push(Finding {
                kind,
                rib: None,
                spars,
                parts: [spec.number]
                    .into_iter()
                    .chain(other)
                    .map(|number| ('j', number))
                    .collect(),
                message: message.to_owned(),
                points: vec![at],
                amount: Some(amount),
            });
        };
    let height = 2.0 * sizes(spec.section).0[1];
    let least = spec.least_depth.unwrap_or(DEEP * height);
    let root = level(0.0);
    for (part, member) in &joint.parts {
        // What is in this half: the rest is in the other one, or in the body
        // that the wing is put on.
        let inside = Member {
            runs: member
                .runs
                .iter()
                .filter_map(|r| r.side(&root, 1))
                .collect(),
            ..member.clone()
        };
        if let Some((far, at)) = excursion(wing, skin, &inside) {
            tell(
                FindingKind::Envelope,
                "A part of a joint stands out of the room inside the wing.",
                Vec::new(),
                None,
                at,
                far,
            );
        }
        for spar in members {
            let Some((deep, at)) = clash(member, spar) else {
                continue;
            };
            tell(
                FindingKind::JoinerFit,
                match part {
                    JointPart::Joiner | JointPart::Pin(_) => {
                        "A spar lies in the way of a joint: a part of the joint does not go into \
                         its socket."
                    }
                    JointPart::InnerSleeve | JointPart::OuterSleeve => {
                        "A spar and the sleeve of a joint lie in each other."
                    }
                },
                vec![spar.spar],
                None,
                at,
                deep,
            );
        }
        for (_, other) in others
            .iter()
            .filter(|other| other.number < joint.number)
            .flat_map(|other| &other.parts)
            .chain(joint.parts.iter().filter(|(other, _)| other < part))
        {
            // A joiner in its own sleeve is not in its way.
            if let Some((deep, at)) = clash(member, other) {
                tell(
                    FindingKind::JoinerFit,
                    "Two parts of the joints lie in each other: one blocks the way of the other.",
                    Vec::new(),
                    joint_of(other.spar).filter(|number| *number != spec.number),
                    at,
                    deep,
                );
            }
        }
    }
    for (depth, way) in spec.depth.iter().zip([-1.0, 1.0]) {
        if *depth + 1e-9 < least {
            let at = [0, 1, 2].map(|k: usize| match joint.parts.first() {
                Some((_, joiner)) if way > 0.0 => joiner.runs[joiner.runs.len() - 1].to[k],
                Some((_, joiner)) => joiner.runs[0].from[k],
                None => 0.0,
            });
            tell(
                FindingKind::JoinerFit,
                "A joiner does not go deep enough into one side of its joint.",
                Vec::new(),
                None,
                at,
                least - *depth,
            );
        }
    }
    findings
}
