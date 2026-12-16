// SPDX-License-Identifier: MIT
//! What the data object of a pattern or mirror stores besides its inputs
//! (mitcad#186): the compute option, the symmetry flags, the distance type
//! and the suppressed elements *(read from one-option variants of each:
//! the bytes that differ between the siblings; checked on the corpora's
//! patterns and mirrors, where the layout parses in all but a few)*.
//!
//! The item's first reference after its root part is the data object
//! ([`CIRCULAR_PATTERN_DATA`], [`RECTANGULAR_PATTERN_DATA`],
//! [`MIRROR_DATA`]). Its tail is, for all three,
//! `u32 compute | u32 kind | i32 -1`, with `compute` 0 optimized, 1
//! identical, 2 adjust and `kind` 0 faces, 1 features, 2 bodies (the
//! pattern's object type; the decoder's own object reading agrees in
//! every pattern and mirror of the corpora). Before it come `u32 n | n`
//! body records ([`BODY_RECORD`]) and 4 or 8 bytes the layouts differ in;
//! the oldest layout of the corpora has neither the gap nor the `-1`.
//!
//! - Circular pattern: after the root part a byte, 1 for a symmetric
//!   pattern; a parameter holder and a direction input; the tail; a byte
//!   (1: the total angle); `u32 m | m` pairs `u64 element number, u64
//!   id`; `u32 e | e` element references ([`PATTERN_ELEMENT`]); the
//!   quantity's holder, the item and its input list; `u32 s | s` `u32`
//!   suppressed element numbers. The numbers count the original as 1: the
//!   suppressed ids of the design's API are one less, and the model's
//!   element indices (the original 0) too. Only one design of the
//!   learning set suppresses an element, so that mapping rests on it.
//!   Over a symmetric partial turn the numbers alternate on both sides of
//!   the original as along a rectangular pattern's symmetric direction
//!   ([`circular_suppressed`], mitcad#5014).
//! - Rectangular pattern: the two distances' parameter holders, then one
//!   byte each for the symmetry in direction one and two, the quantity
//!   holder, the direction inputs (a null byte instead of the second
//!   one for a single direction), the body records, the tail, a byte (0
//!   spacing, 1 extent), the pairs, the elements, three references and
//!   the suppressed numbers. The pairs number the grid's cells diagonal by
//!   diagonal ([`rectangular_number`], mitcad#2899: a reported design's
//!   3 × 4 and 12 × 11 patterns, whose pairs hold exactly those numbers
//!   and no other order's); the suppressed numbers are read in that
//!   numbering, with the quantities, where the pairs agree with it
//!   ([`rectangular_suppressed`]; a one-direction pattern can list the
//!   second direction's defaults too). Along a symmetric direction the
//!   indices alternate ahead of the original and behind it
//!   ([`symmetric_index`], mitcad#4975).
//! - Mirror: after the root part a byte, 1 when the bodies are joined with
//!   their images (`isCombine`; 0 for a mirror of features, whatever the
//!   bodies it makes), and the tail. The mirrors of the variants all
//!   adjust; the compute option of a mirror shares the patterns' layout
//!   and agrees with the original application's dump of 13 real mirrors
//!   (11 adjust, 2 identical).

use super::super::classes::*;
use super::super::stream::{Segment, f64s_at, u32_at, u64_at};

/// The data object of a circular pattern.
pub const CIRCULAR_PATTERN_DATA: &str = "7493A99D-EDFC-4932-8B75-4120A8FA7875";
/// The data object of a rectangular pattern.
pub const RECTANGULAR_PATTERN_DATA: &str = "EA0E146E-3126-42F0-9280-0DE74AB17D78";
/// The data object of a mirror.
pub const MIRROR_DATA: &str = "C444E6AD-33DC-4877-B037-A3A5518856B1";
/// One element of a pattern.
pub const PATTERN_ELEMENT: &str = "AD719C1A-11AF-4537-BB41-030A9091D36B";
/// The data object of a path pattern (mitcad#468).
pub const PATH_PATTERN_DATA: &str = "BE1FB171-D98A-4A4D-99C2-3738627CF79C";

/// The settings that were read; a setting the layout does not give is
/// `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PatternSettings {
    /// A circular pattern's `isSymmetric`.
    pub symmetric: Option<bool>,
    /// A rectangular pattern's symmetry in directions one and two.
    pub symmetric_one: Option<bool>,
    pub symmetric_two: Option<bool>,
    /// `patternComputeOption`.
    pub compute: Option<&'static str>,
    /// Whether the distance is the pattern's extent (else the spacing).
    pub extent: Option<bool>,
    /// The suppressed elements as the design's API numbers them.
    pub suppressed: Option<Vec<i64>>,
    /// Whether the pattern has a second direction.
    pub two_directions: Option<bool>,
    /// A mirror's `isCombine`.
    pub combine: Option<bool>,
    /// A rectangular pattern's stored element numbers (of its copies, the
    /// pairs') and suppressed element numbers, as stored
    /// ([`rectangular_suppressed`] reads them with the quantities).
    pub numbers: Option<(Vec<u64>, Vec<u32>)>,
}

fn compute_name(code: u32) -> Option<&'static str> {
    match code {
        0 => Some("OptimizedPatternCompute"),
        1 => Some("IdenticalPatternCompute"),
        2 => Some("AdjustPatternCompute"),
        _ => None,
    }
}

/// A reference found in a data object: where it starts and ends and its
/// class.
struct Located<'a> {
    at: usize,
    end: usize,
    class: &'a str,
}

fn located<'a>(seg: &'a Segment, d: &[u8]) -> Vec<Located<'a>> {
    seg.refs_in(d, 0, d.len())
        .into_iter()
        .map(|(at, r)| Located {
            at,
            end: r.end,
            class: seg.guid_of(r.id).unwrap_or(""),
        })
        .collect()
}

/// The data object of an item: its first reference after the root part,
/// when it is of class `class`.
fn data_object<'a>(seg: &'a Segment, item: &[u8], class: &str) -> Option<&'a [u8]> {
    let p = seg.root_part(item)?.end;
    let r = seg.ref_at(item, p)?;
    (seg.guid_of(r.id) == Some(class)).then(|| seg.data_of(r.id))
}

