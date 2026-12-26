// SPDX-License-Identifier: MIT
//! Section hatching chosen per body or occurrence on a drawing sheet
//! (mitcad#3135; reference/drawing-views.md, "Section hatching per body"): what a sheet
//! keeps of it.
//!
//! By ISO 128-50 adjacent bodies are hatched in different directions or
//! spacings, and one body keeps its hatching in every view of the sheet;
//! by ISO 128-44 some bodies (balls, rollers, pins, keys, fasteners) are
//! not cut when the plane runs along them, but drawn in their outline. The
//! drawing gives touching bodies different patterns by itself; a sheet's
//! choices ([`HatchChoice`]) fix a body's or an occurrence's direction and
//! spacing, or leave it unsectioned (or sectioned again where its library
//! component says it is not). They hold in every section, detail and
//! broken view of the sheet.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::features::OccurrencePath;
use crate::ids::{BodyUid, OccurrenceUid};

/// The direction of hatch lines on the sheet: 45° or 135° from its x
/// axis, counter-clockwise. In files and commands the number of degrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum HatchAngle {
    /// Rising to the right: the drawing's plain hatching.
    #[default]
    Deg45,
    /// Falling to the right.
    Deg135,
}

impl HatchAngle {
    /// Its degrees.
    pub fn degrees(self) -> f64 {
        match self {
            Self::Deg45 => 45.0,
            Self::Deg135 => 135.0,
        }
    }

    /// The angle of `degrees`, 45 or 135; None for any other.
    pub fn of_degrees(degrees: f64) -> Option<Self> {
        if (degrees - 45.0).abs() < 1e-9 {
            Some(Self::Deg45)
        } else if (degrees - 135.0).abs() < 1e-9 {
            Some(Self::Deg135)
        } else {
            None
        }
    }

    /// The other direction.
    pub fn other(self) -> Self {
        match self {
            Self::Deg45 => Self::Deg135,
            Self::Deg135 => Self::Deg45,
        }
    }
}

impl Serialize for HatchAngle {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(match self {
            Self::Deg45 => 45,
            Self::Deg135 => 135,
        })
    }
}

impl<'de> Deserialize<'de> for HatchAngle {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let degrees = f64::deserialize(d)?;
        Self::of_degrees(degrees).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "a hatch's angle is 45 or 135 degrees, not {degrees}"
            ))
        })
    }
}

/// The narrowest and the widest spacing of hatch lines a choice may give,
/// paper mm.
pub const HATCH_SPACING_MIN: f64 = 0.5;
pub const HATCH_SPACING_MAX: f64 = 20.0;

/// A sheet's choice (mitcad#3135) for the cut faces of one body (`body`,
/// where `occurrence` places it: a path from the drawing's component; its
/// own placement when left out) or of every body an occurrence places
/// (`occurrence` alone: a component and its components): the direction and
/// the spacing of their hatch lines, and whether they are cut at all. What
/// it leaves out stays the drawing's own (the direction and spacing it
/// gives touching bodies, the library's not-sectioned). A body's choice
/// wins over its occurrence's, a deeper occurrence's over the one it lies
/// in, each field on its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HatchChoice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<HatchAngle>,
    /// Between the hatch lines, paper mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    /// False: not sectioned (ISO 128-44), drawn whole in its outline
    /// without hatching while the bodies beside it are cut; true:
    /// sectioned, also where its library component says it is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sectioned: Option<bool>,
}

impl HatchChoice {
    /// The occurrence path it names, empty for none.
    pub fn path(&self) -> &[OccurrenceUid] {
        self.occurrence.as_ref().map_or(&[], |p| p.0.as_slice())
    }

    /// Whether another names the same body or occurrence.
    pub fn same_target(&self, other: &Self) -> bool {
        self.body == other.body && self.path() == other.path()
    }

    /// Whether it chooses nothing (all left to the drawing).
    pub fn is_empty(&self) -> bool {
        self.angle.is_none() && self.spacing.is_none() && self.sectioned.is_none()
    }

    /// What it names, for agents: `the body F2.b0 in O1`, `the occurrence
    /// O1`.
    pub fn target_text(&self) -> String {
        match (&self.body, &self.occurrence) {
            (Some(body), Some(p)) if !p.is_empty() => format!("the body {body} in {p}"),
            (Some(body), _) => format!("the body {body}"),
            (None, Some(p)) => format!("the occurrence {p}"),
            (None, None) => "nothing".to_owned(),
        }
    }

