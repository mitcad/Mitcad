// SPDX-License-Identifier: MIT
//! Which bodies a feature made and which it took (mitcad#6526).
//!
//! After its stamp (a u32 ffffffff, a file time, a u16 2 and the version)
//! every feature that makes, changes or joins bodies keeps two lists of
//! object numbers: the bodies as it left them, and the bodies it took. Each
//! is a u32 1, a u16 count and as many u16 numbers, or a u32 0 alone where
//! it is empty; a u16 0, a u32 count and the first list's bodies' ids (u32)
//! follow. A feature that changes a body gives it a new number, so the lists
//! of the features before tell which feature began it:
//!
//! - an addition that took no body made one of its own (its "merge result"
//!   off, or it touched none);
//! - a cut took the bodies it cuts, no others *(NIST's FTC 7: a corner pad of
//!   its own is cut through all both ways, the plate under it stays whole)*;
//! - a mirror of bodies keeps a pair of ids for each copy, the copy's and its
//!   original's, and took a body only where it joins them;
//! - a combine took the bodies it joins.
//!
//! *(The private corpus: 5,276 such lists in 1,576 parts; 69 of them name a
//! body whose feature keeps no list the reader finds, and nothing is said of
//! that body.)* A dress-up keeps the number of its body and has no lists.

use super::archive::{u16_at, u32_at};

/// The most bodies a list is read with.
const MAX: usize = 512;

/// One feature's lists.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lists {
    /// The bodies as it left them: number and id.
    pub made: Vec<(u16, u32)>,
    /// The numbers of the bodies it took.
    pub took: Vec<u16>,
    /// A mirror's copies: the copy's id and its original's, in the order of
    /// `made`.
    pub copies: Vec<(u32, u32)>,
}

/// What a feature with lists does to bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An addition or a cut.
    Shape,
    Mirror,
    Combine,
    /// It begins bodies the timeline does not tell apart (an imported one).
    Other,
}

/// A body by the item that began it: the item's place in the tree, and which
/// of the item's bodies.
pub type Began = (usize, usize);

/// A list of numbers at `q`, and where it ends.
fn numbers(d: &[u8], q: usize) -> Option<(Vec<u16>, usize)> {
    match u32_at(d, q)? {
        0 => Some((Vec::new(), q + 4)),
        1 => {
            let count = usize::from(u16_at(d, q + 4)?);
            if !(1..=MAX).contains(&count) {
                return None;
            }
            let list = (0..count)
                .map(|i| u16_at(d, q + 6 + 2 * i).filter(|&n| n != 0))
                .collect::<Option<_>>()?;
            Some((list, q + 6 + 2 * count))
        }
        _ => None,
    }
}

/// The lists of the feature whose record lies in `d[from..to]`.
pub fn read(d: &[u8], from: usize, to: usize) -> Option<Lists> {
    let to = to.min(d.len());
    let d = &d[..to];
    let zero = |a: usize, b: usize| d.get(a..b).is_some_and(|z| z.iter().all(|&x| x == 0));
    (from..to.saturating_sub(44)).find_map(|p| {
        if u32_at(d, p)? != u32::MAX {
            return None;
        }
        // After the file time: a u16 2 and the version's four bytes, then a
        // u16 1 and twelve zeros in the files that keep a version there, only
        // six more zeros in the others.
        let version = p + 12;
        if u16_at(d, version)? != 2 {
            return None;
        }
        let q = if u16_at(d, version + 6)? == 1 && zero(version + 8, version + 20) {
            version + 20
        } else if zero(version + 2, version + 12) {
            version + 12
        } else {
            return None;
        };
        let (made, q) = numbers(d, q).filter(|(made, _)| !made.is_empty())?;
        let (took, q) = numbers(d, q)?;
        if u16_at(d, q)? != 0 || usize::try_from(u32_at(d, q + 2)?).ok()? != made.len() {
            return None;
        }
        let ids: Vec<u32> = (0..made.len())
            .map(|i| u32_at(d, q + 6 + 4 * i).filter(|v| (1..0x1_0000).contains(v)))
            .collect::<Option<_>>()?;
        let copies = copies(d, q + 6 + 4 * ids.len(), &ids);
        Some(Lists {
            made: made.into_iter().zip(ids).collect(),
            took,
            copies,
        })
    })
}

/// A mirror's pairs after its lists: a u32 count, then for each copy its id
/// (in the order of `ids`) and its original's. Empty where there are none.
fn copies(d: &[u8], from: usize, ids: &[u32]) -> Vec<(u32, u32)> {
    let pairs = |q: usize| -> Option<Vec<(u32, u32)>> {
        if usize::try_from(u32_at(d, q)?).ok()? != ids.len() {
            return None;
        }
        ids.iter()
            .enumerate()
            .map(|(i, &id)| {
                let copy = u32_at(d, q + 4 + 8 * i)?;
                let original = u32_at(d, q + 8 + 8 * i)?;
                (copy == id && original != id && (1..0x1_0000).contains(&original))
                    .then_some((copy, original))
            })
            .collect()
    };
    (from..d.len()).find_map(pairs).unwrap_or_default()
}

