// SPDX-License-Identifier: MIT
//! The raked wingtip: a swept panel of its own to another chord.
//!
//! The leading edge and the end of the chord go along straight lines from
//! the last station to the tip's end, and every section is the station's own
//! one laid on the chord between them. Its points then go along straight
//! lines too, also with a rotation: the tip is ruled.
//!
//! The sweep is that of the quarter chord's line. With an alignment it is that
//! of the aligned point's, measured from the line that point has in the last
//! panel; the place of the end then makes up for its chord and rotation.
//!
//! **Corner radii.** Seen from above (along the root's y) an edge line and
//! the end line `z = e` make a corner; a radius puts an arc into it that
//! touches both. The section at a height keeps its shape and takes the chord
//! that is left between the two edges there, so no Boolean operation is
//! needed and the end is a smaller section of the same shape. An arc arrives
//! at the end along it, so near the end the places are given by `q` with
//! `z = e − q²`: the arc of the radius `R` is then `q √(2R − q²)` from where it
//! touches the end line, smooth up to the end.
//!
//! **The trailing edge behind a leading edge that alone is round.** Its two
//! sides arrive at the end along the end's own direction, since only the
//! section's thickness still changes there. A patch straight across between
//! them would have both derivatives in that one direction all along the end,
//! and no normal. It is the same surface with other lines across it
//! ([`Bulge`]): they bow inwards between the sides, so that the way out goes
//! on up to the end; only the two corners, where a side goes on smoothly into
//! the end, are left as points. Without a rotation the face is a plane one.

use mitcad_sketch::geometry::P2;
use mitcad_vec3::{Vec3, add_scaled, norm, sub, vec2};

use crate::shell::{Cap, FaceEdge, Patch, Role, midway, plane_face};
use crate::spec::Side;
use crate::spline::{Jet, clamped, fitted};
use crate::tips::{
    End, PLANE, ROLES, Tip, check_alignment, check_end, check_extension, plane_section,
};
use crate::wing::{MIN_SPAN, Row, Skin, StationPlace};

/// Arcs that start closer together than this share of the way to the end
/// start at one place: the line and its arc are a millionth of it apart
/// there.
const TOGETHER: f64 = 1e-6;

/// How near the last station an arc may start, as a share of the extension.
const NEAREST: f64 = 1e-4;

pub(crate) struct Rake {
    pub extension: f64,
    pub sweep: f64,
    /// The point of the chord that is aligned.
    pub alignment: Option<f64>,
    pub chord_ratio: f64,
    pub height: f64,
    pub rotation: f64,
    /// The leading and the trailing edge's corner's, seen from above.
    pub radii: [f64; 2],
}

/// The line of the leading edge or of the end of the chord.
struct Edge {
    from: P2,
    to: P2,
    /// From the corner into the end line: 1 along x, -1 against it.
    inwards: f64,
    radius: f64,
    /// From the corner to where the arc touches each line, and how far that
    /// is from the end along z.
    tangent: f64,
    depth: f64,
}

impl Edge {
    fn new([from, to]: [P2; 2], inwards: f64, radius: f64, extension: f64) -> Self {
        let mut edge = Self {
            from,
            to,
            inwards,
            radius,
            tangent: 0.0,
            depth: 0.0,
        };
        if radius > 0.0 {
            let back = from[0] - to[0];
            let length = back.hypot(extension);
            // The corner's angle, and the cotangent of half of it.
            let cos = inwards * back / length;
            edge.tangent = radius * ((1.0 + cos) / (1.0 - cos)).sqrt();
            edge.depth = edge.tangent / length * extension;
        }
        edge
    }

    /// The line's point at the share `at` of the way, and its derivative
    /// when `at` changes by `rate`.
    fn line(&self, at: f64, rate: f64) -> (P2, P2) {
        let way = vec2::sub(self.to, self.from);
        (
            vec2::add(self.from, vec2::scale(way, at)),
            vec2::scale(way, rate),
        )
    }

