// SPDX-License-Identifier: MIT
//! A sketch's origin chosen on its plane (mitcad#3204, GitHub
//! mitcad/Mitcad#775): the centre of the planar face the sketch lies on, a
//! vertex of a body, a circular edge's centre (a straight edge's middle) or
//! a construction point, kept with the sketch (`origin` in its definition)
//! and found again at every evaluation, so that it follows the face or the
//! point when an earlier feature changes them.
//!
//! The point, projected onto the plane along its normal, becomes the origin
//! of the plane's frame; the plane's axes stay. The sketch's own frame
//! (`frame`) and its placement (`placement`: Move X, Move Y, Angle, Offset,
//! Flip) then act on that frame as they act on the plane's, so the sketch's
//! axes, which Mirror and Circular Pattern use, run through the chosen
//! origin. Without an origin the plane's own frame is used, as before.
//!
//! Written in the sketch's definition as `"origin": "face_center"`,
//! `{"vertex": "V{…}", "body": "F2.b0"}`, `{"edge": "E{…}", "body":
//! "F2.b0"}` or `{"point": "F7"}`.

use std::collections::BTreeSet;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ids::{BodyUid, FeatureUid};
use crate::profile::SketchFrame;
use crate::topo::{EdgeName, VertexName};

/// Where a sketch's origin is on its plane; see the module.
#[derive(Debug, Clone, PartialEq)]
pub enum SketchOrigin {
    /// The centre of the planar face the sketch lies on: the middle of the
    /// face's outline along the plane's axes.
    FaceCenter,
    /// A vertex of a body.
    Vertex { vertex: VertexName, body: BodyUid },
    /// A circular edge's centre, or a straight edge's middle.
    Edge { edge: EdgeName, body: BodyUid },
    /// A construction point feature before the sketch.
    Point(FeatureUid),
}

impl SketchOrigin {
    /// The features the origin is found from (not the face of
    /// [`SketchOrigin::FaceCenter`], which is the plane's).
    pub fn features(&self) -> BTreeSet<FeatureUid> {
        match self {
            Self::FaceCenter => BTreeSet::new(),
            Self::Vertex { vertex, body } => {
                let mut features: BTreeSet<FeatureUid> =
                    vertex.faces().iter().flat_map(|f| f.features()).collect();
                features.insert(body.feature);
                features
            }
            Self::Edge { edge, body } => {
                let mut features = edge.features();
                features.insert(body.feature);
                features
            }
            Self::Point(uid) => BTreeSet::from([*uid]),
        }
    }

    /// The body whose vertex or edge it is.
    pub fn body(&self) -> Option<BodyUid> {
        match self {
            Self::Vertex { body, .. } | Self::Edge { body, .. } => Some(*body),
            Self::FaceCenter | Self::Point(_) => None,
        }
    }
}

/// `plane` with its origin moved to `point` projected onto it along its
/// normal; its axes kept.
pub fn moved_to(plane: &SketchFrame, point: [f64; 3]) -> SketchFrame {
    let n = plane.normal();
    let d: f64 = (0..3).map(|i| (point[i] - plane.origin[i]) * n[i]).sum();
    SketchFrame {
        origin: std::array::from_fn(|i| point[i] - d * n[i]),
        x_axis: plane.x_axis,
        y_axis: plane.y_axis,
    }
}

/// The middle of points' extent along a plane's x and y axes, on the
/// plane: the centre of a face from points of its outline. None without
/// points.
pub fn extent_middle(plane: &SketchFrame, points: &[[f64; 3]]) -> Option<[f64; 3]> {
    if points.is_empty() {
        return None;
    }
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for p in points {
        let d: [f64; 3] = std::array::from_fn(|i| p[i] - plane.origin[i]);
        for (k, axis) in [plane.x_axis, plane.y_axis].into_iter().enumerate() {
            let at: f64 = (0..3).map(|i| d[i] * axis[i]).sum();
            low[k] = low[k].min(at);
            high[k] = high[k].max(at);
        }
    }
    let (x, y) = ((low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0);
    let middle: [f64; 3] =
        std::array::from_fn(|i| plane.origin[i] + x * plane.x_axis[i] + y * plane.y_axis[i]);
    middle.iter().all(|v| v.is_finite()).then_some(middle)
}

/// The file and command form.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OriginRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vertex: Option<VertexName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edge: Option<EdgeName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    point: Option<FeatureUid>,
}

