// SPDX-License-Identifier: MIT
//! Lists of picks a click compares every candidate of a view with, looked
//! up by what each pick is of (mitcad#5041).
//!
//! A plain click keeps only what the view draws ([`super::ClickDrawn`]):
//! each of a view's tens of thousands of candidates is compared with the
//! edges the view sees end on, its rims and its seams on a drawn line (the
//! edges near the click that lie on a line it does not draw are grouped by
//! their topology there, mitcad#5189). Those lists
//! hold hundreds or thousands of picks on a view of threaded fasteners,
//! and comparing every candidate with every one of them took a third of a
//! second on every pick, asked again or not. Here a candidate is compared
//! only with the picks of its own body, edge and face, which are the only
//! ones it can equal.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use mitcad_model::ids::BodyUid;
use mitcad_model_drawing::annotate::ViewPick;

/// Picks by their body, edge and face.
#[derive(Default)]
pub(super) struct PickIndex {
    /// The bodies of the picks: a candidate of another body is none of
    /// them, known without hashing its names.
    bodies: HashSet<BodyUid>,
    /// The picks by the hash of their body, edge and face.
    picks: HashMap<u64, Vec<ViewPick>>,
}

impl PickIndex {
    /// The key of a pick's body, edge and face.
    fn key(pick: &ViewPick) -> u64 {
        let mut hasher = DefaultHasher::new();
        pick.body.hash(&mut hasher);
        pick.edge.hash(&mut hasher);
        pick.face.hash(&mut hasher);
        hasher.finish()
    }

    /// The picks of the same body, edge and face as `pick` (and perhaps a
    /// few of others whose key is the same), none when there are none.
    fn alike(&self, pick: &ViewPick) -> &[ViewPick] {
        if !self.bodies.contains(&pick.body) {
            return &[];
        }
        self.picks
            .get(&Self::key(pick))
            .map_or(&[][..], Vec::as_slice)
    }

    /// Whether it holds `pick` (the edges on a line not drawn, which it
    /// would answer, are grouped by topology in `ClickDrawn` itself,
    /// mitcad#5189; kept for the test of what it finds alike).
    #[cfg(test)]
    fn holds(&self, pick: &ViewPick) -> bool {
        self.alike(pick).contains(pick)
    }

    /// Whether it holds `pick` without its point and extreme point: the
    /// whole edge or face a point of it is of. The pick without them is
    /// made only where one of the picks is of the same body, edge and face
    /// (mitcad#4888: made for each of a view's tens of thousands of
    /// candidates on every pick).
    pub(super) fn holds_base(&self, pick: &ViewPick) -> bool {
        let alike = self.alike(pick);
        alike
            .iter()
            .any(|o| o.body == pick.body && o.edge == pick.edge && o.face == pick.face)
            && alike.contains(&ViewPick {
                point: None,
                extreme: None,
                ..pick.clone()
            })
    }
}

impl FromIterator<ViewPick> for PickIndex {
    fn from_iter<I: IntoIterator<Item = ViewPick>>(picks: I) -> Self {
        let mut index = PickIndex::default();
        for pick in picks {
            index.bodies.insert(pick.body);
            index.picks.entry(Self::key(&pick)).or_default().push(pick);
        }
        index
    }
}

#[cfg(test)]
mod tests {
    use super::PickIndex;
    use mitcad_model::ids::{BodyUid, FeatureUid};
    use mitcad_model::topo::{EdgeName, FaceName};
    use mitcad_model_drawing::annotate::{PickPoint, ViewPick};

    fn face(feature: FeatureUid, role: &str) -> FaceName {
        FaceName::new(feature, role, None)
    }

    /// A body's pick with nothing more said of it.
    fn of_body(body: BodyUid) -> ViewPick {
        ViewPick {
            body,
            occurrence: None,
            edge: None,
            face: None,
            point: None,
            on_face: None,
            on_cut: None,
            drawn: None,
            side: None,
            outline: None,
            extreme: None,
            bend: None,
            crossing: None,
            along: None,
            leg: None,
            tangent: None,
        }
    }

    /// The index answers as the lists it replaces did (each pick compared
    /// with every one): a pick held, the same pick of another body, edge
    /// or face not, a point of a held whole edge held as its base, a point
    /// of an edge held only as a point not.
    #[test]
    fn the_index_answers_as_comparing_every_pick_did() {
        let features: Vec<FeatureUid> = (1..5).map(FeatureUid).collect();
        let bodies: Vec<BodyUid> = (0..3).map(|i| BodyUid::new(FeatureUid(9), i)).collect();
        let roles = ["side", "start", "end"];
        let mut every = Vec::new();
        for &body in &bodies {
            for (i, &a) in features.iter().enumerate() {
                for &b in &features[i..] {
                    for role in roles {
                        let edge = EdgeName::new(face(a, role), face(b, "side"));
                        let whole = ViewPick {
                            edge: Some(edge),
                            ..of_body(body)
                        };
                        for point in [None, Some(PickPoint::Start), Some(PickPoint::End)] {
                            every.push(ViewPick {
                                point,
                                ..whole.clone()
                            });
                        }
                    }
                }
                every.push(ViewPick {
                    face: Some(face(a, "side")),
                    ..of_body(body)
                });
            }
        }
        // Two of every three picks kept, of the first two bodies only.
        let kept: Vec<ViewPick> = every
            .iter()
            .enumerate()
            .filter(|(i, p)| i % 3 != 1 && p.body != bodies[2])
            .map(|(_, p)| p.clone())
            .collect();
        let index: PickIndex = kept.iter().cloned().collect();
        let mut held = 0;
        let mut held_base = 0;
        for pick in &every {
            let base = ViewPick {
                point: None,
                extreme: None,
                ..pick.clone()
            };
            assert_eq!(index.holds(pick), kept.contains(pick), "{pick:?}");
            assert_eq!(
                index.holds_base(pick),
                kept.contains(&base),
                "{pick:?} as its base"
            );
            held += usize::from(index.holds(pick));
            held_base += usize::from(index.holds_base(pick));
        }
        assert!(held > 0 && held < every.len(), "some picks held, not all");
        assert!(held_base > 0, "some points held as their edges");
        // An empty index holds nothing.
        let none = PickIndex::default();
        assert!(every.iter().all(|p| !none.holds(p) && !none.holds_base(p)));
    }
}