    /// Where the arc is along x at `q`, and its derivative.
    fn arc(&self, q: f64) -> (f64, f64) {
        let root = (2.0 * self.radius - q * q).sqrt();
        (
            self.to[0] + self.inwards * (self.tangent - q * root),
            -self.inwards * (root - q * q / root),
        )
    }
}

/// How far the lines across the trailing edge bow back from the end, as a
/// cubic of `q` from 0 at the end to 0, with no slope, where the arc starts:
/// `k f q (1 − q/f)²` with that start `f`. A share `k` of 1 or less keeps the
/// lines from crossing each other.
struct Bulge {
    first: f64,
    slope: f64,
    /// How far the trailing edge's points are from the end of a chord of 1.
    reach: f64,
}

impl Bulge {
    /// `ends` are the unit section's lower and upper end; `aside` is how far
    /// their middle is from the end of the chord in half thicknesses: the
    /// sides then move across the lines too, and the lines bow less.
    fn new(edges: &[Edge; 2], ends: [P2; 2], aside: f64) -> Self {
        let lead = &edges[0];
        let chord = edges[1].to[0] - lead.to[0];
        let first = lead.depth.sqrt();
        let sideways = aside * first * (2.0 * lead.radius).sqrt() / (chord - lead.tangent);
        Self {
            first,
            slope: first / (1.0 + 2.0 * sideways),
            reach: ends
                .map(|p| vec2::distance(p, [1.0, 0.0]))
                .into_iter()
                .fold(0.0, f64::max),
        }
    }

    /// At `q`, and its derivative.
    fn at(&self, q: f64) -> (f64, f64) {
        let left = 1.0 - q / self.first;
        (
            self.slope * q * left * left,
            self.slope * left * (left - 2.0 * q / self.first),
        )
    }
}

/// Sections of one shape: where the leading edge is, the chord as a vector
/// and the place above the station, `[x, y, along x, along y, z]`. A point
/// `p` of the section on a chord of 1 is then at the leading edge and the
/// chord turned and stretched by `p`. Then the [`Bulge`] and its product
/// with the share of the chord that is left; 0 without one.
type Frame = [f64; 7];

/// The frames of a tip.
struct Frames<'a> {
    edges: &'a [Edge; 2],
    extension: f64,
    bulge: Option<Bulge>,
}

