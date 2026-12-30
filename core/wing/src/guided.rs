// SPDX-License-Identifier: MIT
//! Guided wingtips (`docs/wings.md`, "Guided wingtips"): the wing gone on
//! between two curves, one from the last station's leading edge and one from
//! the end of its chord.
//!
//! Every section is parallel to the root. At a distance `z` the one curve is
//! at `L(z)` and the other at `T(z)`; the section there has its chord from
//! `L` to `T`, so the curves give the chord, the sweep, the height and the
//! incidence, and the thickness goes with the chord. The profile goes evenly
//! along z from the last station's to that of the end.
//!
//! - The curves end **apart**: at one distance from the root, where the
//!   section is a plane end. The faces run evenly along z.
//! - They **meet**: the wingtip ends in that point. A round tip's curves run
//!   square to the span there, so the faces run by `v` with
//!   `z = e sin(π v / 2)`, along which such a curve is smooth.
//!
//! The kernel's faces are the skin through as many exact sections as keep it
//! within the tolerance.

use std::f64::consts::FRAC_PI_2;

use mitcad_sketch::geometry::P2;
use mitcad_vec3::vec2;
use mitcad_vec3::{Vec3, add_scaled, distance, norm, sub};

use crate::flow::Cubic;
use crate::loft::{loft, slope};
use crate::shell::{Cap, Role, midway};
use crate::spec::{GuidePoint, GuidedSpec};
use crate::tips::{End, ROLES, Tip, check_end, check_extension, plane_section};
use crate::wing::{MIN_SPAN, Row};

/// Ends of the two curves nearer than this are one point, mm.
const MEET: f64 = 2e-5;

/// How far from the last station's chord a curve may start, and how far
/// apart along z the two may end, mm. What it is off at its start fades out
/// evenly to its end.
const OFF: f64 = 0.01;

impl GuidedSpec {
    /// The chord at the end; None where the two curves meet.
    pub(crate) fn end_chord(&self) -> Option<f64> {
        let (lead, trail) = (self.leading.last()?, self.trailing.last()?);
        let chord = distance(lead.at, trail.at);
        (chord > MEET).then_some(chord)
    }
}

/// A guide curve from the last station outwards.
struct Guide<'a> {
    places: &'a [GuidePoint],
    /// What its start is off by.
    off: Vec3,
    from: f64,
    extension: f64,
}

impl Guide<'_> {
    /// The point of the curve at the distance `z` from the root.
    fn at(&self, z: f64) -> Vec3 {
        let last = self.places.len() - 1;
        let faded = |at: Vec3| {
            let left = 1.0 - ((z - self.from) / self.extension).clamp(0.0, 1.0);
            add_scaled(at, self.off, left)
        };
        if z >= self.places[last].at[2] {
            return faded(self.places[last].at);
        }
        let after = self
            .places
            .partition_point(|place| place.at[2] <= z)
            .clamp(1, last);
        let (a, b) = (&self.places[after - 1], &self.places[after]);
        // About as long as the curve between them: an arc is longer than its
        // chord by a twenty-fourth of its angle's square.
        let bend = distance(a.direction, b.direction);
        let length = distance(a.at, b.at) * (1.0 + bend * bend / 24.0);
        let point = |t: f64, k: usize| {
            Cubic::at(t, length)
                .of([a.at[k], b.at[k]], [a.direction[k], b.direction[k]])
                .0
        };
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            if point(middle, 2) <= z {
                low = middle;
            } else {
                high = middle;
            }
        }
        let t = 0.5 * (low + high);
        faded([point(t, 0), point(t, 1), z])
    }
}

/// The curve goes outwards all along, from the point `start`.
fn guide<'a>(places: &'a [GuidePoint], start: Vec3, which: &str) -> Result<Guide<'a>, String> {
    let [first, .., last] = places else {
        return Err(format!("the wingtip's {which} guide curve has no length"));
    };
    let finite = |p: &GuidePoint| p.at.iter().chain(&p.direction).all(|v| v.is_finite());
    if !places.iter().all(finite) {
        return Err(format!("the wingtip's {which} guide curve is not finite"));
    }
    if distance(first.at, start) > OFF {
        return Err(format!(
            "the wingtip's {which} guide curve must start at the {which} edge of the wing's last \
             section"
        ));
    }
    if places.windows(2).any(|w| w[1].at[2] <= w[0].at[2]) {
        return Err(format!(
            "the wingtip's {which} guide curve must run outwards all the way: it turns back \
             towards the root or goes along it"
        ));
    }
    if first.direction[2] < 1e-3 * norm(first.direction) {
        return Err(format!(
            "the wingtip's {which} guide curve must leave the wing's last section outwards, not \
             along it"
        ));
    }
    Ok(Guide {
        places,
        off: sub(start, first.at),
        from: start[2],
        extension: last.at[2] - start[2],
    })
}

