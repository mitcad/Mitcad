// SPDX-License-Identifier: MIT
//! An edge recipe's program (mitcad#4386; the grammar as the cadmpeg format
//! description gives it, CC BY 4.0, attributed to the cadmpeg project).
//!
//! The words after an edge recipe's type string (`edge_recipe_data`) are a
//! program of little-endian `i32` words. [`crate::edge_tail`] reads the
//! faces round the edge's ends from the usual form of it; this module reads
//! the program's side clauses and their **topology entries**, which the
//! fallback proofs of [`crate::recipe_proofs`] work on where the program
//! does not decode as the standard structured tail:
//!
//! ```text
//! prelude: -1 -1 2 0 t 1 t               (sentinel)
//!        | 0 t n 1 t 2 t … n t           (counted, n > 0)
//! c t | c × side, each side followed by one tag (the last: the end)
//! side:  h v t | (h - 1) × (s t) | prefix | n | n × entry
//! prefix: 0                              (compact)
//!       | field+, field = x1 … xk f 0 0 -1   (k > 0, x ≥ 0, f -1 or 0)
//! entry: selector, count, [v e v], [v e v]   (eight words)
//! ```
//!
//! Each tag `t` is -1, 0 or 1. A program is **standard** when exactly one
//! division of its words into these parts exists. Two other forms keep
//! their entries: the alternate tail of a surface patch's edge (root 2,
//! two clauses of six `-1`-delimited fields, entries, `-1`, an optional
//! final 0), and any other program, whose counted blocks of well-formed
//! entries are read in order as its clauses ([`Form::Scanned`]).

/// A topology triplet `[v, e, v]`: `v` a one-based vertex of the loop of
/// the entry's face, `e` the edge before the vertex (`v - 1`) or after it
/// (`v`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triplet(pub [i32; 3]);

impl Triplet {
    /// The zero-based ordinal of the edge it names in a loop of `count`
    /// edges: `(v + count - 2) mod count` for the edge before the vertex,
    /// `v - 1` for the one after. `None` for another middle word, a vertex
    /// out of the loop, or a triplet whose two vertex words differ.
    pub fn edge(&self, count: usize) -> Option<usize> {
        let [v, e, w] = self.0;
        if v != w || count == 0 {
            return None;
        }
        let v = usize::try_from(v)
            .ok()
            .filter(|&v| (1..=count).contains(&v))?;
        if i64::from(e) == v as i64 - 1 {
            Some((v + count - 2) % count)
        } else if i64::from(e) == v as i64 {
            Some(v - 1)
        } else {
            None
        }
    }
}

/// A topology entry of a side clause: its selector (entries of equal
/// selectors in different clauses belong together), the count of edges of
/// the loop it names, and two triplets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub selector: i32,
    pub count: i32,
    pub triplets: [Triplet; 2],
}

impl Entry {
    fn from_words(w: &[i32]) -> Entry {
        Entry {
            selector: w[0],
            count: w[1],
            triplets: [Triplet([w[2], w[3], w[4]]), Triplet([w[5], w[6], w[7]])],
        }
    }

    /// The loop's edge count, when positive.
    pub fn loop_edges(&self) -> Option<usize> {
        usize::try_from(self.count).ok().filter(|&c| c > 0)
    }

    /// The edge ordinals the two triplets name ([`Triplet::edge`]).
    pub fn edges(&self) -> [Option<usize>; 2] {
        let count = self.loop_edges().unwrap_or(0);
        [self.triplets[0].edge(count), self.triplets[1].edge(count)]
    }

    /// The ordinal both triplets name, when they name the same edge.
    pub fn common_edge(&self) -> Option<usize> {
        match self.edges() {
            [Some(a), Some(b)] if a == b => Some(a),
            _ => None,
        }
    }