impl Frames<'_> {
    /// The frame at `z`, changing by `rate`; an edge with an `x` of its own
    /// is moved along the chord to there. `bulge` is that of the trailing
    /// edge there.
    fn at(&self, z: f64, rate: f64, own: [Option<(f64, f64)>; 2], bulge: (f64, f64)) -> Jet<7> {
        let [(from, from_rate), (to, to_rate)] =
            [0, 1].map(|i: usize| self.edges[i].line(z / self.extension, rate / self.extension));
        let (chord, turn) = (vec2::sub(to, from), vec2::sub(to_rate, from_rate));
        // The shares of the whole chord where the edges are.
        let share = |i: usize| match own[i] {
            Some((x, x_rate)) => {
                let ahead = x - from[0];
                (
                    ahead / chord[0],
                    ((x_rate - from_rate[0]) * chord[0] - ahead * turn[0]) / (chord[0] * chord[0]),
                )
            }
            None => (i as f64, 0.0),
        };
        let ((a, a_rate), (b, b_rate)) = (share(0), share(1));
        let (part, part_rate) = (b - a, b_rate - a_rate);
        (
            [
                from[0] + a * chord[0],
                from[1] + a * chord[1],
                part * chord[0],
                part * chord[1],
                z,
                bulge.0,
                bulge.0 * part,
            ],
            [
                from_rate[0] + a * turn[0] + a_rate * chord[0],
                from_rate[1] + a * turn[1] + a_rate * chord[1],
                part * turn[0] + part_rate * chord[0],
                part * turn[1] + part_rate * chord[1],
                rate,
                bulge.1,
                bulge.1 * part + bulge.0 * part_rate,
            ],
        )
    }

    /// The frame `q²` before the end, with the arcs that are `on` there, and
    /// its derivative by `q`.
    fn near_end(&self, q: f64, on: [bool; 2]) -> Jet<7> {
        let own = [0, 1].map(|i: usize| on[i].then(|| self.edges[i].arc(q)));
        let bulge = self.bulge.as_ref().map_or((0.0, 0.0), |b| b.at(q));
        self.at(self.extension - q * q, -2.0 * q, own, bulge)
    }

    /// The frame of the whole chord at `z`, changing by `rate`.
    fn whole(&self, z: f64, rate: f64) -> Jet<7> {
        self.at(z, rate, [None, None], (0.0, 0.0))
    }

    /// How the trailing edge's line moves for each millimeter along z.
    fn way(&self) -> Vec3 {
        let by = vec2::scale(
            vec2::sub(self.edges[1].to, self.edges[1].from),
            1.0 / self.extension,
        );
        [by[0], by[1], 1.0]
    }

    /// How the whole chord, as a vector, changes for each millimeter.
    fn turn(&self) -> P2 {
        let [lead, trail] = self.edges;
        let [from, to] = [
            vec2::sub(trail.from, lead.from),
            vec2::sub(trail.to, lead.to),
        ];
        vec2::scale(vec2::sub(to, from), 1.0 / self.extension)
    }

    /// The trailing edge as a patch whose lines across bow by the bulge,
    /// between the sides of `skin`; `ends` are the unit section's lower and
    /// upper end. The line at `q` is at the height `z` of the point `s` of
    /// it, -1 to 1, less `(1 − s²)` times the bulge `b`, and its points stay on
    /// the section's line there: with the chord's change `n`, the way `m` of its
    /// end and the share `h` that is left they are moved by
    /// `−(1 − s²) (b m + b h e(s) n)`, where `e(s)` is the point from the chord's
    /// end. That is a cubic in `s`, so the patch is exact in it.
    fn bowed_edge(&self, skin: &Skin, frames: &[Frame], ends: [P2; 2]) -> Patch {
        const SHARE: f64 = -4.0 / 3.0;
        let (way, turn) = (self.way(), self.turn());
        let across = ends.map(|p| turned(turn, [p[0] - 1.0, p[1]]));
        let rows: Vec<[Vec3; 4]> = skin
            .rows
            .iter()
            .zip(frames)
            .map(|(row, frame)| {
                let [low, high] = row.trailing_edge();
                let inner = |third: f64, across: P2| {
                    let straight = add_scaled(low, sub(high, low), third);
                    let moved = add_scaled(straight, way, SHARE * frame[5]);
                    add_scaled(moved, [across[0], across[1], 0.0], SHARE * frame[6])
                };
                [
                    low,
                    inner(1.0 / 3.0, across[0]),
                    inner(2.0 / 3.0, across[1]),
                    high,
                ]
            })
            .collect();
        let rows: Vec<&[Vec3]> = rows.iter().map(|row| &row[..]).collect();
        Patch::new(
            Role::TipTrailingEdge,
            (3, vec![0.0, 1.0], clamped(2, 3)),
            (skin.degree, skin.knots.clone(), skin.mults.clone()),
            &rows,
        )
    }
}

