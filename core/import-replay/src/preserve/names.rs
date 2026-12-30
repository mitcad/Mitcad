// SPDX-License-Identifier: MIT
//! A definition's references written in other names (mitcad#7372): the
//! features, bodies, faces, edges, vertices and profile regions a definition
//! names, each given as what it is called in the design. A name that holds
//! other names (a rounding's face its edge, an edge its two faces, a
//! region the edges of the face it is on) is renamed through and through and
//! written again, so that it is the canonical text the geometry gives.

use mitcad_model::topo::{FaceBoundaryRef, REPLACED_ROLE, RoleKey};
use mitcad_model::{
    BodyUid, CurveId, EdgeName, FaceName, FeatureUid, RegionKey, SegmentEnd, SegmentKey, TopoName,
    VertexName,
};
use serde_json::{Map, Value};

/// How the names of a definition change. The body, face and edge given are
/// looked up first; None leaves them to the names they are made of.
pub struct Rename<'a> {
    pub feature: &'a dyn Fn(FeatureUid) -> FeatureUid,
    pub body: &'a dyn Fn(BodyUid) -> Option<BodyUid>,
    pub face: &'a dyn Fn(&FaceName) -> Option<FaceName>,
    pub edge: &'a dyn Fn(&EdgeName) -> Option<EdgeName>,
}

/// The keys of a definition whose texts are the user's own words or
/// expressions, never references.
const WORDS: [&str; 4] = ["name", "text", "expression", "font"];

