// SPDX-License-Identifier: MIT
//! Which component each history blob of an `.f3d` file is of, as the
//! bridges' timeline import finds it (`StoredFile::link_histories` in
//! `core/ffi-imports/src/f3d_import.rs`): by the items that name its operations,
//! else by the bodies it shares with the component's stored ones. The
//! decoder links the histories it looks for an item's inputs in by the same
//! rule for the items (`Timeline::links` in `inputs.rs`, mitcad#6465); it
//! reads no bodies for it.
//!
//! The operations' numbers count per component, so a low number is in
//! nearly every blob and named by nearly every component's items: a design
//! of 2 296 component histories gave 5 260 151 pairs of a blob and a
//! component (mitcad#6090). Whatever is asked of a pair is therefore asked
//! of the pairs of its own blob or its own component only, and the pairs
//! settled there are passed over once.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hash;

/// How many operations of a blob the items of a component name: the count,
/// the blob and the component's object id.
pub type NamedRow = (usize, usize, u64);

/// The pairs of a blob and a component whose items name operations of it,
/// the most named operations first, then by blob and component. `blobs`:
/// each blob with its operations by number; `items`: each item's operation
/// number and the component that owns it (one without an owner says
/// nothing).
pub fn named_rows<'a>(
    blobs: impl IntoIterator<Item = (usize, &'a HashMap<i64, usize>)>,
    items: impl IntoIterator<Item = (i64, Option<u64>)>,
) -> Vec<NamedRow> {
    // By operation number, the owners of the items that name it, each with
    // how many of its items do.
    let mut owners: HashMap<i64, HashMap<u64, usize>> = HashMap::new();
    for (operation, owner) in items {
        if let Some(owner) = owner {
            *owners
                .entry(operation)
                .or_default()
                .entry(owner)
                .or_default() += 1;
        }
    }
    let mut rows = Vec::new();
    for (blob, operations) in blobs {
        mitcad_reading::step();
        let mut by_owner: HashMap<u64, usize> = HashMap::new();
        for named in operations.keys().filter_map(|n| owners.get(n)) {
            for (&owner, count) in named {
                *by_owner.entry(owner).or_default() += count;
            }
        }
        rows.extend(by_owner.into_iter().map(|(c, n)| (n, blob, c)));
    }
    rows.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    rows
}

/// The blobs linked to components, in the order they were linked, and how
/// many rows (or bodies) were looked at for it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Links {
    pub links: Vec<(usize, u64)>,
    pub looked_at: u64,
}

/// The rows of one blob or one component in the rows' order, with how far
/// those settled are passed over: a blob once linked and a component once
/// taken stay so.
#[derive(Default)]
struct Group {
    rows: Vec<usize>,
    /// The first row still open.
    first: usize,
    /// The second one, looked for only past [`Group::first`].
    second: usize,
}

impl Group {
    /// The first open row (`open`) other than `own`, which is open itself:
    /// of the open rows but `own` it has the largest count.
    fn rival(
        &mut self,
        own: usize,
        open: impl Fn(usize) -> bool,
        looked_at: &mut u64,
    ) -> Option<usize> {
        let mut pass = |from: usize| {
            let mut at = from;
            while let Some(&row) = self.rows.get(at) {
                *looked_at += 1;
                if open(row) {
                    break;
                }
                at += 1;
            }
            at
        };
        self.first = pass(self.first);
        let first = *self.rows.get(self.first)?;
        if first != own {
            return Some(first);
        }
        self.second = pass(self.second.max(self.first + 1));
        self.rows.get(self.second).copied()
    }
}

