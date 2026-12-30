// SPDX-License-Identifier: MIT
//! A surface of an aerodynamics study that is linked to a Wing
//! (mitcad#7785): its stations, twist, dihedral, sections and control
//! surfaces come from the evaluated wing ([`mitcad_wing::Wing`]) instead of
//! cuts through bodies, so that a structure of open ribs flies with the
//! wing's outer shape.
//!
//! The stations are the wing's own, with more between them where the chord
//! or the twist does not go straight. A wingtip that lies in the wing's
//! surface adds stations by its outline; one that is short, or turns up out
//! of the surface as a winglet does, is left out and told.

use std::sync::Arc;

use mitcad_aero::reader::{Frame, ReadSurface};
use mitcad_aero::{ControlKind, Role, Station, Surface};
use mitcad_airfoil::Outline;
use mitcad_vec3::{self as v3, Vec3};
use mitcad_wing::controls;
use mitcad_wing::measure::polyline;
use mitcad_wing::shell::Patch;
use mitcad_wing::{Piece, Wing};

/// Millimeters in a meter.
const MM: f64 = 1000.0;
/// How often a stretch that is not straight is halved.
const HALVINGS: u32 = 3;
/// How far a station may lie off the straight line between its neighbors:
/// chord and place by the chord, twist in radians.
const STRAIGHT: (f64, f64) = (0.005, 0.002);
/// A tip shorter than this share of the half span would only be slivers of
/// strips, which disturb their neighbors.
const SHORT_TIP: f64 = 0.02;
/// A tip that rises by more than this share of its reach leaves the wing's
/// surface.
const RISING_TIP: f64 = 0.5;
/// The stations of a tip, by its reach, and the least chord of one by the
/// last section's.
const TIP_PLACES: [f64; 3] = [0.4, 0.75, 0.95];
const LEAST_TIP_CHORD: f64 = 0.1;
/// The lines a tip's surfaces are looked at along, either way.
const TIP_LINES: usize = 24;
/// Outlines nearer to each other than this, by the chord, are one.
const SAME_OUTLINE: f64 = 1e-4;
/// A root nearer to the plane of symmetry than this share of the span lies
/// on it.
const AT_MIDDLE: f64 = 0.005;

/// Where one half of the wing lies in the design: the axes of the wing's
/// coordinates (x toward the trailing edge, y up, z outwards).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkedHalf {
    pub origin: Vec3,
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
}

impl LinkedHalf {
    fn point(&self, p: Vec3) -> Vec3 {
        let across = v3::add_scaled(v3::scale(self.x, p[0]), self.y, p[1]);
        v3::add(self.origin, v3::add_scaled(across, self.z, p[2]))
    }
}

/// A control surface of the Wing Structure a surface is linked to.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedControl {
    pub name: String,
    pub kind: controls::ControlKind,
    /// Along the wing's z.
    pub span: [f64; 2],
    /// Its axis at both ends, by the chord.
    pub hinge: [f64; 2],
    /// The angle it stands at in the design, radians.
    pub neutral: f64,
}

/// The wing of a linked surface.
#[derive(Debug, Clone)]
pub struct LinkedWing {
    pub wing: Arc<Wing>,
    /// One or both.
    pub halves: Vec<LinkedHalf>,
    /// Of how many of them the design has bodies.
    pub modelled: usize,
    /// The study counts a mirror image though both halves are there.
    pub mirror_unused: bool,
    /// The design has no body that counts as the wing: only the reference
    /// that a Wing Structure is made in.
    pub uncounted: bool,
    pub controls: Vec<LinkedControl>,
}

/// A control surface as the aircraft has it: its ends as shares of the
/// span, and its hinge by the chord.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedPart {
    pub name: String,
    pub kind: ControlKind,
    pub from: f64,
    pub to: f64,
    pub hinge: f64,
}

/// A linked surface as read.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadLinked {
    pub read: ReadSurface,
    pub controls: Vec<LinkedPart>,
}

/// A section's chord in the aircraft's axes.
#[derive(Debug, Clone, Copy)]
struct Cut {
    /// In the wing's coordinates.
    z: f64,
    nose: Vec3,
    tail: Vec3,
    /// A station of the panels, with a section; else one of the tip.
    section: bool,
}

