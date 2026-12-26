// SPDX-License-Identifier: MIT
//! Blind rivet nuts (mitcad#4346) from `core/model-leaves/data/hole_sizes.json`'s
//! `rivet_nut` section: per thread size M4 to M10 the mounting hole, the
//! body, the flat and the reduced head, and the grip ranges (the wall
//! thickness a nut holds) with the body's length for each. The Hole's
//! Rivet Nut option takes its hole from here (`HoleRivetNut`), Mount
//! Component's rivet-nut holes in tube walls choose the grip from the
//! wall ([`RivetNut::grip_for`], refused in words when no grip holds it),
//! and MitCad's component library makes its rivet nuts from the same rows
//! (`tools/libraries/make-fastener-library.py`), named as
//! [`RivetNut::row`] names them.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// How far a wall may lie outside a grip range and still be held: the
/// import's and the Build tools' geometric tolerance (0.01 mm), so that a
/// wall measured 3.004 mm takes the 0.5 to 3 mm grip.
pub const RIVET_NUT_GRIP_TOLERANCE: f64 = 0.01;

/// A rivet nut's head: the flat head (a wide collar on the sheet) or the
/// reduced head (a small, thin one).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RivetNutHead {
    #[default]
    Flat,
    Reduced,
}

impl RivetNutHead {
    pub const ALL: [Self; 2] = [Self::Flat, Self::Reduced];

    /// Its component's id in MitCad's component library.
    pub fn component(self) -> &'static str {
        match self {
            Self::Flat => "rivet-nut-flat",
            Self::Reduced => "rivet-nut-reduced",
        }
    }
}

/// A rivet nut's material: the rows of the library's components.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RivetNutMaterial {
    #[default]
    Steel,
    Aluminum,
}

impl RivetNutMaterial {
    pub const ALL: [Self; 2] = [Self::Steel, Self::Aluminum];

    /// The name a panel and the library's rows show.
    pub fn title(self) -> &'static str {
        match self {
            Self::Steel => "Steel",
            Self::Aluminum => "Aluminum",
        }
    }
}

/// A grip range of a rivet nut, mm: the walls from `min` to `max` thick
/// that it holds, and its body's length under the head.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RivetNutGrip {
    pub min: f64,
    pub max: f64,
    pub length: f64,
}

impl RivetNutGrip {
    /// The range as the library's rows name it: `0.5-3`.
    pub fn name(&self) -> String {
        format!("{}-{}", number(self.min), number(self.max))
    }

    /// Whether it holds a wall `wall` mm thick (within
    /// [`RIVET_NUT_GRIP_TOLERANCE`]).
    pub fn holds(&self, wall: f64) -> bool {
        wall >= self.min - RIVET_NUT_GRIP_TOLERANCE && wall <= self.max + RIVET_NUT_GRIP_TOLERANCE
    }
}

/// A rivet nut size's dimensions, mm.
#[derive(Debug, Clone, PartialEq)]
pub struct RivetNut {
    /// `M5`.
    pub size: String,
    /// The thread's nominal diameter.
    pub diameter: f64,
    /// The mounting hole's diameter.
    pub hole: f64,
    /// The body's outside diameter.
    pub body: f64,
    /// The flat head's diameter and height.
    pub flat_head: (f64, f64),
    /// The reduced head's diameter and height.
    pub reduced_head: (f64, f64),
    /// The grip ranges, thinnest walls first.
    pub grips: Vec<RivetNutGrip>,
}

impl RivetNut {
    /// A head's diameter and height.
    pub fn head(&self, head: RivetNutHead) -> (f64, f64) {
        match head {
            RivetNutHead::Flat => self.flat_head,
            RivetNutHead::Reduced => self.reduced_head,
        }
    }

    /// The walls the size holds: the thinnest grip's `min` to the thickest
    /// one's `max`.
    pub fn grip_span(&self) -> (f64, f64) {
        let min = self.grips.first().map_or(0.0, |g| g.min);
        let max = self.grips.last().map_or(0.0, |g| g.max);
        (min, max)
    }

