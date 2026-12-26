// SPDX-License-Identifier: MIT
//! What a hole callout on a drawing writes besides its hole's own lines
//! (mitcad#6706): the circle its holes lie on with its diameter and the
//! angle between them (`@ Ø190 PCD EQSP`, under ASME `Ø190 B.C. EQSP`),
//! and the placeholders of a Replace Value (`<quantity> Nos ×
//! <hole_specification>`), each filled from the hole as it is now.

use std::f64::consts::TAU;

use mitcad_model::drawing::Standard;

use crate::Units;
use crate::annotate::pattern_circle;

type P2 = [f64; 2];

/// How far a hole's center may lie from the circle, and two centers of one
/// place from each other, mm: a center pattern's tolerance.
const ON_CIRCLE: f64 = 0.01;

/// The circle through the centers of a callout's holes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleCircle {
    /// Millimeters.
    pub diameter: f64,
    /// None where the holes are not evenly spaced.
    pub spacing: Option<HoleSpacing>,
}

/// Holes evenly spaced on their circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoleSpacing {
    /// Between neighbors, radians.
    pub angle: f64,
    /// All the way round; else over a part of the circle.
    pub full: bool,
}

impl HoleCircle {
    /// The circle through the holes' centers in the plane square to them,
    /// mm: None for fewer than three places, for places in a row and for
    /// places on no one circle. Two holes at one place (one behind the
    /// other) are one place on it.
    pub fn through(centers: &[P2]) -> Option<Self> {
        let mut places: Vec<P2> = Vec::new();
        for c in centers {
            if !places
                .iter()
                .any(|p| (p[0] - c[0]).hypot(p[1] - c[1]) <= ON_CIRCLE)
            {
                places.push(*c);
            }
        }
        let (center, radius) = pattern_circle(&places, ON_CIRCLE)?;
        Some(Self {
            diameter: 2.0 * radius,
            spacing: spacing(&places, center, radius),
        })
    }

    /// The line a callout adds: the circle's diameter with `diameter`, how
    /// its holes are spaced with `spacing` (`EQSP` all the way round, else
    /// the angle between neighbors). None when neither is asked for or
    /// known.
    pub fn line(&self, diameter: bool, spacing: bool, units: Units) -> Option<String> {
        let mut words: Vec<String> = Vec::new();
        if diameter {
            let size = self.size(units);
            words.push(match units.standard {
                Standard::Iso => format!("@ {size} PCD"),
                Standard::Asme => format!("{size} B.C."),
            });
        }
        if let Some(even) = self.spacing.filter(|_| spacing) {
            words.push(if even.full {
                "EQSP".to_owned()
            } else {
                even.words(units)
            });
        }
        (!words.is_empty()).then(|| words.join(" "))
    }

    /// `Ø190`, in the sheet's unit.
    fn size(&self, units: Units) -> String {
        format!("Ø{}", units.length(self.diameter))
    }
}

impl HoleSpacing {
    /// `30°`.
    fn words(&self, units: Units) -> String {
        format!("{}°", units.number(self.angle.to_degrees(), 2))
    }
}

/// The even spacing of places on a circle: every gap between neighbors
/// alike, or every one but the widest (holes on a part of the circle).
fn spacing(places: &[P2], center: P2, radius: f64) -> Option<HoleSpacing> {
    let mut angles: Vec<f64> = places
        .iter()
        .map(|p| (p[1] - center[1]).atan2(p[0] - center[0]).rem_euclid(TAU))
        .collect();
    angles.sort_by(f64::total_cmp);
    let mut gaps: Vec<f64> = angles.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.push(angles.first()? + TAU - angles.last()?);
    gaps.sort_by(f64::total_cmp);
    // Both ends of a gap may lie off their place by the tolerance.
    let near = 2.0 * ON_CIRCLE / radius.max(ON_CIRCLE);
    let alike = |gaps: &[f64]| match (gaps.first(), gaps.last()) {
        (Some(least), Some(most)) => most - least <= 2.0 * near,
        _ => false,
    };
    let mean = |gaps: &[f64]| gaps.iter().sum::<f64>() / gaps.len() as f64;
    if alike(&gaps) {
        return Some(HoleSpacing {
            angle: mean(&gaps),
            full: true,
        });
    }
    gaps.pop();
    alike(&gaps).then(|| HoleSpacing {
        angle: mean(&gaps),
        full: false,
    })
}

