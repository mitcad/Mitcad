// SPDX-License-Identifier: MIT
//! The end faces of a sweep or pipe along one circular arc whose profile
//! reaches past the arc's axis, found by the names designs were saved with
//! (mitcad#7053).
//!
//! Such a profile is turned about the axis, and the faces at both of its
//! ends got the name of the first one: `F3:start(r1)#0` and
//! `F3:start(r1)#1`, numbered in geometric order, and none was the end's.
//! Now the end's face is `F3:end(r1)`. Which of the two a number meant only
//! the geometry knows, so it keeps the numbers beside the names
//! (`geometry/src/pipe_folds.cpp`, `with_former_end_names`): a face at an
//! end is also `F3:was_start(r1)#k` (`was_end` where the profile lies at the
//! path's end, whose name both then had). A name with such a number that
//! finds no face means the face that carries it, under its own name now
//! (`renamed.rs`, before rule 2). MitCad renamed it and nobody changed the
//! design, so a feature that finds it so does not warn of a sketch change
//! (mitcad#7258). Where a sketch edit changed the profile's region and the
//! sweep holds the new one (until then its faces carry the old key), the name
//! has the region from before and none of the numbers: rule 2 then compares
//! it with what the ends would have been called ([`FormerEnds::then`]) and
//! finds the end with its number, and the feature warns (mitcad#7259). The
//! numbers sort after the ends' own names, by which edges are named.
//!
//! Where the path runs on beyond such an arc, its end keeps the number it
//! had (`F3:end(r1)#0`), and the arc's cap at the joint, which was a piece
//! of the end too and shows where the profile's far side turns backwards,
//! has the former name alone (`F3:was_end(r1)#1`): its name now.

use crate::topo::{EdgeName, FaceName, RoleKey, VertexName};

/// What the role of a former name begins with.
const WAS: &str = "was_";

fn is_end(role: &str) -> bool {
    matches!(role, "start" | "end")
}

/// The former number a face carries, as the name it was then
/// (`F3:was_start(r1)#1` as `F3:start(r1)#1`).
fn former(name: &FaceName) -> Option<FaceName> {
    let role = name.role.strip_prefix(WAS).filter(|role| is_end(role))?;
    if name.split.is_empty() {
        return None;
    }
    let mut then = name.clone();
    then.role = role.to_owned();
    Some(then)
}

/// The first name that `take` takes, of `name` and the names of the faces
/// it is a copy of (`F6:inst1(F3:end(r1))`: `F3:end(r1)`).
fn within<T>(name: &FaceName, take: &impl Fn(&FaceName) -> Option<T>) -> Option<T> {
    take(name).or_else(|| match &name.key {
        Some(RoleKey::Face(inner)) => within(inner, take),
        _ => None,
    })
}

/// The names the end faces of a shape had, each with the face's name now.
#[derive(Debug, Default)]
pub(crate) struct FormerEnds(Vec<(FaceName, FaceName)>);

impl FormerEnds {
    /// Those of the faces (each face's names).
    pub(crate) fn of(faces: &[Vec<FaceName>]) -> Self {
        let mut pairs: Vec<(FaceName, FaceName)> = Vec::new();
        for names in faces {
            for name in names {
                let Some(mut then) = within(name, &former) else {
                    continue;
                };
                // The numbers of later splits, which both names have.
                let later = then.split.len() - 1;
                then.split.truncate(1);
                let own = |n: &FaceName| {
                    (is_end(&n.role)
                        && n.feature == then.feature
                        && n.key == then.key
                        && n.split.len() >= later)
                        .then(|| n.clone())
                };
                let now = match names.iter().find_map(|n| within(n, &own)) {
                    Some(mut now) => {
                        now.split.truncate(now.split.len() - later);
                        now
                    }
                    // A cap at a joint, which has the former name alone.
                    None => {
                        let mut now = then.clone();
                        now.role = format!("{WAS}{}", then.role);
                        now
                    }
                };
                if !pairs.iter().any(|(t, _)| *t == then) {
                    pairs.push((then, now));
                }
            }
        }
        Self(pairs)
    }

