// SPDX-License-Identifier: MIT
//! The numbers of a linked design's bodies kept by where each body comes
//! from (mitcad#3800, GitHub #1313).
//!
//! A linked design's bodies come in as the bodies of a base feature,
//! `<feature>.b<number>`, numbered by their places in the design when the
//! link is made. Features of this design refer to them by that id (a
//! Thicken of a linked surface, a Split by it, a Derive of it). When the
//! file is read again and the design gained or lost a body before them,
//! numbering them by their places again would give a reference another
//! body without a word: the second surface becomes the first.
//!
//! So each linked body records where it comes from (`BaseBody::source`,
//! mitcad#3643), and when the whole design is read again (Update Link,
//! Update All Links, opening the design, its components when linked with
//! them, the whole design chosen again instead of chosen parts), a body
//! that comes from a body there was before keeps that body's number; a
//! body the design gained takes a number after every number the feature
//! had, so it never takes the number of a body that went. A body that
//! went leaves its number unused: what refers to it fails with its error
//! and is marked on the timeline until it is given another body, instead
//! of taking a neighbour.
//!
//! The bodies are listed in the order of their numbers (a base feature's
//! numbers follow each other), the gained ones last; their face names
//! (`<feature>:import(<j>)`) are then followed by their names in the
//! design (`linked_faces.rs`). While the numbers are the places, none is
//! recorded, as a link always had. Bodies that record nothing of where
//! they come from (a link saved before mitcad#3643, a mesh body) keep the
//! numbers of the bodies before them that record nothing either, in their
//! order; a link none of whose bodies record anything is numbered by its
//! places as before. Chosen parts (mitcad#2130) number their bodies
//! themselves and are left as they are.
//!
//! The bodies of chosen parts keep their numbers by where they come from
//! too (mitcad#7203, `keep_part_numbers`). Each part records it beside its
//! numbers (`LinkPart::sources`), also of a body the design does not give
//! now (its feature fails, or it is hidden or suppressed): no other body
//! takes its number, and it has it again when it is back.

use std::collections::{BTreeMap, BTreeSet};

use crate::assembly::LinkPart;
use crate::features::BaseBody;

/// Where a linked body comes from in its design, when it records it.
fn from(body: &BaseBody) -> Option<&str> {
    body.source.as_ref().map(|s| s.body.as_str())
}

/// The number of the body of `before` (each with its number, else its
/// place) that `body` comes from the same body of the design as.
pub(super) fn number_from(before: &[BaseBody], body: &BaseBody) -> Option<u32> {
    let wanted = from(body)?;
    before
        .iter()
        .zip(0u32..)
        .find(|(b, _)| from(b) == Some(wanted))
        .map(|(b, i)| b.number.unwrap_or(i))
}

/// The bodies of a link of a design's one component (mitcad#2429), which
/// record where they come from in that component (`F2.b0`), with their
/// sources as a read of the whole design records them: through the
/// component's occurrence `occurrence` in the design's root (`O1/F2.b0`).
/// For a plain link of it that takes the design's sketches and
/// construction geometry (mitcad#3874), whose bodies are then read
/// through the whole design, so that each keeps its number. A source
/// already recorded through it (chosen parts linked whole again,
/// mitcad#3920) stays as it is.
pub(super) fn through_occurrence(
    bodies: &[BaseBody],
    occurrence: crate::ids::OccurrenceUid,
) -> Vec<BaseBody> {
    let through = format!("{occurrence}/");
    bodies
        .iter()
        .map(|body| {
            let mut body = body.clone();
            if let Some(source) = &mut body.source
                && !source.body.starts_with(&through)
            {
                source.body = format!("{through}{}", source.body);
            }
            body
        })
        .collect()
}