/// The blobs of the components whose items name most of their operations:
/// of the `rows` ([`named_rows`]), the most named operations first, each
/// links its blob to its component where the blob has none yet, the
/// component is not taken (`taken` before any, or by an earlier row), no
/// other blob without a component has as many operations the component's
/// items name, and no other component not taken yet names as many of the
/// blob's.
pub fn link_by_items(rows: &[NamedRow], taken: &HashSet<u64>) -> Links {
    let mut of_blob: HashMap<usize, Group> = HashMap::new();
    let mut of_component: HashMap<u64, Group> = HashMap::new();
    for (row, &(_, blob, component)) in rows.iter().enumerate() {
        of_blob.entry(blob).or_default().rows.push(row);
        of_component.entry(component).or_default().rows.push(row);
    }
    let mut out = Links::default();
    let mut linked: HashSet<usize> = HashSet::new();
    let mut taken = taken.clone();
    for (row, &(count, blob, component)) in rows.iter().enumerate() {
        mitcad_reading::tick();
        if linked.contains(&blob) || taken.contains(&component) {
            continue;
        }
        let rival_blob = of_component.get_mut(&component).and_then(|group| {
            group.rival(row, |r| !linked.contains(&rows[r].1), &mut out.looked_at)
        });
        if rival_blob.is_some_and(|r| rows[r].0 >= count) {
            continue;
        }
        let rival_component = of_blob.get_mut(&blob).and_then(|group| {
            group.rival(row, |r| !taken.contains(&rows[r].2), &mut out.looked_at)
        });
        if rival_component.is_some_and(|r| rows[r].0 >= count) {
            continue;
        }
        taken.insert(component);
        linked.insert(blob);
        out.links.push((blob, component));
    }
    out
}

