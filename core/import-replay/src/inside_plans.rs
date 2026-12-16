// SPDX-License-Identifier: MIT
//! Whether the copies of a component inside a filled component would place
//! the occurrences in it alike (mitcad#5174).
//!
//! A copy made inside a filled component ([`crate::references::Linker`]:
//! the fill of a second arrangement, a component made unique inside a
//! copy) shares the components placed below it that nothing makes differ
//! (mitcad#4905). The captured positions inside the filled components place
//! occurrences with `capture_position` features in their parents, so a
//! component they place occurrences in was always copied: a copy sharing it
//! would move them in the original too. That is needed only where the
//! copies place them differently. Here the positions are read as the
//! positions plan reads them ([`crate::references::Linker::plan`]: each
//! level's placement in its parent, relative to the levels above as the
//! positions before put them), but along each path to the component on its
//! own, as if every level on it were a component of its own (what the
//! copies make of them): each path's plan gives, by timeline index and
//! occurrence, the placement in the component and whether it comes in at
//! its point of the timeline ([`crate::references::Linker::place_at`]). A
//! component whose paths all have the same plan is placed alike in every
//! copy: one component with one set of `capture_position` features places
//! its occurrences where the copies' own would. A path that the positions
//! do not pass at all leaves the occurrences where the other document has
//! them, so it differs from one they pass.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mitcad_model::assembly::{Assembly, inverse};
use mitcad_model::{ComponentUid, Document, Kernel, OccurrenceUid, Transform};

use crate::references::{INSIDE_PLACEMENTS_INDEX, Outer, inside_occurrence, same, same_within};
use crate::report::DesignReport;

/// One captured position inside a filled component, read along its own
/// path.
#[derive(Debug, Clone)]
struct Route {
    /// The captured position's timeline index.
    index: i64,
    /// The occurrences from the captured position's component down to the
    /// level it places.
    path: Vec<OccurrenceUid>,
    /// The design's own occurrences on it (the position's `outer`).
    outer: Vec<OccurrenceUid>,
    /// The level's placement in its parent.
    local: Transform,
    /// The level is grounded (the positions plan moves it after the
    /// timeline, not at its point).
    grounded: bool,
}

/// What the positions do along one path to a component: by timeline
/// index and occurrence placed in the component, its placement there (None
/// where two positions of the same path and point disagree) and whether it
/// waits for the end of the timeline rather than coming in at its point.
type PathPlan = BTreeMap<(i64, OccurrenceUid), (Option<Transform>, bool)>;

/// The components inside the filled components that the design's captured
/// positions place occurrences in differently along different paths to
/// them, or along some paths only (the module documentation). `inside`
/// gives each filled component's occurrences by their GUIDs; `alias` is a
/// component not filled yet, read as the one it will be filled from (its
/// paths then lead into that one's).
pub(crate) fn placed_apart<K: Kernel>(
    doc: &Document<K>,
    report: &DesignReport,
    inside: &HashMap<ComponentUid, HashMap<String, Vec<OccurrenceUid>>>,
    outer: &Outer,
    alias: Option<(ComponentUid, ComponentUid)>,
) -> BTreeSet<ComponentUid> {
    let a = doc.assembly();
    let routes = routes(doc, report, inside, outer, alias);
    // The paths from the root to the captured positions' components.
    let mut above: HashMap<ComponentUid, Vec<Vec<OccurrenceUid>>> = HashMap::new();
    let mut plans: BTreeMap<ComponentUid, BTreeMap<Vec<OccurrenceUid>, PathPlan>> = BTreeMap::new();
    for (k, route) in routes.iter().enumerate() {
        let Some((&last, parents)) = route.path.split_last() else {
            continue;
        };
        let Some(component) = a.occurrence(last).map(|o| o.parent) else {
            continue;
        };
        let Some(top) = route.path.first().and_then(|o| a.occurrence(*o)) else {
            continue;
        };
        let waits = waits(&routes, k, outer);
        let starts = above
            .entry(top.parent)
            .or_insert_with(|| a.paths_to(top.parent));
        let by_path = plans.entry(component).or_default();
        for start in starts.iter() {
            let mut key = start.clone();
            key.extend_from_slice(parents);
            let plan = by_path.entry(key).or_default();
            match plan.get_mut(&(route.index, last)) {
                Some((at, _)) => {
                    if at.is_some_and(|t| !same(&t, &route.local)) {
                        *at = None;
                    }
                }
                None => {
                    plan.insert((route.index, last), (Some(route.local), waits));
                }
            }
        }
    }
    plans
        .into_iter()
        .filter(|(component, by_path)| apart(a, *component, by_path, alias))
        .map(|(component, _)| component)
        .collect()
}