/// The tail `u32 compute | u32 kind | i32 -1` from `from`, the end of the
/// body records, with 4 or 8 bytes between them: `(position of the -1,
/// compute code)`. The oldest layout has no gap and no `-1`: then the
/// position is where the `-1` would be (the kind's start), so that the
/// byte after the tail is at 4 bytes from it, and the caller must check
/// what follows (`legacy`).
fn tail(d: &[u8], from: usize) -> Option<(usize, u32, bool)> {
    let found = [from + 12, from + 16]
        .into_iter()
        .find(|&m| d.get(m..m + 4) == Some(&[0xff; 4][..]));
    let (m, legacy) = match found {
        Some(m) => (m, false),
        None => (from + 4, true),
    };
    let start = if legacy { from } else { m - 8 };
    let compute = u32_at(d, start).filter(|&c| c <= 2)?;
    u32_at(d, start + 4).filter(|&k| k <= 2)?;
    Some((m, compute, legacy))
}

/// Skips `n` body records ([`BODY_RECORD`]) that follow at `from`: the
/// index of the next reference, and the position after the records.
fn body_records(d: &[u8], refs: &[Located], mut i: usize, from: usize) -> Option<(usize, usize)> {
    let n = u32_at(d, from).filter(|&n| n <= 64)? as usize;
    let mut p = from + 4;
    for _ in 0..n {
        let r = refs
            .get(i)
            .filter(|r| r.at == p && r.class == BODY_RECORD)?;
        p = r.end;
        i += 1;
    }
    Some((i, p))
}

/// What follows a pattern's tail ([`after_tail`]).
struct AfterTail {
    /// 0 spacing, 1 extent.
    byte: u8,
    /// The element numbers of the pairs, in the stored order.
    elements: Vec<u64>,
    /// The suppressed element numbers.
    suppressed: Vec<u32>,
}

/// After the tail's `-1` at `m`: a byte, `u32 m | m` pairs `u64 element
/// number, u64 id`, `u32 e | e` elements, the three references that end
/// the object's lists (the quantity's holder, the item, its input list)
/// and `u32 s | s` suppressed element numbers.
fn after_tail(d: &[u8], refs: &[Located], i: usize, m: usize) -> Option<AfterTail> {
    let byte = *d.get(m + 4)?;
    let pairs = u32_at(d, m + 5).filter(|&n| n <= 100_000)? as usize;
    let elements_at = |k: usize| u64_at(d, m + 9 + 16 * k);
    let numbered = (0..pairs).map(elements_at).collect::<Option<Vec<_>>>()?;
    let mut p = m + 9 + 16 * pairs;
    let elements = u32_at(d, p).filter(|&n| n <= 100_000)? as usize;
    p += 4;
    let mut i = i;
    for _ in 0..elements {
        let r = refs
            .get(i)
            .filter(|r| r.at == p && r.class == PATTERN_ELEMENT)?;
        p = r.end;
        i += 1;
    }
    let rest = refs.get(i..)?;
    if rest.len() != 3
        || rest[0].at != p
        || rest[0].class != INT_HOLDER
        || rest[2].class != BODY_INPUT
    {
        return None;
    }
    p = rest[2].end;
    let n = u32_at(d, p).filter(|&n| n <= 10_000)? as usize;
    if p + 4 + 4 * n != d.len() {
        return None;
    }
    let suppressed = (0..n)
        .map(|k| u32_at(d, p + 4 + 4 * k))
        .collect::<Option<_>>()?;
    Some(AfterTail {
        byte,
        elements: numbered,
        suppressed,
    })
}

/// A circular pattern's settings; `item` is the item's object.
pub(super) fn circular(seg: &Segment, item: &[u8]) -> PatternSettings {
    let mut out = PatternSettings::default();
    let Some(d) = data_object(seg, item, CIRCULAR_PATTERN_DATA) else {
        return out;
    };
    let Some(root) = seg.root_part(d).map(|r| r.end) else {
        return out;
    };
    let refs = located(seg, d);
    let Some(i) = refs.iter().position(|r| r.class == DIRECTION_INPUT) else {
        return out;
    };
    let Some((i, p)) = body_records(d, &refs, i + 1, refs[i].end) else {
        return out;
    };
    let Some((m, compute, legacy)) = tail(d, p) else {
        return out;
    };
    let rest = after_tail(d, &refs, i, m);
    if legacy && rest.is_none() {
        return out;
    }
    out.symmetric = d.get(root).copied().filter(|&b| b <= 1).map(|b| b == 1);
    out.compute = compute_name(compute);
    if let Some(rest) = rest {
        // The numbers count the original as 1; 0 names no element.
        out.suppressed = rest
            .suppressed
            .iter()
            .map(|&n| n.checked_sub(1).map(i64::from))
            .collect();
    }
    out
}

/// A rectangular pattern's settings; `item` is the item's object.
pub(super) fn rectangular(seg: &Segment, item: &[u8]) -> PatternSettings {
    let mut out = PatternSettings::default();
    let Some(d) = data_object(seg, item, RECTANGULAR_PATTERN_DATA) else {
        return out;
    };
    let refs = located(seg, d);
    // The two distances' holders, two flag bytes, the second quantity's
    // holder and the direction inputs.
    let Some(i) = refs.iter().position(|r| r.class == PARAMETER_HOLDER) else {
        return out;
    };
    let (Some(second), Some(quantity), Some(first)) =
        (refs.get(i + 1), refs.get(i + 2), refs.get(i + 3))
    else {
        return out;
    };
    let e = second.end;
    if second.class != PARAMETER_HOLDER
        || second.at != refs[i].end
        || quantity.at != e + 2
        || quantity.class != INT_HOLDER
        || first.class != DIRECTION_INPUT
    {
        return out;
    }
    let flag = |at: usize| d.get(at).copied().filter(|&b| b <= 1).map(|b| b == 1);
    let mut j = i + 4;
    let mut p = first.end;
    let two = refs
        .get(j)
        .is_some_and(|r| r.at == p && r.class == DIRECTION_INPUT);
    if two {
        p = refs[j].end;
        j += 1;
    } else if d.get(p) == Some(&0) {
        p += 1;
    } else {
        return out;
    }
    let Some((j, p)) = body_records(d, &refs, j, p) else {
        return out;
    };
    let Some((m, compute, _)) = tail(d, p) else {
        return out;
    };
    let Some(rest) = after_tail(d, &refs, j, m) else {
        return out;
    };
    if rest.byte > 1 {
        return out;
    }
    out.symmetric_one = flag(e);
    out.symmetric_two = flag(e + 1);
    out.compute = compute_name(compute);
    out.extent = Some(rest.byte == 1);
    out.two_directions = Some(two);
    if rest.suppressed.is_empty() {
        out.suppressed = Some(Vec::new());
    }
    out.numbers = Some((rest.elements, rest.suppressed));
    out
}