/// The blobs of the components whose stored bodies they share the most:
/// `stored` gives each `.smb` blob's component and bodies, `histories`
/// each blob without a component yet with the distinct bodies of its
/// states. The pairs with the most bodies in common first, then by blob,
/// then in the order of `stored`; each blob gets one component, and each
/// component not `taken` one blob.
pub fn link_by_shared_bodies<K: Eq + Hash>(
    stored: &[(u64, HashSet<K>)],
    histories: &[(usize, Vec<K>)],
    taken: &HashSet<u64>,
) -> Links {
    let mut holders: HashMap<&K, Vec<usize>> = HashMap::new();
    for (at, (_, bodies)) in stored.iter().enumerate() {
        for body in bodies {
            holders.entry(body).or_default().push(at);
        }
    }
    let mut out = Links::default();
    // (Bodies in common, blob, position in `stored`.)
    let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
    for (blob, bodies) in histories {
        mitcad_reading::step();
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        for &at in bodies.iter().filter_map(|b| holders.get(b)).flatten() {
            out.looked_at += 1;
            *shared.entry(at).or_default() += 1;
        }
        pairs.extend(shared.into_iter().map(|(at, count)| (count, *blob, at)));
    }
    pairs.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut linked: HashSet<usize> = HashSet::new();
    let mut taken = taken.clone();
    for (_, blob, at) in pairs {
        let component = stored[at].0;
        if !linked.contains(&blob) && taken.insert(component) {
            linked.insert(blob);
            out.links.push((blob, component));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule as it was before mitcad#6090: each row against all rows.
    fn every_row_against_all(rows: &[NamedRow], taken: &HashSet<u64>) -> Vec<(usize, u64)> {
        let mut taken = taken.clone();
        let mut linked: HashMap<usize, u64> = HashMap::new();
        let mut links = Vec::new();
        for &(n, h, component) in rows {
            if linked.contains_key(&h) || taken.contains(&component) {
                continue;
            }
            let rival_blob = rows.iter().any(|&(m, hh, cc)| {
                cc == component && hh != h && m >= n && !linked.contains_key(&hh)
            });
            let rival_component = rows
                .iter()
                .any(|&(m, hh, cc)| hh == h && cc != component && m >= n && !taken.contains(&cc));
            if rival_blob || rival_component {
                continue;
            }
            taken.insert(component);
            linked.insert(h, component);
            links.push((h, component));
        }
        links
    }

    /// The rows as they were counted before: each blob against all items.
    fn every_blob_against_all(
        blobs: &[(usize, HashMap<i64, usize>)],
        items: &[(i64, Option<u64>)],
    ) -> Vec<NamedRow> {
        let mut rows = Vec::new();
        for (h, operations) in blobs {
            let mut by_owner: HashMap<u64, usize> = HashMap::new();
            for (operation, owner) in items {
                if let Some(owner) = owner
                    && operations.contains_key(operation)
                {
                    *by_owner.entry(*owner).or_default() += 1;
                }
            }
            rows.extend(by_owner.into_iter().map(|(c, n)| (n, *h, c)));
        }
        rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        rows
    }

    /// The bodies' rule as it was: each blob against each stored one.
    fn every_blob_against_all_stored(
        stored: &[(u64, HashSet<u32>)],
        histories: &[(usize, Vec<u32>)],
        taken: &HashSet<u64>,
    ) -> Vec<(usize, u64)> {
        let mut pairs = Vec::new();
        for (h, bodies) in histories {
            for (component, set) in stored {
                let score = bodies.iter().filter(|k| set.contains(k)).count();
                if score > 0 {
                    pairs.push((score, *h, *component));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut taken = taken.clone();
        let mut linked = HashSet::new();
        let mut links = Vec::new();
        for (_, h, component) in pairs {
            if !linked.contains(&h) && taken.insert(component) {
                linked.insert(h);
                links.push((h, component));
            }
        }
        links
    }

    /// Numbers from a seed (xorshift), the same on every run.
    struct Numbers(u64);

    impl Numbers {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }
    }

    /// Small made-up designs, their operations' numbers low, so that counts
    /// tie, blobs compete for a component and components for a blob: the
    /// same rows and the same links, in the same order, as each row against
    /// all gives.
    #[test]
    fn the_links_by_the_items_are_those_of_every_row_against_all() {
        let mut numbers = Numbers(0x6090);
        let (mut some, mut none) = (0, 0);
        for case in 0..2_000 {
            let (blob_count, component_count) = (1 + numbers.below(7), 1 + numbers.below(7));
            let highest = 1 + numbers.below(9) as i64;
            // (Blobs with a component already are left out, as gaps.)
            let blobs: Vec<(usize, HashMap<i64, usize>)> = (0..blob_count as usize)
                .filter(|_| numbers.below(8) > 0)
                .collect::<Vec<_>>()
                .into_iter()
                .map(|h| {
                    let operations = (1..=highest)
                        .filter(|_| numbers.below(3) > 0)
                        .map(|n| (n, n as usize))
                        .collect();
                    (h, operations)
                })
                .collect();
            let items: Vec<(i64, Option<u64>)> = (0..numbers.below(30))
                .map(|_| {
                    let operation = 1 + numbers.below(highest as u64 + 2) as i64;
                    let owner = numbers.below(component_count + 1);
                    (operation, (owner > 0).then_some(owner))
                })
                .collect();
            let taken: HashSet<u64> = (1..=component_count)
                .filter(|_| numbers.below(6) == 0)
                .collect();
            let rows = named_rows(blobs.iter().map(|(h, o)| (*h, o)), items.iter().copied());
            assert_eq!(rows, every_blob_against_all(&blobs, &items), "case {case}");
            let links = link_by_items(&rows, &taken).links;
            assert_eq!(links, every_row_against_all(&rows, &taken), "case {case}");
            if links.is_empty() {
                none += 1;
            } else {
                some += 1;
            }
        }
        // (The cases do link, and do leave blobs to the bodies.)
        assert!(
            some > 200 && none > 200,
            "{some} with links, {none} without"
        );
    }

    /// Rows with counts of any kind, not only those items can give.
    #[test]
    fn the_links_of_any_rows_are_those_of_every_row_against_all() {
        let mut numbers = Numbers(0x5976);
        for case in 0..2_000 {
            let (blobs, components) = (1 + numbers.below(9) as usize, 1 + numbers.below(9));
            let most = 1 + numbers.below(12);
            let mut rows: Vec<NamedRow> = Vec::new();
            for h in 0..blobs {
                for c in 1..=components {
                    if numbers.below(4) > 0 {
                        rows.push((1 + numbers.below(most) as usize, h, c));
                    }
                }
            }
            rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
            let taken: HashSet<u64> = (1..=components).filter(|_| numbers.below(9) == 0).collect();
            assert_eq!(
                link_by_items(&rows, &taken).links,
                every_row_against_all(&rows, &taken),
                "case {case}: {rows:?}"
            );
        }
    }

    /// A design like the reported one, 400 component histories whose first
    /// operations every component's items name (160 000 rows), looks at
    /// each row a few times: against all rows it was up to 5 × 10¹⁰. In
    /// the first half of the components the items name more operations of
    /// their own history than of any other, so half the rows are settled
    /// and passed over on the way; the other half ties.
    #[test]
    fn the_links_of_many_rows_look_at_each_row_a_few_times() {
        const COMPONENTS: usize = 400;
        let own = |c: usize| 100 + c as i64;
        let blobs: Vec<(usize, HashMap<i64, usize>)> = (0..COMPONENTS)
            .map(|c| (c, [(1, 0), (2, 1), (own(c), 2)].into()))
            .collect();
        let items: Vec<(i64, Option<u64>)> = (0..COMPONENTS)
            .flat_map(|c| {
                let owner = Some(1 + c as u64);
                let third = if c < COMPONENTS / 2 { own(c) } else { 3 };
                [(1, owner), (2, owner), (third, owner)]
            })
            .collect();
        let rows = named_rows(blobs.iter().map(|(h, o)| (*h, o)), items);
        assert_eq!(rows.len(), COMPONENTS * COMPONENTS);
        let found = link_by_items(&rows, &HashSet::new());
        let expected: Vec<(usize, u64)> = (0..COMPONENTS / 2).map(|c| (c, 1 + c as u64)).collect();
        assert_eq!(found.links, expected);
        // (Each row at most twice for the two groups it is in, and once
        // more per row that asks each group: first and second.)
        let most = 8 * rows.len() as u64;
        assert!(
            found.looked_at <= most,
            "{} looks at {} rows",
            found.looked_at,
            rows.len()
        );
    }

    /// The same links by the bodies as each blob against each stored one,
    /// also where several stored blobs are of one component.
    #[test]
    fn the_links_by_the_bodies_are_those_of_every_pair() {
        let mut numbers = Numbers(0x2556);
        for case in 0..2_000 {
            let kinds = 1 + numbers.below(12);
            let mut bodies = |most: u64| -> Vec<u32> {
                let count = numbers.below(most + 1);
                (0..count).map(|_| numbers.below(kinds) as u32).collect()
            };
            let stored: Vec<(u64, HashSet<u32>)> = (0..6)
                .map(|at| (1 + at % 5, bodies(5).into_iter().collect()))
                .collect();
            let histories: Vec<(usize, Vec<u32>)> = (0..6)
                .map(|h| {
                    let mut of = bodies(6);
                    of.sort_unstable();
                    of.dedup();
                    (h, of)
                })
                .collect();
            let taken: HashSet<u64> = [1 + case % 9].into();
            assert_eq!(
                link_by_shared_bodies(&stored, &histories, &taken).links,
                every_blob_against_all_stored(&stored, &histories, &taken),
                "case {case}"
            );
        }
    }

    /// Bodies of their own cost one look each, not one per stored blob.
    #[test]
    fn the_links_of_many_histories_look_at_shared_bodies_only() {
        let stored: Vec<(u64, HashSet<u32>)> = (0..5_000u32)
            .map(|k| (1 + u64::from(k), [k].into()))
            .collect();
        let histories: Vec<(usize, Vec<u32>)> = (0..5_000u32)
            .map(|k| (k as usize, vec![k, 10_000 + k]))
            .collect();
        let found = link_by_shared_bodies(&stored, &histories, &HashSet::new());
        assert_eq!(found.links.len(), 5_000);
        assert!(found.links.iter().all(|&(h, c)| c == 1 + h as u64));
        assert_eq!(found.looked_at, 5_000);
    }
}