    /// The grip range that holds a wall `wall` mm thick (the shortest
    /// body that does), or why none does, in words.
    pub fn grip_for(&self, wall: f64) -> Result<RivetNutGrip, String> {
        if !(wall.is_finite() && wall > 0.0) {
            return Err(format!(
                "a rivet nut {} needs a wall to grip, and none was found under the hole",
                self.size
            ));
        }
        if let Some(grip) = self.grips.iter().find(|g| g.holds(wall)) {
            return Ok(*grip);
        }
        let (min, max) = self.grip_span();
        let thin = wall < min;
        let (size, wall, min, max) = (
            &self.size,
            number(round_micrometre(wall)),
            number(min),
            number(max),
        );
        Err(if thin {
            format!(
                "the wall is too thin for a rivet nut {size}: it is {wall} mm thick, and the rivet \
                 nut grips walls {min} to {max} mm thick; choose another size or a drilled or \
                 tapped hole"
            )
        } else {
            format!(
                "the wall is too thick for a rivet nut {size}: it is {wall} mm thick, and the rivet \
                 nut grips walls {min} to {max} mm thick; choose another size or a drilled or \
                 tapped hole"
            )
        })
    }

    /// The row of the library's rivet nut component (of either head) that
    /// has this size, grip and material: `M5 0.5-3 Steel`.
    pub fn row(&self, grip: &RivetNutGrip, material: RivetNutMaterial) -> String {
        format!("{} {} {}", self.size, grip.name(), material.title())
    }

    /// How far a screw reaches from the top of the rivet nut's head to its
    /// open end, mm: the head's height and the body's length. A screw
    /// through a component on the head goes the component's thickness
    /// (and a washer's) further.
    pub fn screw_reach(&self, head: RivetNutHead, grip: &RivetNutGrip) -> f64 {
        round_micrometre(self.head(head).1 + grip.length)
    }
}

/// `3` for 3.0, `0.5`, `5.5`: as the library's rows write a range.
fn number(value: f64) -> String {
    format!("{value}")
}

fn round_micrometre(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

#[derive(Deserialize)]
struct Table {
    rivet_nut: Section,
}

#[derive(Deserialize)]
struct Section {
    title: String,
    rows: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    size: String,
    hole: f64,
    body: f64,
    flat_head: Head,
    reduced_head: Head,
    grips: Vec<Grip>,
}

#[derive(Deserialize)]
struct Head {
    diameter: f64,
    height: f64,
}

#[derive(Deserialize)]
struct Grip {
    min: f64,
    max: f64,
    length: f64,
}

struct RivetNuts {
    title: String,
    sizes: Vec<RivetNut>,
}

fn table() -> &'static RivetNuts {
    static NUTS: OnceLock<RivetNuts> = OnceLock::new();
    NUTS.get_or_init(|| {
        let table: Table = serde_json::from_str(include_str!("../../../data/hole_sizes.json"))
            .expect("the hole size table is valid JSON");
        let sizes = table
            .rivet_nut
            .rows
            .into_iter()
            .map(|row| {
                let diameter = super::lookup(&row.size)
                    .expect("every rivet nut size is a screw size of the table")
                    .diameter;
                RivetNut {
                    size: row.size,
                    diameter,
                    hole: row.hole,
                    body: row.body,
                    flat_head: (row.flat_head.diameter, row.flat_head.height),
                    reduced_head: (row.reduced_head.diameter, row.reduced_head.height),
                    grips: row
                        .grips
                        .into_iter()
                        .map(|g| RivetNutGrip {
                            min: g.min,
                            max: g.max,
                            length: g.length,
                        })
                        .collect(),
                }
            })
            .collect();
        RivetNuts {
            title: table.rivet_nut.title,
            sizes,
        }
    })
}

/// The rivet nut sizes, smallest first.
pub fn rivet_nuts() -> &'static [RivetNut] {
    &table().sizes
}

/// The sizes' names: `M4` to `M10`.
pub fn rivet_nut_sizes() -> Vec<&'static str> {
    rivet_nuts().iter().map(|n| n.size.as_str()).collect()
}

/// The rivet nut of a size (`M5`, `m5`, ` M5 `), or why there is none.
pub fn rivet_nut(size: &str) -> Result<&'static RivetNut, String> {
    let wanted = size.trim();
    rivet_nuts()
        .iter()
        .find(|n| n.size.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| {
            format!(
                "no rivet nut for the screw size {wanted}: the sizes are {}",
                rivet_nut_sizes().join(", ")
            )
        })
}