    /// A nonnegative selector, a positive count, and both triplets of the
    /// form `[v, e, v]` with `v` in the loop (what a block of entries must
    /// be to be read out of a program that is not standard).
    fn well_formed(&self) -> bool {
        let Some(count) = self.loop_edges() else {
            return false;
        };
        self.selector >= 0
            && self.triplets.iter().all(|t| {
                let [v, _, w] = t.0;
                v == w && usize::try_from(v).is_ok_and(|v| (1..=count).contains(&v))
            })
    }
}

/// A side clause: its header value and scalars (empty where the form has
/// none) and its topology entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Side {
    pub header: Vec<i32>,
    pub entries: Vec<Entry>,
}

/// How a program was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// The standard structured tail, divided one way only.
    Standard,
    /// A surface patch edge's alternate tail.
    SurfacePatch,
    /// Neither: the counted blocks of well-formed entries, in order.
    Scanned,
}

/// A decoded program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub form: Form,
    pub sides: Vec<Side>,
}

/// The program's words (`None` unless the bytes are whole words).
pub fn words(bytes: &[u8]) -> Option<Vec<i32>> {
    let (chunks, rest) = bytes.as_chunks::<4>();
    rest.is_empty()
        .then(|| chunks.iter().map(|c| i32::from_le_bytes(*c)).collect())
}

/// Reads a program: standard, else a surface patch's tail, else its
/// blocks of entries. `None` when none of them reads.
pub fn decode(w: &[i32]) -> Option<Program> {
    standard(w)
        .or_else(|| surface_patch(w))
        .or_else(|| scanned(w))
}

/// At most this many side clauses are tried (the programs have one or
/// two).
const MAX_SIDES: i32 = 64;

fn is_tag(t: i32) -> bool {
    matches!(t, -1..=1)
}

/// Where the prelude ends, either form.
fn prelude(w: &[i32]) -> Option<usize> {
    match w {
        [-1, -1, 2, 0, t0, 1, t1, ..] if is_tag(*t0) && is_tag(*t1) => Some(7),
        [0, t0, n, ..] if is_tag(*t0) && *n > 0 => {
            let n = usize::try_from(*n).ok()?;
            let end = 3usize.checked_add(n.checked_mul(2)?)?;
            if end > w.len() {
                return None;
            }
            (1..=n)
                .all(|i| usize::try_from(w[1 + 2 * i]) == Ok(i) && is_tag(w[2 + 2 * i]))
                .then_some(end)
        }
        _ => None,
    }
}

/// Where one extended field starting at `p` can end (`x1 … xk f 0 0 -1`).
fn field_ends(w: &[i32], p: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut q = p;
    while w.get(q).is_some_and(|&x| x >= 0) {
        q += 1;
        if let Some([f, 0, 0, -1]) = w.get(q..q + 4)
            && matches!(f, -1 | 0)
        {
            out.push(q + 4);
        }
    }
    out
}