impl Cut {
    fn quarter(&self) -> Vec3 {
        v3::combine(self.nose, 0.75, self.tail, 0.25)
    }
}

impl LinkedWing {
    /// The directions forward and up, in the design's axes.
    pub fn directions(&self) -> Option<(Vec3, Vec3)> {
        let half = self.halves.first()?;
        Some((v3::scale(half.x, -1.0), half.y))
    }

    /// The root's place along `right` (mm).
    pub fn root(&self, right: Vec3) -> f64 {
        self.halves
            .first()
            .map_or(0.0, |half| v3::dot(half.origin, right))
    }

    pub fn is_whole(&self) -> bool {
        self.halves.len() > 1
    }

    /// The surface in the aircraft's axes; `mirror`: the study adds the
    /// mirror image of its bodies.
    pub fn read(
        &self,
        name: &str,
        role: Role,
        mirror: bool,
        frame: &Frame,
    ) -> Result<ReadLinked, String> {
        let wing = &*self.wing;
        let mut notes = Vec::new();
        let zs = places(wing);
        let tip = self.tip(name, &mut notes)?;
        let lines: Vec<Line> = self
            .halves
            .iter()
            .map(|half| Line::new(half, frame))
            .collect();
        for line in &lines {
            line.check(name, role)?;
        }
        let cuts = |line: &Line| line.cuts(wing, &zs, &tip);
        let mut twin = false;
        let (line, mut stations) = if role == Role::Fin {
            let upper = lines
                .iter()
                .find(|line| line.out[2] > 0.0)
                .or(lines.first())
                .ok_or_else(|| gone(name))?;
            let mut upper = *upper;
            let root = upper.map([0.0; 3])[1];
            twin = mirror && root.abs() > AT_MIDDLE * wing.half_span() / MM;
            if twin && root < 0.0 {
                upper.side = -upper.side;
            }
            let mut all: Vec<Cut> = Vec::new();
            if let Some(lower) = lines
                .iter()
                .find(|line| line.out[2] <= 0.0 && lines.len() > 1)
            {
                all.extend(cuts(lower).into_iter().rev());
                all.pop();
            }
            all.extend(cuts(&upper));
            // From the bottom to the top.
            if lines.len() == 1 && upper.out[2] < 0.0 {
                all.reverse();
            }
            (upper, all)
        } else {
            let right = lines.iter().find(|line| line.out[1] > 0.0);
            let line = match (right, lines.first()) {
                (Some(line), _) => *line,
                // The left half, turned to the right.
                (None, Some(line)) => Line {
                    side: -1.0,
                    ..*line
                },
                (None, None) => return Err(gone(name)),
            };
            (line, cuts(&line))
        };
        if role != Role::Fin {
            to_the_middle(name, &mut stations)?;
        }
        if self.uncounted {
            notes.push(format!(
                "{name}: no body of the design counts as this wing, so it weighs nothing. If a wing structure is made in it, link the Wing Structure instead: its parts are then counted."
            ));
        } else if self.modelled < 2 && role != Role::Fin && !mirror {
            notes.push(format!(
                "{name}: only one half of it is in the design. The other one flies as its mirror image but weighs nothing: turn on Half Is Modeled to count its mass."
            ));
        }
        if self.mirror_unused {
            notes.push(format!(
                "{name}: both its halves are in the design, so neither is counted a second time as a mirror image."
            ));
        }
        let (surface, outlines) = surface(name, role, wing, &line, &stations)?;
        let surface = Surface {
            mirrored: role != Role::Fin || twin,
            ..surface
        };
        let controls = self.parts(name, role, &surface, &stations, &mut notes)?;
        Ok(ReadLinked {
            read: ReadSurface {
                surface,
                outlines,
                controls: Vec::new(),
                notes,
            },
            controls,
        })
    }