/// The bodies `after` of a whole linked design read again, which replace
/// `before`, take the numbers of the bodies they come from (see the
/// module), in the order of their numbers; `looks`, one per body of
/// `after` when given (empty otherwise), follow them in the same order.
/// Bodies that already have numbers (chosen parts) are left as they are.
pub(super) fn keep_source_numbers<L>(
    before: &[BaseBody],
    after: &mut Vec<BaseBody>,
    looks: &mut Vec<L>,
) {
    // Numbered already, or looks that are not one per body to keep with
    // them.
    if after
        .iter()
        .any(|b| b.number.is_some() || b.first_face.is_some())
        || (!looks.is_empty() && looks.len() != after.len())
    {
        return;
    }
    let old: Vec<(u32, Option<&str>)> = before
        .iter()
        .zip(0u32..)
        .map(|(b, i)| (b.number.unwrap_or(i), from(b)))
        .collect();
    // Nothing tells which body is which: by their places, as before.
    if !before.is_empty() && old.iter().all(|(_, from)| from.is_none()) {
        return;
    }
    let mut taken = BTreeSet::new();
    let mut unrecorded = old.iter().filter(|(_, f)| f.is_none()).map(|(n, _)| *n);
    let wanted: Vec<Option<u32>> = after
        .iter()
        .map(|body| {
            let number = match from(body) {
                Some(wanted) => old
                    .iter()
                    .find(|(n, f)| *f == Some(wanted) && !taken.contains(n))
                    .map(|(n, _)| *n),
                None => unrecorded.next(),
            };
            if let Some(n) = number {
                taken.insert(n);
            }
            number
        })
        .collect();
    let mut next = old
        .iter()
        .map(|(n, _)| n.saturating_add(1))
        .max()
        .unwrap_or(0);
    let with_looks = !looks.is_empty();
    let mut pairs: Vec<(BaseBody, Option<L>)> = if with_looks {
        std::mem::take(after)
            .into_iter()
            .zip(std::mem::take(looks).into_iter().map(Some))
            .collect()
    } else {
        std::mem::take(after)
            .into_iter()
            .map(|body| (body, None))
            .collect()
    };
    let mut kept = Vec::with_capacity(pairs.len());
    let mut gained = Vec::new();
    for (pair, number) in pairs.drain(..).zip(wanted) {
        match number {
            Some(n) => kept.push((n, pair)),
            None => gained.push(pair),
        }
    }
    kept.sort_by_key(|(n, _)| *n);
    for pair in gained {
        kept.push((next, pair));
        next = next.saturating_add(1);
    }
    // Numbers that are the places are not recorded.
    let places = kept.iter().zip(0u32..).all(|((n, _), i)| *n == i);
    for (n, (mut body, look)) in kept {
        if !places {
            body.number = Some(n);
        }
        after.push(body);
        if let Some(look) = look {
            looks.push(look);
        }
    }
}

/// The chosen root bodies of a design linked with its components
/// (mitcad#3958), `after` in the design's order, numbered: `places` gives
/// each its place among the design's shown root bodies, the first face
/// there and its face count. A body that comes from the same body of the
/// design as one of `before` (the bodies the link holds now, each with its
/// number and first face) keeps that one's number and first face, so that
/// another preset that hides or suppresses a root body before it, or a
/// file read again that gained one, gives it no other id; the others take
/// their places. Numbers and faces only grow along the bodies: one that
/// would go back takes the next free one.
pub(super) fn keep_chosen_numbers(
    before: &[BaseBody],
    after: &mut [BaseBody],
    places: &[(u32, Option<u32>, Option<u32>)],
) {
    let first_of = |number: u32| {
        before
            .iter()
            .zip(0u32..)
            .find(|(b, i)| b.number.unwrap_or(*i) == number)
            .and_then(|(b, _)| b.first_face)
    };
    let mut next_number = 0u32;
    let mut next_face = Some(0u32);
    for (body, &(place, place_face, faces)) in after.iter_mut().zip(places) {
        let kept = number_from(before, body);
        let (wanted, wanted_face) = match kept {
            Some(number) => (number, first_of(number).or(place_face)),
            None => (place, place_face),
        };
        let number = wanted.max(next_number);
        let first = match (wanted_face, next_face) {
            (Some(wanted), Some(next)) => Some(wanted.max(next)),
            _ => None,
        };
        body.number = Some(number);
        body.first_face = first;
        next_number = number.saturating_add(1);
        next_face = first.zip(faces).and_then(|(f, n)| f.checked_add(n));
    }
}