    /// The name now of the face `name` was then, also where it is a name in
    /// a key (a copy of the face, a fillet of its edge); None for a name
    /// with no such face in it.
    pub(crate) fn now(&self, name: &FaceName) -> Option<FaceName> {
        if self.0.is_empty() {
            return None;
        }
        if is_end(&name.role)
            && let Some((number, later)) = name.split.split_first()
            && let Some((_, now)) = self.0.iter().find(|(then, _)| {
                then.feature == name.feature
                    && then.role == name.role
                    && then.key == name.key
                    && then.split.first() == Some(number)
            })
        {
            let mut now = now.clone();
            now.split.extend_from_slice(later);
            return Some(now);
        }
        let key = match name.key.as_ref()? {
            RoleKey::Face(face) => RoleKey::Face(Box::new(self.now(face)?)),
            RoleKey::Edge(edge) => RoleKey::Edge(Box::new(self.edge_now(edge)?)),
            RoleKey::Vertex(vertex) => RoleKey::Vertex(Box::new(self.vertex_now(vertex)?)),
            RoleKey::Segment(_) | RoleKey::Region(_) | RoleKey::Index(_) | RoleKey::Panel(_) => {
                return None;
            }
        };
        let mut now = name.clone();
        now.key = Some(key);
        Some(now)
    }

    /// What the face `name` was called, with its former number: `F3:end(r1)`
    /// as `F3:start(r1)#0`, a later split's numbers after it. Nothing for a
    /// name that is no end's.
    pub(crate) fn then<'a>(&'a self, name: &'a FaceName) -> impl Iterator<Item = FaceName> + 'a {
        self.0.iter().filter_map(move |(then, now)| {
            if now.feature != name.feature || now.role != name.role || now.key != name.key {
                return None;
            }
            let later = name.split.strip_prefix(now.split.as_slice())?;
            let mut then = then.clone();
            then.split.extend_from_slice(later);
            Some(then)
        })
    }

    fn edge_now(&self, edge: &EdgeName) -> Option<EdgeName> {
        let [a, b] = edge.faces();
        let found = [self.now(a), self.now(b)];
        if found.iter().all(Option::is_none) {
            return None;
        }
        let [x, y] = found;
        let mut now = EdgeName::new(
            x.unwrap_or_else(|| a.clone()),
            y.unwrap_or_else(|| b.clone()),
        );
        now.index = edge.index;
        Some(now)
    }