/// Whether the paths to `component` have different plans (`by_path`, by the
/// path from the root to the component's occurrence); every path to it is
/// one, those of `alias` too ([`placed_apart`]).
fn apart(
    a: &Assembly,
    component: ComponentUid,
    by_path: &BTreeMap<Vec<OccurrenceUid>, PathPlan>,
    alias: Option<(ComponentUid, ComponentUid)>,
) -> bool {
    let mut paths: BTreeSet<Vec<OccurrenceUid>> = a.paths_to(component).into_iter().collect();
    if let Some((filled, from)) = alias {
        // The paths it will have through the component filled from `from`.
        let through: Vec<Vec<OccurrenceUid>> = a.paths_to(filled);
        let mut more = Vec::new();
        for path in &paths {
            let Some(k) = path
                .iter()
                .position(|o| a.occurrence(*o).is_some_and(|o| o.component == from))
            else {
                continue;
            };
            for start in &through {
                let mut p = start.clone();
                p.extend_from_slice(&path[k + 1..]);
                more.push(p);
            }
        }
        paths.extend(more);
    }
    paths.extend(by_path.keys().cloned());
    let none = PathPlan::new();
    let mut plans = paths.iter().map(|p| by_path.get(p).unwrap_or(&none));
    let Some(first) = plans.next() else {
        return false;
    };
    plans.any(|plan| !alike(first, plan))
}

/// Whether two paths' plans place the same occurrences at the same points
/// of the timeline alike.
fn alike(a: &PathPlan, b: &PathPlan) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|((ka, (ta, wa)), (kb, (tb, wb)))| {
            ka == kb
                && wa == wb
                && match (ta, tb) {
                    (Some(x), Some(y)) => same(x, y),
                    (None, None) => true,
                    _ => false,
                }
        })
}

/// The captured positions inside the filled components, each read along
/// its own path (the module documentation), in the order the positions
/// plan reads them: the levels above each placed as the positions before
/// put them on the same path, else where the file has the design's own
/// occurrences at the position's point, else where they are.
fn routes<K: Kernel>(
    doc: &Document<K>,
    report: &DesignReport,
    inside: &HashMap<ComponentUid, HashMap<String, Vec<OccurrenceUid>>>,
    outer: &Outer,
    alias: Option<(ComponentUid, ComponentUid)>,
) -> Vec<Route> {
    let a = doc.assembly();
    let mut positions: Vec<_> = report.components.positions_inside.iter().collect();
    positions.sort_by_key(|p| (p.index, p.inner.len()));
    // Each level's placement in its parent by the path to it, with the
    // timeline index of the position that gave it.
    let mut planned: HashMap<Vec<OccurrenceUid>, (i64, Transform)> = HashMap::new();
    let mut out = Vec::new();
    for p in positions {
        let Some(mut start) = p
            .outer
            .last()
            .and_then(|o| a.occurrence(*o))
            .map(|o| o.component)
        else {
            continue;
        };
        if let Some((filled, from)) = alias
            && start == filled
        {
            start = from;
        }
        let Some(guids) = inside.get(&start) else {
            continue;
        };
        let mut path = p.outer.clone();
        let mut component = start;
        let mut found = true;
        for g in &p.inner {
            match inside_occurrence(a, guids, g, component) {
                Some(o) => {
                    path.push(o.uid);
                    component = o.component;
                }
                None => {
                    found = false;
                    break;
                }
            }
        }
        if !found || path.len() <= p.outer.len() {
            continue;
        }
        let last = path[path.len() - 1];
        let grounded = a.occurrence(last).is_some_and(|o| o.grounded);
        let timeline = p.index != INSIDE_PLACEMENTS_INDEX;
        let (from, own) = match p.above.filter(|_| timeline) {
            Some(above) => (above, p.outer.len()),
            None => (Transform::IDENTITY, 0),
        };
        let parent = (own..path.len() - 1).fold(from, |t, level| {
            let o = path[level];
            t.after(
                &planned
                    .get(&path[..=level])
                    .map(|(_, t)| *t)
                    .or_else(|| {
                        (timeline && level < p.outer.len())
                            .then(|| {
                                outer
                                    .placements
                                    .get(&o)
                                    .and_then(|s| s.get(&p.index))
                                    .copied()
                            })
                            .flatten()
                    })
                    .or_else(|| doc.placement(o))
                    .unwrap_or(Transform::IDENTITY),
            )
        });
        let local = inverse(&parent).after(&p.placement);
        // (A grounded level does not move at a point of the timeline; the
        // first of two positions of one path at one point stands.)
        if !(grounded && timeline) && planned.get(&path).is_none_or(|(at, _)| *at != p.index) {
            planned.insert(path.clone(), (p.index, local));
        }
        out.push(Route {
            index: p.index,
            path,
            outer: p.outer.clone(),
            local,
            grounded,
        });
    }
    out
}