    /// What it names in plain words, for a person (no ids).
    pub fn target_words(&self) -> &'static str {
        match (&self.body, &self.occurrence) {
            (Some(_), _) => "a body",
            (None, Some(_)) => "an occurrence",
            (None, None) => "nothing",
        }
    }

    /// How closely it names a body placed at `path` (lower first): 0 the
    /// body itself, then its occurrences from the deepest; None when it
    /// does not name the body.
    pub fn rank(&self, body: BodyUid, path: &[OccurrenceUid]) -> Option<usize> {
        match self.body {
            Some(own) => (own == body && self.path() == path).then_some(0),
            None => self.occurrence_rank(path),
        }
    }

    /// How closely it names all that is placed at `path` (lower first): 1
    /// that occurrence itself, then those it lies in; None when it does not,
    /// as a body's choice.
    fn occurrence_rank(&self, path: &[OccurrenceUid]) -> Option<usize> {
        let own = self.path();
        (self.body.is_none() && !own.is_empty() && path.starts_with(own))
            .then(|| 1 + path.len() - own.len())
    }

    /// Why it cannot be kept, if it cannot: it names nothing, or its
    /// spacing is out of range.
    pub fn check(&self) -> Result<(), String> {
        if self.body.is_none() && self.path().is_empty() {
            return Err("a hatch choice names a body or an occurrence".to_owned());
        }
        if let Some(spacing) = self.spacing
            && !(HATCH_SPACING_MIN..=HATCH_SPACING_MAX).contains(&spacing)
        {
            return Err(format!(
                "the hatch spacing is {HATCH_SPACING_MIN} to {HATCH_SPACING_MAX} mm on the sheet"
            ));
        }
        Ok(())
    }
}

/// What a sheet's choices give one body (mitcad#3135): each from the
/// closest choice that sets it; None where the drawing decides.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BodyHatch {
    pub angle: Option<HatchAngle>,
    pub spacing: Option<f64>,
    pub sectioned: Option<bool>,
}

/// What `choices` give body `body` placed at `path`.
pub fn body_hatch(choices: &[HatchChoice], body: BodyUid, path: &[OccurrenceUid]) -> BodyHatch {
    closest(choices, |c| c.rank(body, path))
}

/// What `choices` give every body the occurrence at `path` places
/// (mitcad#6651): those of the occurrence and of the ones it lies in.
pub fn occurrence_hatch(choices: &[HatchChoice], path: &[OccurrenceUid]) -> BodyHatch {
    closest(choices, |c| c.occurrence_rank(path))
}

/// Each field from the choice with the lowest `rank` that sets it.
fn closest(choices: &[HatchChoice], rank: impl Fn(&HatchChoice) -> Option<usize>) -> BodyHatch {
    let mut ranked: Vec<(usize, &HatchChoice)> = choices
        .iter()
        .filter_map(|c| rank(c).map(|rank| (rank, c)))
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    BodyHatch {
        angle: ranked.iter().find_map(|(_, c)| c.angle),
        spacing: ranked.iter().find_map(|(_, c)| c.spacing),
        sectioned: ranked.iter().find_map(|(_, c)| c.sectioned),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::FeatureUid;

    fn body(n: u64) -> BodyUid {
        BodyUid {
            feature: FeatureUid(n),
            index: 0,
        }
    }

    /// A body's own choice wins over its occurrence's field by field, and
    /// a choice of another body or occurrence gives nothing (mitcad#3135).
    #[test]
    fn the_closest_choice_gives_each_field() {
        let o1 = OccurrenceUid(1);
        let o2 = OccurrenceUid(2);
        let choices = vec![
            HatchChoice {
                body: None,
                occurrence: Some(OccurrencePath(vec![o1])),
                angle: Some(HatchAngle::Deg135),
                spacing: Some(4.0),
                sectioned: Some(false),
            },
            HatchChoice {
                body: Some(body(7)),
                occurrence: Some(OccurrencePath(vec![o1, o2])),
                angle: None,
                spacing: Some(1.5),
                sectioned: Some(true),
            },
        ];
        let own = body_hatch(&choices, body(7), &[o1, o2]);
        assert_eq!(own.angle, Some(HatchAngle::Deg135));
        assert_eq!(own.spacing, Some(1.5));
        assert_eq!(own.sectioned, Some(true));
        let other = body_hatch(&choices, body(8), &[o1, o2]);
        assert_eq!(other.spacing, Some(4.0));
        assert_eq!(other.sectioned, Some(false));
        assert_eq!(body_hatch(&choices, body(7), &[]), BodyHatch::default());
        // What an occurrence in O1 has of it, without a body's own choice.
        let inside = occurrence_hatch(&choices, &[o1, o2]);
        assert_eq!(inside, other);
        assert_eq!(occurrence_hatch(&choices, &[o2]), BodyHatch::default());
    }

    /// An angle is written as its degrees, and only 45 and 135 are read.
    #[test]
    fn an_angle_is_45_or_135_degrees() {
        let choice = HatchChoice {
            body: Some(body(1)),
            occurrence: None,
            angle: Some(HatchAngle::Deg135),
            spacing: None,
            sectioned: None,
        };
        let text = serde_json::to_value(&choice).unwrap();
        assert_eq!(text["angle"], 135);
        assert_eq!(serde_json::from_value::<HatchChoice>(text).unwrap(), choice);
        assert!(serde_json::from_value::<HatchAngle>(serde_json::json!(60)).is_err());
        let too_wide = HatchChoice {
            spacing: Some(50.0),
            ..choice
        };
        assert!(too_wide.check().is_err());
    }
}