impl Rename<'_> {
    pub fn body(&self, uid: BodyUid) -> BodyUid {
        (self.body)(uid).unwrap_or_else(|| BodyUid::new((self.feature)(uid.feature), uid.index))
    }

    pub fn face(&self, name: &FaceName) -> FaceName {
        if let Some(face) = (self.face)(name) {
            return face;
        }
        FaceName {
            feature: (self.feature)(name.feature),
            role: name.role.clone(),
            // (A derived part's face and a replaced component's are named in
            // the ids they have there.)
            key: match &name.key {
                Some(key) if name.role != "part" && name.role != REPLACED_ROLE => {
                    Some(self.key(key))
                }
                key => key.clone(),
            },
            split: name.split.clone(),
        }
    }

    fn key(&self, key: &RoleKey) -> RoleKey {
        match key {
            RoleKey::Segment(s) => RoleKey::Segment(self.segment(s)),
            RoleKey::Region(r) => RoleKey::Region(self.region(r)),
            RoleKey::Edge(e) => RoleKey::Edge(Box::new(self.edge(e))),
            RoleKey::Vertex(v) => RoleKey::Vertex(Box::new(self.vertex(v))),
            RoleKey::Face(f) => RoleKey::Face(Box::new(self.face(f))),
            RoleKey::Index(i) => RoleKey::Index(*i),
            RoleKey::Panel(p) => RoleKey::Panel(*p),
        }
    }

    pub fn edge(&self, name: &EdgeName) -> EdgeName {
        if let Some(edge) = (self.edge)(name) {
            return edge;
        }
        let [a, b] = name.faces();
        let edge = EdgeName::new(self.face(a), self.face(b));
        match name.index {
            Some(k) => edge.with_index(k),
            None => edge,
        }
    }

    fn vertex(&self, name: &VertexName) -> VertexName {
        match VertexName::new(name.faces().iter().map(|f| self.face(f))) {
            Some(vertex) => match name.index {
                Some(k) => vertex.with_index(k),
                None => vertex,
            },
            None => name.clone(),
        }
    }

    fn curve(&self, curve: &CurveId) -> CurveId {
        match curve {
            CurveId::Curve(_) | CurveId::Glyph { .. } => curve.clone(),
            CurveId::FaceEdge(boundary) => CurveId::FaceEdge(Box::new(match &**boundary {
                FaceBoundaryRef::Named(edge) => FaceBoundaryRef::Named(self.edge(edge)),
                FaceBoundaryRef::Profile { face, segment } => FaceBoundaryRef::Profile {
                    face: Box::new(self.face(face)),
                    segment: Box::new(self.segment(segment)),
                },
            })),
            CurveId::SketchCurve { sketch, curve } => CurveId::SketchCurve {
                sketch: (self.feature)(*sketch),
                curve: *curve,
            },
        }
    }

    fn segment(&self, key: &SegmentKey) -> SegmentKey {
        let end = |end: &SegmentEnd| -> SegmentEnd { end.iter().map(|c| self.curve(c)).collect() };
        let mut segment = match &key.ends {
            // (The ends are sorted again.)
            Some(ends) => SegmentKey::with_ends(self.curve(&key.curve), end(&ends.0), end(&ends.1)),
            None => SegmentKey::closed(self.curve(&key.curve)),
        };
        segment.occurrence = key.occurrence;
        segment
    }

    fn region(&self, key: &RegionKey) -> RegionKey {
        if key.text().is_some() {
            return key.clone();
        }
        RegionKey::new(key.segments().map(|s| self.segment(s))).unwrap_or_else(|| key.clone())
    }

    /// `text` in the other names; None where it is no reference, or stays
    /// as it is.
    pub fn text(&self, text: &str) -> Option<String> {
        let renamed = if let Ok(uid) = text.parse::<FeatureUid>() {
            (self.feature)(uid).to_string()
        } else if let Ok(uid) = text.parse::<BodyUid>() {
            self.body(uid).to_string()
        } else if let Ok(region) = text.parse::<RegionKey>() {
            self.region(&region).to_string()
        } else if let Ok(name) = text.parse::<TopoName>() {
            match name {
                TopoName::Face(f) => self.face(&f).to_string(),
                TopoName::Edge(e) => self.edge(&e).to_string(),
                TopoName::Vertex(v) => self.vertex(&v).to_string(),
            }
        } else {
            return None;
        };
        (renamed != text).then_some(renamed)
    }

    /// Every reference in `value` (the texts and the keys of its objects)
    /// in the other names.
    pub fn value(&self, value: &mut Value) {
        match value {
            Value::String(text) => {
                if let Some(renamed) = self.text(text) {
                    *text = renamed;
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| self.value(v)),
            Value::Object(map) => {
                let old = std::mem::take(map);
                let mut new = Map::new();
                for (key, mut v) in old {
                    if !(v.is_string() && WORDS.contains(&key.as_str())) {
                        self.value(&mut v);
                    }
                    let key = self.text(&key).unwrap_or(key);
                    new.insert(key, v);
                }
                *map = new;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Feature F9 is F4 in the design; F8 is a stored state's base feature,
    /// whose first face is an extrusion's side and whose second is unknown.
    fn renamed(mut value: Value) -> Value {
        let side: FaceName = "F2:side(c1)".parse().unwrap();
        let lost = FaceName::unresolved(FeatureUid(4), 7);
        Rename {
            feature: &|uid| if uid.0 == 9 { FeatureUid(4) } else { uid },
            body: &|uid| (uid.feature.0 == 8).then(|| BodyUid::new(FeatureUid(2), 0)),
            face: &|name| {
                (name.feature.0 == 8).then(|| {
                    if name.to_string() == "F8:import(0)" {
                        side.clone()
                    } else {
                        lost.clone()
                    }
                })
            },
            edge: &|_| None,
        }
        .value(&mut value);
        value
    }

    #[test]
    fn a_definition_s_references_are_renamed_through_and_through() {
        // Every kind of reference, object keys too; an edge's faces come in
        // their order again, and words that look like ids stay.
        assert_eq!(
            renamed(json!({
                "name": "F9", "sketch": "F9", "body": "F8.b1", "distance": "d9",
                "links": {"F8.b1": ["o1"]},
                "edges": ["E{F8:import(0)|F9:fillet(E{F1:end(r{c5})|F8:import(0)})}"],
                "face": "F8:import(3)",
                "region": "r{b{E{F1:start(r{c5})|F8:import(0)}}}",
                "count": 2
            })),
            json!({
                "name": "F9", "sketch": "F4", "body": "F2.b0", "distance": "d9",
                "links": {"F2.b0": ["o1"]},
                "edges": ["E{F2:side(c1)|F4:fillet(E{F1:end(r{c5})|F2:side(c1)})}"],
                "face": "F4:unresolved(7)",
                "region": "r{b{E{F1:start(r{c5})|F2:side(c1)}}}",
                "count": 2
            })
        );
    }
}