/// The numbers of the bodies chosen parts have given, by number, each with
/// its part (by its place in `parts`) and the body of the design it is
/// (mitcad#7203): the bodies the link holds now, `before`, by their
/// sources, then what the parts recorded. A body lies in the most
/// particular part it is in; one in none of `parts` is left out.
pub(super) fn part_sources(
    before: &[BaseBody],
    parts: &[LinkPart],
) -> BTreeMap<u32, (usize, String)> {
    let within: Vec<String> = parts
        .iter()
        .map(|part| {
            let steps = part.occurrence.iter();
            steps
                .flat_map(|o| [o.to_string(), "/".to_owned()])
                .collect()
        })
        .collect();
    let part_with = |key: &str| {
        (0..parts.len())
            .filter(|k| match parts[*k].body {
                Some(body) => body.to_string() == key,
                None => !within[*k].is_empty() && key.starts_with(&within[*k]),
            })
            .max_by_key(|k| within[*k].len())
    };
    let held = before
        .iter()
        .zip(0u32..)
        .filter_map(|(b, i)| Some((b.number.unwrap_or(i), from(b)?)));
    let recorded = parts
        .iter()
        .flat_map(|part| &part.sources)
        .map(|s| (s.number, s.body.as_str()));
    let mut known = BTreeMap::new();
    let mut listed = BTreeSet::new();
    for (number, key) in held.chain(recorded) {
        if known.contains_key(&number) || listed.contains(key) {
            continue;
        }
        if let Some(part) = part_with(key) {
            listed.insert(key);
            known.insert(number, (part, key.to_owned()));
        }
    }
    known
}

/// A body a chosen part gives now, for [`keep_part_numbers`].
pub(super) struct PartBody {
    /// Its part, by its place among the chosen parts.
    pub part: usize,
    /// The body of the design it is, as a source names it.
    pub key: String,
    /// It records its source (all but a mesh body).
    pub recorded: bool,
    /// Its number when nothing tells another: its place in the whole
    /// design, which the link held until now.
    pub place: Option<u32>,
}