    /// The stations beyond the last section, with what is told of the tip.
    fn tip(&self, name: &str, notes: &mut Vec<String>) -> Result<Vec<TipCut>, String> {
        let wing = &*self.wing;
        let reach = wing.overall_half_span() - wing.half_span();
        if reach <= 0.0 {
            return Ok(Vec::new());
        }
        if reach < SHORT_TIP * wing.half_span() {
            notes.push(format!(
                "{name}: its wingtip reaches {reach:.1} mm past the last section. It is left out: the wing counts as cut off there."
            ));
            return Ok(Vec::new());
        }
        let shell = wing.shell(Piece::Tip).map_err(|e| format!("{name}: {e}"))?;
        let lines: Vec<Vec<Vec3>> = shell.patches.iter().flat_map(looked_at).collect();
        let last = wing.half_span();
        let end = wing.placement(last);
        let points = || lines.iter().flatten();
        let rise =
            points().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max) - wing.at(last, 0.5).upper[1];
        let drop =
            wing.at(last, 0.5).lower[1] - points().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        if rise.max(drop) > RISING_TIP * reach {
            notes.push(format!(
                "{name}: its wingtip turns out of the wing's surface, {reach:.0} mm along the span. It is left out of the calculation: what a winglet does to the lift, the drag and the stability is not counted."
            ));
            return Ok(Vec::new());
        }
        notes.push(format!(
            "{name}: its wingtip counts by its outline seen from above, with the last section's airfoil."
        ));
        Ok(TIP_PLACES
            .iter()
            .filter_map(|share| tip_cut(&lines, last + share * reach))
            .filter(|cut| cut.tail[0] - cut.nose[0] > LEAST_TIP_CHORD * end.chord)
            .collect())
    }

    /// The control surfaces on the stations.
    fn parts(
        &self,
        name: &str,
        role: Role,
        surface: &Surface,
        cuts: &[Cut],
        notes: &mut Vec<String>,
    ) -> Result<Vec<LinkedPart>, String> {
        let ways = ways(surface);
        let whole = ways.last().copied().unwrap_or(0.0);
        // Of a fin of two halves the upper one, the last stations, has them.
        let from = cuts
            .iter()
            .rposition(|cut| cut.z == 0.0)
            .filter(|_| role == Role::Fin && self.is_whole())
            .unwrap_or(0);
        let share = |z: f64| -> Option<f64> {
            let i = (from + 1..cuts.len()).find(|&i| {
                let (a, b) = (cuts[i - 1].z, cuts[i].z);
                a != b && z >= a.min(b) - 1e-9 && z <= a.max(b) + 1e-9
            })?;
            let t = (z - cuts[i - 1].z) / (cuts[i].z - cuts[i - 1].z);
            Some((ways[i - 1] + t * (ways[i] - ways[i - 1])) / whole)
        };
        self.controls
            .iter()
            .map(|control| {
                let own = &control.name;
                let [a, b] = control.span.map(share);
                let (Some(a), Some(b)) = (a, b) else {
                    return Err(format!("{name}: {own} lies past the end of the wing"));
                };
                let [first, second] = control.hinge;
                if (first - second).abs() > 0.02 {
                    notes.push(format!(
                        "{own}: its hinge does not follow one share of the chord. It counts at {:.0} % of it all along.",
                        50.0 * (first + second)
                    ));
                }
                if control.neutral.abs() > 1e-3 {
                    notes.push(format!(
                        "{own}: it stands {:.1}° from the wing's shape in the design. The calculation starts from the wing's shape.",
                        control.neutral.abs().to_degrees()
                    ));
                }
                Ok(LinkedPart {
                    name: own.clone(),
                    kind: kind(role, control.kind),
                    from: a.min(b),
                    to: a.max(b),
                    hinge: 0.5 * (first + second),
                })
            })
            .collect()
    }
}

/// What a wing's control surface is on a surface of this role: on a
/// tailplane the one whose sides move together is the elevator, on a fin
/// each is a rudder.
fn kind(role: Role, kind: controls::ControlKind) -> ControlKind {
    match (role, kind) {
        (Role::Fin, _) => ControlKind::Rudder,
        (_, controls::ControlKind::Aileron) => ControlKind::Aileron,
        (Role::Tailplane, controls::ControlKind::Flap) => ControlKind::Elevator,
        (Role::Wing, controls::ControlKind::Flap) => ControlKind::Flap,
    }
}

fn gone(name: &str) -> String {
    format!("{name}: the wing it is linked to has no half")
}