/// Where a side's field-program prefix starting at `p` can end.
fn prefix_ends(w: &[i32], p: usize) -> Vec<usize> {
    let mut out = Vec::new();
    if w.get(p) == Some(&0) {
        out.push(p + 1);
    }
    // One or more fields: every position reached after a field.
    let mut frontier = vec![p];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(at) = frontier.pop() {
        for end in field_ends(w, at) {
            if seen.insert(end) {
                out.push(end);
                frontier.push(end);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Every reading of one standard side starting at `p`: where it ends
/// (after its tag) and the side.
fn side_readings(w: &[i32], p: usize) -> Vec<(usize, Side)> {
    let mut out = Vec::new();
    let (Some(&h), Some(&value), Some(&tag)) = (w.get(p), w.get(p + 1), w.get(p + 2)) else {
        return out;
    };
    if h <= 0 || !is_tag(tag) {
        return out;
    }
    let mut header = vec![value];
    let mut q = p + 3;
    for _ in 1..h {
        match (w.get(q), w.get(q + 1)) {
            (Some(&s), Some(&t)) if is_tag(t) => header.push(s),
            _ => return out,
        }
        q += 2;
    }
    for e in prefix_ends(w, q) {
        let Some(n) = w.get(e).and_then(|&n| usize::try_from(n).ok()) else {
            continue;
        };
        let Some(end) = n.checked_mul(8).and_then(|k| k.checked_add(e + 1)) else {
            continue;
        };
        if !w.get(end).is_some_and(|&t| is_tag(t)) {
            continue;
        }
        let entries = w[e + 1..end].chunks(8).map(Entry::from_words).collect();
        out.push((
            end + 1,
            Side {
                header: header.clone(),
                entries,
            },
        ));
    }
    out
}

/// The standard structured tail, when exactly one division of the words
/// reads as it.
pub fn standard(w: &[i32]) -> Option<Program> {
    let start = prelude(w)?;
    let (&c, &tag) = (w.get(start)?, w.get(start + 1)?);
    if c <= 0 || c > MAX_SIDES || !is_tag(tag) {
        return None;
    }
    let sides = c as usize;
    // How many divisions finish from (position, sides left): 0, 1 or 2
    // (two or more).
    let mut memo: std::collections::HashMap<(usize, usize), u8> = Default::default();
    fn ways(
        w: &[i32],
        p: usize,
        left: usize,
        memo: &mut std::collections::HashMap<(usize, usize), u8>,
    ) -> u8 {
        if left == 0 {
            return u8::from(p == w.len());
        }
        if let Some(&n) = memo.get(&(p, left)) {
            return n;
        }
        let mut n = 0u8;
        for (end, _) in side_readings(w, p) {
            n = (n + ways(w, end, left - 1, memo)).min(2);
            if n == 2 {
                break;
            }
        }
        memo.insert((p, left), n);
        n
    }
    if ways(w, start + 2, sides, &mut memo) != 1 {
        return None;
    }
    // The one division, side by side.
    let mut out = Vec::new();
    let mut p = start + 2;
    for left in (1..=sides).rev() {
        let (end, side) = side_readings(w, p)
            .into_iter()
            .find(|(end, _)| ways(w, *end, left - 1, &mut memo) == 1)?;
        out.push(side);
        p = end;
    }
    Some(Program {
        form: Form::Standard,
        sides: out,
    })
}

/// A surface patch edge's alternate tail: after the sentinel prelude, root
/// 2 and two clauses, each six `-1`-delimited runs of nonnegative words,
/// an entry count, its entries and `-1`; an optional final 0.
pub fn surface_patch(w: &[i32]) -> Option<Program> {
    if !matches!(w, [-1, -1, 2, 0, _, 1, _, 2, ..]) || prelude(w) != Some(7) {
        return None;
    }
    let mut p = 8;
    let mut sides = Vec::new();
    for _ in 0..2 {
        let mut header = Vec::new();
        for _ in 0..6 {
            let run = w.get(p..)?.iter().take_while(|&&x| x >= 0).count();
            if run == 0 || w.get(p + run) != Some(&-1) {
                return None;
            }
            header.extend_from_slice(&w[p..p + run]);
            p += run + 1;
        }
        let n = usize::try_from(*w.get(p)?).ok()?;
        let end = p + 1 + n.checked_mul(8)?;
        if w.get(end) != Some(&-1) {
            return None;
        }
        let entries = w[p + 1..end].chunks(8).map(Entry::from_words).collect();
        sides.push(Side { header, entries });
        p = end + 1;
    }
    (p == w.len() || (p + 1 == w.len() && w[p] == 0)).then_some(Program {
        form: Form::SurfacePatch,
        sides,
    })
}

/// A program neither standard nor a surface patch's: after its prelude
/// (when one reads), each block `n | n × entry | tag` whose entries are
/// well formed with strictly increasing selectors is a clause, in order.
/// `None` without one.
pub fn scanned(w: &[i32]) -> Option<Program> {
    let mut p = prelude(w).unwrap_or(0);
    let mut sides = Vec::new();
    while p < w.len() {
        let block = usize::try_from(w[p]).ok().filter(|&n| n > 0).and_then(|n| {
            let end = p.checked_add(1)?.checked_add(n.checked_mul(8)?)?;
            let tag = *w.get(end)?;
            if !is_tag(tag) {
                return None;
            }
            let entries: Vec<Entry> = w[p + 1..end].chunks(8).map(Entry::from_words).collect();
            let ordered = entries.windows(2).all(|e| e[0].selector < e[1].selector);
            (ordered && entries.iter().all(Entry::well_formed)).then_some((end + 1, entries))
        });
        match block {
            Some((next, entries)) => {
                sides.push(Side {
                    header: Vec::new(),
                    entries,
                });
                p = next;
            }
            None => p += 1,
        }
    }
    (!sides.is_empty()).then_some(Program {
        form: Form::Scanned,
        sides,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triplets_name_the_edge_before_or_after_their_vertex() {
        // A loop of four edges: vertex 1 sits between edges 3 and 0.
        assert_eq!(Triplet([1, 0, 1]).edge(4), Some(3));
        assert_eq!(Triplet([1, 1, 1]).edge(4), Some(0));
        assert_eq!(Triplet([3, 2, 3]).edge(4), Some(1));
        assert_eq!(Triplet([3, 3, 3]).edge(4), Some(2));
        // Another middle word, a vertex out of the loop, two vertices.
        assert_eq!(Triplet([3, 7, 3]).edge(4), None);
        assert_eq!(Triplet([5, 5, 5]).edge(4), None);
        assert_eq!(Triplet([0, 0, 0]).edge(4), None);
        assert_eq!(Triplet([2, 2, 3]).edge(4), None);
        // A loop of one edge.
        assert_eq!(Triplet([1, 0, 1]).edge(1), Some(0));
        let e = Entry::from_words(&[0, 4, 2, 2, 2, 3, 2, 3]);
        assert_eq!(e.edges(), [Some(1), Some(1)]);
        assert_eq!(e.common_edge(), Some(1));
        let e = Entry::from_words(&[0, 4, 2, 2, 2, 3, 3, 3]);
        assert_eq!(e.common_edge(), None);
    }

    /// The usual tail (the one `edge_tail` reads) with one entry at the
    /// first end.
    const USUAL: [i32; 35] = [
        -1, -1, 2, 0, -1, 1, -1, // prelude
        2, -1, // two sides
        3, 2, -1, 0, -1, 1, -1, // the first: header 3, faces 2 0 1
        0, 1, // compact prefix, one entry
        0, 4, 2, 2, 2, 3, 2, 3,  // selector 0, a loop of four, edge 1 twice
        -1, // the separating tag
        2, 0, -1, 3, -1, // the second: faces 0 3
        0, 0, -1, // compact prefix, no entry, the end
    ];

    #[test]
    fn reads_the_standard_tail() {
        let p = standard(&USUAL).expect("standard");
        assert_eq!(p.form, Form::Standard);
        assert_eq!(p.sides.len(), 2);
        assert_eq!(p.sides[0].header, [2, 0, 1]);
        assert_eq!(p.sides[0].entries.len(), 1);
        assert_eq!(p.sides[0].entries[0].common_edge(), Some(1));
        assert_eq!(p.sides[1].header, [0, 3]);
        assert!(p.sides[1].entries.is_empty());
        assert_eq!(decode(&USUAL).unwrap().form, Form::Standard);
        // It is the form `edge_tail` reads too.
        let bytes: Vec<u8> = USUAL.iter().flat_map(|x| x.to_le_bytes()).collect();
        assert_eq!(words(&bytes).as_deref(), Some(&USUAL[..]));
        assert!(crate::edge_tail(&bytes).is_some());
    }

    #[test]
    fn reads_counted_preludes_and_extended_prefixes() {
        // A counted prelude of three, one side whose prefix is two fields
        // (`1 4 -1 0 0 -1` and `5 7 0 0 0 -1`), one entry.
        let w = [
            0, -1, 3, 1, -1, 2, -1, 3, -1, // prelude
            1, -1, // one side
            1, 2, -1, // header 1, value 2
            1, 4, -1, 0, 0, -1, 5, 7, 0, 0, 0, -1, // two fields
            1, 3, 5, 1, 1, 1, 2, 2, 2, // one entry
            -1,
        ];
        let p = standard(&w).expect("standard");
        assert_eq!(p.sides.len(), 1);
        assert_eq!(p.sides[0].header, [2]);
        assert_eq!(p.sides[0].entries[0].selector, 3);
        assert_eq!(p.sides[0].entries[0].edges(), [Some(0), Some(1)]);
        // `edge_tail` does not read a counted prelude of three.
        let bytes: Vec<u8> = w.iter().flat_map(|x| x.to_le_bytes()).collect();
        assert!(crate::edge_tail(&bytes).is_none());
    }

    #[test]
    fn a_program_outside_the_grammar_is_not_standard() {
        // Cut short, a tag out of range, a word too many.
        assert!(standard(&USUAL[..USUAL.len() - 1]).is_none());
        let mut tag = USUAL;
        tag[8] = 5;
        assert!(standard(&tag).is_none());
        let mut long = USUAL.to_vec();
        long.push(-1);
        assert!(standard(&long).is_none());
        // A prefix that reads two ways, of which one division finishes.
        let two = [
            -1, -1, 2, 0, -1, 1, -1, // prelude
            1, -1, // one side
            1, 0, -1, // header
            0, 0, 0, 0, -1, // one field `0 0 0 0 -1`, or the compact `0`
            0, -1, // no entries, the end
        ];
        // As one field (x = 0, f = 0) the rest is `0 -1`: no entries and
        // the end. As the compact prefix `0`, the count is 0 and the tag 0,
        // and words are left over: one division.
        let p = standard(&two).expect("one division");
        assert!(p.sides[0].entries.is_empty());
    }

    #[test]
    fn reads_a_surface_patch_tail() {
        let w = [
            -1, -1, 2, 0, -1, 1, -1, // prelude
            2,  // root
            2, 3, -1, 1, -1, 2, 4, -1, 0, 0, -1, 5, -1, 0, 0, -1, // six fields
            1, 0, 4, 1, 1, 1, 1, 1, 1, -1, // one entry, the delimiter
            1, -1, 1, -1, 2, 4, -1, 0, 0, -1, 5, -1, 0, 0, -1, // six fields
            0, -1, // no entry
            0,  // the final zero
        ];
        assert!(standard(&w).is_none());
        let p = decode(&w).expect("surface patch");
        assert_eq!(p.form, Form::SurfacePatch);
        assert_eq!(p.sides.len(), 2);
        assert_eq!(p.sides[0].entries.len(), 1);
        assert_eq!(p.sides[0].entries[0].common_edge(), Some(0));
        assert!(p.sides[1].entries.is_empty());
    }

    #[test]
    fn scans_the_entries_of_another_program() {
        // A side whose prefix has an unknown shape (`9 -7 2`), then two
        // blocks of entries.
        let w = [
            -1, -1, 2, 0, -1, 1, -1, // prelude
            2, -1, 2, 1, -1, 0, -1, 9, -7, 2, // a side not in the grammar
            2, 0, 4, 2, 1, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 2, 3,  // two entries
            -1, // its tag
            1, 0, 5, 1, 1, 1, 1, 0, 1, // one entry
            -1,
        ];
        assert!(standard(&w).is_none());
        let p = decode(&w).expect("scanned");
        assert_eq!(p.form, Form::Scanned);
        assert_eq!(p.sides.len(), 2);
        assert_eq!(p.sides[0].entries.len(), 2);
        assert_eq!(p.sides[0].entries[0].edges(), [Some(0), Some(1)]);
        assert_eq!(p.sides[1].entries[0].edges(), [Some(0), Some(4)]);
        // Entries out of order or ill formed are no block.
        let mut bad = w;
        bad[18] = 9; // selector 9 before 3
        let p = decode(&bad).expect("the second block");
        assert_eq!(p.sides.len(), 1);
        assert!(decode(&[1, 2, 3]).is_none());
    }
}