/// The lists of a tree's items, by their places (None: no lists, or
/// suppressed).
#[derive(Debug, Default)]
pub struct Bodies {
    items: Vec<Option<(Kind, Lists)>>,
}

impl Bodies {
    pub fn new(items: Vec<Option<(Kind, Lists)>>) -> Self {
        Self { items }
    }

    pub fn of(&self, place: usize) -> Option<&Lists> {
        self.items.get(place)?.as_ref().map(|(_, l)| l)
    }

    /// Which item began the body that is number `number` before the item at
    /// `before`: back through the features that changed it. None where a
    /// feature on the way keeps no lists, or joined or parted several bodies
    /// other than by a combine, whose result is the earliest of its bodies.
    fn began(&self, number: u16, before: usize) -> Option<Began> {
        let (place, (kind, lists), at) = self.items[..before.min(self.items.len())]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(place, item)| {
                let item = item.as_ref()?;
                let at = item.1.made.iter().position(|&(n, _)| n == number)?;
                Some((place, item, at))
            })?;
        match (kind, &lists.took[..], &lists.made[..]) {
            (Kind::Other, ..) => None,
            (Kind::Mirror, [], _) => Some((place, at)),
            (_, [], [_]) => Some((place, 0)),
            (Kind::Combine, took, [_]) => {
                let all: Vec<Began> = took
                    .iter()
                    .map(|&n| self.began(n, place))
                    .collect::<Option<_>>()?;
                all.into_iter().min()
            }
            (_, &[one], [_]) => self.began(one, place),
            _ => None,
        }
    }

    /// The bodies the item at `place` took, each by the item that began it.
    /// None where one is not known, or it took none.
    pub fn taken(&self, place: usize) -> Option<Vec<Began>> {
        let took = &self.of(place)?.took;
        if took.is_empty() {
            return None;
        }
        took.iter().map(|&n| self.began(n, place)).collect()
    }

    /// The bodies the cut at `place` cuts, where there are others it leaves
    /// alone.
    pub fn scope(&self, place: usize) -> Option<Vec<Began>> {
        let took = &self.of(place)?.took;
        let before = || self.items[..place].iter().flatten().map(|(_, l)| l);
        let left_alone = before()
            .flat_map(|l| &l.made)
            .any(|(n, _)| !took.contains(n) && !before().any(|l| l.took.contains(n)));
        self.taken(place).filter(|_| left_alone)
    }

    /// The originals of the mirror of bodies at `place`, in the order of its
    /// copies.
    pub fn originals(&self, place: usize) -> Option<Vec<Began>> {
        let copies = &self.of(place)?.copies;
        if copies.is_empty() {
            return None;
        }
        copies
            .iter()
            .map(|&(_, original)| {
                let number = self.items[..place]
                    .iter()
                    .flatten()
                    .rev()
                    .flat_map(|(_, l)| &l.made)
                    .find(|(_, id)| *id == original)?
                    .0;
                self.began(number, place)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NIST's FTC 7: a plate, cut; a pad of its own, cut alone; the pad
    /// mirrored, then both; all five joined; an addition to the one body.
    #[test]
    fn the_item_that_began_each_body() {
        let item = |kind, made: &[(u16, u32)], took: &[u16], copies: &[(u32, u32)]| {
            Some((
                kind,
                Lists {
                    made: made.to_vec(),
                    took: took.to_vec(),
                    copies: copies.to_vec(),
                },
            ))
        };
        let tree = Bodies::new(vec![
            item(Kind::Shape, &[(5, 0x65)], &[], &[]),
            item(Kind::Shape, &[(4, 0x66)], &[5], &[]),
            None,
            item(Kind::Shape, &[(3, 0x6d)], &[], &[]),
            item(Kind::Shape, &[(2, 0x6e)], &[3], &[]),
            item(Kind::Mirror, &[(9, 0x71)], &[], &[(0x71, 0x6e)]),
            item(
                Kind::Mirror,
                &[(8, 0x72), (7, 0x73)],
                &[],
                &[(0x72, 0x6e), (0x73, 0x71)],
            ),
            item(Kind::Combine, &[(6, 0x74)], &[4, 8, 7, 9, 2], &[]),
            item(Kind::Shape, &[(10, 0x75)], &[6], &[]),
            item(Kind::Shape, &[(12, 0x76)], &[11], &[]),
        ]);
        // The first cut has only the plate; the second leaves it alone.
        assert_eq!(tree.scope(1), None);
        assert_eq!(tree.scope(4), Some(vec![(3, 0)]));
        assert_eq!(tree.originals(5), Some(vec![(3, 0)]));
        assert_eq!(tree.originals(6), Some(vec![(3, 0), (5, 0)]));
        assert_eq!(
            tree.taken(7),
            Some(vec![(0, 0), (6, 0), (6, 1), (5, 0), (3, 0)])
        );
        // The joined body is the plate's; one no list made is unknown.
        assert_eq!(tree.taken(8), Some(vec![(0, 0)]));
        assert_eq!(tree.scope(8), None);
        assert_eq!(tree.taken(9), None);
    }
}