/// Whether the placement of route `k` waits for the end of the timeline
/// rather than coming in at its point (as the positions plan's
/// `not_at_point`): a joint of the design comes, or the file moves one of
/// the design's occurrences above it, before the same path's level is
/// placed again.
fn waits(routes: &[Route], k: usize, outer: &Outer) -> bool {
    let route = &routes[k];
    if route.grounded || route.index == INSIDE_PLACEMENTS_INDEX {
        return false;
    }
    let next = routes[k + 1..]
        .iter()
        .find(|r| r.path == route.path && r.index > route.index)
        .map_or(INSIDE_PLACEMENTS_INDEX, |r| r.index)
        .max(route.index + 1);
    if outer.joints.range(route.index + 1..next).next().is_some() {
        return true;
    }
    route.outer.iter().any(|o| {
        let Some(steps) = outer.placements.get(o) else {
            return false;
        };
        let Some(there) = steps.get(&route.index) else {
            return false;
        };
        steps
            .range(route.index + 1..next)
            .any(|(_, t)| !same_within(t, there))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::captures::InsidePosition;
    use mitcad_model::testing::MockKernel;

    fn shift(x: f64, y: f64, z: f64) -> Transform {
        Transform::translation([x, y, z])
    }

    /// A filled component (`Doc`) placed twice in the root, placing a
    /// sub-assembly (`Sub`) twice, which places a holder (`Holder`) that
    /// places a pin: the pin's GUID names it inside `Doc`'s copies.
    struct Filled {
        doc: Document<MockKernel>,
        filled: ComponentUid,
        holder: ComponentUid,
        firsts: [OccurrenceUid; 2],
        subs: [OccurrenceUid; 2],
        holder_at: OccurrenceUid,
        inside: HashMap<ComponentUid, HashMap<String, Vec<OccurrenceUid>>>,
    }

    fn filled() -> Filled {
        let mut doc = Document::new(MockKernel::default());
        let (filled, first) = doc
            .add_component(Some("Doc"), ComponentUid::ROOT, Transform::IDENTITY)
            .unwrap();
        let (sub, sub_one) = doc
            .add_component(Some("Sub"), filled, shift(0.0, 10.0, 0.0))
            .unwrap();
        let sub_two = doc
            .add_occurrence(sub, filled, shift(0.0, 50.0, 0.0))
            .unwrap();
        let (holder, holder_at) = doc
            .add_component(Some("Holder"), sub, shift(5.0, 0.0, 0.0))
            .unwrap();
        let (_, pin) = doc
            .add_component(Some("Pin"), holder, Transform::IDENTITY)
            .unwrap();
        let second = doc
            .add_occurrence(filled, ComponentUid::ROOT, shift(200.0, 0.0, 0.0))
            .unwrap();
        let inside = HashMap::from([(
            filled,
            HashMap::from([
                ("sub-one".to_owned(), vec![sub_one]),
                ("sub-two".to_owned(), vec![sub_two]),
                ("holder".to_owned(), vec![holder_at]),
                ("pin".to_owned(), vec![pin]),
            ]),
        )]);
        Filled {
            doc,
            filled,
            holder,
            firsts: [first, second],
            subs: [sub_one, sub_two],
            holder_at,
            inside,
        }
    }

    /// A captured position at `index` of the pin through `outer` and the
    /// sub-assembly occurrence `sub`, at `x` along its holder.
    fn pin_at(f: &Filled, outer: OccurrenceUid, sub: &str, index: i64, x: f64) -> InsidePosition {
        let a = f.doc.assembly();
        let sub_at = if sub == "sub-one" {
            f.subs[0]
        } else {
            f.subs[1]
        };
        let frame = [outer, sub_at, f.holder_at]
            .iter()
            .fold(Transform::IDENTITY, |t, o| {
                t.after(&a.occurrence(*o).unwrap().transform)
            });
        InsidePosition {
            index,
            outer: vec![outer],
            inner: vec![sub.to_owned(), "holder".to_owned(), "pin".to_owned()],
            placement: frame.after(&shift(x, 0.0, 0.0)),
            above: None,
        }
    }

    fn report(positions: Vec<InsidePosition>) -> DesignReport {
        let mut report = DesignReport::default();
        report.components.positions_inside = positions;
        report
    }

    #[test]
    fn a_holder_whose_pin_every_path_places_alike_is_not_placed_apart() {
        // Both sub-assemblies of both occurrences of the filled component
        // put the pin 3 mm along its holder at the same item.
        let f = filled();
        let mut positions = Vec::new();
        for outer in f.firsts {
            for sub in ["sub-one", "sub-two"] {
                positions.push(pin_at(&f, outer, sub, 4, 3.0));
            }
        }
        let apart = placed_apart(
            &f.doc,
            &report(positions),
            &f.inside,
            &Outer::default(),
            None,
        );
        assert!(apart.is_empty(), "{apart:?}");
    }

    #[test]
    fn a_holder_whose_pin_one_path_places_elsewhere_is_placed_apart() {
        let f = filled();
        let mut positions = Vec::new();
        for outer in f.firsts {
            for sub in ["sub-one", "sub-two"] {
                positions.push(pin_at(&f, outer, sub, 4, 3.0));
            }
        }
        // The second sub-assembly of the second copy: 7 mm.
        positions[3] = pin_at(&f, f.firsts[1], "sub-two", 4, 7.0);
        let apart = placed_apart(
            &f.doc,
            &report(positions),
            &f.inside,
            &Outer::default(),
            None,
        );
        assert_eq!(apart, BTreeSet::from([f.holder]));
        // The same placement at another item of the timeline differs too.
        let mut positions = Vec::new();
        for outer in f.firsts {
            for sub in ["sub-one", "sub-two"] {
                positions.push(pin_at(&f, outer, sub, 4, 3.0));
            }
        }
        positions[1] = pin_at(&f, f.firsts[0], "sub-two", 6, 3.0);
        let apart = placed_apart(
            &f.doc,
            &report(positions),
            &f.inside,
            &Outer::default(),
            None,
        );
        assert_eq!(apart, BTreeSet::from([f.holder]));
    }

    #[test]
    fn a_holder_whose_pin_only_some_paths_place_is_placed_apart() {
        // A path the positions do not pass leaves the pin where its
        // document has it: the copies differ.
        let f = filled();
        let positions = vec![
            pin_at(&f, f.firsts[0], "sub-one", 4, 3.0),
            pin_at(&f, f.firsts[0], "sub-two", 4, 3.0),
            pin_at(&f, f.firsts[1], "sub-one", 4, 3.0),
        ];
        let apart = placed_apart(
            &f.doc,
            &report(positions),
            &f.inside,
            &Outer::default(),
            None,
        );
        assert_eq!(apart, BTreeSet::from([f.holder]));
    }

    #[test]
    fn a_component_not_filled_yet_is_read_through_the_one_it_is_filled_from() {
        // A second arrangement of the document, empty until it is filled
        // from the first one's copy: its positions lead into the first's.
        let mut f = filled();
        let (variant, variant_at) = f
            .doc
            .add_component(Some("Doc (2)"), ComponentUid::ROOT, shift(0.0, 300.0, 0.0))
            .unwrap();
        let mut positions = Vec::new();
        for outer in f.firsts {
            for sub in ["sub-one", "sub-two"] {
                positions.push(pin_at(&f, outer, sub, 4, 3.0));
            }
        }
        let alias = Some((variant, f.filled));
        // Without positions through it the variant's paths differ.
        let apart = placed_apart(
            &f.doc,
            &report(positions.clone()),
            &f.inside,
            &Outer::default(),
            alias,
        );
        assert_eq!(apart, BTreeSet::from([f.holder]));
        // With the same ones the holder is placed alike in it.
        for sub in ["sub-one", "sub-two"] {
            let mut p = pin_at(&f, f.firsts[0], sub, 4, 3.0);
            p.outer = vec![variant_at];
            p.placement = shift(0.0, 300.0, 0.0).after(&p.placement);
            positions.push(p);
        }
        let apart = placed_apart(
            &f.doc,
            &report(positions),
            &f.inside,
            &Outer::default(),
            alias,
        );
        assert!(apart.is_empty(), "{apart:?}");
    }

    #[test]
    fn a_position_that_waits_for_the_end_on_one_path_only_is_placed_apart() {
        // The same placements, but on one path the level comes in at the
        // end of the timeline rather than at its item.
        let f = filled();
        let mut positions = Vec::new();
        for outer in f.firsts {
            for sub in ["sub-one", "sub-two"] {
                positions.push(pin_at(&f, outer, sub, 4, 3.0));
            }
        }
        // The file moves the second occurrence of the filled component
        // after the item: the positions through it wait for the end.
        let mut outer = Outer::default();
        outer.placements.insert(
            f.firsts[1],
            BTreeMap::from([(4, shift(200.0, 0.0, 0.0)), (5, shift(250.0, 0.0, 0.0))]),
        );
        let apart = placed_apart(&f.doc, &report(positions.clone()), &f.inside, &outer, None);
        assert_eq!(apart, BTreeSet::from([f.holder]));
        // A joint after it makes every path wait alike.
        let outer = Outer {
            joints: BTreeSet::from([5]),
            ..Outer::default()
        };
        let apart = placed_apart(&f.doc, &report(positions), &f.inside, &outer, None);
        assert!(apart.is_empty(), "{apart:?}");
    }
}