pub(crate) fn raked(end: &End<'_>, rake: &Rake) -> Result<Tip, String> {
    let extension = rake.extension;
    check_extension(extension)?;
    let outer = outer_station(end, rake)?;
    let ends = |ratio: f64| [end.place, &outer].map(|place| place.placement().point([ratio, 0.0]));
    let edges = [
        Edge::new(ends(0.0), 1.0, rake.radii[0], extension),
        Edge::new(ends(1.0), -1.0, rake.radii[1], extension),
    ];
    let depth = edges[0].depth.max(edges[1].depth);
    if depth > (1.0 - NEAREST) * extension {
        return Err(
            "a corner radius of the wingtip is too large: its arc would start inside the last \
             panel. Use a smaller radius or a longer extension"
                .to_owned(),
        );
    }
    let left = edges[1].to[0] - edges[0].to[0] - edges[0].tangent - edges[1].tangent;
    if left < MIN_SPAN {
        return Err(if depth > 0.0 {
            "the corner radii of the wingtip do not fit on its end: use smaller ones or a larger \
             chord at the end"
                .to_owned()
        } else {
            "the chord at the wingtip's end is too short to model".to_owned()
        });
    }
    let unit = end.wing.last_unit();
    let ends = [&unit.lower, &unit.upper].map(|n| n.control[n.control.len() - 1]);
    let frames = Frames {
        bulge: (rake.radii[0] > 0.0 && rake.radii[1] == 0.0 && !end.row.is_sharp())
            .then(|| middle_aside(ends))
            // A middle farther off the edge's line takes the sides out of the
            // end's direction: straight lines across are then right.
            .filter(|[off, _]| off * longest_chord(&edges) <= end.tolerance)
            .map(|[_, along]| Bulge::new(&edges, ends, along)),
        edges: &edges,
        extension,
    };
    let (knots, mults, poles) = if depth > 0.0 {
        let points = unit.upper.control.iter().chain(&unit.lower.control);
        let farthest = points.map(|p| vec2::norm(*p)).fold(0.0, f64::max);
        rounded_corners(&frames, farthest, end.tolerance)?
    } else {
        let [first, last] = [0.0, extension].map(|z| frames.whole(z, extension).0);
        (vec![0.0, 1.0], clamped(2, 1), vec![first, last])
    };
    // A point of the section on a chord of 1 in a frame.
    let placed = |frame: &Frame, p: &P2| -> P2 {
        let [x, y, along, up, ..] = *frame;
        [x + along * p[0] - up * p[1], y + up * p[0] + along * p[1]]
    };
    let side = |frame: &Frame, side: Side| -> Vec<P2> {
        let curve = match side {
            Side::Upper => &unit.upper,
            Side::Lower => &unit.lower,
        };
        curve.control.iter().map(|p| placed(frame, p)).collect()
    };
    let last = &poles[poles.len() - 1];
    let section = plane_section(
        end.wing.knots(),
        side(last, Side::Upper),
        side(last, Side::Lower),
    );
    check_end(end, &section)?;
    let mut rows: Vec<Row> = poles
        .iter()
        .map(|frame| {
            let z = end.place.z + frame[4];
            let lift = |points: Vec<P2>| points.into_iter().map(|p| [p[0], p[1], z]).collect();
            Row {
                upper: lift(side(frame, Side::Upper)),
                lower: lift(side(frame, Side::Lower)),
            }
        })
        .collect();
    // The station's own section to the last bit.
    rows[0] = end.row.clone();
    let origin = [0.0, 0.0, end.place.z + last[4]];
    let cap = Cap::section(
        Role::Tip,
        origin,
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        &section,
    );
    let skin = Skin {
        degree: if depth > 0.0 { 3 } else { 1 },
        knots,
        mults,
        rows,
    };
    // Without a rotation the trailing edge between round sides is plane.
    let face = if depth > 0.0 && !end.row.is_sharp() {
        plane_edge(&skin, PLANE * end.place.chord)
    } else {
        None
    };
    let mut patches = skin.patches(end.wing.knots(), ROLES);
    if frames.bulge.is_some() && face.is_none() {
        patches.retain(|patch| patch.role != Role::TipTrailingEdge);
        patches.push(frames.bowed_edge(&skin, &poles, ends));
    }
    Ok(Tip::new(end, extension, patches, Some((cap, &section))).with_plane(face))
}