/// The number a rectangular pattern stores for its element at index `one`
/// along direction one and `two` along direction two (mitcad#2899): the
/// cells numbered diagonal by diagonal (`one + two` constant), each
/// diagonal from its cell at index 0 along direction one, the original 1:
/// `n = s (s + 1) / 2 + one + 1` with `s = one + two` (in a grid of 3 × 4,
/// as (one, two): 1 = (0, 0), 2 = (0, 1), 3 = (1, 0), 4 = (0, 2), …, 18 =
/// (2, 3)). Along a direction that is not symmetric the index is the
/// element's step from the original; along a symmetric one the indices
/// alternate ahead of the original and behind it ([`symmetric_index`]).
fn rectangular_number(one: u64, two: u64) -> u64 {
    let s = one + two;
    s * (s + 1) / 2 + one + 1
}

/// The model's index along a direction of `quantity` elements of the
/// file's index `index` along it (mitcad#4975). Not symmetric, the two are
/// the same. Symmetric, the file's indices alternate ahead of the original
/// (along its distance) and behind it: 0 the original, 1 one step ahead,
/// 2 one behind, 3 two ahead, … (an even count's extra element ahead: a
/// reported design's 12 × 11 pattern, both directions symmetric, whose 95
/// suppressed numbers leave exactly the 37 copies its body shows, and no
/// other order does; its 3 × 4 pattern's copies agree). The import turns
/// such a direction round (its distance negated, `rectangular_direction_by`
/// in the replay), so that the model's symmetric order (0, 1, …, a ahead,
/// then 1, 2, … behind, a = q − 1 − ⌊q / 2⌋) runs behind the file's
/// original first: the file's index 2k is the model's k, the file's 2k − 1
/// the model's a + k.
fn symmetric_index(index: u64, quantity: u64, symmetric: bool) -> u64 {
    if !symmetric || index == 0 {
        return index;
    }
    let ahead = quantity - 1 - quantity / 2;
    if index.is_multiple_of(2) {
        index / 2
    } else {
        ahead + index.div_ceil(2)
    }
}

/// A circular pattern's suppressed elements (`ids`, the stored numbers
/// less one, [`circular`]) in the model's order (mitcad#5014). Not
/// symmetric over a partial turn (`symmetric` false, also for a full
/// turn, where the model's elements run one way), they are the model's
/// indices as they are. Symmetric, the file numbers the elements
/// alternately on both sides of the original, the odd numbers turned
/// back against the total angle: 0 the original, 1 one step back, 2 one
/// step on, 3 two steps back, …, an even count's extra element turned
/// back. The model's symmetric elements are 0, 1, …, a on (a = q − 1 −
/// ⌊q / 2⌋), then 1, 2, … back, the extra element back too, so that
/// [`symmetric_index`] maps the one into the other with the angle as it
/// is. *(From the one-option variant of a symmetric pattern of 4 elements
/// over 90°: the bodies after it have the copies at −60°, −30° and +30°,
/// MitCad's places, and its element records, which a rectangular
/// pattern lists along each direction (a reported design's 3 × 4
/// pattern, both directions symmetric, and a one-direction variant),
/// carry the numbers 4, 2, 1 and 3 in that order: −60° is 3 (less one),
/// −30° 1, +30° 2. No design suppresses an element of a symmetric
/// circular pattern yet, mitcad#5054.)* None without the quantity or
/// where a number names no copy.
pub(super) fn circular_suppressed(
    ids: Vec<i64>,
    quantity: Option<u32>,
    symmetric: bool,
) -> Option<Vec<i64>> {
    if !symmetric {
        return Some(ids);
    }
    let q = u64::from(quantity?);
    ids.into_iter()
        .map(|id| {
            let k = u64::try_from(id).ok().filter(|&k| k > 0 && k < q)?;
            i64::try_from(symmetric_index(k, q, true)).ok()
        })
        .collect()
}

/// A rectangular pattern's suppressed elements in the model's numbering
/// (element = k1 + q1 · k2, the original 0), from the numbers its data
/// object stores ([`PatternSettings::numbers`]; mitcad#2899) and its
/// quantities: the stored element numbers (with the original's 1) must be
/// exactly those of a `one` × `two` grid ([`rectangular_number`]), else
/// none is read. A pattern of one direction (`two_directions` false) can
/// list the cells of its second direction's quantity too (the variants of
/// mitcad#186): it is checked against that quantity, then against one
/// row, and a suppressed cell off its row names no element of it. Along a
/// symmetric direction ([`PatternSettings::symmetric_one`] and `_two`) the
/// index is the model's as [`symmetric_index`] gives it.
pub(super) fn rectangular_suppressed(
    s: &PatternSettings,
    one: u32,
    two: u32,
    two_directions: bool,
) -> Option<Vec<i64>> {
    let (elements, suppressed) = s.numbers.as_ref()?;
    let (one, two) = (u64::from(one), u64::from(two));
    let rows: &[u64] = if two_directions { &[two] } else { &[two, 1] };
    let mut stored: Vec<u64> = elements.clone();
    stored.push(1);
    stored.sort_unstable();
    let grid = rows.iter().copied().filter(|&r| r > 0).find(|&rows| {
        let cells = one.checked_mul(rows).filter(|&c| c == stored.len() as u64);
        cells.is_some() && {
            let mut all: Vec<u64> = (0..rows)
                .flat_map(|b| (0..one).map(move |a| rectangular_number(a, b)))
                .collect();
            all.sort_unstable();
            all == stored
        }
    })?;
    let symmetric_one = s.symmetric_one.unwrap_or(false);
    let symmetric_two = two_directions && s.symmetric_two.unwrap_or(false);
    let mut out = Vec::new();
    for &n in suppressed {
        let k = u64::from(n).checked_sub(1)?;
        // The last diagonal d with d (d + 1) / 2 <= k.
        let mut diagonal = 0u64;
        while (diagonal + 1) * (diagonal + 2) / 2 <= k {
            diagonal += 1;
        }
        let a = k - diagonal * (diagonal + 1) / 2;
        let b = diagonal - a;
        if a >= one || b >= grid {
            return None;
        }
        if b > 0 && !two_directions {
            continue;
        }
        let a = symmetric_index(a, one, symmetric_one);
        let b = symmetric_index(b, grid, symmetric_two);
        let element = i64::try_from(a + one * b).ok()?;
        if element == 0 {
            return None;
        }
        out.push(element);
    }
    out.sort_unstable();
    out.dedup();
    Some(out)
}

