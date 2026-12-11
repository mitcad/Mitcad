// SPDX-License-Identifier: MIT
//! A free edge of a surface body as the source of a projection
//! (mitcad#4138, follow-up of mitcad#4096). A free edge (an edge of one
//! face only, an open edge of a surface) has no topological name of its
//! own, so a linked projection cannot keep it by a name: it keeps the edge
//! as Blend Curve and Composite Curve keep one, by its opening (the loop of
//! free edges along the named faces, the `index`-th of those) and a point
//! on it (`at`, in the coordinates of the body's component). Each recompute
//! finds the free edge of that opening nearest the point again, so the
//! projection follows the surface when it changes.
//!
//! In a definition: `{"free_edges": {"opening": {"faces": [...], "index":
//! k}, "at": [[x, y, z]]}}`, the projection's `body` beside it, the same
//! `free_edges` form as a Blend Curve's free edge end.

use std::fmt;
use std::hash::{Hash, Hasher};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::topo::FaceName;

/// The opening a projected free edge lies on: the `index`-th, in the
/// kernel's order, of the body's open boundaries whose edges bound exactly
/// the named `faces` (the model's `features::patch::Opening`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FreeEdgeOpening {
    pub faces: Vec<FaceName>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub index: u32,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// One free edge of a surface body: the edge of `opening` nearest `at`.
#[derive(Debug, Clone)]
pub struct FreeEdgeSource {
    pub opening: FreeEdgeOpening,
    /// A point on the edge (its middle where the view picked it), in the
    /// coordinates of the body's component.
    pub at: [f64; 3],
}

// Compared and hashed by the point's bits: a source is the same only when
// it was written the same.
impl PartialEq for FreeEdgeSource {
    fn eq(&self, other: &Self) -> bool {
        self.opening == other.opening
            && self
                .at
                .iter()
                .zip(other.at.iter())
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

impl Eq for FreeEdgeSource {}

impl Hash for FreeEdgeSource {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.opening.hash(state);
        for v in self.at {
            v.to_bits().hash(state);
        }
    }
}

/// The written form: `{"opening": {...}, "at": [[x, y, z]]}`, a list of one
/// point as the surface features' openings write their points; one point
/// written bare, `[x, y, z]`, is taken too.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    opening: FreeEdgeOpening,
    at: serde_json::Value,
}

impl FreeEdgeSource {
    /// The source of `{"opening", "at"}` (the inside of `free_edges`);
    /// refused in words when it is not one point on one opening.
    pub fn from_value(value: serde_json::Value) -> Result<Self, String> {
        let written: Written = serde_json::from_value(value).map_err(|e| {
            format!("an open edge is picked by its opening and one point on it: {e}")
        })?;
        let at = one_point(&written.at).ok_or_else(|| {
            "an open edge is picked by one point on it, \"at\": [[x, y, z]]".to_owned()
        })?;
        if at.iter().any(|v| !v.is_finite()) {
            return Err("the point that picks an open edge is not finite".to_owned());
        }
        if written.opening.faces.is_empty() {
            return Err("the opening of an open edge names the faces it runs along".to_owned());
        }
        Ok(Self {
            opening: written.opening,
            at,
        })
    }

    /// `{"opening", "at": [[x, y, z]]}`.
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::json!({
            "opening": self.opening,
            "at": [self.at],
        })
    }
}

/// `[[x, y, z]]` or `[x, y, z]`.
fn one_point(value: &serde_json::Value) -> Option<[f64; 3]> {
    let list = value.as_array()?;
    let point = match list.as_slice() {
        [serde_json::Value::Array(inner)] => inner,
        [_, _, _] => list,
        _ => return None,
    };
    match point.as_slice() {
        [x, y, z] => Some([x.as_f64()?, y.as_f64()?, z.as_f64()?]),
        _ => None,
    }
}

impl Serialize for FreeEdgeSource {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(s)
    }
}

impl<'de> Deserialize<'de> for FreeEdgeSource {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::from_value(serde_json::Value::deserialize(d)?).map_err(D::Error::custom)
    }
}

/// `free edge along F2:side(c1) near (10, 0, 10)`: what messages for
/// agents and the log name it by, and what tells two projected free edges
/// apart (`opening 2 along …` for another than the first opening along
/// those faces).
impl fmt::Display for FreeEdgeSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let faces: Vec<String> = self.opening.faces.iter().map(ToString::to_string).collect();
        write!(f, "free edge")?;
        if self.opening.index != 0 {
            write!(f, " of opening {}", self.opening.index + 1)?;
        }
        write!(
            f,
            " along {} near ({}, {}, {})",
            faces.join(", "),
            self.at[0],
            self.at[1],
            self.at[2]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn face() -> String {
        "F2:side(c1)"
            .parse::<crate::topo::TopoName>()
            .unwrap()
            .to_string()
    }

    #[test]
    fn one_point_written_either_way_reads_the_same_and_writes_as_a_list() {
        let listed = FreeEdgeSource::from_value(
            json!({"opening": {"faces": [face()]}, "at": [[10.0, 0.0, 10.0]]}),
        )
        .unwrap();
        let bare = FreeEdgeSource::from_value(
            json!({"opening": {"faces": [face()]}, "at": [10.0, 0.0, 10.0]}),
        )
        .unwrap();
        assert_eq!(listed, bare);
        assert_eq!(
            serde_json::to_value(&listed).unwrap(),
            json!({"opening": {"faces": [face()]}, "at": [[10.0, 0.0, 10.0]]})
        );
    }

    #[test]
    fn several_points_no_faces_or_other_keys_are_refused() {
        for value in [
            json!({"opening": {"faces": [face()]}, "at": [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]}),
            json!({"opening": {"faces": []}, "at": [[0.0, 0.0, 0.0]]}),
            json!({"opening": {"faces": [face()]}}),
            json!({"opening": {"faces": [face()]}, "at": [[0.0, 0.0, 0.0]], "faces": [face()]}),
        ] {
            assert!(
                FreeEdgeSource::from_value(value.clone()).is_err(),
                "{value}"
            );
        }
    }
}