pub(crate) fn guided(end: &End<'_>, spec: &GuidedSpec) -> Result<Tip, String> {
    let from = end.place.z;
    let lead = guide(&spec.leading, end.chord_point(0.0), "leading")?;
    let trail = guide(&spec.trailing, end.chord_point(1.0), "trailing")?;
    if (lead.extension - trail.extension).abs() > OFF {
        return Err(
            "the wingtip's two guide curves must end at the same distance from the root: that is \
             where the wingtip ends"
                .to_owned(),
        );
    }
    let extension = lead.extension;
    check_extension(extension)?;
    let chord = spec.end_chord();
    if chord.is_some_and(|chord| chord < MIN_SPAN) {
        return Err(
            "the wingtip's two guide curves end too close together for a section between them: \
             let them meet in one point or end farther apart"
                .to_owned(),
        );
    }
    let meets = chord.is_none();
    let (inner, outer) = (end.wing.last_unit(), end.wing.end_unit());
    let blended = !meets && inner != outer;
    // How far along the tip, and where the section there has its chord.
    let share = |v: f64| if meets { (FRAC_PI_2 * v).sin() } else { v };
    let chord_at = |v: f64| -> [P2; 2] {
        // The two curves' own ends, however far apart along z they are.
        [&lead, &trail].map(|guide| {
            let at = guide.at(from + guide.extension * share(v));
            [at[0], at[1]]
        })
    };
    let start = chord_at(0.0);
    let first = vec2::sub(start[1], start[0]);
    const PLACES: usize = 96;
    for i in 1..=PLACES {
        let v = i as f64 / PLACES as f64;
        if meets && i == PLACES {
            break;
        }
        let [a, b] = chord_at(v);
        if vec2::dot(vec2::sub(b, a), first) <= 0.0 {
            return Err(
                "the wingtip's two guide curves cross: the leading one must stay ahead of the \
                 trailing one all the way"
                    .to_owned(),
            );
        }
        if blended && i % 6 == 0 {
            inner.between(outer, v)?.check_crossing().map_err(|_| {
                "the profiles of the wing's last station and of the wingtip's end are too \
                     different: the wingtip's surfaces cross between them"
                    .to_owned()
            })?;
        }
    }
    let poles = |v: f64| -> Result<[Vec<P2>; 2], String> {
        let [a, b] = chord_at(v);
        let along = vec2::sub(b, a);
        let place = |p: &P2| {
            [
                a[0] + p[0] * along[0] - p[1] * along[1],
                a[1] + p[0] * along[1] + p[1] * along[0],
            ]
        };
        let unit = if blended {
            inner.between(outer, v)?
        } else {
            inner.clone()
        };
        Ok([unit.upper, unit.lower].map(|curve| curve.control.iter().map(place).collect()))
    };
    // The two sections are on the same knots: said once, not for each place.
    poles(0.0)?;
    let ends = [&spec.leading, &spec.trailing].map(|places| places[places.len() - 1].at);
    let point = midway(ends[0], ends[1]);
    let row = |v: f64| -> Row {
        // The last station's own section, and the end, to the last bit.
        if v <= 0.0 {
            return end.row.clone();
        }
        if meets && v >= 1.0 {
            return end.row.with(&end.row, |_, _| point);
        }
        let z = from + extension * share(v);
        let [upper, lower] = poles(v)
            .unwrap_or_default()
            .map(|poles| poles.into_iter().map(|[x, y]| [x, y, z]).collect());
        Row { upper, lower }
    };
    const STEP: f64 = 1.0 / 64.0;
    let slopes = [slope(&row, 0.0, STEP), slope(&row, 1.0, -STEP)];
    let skin = loft(
        (0..=8).map(|i| f64::from(i) / 8.0).collect(),
        &row,
        &slopes,
        end.tolerance,
        "a guide curve of the wingtip bends too sharply to be followed: use one without corners \
         that runs outwards, and only where the two curves meet square to the span",
    )?;
    let patches = skin.patches(end.wing.knots(), ROLES);
    if meets {
        return Ok(Tip::new(end, extension, patches, None));
    }
    let [upper, lower] = poles(1.0)?;
    let section = plane_section(end.wing.knots(), upper, lower);
    check_end(end, &section)?;
    let cap = Cap::section(
        Role::Tip,
        [0.0, 0.0, from + extension],
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        &section,
    );
    Ok(Tip::new(end, extension, patches, Some((cap, &section))))
}