/// One half of the wing seen in the aircraft's axes.
#[derive(Debug, Clone, Copy)]
struct Line {
    half: LinkedHalf,
    frame: Frame,
    /// −1: seen in the mirror.
    side: f64,
    /// Along the span and along the root's chord.
    out: Vec3,
    aft: Vec3,
}

impl Line {
    fn new(half: &LinkedHalf, frame: &Frame) -> Self {
        Self {
            half: *half,
            frame: *frame,
            side: 1.0,
            out: frame.direction(half.z),
            aft: frame.direction(half.x),
        }
    }

    /// That the half lies as its role needs.
    fn check(&self, name: &str, role: Role) -> Result<(), String> {
        if self.aft[0] < 0.7 {
            return Err(format!(
                "{name}: the wing it is linked to does not point along the direction of flight: check the direction forward"
            ));
        }
        let (across, upward) = (self.out[1].abs(), self.out[2].abs());
        if role == Role::Fin && upward < across {
            return Err(format!(
                "{name}: the wing it is linked to does not stand up as a fin does: check the direction up, or make it a wing or a tailplane"
            ));
        }
        if role != Role::Fin && across < upward {
            return Err(format!(
                "{name}: the wing it is linked to stands up: check the direction up, or make it a fin"
            ));
        }
        Ok(())
    }

    /// A point of the wing in the aircraft's axes (m).
    fn map(&self, p: Vec3) -> Vec3 {
        let [x, y, z] = self.frame.point(self.half.point(p));
        [x, self.side * y, z]
    }

    /// The chords at the places and the tip's, from the root outwards.
    fn cuts(&self, wing: &Wing, zs: &[f64], tip: &[TipCut]) -> Vec<Cut> {
        let own = zs.iter().map(|&z| Cut {
            z,
            nose: self.map(wing.chord_point(z, 0.0)),
            tail: self.map(wing.chord_point(z, 1.0)),
            section: true,
        });
        let past = tip.iter().map(|cut| Cut {
            z: cut.nose[2],
            nose: self.map(cut.nose),
            tail: self.map(cut.tail),
            section: false,
        });
        own.chain(past).collect()
    }
}

/// The places along z of the panels' stations, from the root on.
fn places(wing: &Wing) -> Vec<f64> {
    let mut out = vec![0.0];
    for panel in wing.panels() {
        halve(wing, [panel.start, panel.end], HALVINGS, &mut out);
        out.push(panel.end);
    }
    out
}

/// Adds the places between two where the wing leaves the straight line
/// between them, as [`Station::toward`] goes.
fn halve(wing: &Wing, [from, to]: [f64; 2], left: u32, out: &mut Vec<f64>) {
    if left == 0 {
        return;
    }
    let middle = 0.5 * (from + to);
    let [a, b, m] = [from, to, middle].map(|z| wing.placement(z));
    let nose = [from, to, middle].map(|z| wing.chord_point(z, 0.0));
    let chord = 0.5 * (a.chord + b.chord);
    let drop = 0.5 * (a.chord * a.incidence_angle.sin() + b.chord * b.incidence_angle.sin());
    let twist = (drop / chord).clamp(-1.0, 1.0).asin();
    let off = (m.chord - chord)
        .abs()
        .max((nose[2][0] - 0.5 * (nose[0][0] + nose[1][0])).abs());
    if off <= STRAIGHT.0 * m.chord && (m.incidence_angle - twist).abs() <= STRAIGHT.1 {
        return;
    }
    halve(wing, [from, middle], left - 1, out);
    out.push(middle);
    halve(wing, [middle, to], left - 1, out);
}

/// A chord of the wingtip's outline seen from above, in the wing's
/// coordinates.
#[derive(Debug, Clone, Copy)]
struct TipCut {
    nose: Vec3,
    tail: Vec3,
}

