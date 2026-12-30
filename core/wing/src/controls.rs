// SPDX-License-Identifier: MIT
//! Ailerons and flaps as parts of their own (`docs/wings.md`, "Control
//! surfaces"): the solid behind the hinge line, what is cut from the wing for
//! it, its hinges, and whether it moves freely through all of its travel.
//!
//! The hinge's axis is straight: a control that goes over a bend of the wing
//! is refused. In a section the control's nose is at the axis and leans back
//! from there by the bevel to both surfaces; the wing ends in a face square
//! to the chord, the gap in front of the axis.

use std::f64::consts::FRAC_PI_2;

use mitcad_vec3::vec2::{self, Vec2};
use mitcad_vec3::{Vec3, add, add_scaled, cross, dot, norm, scale, sub, unit};

use crate::checks::{Finding, FindingKind};
use crate::cut::root;
use crate::edges::SpanPlace;
use crate::layout::{Plane, Seat, along_panel};
use crate::level::{
    Edge, LevelSolid, Loop, closed_by, level, section, solid, whole, with_stations,
};
use crate::refusal::Refusal;
use crate::spars::{Corners, Member, Run, RunSection, corner_run};
use crate::spec::{Side, VerticalReference};
use crate::wing::Wing;

/// How far a hinge's axis may be from the wing's own line between its ends,
/// mm.
const STRAIGHT: f64 = 0.1;
/// The least length of a control along the span, mm.
const LEAST_LENGTH: f64 = 1.0;
/// Contact that is no collision, mm.
const TOUCHES: f64 = 0.01;
/// The most hinges of a control.
pub const MAX_HINGES: u32 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlKind {
    /// The two sides move against each other.
    #[default]
    Aileron,
    /// The two sides move together.
    Flap,
}

/// Flat hinges of two leaves and a pin, evenly spaced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HingeSpec {
    pub count: u32,
    /// Along the axis.
    pub width: f64,
    /// From the axis into each side.
    pub leaf: f64,
    pub thickness: f64,
    pub pin_diameter: f64,
    /// Of the recesses round the leaves.
    pub clearance: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ControlSpec {
    pub number: u32,
    pub kind: ControlKind,
    pub start: SpanPlace,
    pub end: SpanPlace,
    /// Where on the chord the axis is, at the start and the end.
    pub hinge: [f64; 2],
    /// `Upper`, `Lower` or `Middle`.
    pub height: VerticalReference,
    /// From the wing's face to the axis.
    pub gap: f64,
    /// At each end of the control.
    pub end_clearance: f64,
    /// Of the nose from the upright, to both surfaces.
    pub bevel: f64,
    /// Where it stands when nothing moves it; positive: the trailing edge
    /// down.
    pub neutral: f64,
    /// Up and down from there, both positive.
    pub travel: [f64; 2],
    pub hinges: Option<HingeSpec>,
}

/// One of a hinge's two leaves.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    /// Its plates, each a run along the axis.
    pub plates: Vec<Run>,
    /// Its barrels round the pin.
    pub barrels: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hinge {
    /// The middle of its axis.
    pub at: Vec3,
    pub fixed: Leaf,
    pub moving: Leaf,
    /// As wide as the hinge.
    pub pin: Run,
    /// What is cut from the wing and from the control for it.
    pub fixed_recess: Vec<Run>,
    pub moving_recess: Vec<Run>,
}

/// A control on the evaluated wing, where it stands without its neutral
/// angle.
#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    pub number: u32,
    /// The panel it starts in.
    pub panel: u32,
    /// Of the opening in the wing, along z.
    pub span: [f64; 2],
    /// The axis' points at the opening's two ends.
    pub axis: [Vec3; 2],
    pub body: LevelSolid,
    /// Cut from everything of the wing.
    pub opening: LevelSolid,
    pub hinges: Vec<Hinge>,
}

/// A section of the wing round the axis.
struct Frame {
    /// The axis' point.
    at: Vec2,
    nose: Vec2,
    /// Along the chord and across it, upwards.
    along: Vec2,
    up: Vec2,
    chord: f64,
}