/// `chord` turned and stretched by the point `p` of the unit section.
fn turned(chord: P2, p: P2) -> P2 {
    [
        chord[0] * p[0] - chord[1] * p[1],
        chord[1] * p[0] + chord[0] * p[1],
    ]
}

/// The end of the chord seen from the line through a trailing edge's two
/// ends: how far it is off the line on a chord of 1, and how far from the
/// middle along it in half thicknesses.
fn middle_aside([low, high]: [P2; 2]) -> [f64; 2] {
    let half = vec2::scale(vec2::sub(high, low), 0.5);
    let length = vec2::norm(half);
    let middle = vec2::sub(vec2::add(low, half), [1.0, 0.0]);
    [
        (half[0] * middle[1] - half[1] * middle[0]).abs() / length,
        (half[0] * middle[0] + half[1] * middle[1]).abs() / (length * length),
    ]
}

fn longest_chord([lead, trail]: &[Edge; 2]) -> f64 {
    vec2::norm(vec2::sub(trail.from, lead.from)).max(vec2::norm(vec2::sub(trail.to, lead.to)))
}

/// The point of the end's chord at `ratio`, before any corner is round.
pub(crate) fn end_point(end: &End<'_>, rake: &Rake, ratio: f64) -> Result<Vec3, String> {
    let outer = outer_station(end, rake)?;
    let [x, y] = outer.placement().point([ratio, 0.0]);
    Ok([x, y, outer.z])
}

/// The station at the tip's end, checked.
fn outer_station(end: &End<'_>, rake: &Rake) -> Result<StationPlace, String> {
    let from = end.place;
    let acute = |value: f64| value.is_finite() && value.abs() < std::f64::consts::FRAC_PI_2;
    let mut sweep = rake.sweep;
    if let Some(ratio) = rake.alignment {
        check_alignment(ratio)?;
        sweep += end.wing.outward_point(ratio).1[0].atan();
        if !acute(sweep) {
            return Err(
                "the wingtip's sweep and that of the line it is aligned to must together be less \
                 than 90 degrees either way"
                    .to_owned(),
            );
        }
    }
    if !acute(sweep) {
        return Err("the wingtip's sweep must be less than 90 degrees either way".to_owned());
    }
    if !(rake.chord_ratio.is_finite() && rake.chord_ratio > 0.0) {
        return Err("the chord at the wingtip's end must be greater than zero".to_owned());
    }
    if !(acute(rake.rotation) && acute(from.incidence + rake.rotation)) {
        return Err(
            "the last section's incidence and the wingtip's rotation together must be less than 90 \
             degrees either way: beyond that its end is the wrong way round"
                .to_owned(),
        );
    }
    if !rake.height.is_finite() {
        return Err("the wingtip's height must be a finite number".to_owned());
    }
    if !rake.radii.iter().all(|r| r.is_finite() && *r >= 0.0) {
        return Err("the corner radii of the wingtip must be zero or greater".to_owned());
    }
    if rake.radii.iter().any(|r| *r > 0.0 && *r < MIN_SPAN) {
        return Err(
            "a corner radius of the wingtip is too small to model: use zero for a sharp corner"
                .to_owned(),
        );
    }
    let mut outer = StationPlace {
        z: from.z + rake.extension,
        x: from.x + rake.extension * sweep.tan(),
        y: from.y + rake.height,
        chord: from.chord * rake.chord_ratio,
        incidence: from.incidence + rake.rotation,
        pivot_ratio: from.pivot_ratio,
    };
    if let Some(ratio) = rake.alignment {
        // The aligned point has the sweep, not the quarter chord.
        let wanted = end.chord_point(ratio)[0] + rake.extension * sweep.tan();
        outer.x += wanted - outer.placement().point([ratio, 0.0])[0];
    }
    Ok(outer)
}

/// Distinct knots, their multiplicities and the poles of a cubic curve.
type Spline = (Vec<f64>, Vec<u32>, Vec<Frame>);