/// The lines along both parameters of a patch.
fn looked_at(patch: &Patch) -> Vec<Vec<Vec3>> {
    let range = |knots: &[f64]| {
        let (first, last) = (
            knots.first().copied().unwrap_or(0.0),
            knots.last().copied().unwrap_or(1.0),
        );
        move |i: usize| first + (last - first) * i as f64 / TIP_LINES as f64
    };
    let (u, v) = (range(&patch.u_knots), range(&patch.v_knots));
    let rows: Vec<Vec<Vec3>> = (0..=TIP_LINES)
        .map(|i| (0..=TIP_LINES).map(|j| patch.eval(u(i), v(j))[0]).collect())
        .collect();
    let across = (0..=TIP_LINES).map(|j| rows.iter().map(|row| row[j]).collect());
    let mut lines: Vec<Vec<Vec3>> = across.collect();
    lines.extend(rows);
    lines
}

/// The foremost and the rearmost point of the lines at `z`.
fn tip_cut(lines: &[Vec<Vec3>], z: f64) -> Option<TipCut> {
    let crossings = lines
        .iter()
        .flat_map(|line| line.windows(2))
        .filter_map(|w| {
            let (a, b) = (w[0], w[1]);
            if (a[2] - z) * (b[2] - z) > 0.0 || a[2] == b[2] {
                return None;
            }
            let t = (z - a[2]) / (b[2] - a[2]);
            Some(v3::combine(a, 1.0 - t, b, t))
        });
    crossings.fold(None, |found: Option<TipCut>, p| {
        let Some(TipCut { mut nose, mut tail }) = found else {
            return Some(TipCut { nose: p, tail: p });
        };
        if p[0] < nose[0] {
            nose = p;
        }
        if p[0] > tail[0] {
            tail = p;
        }
        Some(TipCut { nose, tail })
    })
}

/// A wing that begins beside the plane of symmetry goes on to it as it is.
fn to_the_middle(name: &str, cuts: &mut Vec<Cut>) -> Result<(), String> {
    let Some((first, last)) = cuts.first().copied().zip(cuts.last().copied()) else {
        return Err(gone(name));
    };
    let start = first.quarter()[1];
    let length = last.quarter()[1] - start;
    if start < -AT_MIDDLE * length {
        return Err(format!(
            "{name}: the root of the wing it is linked to lies on the other side of the aircraft's middle"
        ));
    }
    let at_middle = |mut cut: Cut| {
        cut.nose[1] = 0.0;
        cut.tail[1] = 0.0;
        cut
    };
    if start > AT_MIDDLE * length {
        // Its place is before the root's own.
        cuts.insert(
            0,
            Cut {
                z: -1.0,
                ..at_middle(first)
            },
        );
    } else {
        cuts[0] = at_middle(first);
    }
    Ok(())
}

/// The way along the stations to each of them.
fn ways(surface: &Surface) -> Vec<f64> {
    let mut way = vec![0.0];
    for w in surface.stations.windows(2) {
        let (a, b) = (w[0].leading, w[1].leading);
        way.push(way[way.len() - 1] + (b[1] - a[1]).hypot(b[2] - a[2]));
    }
    way
}

/// The stations with the outlines of their sections.
fn surface(
    name: &str,
    role: Role,
    wing: &Wing,
    line: &Line,
    cuts: &[Cut],
) -> Result<(Surface, Vec<Outline>), String> {
    let mut stations: Vec<Station> = Vec::with_capacity(cuts.len());
    let mut outlines: Vec<Outline> = Vec::new();
    for (i, cut) in cuts.iter().enumerate() {
        // Out of the upper side, square to the flight and to the span here;
        // on a fin to its left.
        let (a, b) = (
            cuts[i.saturating_sub(1)].quarter(),
            cuts[(i + 1).min(cuts.len() - 1)].quarter(),
        );
        let way = (b[1] - a[1]).hypot(b[2] - a[2]);
        if way <= 0.0 {
            return Err(format!("{name}: two sections of the wing lie at one place"));
        }
        let above = [0.0, -(b[2] - a[2]) / way, (b[1] - a[1]) / way];
        let chord = v3::sub(cut.tail, cut.nose);
        let twist = (-v3::dot(chord, above)).atan2(chord[0]);
        let section = if cut.section {
            let z = cut.z.max(0.0);
            let outline = outline(wing, line, z, above).map_err(|e| format!("{name}: {e}"))?;
            match outlines.iter().position(|kept| alike(kept, &outline)) {
                Some(known) => known,
                None => {
                    outlines.push(outline);
                    outlines.len() - 1
                }
            }
        } else {
            stations.last().map_or(0, |s| s.section)
        };
        stations.push(Station {
            leading: cut.nose,
            chord: v3::norm(chord),
            twist: match stations.last() {
                Some(inner) if !cut.section => inner.twist,
                _ => twist,
            },
            section,
        });
    }
    let surface = Surface {
        name: name.to_owned(),
        role,
        stations,
        mirrored: false,
    };
    Ok((surface, outlines))
}

