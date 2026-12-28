// SPDX-License-Identifier: MIT
//! What a shop can cut and bend out of a sheet (mitcad#7292), kept with the
//! Sheet Rules for the Manufacturing Check: how far a hole stays from a
//! bend and from an edge, the smallest hole and web, each a multiple of the
//! sheet's thickness or a length, and the largest blank and longest bend of
//! the machines. Rules without them read as the defaults; a machine's size
//! that is not given is not checked. Nothing here changes a sheet's shape.

use serde::{Deserialize, Serialize};

use crate::parameters::ParamId;
use crate::sheet::TOLERANCE;

/// A size that follows the sheet's thickness, or a length of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LimitSize<P = ParamId> {
    /// So many thicknesses: `{"times": 2}`.
    Times(P),
    /// `{"length": 6}`.
    Length(P),
}

impl<P> LimitSize<P> {
    fn map<Q, E>(
        &self,
        slot: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<LimitSize<Q>, E> {
        Ok(match self {
            Self::Times(times) => LimitSize::Times(f(&format!("{slot}.times"), times)?),
            Self::Length(length) => LimitSize::Length(f(&format!("{slot}.length"), length)?),
        })
    }
}

impl LimitSize<f64> {
    /// The size in a sheet of a thickness, mm.
    pub fn at(&self, thickness: f64) -> f64 {
        match self {
            Self::Times(times) => times * thickness,
            Self::Length(length) => *length,
        }
    }
}

/// The largest sheet the machine takes, mm; either way round.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlankSize<P = ParamId> {
    pub width: P,
    pub length: P,
}

/// The Sheet Rules' values for the Manufacturing Check; those left out are
/// the defaults ([`SheetLimits::hole_to_bend_or_default`] and the rest), or
/// for the machine's sizes not checked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetLimits<P = ParamId> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_to_bend: Option<LimitSize<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_to_edge: Option<LimitSize<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smallest_hole: Option<LimitSize<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smallest_web: Option<LimitSize<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub largest_blank: Option<BlankSize<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longest_bend: Option<P>,
}

/// The defaults, in thicknesses.
pub const HOLE_TO_BEND: f64 = 2.0;
pub const HOLE_TO_EDGE: f64 = 1.5;
pub const SMALLEST_HOLE: f64 = 1.0;
pub const SMALLEST_WEB: f64 = 1.0;

impl<P> Default for SheetLimits<P> {
    fn default() -> Self {
        Self {
            hole_to_bend: None,
            hole_to_edge: None,
            smallest_hole: None,
            smallest_web: None,
            largest_blank: None,
            longest_bend: None,
        }
    }
}

impl<P> SheetLimits<P> {
    /// Whether it gives nothing: the same as rules without it.
    pub fn is_empty(&self) -> bool {
        self.hole_to_bend.is_none()
            && self.hole_to_edge.is_none()
            && self.smallest_hole.is_none()
            && self.smallest_web.is_none()
            && self.largest_blank.is_none()
            && self.longest_bend.is_none()
    }

    pub(crate) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SheetLimits<Q>, E> {
        let mut size = |name: &str, size: &Option<LimitSize<P>>| {
            size.as_ref()
                .map(|size| size.map(&format!("manufacturing.{name}"), f))
                .transpose()
        };
        let hole_to_bend = size("hole_to_bend", &self.hole_to_bend)?;
        let hole_to_edge = size("hole_to_edge", &self.hole_to_edge)?;
        let smallest_hole = size("smallest_hole", &self.smallest_hole)?;
        let smallest_web = size("smallest_web", &self.smallest_web)?;
        Ok(SheetLimits {
            hole_to_bend,
            hole_to_edge,
            smallest_hole,
            smallest_web,
            largest_blank: match &self.largest_blank {
                Some(blank) => Some(BlankSize {
                    width: f("manufacturing.largest_blank.width", &blank.width)?,
                    length: f("manufacturing.largest_blank.length", &blank.length)?,
                }),
                None => None,
            },
            longest_bend: match &self.longest_bend {
                Some(longest) => Some(f("manufacturing.longest_bend", longest)?),
                None => None,
            },
        })
    }
}

impl SheetLimits<f64> {
    /// The limits with every default written out: rules that give a default
    /// say the same as rules that leave it out.
    pub fn filled(&self) -> Self {
        let or = |size: &Option<LimitSize<f64>>, times: f64| {
            Some(size.clone().unwrap_or(LimitSize::Times(times)))
        };
        Self {
            hole_to_bend: or(&self.hole_to_bend, HOLE_TO_BEND),
            hole_to_edge: or(&self.hole_to_edge, HOLE_TO_EDGE),
            smallest_hole: or(&self.smallest_hole, SMALLEST_HOLE),
            smallest_web: or(&self.smallest_web, SMALLEST_WEB),
            largest_blank: self.largest_blank.clone(),
            longest_bend: self.longest_bend,
        }
    }
}

/// Whether a value of these limits' slots is one: more than nothing, or for
/// a distance to keep, nothing at all (0: not kept).
pub(crate) fn limit_value_ok(slot: &str, value: f64) -> bool {
    let distance = slot.starts_with("manufacturing.hole_to_");
    value.is_finite() && (value > TOLERANCE || (distance && value == 0.0))
}

/// What the panel calls a slot of these limits.
pub(crate) fn limit_name(slot: &str) -> &'static str {
    let name = slot.strip_prefix("manufacturing.").unwrap_or(slot);
    match name.split('.').next().unwrap_or(name) {
        "hole_to_bend" => "Hole to Bend",
        "hole_to_edge" => "Hole to Edge",
        "smallest_hole" => "Smallest Hole",
        "smallest_web" => "Smallest Web",
        "largest_blank" => "Largest Blank",
        _ => "Longest Bend",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_follows_the_thickness_or_is_a_length() {
        let read: SheetLimits<f64> = serde_json::from_str(
            r#"{"hole_to_bend": {"times": 3}, "smallest_hole": {"length": 2.5},
                "largest_blank": {"width": 1250, "length": 2500}, "longest_bend": 2000}"#,
        )
        .unwrap();
        assert_eq!(read.hole_to_bend.as_ref().unwrap().at(2.0), 6.0);
        assert_eq!(read.smallest_hole.as_ref().unwrap().at(2.0), 2.5);
        let filled = read.filled();
        assert_eq!(filled.hole_to_edge.unwrap().at(2.0), 3.0);
        assert_eq!(filled.smallest_web.unwrap().at(2.0), 2.0);
        assert_eq!(filled.longest_bend, Some(2000.0));
        assert!(!read.is_empty());
        assert!(SheetLimits::<f64>::default().is_empty());
        assert_eq!(
            serde_json::to_string(&SheetLimits::<f64>::default()).unwrap(),
            "{}"
        );
    }

    #[test]
    fn a_distance_may_be_nothing_and_a_size_may_not() {
        assert!(limit_value_ok("manufacturing.hole_to_bend.times", 0.0));
        assert!(!limit_value_ok("manufacturing.hole_to_bend.times", -1.0));
        assert!(!limit_value_ok("manufacturing.smallest_hole.length", 0.0));
        assert!(!limit_value_ok("manufacturing.longest_bend", f64::NAN));
        assert_eq!(
            limit_name("manufacturing.largest_blank.width"),
            "Largest Blank"
        );
    }
}
