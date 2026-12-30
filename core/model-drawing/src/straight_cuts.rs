// SPDX-License-Identifier: MIT
//! Rectangular parts laid out on sheets for a table or panel saw: every cut
//! runs from edge to edge of the piece it cuts (Cut Sheet's *Straight
//! Cuts*; `reference/sheet-metal.md`, "plan_saw_cuts").
//!
//! [`lay_out`] looks for, in this order: the fewest sheets (then the least
//! sheet area), the largest piece left over in one that is still of use
//! ([`USEFUL`]), and the least sawing: the fewest cuts and settings of the
//! fence, a sheet ripped into strips rather than cut across whole
//! ([`ACROSS`]). It is the cutting stock problem of Gilmore and
//! Gomory: a linear program over cutting patterns, whose new patterns come
//! from a dynamic program over every way to cut a sheet with straight cuts.
//! The program's value is a lower bound for the sheets ([`Layout::bound`]):
//! a layout of that many is the best there is. The patterns are rounded to
//! whole sheets by diving (the whole ones are taken, the rest solved
//! again), beside best-fit layouts of what is left, and the best is kept.
//!
//! The same input gives the same layout: the search is limited by its work,
//! not by the clock. `watch` can stop it; what was found is then lost.
//!
//! Lengths are kept as whole thousandths of a millimetre. A piece's length
//! is counted with one kerf more, and so is the sheet's: `n` parts beside
//! each other then take `n - 1` kerfs, and the last cut may run partly
//! beside the material.

use std::collections::BTreeSet;

use super::P2;

/// Thousandths of a millimetre.
type Um = i64;

/// The cut positions on a side beyond which they are taken on a grid, by
/// the number of sizes: many sizes need many patterns, each found on a
/// coarser one.
fn positions(kinds: usize) -> usize {
    match kinds {
        0..=12 => 320,
        13..=20 => 200,
        _ => 130,
    }
}
/// The work one search does at most (steps of its dynamic program).
const WORK: u64 = 3_000_000_000;
/// A piece left over is of use, and kept in one, from this part of its sheet
/// on (one in so many); a smaller one is waste, not worth more sawing.
const USEFUL: i64 = 4;
/// What a sheet first cut across its whole width costs beside one ripped
/// lengthwise into strips, in cuts: the whole sheet is the hard one to turn,
/// and its strips take the same setting of the fence.
const ACROSS: usize = 2;
/// The sheets a layout has at most.
pub const MAX_SHEETS: usize = 2000;

fn um(mm: f64) -> Um {
    (mm * 1000.0).round() as Um
}

fn mm(um: Um) -> f64 {
    um as f64 / 1000.0
}

/// Parts of one size.
#[derive(Debug, Clone, PartialEq)]
pub struct Kind {
    /// Its size along the sheet's width and height, mm.
    pub size: P2,
    /// Whether it may lie as it is, and turned by a quarter turn.
    pub upright: bool,
    pub turned: bool,
    pub count: u32,
}

/// A size of sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct Stock {
    pub size: P2,
    /// How many there are; as many as needed when none.
    pub count: Option<u32>,
}

/// The saw's kerf and what is trimmed off each edge of a sheet, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    pub kerf: f64,
    pub trim: f64,
}

/// A piece of a sheet, its lower left corner and size, mm.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub at: P2,
    pub size: P2,
    pub of: PieceOf,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PieceOf {
    /// A part of a kind.
    Part { kind: usize, turned: bool },
    /// Left over.
    Waste,
    /// Cut across `axis` (0: into pieces beside each other along the
    /// width, 1: along the height) into these, one after another.
    Cut { axis: usize, pieces: Vec<Piece> },
}

impl Piece {
    /// Its parts and what is left over, in the order they are cut.
    pub fn leaves(&self) -> Vec<&Piece> {
        match &self.of {
            PieceOf::Cut { pieces, .. } => pieces.iter().flat_map(Piece::leaves).collect(),
            _ => vec![self],
        }
    }

    fn area(&self) -> f64 {
        self.size[0] * self.size[1]
    }
}

/// A sheet and how many are cut like it.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub stock: usize,
    pub copies: u32,
    /// The sheet inside its trimmed edges, as it is cut.
    pub piece: Piece,
    /// The cuts of one such sheet, and how often the fence is set.
    pub cuts: usize,
    pub settings: usize,
}