/// The numbers of the bodies `bodies` that the chosen `parts` give now
/// (mitcad#7203), one per body, each once: the number the body had
/// (`known`, [`part_sources`] of `before`, the bodies the link holds now);
/// else, in a part whose numbers do not tell their bodies (a link saved
/// before they were recorded), the part's numbers in their order; else its
/// place; else a new one after every number the parts and the bodies
/// before have, those of bodies the design does not give now and of the
/// parts gone (`saved`) too.
pub(super) fn keep_part_numbers(
    known: &BTreeMap<u32, (usize, String)>,
    before: &[BaseBody],
    parts: &[LinkPart],
    saved: &BTreeSet<u32>,
    bodies: &[PartBody],
) -> Vec<u32> {
    let mut taken = saved.clone();
    let by_key: BTreeMap<&str, u32> = known.iter().map(|(n, (_, k))| (k.as_str(), *n)).collect();
    let mut numbers: Vec<Option<u32>> = bodies
        .iter()
        .map(|body| {
            by_key
                .get(body.key.as_str())
                .copied()
                .filter(|n| taken.insert(*n))
        })
        .collect();
    for (k, part) in parts.iter().enumerate() {
        let untold: Vec<u32> = part
            .bodies
            .iter()
            .copied()
            .filter(|n| !known.contains_key(n))
            .collect();
        // Where the others of the part tell theirs, only a body that
        // records nothing can be one of these.
        let none_told = untold.len() == part.bodies.len();
        let mut untold = untold.into_iter().filter(|n| !saved.contains(n));
        for (body, number) in bodies.iter().zip(&mut numbers) {
            if body.part == k && number.is_none() && (none_told || !body.recorded) {
                *number = untold.next().filter(|n| taken.insert(*n));
            }
        }
    }
    for (body, number) in bodies.iter().zip(&mut numbers) {
        if number.is_none() {
            *number = body.place.filter(|n| taken.insert(*n));
        }
    }
    let told = before
        .iter()
        .zip(0u32..)
        .filter(|(b, _)| from(b).is_some())
        .map(|(b, i)| b.number.unwrap_or(i));
    let mut next = taken
        .iter()
        .chain(known.keys())
        .chain(parts.iter().flat_map(|part| &part.bodies))
        .copied()
        .chain(told)
        .max()
        .map_or(0, |n| n.saturating_add(1));
    numbers
        .into_iter()
        .map(|number| {
            number.unwrap_or_else(|| {
                let number = next;
                next = next.saturating_add(1);
                number
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::LinkPartSource;
    use crate::features::{Brep, LinkedSource};
    use crate::ids::OccurrenceUid;

    fn faces(bodies: &[BaseBody]) -> Vec<(Option<u32>, Option<u32>)> {
        bodies.iter().map(|b| (b.number, b.first_face)).collect()
    }

    #[test]
    fn chosen_root_bodies_keep_their_numbers_when_one_before_them_goes() {
        // A fresh link: by their places among the shown root bodies.
        let mut after = vec![body(Some("F2.b0"), None), body(Some("F4.b0"), None)];
        keep_chosen_numbers(
            &[],
            &mut after,
            &[(0, Some(0), Some(6)), (2, Some(12), Some(6))],
        );
        assert_eq!(faces(&after), [(Some(0), Some(0)), (Some(2), Some(12))]);
        // Another preset hides the body between them, and the one before
        // the second: by its place it would be 0, it keeps 2.
        let before = after.clone();
        let mut after = vec![body(Some("F4.b0"), None)];
        keep_chosen_numbers(&before, &mut after, &[(0, Some(0), Some(6))]);
        assert_eq!(faces(&after), [(Some(2), Some(12))]);
        // A body chosen anew takes its place, after those kept.
        let mut after = vec![body(Some("F4.b0"), None), body(Some("F5.b0"), None)];
        keep_chosen_numbers(
            &before,
            &mut after,
            &[(0, Some(0), Some(6)), (1, Some(6), Some(6))],
        );
        assert_eq!(faces(&after), [(Some(2), Some(12)), (Some(3), Some(18))]);
    }

    fn body(from: Option<&str>, number: Option<u32>) -> BaseBody {
        BaseBody {
            name: from.map(str::to_owned),
            color: None,
            mesh: false,
            brep: Brep::new(Vec::new()),
            number,
            first_face: None,
            cage: None,
            material: None,
            appearance: None,
            face_appearances: Default::default(),
            source: from.map(|body| LinkedSource {
                body: body.to_owned(),
                ..LinkedSource::default()
            }),
            reference: false,
            wing: None,
        }
    }

    fn numbers(bodies: &[BaseBody]) -> Vec<(Option<u32>, String)> {
        bodies
            .iter()
            .map(|b| (b.number, b.name.clone().unwrap_or_default()))
            .collect()
    }

    #[test]
    fn a_body_removed_before_another_leaves_its_number() {
        let before = [body(Some("F2.b0"), None), body(Some("F3.b0"), None)];
        let mut after = vec![body(Some("F3.b0"), None)];
        let mut looks = vec!["seam"];
        keep_source_numbers(&before, &mut after, &mut looks);
        assert_eq!(numbers(&after), [(Some(1), "F3.b0".to_owned())]);
        assert_eq!(looks, ["seam"]);
    }

    #[test]
    fn a_body_gained_before_the_others_takes_a_new_number_after_them() {
        let before = [body(Some("F2.b0"), None), body(Some("F3.b0"), None)];
        let mut after = vec![
            body(Some("F9.b0"), None),
            body(Some("F2.b0"), None),
            body(Some("F3.b0"), None),
        ];
        let mut looks = vec!["new", "top", "seam"];
        keep_source_numbers(&before, &mut after, &mut looks);
        // Numbers 0, 1 and 2 are the places, so none is recorded.
        assert_eq!(
            numbers(&after),
            [
                (None, "F2.b0".to_owned()),
                (None, "F3.b0".to_owned()),
                (None, "F9.b0".to_owned())
            ]
        );
        assert_eq!(looks, ["top", "seam", "new"]);
    }

    #[test]
    fn a_gained_body_never_takes_the_number_of_one_that_went() {
        // F2.b0 went before (number 0 unused), F9.b0 is new.
        let before = [body(Some("F3.b0"), Some(1))];
        let mut after = vec![body(Some("F9.b0"), None), body(Some("F3.b0"), None)];
        let mut looks: Vec<()> = Vec::new();
        keep_source_numbers(&before, &mut after, &mut looks);
        assert_eq!(
            numbers(&after),
            [(Some(1), "F3.b0".to_owned()), (Some(2), "F9.b0".to_owned())]
        );
        assert!(looks.is_empty());
    }

    #[test]
    fn unchanged_bodies_and_links_that_record_nothing_stay_by_their_places() {
        let before = [body(Some("F2.b0"), None), body(Some("F3.b0"), None)];
        let mut after = vec![body(Some("F2.b0"), None), body(Some("F3.b0"), None)];
        let mut looks = vec![1, 2];
        keep_source_numbers(&before, &mut after, &mut looks);
        assert_eq!(
            numbers(&after),
            [(None, "F2.b0".to_owned()), (None, "F3.b0".to_owned())]
        );
        assert_eq!(looks, [1, 2]);

        // Saved before the bodies recorded where they come from.
        let before = [body(None, None), body(None, None)];
        let mut after = vec![body(Some("F3.b0"), None)];
        keep_source_numbers(&before, &mut after, &mut Vec::<()>::new());
        assert_eq!(numbers(&after), [(None, "F3.b0".to_owned())]);

        // Chosen parts number their bodies themselves.
        let before = [body(Some("F2.b0"), None), body(Some("F3.b0"), None)];
        let mut after = vec![body(Some("F3.b0"), Some(0))];
        keep_source_numbers(&before, &mut after, &mut Vec::<()>::new());
        assert_eq!(numbers(&after), [(Some(0), "F3.b0".to_owned())]);
    }

    #[test]
    fn a_one_component_link_switched_to_the_whole_design_keeps_its_numbers() {
        // Read in the one component before, through its occurrence now
        // (mitcad#3874).
        let before = through_occurrence(
            &[body(Some("F3.b0"), None), body(Some("F4.b0"), None)],
            crate::ids::OccurrenceUid(1),
        );
        let mut after = vec![body(Some("O1/F3.b0"), None), body(Some("O1/F4.b0"), None)];
        keep_source_numbers(&before, &mut after, &mut Vec::<()>::new());
        assert_eq!(
            numbers(&after),
            [(None, "O1/F3.b0".to_owned()), (None, "O1/F4.b0".to_owned())]
        );
        // The first one gone: the second keeps its number.
        let mut after = vec![body(Some("O1/F4.b0"), None)];
        keep_source_numbers(&before, &mut after, &mut Vec::<()>::new());
        assert_eq!(numbers(&after), [(Some(1), "O1/F4.b0".to_owned())]);
    }

    /// The occurrence `path` of the design chosen, its bodies numbered.
    fn part(path: &[u32], bodies: &[u32], sources: &[(u32, &str)]) -> LinkPart {
        LinkPart {
            occurrence: path.iter().map(|o| OccurrenceUid(*o)).collect(),
            body: None,
            name: String::new(),
            bodies: bodies.to_vec(),
            sources: sources
                .iter()
                .map(|(number, body)| LinkPartSource {
                    number: *number,
                    body: (*body).to_owned(),
                })
                .collect(),
            gone: false,
        }
    }

    /// The numbers of `given`: each body's part, its key and whether it
    /// records its source.
    fn part_numbers(
        before: &[BaseBody],
        parts: &[LinkPart],
        saved: &[u32],
        given: &[(usize, &str, bool)],
    ) -> Vec<u32> {
        let bodies: Vec<PartBody> = given
            .iter()
            .map(|(part, key, recorded)| PartBody {
                part: *part,
                key: (*key).to_owned(),
                recorded: *recorded,
                place: None,
            })
            .collect();
        let saved = saved.iter().copied().collect();
        keep_part_numbers(&part_sources(before, parts), before, parts, &saved, &bodies)
    }

    #[test]
    fn a_chosen_parts_bodies_go_by_their_sources_not_by_their_order() {
        // A link that records its bodies' sources alone, saved before its
        // parts did: the first body goes, another is new.
        let before = [
            body(Some("O1/F2.b0"), Some(0)),
            body(Some("O1/F3.b0"), Some(1)),
        ];
        let parts = [part(&[1], &[0, 1], &[])];
        let given = [(0, "O1/F3.b0", true), (0, "O1/F9.b0", true)];
        assert_eq!(part_numbers(&before, &parts, &[], &given), [1, 2]);

        // It is away, by the part's record, and comes back.
        let before = [body(Some("O1/F3.b0"), Some(1))];
        let parts = [part(&[1], &[1], &[(0, "O1/F2.b0"), (1, "O1/F3.b0")])];
        let given = [
            (0, "O1/F2.b0", true),
            (0, "O1/F3.b0", true),
            (0, "O1/F9.b0", true),
        ];
        assert_eq!(part_numbers(&before, &parts, &[], &given), [0, 1, 2]);

        // The parts gone keep theirs.
        let parts = [part(&[1], &[1], &[]), part(&[2], &[4], &[])];
        let given = [(0, "O1/F3.b0", true), (0, "O1/F9.b0", true)];
        assert_eq!(part_numbers(&before, &parts, &[4], &given), [1, 5]);
    }

    #[test]
    fn a_mesh_body_of_a_chosen_part_has_its_number_by_the_parts_record() {
        // The mesh of `F2.b0` records nothing itself. Before the part did,
        // it takes the number no other body tells.
        let before = [body(None, Some(0)), body(Some("O1/F3.b0"), Some(1))];
        let given = [(0, "O1/F2.b0", false), (0, "O1/F3.b0", true)];
        let parts = [part(&[1], &[0, 1], &[])];
        assert_eq!(part_numbers(&before, &parts, &[], &given), [0, 1]);
        // Of two, the first goes: the second keeps its own.
        let before = [body(None, Some(0)), body(None, Some(1))];
        let parts = [part(&[1], &[0, 1], &[(0, "O1/F2.b0"), (1, "O1/F4.b0")])];
        let given = [(0, "O1/F4.b0", false)];
        assert_eq!(part_numbers(&before, &parts, &[], &given), [1]);
    }

    #[test]
    fn a_body_is_recorded_with_the_most_particular_part_it_lies_in() {
        let before = [
            body(Some("O1/F2.b0"), Some(0)),
            body(Some("O1/O3/F5.b0"), Some(1)),
            body(Some("O11/F2.b0"), Some(2)),
        ];
        // O1/O3 chosen besides O1, which recorded its bodies until now.
        let parts = [
            part(&[1], &[0, 1], &[(1, "O1/O3/F5.b0"), (3, "O1/O3/F6.b0")]),
            part(&[1, 3], &[], &[]),
        ];
        let known = part_sources(&before, &parts);
        let expected = [
            (0, (0, "O1/F2.b0".to_owned())),
            (1, (1, "O1/O3/F5.b0".to_owned())),
            (3, (1, "O1/O3/F6.b0".to_owned())),
        ];
        assert_eq!(known, BTreeMap::from(expected));
    }

    #[test]
    fn the_number_a_body_had_is_found_by_where_it_comes_from() {
        let before = [body(Some("F2.b0"), Some(3)), body(Some("F3.b0"), Some(5))];
        assert_eq!(number_from(&before, &body(Some("F3.b0"), None)), Some(5));
        assert_eq!(number_from(&before, &body(Some("F7.b0"), None)), None);
        assert_eq!(number_from(&before, &body(None, None)), None);
    }
}