/// What a hole callout writes, worked out from its hole.
#[derive(Debug, Clone, PartialEq)]
pub struct HoleWords {
    /// The holes it stands for, 1 for one.
    pub count: usize,
    /// The hole's lines with the count in front (`4x Ø6.6 ↧ 20`).
    pub lines: Vec<String>,
    /// The hole's lines without the count.
    pub specification: Vec<String>,
    /// The circle its holes lie on.
    pub circle: Option<HoleCircle>,
}

impl HoleWords {
    /// The words of a round face or edge that is no counted hole.
    pub fn single(lines: Vec<String>) -> Self {
        Self {
            count: 1,
            specification: lines.clone(),
            lines,
            circle: None,
        }
    }

    /// The value of a placeholder, by its name without the brackets.
    fn value(&self, name: &str, units: Units) -> Value {
        let filled = match name.to_ascii_lowercase().as_str() {
            "quantity" => Some(self.count.to_string()),
            "hole_specification" => Some(self.specification.join("\n")),
            "pcd" => self.circle.map(|c| c.size(units)),
            "angle" => self
                .circle
                .and_then(|c| c.spacing)
                .map(|even| even.words(units)),
            _ => return Value::Unknown,
        };
        filled.map_or(Value::Missing, Value::Text)
    }

    /// A Replace Value with its placeholders filled: a name MitCad does
    /// not know and one the holes have no value for stay as typed.
    pub fn fill(&self, template: &str, units: Units) -> Filled {
        let mut filled = Filled::default();
        let mut rest = template;
        while let Some(start) = rest.find('<') {
            filled.text.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let name = after
                .split_once('>')
                .map(|(name, _)| name)
                .filter(|name| is_name(name));
            let Some(name) = name else {
                filled.text.push('<');
                rest = after;
                continue;
            };
            let typed = &rest[start..start + name.len() + 2];
            let kept = match self.value(name, units) {
                Value::Text(text) => {
                    filled.text.push_str(&text);
                    None
                }
                Value::Missing => Some(&mut filled.missing),
                Value::Unknown => Some(&mut filled.unknown),
            };
            if let Some(names) = kept {
                if !names.iter().any(|n| n == typed) {
                    names.push(typed.to_owned());
                }
                filled.text.push_str(typed);
            }
            rest = &rest[start + typed.len()..];
        }
        filled.text.push_str(rest);
        filled
    }
}

/// Whether what stands between `<` and `>` reads as a placeholder's name:
/// letters, digits and underscores, a letter first.
fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

enum Value {
    Text(String),
    Missing,
    Unknown,
}