/// The title of the section (where its values come from).
pub fn rivet_nut_source() -> &'static str {
    &table().title
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rivet_nuts_have_their_holes_heads_and_grips() {
        // mitcad#4346: M4 to M10, the mounting hole as wide as the body,
        // both heads wider than the hole, grips that follow each other.
        assert_eq!(rivet_nut_sizes(), ["M4", "M5", "M6", "M8", "M10"]);
        let m5 = rivet_nut(" m5 ").unwrap();
        assert_eq!(m5.size, "M5");
        assert_eq!(m5.diameter, 5.0);
        assert_eq!(m5.hole, 7.0);
        assert_eq!(m5.body, 7.0);
        assert_eq!(m5.head(RivetNutHead::Flat), (10.0, 1.0));
        assert_eq!(m5.head(RivetNutHead::Reduced), (8.0, 0.6));
        assert_eq!(m5.grip_span(), (0.5, 5.5));
        for nut in rivet_nuts() {
            assert!(
                nut.hole > nut.diameter && nut.hole >= nut.body,
                "{}",
                nut.size
            );
            for head in RivetNutHead::ALL {
                let (diameter, height) = nut.head(head);
                assert!(diameter > nut.hole && height > 0.0, "{} {head:?}", nut.size);
            }
            assert!(!nut.grips.is_empty(), "{}", nut.size);
            for pair in nut.grips.windows(2) {
                assert_eq!(
                    pair[0].max, pair[1].min,
                    "{}: the grips follow each other",
                    nut.size
                );
                assert!(pair[0].length < pair[1].length, "{}", nut.size);
            }
            for grip in &nut.grips {
                assert!(
                    grip.min < grip.max && grip.length > grip.max,
                    "{}",
                    nut.size
                );
            }
        }
        assert_eq!(rivet_nut("M10").unwrap().hole, 13.0);
        assert!(rivet_nut_source().contains("rivet nuts"));
        let error = rivet_nut("M3").unwrap_err();
        assert_eq!(
            error,
            "no rivet nut for the screw size M3: the sizes are M4, M5, M6, M8, M10"
        );
    }

    #[test]
    fn a_wall_takes_the_grip_that_holds_it_or_is_refused_in_words() {
        // A 40x40x2 tube's 2 mm wall: M5's 0.5 to 3 mm grip, the row
        // `M5 0.5-3 Steel`, a screw reaching 12.5 mm from the flat head's
        // top (1 mm head, 11.5 mm body).
        let m5 = rivet_nut("M5").unwrap();
        let grip = m5.grip_for(2.0).unwrap();
        assert_eq!(grip.name(), "0.5-3");
        assert_eq!(grip.length, 11.5);
        assert_eq!(m5.row(&grip, RivetNutMaterial::Steel), "M5 0.5-3 Steel");
        assert_eq!(
            m5.row(&grip, RivetNutMaterial::Aluminum),
            "M5 0.5-3 Aluminum"
        );
        assert_eq!(m5.screw_reach(RivetNutHead::Flat, &grip), 12.5);
        assert_eq!(m5.screw_reach(RivetNutHead::Reduced, &grip), 12.1);
        // A thicker wall takes the longer body; a wall at a grip's end
        // within 0.01 mm the grip of that end.
        assert_eq!(m5.grip_for(4.0).unwrap().name(), "3-5.5");
        assert_eq!(m5.grip_for(3.004).unwrap().name(), "0.5-3");
        assert_eq!(m5.grip_for(5.505).unwrap().name(), "3-5.5");
        assert_eq!(m5.grip_for(0.495).unwrap().name(), "0.5-3");
        // Outside every grip: refused in words, no names.
        assert_eq!(
            m5.grip_for(8.0).unwrap_err(),
            "the wall is too thick for a rivet nut M5: it is 8 mm thick, and the rivet nut grips \
             walls 0.5 to 5.5 mm thick; choose another size or a drilled or tapped hole"
        );
        assert_eq!(
            m5.grip_for(0.3).unwrap_err(),
            "the wall is too thin for a rivet nut M5: it is 0.3 mm thick, and the rivet nut grips \
             walls 0.5 to 5.5 mm thick; choose another size or a drilled or tapped hole"
        );
        assert!(
            m5.grip_for(0.0)
                .unwrap_err()
                .contains("needs a wall to grip")
        );
        assert!(m5.grip_for(f64::NAN).is_err());
        // M10's grips start at 1 mm.
        assert!(rivet_nut("M10").unwrap().grip_for(0.8).is_err());
        assert_eq!(
            rivet_nut("M10").unwrap().grip_for(5.0).unwrap().length,
            24.5
        );
    }

    #[test]
    fn heads_and_materials_name_their_components_and_rows() {
        assert_eq!(RivetNutHead::Flat.component(), "rivet-nut-flat");
        assert_eq!(RivetNutHead::Reduced.component(), "rivet-nut-reduced");
        assert_eq!(RivetNutHead::default(), RivetNutHead::Flat);
        assert_eq!(RivetNutMaterial::default(), RivetNutMaterial::Steel);
        assert_eq!(
            serde_json::to_value(RivetNutHead::Reduced).unwrap(),
            "reduced"
        );
        assert_eq!(
            serde_json::to_value(RivetNutMaterial::Aluminum).unwrap(),
            "aluminum"
        );
    }
}