    fn vertex_now(&self, vertex: &VertexName) -> Option<VertexName> {
        let found: Vec<Option<FaceName>> = vertex.faces().iter().map(|f| self.now(f)).collect();
        if found.iter().all(Option::is_none) {
            return None;
        }
        let faces = found
            .into_iter()
            .zip(vertex.faces())
            .map(|(now, face)| now.unwrap_or_else(|| face.clone()));
        let mut now = VertexName::new(faces)?;
        now.index = vertex.index;
        Some(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::renamed::{Cause, Lost, faces_found, find_edge, find_face, find_name};
    use crate::ids::FeatureUid;
    use crate::testing::{MockKernel, MockShape};
    use crate::topo::TopoName;

    fn face(text: &str) -> FaceName {
        text.parse().unwrap()
    }

    fn faces(names: &[&[&str]]) -> Vec<Vec<FaceName>> {
        names
            .iter()
            .map(|own| own.iter().map(|n| face(n)).collect())
            .collect()
    }

    /// The name `reference` finds among the faces.
    fn now(names: &[&[&str]], reference: &str) -> Option<String> {
        FormerEnds::of(&faces(names))
            .now(&face(reference))
            .map(|n| n.to_string())
    }

    const START: &[&str] = &["F3:start(r{c1})", "F3:was_start(r{c1})#1"];
    const END: &[&str] = &["F3:end(r{c1})", "F3:was_start(r{c1})#0"];

    #[test]
    fn a_number_both_ends_had_means_the_face_that_had_it() {
        let body: &[&[&str]] = &[START, END, &["F3:side(c1)"]];
        assert_eq!(
            now(body, "F3:start(r{c1})#0").as_deref(),
            Some("F3:end(r{c1})")
        );
        assert_eq!(
            now(body, "F3:start(r{c1})#1").as_deref(),
            Some("F3:start(r{c1})")
        );
        // No number, another number, another face or feature: as they are.
        for other in [
            "F3:start(r{c1})",
            "F3:start(r{c1})#2",
            "F3:end(r{c1})#0",
            "F3:start(r{c2})#0",
            "F4:start(r{c1})#0",
            "F3:side(c1)#0",
        ] {
            assert_eq!(now(body, other), None, "{other}");
        }
        // A sweep without former names: nothing.
        assert_eq!(
            now(
                &[&["F3:start(r{c1})"], &["F3:end(r{c1})"]],
                "F3:start(r{c1})#0"
            ),
            None
        );
    }

    /// A pipe's names have no key; where the profile lies at the path's end
    /// both ends had the end's name.
    #[test]
    fn pipes_and_sweeps_from_the_paths_end() {
        let pipe: &[&[&str]] = &[&["F2:start", "F2:was_end#0"], &["F2:end", "F2:was_end#1"]];
        assert_eq!(now(pipe, "F2:end#0").as_deref(), Some("F2:start"));
        assert_eq!(now(pipe, "F2:end#1").as_deref(), Some("F2:end"));
        assert_eq!(now(pipe, "F2:start#0"), None);
    }

    /// Split later (by a cut), and ends that are several faces already.
    #[test]
    fn numbers_of_later_splits_are_kept() {
        let cut: &[&[&str]] = &[
            START,
            &["F3:end(r{c1})#0", "F3:was_start(r{c1})#0#0"],
            &["F3:end(r{c1})#1", "F3:was_start(r{c1})#0#1"],
        ];
        assert_eq!(
            now(cut, "F3:start(r{c1})#0").as_deref(),
            Some("F3:end(r{c1})")
        );
        assert_eq!(
            now(cut, "F3:start(r{c1})#0#1").as_deref(),
            Some("F3:end(r{c1})#1")
        );
        let several: &[&[&str]] = &[
            &["F2:start#3", "F2:was_start#1"],
            &["F2:start#4#0", "F2:was_start#2#0"],
            &["F2:end", "F2:was_start#0"],
        ];
        assert_eq!(now(several, "F2:start#0").as_deref(), Some("F2:end"));
        assert_eq!(now(several, "F2:start#1").as_deref(), Some("F2:start#3"));
        assert_eq!(now(several, "F2:start#2").as_deref(), Some("F2:start#4"));
        assert_eq!(now(several, "F2:start#3"), None);
    }

    /// The arc's cap at a joint of the path, a piece of the end before, has
    /// the former name alone; the end keeps its number.
    #[test]
    fn a_cap_at_a_joint_is_found_by_its_former_name() {
        let body: &[&[&str]] = &[
            &["F3:end(r{c1})#0"],
            &["F3:was_end(r{c1})#1#0"],
            &["F3:was_end(r{c1})#1#1"],
            &["F3:start(r{c1})"],
        ];
        assert_eq!(
            now(body, "F3:end(r{c1})#1").as_deref(),
            Some("F3:was_end(r{c1})#1")
        );
        assert_eq!(
            now(body, "F3:end(r{c1})#1#1").as_deref(),
            Some("F3:was_end(r{c1})#1#1")
        );
        assert_eq!(now(body, "F3:end(r{c1})#0"), None);
        assert_eq!(now(body, "F3:end(r{c1})"), None);
        let listed = faces(body);
        let found = faces_found(&listed, &face("F3:end(r{c1})#0"));
        assert_eq!(found, vec![(0, &face("F3:end(r{c1})#0"))]);
        let found = faces_found(&listed, &face("F3:end(r{c1})#1#0"));
        assert_eq!(found, vec![(1, &face("F3:was_end(r{c1})#1#0"))]);
    }

    /// Names in keys: a copy of the face, a fillet of its edge.
    #[test]
    fn names_in_keys_are_found() {
        let copies: &[&[&str]] = &[&["F6:inst1(F3:end(r{c1}))", "F6:inst1(F3:was_start(r{c1})#0)"]];
        assert_eq!(
            now(copies, "F6:inst1(F3:start(r{c1})#0)").as_deref(),
            Some("F6:inst1(F3:end(r{c1}))")
        );
        let body: &[&[&str]] = &[START, END];
        assert_eq!(
            now(body, "F5:fillet(E{F3:side(c1)|F3:start(r{c1})#0}#1)").as_deref(),
            Some("F5:fillet(E{F3:end(r{c1})|F3:side(c1)}#1)")
        );
        assert_eq!(
            now(
                body,
                "F5:corner(V{F3:side(c1)|F3:side(c2)|F3:start(r{c1})#0})"
            )
            .as_deref(),
            Some("F5:corner(V{F3:end(r{c1})|F3:side(c1)|F3:side(c2)})")
        );
    }

    /// A sweep whose ends carry the former numbers as other names, with a
    /// side `side` of another feature (F4) that meets its end.
    fn turned(side: &str) -> (MockKernel, MockShape) {
        let kernel = MockKernel::default();
        for [own, was] in [START, END].map(|names| [names[0], names[1]]) {
            kernel
                .face_aliases
                .lock()
                .unwrap()
                .insert(own.to_owned(), vec![was.to_owned()]);
        }
        let end = face("F3:end(r{c1})");
        let shape = MockShape {
            history: String::new(),
            faces: vec![
                face("F3:start(r{c1})"),
                end.clone(),
                face("F3:side(c1)"),
                face("F3:side(c2)"),
                face("F5:fillet(E{F3:end(r{c1})|F3:side(c2)})"),
                face(side),
            ],
            edges: vec![
                (end.clone(), face("F3:side(c1)")),
                (end.clone(), face("F5:fillet(E{F3:end(r{c1})|F3:side(c2)})")),
                (end, face(side)),
            ],
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        (kernel, shape)
    }

    /// What `reference` is found as, with the feature whose sketch the
    /// warning names.
    fn told(side: &str, reference: &str) -> (String, Option<FeatureUid>) {
        let (kernel, shape) = turned(side);
        let name: TopoName = reference.parse().unwrap();
        let (found, _) = find_name(&kernel, &shape, &name)
            .unwrap_or_else(|lost| panic!("{reference}: {lost:?}"))
            .unwrap_or_else(|| panic!("{reference} finds its name"));
        let maker = found.cause.map(|cause| match cause {
            Cause::Renamed(maker) => maker,
            other => panic!("{reference}: {other:?} names no sketch"),
        });
        (found.name.to_string(), maker)
    }

    /// Nobody changed a sketch: a face, an edge, a corner and a name in a
    /// key found by former names alone have no sketch to warn of
    /// (mitcad#7258).
    #[test]
    fn a_former_name_alone_names_no_sketch() {
        for (reference, found) in [
            ("F3:start(r{c1})#0", "F3:end(r{c1})"),
            ("F3:start(r{c1})#1", "F3:start(r{c1})"),
            (
                "E{F3:side(c1)|F3:start(r{c1})#0}",
                "E{F3:end(r{c1})|F3:side(c1)}",
            ),
            (
                "V{F3:side(c1)|F3:side(c2)|F3:start(r{c1})#0}",
                "V{F3:end(r{c1})|F3:side(c1)|F3:side(c2)}",
            ),
            (
                "F5:fillet(E{F3:side(c2)|F3:start(r{c1})#0})",
                "F5:fillet(E{F3:end(r{c1})|F3:side(c2)})",
            ),
            (
                "E{F3:start(r{c1})#0|F5:fillet(E{F3:side(c2)|F3:start(r{c1})#0})}",
                "E{F3:end(r{c1})|F5:fillet(E{F3:end(r{c1})|F3:side(c2)})}",
            ),
        ] {
            assert_eq!(
                told("F4:side(c7[c1,c2])", reference),
                (found.to_owned(), None),
                "{reference}"
            );
        }
    }

    /// A face a sketch edit renamed names its sketch as before, also where
    /// the edge's or corner's other face, named first, is found by its
    /// former name.
    #[test]
    fn a_sketch_edit_beside_a_former_name_names_its_sketch() {
        for (reference, found) in [
            ("F4:side(c7[c1,c2])", "F4:side(c7[c1,c9])"),
            (
                "E{F3:start(r{c1})#0|F4:side(c7[c1,c2])}",
                "E{F3:end(r{c1})|F4:side(c7[c1,c9])}",
            ),
            (
                "V{F3:side(c1)|F3:start(r{c1})#0|F4:side(c7[c1,c2])}",
                "V{F3:end(r{c1})|F3:side(c1)|F4:side(c7[c1,c9])}",
            ),
        ] {
            assert_eq!(
                told("F4:side(c7[c1,c9])", reference),
                (found.to_owned(), Some(FeatureUid(4))),
                "{reference}"
            );
        }
    }

    /// The region of a rectangle, as a design saved it.
    const OLD: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
    /// The same with the corner of c2 and c3 rounded by c9.
    const NEW: &str = "r{c1[c4,c2],c2[c1,c9],c3[c9,c4],c4[c3,c1],c9[c2,c3]}";

    /// `text` with the regions in it.
    fn with_regions(text: &str) -> String {
        text.replace("OLD", OLD).replace("NEW", NEW)
    }

    /// A shape of faces (each with its other names) and the edges of their
    /// first names.
    fn body(faces: &[&[&str]], edges: &[(&str, &str)]) -> (MockKernel, MockShape) {
        let kernel = MockKernel::default();
        for names in faces.iter().filter(|names| names.len() > 1) {
            kernel.face_aliases.lock().unwrap().insert(
                with_regions(names[0]),
                names[1..].iter().map(|n| with_regions(n)).collect(),
            );
        }
        let shape = MockShape {
            history: String::new(),
            faces: faces.iter().map(|n| face(&with_regions(n[0]))).collect(),
            edges: edges
                .iter()
                .map(|(a, b)| (face(&with_regions(a)), face(&with_regions(b))))
                .collect(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        (kernel, shape)
    }

    const NEW_START: &[&str] = &["F3:start(NEW)", "F3:was_start(NEW)#1"];
    const NEW_END: &[&str] = &["F3:end(NEW)", "F3:was_start(NEW)#0"];

    /// A sketch edit changed the profile's region: the former names of both
    /// ends find each its own end, as do an edge, a corner, a copy and a
    /// fillet named by them, with the feature whose sketch changed
    /// (mitcad#7259).
    #[test]
    fn a_former_name_of_a_changed_region_finds_its_end() {
        let end_fillet = "F5:fillet(E{F3:end(NEW)|F3:side(c1[c4,c2])})";
        let start_fillet = "F5:fillet(E{F3:side(c1[c4,c2])|F3:start(NEW)})";
        let (kernel, shape) = body(
            &[
                NEW_START,
                NEW_END,
                &["F3:side(c1[c4,c2])"],
                &["F3:side(c2[c1,c9])"],
                &[end_fillet],
                &[start_fillet],
                &["F6:inst1(F3:start(NEW))", "F6:inst1(F3:was_start(NEW)#1)"],
                &["F6:inst1(F3:end(NEW))", "F6:inst1(F3:was_start(NEW)#0)"],
            ],
            &[
                ("F3:start(NEW)", "F3:side(c2[c1,c9])"),
                ("F3:end(NEW)", "F3:side(c2[c1,c9])"),
                ("F3:end(NEW)", end_fillet),
            ],
        );
        for (reference, found, maker) in [
            ("F3:start(OLD)#0", "F3:end(NEW)", 3),
            ("F3:start(OLD)#1", "F3:start(NEW)", 3),
            (
                "E{F3:side(c2[c1,c3])|F3:start(OLD)#0}",
                "E{F3:end(NEW)|F3:side(c2[c1,c9])}",
                3,
            ),
            (
                "E{F3:side(c2[c1,c3])|F3:start(OLD)#1}",
                "E{F3:side(c2[c1,c9])|F3:start(NEW)}",
                3,
            ),
            (
                "V{F3:side(c1[c4,c2])|F3:side(c2[c1,c3])|F3:start(OLD)#0}",
                "V{F3:end(NEW)|F3:side(c1[c4,c2])|F3:side(c2[c1,c9])}",
                3,
            ),
            ("F6:inst1(F3:start(OLD)#0)", "F6:inst1(F3:end(NEW))", 6),
            ("F6:inst1(F3:start(OLD)#1)", "F6:inst1(F3:start(NEW))", 6),
            (
                "F5:fillet(E{F3:side(c1[c4,c2])|F3:start(OLD)#0})",
                end_fillet,
                5,
            ),
            (
                "F5:fillet(E{F3:side(c1[c4,c2])|F3:start(OLD)#1})",
                start_fillet,
                5,
            ),
        ] {
            let name: TopoName = with_regions(reference).parse().unwrap();
            let (again, _) = find_name(&kernel, &shape, &name)
                .unwrap_or_else(|lost| panic!("{reference}: {lost:?}"))
                .unwrap_or_else(|| panic!("{reference} finds its name"));
            assert_eq!(again.name.to_string(), with_regions(found), "{reference}");
            let cause = Cause::Renamed(FeatureUid(maker));
            assert_eq!(again.cause, Some(cause), "{reference}");
        }
        // A number neither end had finds nothing.
        assert!(find_face(&kernel, &shape, &face(&with_regions("F3:start(OLD)#2"))).is_err());
    }

    /// Several profiles: the end of the region most like the former one, and
    /// none where two are equally like it.
    #[test]
    fn of_several_changed_regions_the_one_most_alike_counts() {
        let find = |other: &str| {
            let other = other.to_owned();
            let names = [
                format!("F3:end({other})"),
                format!("F3:was_start({other})#0"),
            ];
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let (kernel, shape) = body(&[NEW_END, names.as_slice()], &[]);
            find_face(&kernel, &shape, &face(&with_regions("F3:start(OLD)#0")))
        };
        // c4 alone in common.
        assert_eq!(
            find("r{c4[c7,c8],c7[c8,c4],c8[c4,c7]}"),
            Ok(Some(face(&with_regions("F3:end(NEW)"))))
        );
        // Rounded at another corner: as like it.
        let tie = find("r{c1[c4,c2],c2[c1,c3],c3[c2,c8],c4[c8,c1],c8[c3,c4]}");
        assert!(matches!(tie, Err(Lost::Ambiguous(_))), "{tie:?}");
    }

    /// Cut later: the pieces of the end count as one, and a piece's name
    /// finds that piece. A piece the start is in now comes before the end
    /// that once had its number, as where the region did not change.
    #[test]
    fn later_pieces_of_a_changed_region() {
        let find = |faces: &[&[&str]], reference: &str| {
            let (kernel, shape) = body(faces, &[]);
            find_face(&kernel, &shape, &face(&with_regions(reference)))
                .unwrap()
                .unwrap()
                .to_string()
        };
        let end_cut: &[&[&str]] = &[
            NEW_START,
            &["F3:end(NEW)#0", "F3:was_start(NEW)#0#0"],
            &["F3:end(NEW)#1", "F3:was_start(NEW)#0#1"],
        ];
        assert_eq!(
            find(end_cut, "F3:start(OLD)#0"),
            with_regions("F3:end(NEW)")
        );
        assert_eq!(
            find(end_cut, "F3:start(OLD)#0#1"),
            with_regions("F3:end(NEW)#1")
        );
        let start_cut: &[&[&str]] = &[
            NEW_END,
            &["F3:start(NEW)#0", "F3:was_start(NEW)#1#0"],
            &["F3:start(NEW)#1", "F3:was_start(NEW)#1#1"],
        ];
        assert_eq!(
            find(start_cut, "F3:start(OLD)#0"),
            with_regions("F3:start(NEW)#0")
        );
        // The arc's cap at a joint of the path has the former name alone.
        let joint: &[&[&str]] = &[&["F3:start(NEW)#1"], &["F3:was_start(NEW)#0"]];
        assert_eq!(
            find(joint, "F3:start(OLD)#0"),
            with_regions("F3:was_start(NEW)#0")
        );
        assert_eq!(
            find(joint, "F3:start(OLD)#1"),
            with_regions("F3:start(NEW)#1")
        );
    }

    /// An appearance on an end by its former name stays on that end, not on
    /// the start, whose own name is as like it but has no number.
    #[test]
    fn a_saved_appearance_stays_on_its_end_of_a_changed_region() {
        let listed: Vec<Vec<FaceName>> = [NEW_START, NEW_END]
            .iter()
            .map(|names| names.iter().map(|n| face(&with_regions(n))).collect())
            .collect();
        for (reference, at, name) in [
            ("F3:start(OLD)#0", 1, "F3:end(NEW)"),
            ("F3:start(OLD)#1", 0, "F3:start(NEW)"),
            // Without a number: the start, as ever.
            ("F3:start(OLD)", 0, "F3:start(NEW)"),
        ] {
            assert_eq!(
                faces_found(&listed, &face(&with_regions(reference))),
                vec![(at, &face(&with_regions(name)))],
                "{reference}"
            );
        }
    }

    /// The faces an appearance finds.
    #[test]
    fn a_saved_appearance_finds_its_face() {
        let listed = faces(&[START, END, &["F3:side(c1)"]]);
        let found = faces_found(&listed, &face("F3:start(r{c1})#0"));
        assert_eq!(found, vec![(1, &face("F3:end(r{c1})"))]);
        let found = faces_found(&listed, &face("F3:start(r{c1})#1"));
        assert_eq!(found, vec![(0, &face("F3:start(r{c1})"))]);
    }

    /// Without former names on the body nothing changes: a piece of a start
    /// face that is whole again still finds nothing by rule 2.
    #[test]
    fn a_body_without_former_names_is_as_before() {
        let shape = MockShape {
            history: String::new(),
            faces: vec![
                face("F3:start(r{c1})"),
                face("F3:end(r{c1})"),
                face("F3:side(c1)"),
            ],
            edges: vec![(face("F3:end(r{c1})"), face("F3:side(c1)"))],
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        };
        let kernel = MockKernel::default();
        assert!(find_face(&kernel, &shape, &face("F3:start(r{c1})#0")).is_err());
        let edge: EdgeName = "E{F3:side(c1)|F3:start(r{c1})#0}".parse().unwrap();
        assert!(find_edge(&kernel, &shape, &edge).is_err());
        assert!(find_name(&kernel, &shape, &TopoName::Edge(edge)).is_err());
    }
}