/// A template with its placeholders filled.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filled {
    pub text: String,
    /// The placeholders MitCad does not know, as typed.
    pub unknown: Vec<String>,
    /// Those it knows but the holes have no value for: the circle of
    /// holes on none, the angle of holes not evenly spaced.
    pub missing: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASME: Units = Units {
        standard: Standard::Asme,
        ..Units::MM
    };

    /// Places on a circle of `radius` about (7, -3), at angles in degrees.
    fn places(radius: f64, degrees: &[f64]) -> Vec<P2> {
        degrees
            .iter()
            .map(|d| {
                let (s, c) = d.to_radians().sin_cos();
                [7.0 + radius * c, -3.0 + radius * s]
            })
            .collect()
    }

    /// `count` places evenly all the way round.
    fn round(radius: f64, count: u32) -> Vec<P2> {
        let degrees: Vec<f64> = (0..count)
            .map(|k| 15.0 + 360.0 * f64::from(k) / f64::from(count))
            .collect();
        places(radius, &degrees)
    }

    fn line(centers: &[P2], units: Units) -> Option<String> {
        HoleCircle::through(centers).and_then(|c| c.line(true, true, units))
    }

    #[test]
    fn holes_all_round_and_over_a_part_of_a_circle() {
        for count in [3, 4, 5, 6, 7] {
            let circle = HoleCircle::through(&round(95.0, count)).unwrap();
            assert!((circle.diameter - 190.0).abs() < 1e-9, "{circle:?}");
            let even = circle.spacing.unwrap();
            assert!(even.full, "{count}: {even:?}");
            assert!((even.angle - TAU / f64::from(count)).abs() < 1e-9);
        }
        assert_eq!(
            line(&round(95.0, 5), Units::MM).as_deref(),
            Some("@ Ø190 PCD EQSP")
        );
        assert_eq!(
            line(&round(95.0, 6), ASME).as_deref(),
            Some("Ø190 B.C. EQSP")
        );
        // Over a part of it, across the angles' start too.
        let part = places(60.0, &[330.0, 0.0, 30.0, 60.0]);
        assert_eq!(line(&part, Units::MM).as_deref(), Some("@ Ø120 PCD 30°"));
        // Uneven: the circle alone.
        let uneven = places(60.0, &[0.0, 20.0, 90.0, 200.0]);
        assert_eq!(line(&uneven, Units::MM).as_deref(), Some("@ Ø120 PCD"));
    }

    #[test]
    fn each_part_of_the_line_is_written_when_asked_for() {
        let circle = HoleCircle::through(&round(95.0, 6)).unwrap();
        let asked = |diameter, spacing| circle.line(diameter, spacing, Units::MM);
        assert_eq!(asked(true, false).as_deref(), Some("@ Ø190 PCD"));
        assert_eq!(asked(false, true).as_deref(), Some("EQSP"));
        assert_eq!(asked(false, false), None);
    }

    #[test]
    fn holes_on_no_circle_have_none() {
        assert_eq!(HoleCircle::through(&[]), None);
        assert_eq!(HoleCircle::through(&round(95.0, 2)), None);
        let row = [[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]];
        assert_eq!(HoleCircle::through(&row), None);
        let mut off = round(95.0, 6);
        off[2][0] += 0.5;
        assert_eq!(HoleCircle::through(&off), None);
        // One behind the other: one place on the circle.
        let mut both = round(95.0, 6);
        both.extend(round(95.0, 6));
        assert_eq!(line(&both, Units::MM).as_deref(), Some("@ Ø190 PCD EQSP"));
    }

    fn words(centers: &[P2]) -> HoleWords {
        HoleWords {
            count: centers.len(),
            lines: vec!["4x Ø17 THRU".to_owned(), "⌴ Ø26 ↧ 5".to_owned()],
            specification: vec!["Ø17 THRU".to_owned(), "⌴ Ø26 ↧ 5".to_owned()],
            circle: HoleCircle::through(centers),
        }
    }

    #[test]
    fn a_template_is_filled_from_the_holes() {
        let four = words(&round(95.0, 4));
        let filled = four.fill(
            "<quantity> Nos × <hole_specification>\n@ <pcd> PCD, <angle>",
            Units::MM,
        );
        assert_eq!(filled.text, "4 Nos × Ø17 THRU\n⌴ Ø26 ↧ 5\n@ Ø190 PCD, 90°");
        assert!(filled.unknown.is_empty() && filled.missing.is_empty());
        assert_eq!(four.fill("<Quantity> OFF", Units::MM).text, "4 OFF");
    }

    #[test]
    fn what_cannot_be_filled_stays_as_typed() {
        let two = words(&round(95.0, 2));
        let filled = two.fill("<quantity>x <pdc> <pcd> <pdc>", Units::MM);
        assert_eq!(filled.text, "2x <pdc> <pcd> <pdc>");
        assert_eq!(filled.unknown, ["<pdc>"]);
        assert_eq!(filled.missing, ["<pcd>"]);
        // No placeholder: every other use of the signs.
        for text in [
            "SEE NOTE 4",
            "Ø < 10 > 5",
            "a <<b",
            "<>",
            "<2 PLACES>",
            "x <",
        ] {
            let filled = two.fill(text, Units::MM);
            assert_eq!(filled.text, text);
            assert!(filled.unknown.is_empty(), "{text}: {filled:?}");
        }
        assert_eq!(two.fill("<<quantity>>", Units::MM).text, "<2>");
    }
}