impl Sheet {
    /// Its largest piece left over.
    pub fn largest_waste(&self) -> Option<&Piece> {
        self.piece
            .leaves()
            .into_iter()
            .filter(|p| p.of == PieceOf::Waste)
            .max_by(|a, b| a.area().total_cmp(&b.area()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub sheets: Vec<Sheet>,
    /// No layout takes fewer sheets than this.
    pub bound: usize,
}

impl Layout {
    pub fn count(&self) -> usize {
        self.sheets.iter().map(|s| s.copies as usize).sum()
    }

    /// Whether no layout takes fewer sheets.
    pub fn is_best(&self) -> bool {
        self.count() <= self.bound
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    /// The kind fits on none of the sheets.
    FitsNoSheet(usize),
    /// There are not enough sheets.
    NoSheetLeft,
    /// More than [`MAX_SHEETS`].
    TooMany,
    Cancelled,
}

// --- Patterns ----------------------------------------------------------------

/// How a rectangle is cut, lengths with one kerf more.
#[derive(Debug, Clone, PartialEq)]
enum Tree {
    Free,
    Part {
        kind: usize,
        turned: bool,
    },
    Cut {
        axis: usize,
        at: Um,
        parts: Box<[Tree; 2]>,
    },
}

impl Tree {
    fn cut(axis: usize, at: Um, a: Tree, b: Tree) -> Tree {
        Tree::Cut {
            axis,
            at,
            parts: Box::new([a, b]),
        }
    }

    /// A part of `size` in the lower left corner of a rectangle; the first
    /// cut across `axis`.
    fn seat(room: [Um; 2], size: [Um; 2], part: Tree, axis: usize) -> Tree {
        let other = 1 - axis;
        let inner = if size[other] < room[other] {
            Tree::cut(other, size[other], part, Tree::Free)
        } else {
            part
        };
        if size[axis] < room[axis] {
            Tree::cut(axis, size[axis], inner, Tree::Free)
        } else {
            inner
        }
    }

    fn count(&self, counts: &mut [u32]) {
        match self {
            Tree::Free => {}
            Tree::Part { kind, .. } => counts[*kind] += 1,
            Tree::Cut { parts, .. } => parts.iter().for_each(|p| p.count(counts)),
        }
    }

    /// Leaves out the parts there are too many of.
    fn keep(&mut self, left: &mut [u32]) {
        match self {
            Tree::Free => {}
            Tree::Part { kind, .. } => {
                if left[*kind] == 0 {
                    *self = Tree::Free;
                } else {
                    left[*kind] -= 1;
                }
            }
            Tree::Cut { parts, .. } => {
                parts.iter_mut().for_each(|p| p.keep(left));
                if **parts == [Tree::Free, Tree::Free] {
                    *self = Tree::Free;
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
struct Pattern {
    stock: usize,
    tree: Tree,
    counts: Vec<u32>,
}

struct Problem {
    /// Each kind's size with one kerf more, as it lies and turned; none
    /// where it may not.
    ways: Vec<[Option<[Um; 2]>; 2]>,
    /// Each sheet inside its trimmed edges, with one kerf more.
    rooms: Vec<[Um; 2]>,
    limits: Vec<Option<u32>>,
    kerf: Um,
}

impl Problem {
    fn ways_of(&self, kind: usize) -> impl Iterator<Item = (bool, [Um; 2])> + '_ {
        [false, true]
            .into_iter()
            .zip(self.ways[kind])
            .filter_map(|(turned, size)| Some((turned, size?)))
    }

    fn fits(room: [Um; 2], size: [Um; 2]) -> bool {
        size[0] <= room[0] && size[1] <= room[1]
    }

    /// The most of one kind alone on a sheet, in rows and columns.
    fn alone(&self, kind: usize, left: &[Option<u32>]) -> Option<Pattern> {
        let mut best: Option<(i64, Pattern)> = None;
        for (stock, room) in self.rooms.iter().enumerate() {
            if left[stock] == Some(0) {
                continue;
            }
            for (turned, size) in self.ways_of(kind) {
                let [nx, ny] = [room[0] / size[0], room[1] / size[1]];
                if nx * ny == 0 || best.as_ref().is_some_and(|(n, _)| *n >= nx * ny) {
                    continue;
                }
                // Columns, each of rows.
                let mut column = Tree::Free;
                let mut rest = room[1] - ny * size[1];
                for _ in 0..ny {
                    let part = Tree::Part { kind, turned };
                    column = if rest == 0 {
                        part
                    } else {
                        Tree::cut(1, size[1], part, column)
                    };
                    rest += size[1];
                }
                let mut tree = Tree::Free;
                let mut rest = room[0] - nx * size[0];
                for _ in 0..nx {
                    tree = if rest == 0 {
                        column.clone()
                    } else {
                        Tree::cut(0, size[0], column.clone(), tree)
                    };
                    rest += size[0];
                }
                let mut counts = vec![0; self.ways.len()];
                tree.count(&mut counts);
                best = Some((
                    nx * ny,
                    Pattern {
                        stock,
                        tree,
                        counts,
                    },
                ));
            }
        }
        best.map(|(_, pattern)| pattern)
    }
}

// --- The best pattern for the parts' values ----------------------------------

/// The lengths a side can be cut at: every sum of the parts' sides, or a
/// grid when there are too many.
struct Side {
    /// In units, rising, 0 first.
    at: Vec<Um>,
    /// A unit's length where the positions are on a grid; else 1.
    grid: Option<Um>,
}

impl Side {
    fn of(room: Um, lengths: &BTreeSet<Um>, most: usize) -> Self {
        let mut sums = BTreeSet::from([0]);
        let mut open = vec![0];
        while let Some(from) = open.pop() {
            for length in lengths {
                let to = from + length;
                if to <= room && sums.insert(to) {
                    open.push(to);
                }
            }
            if sums.len() > most {
                let grid = room.div_euclid(most as Um) + 1;
                return Self {
                    at: Vec::new(),
                    grid: Some(grid),
                };
            }
        }
        Self {
            at: sums.into_iter().collect(),
            grid: None,
        }
    }

    /// The last position not beyond a length in units.
    fn last(&self, length: Um) -> usize {
        self.at.partition_point(|at| *at <= length) - 1
    }
}

/// The two sides' positions, and the parts and the sheet in their units.
struct Board {
    sides: [Side; 2],
    room: [Um; 2],
    /// Kind, turned, size in units.
    parts: Vec<(usize, bool, [Um; 2])>,
    /// The parts' true sizes.
    sizes: Vec<[Um; 2]>,
    /// Whether the units round the lengths.
    rounded: bool,
}

impl Board {
    /// `loose`: rounded lengths let more fit than there is room for (for a
    /// bound); else less.
    fn of(problem: &Problem, room: [Um; 2], loose: bool) -> Self {
        let mut parts: Vec<(usize, bool, [Um; 2])> = Vec::new();
        for kind in 0..problem.ways.len() {
            for (turned, size) in problem.ways_of(kind) {
                if Problem::fits(room, size) {
                    parts.push((kind, turned, size));
                }
            }
        }
        let lengths = |axis: usize, parts: &[(usize, bool, [Um; 2])]| {
            parts.iter().map(|p| p.2[axis]).collect::<BTreeSet<Um>>()
        };
        // The bound is asked for once: finer.
        let most = positions(problem.ways.len()) * if loose { 2 } else { 1 };
        let mut sizes: Vec<[Um; 2]> = parts.iter().map(|p| p.2).collect();
        let mut room = room;
        let mut rounded = false;
        let sides = [0, 1].map(|axis| {
            let side = Side::of(room[axis], &lengths(axis, &parts), most);
            let Some(grid) = side.grid else {
                return side;
            };
            rounded = true;
            let up = |v: Um| (v + grid - 1).div_euclid(grid);
            let down = |v: Um| v.div_euclid(grid);
            room[axis] = if loose {
                up(room[axis])
            } else {
                down(room[axis])
            };
            for part in &mut parts {
                let v = part.2[axis];
                part.2[axis] = if loose { down(v).max(1) } else { up(v) };
            }
            Side {
                at: (0..=room[axis]).collect(),
                grid: Some(grid),
            }
        });
        let mut fits = parts.iter().map(|p| Problem::fits(room, p.2));
        sizes.retain(|_| fits.next() == Some(true));
        parts.retain(|p| Problem::fits(room, p.2));
        Self {
            sides,
            room,
            parts,
            sizes,
            rounded,
        }
    }

    fn work(&self) -> u64 {
        let [w, h] = [self.sides[0].at.len() as u64, self.sides[1].at.len() as u64];
        w * h * ((w + h) / 2 + self.parts.len() as u64)
    }
}

/// What a rectangle's best cutting starts with.
#[derive(Clone, Copy)]
enum First {
    None,
    Part(usize),
    Cut(usize, usize),
}

struct Best {
    value: f64,
    tree: Tree,
}

/// The most valuable way to cut the sheet, any number of each kind.
fn best_pattern(board: &Board, room: [Um; 2], values: &[f64]) -> Best {
    let [xs, ys] = [&board.sides[0].at, &board.sides[1].at];
    let (nx, ny) = (xs.len(), ys.len());
    let mut value = vec![0.0f64; nx * ny];
    let mut first = vec![First::None; nx * ny];
    let better = |new: f64, old: f64| new > old + 1e-12;
    for i in 1..nx {
        for j in 1..ny {
            let cell = i * ny + j;
            let (mut v, mut f) = (0.0, First::None);
            for (index, (kind, _, size)) in board.parts.iter().enumerate() {
                if size[0] <= xs[i] && size[1] <= ys[j] && better(values[*kind], v) {
                    v = values[*kind];
                    f = First::Part(index);
                }
            }
            for (a, at) in xs.iter().enumerate().take(i).skip(1) {
                if 2 * at > xs[i] {
                    break;
                }
                let new = value[a * ny + j] + value[board.sides[0].last(xs[i] - at) * ny + j];
                if better(new, v) {
                    v = new;
                    f = First::Cut(0, a);
                }
            }
            for (a, at) in ys.iter().enumerate().take(j).skip(1) {
                if 2 * at > ys[j] {
                    break;
                }
                let new = value[i * ny + a] + value[i * ny + board.sides[1].last(ys[j] - at)];
                if better(new, v) {
                    v = new;
                    f = First::Cut(1, a);
                }
            }
            value[cell] = v;
            first[cell] = f;
        }
    }
    let whole = [
        board.sides[0].last(board.room[0]),
        board.sides[1].last(board.room[1]),
    ];
    Best {
        value: value[whole[0] * ny + whole[1]],
        tree: read(board, &first, whole, room),
    }
}

/// The pattern of a cell in a rectangle of `room` (true lengths).
fn read(board: &Board, first: &[First], cell: [usize; 2], room: [Um; 2]) -> Tree {
    let ny = board.sides[1].at.len();
    match first[cell[0] * ny + cell[1]] {
        First::None => Tree::Free,
        First::Part(index) => {
            let (kind, turned, _) = board.parts[index];
            let size = board.sizes[index];
            // The larger piece left over in one.
            let axis = usize::from((room[0] - size[0]) * room[1] < (room[1] - size[1]) * room[0]);
            Tree::seat(room, size, Tree::Part { kind, turned }, axis)
        }
        First::Cut(axis, a) => {
            let side = &board.sides[axis];
            let at = side.at[a] * side.grid.unwrap_or(1);
            let mut near = cell;
            near[axis] = a;
            let mut far = cell;
            far[axis] = side.last(side.at[cell[axis]] - side.at[a]);
            let mut rooms = [room, room];
            rooms[0][axis] = at;
            rooms[1][axis] = room[axis] - at;
            Tree::cut(
                axis,
                at,
                read(board, first, near, rooms[0]),
                read(board, first, far, rooms[1]),
            )
        }
    }
}

// --- The linear program ------------------------------------------------------

/// The patterns of a linear program's answer and how many sheets of each.
struct Shares {
    patterns: Vec<(Pattern, f64)>,
    /// The least sheets any layout of these parts takes.
    bound: usize,
}

/// The boards of every size of sheet left.
fn boards(problem: &Problem, left: &[Option<u32>], loose: bool) -> Vec<(usize, Board)> {
    let mut seen: Vec<[Um; 2]> = Vec::new();
    let mut found = Vec::new();
    for (stock, room) in problem.rooms.iter().enumerate() {
        if left[stock] != Some(0) && !seen.contains(room) {
            seen.push(*room);
            found.push((stock, Board::of(problem, *room, loose)));
        }
    }
    found
}

/// The fewest sheets for the `wanted` parts when a part of a sheet counts
/// as that part (column generation). None when a part fits on none of the
/// sheets left.
fn shares(
    problem: &Problem,
    wanted: &[u32],
    left: &[Option<u32>],
    work: &mut u64,
    watch: &dyn Fn() -> bool,
) -> Result<Option<Shares>, Stopped> {
    let kinds: Vec<usize> = (0..wanted.len()).filter(|k| wanted[*k] > 0).collect();
    let n = kinds.len();
    if n == 0 {
        return Ok(Some(Shares {
            patterns: Vec::new(),
            bound: 0,
        }));
    }
    let mut basis: Vec<Option<Pattern>> = Vec::new();
    let mut inverse = vec![vec![0.0f64; n]; n];
    let mut amount = vec![0.0f64; n];
    for (row, kind) in kinds.iter().enumerate() {
        let Some(pattern) = problem.alone(*kind, left) else {
            return Ok(None);
        };
        let each = f64::from(pattern.counts[*kind]);
        inverse[row][row] = 1.0 / each;
        amount[row] = f64::from(wanted[*kind]) / each;
        basis.push(Some(pattern));
    }
    let boards_left = boards(problem, left, false);
    let round_work: u64 = boards_left.iter().map(|(_, b)| b.work()).sum();
    let rounded = boards_left.iter().any(|(_, b)| b.rounded);
    let mut bound = 0.0f64;
    let demand = |values: &[f64]| -> f64 {
        kinds
            .iter()
            .map(|k| values[*k] * f64::from(wanted[*k]))
            .sum()
    };
    let values_of = |basis: &[Option<Pattern>], inverse: &[Vec<f64>]| {
        let mut values = vec![0.0f64; wanted.len()];
        for (column, kind) in kinds.iter().enumerate() {
            values[*kind] = (0..n)
                .filter(|row| basis[*row].is_some())
                .map(|row| inverse[row][column])
                .sum();
        }
        values
    };
    loop {
        if !watch() {
            return Err(Stopped::Cancelled);
        }
        let mut values = values_of(&basis, &inverse);
        // A part too many costs nothing: that column first.
        let spare = (0..n)
            .min_by(|a, b| values[kinds[*a]].total_cmp(&values[kinds[*b]]))
            .filter(|row| values[kinds[*row]] < -1e-9);
        let (entering, column): (Option<Pattern>, Vec<f64>) = if let Some(spare) = spare {
            (None, (0..n).map(|row| -inverse[row][spare]).collect())
        } else {
            if *work < round_work {
                break;
            }
            *work -= round_work;
            values.iter_mut().for_each(|v| *v = v.max(0.0));
            let mut best: Option<(f64, Pattern)> = None;
            for (stock, board) in &boards_left {
                let found = best_pattern(board, problem.rooms[*stock], &values);
                if best.as_ref().is_none_or(|(v, _)| found.value > v + 1e-9) {
                    let mut counts = vec![0; wanted.len()];
                    found.tree.count(&mut counts);
                    best = Some((
                        found.value,
                        Pattern {
                            stock: *stock,
                            tree: found.tree,
                            counts,
                        },
                    ));
                }
            }
            let Some((value, pattern)) = best else {
                break;
            };
            if !rounded {
                // Farley's bound: the values over the best pattern's are
                // what no pattern is worth more than 1 by.
                bound = bound.max(demand(&values) / value.max(1.0));
            }
            if value <= 1.0 + 1e-7 {
                break;
            }
            let column = (0..n)
                .map(|row| {
                    kinds
                        .iter()
                        .enumerate()
                        .map(|(c, k)| inverse[row][c] * f64::from(pattern.counts[*k]))
                        .sum()
                })
                .collect();
            (Some(pattern), column)
        };
        let Some(out) = (0..n)
            .filter(|row| column[*row] > 1e-9)
            .min_by(|a, b| (amount[*a] / column[*a]).total_cmp(&(amount[*b] / column[*b])))
        else {
            break;
        };
        let step = amount[out] / column[out];
        let pivot = column[out];
        inverse[out].iter_mut().for_each(|v| *v /= pivot);
        let line = inverse[out].clone();
        for row in (0..n).filter(|row| *row != out) {
            amount[row] = (amount[row] - step * column[row]).max(0.0);
            for (v, l) in inverse[row].iter_mut().zip(&line) {
                *v -= column[row] * l;
            }
        }
        amount[out] = step;
        basis[out] = entering;
    }
    if rounded {
        // The bound of lengths rounded so that more fits.
        let mut values = values_of(&basis, &inverse);
        values.iter_mut().for_each(|v| *v = v.max(0.0));
        let best = boards(problem, left, true)
            .iter()
            .map(|(_, board)| best_pattern(board, [0, 0], &values).value)
            .fold(0.0, f64::max);
        bound = demand(&values) / best.max(1.0);
    }
    let patterns = basis
        .into_iter()
        .zip(amount)
        .filter_map(|(pattern, amount)| Some((pattern?, amount)))
        .filter(|(_, amount)| *amount > 1e-9)
        .collect();
    Ok(Some(Shares {
        patterns,
        bound: (bound - 1e-6).ceil().max(1.0) as usize,
    }))
}

// --- Best fit ----------------------------------------------------------------

/// A free rectangle of an open sheet: the way to it in the tree.
#[derive(Clone)]
struct Free {
    way: Vec<usize>,
    room: [Um; 2],
}

/// Where a part may lie: the least left beside it, the sheet, its free
/// piece, turned or not, and the part's size there.
type Place = ((Um, Um), usize, usize, bool, [Um; 2]);

struct Open {
    stock: usize,
    tree: Tree,
    free: Vec<Free>,
}

impl Open {
    fn new(stock: usize, room: [Um; 2]) -> Self {
        Self {
            stock,
            tree: Tree::Free,
            free: vec![Free {
                way: Vec::new(),
                room,
            }],
        }
    }

    fn seat(&mut self, free: usize, part: Tree, size: [Um; 2], axis: usize) {
        let Free { way, room } = self.free.swap_remove(free);
        let other = 1 - axis;
        let mut inner = way.clone();
        if size[axis] < room[axis] {
            let mut beside = way.clone();
            beside.push(1);
            let mut rest = room;
            rest[axis] -= size[axis];
            self.free.push(Free {
                way: beside,
                room: rest,
            });
            inner.push(0);
        }
        if size[other] < room[other] {
            inner.push(1);
            let mut rest = size;
            rest[other] = room[other] - size[other];
            self.free.push(Free {
                way: inner,
                room: rest,
            });
        }
        let mut at = &mut self.tree;
        for step in way {
            let Tree::Cut { parts, .. } = at else {
                return;
            };
            at = &mut parts[step];
        }
        *at = Tree::seat(room, size, part, axis);
    }
}

/// The order best fit takes the parts in.
#[derive(Clone, Copy)]
enum Order {
    Area,
    Longest,
    Width,
    Height,
    Shuffled(u64),
}

/// Which way the first cut beside a part runs.
#[derive(Clone, Copy)]
enum Split {
    /// So that the larger piece is left over.
    Larger,
    /// Across the shorter rest.
    Shorter,
    Along(usize),
}

const ORDERS: [Order; 4] = [Order::Area, Order::Longest, Order::Width, Order::Height];
const SPLITS: [Split; 4] = [
    Split::Larger,
    Split::Shorter,
    Split::Along(0),
    Split::Along(1),
];

/// The next of a fixed row of numbers.
fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

/// The parts one by one, each in the free piece it leaves the least of,
/// else on a new sheet; none when there are not enough sheets, or more than
/// `most` are needed.
fn best_fit(
    problem: &Problem,
    wanted: &[u32],
    left: &[Option<u32>],
    (order, split): (Order, Split),
    most: usize,
) -> Option<Vec<Pattern>> {
    let mut kinds: Vec<usize> = (0..wanted.len()).filter(|k| wanted[*k] > 0).collect();
    let largest = |k: usize, by: &dyn Fn([Um; 2]) -> i64| {
        problem.ways_of(k).map(|(_, s)| by(s)).max().unwrap_or(0)
    };
    match order {
        Order::Area => kinds.sort_by_key(|k| -largest(*k, &|s| s[0] * s[1])),
        Order::Longest => kinds.sort_by_key(|k| {
            (
                -largest(*k, &|s| s[0].max(s[1])),
                -largest(*k, &|s| s[0] * s[1]),
            )
        }),
        Order::Width => kinds.sort_by_key(|k| -largest(*k, &|s| s[0])),
        Order::Height => kinds.sort_by_key(|k| -largest(*k, &|s| s[1])),
        Order::Shuffled(seed) => {
            let mut seed = seed | 1;
            for i in (1..kinds.len()).rev() {
                kinds.swap(i, (next(&mut seed) % (i as u64 + 1)) as usize);
            }
        }
    }
    let mut left = left.to_vec();
    let mut open: Vec<Open> = Vec::new();
    for kind in kinds {
        for _ in 0..wanted[kind] {
            let mut best: Option<Place> = None;
            for (s, sheet) in open.iter().enumerate() {
                for (f, free) in sheet.free.iter().enumerate() {
                    for (turned, size) in problem.ways_of(kind) {
                        if !Problem::fits(free.room, size) {
                            continue;
                        }
                        let rest = [free.room[0] - size[0], free.room[1] - size[1]];
                        let key = (rest[0].min(rest[1]), rest[0].max(rest[1]));
                        if best.as_ref().is_none_or(|b| key < b.0) {
                            best = Some((key, s, f, turned, size));
                        }
                    }
                }
            }
            if best.is_none() {
                let stock = (0..problem.rooms.len())
                    .filter(|s| left[*s] != Some(0))
                    .filter(|s| {
                        problem
                            .ways_of(kind)
                            .any(|(_, size)| Problem::fits(problem.rooms[*s], size))
                    })
                    .max_by_key(|s| problem.rooms[*s][0] * problem.rooms[*s][1])?;
                if open.len() >= most {
                    return None;
                }
                if let Some(count) = &mut left[stock] {
                    *count -= 1;
                }
                let room = problem.rooms[stock];
                open.push(Open::new(stock, room));
                best = problem
                    .ways_of(kind)
                    .filter(|(_, size)| Problem::fits(room, *size))
                    .map(|(turned, size)| {
                        let rest = [room[0] - size[0], room[1] - size[1]];
                        let key = (rest[0].min(rest[1]), rest[0].max(rest[1]));
                        (key, open.len() - 1, 0, turned, size)
                    })
                    .min_by_key(|b| b.0);
            }
            let (_, s, f, turned, size) = best?;
            let room = open[s].free[f].room;
            let rest = [room[0] - size[0], room[1] - size[1]];
            let axis = match split {
                Split::Along(axis) => axis,
                Split::Shorter => usize::from(rest[1] < rest[0]),
                Split::Larger => usize::from(rest[0] * room[1] < rest[1] * room[0]),
            };
            open[s].seat(f, Tree::Part { kind, turned }, size, axis);
        }
    }
    Some(
        open.into_iter()
            .map(|sheet| {
                let mut counts = vec![0; wanted.len()];
                sheet.tree.count(&mut counts);
                Pattern {
                    stock: sheet.stock,
                    tree: sheet.tree,
                    counts,
                }
            })
            .collect(),
    )
}

// --- The pieces of a pattern -------------------------------------------------

/// A pattern as its pieces, those left over last at each cut.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Node {
    room: [Um; 2],
    of: NodeOf,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum NodeOf {
    Part {
        kind: usize,
        turned: bool,
    },
    Cut {
        axis: usize,
        nodes: Vec<Node>,
        rest: Um,
    },
    Free,
}

impl Node {
    fn of(tree: &Tree, room: [Um; 2]) -> Self {
        match tree {
            Tree::Free => Self {
                room,
                of: NodeOf::Free,
            },
            Tree::Part { kind, turned } => Self {
                room,
                of: NodeOf::Part {
                    kind: *kind,
                    turned: *turned,
                },
            },
            Tree::Cut { axis, .. } => {
                let (mut nodes, mut rest) = (Vec::new(), 0);
                Self::gather(tree, room, *axis, &mut nodes, &mut rest);
                if nodes.is_empty() {
                    return Self {
                        room,
                        of: NodeOf::Free,
                    };
                }
                if nodes.len() == 1 && rest == 0 {
                    return nodes.remove(0);
                }
                // The same pieces beside each other, the largest first.
                nodes.sort_by(|a, b| (b.room[*axis], &b.of).cmp(&(a.room[*axis], &a.of)));
                Self {
                    room,
                    of: NodeOf::Cut {
                        axis: *axis,
                        nodes,
                        rest,
                    },
                }
            }
        }
    }

    /// The pieces of cuts one after another across one axis.
    fn gather(tree: &Tree, room: [Um; 2], axis: usize, nodes: &mut Vec<Node>, rest: &mut Um) {
        if let Tree::Cut {
            axis: own,
            at,
            parts,
        } = tree
            && *own == axis
        {
            let mut rooms = [room, room];
            rooms[0][axis] = *at;
            rooms[1][axis] = room[axis] - at;
            Self::gather(&parts[0], rooms[0], axis, nodes, rest);
            Self::gather(&parts[1], rooms[1], axis, nodes, rest);
            return;
        }
        match Node::of(tree, room) {
            Node {
                of: NodeOf::Free, ..
            } => *rest += room[axis],
            // Pieces of a cut that turned out to run the same way.
            Node {
                of:
                    NodeOf::Cut {
                        axis: own,
                        nodes: inner,
                        rest: more,
                    },
                ..
            } if own == axis => {
                nodes.extend(inner);
                *rest += more;
            }
            node => nodes.push(node),
        }
    }

    /// The cuts, and how often the fence is set to another length: pieces
    /// alike are cut one after another, whichever strip they come from.
    fn effort(&self) -> (usize, usize) {
        let mut settings = BTreeSet::new();
        let cuts = self.cuts(0, &mut settings);
        (cuts, settings.len())
    }

    fn cuts(&self, depth: usize, settings: &mut BTreeSet<(usize, usize, Um)>) -> usize {
        let NodeOf::Cut { axis, nodes, rest } = &self.of else {
            return 0;
        };
        settings.extend(nodes.iter().map(|n| (depth, *axis, n.room[*axis])));
        let inner: usize = nodes.iter().map(|n| n.cuts(depth + 1, settings)).sum();
        inner + nodes.len() - usize::from(*rest == 0)
    }

    /// Whether a whole sheet is first cut across its shorter side's
    /// direction, not ripped along its longer one.
    fn across(&self) -> bool {
        matches!(self.of, NodeOf::Cut { axis, .. } if self.room[axis] > self.room[1 - axis])
    }

    /// The area of the largest piece left over in one.
    fn largest_free(&self, kerf: Um) -> i64 {
        let area = |room: [Um; 2]| (room[0] - kerf).max(0) * (room[1] - kerf).max(0);
        match &self.of {
            NodeOf::Part { .. } => 0,
            NodeOf::Free => area(self.room),
            NodeOf::Cut { axis, nodes, rest } => {
                let mut last = self.room;
                last[*axis] = *rest;
                nodes
                    .iter()
                    .map(|n| n.largest_free(kerf))
                    .fold(area(last), i64::max)
            }
        }
    }

    fn piece(&self, at: [Um; 2], kerf: Um) -> Piece {
        let of = match &self.of {
            NodeOf::Part { kind, turned } => PieceOf::Part {
                kind: *kind,
                turned: *turned,
            },
            NodeOf::Free => PieceOf::Waste,
            NodeOf::Cut { axis, nodes, rest } => {
                let mut from = at;
                let mut pieces = Vec::new();
                for node in nodes {
                    pieces.push(node.piece(from, kerf));
                    from[*axis] += node.room[*axis];
                }
                // Less than a kerf is sawdust.
                if *rest > kerf {
                    let mut room = self.room;
                    room[*axis] = *rest;
                    let free = Node {
                        room,
                        of: NodeOf::Free,
                    };
                    pieces.push(free.piece(from, kerf));
                }
                PieceOf::Cut {
                    axis: *axis,
                    pieces,
                }
            }
        };
        Piece {
            at: at.map(mm),
            size: self.room.map(|v| mm(v - kerf)),
            of,
        }
    }
}

// --- The search --------------------------------------------------------------

/// Sheets, area, minus the largest piece left over that is of use, the
/// sawing, minus the largest piece left over of any size: the smaller, the
/// better.
type Score = (usize, i64, i64, usize, i64);

fn score(problem: &Problem, patterns: &[Pattern]) -> Score {
    let (mut area, mut useful, mut free, mut effort) = (0, 0, 0, 0);
    for pattern in patterns {
        let room = problem.rooms[pattern.stock];
        area += room[0] / 1000 * (room[1] / 1000);
        let node = Node::of(&pattern.tree, room);
        let largest = node.largest_free(problem.kerf);
        free = free.max(largest);
        if largest >= room[0] * room[1] / USEFUL {
            useful = useful.max(largest);
        }
        let (cuts, settings) = node.effort();
        effort += cuts + settings + if node.across() { ACROSS } else { 0 };
    }
    (patterns.len(), area, -useful, effort, -free)
}

/// The best of the best-fit layouts.
fn fitted(problem: &Problem, wanted: &[u32], left: &[Option<u32>]) -> Option<Vec<Pattern>> {
    let parts: u64 = wanted.iter().map(|n| u64::from(*n)).sum();
    let shuffles = (4000 / parts.max(1)).min(40);
    let shuffled = (1..=shuffles).map(|n| Order::Shuffled(n.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
    let mut best: Option<(Score, Vec<Pattern>)> = None;
    for order in ORDERS.into_iter().chain(shuffled) {
        for split in SPLITS {
            let most = best.as_ref().map_or(MAX_SHEETS, |b| b.0.0);
            if let Some(found) = best_fit(problem, wanted, left, (order, split), most) {
                let score = score(problem, &found);
                if best.as_ref().is_none_or(|b| score < b.0) {
                    best = Some((score, found));
                }
            }
        }
    }
    best.map(|(_, found)| found)
}

/// The problem with every part laid one way round where it can be: a part
/// turned for the last place of a row costs more sawing than it spares.
fn one_way(problem: &Problem, turned: usize) -> Problem {
    let fits = |size: [Um; 2]| problem.rooms.iter().any(|r| Problem::fits(*r, size));
    let ways = problem.ways.iter().map(|ways| {
        let mut only = [None, None];
        only[turned] = ways[turned].filter(|size| fits(*size));
        if only[turned].is_some() { only } else { *ways }
    });
    Problem {
        ways: ways.collect(),
        rooms: problem.rooms.clone(),
        limits: problem.limits.clone(),
        kerf: problem.kerf,
    }
}

/// Each sheet's own parts laid out the best way ([`score`]), on the smallest
/// sheet that holds them.
fn tidied(problem: &Problem, patterns: &mut [Pattern], left: &mut [Option<u32>]) {
    let mut known: Vec<(usize, Vec<u32>, Pattern)> = Vec::new();
    let straight = [one_way(problem, 0), one_way(problem, 1)];
    let area = |stock: usize| problem.rooms[stock][0] / 1000 * (problem.rooms[stock][1] / 1000);
    for pattern in patterns.iter_mut() {
        let limited = left.iter().any(Option::is_some);
        if !limited
            && let Some((_, _, found)) = known
                .iter()
                .find(|(stock, counts, _)| *stock == pattern.stock && *counts == pattern.counts)
        {
            *pattern = found.clone();
            continue;
        }
        let (stock, counts) = (pattern.stock, pattern.counts.clone());
        let mut best = (
            score(problem, std::slice::from_ref(pattern)),
            pattern.clone(),
        );
        for to in 0..problem.rooms.len() {
            if area(to) > area(stock) || (to != stock && left[to] == Some(0)) {
                continue;
            }
            let mut only = vec![Some(0); left.len()];
            only[to] = Some(1);
            for problem in [problem, &straight[0], &straight[1]] {
                if let Some(found) = fitted(problem, &counts, &only)
                    && let [found] = found.as_slice()
                {
                    let score = score(problem, std::slice::from_ref(found));
                    if score < best.0 {
                        best = (score, found.clone());
                    }
                }
            }
        }
        if best.1.stock != stock {
            if let Some(n) = &mut left[stock] {
                *n += 1;
            }
            if let Some(n) = &mut left[best.1.stock] {
                *n -= 1;
            }
        }
        *pattern = best.1.clone();
        known.push((stock, counts, best.1));
    }
}

/// Takes a pattern for parts still wanted from the sheets left.
fn take(
    mut pattern: Pattern,
    wanted: &mut [u32],
    left: &mut [Option<u32>],
    taken: &mut Vec<Pattern>,
) -> bool {
    if left[pattern.stock] == Some(0) {
        return false;
    }
    let before: u32 = wanted.iter().sum();
    pattern.tree.keep(wanted);
    if wanted.iter().sum::<u32>() == before {
        return false;
    }
    pattern.counts.fill(0);
    pattern.tree.count(&mut pattern.counts);
    if let Some(n) = &mut left[pattern.stock] {
        *n -= 1;
    }
    taken.push(pattern);
    true
}

/// Lays the parts out (see the module docs). `watch` is asked again and
/// again whether to go on.
pub fn lay_out(
    kinds: &[Kind],
    stocks: &[Stock],
    rules: Rules,
    watch: &dyn Fn() -> bool,
) -> Result<Layout, Stopped> {
    let kerf = um(rules.kerf);
    let trim = um(rules.trim);
    let problem = Problem {
        ways: kinds
            .iter()
            .map(|kind| {
                let [w, h] = kind.size.map(|v| um(v) + kerf);
                [
                    kind.upright.then_some([w, h]),
                    (kind.turned && (w != h || !kind.upright)).then_some([h, w]),
                ]
            })
            .collect(),
        rooms: stocks
            .iter()
            .map(|stock| stock.size.map(|v| um(v) - 2 * trim + kerf))
            .collect(),
        limits: stocks.iter().map(|stock| stock.count).collect(),
        kerf,
    };
    for (kind, part) in kinds.iter().enumerate() {
        let fits = |room: &[Um; 2]| {
            problem
                .ways_of(kind)
                .any(|(_, size)| Problem::fits(*room, size))
        };
        if part.count > 0 && !problem.rooms.iter().any(fits) {
            return Err(Stopped::FitsNoSheet(kind));
        }
    }
    let wanted: Vec<u32> = kinds.iter().map(|kind| kind.count).collect();
    if wanted.iter().all(|n| *n == 0) {
        return Ok(Layout {
            sheets: Vec::new(),
            bound: 0,
        });
    }

    let mut work = WORK;
    let mut bound = 0;
    let mut best: Option<(Score, Vec<Pattern>)> = None;
    let mut keep = |found: Vec<Pattern>| {
        let score = score(&problem, &found);
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, found));
        }
    };
    // Dive: the whole sheets of the program's answer, then the rest again.
    let mut open = wanted.clone();
    let mut left = problem.limits.clone();
    let mut taken: Vec<Pattern> = Vec::new();
    loop {
        if !watch() {
            return Err(Stopped::Cancelled);
        }
        if let Some(rest) = fitted(&problem, &open, &left) {
            keep(taken.iter().cloned().chain(rest).collect());
        }
        let Some(mut answer) = shares(&problem, &open, &left, &mut work, watch)? else {
            break;
        };
        if taken.is_empty() {
            bound = answer.bound;
        }
        // Those that run out evenly first, then the largest share.
        answer.patterns.sort_by(|a, b| {
            let parts = |p: &Pattern| p.counts.iter().sum::<u32>();
            (b.1.floor())
                .total_cmp(&a.1.floor())
                .then(b.1.total_cmp(&a.1))
                .then(parts(&b.0).cmp(&parts(&a.0)))
        });
        let mut whole = false;
        for (pattern, amount) in &answer.patterns {
            for _ in 0..(amount + 1e-6).floor() as usize {
                if taken.len() >= MAX_SHEETS {
                    return Err(Stopped::TooMany);
                }
                whole |= take(pattern.clone(), &mut open, &mut left, &mut taken);
            }
        }
        if !whole {
            let mut one = false;
            for (pattern, _) in answer.patterns {
                if take(pattern, &mut open, &mut left, &mut taken) {
                    one = true;
                    break;
                }
            }
            if !one {
                break;
            }
        }
        if open.iter().all(|n| *n == 0) {
            keep(taken.clone());
            break;
        }
    }
    let Some((_, mut patterns)) = best else {
        return Err(Stopped::NoSheetLeft);
    };
    let mut left = problem.limits.clone();
    for pattern in &patterns {
        if let Some(n) = &mut left[pattern.stock] {
            *n = n.saturating_sub(1);
        }
    }
    tidied(&problem, &mut patterns, &mut left);

    // The same sheets together, the fullest first.
    let mut groups: Vec<(usize, Node, u32)> = Vec::new();
    for pattern in &patterns {
        let node = Node::of(&pattern.tree, problem.rooms[pattern.stock]);
        match groups
            .iter_mut()
            .find(|(stock, known, _)| *stock == pattern.stock && *known == node)
        {
            Some(group) => group.2 += 1,
            None => groups.push((pattern.stock, node, 1)),
        }
    }
    groups.sort_by_key(|(_, node, copies)| (node.largest_free(kerf), std::cmp::Reverse(*copies)));
    Ok(Layout {
        sheets: groups
            .into_iter()
            .map(|(stock, node, copies)| {
                let (cuts, settings) = node.effort();
                Sheet {
                    stock,
                    copies,
                    piece: node.piece([trim, trim], kerf),
                    cuts,
                    settings,
                }
            })
            .collect(),
        bound,
    })
}

#[cfg(test)]
#[path = "straight_cuts_tests.rs"]
mod tests;