impl ControlSpec {
    fn check(&self) -> Result<(), String> {
        let least = |v: f64| v.is_finite() && v >= 0.0;
        let above = |v: f64| v.is_finite() && v > 0.0;
        if !self.hinge.iter().all(|h| *h > 0.0 && *h < 1.0) {
            return Err(
                "the hinge line of a control surface lies on the chord, between the leading and \
                 the trailing edge"
                    .to_owned(),
            );
        }
        if !(above(self.gap) && least(self.end_clearance)) {
            return Err(
                "the hinge gap of a control surface must be greater than zero, and its end \
                 clearance must not be negative"
                    .to_owned(),
            );
        }
        let turn = |v: f64| v.is_finite() && v.abs() < FRAC_PI_2;
        let angles = turn(self.neutral) && self.travel.iter().all(|t| least(*t) && turn(*t));
        if !(angles && least(self.bevel) && self.bevel < 1.4) {
            return Err(
                "the bevel, the neutral angle and the travel of a control surface must be less \
                 than 90 degrees"
                    .to_owned(),
            );
        }
        if let Some(hinges) = &self.hinges {
            if !(1..=MAX_HINGES).contains(&hinges.count) {
                return Err("a control surface has 1 to 24 hinges".to_owned());
            }
            let sizes = [
                hinges.width,
                hinges.leaf,
                hinges.thickness,
                hinges.pin_diameter,
            ];
            if !(sizes.iter().all(|v| above(*v)) && least(hinges.clearance)) {
                return Err("the sizes of hinges must be greater than zero".to_owned());
            }
            if hinges.leaf <= 0.5 * hinges.pin_diameter + hinges.thickness + hinges.clearance {
                return Err(
                    "the leaves of a hinge are too short for its pin: use longer leaves or a \
                     thinner pin"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    /// From where to where the opening is along z, and the panel it starts
    /// in.
    fn span(&self, wing: &Wing) -> Result<([f64; 2], u32), String> {
        let place = |at: &SpanPlace| {
            let panel = wing
                .panels()
                .iter()
                .position(|p| p.number == at.panel)
                .ok_or_else(|| {
                    "a control surface ends in a wing panel that is no longer there: choose its \
                     panel again"
                        .to_owned()
                })?;
            along_panel(
                wing,
                panel,
                at.at,
                "an end of a control surface lies outside its panel",
            )
        };
        let span = [place(&self.start)?, place(&self.end)?];
        if span[1] - span[0] < LEAST_LENGTH + 2.0 * self.end_clearance {
            return Err(
                "a control surface has no length: its end must be farther from the root than its \
                 start"
                    .to_owned(),
            );
        }
        Ok((span, self.start.panel))
    }

    /// How far under the surface an axis at the upper or the lower one is.
    fn inset(&self) -> f64 {
        let hinge = self
            .hinges
            .map_or(0.0, |h| 0.5 * h.pin_diameter + h.thickness + h.clearance);
        hinge.max(self.gap).max(0.5)
    }

    fn axis(&self, wing: &Wing, span: [f64; 2]) -> Result<[Vec3; 2], String> {
        let point = |z: f64| -> Vec3 {
            let share = (z - span[0]) / (span[1] - span[0]);
            let at = wing.at(z, self.hinge[0] + share * (self.hinge[1] - self.hinge[0]));
            let across = sub(at.upper, at.lower);
            let up = unit(across).unwrap_or([0.0, 1.0, 0.0]);
            match self.height {
                VerticalReference::Upper => add_scaled(at.upper, up, -self.inset()),
                VerticalReference::Lower => add_scaled(at.lower, up, self.inset()),
                VerticalReference::Chord => at.chord_line,
                VerticalReference::Camber => at.camber,
                VerticalReference::Middle => scale(add(at.upper, at.lower), 0.5),
            }
        };
        let axis = span.map(point);
        let way = unit(sub(axis[1], axis[0])).ok_or("a control surface has no length")?;
        // Only the wing's bends can take it off its line by much.
        for station in wing.stations() {
            if station.z <= span[0] || station.z >= span[1] {
                continue;
            }
            let off = sub(point(station.z), axis[0]);
            if norm(add_scaled(off, way, -dot(off, way))) > STRAIGHT {
                return Err(
                    "a control surface goes over a bend of the wing, where its hinge line is not \
                     straight: make one for each panel"
                        .to_owned(),
                );
            }
        }
        Ok(axis)
    }
}

/// The axis' point at `z`.
fn on_axis([a, b]: [Vec3; 2], z: f64) -> Vec3 {
    add_scaled(a, sub(b, a), (z - a[2]) / (b[2] - a[2]))
}

fn frame(wing: &Wing, axis: [Vec3; 2], z: f64) -> Result<Frame, String> {
    let p = on_axis(axis, z);
    let inside = z.clamp(0.0, wing.half_span());
    let [nose, tail] = [0.0, 1.0].map(|ratio| {
        let p = wing.chord_point(inside, ratio);
        [p[0], p[1]]
    });
    let run = vec2::sub(tail, nose);
    let along = vec2::unit(run).ok_or("the wing has no chord there")?;
    Ok(Frame {
        at: [p[0], p[1]],
        nose,
        along,
        up: vec2::perp(along),
        chord: vec2::norm(run),
    })
}

const NO_NOSE: &str = "a control surface has no room between its hinge line and the trailing \
     edge: move the hinge line forward or use a smaller bevel";

/// The section of the control: from the bevelled nose to the wing's trailing
/// edge.
fn profile<'a>(
    wing: &'a Wing,
    axis: [Vec3; 2],
    bevel: f64,
    z: f64,
) -> Result<Vec<Loop<'a>>, String> {
    let frame = frame(wing, axis, z)?;
    let cut = section(wing, z, &whole())?;
    let lean = bevel.tan();
    // Where the nose's upper or lower side, a line from the axis, comes to
    // the surface.
    let corner = |side: Side| -> Result<f64, String> {
        let (i, sign) = match side {
            Side::Upper => (0, 1.0),
            Side::Lower => (1, -1.0),
        };
        let way = vec2::add(vec2::scale(frame.up, sign), vec2::scale(frame.along, lean));
        let off = |w: f64| -> Option<f64> {
            let p = cut.curves[i].at(w).ok()?;
            Some(sign * vec2::cross(way, vec2::sub(p, frame.at)))
        };
        let [from, to] = cut.range[i];
        let (a, b) = (off(from), off(to));
        match (a, b) {
            (Some(a), Some(b)) if a > 0.0 && b < 0.0 => {
                root(&off, from, to).ok_or_else(|| NO_NOSE.to_owned())
            }
            _ => Err(NO_NOSE.to_owned()),
        }
    };
    let (above, below) = (corner(Side::Upper)?, corner(Side::Lower)?);
    let upper = Edge::along_side("upper", &cut, Side::Upper, [above, cut.range[0][1]])?;
    let lower = Edge::along_side("lower", &cut, Side::Lower, [below, cut.range[1][1]])?;
    let (top, bottom) = (upper.from, lower.from);
    let mut edges = vec![lower];
    edges.extend(closed_by(&cut.rear, ""));
    edges.push(upper.turned());
    edges.push(Edge::straight("nose_upper", top, frame.at));
    edges.push(Edge::straight("nose_lower", frame.at, bottom));
    Ok(vec![edges])
}

/// The section of what is cut from the wing: all behind the wing's face.
fn cleared<'a>(wing: &Wing, axis: [Vec3; 2], gap: f64, z: f64) -> Result<Vec<Loop<'a>>, String> {
    let frame = frame(wing, axis, z)?;
    let face = vec2::add(frame.at, vec2::scale(frame.along, -gap));
    let corner = |back: f64, up: f64| {
        vec2::add(
            vec2::add(face, vec2::scale(frame.along, back * frame.chord)),
            vec2::scale(frame.up, up * frame.chord),
        )
    };
    let points = [
        corner(0.0, -1.0),
        corner(1.5, -1.0),
        corner(1.5, 1.0),
        corner(0.0, 1.0),
    ];
    let names = ["beyond_lower", "beyond_rear", "beyond_upper", "face"];
    Ok(vec![
        (0..4)
            .map(|i| Edge::straight(names[i], points[i], points[(i + 1) % 4]))
            .collect(),
    ])
}

/// A control on the wing.
pub fn control(wing: &Wing, spec: &ControlSpec) -> Result<Control, Refusal> {
    made(wing, spec).map_err(|why| Refusal::part(why, 'c', spec.number))
}

fn made(wing: &Wing, spec: &ControlSpec) -> Result<Control, String> {
    spec.check()?;
    let (span, panel) = spec.span(wing)?;
    let axis = spec.axis(wing, span)?;
    let longest = wing
        .placement(span[0])
        .chord
        .max(wing.placement(span[1]).chord);
    let ends = [span[0] + spec.end_clearance, span[1] - spec.end_clearance];
    let places = with_stations(wing, ends[0], ends[1], &[]);
    let body = solid(
        &places,
        longest,
        &|z| profile(wing, axis, spec.bevel, z),
        "a control surface",
    )?;
    let opening = solid(
        &with_stations(wing, span[0], span[1], &[]),
        longest,
        &|z| cleared(wing, axis, spec.gap, z),
        "the opening for a control surface",
    )?;
    let hinges = match &spec.hinges {
        Some(own) => hinges(wing, axis, ends, own)?,
        None => Vec::new(),
    };
    Ok(Control {
        number: spec.number,
        panel,
        span,
        axis,
        body,
        opening,
        hinges,
    })
}

/// The hinges between the control's ends, each in the middle of its share.
fn hinges(
    wing: &Wing,
    axis: [Vec3; 2],
    ends: [f64; 2],
    spec: &HingeSpec,
) -> Result<Vec<Hinge>, String> {
    let way = unit(sub(axis[1], axis[0])).ok_or(NO_NOSE)?;
    let length = (ends[1] - ends[0]) / way[2];
    if f64::from(spec.count) * spec.width > length {
        return Err(
            "the hinges of a control surface do not fit beside each other: use fewer or \
             narrower ones"
                .to_owned(),
        );
    }
    (0..spec.count)
        .map(|i| {
            let share = (f64::from(i) + 0.5) / f64::from(spec.count);
            let z = ends[0] + share * (ends[1] - ends[0]);
            let at = on_axis(axis, z);
            let [nose, tail] = [0.0, 1.0].map(|ratio| wing.chord_point(z, ratio));
            let chord = sub(tail, nose);
            hinge(at, way, chord, spec)
                .ok_or_else(|| "a hinge of a control surface has no direction".to_owned())
        })
        .collect()
}

fn hinge(at: Vec3, way: Vec3, chord: Vec3, spec: &HingeSpec) -> Option<Hinge> {
    let aft = unit(add_scaled(chord, way, -dot(chord, way)))?;
    let up = {
        let up = cross(way, aft);
        if up[1] < 0.0 { scale(up, -1.0) } else { up }
    };
    let pin = 0.5 * spec.pin_diameter;
    let barrel = pin + spec.thickness;
    let half = 0.5 * spec.width;
    let clear = spec.clearance;
    // The plane square to the axis at a distance from the hinge's middle.
    let plane = |along: f64| Plane::across(way, add_scaled(at, way, along));
    // A bar along the axis from `low` to `high` aft of it.
    let bar = |[from, to]: [f64; 2], [low, high]: [f64; 2], thick: f64| -> Option<Run> {
        let corners = |along: f64| -> Corners {
            let middle = add_scaled(at, way, along);
            let corner = |x: f64, y: f64| add_scaled(add_scaled(middle, aft, x), up, y);
            [
                corner(low, thick),
                corner(high, thick),
                corner(high, -thick),
                corner(low, -thick),
            ]
        };
        Some(corner_run(
            [plane(from)?, plane(to)?],
            [corners(from), corners(to)],
            None,
        ))
    };
    let rod = |[from, to]: [f64; 2], radius: f64| -> Option<Run> {
        Some(Run {
            from: add_scaled(at, way, from),
            to: add_scaled(at, way, to),
            ends: [plane(from)?, plane(to)?],
            section: RunSection::Round { radius, bore: None },
            seam: None,
        })
    };
    let third = spec.width / 3.0;
    let slack = 0.5 * clear.min(0.2 * third);
    // The outer thirds hold the pin on the wing's side, the middle one on
    // the control's.
    let outer = [[-half, -half + third - slack], [half - third + slack, half]];
    let middle = [-half + third + slack, half - third - slack];
    let thick = 0.5 * spec.thickness;
    let short = barrel + clear;
    let whole = [-half, half];
    let fixed = Leaf {
        plates: vec![
            bar(outer[0], [-spec.leaf, 0.0], thick)?,
            bar(outer[1], [-spec.leaf, 0.0], thick)?,
            bar(whole, [-spec.leaf, -short], thick)?,
        ],
        barrels: vec![rod(outer[0], barrel)?, rod(outer[1], barrel)?],
    };
    let moving = Leaf {
        plates: vec![
            bar(middle, [0.0, spec.leaf], thick)?,
            bar(whole, [short, spec.leaf], thick)?,
        ],
        barrels: vec![rod(middle, barrel)?],
    };
    let wide = [-half - clear, half + clear];
    let recess = |low: f64, high: f64| -> Option<Vec<Run>> {
        Some(vec![
            bar(wide, [low, high], thick + clear)?,
            rod(wide, barrel + clear)?,
        ])
    };
    Some(Hinge {
        at,
        fixed,
        moving,
        pin: rod(whole, pin)?,
        fixed_recess: recess(-spec.leaf - clear, 0.0)?,
        moving_recess: recess(0.0, spec.leaf + clear)?,
    })
}

/// How far in front of its tail the rib in `seat` ends for a control behind
/// it; None where the control's opening does not take the rib's whole
/// thickness, or is not there.
pub fn rib_end(wing: &Wing, seat: &Seat, control: &Control, gap: f64) -> Option<f64> {
    let half = 0.5 * seat.thickness;
    let mut most: Option<f64> = None;
    for off in [-half, 0.0, half] {
        // A rib that leans is looked at where its plane meets the axis.
        let [a, b] = control.axis;
        let way = sub(b, a);
        let across = dot(way, seat.normal);
        let share = (off + dot(sub(seat.plane.origin, a), seat.normal)) / across;
        let z = a[2] + share * way[2];
        if !(z >= control.span[0] - 1e-9 && z <= control.span[1] + 1e-9) {
            return None;
        }
        let frame = frame(wing, control.axis, z).ok()?;
        let place = vec2::dot(vec2::sub(frame.at, frame.nose), frame.along) - gap;
        let left = frame.chord - place;
        most = Some(most.map_or(left, |m| m.max(left)));
    }
    most
}

/// Whether a rib is partly in a control's opening.
pub fn rib_beside(seat: &Seat, control: &Control) -> bool {
    let half = 0.5 * seat.thickness;
    let z = seat.at[2];
    z + half > control.span[0] + TOUCHES && z - half < control.span[1] - TOUCHES
}

/// `p` turned about the axis, positive: what is behind it goes down.
pub fn turned(axis: [Vec3; 2], p: Vec3, angle: f64) -> Vec3 {
    let Some(way) = unit(sub(axis[1], axis[0])) else {
        return p;
    };
    let from = sub(p, axis[0]);
    let along = scale(way, dot(from, way));
    let out = sub(from, along);
    let (sin, cos) = angle.sin_cos();
    // `way` runs outwards and x aft: way × aft is up, so down is the turn
    // against it.
    let side = cross(way, out);
    add(axis[0], add(along, add_scaled(scale(out, cos), side, -sin)))
}

/// The angles a control is looked at, from the farthest up to the farthest
/// down.
fn angles(spec: &ControlSpec) -> Vec<f64> {
    const STEPS: i32 = 24;
    let [up, down] = spec.travel;
    let mut out: Vec<f64> = (0..=STEPS)
        .map(|i| spec.neutral - up + (up + down) * f64::from(i) / f64::from(STEPS))
        .collect();
    out.push(spec.neutral);
    out
}

/// What a control touches where it stands and on its way: the wing's face,
/// what is beside its ends, and the members given.
pub fn control_findings(
    wing: &Wing,
    spec: &ControlSpec,
    control: &Control,
    members: &[Member],
) -> Result<Vec<Finding>, Refusal> {
    let about = |why: String| Refusal::part(why, 'c', spec.number);
    let mut findings = Vec::new();
    let mut tell = |message: &str, spars: Vec<u32>, at: Vec3, amount: f64| {
        findings.push(Finding {
            kind: FindingKind::ControlTravel,
            rib: None,
            spars,
            parts: vec![('c', spec.number)],
            message: message.to_owned(),
            points: vec![at],
            amount: Some(amount),
        });
    };
    // A member behind the wing's face is where the control is.
    for member in members {
        let mut worst: Option<(f64, Vec3)> = None;
        for run in &member.runs {
            const PLACES: usize = 8;
            for i in 0..=PLACES {
                let z = run.from[2] + (run.to[2] - run.from[2]) * i as f64 / PLACES as f64;
                if z < control.span[0] || z > control.span[1] {
                    continue;
                }
                let frame = frame(wing, control.axis, z).map_err(about)?;
                let aft = [frame.along[0], frame.along[1], 0.0];
                let Some(p) = run.nearest_along(z, aft) else {
                    continue;
                };
                let past = vec2::dot(vec2::sub([p[0], p[1]], frame.at), frame.along) + spec.gap;
                if past > TOUCHES && worst.is_none_or(|w| past > w.0) {
                    worst = Some((past, p));
                }
            }
        }
        if let Some((deep, at)) = worst {
            tell(
                "A spar or a part of a joint runs into a control surface: move the hinge line or \
                 end it before the control.",
                vec![member.spar],
                at,
                deep,
            );
        }
    }
    // The nose and the ends, all through the travel.
    let points = outline_points(control);
    let mut face: Option<(f64, Vec3)> = None;
    let mut beside: Option<(f64, Vec3)> = None;
    for angle in angles(spec) {
        for p in &points {
            let q = turned(control.axis, *p, angle);
            let z = q[2].clamp(control.span[0], control.span[1]);
            let frame = frame(wing, control.axis, z).map_err(about)?;
            let from = vec2::sub([q[0], q[1]], frame.at);
            let past = -(vec2::dot(from, frame.along) + spec.gap);
            if past > TOUCHES && inside(wing, &frame, q, z) && face.is_none_or(|f| past > f.0) {
                face = Some((past, q));
            }
            let out = (control.span[0] - q[2]).max(q[2] - control.span[1]);
            if out > TOUCHES && inside(wing, &frame, q, z) && beside.is_none_or(|b| out > b.0) {
                beside = Some((out, q));
            }
        }
    }
    if let Some((deep, at)) = face {
        tell(
            "A control surface runs into the wing in front of it on its way: use a larger bevel \
             or gap, or less travel.",
            Vec::new(),
            at,
            deep,
        );
    }
    if let Some((deep, at)) = beside {
        tell(
            "A control surface runs into the wing beside its end on its way: use a larger end \
             clearance or less travel.",
            Vec::new(),
            at,
            deep,
        );
    }
    Ok(findings)
}

/// Whether a point lies between the wing's two surfaces.
fn inside(wing: &Wing, frame: &Frame, q: Vec3, z: f64) -> bool {
    let along = vec2::dot(vec2::sub([q[0], q[1]], frame.nose), frame.along) / frame.chord;
    if !(0.0..=1.0).contains(&along) {
        return false;
    }
    let at = wing.at(z, along);
    let height = |p: Vec3| vec2::dot(vec2::sub([p[0], p[1]], frame.nose), frame.up);
    let y = height(q);
    y < height(at.upper) - TOUCHES && y > height(at.lower) + TOUCHES
}

/// Points round the control's sections: those of its ends and, as its faces
/// are straight or nearly so between them, what lies between two of them.
fn outline_points(control: &Control) -> Vec<Vec3> {
    let ends: Vec<Vec<Vec3>> = control
        .body
        .faces
        .iter()
        .map(|face| {
            face.loops
                .iter()
                .flatten()
                .flat_map(|s| crate::planar::dots(&s.geometry))
                .map(|p| level(face.plane.origin[2]).point(p))
                .collect()
        })
        .collect();
    let mut out: Vec<Vec3> = ends.concat();
    if let [a, b] = &ends[..]
        && a.len() == b.len()
    {
        for share in [0.25, 0.5, 0.75] {
            out.extend(
                a.iter()
                    .zip(b)
                    .map(|(a, b)| add_scaled(*a, sub(*b, *a), share)),
            );
        }
    }
    out
}