/// A rectangular pattern's second direction as a unit vector where it
/// names no entity: the data object stores three `f64` after a `-1` marker
/// and before the two distances' parameter holders (24 bytes, the vector
/// of the API's `directionTwo`; the all-zero value of a pattern of one
/// direction gives none). `item` is the item's object.
pub(super) fn rectangular_direction_two(seg: &Segment, item: &[u8]) -> Option<[f64; 3]> {
    let d = data_object(seg, item, RECTANGULAR_PATTERN_DATA)?;
    let refs = located(seg, d);
    let at = refs.iter().find(|r| r.class == PARAMETER_HOLDER)?.at;
    let start = at.checked_sub(24)?;
    if d.get(start.checked_sub(4)?..start)? != [0xff; 4] {
        return None;
    }
    let v = f64s_at(d, start, 3)?;
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (v.iter().all(|x| x.is_finite()) && (len - 1.0).abs() < 1e-6)
        .then(|| [v[0] / len, v[1] / len, v[2] / len])
}

/// What a path pattern's data object gives: its path's list input (a
/// [`BODY_INPUT`] of entity and edge inputs, as a sweep's path), the
/// settings read and the three flag bytes before the path input.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PathPatternData {
    pub path: u64,
    pub settings: PatternSettings,
    /// `isFlipDirection`, `isOrientationAlongPath` and `isSymmetric`, in
    /// the order of the bytes (mitcad#673).
    pub flip: bool,
    pub along_path: bool,
    pub symmetric: bool,
    /// The patterned objects' centre (cm), where the original sits on the
    /// path: the path's point nearest to it.
    pub center: [f64; 3],
}

/// A path pattern's path and settings (mitcad#468, mitcad#673); `item` is
/// the item's object. The data object (class version 4) holds, after its
/// root part, `u8 | u32 | ref quantity holder | u32 | ref distance holder |
/// 5 bytes | f64[3] | u8 1 | u8 flip | u8 along path | u8 symmetric | ref
/// path input | f64 | ref distance holder | ref key point | 8 bytes | u32 n
/// | n body records | 8 bytes`, then the tail and what follows it as a
/// rectangular pattern's: the compute option, the object kind, a byte (0
/// spacing, 1 extent) and the suppressed element numbers. (The oldest tail,
/// [`tail`]'s legacy one, has neither the 8 bytes after the records nor
/// the `-1`, mitcad#2493.) Only an empty
/// suppressed list is read, as for a rectangular pattern.
///
/// *(From two path patterns: the reference model's, four copies of a body
/// along one straight sketch line by spacing, none of the flags set, and a
/// design's, 372 copies of two features along a closed chain of lines and
/// arcs by extent, turned along it. The `f64[3]` is the patterned objects'
/// centre in cm (the reference model's cube's), not a point of the path;
/// the 8 bytes before the body-record count and after the records are zero
/// in both, so the count is read after them (the reference model alone,
/// without records, did not tell the two gaps apart). The design sets the
/// middle flag byte and turns its copies along the path, which its history
/// state confirms; the first and the last byte are zero in both, and are
/// read as the flip and the symmetry in the order the settings are listed
/// elsewhere, which neither file confirms.)*
pub(super) fn path(seg: &Segment, item: &[u8]) -> Option<PathPatternData> {
    let d = data_object(seg, item, PATH_PATTERN_DATA)?;
    let refs = located(seg, d);
    let i = refs.iter().position(|r| r.class == BODY_INPUT)?;
    let flags = d.get(refs[i].at.checked_sub(4)?..refs[i].at)?;
    if i < 2
        || refs[i - 2].class != INT_HOLDER
        || refs[i - 1].class != PARAMETER_HOLDER
        || refs[i - 1].end + 33 != refs[i].at
        || flags[0] != 1
        || flags[1..].iter().any(|&b| b > 1)
    {
        return None;
    }
    let center = f64s_at(d, refs[i].at - 28, 3)?;
    if center.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let path = seg.ref_at(d, refs[i].at)?.id;
    let (holder, key) = (refs.get(i + 1)?, refs.get(i + 2)?);
    if holder.class != PARAMETER_HOLDER
        || holder.at != refs[i].end + 8
        || key.class != KEY_POINT
        || key.at != holder.end
    {
        return None;
    }
    // 8 bytes before the body records' count, 8 after the records, then
    // the tail's compute option, object kind and -1; or the oldest tail,
    // the compute option and the object kind right after the records
    // (mitcad#2493: a design saved by build 2.0.12670, whose path pattern
    // then reads to the end of its data object as the others do).
    let (j, p) = body_records(d, &refs, i + 3, key.end + 8)?;
    let (m, compute, _) = tail(d, p)?;
    let compute = compute_name(compute)?;
    let rest = after_tail(d, &refs, j, m)?;
    if rest.byte > 1 {
        return None;
    }
    let settings = PatternSettings {
        compute: Some(compute),
        extent: Some(rest.byte == 1),
        suppressed: rest.suppressed.is_empty().then(Vec::new),
        ..PatternSettings::default()
    };
    Some(PathPatternData {
        path,
        settings,
        flip: flags[1] == 1,
        along_path: flags[2] == 1,
        symmetric: flags[3] == 1,
        center: [center[0], center[1], center[2]],
    })
}