/// The frames of a tip with round corners: straight up to the first arc,
/// then by `q` up to the second one and to the end. The parameter is the way
/// back from the first arc's `q`, the straight part's as long as makes the
/// two go on evenly (C1).
fn rounded_corners(frames: &Frames<'_>, farthest: f64, tolerance: f64) -> Result<Spline, String> {
    let mut starts = [0, 1].map(|i: usize| frames.edges[i].depth.sqrt());
    let first = starts[0].max(starts[1]);
    if (starts[0] - starts[1]).abs() < TOGETHER * first {
        starts = [first; 2];
    }
    let straight = (frames.extension - first * first) / (2.0 * first);
    let (way, turn) = (norm(frames.way()), vec2::norm(frames.turn()));
    let reach = frames.bulge.as_ref().map_or(0.0, |bulge| bulge.reach);
    let far = |d: &Frame| off(d, farthest) + way * d[5].abs() + reach * turn * d[6].abs();
    let line = fitted(
        [-straight, 0.0],
        tolerance,
        &|v| {
            frames.whole(
                frames.extension - first * first + 2.0 * first * v,
                2.0 * first,
            )
        },
        &far,
    )?;
    let mut mults = line.mults();
    let (mut knots, mut poles) = (line.stations, line.poles);
    let mut from = first;
    while from > 0.0 {
        let on = starts.map(|start| start > 0.0 && start >= from);
        // The other arc's start, or the end.
        let to = starts
            .into_iter()
            .filter(|start| *start < from)
            .fold(0.0, f64::max);
        let piece = fitted(
            [first - from, first - to],
            tolerance,
            &|v| {
                let (frame, slope) = frames.near_end((first - v).max(0.0), on);
                (frame, slope.map(|s| -s))
            },
            &far,
        )?;
        // The two meet with one derivative: the pole between them lies on
        // the line of its neighbors and goes, and with it one of the knots.
        poles.pop();
        poles.extend_from_slice(&piece.poles[1..]);
        let joint = mults.len() - 1;
        mults[joint] = 2;
        mults.extend_from_slice(&piece.mults()[1..]);
        knots.extend_from_slice(&piece.stations[1..]);
        from = to;
    }
    Ok((knots, mults, poles))
}

/// How far apart two frames that differ by `d` put a point at most
/// `farthest` from the leading edge of a chord of 1.
fn off(d: &Frame, farthest: f64) -> f64 {
    d[0].hypot(d[1]) + farthest * d[2].hypot(d[3]) + d[4].abs()
}

/// The trailing edge between its curved sides as a plane face, where it is
/// one: without a rotation and with a sharp corner of its own.
fn plane_edge(skin: &Skin, slack: f64) -> Option<Cap> {
    let last = skin.rows.len() - 1;
    let ends: Vec<_> = skin.rows.iter().map(Row::trailing_edge).collect();
    let ([low, high], [end_low, end_high]) = (ends[0], ends[last]);
    let (middle, end_middle) = (midway(low, high), midway(end_low, end_high));
    // The way back along the lower side.
    let sum = skin.knots[0] + skin.knots[skin.knots.len() - 1];
    let knots: Vec<f64> = skin.knots.iter().rev().map(|k| sum - k).collect();
    let mults: Vec<u32> = skin.mults.iter().rev().copied().collect();
    plane_face(
        Role::TipTrailingEdge,
        middle,
        (sub(high, low), sub(end_middle, middle)),
        vec![
            FaceEdge::Curved(
                "upper",
                ends.iter().map(|e| e[1]).collect(),
                &skin.knots,
                &skin.mults,
            ),
            FaceEdge::Straight("end", [end_high, end_low]),
            FaceEdge::Curved(
                "lower",
                ends.iter().rev().map(|e| e[0]).collect(),
                &knots,
                &mults,
            ),
            FaceEdge::Straight("base", [low, high]),
        ],
        slack,
    )
}