/// The section at `z`, seen along the span with its upper side toward
/// `above`: on the wing's own chord there, whose direction is the station's
/// twist.
fn outline(wing: &Wing, line: &Line, z: f64, above: Vec3) -> Result<Outline, String> {
    let section = wing.section(z)?;
    let [nose, tail] = [0.0, 1.0].map(|share| line.map(wing.chord_point(z, share)));
    let seen = |p: Vec3| {
        let from = v3::sub(p, nose);
        [from[0], v3::dot(from, above)]
    };
    let mut points: Vec<[f64; 2]> = Vec::new();
    for [x, y] in polyline(&section) {
        let p = seen(line.map([x, y, z]));
        // (The nose and a sharp trailing edge are there twice.)
        let new = |q: &[f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-9;
        if points.last().is_none_or(new) && (points.len() < 2 || points.first().is_none_or(new)) {
            points.push(p);
        }
    }
    Outline::on_chord(&points, [0.0; 2], seen(tail))
}

fn alike(a: &Outline, b: &Outline) -> bool {
    let near = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(p, q)| (p - q).abs() < SAME_OUTLINE);
    near(a.upper(), b.upper()) && near(a.lower(), b.lower())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};
    use mitcad_wing::{ChordLaw, PanelSpec, TipSpec, WingSpec};

    const RIGHT: LinkedHalf = LinkedHalf {
        origin: [100.0, 0.0, 20.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 0.0, 1.0],
        z: [0.0, 1.0, 0.0],
    };
    const LEFT: LinkedHalf = LinkedHalf {
        z: [0.0, -1.0, 0.0],
        ..RIGHT
    };

    fn frame() -> Frame {
        Frame::new([0.0; 3], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]).expect("the axes")
    }

    fn station(chord: f64, incidence: f64) -> mitcad_wing::Station {
        mitcad_wing::Station {
            name: "S".to_owned(),
            chord,
            incidence,
            pivot_ratio: 0.25,
            profile: AirfoilProfile::from_designation("2412").expect("a profile"),
            trailing_edge: TrailingEdge::Standard,
        }
    }

    /// 200 mm to 100 mm of chord in 1000 mm, 3° of dihedral, 2° less twist
    /// at the tip.
    fn spec(tip: TipSpec) -> WingSpec {
        WingSpec {
            root: station(200.0, 2f64.to_radians()),
            panels: vec![PanelSpec {
                number: 1,
                name: "P".to_owned(),
                span: 1000.0,
                sweep: 0.0,
                sweep_reference_ratio: 0.25,
                dihedral: 3f64.to_radians(),
                chord_law: ChordLaw::Linear,
                outer: station(100.0, 0.0),
            }],
            tip,
        }
    }

    fn linked(tip: TipSpec, halves: Vec<LinkedHalf>) -> LinkedWing {
        LinkedWing {
            wing: Arc::new(Wing::new(&spec(tip)).expect("a wing")),
            modelled: halves.len(),
            halves,
            mirror_unused: false,
            uncounted: false,
            controls: vec![LinkedControl {
                name: "Aileron".to_owned(),
                kind: controls::ControlKind::Aileron,
                span: [600.0, 900.0],
                hinge: [0.75, 0.75],
                neutral: 0.0,
            }],
        }
    }

    #[test]
    fn a_linked_wing_has_the_designs_stations() {
        let wing = linked(TipSpec::Flat, vec![RIGHT, LEFT]);
        let found = wing
            .read("Wing", Role::Wing, false, &frame())
            .expect("a surface");
        let surface = &found.read.surface;
        assert!(surface.mirrored && found.read.notes.is_empty());
        let (root, tip) = (
            surface.stations[0],
            surface.stations[surface.stations.len() - 1],
        );
        assert!((root.chord - 0.2).abs() < 1e-9 && (tip.chord - 0.1).abs() < 1e-9);
        assert!((surface.span() - 2.0).abs() < 1e-9);
        // The incidence seen across the span's slope.
        let slope = 3f64.to_radians().cos();
        let twist = (2f64.to_radians().sin() * slope).atan2(2f64.to_radians().cos());
        assert!((root.twist - twist).abs() < 1e-9 && tip.twist.abs() < 1e-9);
        // The quarter chord goes straight up by 3 degrees.
        let height = tip.leading[2] - 0.02;
        assert!((height - 3f64.to_radians().tan()).abs() < 1e-9, "{height}");
        let own = &found.controls[0];
        assert_eq!(own.kind, ControlKind::Aileron);
        assert!((own.from - 0.6).abs() < 2e-3 && (own.to - 0.9).abs() < 2e-3);
        // One outline: the profile does not change.
        assert_eq!(found.read.outlines.len(), 1);
        assert!((found.read.outlines[0].thickness() - 0.12 * slope).abs() < 2e-3);
        // Its camber is over the chord that the twist is measured of, not over
        // one from the point of the nose farthest from the trailing edge.
        let camber = found.read.outlines[0].camber();
        assert!((camber - 0.02 * slope).abs() < 1e-4, "{camber}");
    }

    #[test]
    fn the_left_half_alone_is_the_right_one_and_told() {
        let whole = linked(TipSpec::Flat, vec![RIGHT, LEFT]);
        let left = linked(TipSpec::Flat, vec![LEFT]);
        let read = |wing: &LinkedWing, mirror| {
            wing.read("Wing", Role::Wing, mirror, &frame())
                .expect("a surface")
        };
        let (whole, plain, mirrored) = (read(&whole, false), read(&left, false), read(&left, true));
        assert_eq!(whole.read.surface, plain.read.surface);
        assert_eq!(whole.controls, mirrored.controls);
        assert_eq!(plain.read.notes.len(), 1);
        assert!(plain.read.notes[0].contains("only one half of it is in the design"));
        assert!(mirrored.read.notes.is_empty());
    }

    #[test]
    fn a_tip_counts_by_its_outline_and_is_told() {
        let elliptical = TipSpec::Elliptical {
            extension: 100.0,
            termination_ratio: 0.5,
            alignment: None,
            offset: 0.0,
            height: 0.0,
        };
        let long = linked(elliptical, vec![RIGHT, LEFT]);
        let found = long
            .read("Wing", Role::Wing, false, &frame())
            .expect("a surface");
        let last = found.read.surface.stations.last().expect("a tip");
        assert!(last.leading[1] > 1.09 && last.chord < 0.05, "{last:?}");
        assert!(found.read.notes[0].contains("by its outline seen from above"));
        let short = linked(TipSpec::Rounded { extension: None }, vec![RIGHT, LEFT]);
        let found = short
            .read("Wing", Role::Wing, false, &frame())
            .expect("a surface");
        assert!((found.read.surface.span() - 2.0).abs() < 1e-9);
        assert!(found.read.notes[0].contains("It is left out"));
        // Turned up like a winglet.
        let raised = TipSpec::Pointed {
            extension: 60.0,
            termination_ratio: 0.5,
            alignment: None,
            offset: 0.0,
            height: 80.0,
        };
        let found = linked(raised, vec![RIGHT, LEFT])
            .read("Wing", Role::Wing, false, &frame())
            .expect("a surface");
        assert!((found.read.surface.span() - 2.0).abs() < 1e-9);
        assert!(found.read.notes[0].contains("winglet"));
    }

    #[test]
    fn a_wing_across_the_flight_is_refused() {
        let wing = linked(TipSpec::Flat, vec![RIGHT, LEFT]);
        let across = Frame::new([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]).expect("the axes");
        let why = wing.read("Wing", Role::Wing, false, &across).unwrap_err();
        assert!(why.contains("direction of flight"), "{why}");
        let why = wing.read("Fin", Role::Fin, false, &frame()).unwrap_err();
        assert!(why.contains("does not stand up"), "{why}");
    }
}