/// A mirror's compute option; `item` is the item's object.
pub(super) fn mirror(seg: &Segment, item: &[u8]) -> PatternSettings {
    let mut out = PatternSettings::default();
    let Some(d) = data_object(seg, item, MIRROR_DATA) else {
        return out;
    };
    let Some(root) = seg.root_part(d).map(|r| r.end) else {
        return out;
    };
    let Some(m) = (root..d.len().saturating_sub(3)).find(|&m| d[m..m + 4] == [0xff; 4]) else {
        return out;
    };
    if m >= root + 8
        && let (Some(compute), Some(_)) = (
            u32_at(d, m - 8).and_then(compute_name),
            u32_at(d, m - 4).filter(|&k| k <= 2),
        )
    {
        out.compute = Some(compute);
        // The byte after the root part, as a circular pattern's symmetry:
        // whether the bodies are joined with their images (always 0 for
        // a mirror of features).
        out.combine = d.get(root).copied().filter(|&b| b <= 1).map(|b| b == 1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Doc;
    use super::*;
    use std::collections::BTreeSet;

    const ROOT: &str = "98542EB9-A4F2-4137-A808-DBB5B3CD6159";
    const ITEM: &str = "11F1A5CE-2B57-4476-8480-6994621493C9";

    fn r(id: u64) -> Vec<u8> {
        let mut v = vec![1];
        v.extend(id.to_le_bytes());
        v.extend([0, 0]);
        v
    }

    fn u(v: u32) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }

    /// A design with one item of class `ITEM` whose data object (class
    /// `data`) has the body `data_body`; the objects 3 to 12 stand for
    /// what the data object refers to.
    fn doc(data: &str, data_body: &[u8]) -> Doc {
        let mut d = Doc::default();
        for (g, p, v) in [
            (ROOT, "", 0),
            (ITEM, ROOT, 0),
            (data, ROOT, 0),
            (PARAMETER_HOLDER, ROOT, 1),
            (DIRECTION_INPUT, ROOT, 1),
            (BODY_RECORD, ROOT, 1),
            (PATTERN_ELEMENT, ROOT, 1),
            (INT_HOLDER, ROOT, 1),
            (BODY_INPUT, ROOT, 1),
            (KEY_POINT, ROOT, 1),
        ] {
            d.class(g, p, v);
        }
        d.obj(1, ITEM, [&[0, 0][..], &r(2)].concat());
        d.obj(2, data, data_body.to_vec());
        for (id, class) in [
            (3, PARAMETER_HOLDER),
            (4, PARAMETER_HOLDER),
            (5, DIRECTION_INPUT),
            (6, DIRECTION_INPUT),
            (7, BODY_RECORD),
            (8, PATTERN_ELEMENT),
            (9, PATTERN_ELEMENT),
            (10, INT_HOLDER),
            (11, BODY_INPUT),
            (12, KEY_POINT),
        ] {
            d.obj(id, class, vec![0, 0]);
        }
        d
    }

    /// The tail and what follows it: `[gap] compute kind -1 byte | 1 pair
    /// | 2 elements | three references | suppressed numbers`.
    fn rest(gap: usize, compute: u32, kind: u32, byte: u8, suppressed: &[u32]) -> Vec<u8> {
        let mut v = vec![0; gap];
        v.extend([u(compute), u(kind), vec![0xff; 4], vec![byte]].concat());
        v.extend(
            [
                u(1),
                2u64.to_le_bytes().to_vec(),
                7u64.to_le_bytes().to_vec(),
            ]
            .concat(),
        );
        v.extend([u(2), r(8), r(9), r(10), r(1), r(11)].concat());
        v.extend(u(suppressed.len() as u32));
        for n in suppressed {
            v.extend(u(*n));
        }
        v
    }

    fn circular_body(
        flag: u8,
        bodies: u32,
        gap: usize,
        compute: u32,
        suppressed: &[u32],
    ) -> Vec<u8> {
        let mut v = vec![0, 0, flag];
        v.extend([r(3), r(5), u(bodies)].concat());
        for _ in 0..bodies {
            v.extend(r(7));
        }
        v.extend(rest(gap, compute, 1, 1, suppressed));
        v
    }

    fn settings(d: &Doc, read: fn(&Segment, &[u8]) -> PatternSettings) -> PatternSettings {
        let seg = d.segment();
        read(&seg, seg.data_of(1))
    }

    #[test]
    fn circular_pattern_settings() {
        // Symmetric, optimized, no body records, two elements suppressed.
        let d = doc(CIRCULAR_PATTERN_DATA, &circular_body(1, 0, 8, 0, &[3, 5]));
        let s = settings(&d, circular);
        assert_eq!(s.symmetric, Some(true));
        assert_eq!(s.compute, Some("OptimizedPatternCompute"));
        // The file counts the original as 1, the API as 0.
        assert_eq!(s.suppressed, Some(vec![2, 4]));

        // Not symmetric, identical, the shorter gap after one record.
        let d = doc(CIRCULAR_PATTERN_DATA, &circular_body(0, 1, 4, 1, &[]));
        let s = settings(&d, circular);
        assert_eq!(s.symmetric, Some(false));
        assert_eq!(s.compute, Some("IdenticalPatternCompute"));
        assert_eq!(s.suppressed, Some(vec![]));

        // The oldest layout: no gap and no -1.
        let mut body = vec![0, 0, 0];
        body.extend([r(3), r(5), u(0)].concat());
        body.extend([u(2), u(1), vec![1]].concat());
        body.extend(
            [
                u(1),
                2u64.to_le_bytes().to_vec(),
                7u64.to_le_bytes().to_vec(),
            ]
            .concat(),
        );
        body.extend([u(2), r(8), r(9), r(10), r(1), r(11), u(0)].concat());
        let s = settings(&doc(CIRCULAR_PATTERN_DATA, &body), circular);
        assert_eq!(s.compute, Some("AdjustPatternCompute"));
        assert_eq!(s.suppressed, Some(vec![]));
    }

    #[test]
    fn circular_pattern_with_unknown_layout_reads_nothing() {
        // An unknown compute code.
        let d = doc(CIRCULAR_PATTERN_DATA, &circular_body(1, 0, 8, 9, &[]));
        assert_eq!(settings(&d, circular), PatternSettings::default());
        // Bytes after the numbers.
        let mut body = circular_body(1, 0, 8, 2, &[]);
        body.push(0);
        let s = settings(&doc(CIRCULAR_PATTERN_DATA, &body), circular);
        assert_eq!(s.compute, Some("AdjustPatternCompute"));
        assert_eq!(s.suppressed, None);
        // A data object of another class.
        let d = doc(MIRROR_DATA, &circular_body(1, 0, 8, 2, &[]));
        assert_eq!(settings(&d, circular), PatternSettings::default());
    }

    fn rectangular_body(symmetric: [u8; 2], two: bool, extent: u8, suppressed: &[u32]) -> Vec<u8> {
        let mut v = vec![0, 0];
        v.extend([r(10), vec![0; 4], r(10), r(3), r(4)].concat());
        v.extend(symmetric);
        v.extend([r(10), r(5)].concat());
        if two {
            v.extend(r(6));
        } else {
            v.push(0);
        }
        v.extend(u(0));
        v.extend(rest(8, 2, 1, extent, suppressed));
        v
    }

    #[test]
    fn rectangular_pattern_settings() {
        let d = doc(
            RECTANGULAR_PATTERN_DATA,
            &rectangular_body([1, 0], false, 1, &[]),
        );
        let s = settings(&d, rectangular);
        assert_eq!(s.symmetric_one, Some(true));
        assert_eq!(s.symmetric_two, Some(false));
        assert_eq!(s.extent, Some(true));
        assert_eq!(s.two_directions, Some(false));
        assert_eq!(s.compute, Some("AdjustPatternCompute"));
        assert_eq!(s.suppressed, Some(vec![]));

        let d = doc(
            RECTANGULAR_PATTERN_DATA,
            &rectangular_body([0, 1], true, 0, &[4]),
        );
        let s = settings(&d, rectangular);
        assert_eq!(s.symmetric_two, Some(true));
        assert_eq!(s.extent, Some(false));
        assert_eq!(s.two_directions, Some(true));
        // The suppressed numbers need the quantities: the stored numbers
        // are kept for `rectangular_suppressed`.
        assert_eq!(s.suppressed, None);
        assert_eq!(s.numbers, Some((vec![2], vec![4])));
    }

    /// The stored numbers of a `one` × `two` grid's copies (the pairs'),
    /// in a stored order of their own.
    fn grid_numbers(one: u64, two: u64) -> Vec<u64> {
        let mut out: Vec<u64> = (0..two)
            .flat_map(|b| (0..one).map(move |a| rectangular_number(a, b)))
            .filter(|&n| n != 1)
            .collect();
        out.reverse();
        out
    }

    #[test]
    fn rectangular_pattern_suppressed_elements_by_their_diagonal_numbers() {
        // A reported design's 3 × 4 pattern (mitcad#2899) stores these
        // numbers for its copies: the diagonal numbering, and no other.
        let mut stored = grid_numbers(3, 4);
        stored.sort_unstable();
        assert_eq!(stored, [2, 3, 4, 5, 6, 7, 8, 9, 12, 13, 18]);
        let with = |elements: Vec<u64>, suppressed: Vec<u32>| PatternSettings {
            numbers: Some((elements, suppressed)),
            ..PatternSettings::default()
        };
        // None suppressed.
        let s = with(grid_numbers(3, 4), vec![]);
        assert_eq!(rectangular_suppressed(&s, 3, 4, true), Some(vec![]));
        // 3 is (1, 0), element 1; 2 is (0, 1), element 3; 18 is (2, 3),
        // element 2 + 3 · 3 = 11.
        let s = with(grid_numbers(3, 4), vec![18, 3, 2]);
        assert_eq!(rectangular_suppressed(&s, 3, 4, true), Some(vec![1, 3, 11]));
        // The quantities the other way round do not give the stored
        // numbers: nothing is read.
        assert_eq!(rectangular_suppressed(&s, 4, 3, true), None);
        // A number off the grid, or the original's, is not read.
        assert_eq!(
            rectangular_suppressed(&with(grid_numbers(3, 4), vec![10]), 3, 4, true),
            None
        );
        assert_eq!(
            rectangular_suppressed(&with(grid_numbers(3, 4), vec![1]), 3, 4, true),
            None
        );
        // A 12 × 11 grid: its numbers reach 243, beyond the 132 cells;
        // the numbers 14, 21 and 23 are (3, 1), (5, 0) and (1, 5), elements
        // 15, 5 and 61, and 222 is (11, 9), element 119 (neither direction
        // symmetric).
        let s = with(grid_numbers(12, 11), vec![14, 21, 23, 222]);
        assert_eq!(grid_numbers(12, 11).iter().max(), Some(&243));
        assert_eq!(
            rectangular_suppressed(&s, 12, 11, true),
            Some(vec![5, 15, 61, 119])
        );
        // One direction that lists the second direction's two rows: a
        // suppressed cell of the second row names no element of it.
        let s = with(grid_numbers(4, 2), vec![3, 2]);
        assert_eq!(rectangular_suppressed(&s, 4, 2, false), Some(vec![1]));
        // One direction of one row.
        let s = with(grid_numbers(4, 1), vec![6]);
        assert_eq!(rectangular_suppressed(&s, 4, 3, false), Some(vec![2]));
        // Nothing stored: nothing read.
        assert_eq!(
            rectangular_suppressed(&PatternSettings::default(), 3, 4, true),
            None
        );
    }

    /// The model's steps from the original along a symmetric direction of
    /// `q` elements turned round, as the import builds it (mitcad#4975):
    /// the model's order 0, 1, …, a, −1, …, −⌊q / 2⌋ (a = q − 1 − ⌊q / 2⌋),
    /// negated.
    fn turned_round(q: u64) -> Vec<i64> {
        let q = i64::try_from(q).unwrap();
        let ahead = q - 1 - q / 2;
        (0..=ahead)
            .chain((1..=q / 2).map(|i| -i))
            .map(|p| -p)
            .collect()
    }

    #[test]
    fn rectangular_pattern_suppressed_elements_along_symmetric_directions() {
        // The file's indices alternate ahead and behind: 0, +1, −1, +2, …;
        // the model's index of each, with the direction turned round.
        assert_eq!(
            (0..4)
                .map(|k| symmetric_index(k, 4, true))
                .collect::<Vec<_>>(),
            [0, 2, 1, 3]
        );
        assert_eq!(
            (0..5)
                .map(|k| symmetric_index(k, 5, true))
                .collect::<Vec<_>>(),
            [0, 3, 1, 4, 2]
        );
        assert_eq!(symmetric_index(3, 4, false), 3);
        for q in 1..=13u64 {
            let steps = turned_round(q);
            for k in 0..q {
                // Index k lies ahead at ⌈k / 2⌉ steps when odd, behind at
                // k / 2 when even.
                let file = if k % 2 == 1 {
                    i64::try_from(k.div_ceil(2)).unwrap()
                } else {
                    -i64::try_from(k / 2).unwrap()
                };
                let m = usize::try_from(symmetric_index(k, q, true)).unwrap();
                assert_eq!(steps[m], file, "q {q} index {k}");
            }
        }

        // A reported design's 12 × 11 pattern of hexagonal holes, both
        // directions symmetric (mitcad#4975): its 95 suppressed numbers
        // leave the 37 copies its body after the pattern shows, at these
        // steps along directions one and two.
        let stored: Vec<u32> = vec![
            14, 21, 23, 25, 26, 28, 29, 34, 35, 36, 37, 38, 39, 41, 42, 43, 44, 45, 46, 47, 48, 54,
            55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 68, 69, 70, 71, 74, 75, 76, 77, 78, 81,
            82, 83, 84, 85, 86, 87, 88, 89, 90, 95, 96, 97, 98, 99, 100, 101, 102, 103, 110, 111,
            112, 113, 114, 115, 116, 117, 126, 127, 128, 129, 131, 132, 143, 144, 145, 146, 147,
            148, 162, 163, 164, 165, 180, 181, 182, 183, 200, 201, 202, 221, 222,
        ];
        let shown: BTreeSet<(i64, i64)> = [
            (-3, 2),
            (-3, 3),
            (-2, 0),
            (-2, 1),
            (-2, 2),
            (-2, 3),
            (-1, -2),
            (-1, -1),
            (-1, 0),
            (-1, 1),
            (-1, 2),
            (-1, 3),
            (0, -3),
            (0, -2),
            (0, -1),
            (0, 0),
            (0, 1),
            (0, 2),
            (0, 3),
            (1, -3),
            (1, -2),
            (1, -1),
            (1, 0),
            (1, 1),
            (1, 2),
            (2, -3),
            (2, -2),
            (2, -1),
            (2, 0),
            (2, 3),
            (3, -3),
            (3, -2),
            (3, 1),
            (4, -5),
            (4, -1),
            (5, -3),
            (6, -5),
        ]
        .into_iter()
        .collect();
        let s = PatternSettings {
            symmetric_one: Some(true),
            symmetric_two: Some(true),
            numbers: Some((grid_numbers(12, 11), stored.clone())),
            ..PatternSettings::default()
        };
        let suppressed = rectangular_suppressed(&s, 12, 11, true).unwrap();
        assert_eq!(suppressed.len(), 95);
        let (one, two) = (turned_round(12), turned_round(11));
        let kept_of = |suppressed: &[i64]| -> BTreeSet<(i64, i64)> {
            (0..132usize)
                .filter(|&e| !suppressed.contains(&i64::try_from(e).unwrap()))
                .map(|e| (one[e % 12], two[e / 12]))
                .collect()
        };
        assert_eq!(kept_of(&suppressed), shown);
        // Read as if neither direction were symmetric, the same numbers
        // leave other copies (the replay's before mitcad#4975).
        let plain = PatternSettings {
            numbers: Some((grid_numbers(12, 11), stored)),
            ..PatternSettings::default()
        };
        let other = rectangular_suppressed(&plain, 12, 11, true).unwrap();
        assert_ne!(kept_of(&other), shown);
        // A row of 4 along a symmetric direction one (a pattern of one
        // direction) numbers its cells 1, 3, 6 and 10: the indices 1, 2
        // and 3, the model's 2, 1 and 3.
        let s = PatternSettings {
            symmetric_one: Some(true),
            numbers: Some((grid_numbers(4, 1), vec![3, 6, 10])),
            ..PatternSettings::default()
        };
        assert_eq!(rectangular_suppressed(&s, 4, 1, false), Some(vec![1, 2, 3]));
        let s = PatternSettings {
            symmetric_one: Some(true),
            numbers: Some((grid_numbers(4, 1), vec![6])),
            ..PatternSettings::default()
        };
        assert_eq!(rectangular_suppressed(&s, 4, 1, false), Some(vec![1]));
    }

    /// The model's steps (in the total angle's spacing) of a symmetric
    /// circular pattern of `q` elements over a partial turn, as the model
    /// places them: 0, 1, …, a, then −1, …, −⌊q / 2⌋ (a = q − 1 − ⌊q / 2⌋).
    fn model_turns(q: u64) -> Vec<i64> {
        let q = i64::try_from(q).unwrap();
        let ahead = q - 1 - q / 2;
        (0..=ahead).chain((1..=q / 2).map(|i| -i)).collect()
    }

    #[test]
    fn circular_pattern_suppressed_elements_over_a_symmetric_turn() {
        // The one-option variant (mitcad#5014): 4 elements over 90°,
        // symmetric, its copies at −60°, −30° and +30° (steps −2, −1 and
        // +1 of 30°); its element records, listed along the turn, carry
        // the numbers 4, 2, 1 and 3: the ids (numbers less one) 3, 1, 0, 2
        // at steps −2, −1, 0, +1.
        let steps = model_turns(4);
        assert_eq!(steps, [0, 1, -1, -2]);
        for (id, step) in [(3, -2), (1, -1), (2, 1)] {
            let model = circular_suppressed(vec![id], Some(4), true).unwrap()[0];
            assert_eq!(steps[usize::try_from(model).unwrap()], step, "id {id}");
        }
        assert_eq!(
            circular_suppressed(vec![3, 1, 2], Some(4), true),
            Some(vec![3, 2, 1])
        );
        // Every count: the file's id k lies ⌈k / 2⌉ steps back when odd,
        // k / 2 on when even, the model's element of the same step.
        for q in 2..=13u64 {
            let steps = model_turns(q);
            for k in 1..q {
                let file = if k % 2 == 1 {
                    -i64::try_from(k.div_ceil(2)).unwrap()
                } else {
                    i64::try_from(k / 2).unwrap()
                };
                let id = i64::try_from(k).unwrap();
                let m = circular_suppressed(vec![id], Some(u32::try_from(q).unwrap()), true)
                    .unwrap()[0];
                assert_eq!(steps[usize::try_from(m).unwrap()], file, "q {q} id {k}");
            }
        }
        // Three elements, ids 1 and 2: the model's 2 (back) and 1 (on).
        assert_eq!(
            circular_suppressed(vec![1, 2], Some(3), true),
            Some(vec![2, 1])
        );
        // Not symmetric (or a full turn): the ids as they are.
        assert_eq!(
            circular_suppressed(vec![3, 1], Some(6), false),
            Some(vec![3, 1])
        );
        assert_eq!(circular_suppressed(vec![5], None, false), Some(vec![5]));
        // Symmetric: without the quantity, or a number that names the
        // original or no copy, nothing is read.
        assert_eq!(circular_suppressed(vec![1], None, true), None);
        assert_eq!(circular_suppressed(vec![0], Some(4), true), None);
        assert_eq!(circular_suppressed(vec![4], Some(4), true), None);
        assert_eq!(circular_suppressed(vec![-1], Some(4), true), None);
        assert_eq!(
            circular_suppressed(Vec::new(), Some(4), true),
            Some(Vec::new())
        );
    }

    #[test]
    fn rectangular_pattern_second_direction() {
        let body = |v: [f64; 3]| {
            let mut b = vec![0, 0];
            b.extend([0xff; 4]);
            for x in v {
                b.extend(x.to_le_bytes());
            }
            b.extend([r(3), r(4)].concat());
            b
        };
        let read = |v: [f64; 3]| {
            let d = doc(RECTANGULAR_PATTERN_DATA, &body(v));
            let seg = d.segment();
            rectangular_direction_two(&seg, seg.data_of(1))
        };
        // A unit vector: the second direction (a vector that is not a unit
        // one is normalised only within the tolerance).
        assert_eq!(read([0.0, -1.0, 0.0]), Some([0.0, -1.0, 0.0]));
        assert_eq!(read([0.0, 0.0, 1.0]), Some([0.0, 0.0, 1.0]));
        // A pattern of one direction stores zeros: none.
        assert_eq!(read([0.0, 0.0, 0.0]), None);
        assert_eq!(read([0.0, 3.0, 0.0]), None);
        // Without the marker before the vector: none.
        let mut b = body([1.0, 0.0, 0.0]);
        b[2] = 0;
        let d = doc(RECTANGULAR_PATTERN_DATA, &b);
        let seg = d.segment();
        assert_eq!(rectangular_direction_two(&seg, seg.data_of(1)), None);
    }

    #[test]
    fn mirror_compute_option() {
        for joined in [0, 1] {
            let mut body = vec![0, 0, joined, 0];
            body.extend([r(3), r(5)].concat());
            body.extend([vec![0; 8], u(1), u(2), vec![0xff; 4], vec![1, 1]].concat());
            let s = settings(&doc(MIRROR_DATA, &body), mirror);
            assert_eq!(s.compute, Some("IdenticalPatternCompute"));
            assert_eq!(s.combine, Some(joined == 1));
            let s = settings(&doc(CIRCULAR_PATTERN_DATA, &body), mirror);
            assert_eq!(s, PatternSettings::default());
        }
    }

    /// A path pattern's data object (mitcad#468, mitcad#673): the objects'
    /// centre, the four bytes before the path input (1 and the flip,
    /// orientation and symmetry flags), `bodies` body records between their
    /// two 8-byte gaps, the tail's compute code and byte, and the suppressed
    /// numbers.
    fn path_body(
        flags: [u8; 4],
        bodies: u32,
        compute: u32,
        byte: u8,
        suppressed: &[u32],
    ) -> Vec<u8> {
        let mut v = vec![0, 0, 1];
        v.extend([u(2), r(10), u(0), r(3), vec![0; 5]].concat());
        for x in [0.65f64, 0.095, 6.09] {
            v.extend(x.to_le_bytes());
        }
        v.extend(
            [
                flags.to_vec(),
                r(11),
                1.5f64.to_le_bytes().to_vec(),
                r(3),
                r(12),
                vec![0; 8],
            ]
            .concat(),
        );
        v.extend(u(bodies));
        for _ in 0..bodies {
            v.extend(r(7));
        }
        v.extend(rest(8, compute, 2, byte, suppressed));
        v
    }

    fn read_path(body: &[u8]) -> Option<PathPatternData> {
        let d = doc(PATH_PATTERN_DATA, body);
        let seg = d.segment();
        path(&seg, seg.data_of(1))
    }

    #[test]
    fn path_pattern_data() {
        // The reference model's: no body records, no flags.
        let p = read_path(&path_body([1, 0, 0, 0], 0, 2, 0, &[])).expect("the layout");
        assert_eq!(p.path, 11);
        assert_eq!(p.settings.compute, Some("AdjustPatternCompute"));
        assert_eq!(p.settings.extent, Some(false));
        assert_eq!(p.settings.suppressed, Some(vec![]));
        assert!(!p.flip && !p.along_path && !p.symmetric);
        assert_eq!(p.center, [0.65, 0.095, 6.09]);

        // Body records, the identical option, an extent.
        let p = read_path(&path_body([1, 0, 0, 0], 2, 1, 1, &[])).expect("the layout");
        assert_eq!(p.settings.compute, Some("IdenticalPatternCompute"));
        assert_eq!(p.settings.extent, Some(true));

        // Suppressed numbers are not read (their numbering is not known).
        let p = read_path(&path_body([1, 0, 0, 0], 0, 2, 0, &[3])).expect("the layout");
        assert_eq!(p.settings.suppressed, None);

        // Another value before the flags or a flag byte that is no flag, an
        // unknown distance type byte, a gap of another size or another data
        // object: nothing.
        assert_eq!(read_path(&path_body([2, 0, 0, 0], 0, 2, 0, &[])), None);
        assert_eq!(read_path(&path_body([1, 0, 2, 0], 0, 2, 0, &[])), None);
        assert_eq!(read_path(&path_body([1, 0, 0, 0], 0, 2, 2, &[])), None);
        let mut body = path_body([1, 0, 0, 0], 0, 2, 0, &[]);
        body.remove(120);
        assert_eq!(read_path(&body), None);
        let d = doc(
            CIRCULAR_PATTERN_DATA,
            &path_body([1, 0, 0, 0], 0, 2, 0, &[]),
        );
        let seg = d.segment();
        assert_eq!(path(&seg, seg.data_of(1)), None);
    }

    #[test]
    fn path_pattern_body_records_after_their_gap() {
        // mitcad#673: a design's pattern of features along a closed chain,
        // one body record, identical, by extent. The count lies 8 bytes after
        // the key point (zeros there, as in the reference model, whose lack
        // of records hid the gap): read at the key point's end, it is 0 and
        // the record is taken for the gap before the tail.
        let body = path_body([1, 0, 1, 0], 1, 1, 1, &[]);
        let p = read_path(&body).expect("the layout");
        assert_eq!(p.settings.compute, Some("IdenticalPatternCompute"));
        assert_eq!(p.settings.extent, Some(true));
        assert_eq!(p.settings.suppressed, Some(vec![]));
        // The middle flag: the copies turn along the path.
        assert!(p.along_path);
        assert!(!p.flip && !p.symmetric);
        // The body records directly after the key point (the old reading)
        // do not parse.
        let mut old = body.clone();
        let key_end = 107;
        old.drain(key_end..key_end + 8);
        old.splice(key_end + 15..key_end + 15, [0; 8]);
        assert_eq!(read_path(&old), None);
        // The flip and the symmetry bytes.
        let p = read_path(&path_body([1, 1, 0, 1], 0, 2, 0, &[])).expect("the layout");
        assert!(p.flip && !p.along_path && p.symmetric);
    }

    #[test]
    fn path_pattern_with_the_oldest_tail() {
        // mitcad#2493: a design saved by an older build keeps the oldest
        // tail after the body records, without the 8 bytes and the -1 (as
        // a circular pattern's oldest layout); the rest reads as before.
        let body = path_body([1, 0, 0, 0], 1, 2, 1, &[]);
        // The key point's end, the gap, the count and one record.
        let records_end = 107 + 8 + 4 + 11;
        let mut oldest = body.clone();
        oldest.drain(records_end + 16..records_end + 20);
        oldest.drain(records_end..records_end + 8);
        let p = read_path(&oldest).expect("the oldest tail");
        assert_eq!(p.path, 11);
        assert_eq!(p.settings.compute, Some("AdjustPatternCompute"));
        assert_eq!(p.settings.extent, Some(true));
        assert_eq!(p.settings.suppressed, Some(vec![]));
        // The gap without the -1: nothing.
        let mut no_marker = body;
        no_marker.drain(records_end + 16..records_end + 20);
        assert_eq!(read_path(&no_marker), None);
    }

    #[test]
    fn compute_codes() {
        assert_eq!(compute_name(0), Some("OptimizedPatternCompute"));
        assert_eq!(compute_name(1), Some("IdenticalPatternCompute"));
        assert_eq!(compute_name(2), Some("AdjustPatternCompute"));
        assert_eq!(compute_name(3), None);
    }
}