const FACE_CENTER: &str = "face_center";

impl Serialize for SketchOrigin {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let none = OriginRef {
            vertex: None,
            edge: None,
            body: None,
            point: None,
        };
        match self {
            Self::FaceCenter => serializer.serialize_str(FACE_CENTER),
            Self::Vertex { vertex, body } => OriginRef {
                vertex: Some(vertex.clone()),
                body: Some(*body),
                ..none
            }
            .serialize(serializer),
            Self::Edge { edge, body } => OriginRef {
                edge: Some(edge.clone()),
                body: Some(*body),
                ..none
            }
            .serialize(serializer),
            Self::Point(uid) => OriginRef {
                point: Some(*uid),
                ..none
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for SketchOrigin {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        const EXPECTED: &str = "a sketch origin is \"face_center\", {\"vertex\": ..., \"body\": \
                                ...}, {\"edge\": ..., \"body\": ...} or {\"point\": \"F7\"}";
        match serde_json::Value::deserialize(deserializer)? {
            serde_json::Value::String(text) if text == FACE_CENTER => Ok(Self::FaceCenter),
            value @ serde_json::Value::Object(_) => {
                let found: OriginRef = serde_json::from_value(value).map_err(D::Error::custom)?;
                match found {
                    OriginRef {
                        vertex: Some(vertex),
                        edge: None,
                        body: Some(body),
                        point: None,
                    } => Ok(Self::Vertex { vertex, body }),
                    OriginRef {
                        vertex: None,
                        edge: Some(edge),
                        body: Some(body),
                        point: None,
                    } => Ok(Self::Edge { edge, body }),
                    OriginRef {
                        vertex: None,
                        edge: None,
                        body: None,
                        point: Some(point),
                    } => Ok(Self::Point(point)),
                    _ => Err(D::Error::custom(EXPECTED)),
                }
            }
            _ => Err(D::Error::custom(EXPECTED)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SketchOrigin, extent_middle, moved_to};
    use crate::profile::SketchFrame;

    #[test]
    fn origins_are_written_and_read_back() {
        for text in [
            r#""face_center""#,
            r#"{"vertex":"V{F2:a|F2:b|F2:c}","body":"F2.b0"}"#,
            r#"{"edge":"E{F2:end(r{c1})|F2:side(c1)}","body":"F2.b0"}"#,
            r#"{"point":"F7"}"#,
        ] {
            let origin: SketchOrigin = serde_json::from_str(text).unwrap();
            let written = serde_json::to_value(&origin).unwrap();
            assert_eq!(
                written,
                serde_json::from_str::<serde_json::Value>(text).unwrap()
            );
        }
        assert_eq!(
            serde_json::from_str::<SketchOrigin>(r#"{"point":"F7"}"#).unwrap(),
            SketchOrigin::Point("F7".parse().unwrap())
        );
        for wrong in [
            r#""center""#,
            r#"{"vertex":"V{F2:a|F2:b|F2:c}"}"#,
            r#"{"point":"F7","body":"F2.b0"}"#,
            r#"{"face":"F2:end(r{c1})"}"#,
            "5",
        ] {
            assert!(
                serde_json::from_str::<SketchOrigin>(wrong).is_err(),
                "{wrong} must be refused"
            );
        }
    }

    #[test]
    fn the_origin_moves_onto_the_plane_and_the_axes_stay() {
        let plane = SketchFrame {
            origin: [0.0, 0.0, 10.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
        };
        let moved = moved_to(&plane, [30.0, 20.0, 25.0]);
        assert_eq!(moved.origin, [30.0, 20.0, 10.0]);
        assert_eq!((moved.x_axis, moved.y_axis), (plane.x_axis, plane.y_axis));
    }

    #[test]
    fn a_face_centre_is_the_middle_of_its_outline() {
        let plane = SketchFrame {
            origin: [0.0, 0.0, 10.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 1.0, 0.0],
        };
        let corners = [
            [20.0, 10.0, 10.0],
            [60.0, 10.0, 10.0],
            [60.0, 30.0, 10.0],
            [20.0, 30.0, 10.0],
        ];
        assert_eq!(extent_middle(&plane, &corners), Some([40.0, 20.0, 10.0]));
        assert_eq!(extent_middle(&plane, &[]), None);
    }
}
