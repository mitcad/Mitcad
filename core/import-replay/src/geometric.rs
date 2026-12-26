// SPDX-License-Identifier: MIT
//! The geometric check of an item's change (mitcad#138).
//!
//! The volume an item adds or removes is compared with the file's change
//! for it ([`crate::history::Change`], within 1 %). Volume and face count
//! cannot tell a wrong rounding (its surface off along its whole length)
//! from results that differ from the file only at the corners of a
//! rounding or by the file's spline approximations (a thin layer below any
//! tolerance): on a small change both are a few per cent. Where the
//! volumes do not settle an item (its change is off by more than
//! [`crate::history::UNSETTLED`]), its faces do: the faces its result made
//! or changed are measured against the file's state after it, and the
//! faces the file's operation made or changed against the result. The
//! result agrees when every main face lies on the other side's faces
//! (within [`tolerance`]) and what does not is confined to corner patches
//! (small faces, each at most [`CORNER`] of its side's new area, together at
//! most [`CORNERS`], none further off than [`CORNER_DISTANCE`], none on a
//! body the other side's item left as it was); a main face off is a
//! different result.

use mitcad_model::{BodyUid, Kernel, KernelError, NewFace};

use crate::history::{self, Sig};
use crate::{trace_clock, tracing};

/// How far (mm) a point of a new face may lie from the other side's faces:
/// the import's geometric tolerance (`Options::geometric_tolerance`,
/// mitcad#224; 0.01 mm by default). The file's approximations stay within
/// 1e-4 mm, a rounding of another size or place lies 0.1 mm and more off.
pub(crate) fn tolerance() -> f64 {
    crate::refs::geometric_tolerance()
}

/// The part of a side's new area that a face off by more than [`tolerance`]
/// may hold, a corner patch (where a rounding ends or meets another, a few
/// tenths of a per cent each in the designs looked at); a face larger than
/// that is a main face. A wall of an extrusion 0.1 mm off held 9 %.
pub(crate) const CORNER: f64 = 0.02;

/// The part of a side's new area that the corner patches off may hold
/// together.
pub(crate) const CORNERS: f64 = 0.05;

/// How far (mm) a corner patch off may lie from the other side's faces:
/// the corners of roundings that are the file's lay 0.03–0.25 mm off; a
/// patch further off is another corner or another face (2.5 mm and
/// 0.83 mm in the designs looked at).
pub(crate) const CORNER_DISTANCE: f64 = 0.3;

/// The distance (mm) a face whose points lie on the other side's is taken
/// to span for the volume between the sides ([`judge`]): ten times the
/// distance below which a point counts as on a face. (A floor of 0.001 mm
/// let through a cut whose end lay elsewhere on a face of 145 000 mm²: the
/// 16 points missed the 2 mm² it differed by, the 67 mm³ it was off did
/// not show.)
const SPAN_FLOOR: f64 = 1e-5;

/// How much more volume than its faces' area times their distance an
/// item's change may be off the file's ([`judge`]): the points measured
/// are a sample, and a face's largest distance among them can fall short of
/// its largest.
const SPAN_SLACK: f64 = 2.0;

/// Points measured on each new face.
const POINTS: usize = 16;

/// Points measured on each side at most: a pattern's copies can make
/// thousands of faces, which then get fewer points each (at least
/// [`FEWEST`]).
const ALL_POINTS: usize = 3000;

/// The fewest points measured on a new face.
const FEWEST: usize = 4;

/// The part of the change of a pattern's second moments by which they may
/// be off the file's ([`copies_elsewhere`]): as its volume may
/// ([`history::CHANGE`]).
const MOMENTS: f64 = history::CHANGE;

/// Why a pattern whose copies lie elsewhere than the file's is not taken.
const COPIES_ELSEWHERE: &str =
    "its result has the file's volume and area, but its copies lie in other places than the file's";

/// Whether an item's change moves the bodies' second moments
/// ([`mitcad_model::Kernel::second_moments`], summed over the bodies)
/// otherwise than the file's operation did (mitcad#6249): the bodies before
/// and after it, the replay's (`ours`) and the file's states (`theirs`). A
/// pattern's copies with a wrong spacing lie evenly to both sides of the
/// original where it is symmetric: volume, area, centre and face count are
/// the file's, and only the second moments tell. Changes below the measures'
/// rounding ([`history::WIDENING_NOISE`] of the moments) are not compared.
pub(crate) fn copies_elsewhere(ours: [[f64; 6]; 2], theirs: [[f64; 6]; 2]) -> bool {
    let largest = |m: [f64; 6]| m.iter().fold(0.0, |a: f64, v| a.max(v.abs()));
    let change = |[before, after]: [[f64; 6]; 2]| std::array::from_fn(|i| after[i] - before[i]);
    let (a, b): ([f64; 6], [f64; 6]) = (change(ours), change(theirs));
    let off = largest(std::array::from_fn(|i| a[i] - b[i]));
    let whole = ours
        .into_iter()
        .chain(theirs)
        .map(largest)
        .fold(0.0, f64::max);
    off > history::WIDENING_NOISE * whole && off > MOMENTS * largest(a).max(largest(b))
}

std::thread_local! {
    /// For the trace: the farthest points of the faces a check found off
    /// ([`measure`] says how far the bodies before the item lie from them).
    static OFF_POINTS: std::cell::RefCell<Vec<[f64; 3]>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A face one side made or changed: its area (mm²) and the largest
/// distance (mm) of its points from the other side's faces; None when it
/// is too thin to place points on. `alone`: the face is on a body whose
/// counterpart the other side's item left as it was (the other side made
/// no face there).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deviation {
    pub area: f64,
    pub largest: Option<f64>,
    pub alone: bool,
}

impl Deviation {
    fn off(&self) -> bool {
        self.largest.is_some_and(|d| d > tolerance() || d.is_nan())
    }
}

/// What the faces say about a result.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// The result is the file's: why, for the report.
    Agrees(String),
    /// It is not: why.
    Differs(String),
}

/// One side's new faces summed up.
#[derive(Debug, Default)]
struct Side {
    /// The area of the faces measured.
    area: f64,
    /// The faces off and their area.
    off: usize,
    off_area: f64,
    /// The largest distance of a face off.
    worst: f64,
    /// The area of the largest face off.
    largest_off: f64,
    /// The volume (mm³) the faces can put between the two sides: each
    /// face's area times its distance, at least [`SPAN_FLOOR`].
    span: f64,
    /// The faces off on bodies the other side's item left as they were.
    stray: usize,
}

impl Side {
    fn of(faces: &[Deviation]) -> Side {
        let mut side = Side::default();
        for f in faces {
            let Some(largest) = f.largest else {
                continue;
            };
            side.area += f.area;
            side.span += f.area * largest.max(SPAN_FLOOR);
            if f.off() {
                side.off += 1;
                side.off_area += f.area;
                side.worst = side.worst.max(largest);
                side.largest_off = side.largest_off.max(f.area);
                side.stray += usize::from(f.alone);
            }
        }
        side
    }

    /// Whether the faces off are corner patches only. A face off on a body
    /// the other side's item left as it was is none: a corner patch is
    /// where two roundings of one edge differ, and there the other side has
    /// no rounding (a guessed rounding of an edge the file's item does not
    /// round, accepted by its corner's size, cut the next item's edges:
    /// mitcad#343).
    fn corners_only(&self) -> bool {
        self.stray == 0
            && self.largest_off <= CORNER * self.area
            && self.off_area <= CORNERS * self.area
            && self.worst <= CORNER_DISTANCE
    }

    /// The faces off, for the report (None without any).
    fn describe(&self, whose: &str) -> Option<String> {
        (self.off > 0).then(|| {
            let stray = if self.stray > 0 {
                format!(
                    " ({} on a body the other side's item leaves as it was)",
                    self.stray
                )
            } else {
                String::new()
            };
            format!(
                "{} of {whose} new faces ({:.1} % of their area) up to {:.3} mm off{stray}",
                self.off,
                100.0 * self.off_area / self.area.max(1e-12),
                self.worst
            )
        })
    }
}

/// Whether a result whose new faces (`ours`) and the file's (`theirs`)
/// deviate so, with the faces' `verdict` ([`judge`]), lies on its state
/// within the geometric tolerance: every new face of each side on the
/// other, not even a corner patch off, and the faces agree.
pub(crate) fn lies_on(ours: &[Deviation], theirs: &[Deviation], verdict: Option<&Verdict>) -> bool {
    let on = |faces: &[Deviation]| faces.iter().all(|f| !f.off());
    on(ours) && on(theirs) && matches!(verdict, Some(Verdict::Agrees(_)))
}

/// Whether the faces a result added close within the geometric tolerance:
/// none of their edges is wider than [`tolerance`] (`widest`, mm, the
/// largest tolerance of an edge of the faces the change added; None where
/// the kernel does not tell). An edge the geometry kernel left off its
/// faces is widened to cover the gap, and the faces sampled on each side
/// then lie on the file's while the body between them does not: a lid's
/// last rounding whose end beside the rim's rounding was built wrongly, an
/// edge of 1.67 mm tolerance there, its new faces each within 0.01 mm of
/// the file's, its volume 5.3e-5 below the file's (mitcad#4837). Such a
/// result does not lie on its state ([`lies_on`]).
pub(crate) fn closes_within(widest: Option<f64>) -> bool {
    widest.is_none_or(|w| w <= tolerance())
}

/// An item's change and the file's as the faces each changed bound them
/// ([`crate::Importer::changed_faces`]), mm³, with the slack their edges
/// leave on both sides and the widest edge the item's change added (mm,
/// None where the kernel does not tell).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChangedFaces {
    pub ours: f64,
    pub theirs: f64,
    pub slack: f64,
    pub widest: Option<f64>,
}

impl ChangedFaces {
    /// How far the item's change is from the file's beyond what the
    /// changed faces' edge tolerances leave open, mm³.
    fn off(&self) -> f64 {
        ((self.ours - self.theirs).abs() - self.slack).max(0.0)
    }
}

/// The verdict on a result whose new faces (`ours`, measured against the
/// file's state) and the file's new faces (`theirs`, measured against the
/// result) deviate so, while the volume it changes is `volume` mm³ off the
/// file's change. The faces must account for that volume: the volume
/// between two sides is about their faces' area times their distance (at
/// most [`SPAN_SLACK`] times what the points measured give: they are a
/// sample, and a part of a face they miss still shows in the volume). A
/// face off on a body the other side's item left as it was is never a
/// corner patch. None when neither side has a face to measure.
pub(crate) fn judge(ours: &[Deviation], theirs: &[Deviation], volume: f64) -> Option<Verdict> {
    let (a, b) = (Side::of(ours), Side::of(theirs));
    if a.area <= 0.0 && b.area <= 0.0 {
        return None;
    }
    let tolerance = format!("{} mm", tolerance());
    let what = [a.describe("its"), b.describe("the file's")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
    if !a.corners_only() || !b.corners_only() {
        return Some(Verdict::Differs(format!(
            "its faces are not the file's beyond {tolerance}: {what}"
        )));
    }
    let span = SPAN_SLACK * a.span.max(b.span);
    if volume > span || volume.is_nan() {
        return Some(Verdict::Differs(format!(
            "its change differs from the file's by {volume:.4} mm³, more than its faces account \
             for ({span:.4} mm³)"
        )));
    }
    Some(Verdict::Agrees(if a.off == 0 && b.off == 0 {
        format!("its new faces and the file's lie on each other within {tolerance}")
    } else {
        format!(
            "its main faces lie on the file's within {tolerance}; only corner faces differ: {what}"
        )
    }))
}

/// Whether the faces are asked about an item's result whose change is `off`
/// the file's ([`history::Change::difference`]): beyond
/// [`history::UNSETTLED`], where the volumes do not settle it, and for a
/// result that came within the tolerance of its state only loosely, an
/// approximation the item made itself (`loose`, its relative distance):
/// the volumes of a body some thousand mm³ large let a rounding pass
/// whatever its faces are (mitcad#4830). Its corner patches may differ as
/// [`judge`] lets them (the file's corners are its own approximations);
/// a main face off is another result.
pub(crate) fn faces_asked(off: f64, loose: Option<f64>) -> bool {
    off > history::UNSETTLED || loose.is_some()
}

/// The faces' verdict on a result the volumes settle (within
/// [`history::UNSETTLED`]) but that came within the tolerance of its state
/// only loosely ([`faces_asked`]): [`judge`] without a volume to account
/// for, and without the faces on bodies the other side's item left as they
/// were. The volumes settle those bodies: a face off there by whole
/// millimetres while the bodies' volumes agree within some thousandths of a
/// per cent is how its body was paired with the other side's, not its
/// result (a revolve, a thread and roundings that each had one of the
/// file's faces 0.2-4.3 mm off on such a body, the bodies 0.001-0.06 %
/// off, mitcad#4830). None when nothing else is left to measure.
pub(crate) fn settled(ours: &[Deviation], theirs: &[Deviation]) -> Option<Verdict> {
    let paired = |faces: &[Deviation]| -> Vec<Deviation> {
        faces.iter().filter(|f| !f.alone).copied().collect()
    };
    judge(&paired(ours), &paired(theirs), 0.0)
}

/// Why a result that the volumes take (within [`history::UNSETTLED`]) but
/// that came within the tolerance of its state only `loose`ly (relative)
/// is not the file's: its faces say `why` ([`judge`]).
pub(crate) fn loosely_by_volume(loose: f64, why: &str) -> String {
    format!(
        "its result comes close to the file's by volume only ({:.4} % off), and {why}",
        100.0 * loose
    )
}

/// The new faces of one side, each with the shape to measure it against
/// and whether that shape is a body the other side's item left as it was.
struct NewFaces<'s, S> {
    faces: Vec<(mitcad_model::NewFace, &'s S, bool)>,
}

impl<'s, S> NewFaces<'s, S> {
    /// The faces of `after` that the shapes `before` do not have, to be
    /// measured against `other` (`alone`: a body the other side's item left
    /// as it was).
    fn add<K: Kernel<Shape = S>>(
        &mut self,
        kernel: &K,
        before: &[&S],
        after: &S,
        other: &'s S,
        alone: bool,
    ) -> Result<(), KernelError> {
        let faces = kernel.new_faces(before, after, POINTS)?;
        crate::tick();
        self.faces
            .extend(faces.into_iter().map(|f| (f, other, alone)));
        Ok(())
    }

    /// Each face with the largest distance of its points from its other
    /// shape's faces, measuring at most [`ALL_POINTS`] points (at least
    /// [`FEWEST`] a face). The largest faces first, and no further than
    /// a main face off, corner patches off beyond [`CORNERS`], one off
    /// beyond [`CORNER_DISTANCE`] or one off on a body the other side left
    /// as it was: the faces left then count as on the other side's (each
    /// point measured off a face takes the kernel milliseconds on a large
    /// body).
    fn measure<K: Kernel<Shape = S>>(mut self, kernel: &K) -> Result<Vec<Deviation>, KernelError> {
        self.faces.sort_by(|a, b| b.0.area.total_cmp(&a.0.area));
        let total: f64 = self
            .faces
            .iter()
            .filter(|(f, _, _)| !f.points.is_empty())
            .map(|(f, _, _)| f.area)
            .sum();
        let each = (ALL_POINTS / self.faces.len().max(1)).clamp(FEWEST, POINTS);
        let mut out = Vec::new();
        let mut off_area = 0.0;
        let mut decided = false;
        for &(ref f, other, alone) in &self.faces {
            let n = f.points.len();
            if n == 0 || decided {
                let largest = (n > 0).then_some(0.0);
                out.push(Deviation {
                    area: f.area,
                    largest,
                    alone,
                });
                continue;
            }
            let take = n.min(each);
            let points: Vec<[f64; 3]> = (0..take).map(|k| f.points[k * n / take]).collect();
            // (A distance that could not be measured is infinite.)
            let distances = kernel.boundary_distances(other, &points)?;
            let largest = distances
                .iter()
                .map(|d| if d.is_nan() { f64::INFINITY } else { *d })
                .fold(0.0, f64::max);
            crate::tick();
            if tracing() && largest > tolerance() {
                // Where a face lies off: its farthest point, and its box.
                let at = distances
                    .iter()
                    .position(|d| d.is_nan() || *d >= largest)
                    .map(|k| points[k]);
                let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                for p in &f.points {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                trace!(
                    "  geometric check: a new face of {:.4} mm² {largest:.4} mm off at {at:?}, within {lo:?} to {hi:?}",
                    f.area
                );
                if let Some(p) = at {
                    OFF_POINTS.with(|o| o.borrow_mut().push(p));
                }
            }
            let face = Deviation {
                area: f.area,
                largest: Some(largest),
                alone,
            };
            if face.off() {
                off_area += f.area;
                decided = alone
                    || f.area > CORNER * total
                    || off_area > CORNERS * total
                    || largest > CORNER_DISTANCE;
            }
            out.push(face);
        }
        Ok(out)
    }
}

/// How far apart (mm) the faces of two solids lie where they differ
/// (mitcad#283: whether a body of the replay is a body of the file's state
/// within [`tolerance`]): the faces of each that the other does not have
/// ([`Kernel::new_faces`]), their points measured against the other's faces.
/// 0 when each has the other's faces. Stops measuring once it is beyond
/// [`tolerance`]. Err when the kernel cannot tell.
pub(crate) fn body_distance<K: Kernel>(
    kernel: &K,
    a: &K::Shape,
    b: &K::Shape,
) -> Result<f64, KernelError> {
    let mut worst: f64 = 0.0;
    for (from, to) in [(a, b), (b, a)] {
        let faces = kernel.new_faces(&[to], from, POINTS)?;
        crate::tick();
        let measured = faces.iter().filter(|f| !f.points.is_empty()).count();
        let each = (ALL_POINTS / measured.max(1)).clamp(FEWEST, POINTS);
        let points: Vec<[f64; 3]> = faces
            .iter()
            .flat_map(|f| {
                let (n, take) = (f.points.len(), f.points.len().min(each));
                (0..take).map(move |k| f.points[k * n / take])
            })
            .collect();
        if points.is_empty() {
            continue;
        }
        // (A distance that could not be measured is infinite.)
        let largest = kernel
            .boundary_distances(to, &points)?
            .into_iter()
            .map(|d| if d.is_nan() { f64::INFINITY } else { d })
            .fold(0.0, f64::max);
        crate::tick();
        worst = worst.max(largest);
        if worst > tolerance() {
            break;
        }
    }
    Ok(worst)
}

/// A body for the check: its uid in the replay (None for the file's), its
/// signature and its shape.
pub type Body<S> = (Option<BodyUid>, Sig, S);

/// The bodies of `a` that `b` does not have as they are (the same uid,
/// where both have one, and the same solid, [`Sig::same`]), each of `b`
/// standing for one.
pub(crate) fn changed<'b, S>(a: &'b [Body<S>], b: &[Body<S>]) -> Vec<&'b Body<S>> {
    let mut used = vec![false; b.len()];
    a.iter()
        .filter(|(uid, sig, _)| {
            let same = (0..b.len()).find(|&j| {
                !used[j]
                    && (uid.is_none() || b[j].0.is_none() || *uid == b[j].0)
                    && b[j].1.same(sig)
            });
            match same {
                Some(j) => {
                    used[j] = true;
                    false
                }
                None => true,
            }
        })
        .collect()
}

/// The body of `among` nearest to `sig` ([`Sig::distance`]).
fn nearest<'b, S>(sig: &Sig, among: &[&'b Body<S>]) -> Option<&'b Body<S>> {
    among
        .iter()
        .min_by(|p, q| sig.distance(&p.1).total_cmp(&sig.distance(&q.1)))
        .copied()
}

/// The new faces of one side measured against the other: those of each
/// body of `changed` that the bodies `gone` (which it replaced) do not
/// have, against the nearest body of the other side's changed bodies
/// `others`; where a body the other side left as it was is nearer (or the
/// other side changed none), against that one, and the faces are `alone`.
fn side<K: Kernel>(
    kernel: &K,
    changed: &[&Body<K::Shape>],
    gone: &[&Body<K::Shape>],
    others: &[&Body<K::Shape>],
    all_others: &[&Body<K::Shape>],
) -> Result<Vec<Deviation>, KernelError> {
    let clock = std::time::Instant::now();
    let gone: Vec<&K::Shape> = gone.iter().map(|b| &b.2).collect();
    let mut faces = NewFaces { faces: Vec::new() };
    for body in changed {
        let Some(other) = nearest(&body.1, all_others) else {
            continue;
        };
        let alone = !others.iter().any(|o| std::ptr::eq(*o, other));
        faces.add(kernel, &gone, &body.2, &other.2, alone)?;
    }
    let (count, listed) = (faces.faces.len(), clock.elapsed().as_secs_f64());
    let measured = faces.measure(kernel)?;
    trace!(
        "  geometric check: {count} new faces in {listed:.2} s, measured in {:.2} s",
        clock.elapsed().as_secs_f64() - listed
    );
    Ok(measured)
}

/// The two sides of an item's change: the replay's bodies before it
/// (`before`) and after it (`after`), the file's state the bodies before it
/// stand for (`reference`, empty: no bodies) and its state after it
/// (`target`). The deviations of the result's new faces from the target and
/// of the target's new faces from the result.
pub(crate) fn measure<K: Kernel>(
    kernel: &K,
    before: &[Body<K::Shape>],
    after: &[Body<K::Shape>],
    reference: &[Body<K::Shape>],
    target: &[Body<K::Shape>],
) -> Result<(Vec<Deviation>, Vec<Deviation>), KernelError> {
    let ours = changed(after, before);
    let gone = changed(before, after);
    let theirs = changed(target, reference);
    let replaced = changed(reference, target);
    let all_after: Vec<&Body<K::Shape>> = after.iter().collect();
    let all_target: Vec<&Body<K::Shape>> = target.iter().collect();
    OFF_POINTS.with(|o| o.borrow_mut().clear());
    let a = side(kernel, &ours, &gone, &theirs, &all_target)?;
    if tracing() {
        // Where the result's faces lie off the file's: whether the bodies
        // before the item were already apart there (the replay's and the
        // file's state they stand for).
        let points = OFF_POINTS.with(|o| std::mem::take(&mut *o.borrow_mut()));
        // The faces the result has that the bodies before did not (by their
        // names), with their surfaces and areas: which edge's rounding or
        // which face's piece lies off (mitcad#4304: a rounding run on along
        // an edge of the bodies before the item had none of, named after
        // the faces it touched).
        if !points.is_empty() {
            let old: std::collections::BTreeSet<Vec<String>> = before
                .iter()
                .filter_map(|b| kernel.faces(&b.2).ok())
                .flatten()
                .map(|f| f.names)
                .collect();
            for (i, b) in after.iter().enumerate() {
                for f in kernel.faces(&b.2).unwrap_or_default() {
                    if !old.contains(&f.names) {
                        trace!(
                            "  geometric check: the result's body {i} has a new {} face of {:.4} mm²: {:?}",
                            f.surface, f.area, f.names
                        );
                    }
                }
            }
        }
        let nearest = |bodies: &[Body<K::Shape>], p: [f64; 3]| {
            bodies
                .iter()
                .filter_map(|b| kernel.boundary_distances(&b.2, &[p]).ok()?.first().copied())
                .fold(f64::INFINITY, f64::min)
        };
        for p in points {
            trace!(
                "  geometric check: at {p:?} the replay's bodies before lie {:.4} mm off, the file's state before {:.4} mm, after {:.4} mm",
                nearest(before, p),
                nearest(reference, p),
                nearest(target, p)
            );
        }
    }
    // (Not the file's faces when a main face of the result is off.)
    if !Side::of(&a).corners_only() {
        return Ok((a, Vec::new()));
    }
    let b = side(kernel, &theirs, &replaced, &ours, &all_after)?;
    Ok((a, b))
}

/// The folder [`crate::Importer::dump_item`] writes item `name`'s bodies
/// to: `MITCAD_IMPORT_DUMP` with `MITCAD_IMPORT_TRACE`, else none; with
/// `MITCAD_IMPORT_DUMP_ITEMS` (item names separated by commas) only for
/// those items (mitcad#5353: the designs test dumps the one item it traces,
/// not every item's bodies).
fn dump_folder(name: &str) -> Option<std::path::PathBuf> {
    if !tracing() {
        return None;
    }
    let dir = std::env::var_os("MITCAD_IMPORT_DUMP").map(std::path::PathBuf::from)?;
    let items = std::env::var("MITCAD_IMPORT_DUMP_ITEMS").ok();
    dumps_item(items.as_deref(), name).then_some(dir)
}

/// Whether item `name` is among `items` (`MITCAD_IMPORT_DUMP_ITEMS`, names
/// separated by commas; None or blank: every item).
fn dumps_item(items: Option<&str>, name: &str) -> bool {
    match items.map(str::trim) {
        None | Some("") => true,
        Some(list) => list.split(',').any(|n| n.trim() == name),
    }
}

/// Whether the faces of an item's result that its state lacks, and those
/// of its state the result lacks, are traced each time a definition's
/// result is checked (`MITCAD_IMPORT_TRACE_DIFF`, with
/// `MITCAD_IMPORT_TRACE`: the items' names separated by commas, or `all`),
/// also for a result its volumes take (mitcad#5101: a pattern whose copies
/// came within the volumes, their faces never measured, and the next
/// pattern's copies of them refused by their faces).
fn traces_difference(name: &str) -> bool {
    tracing()
        && std::env::var("MITCAD_IMPORT_TRACE_DIFF")
            .is_ok_and(|v| v.split(',').any(|n| n.trim() == "all" || n.trim() == name))
}

thread_local! {
    /// The number the trace gives the item being replayed (`item N: …`),
    /// for the dump's file names (mitcad#4933: two items of one name in
    /// different components wrote the same files, the later one's left).
    static DUMP_ITEM: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Sets the number of the item being replayed for the dump's file names
/// ([`crate::Importer::dump_item`]); None: no item.
pub(crate) fn set_dump_item(number: Option<usize>) {
    DUMP_ITEM.with(|c| c.set(number));
}

/// The dump's file name stem for an item: the trace's item number and its
/// name, characters other than ASCII letters and digits as `_`.
fn dump_stem(name: &str) -> String {
    let item: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    match DUMP_ITEM.with(|c| c.get()) {
        Some(n) => format!("{n}-{item}"),
        None => item,
    }
}

/// Writes each shape as the kernel's B-rep data, `<stem>.<which>.<n>.bin`
/// in `dir`; a shape that cannot be written is left out.
fn dump_shapes<K: Kernel>(
    kernel: &K,
    dir: &std::path::Path,
    stem: &str,
    which: &str,
    shapes: &[K::Shape],
) {
    for (n, shape) in shapes.iter().enumerate() {
        if let Ok(data) = kernel.brep_data(shape) {
            let _ = std::fs::write(dir.join(format!("{stem}.{which}.{n}.bin")), data);
        }
    }
}

/// For traces ([`crate::Importer::dump_item`]'s folder): a final body of
/// the replay and the stored body it is compared with, as
/// `final-<file's body>-<replay's body>.replay.0.bin` and
/// `final-<file's body>-<replay's body>.file.0.bin` (the file's body name
/// and the replay's body, `F2.b0`, characters other than ASCII letters
/// and digits as `_`: the components of one design often name their
/// bodies alike, and with the file's name alone the last one's pair was
/// left, mitcad#5505), so that their comparison can be run again on the
/// two alone (mitcad#5280: geometry/analysis's
/// `test_probe_compare_booleans`; mitcad#5505: geometry's
/// `test_probe_trace_cut`). `MITCAD_IMPORT_DUMP_FINAL` (a folder, with
/// `MITCAD_IMPORT_TRACE`) writes these only, not the items' bodies; with
/// `MITCAD_IMPORT_DUMP` and `MITCAD_IMPORT_DUMP_ITEMS` a pair is written
/// only when the list names the file's body or the replay's. Nothing is
/// written without either variable.
pub(crate) fn dump_final_pair<K: Kernel>(
    kernel: &K,
    file_body: &str,
    replay_body: &str,
    replay: &K::Shape,
    file: &K::Shape,
) {
    let finals = std::env::var_os("MITCAD_IMPORT_DUMP_FINAL")
        .filter(|_| tracing())
        .map(std::path::PathBuf::from);
    let Some(dir) = finals
        .or_else(|| dump_folder(file_body))
        .or_else(|| dump_folder(replay_body))
    else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let stem = final_pair_stem(file_body, replay_body);
    dump_shapes(kernel, &dir, &stem, "replay", std::slice::from_ref(replay));
    dump_shapes(kernel, &dir, &stem, "file", std::slice::from_ref(file));
    trace!(
        "{file_body}: the final body and the file's written to {} as {stem}",
        dir.display()
    );
}

/// The file name stem of a final pair ([`dump_final_pair`]):
/// `final-<file's body>-<replay's body>`, characters other than ASCII
/// letters and digits as `_`.
fn final_pair_stem(file_body: &str, replay_body: &str) -> String {
    let plain = |text: &str| -> String {
        text.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect()
    };
    format!("final-{}-{}", plain(file_body), plain(replay_body))
}

/// The file's states an item's change is checked against: the state the
/// bodies before it stand for (None: no bodies) and the item's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct States {
    pub before: Option<usize>,
    pub after: usize,
}

/// How an item's result was taken by its change ([`crate::Importer::change_check`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Taken {
    /// Its change's difference from the file's ([`history::own_difference`]).
    pub off: Option<f64>,
    /// The faces' verdict, where they were asked.
    pub faces: Option<String>,
    /// Whether the faces, where they were asked, found the result on its
    /// state: every new face on each side within the geometric tolerance,
    /// not even a corner patch off ([`lies_on`]).
    pub on_state: bool,
}

impl<K: crate::ImportKernel> crate::Importer<'_, K> {
    /// Whether the item's result, in the document now (its bodies
    /// `current`), is taken by the volume it adds or removes (`own`, the
    /// file's change for it, against its state `target`): within
    /// [`history::UNSETTLED`] of the file's change it is, beyond
    /// [`history::DIFFERENT`] it is not (unless the changed faces' slack
    /// brings it within, [`crate::Importer::changed_faces`]); between them
    /// its faces decide
    /// ([`crate::Importer::geometric`], with the replay's bodies `before` it
    /// and the file's `states`), and where they cannot be asked, the
    /// volumes within [`history::CHANGE`]. Err: why it is not.
    ///
    /// `loose`: how far (relative, [`Sig::distance`]) the result came from
    /// its state where that is an approximation the item made itself
    /// ([`crate::introduced`]). Such a result is not taken by its volume
    /// alone: its faces are asked too, within [`history::UNSETTLED`] as
    /// well ([`faces_asked`]), and a main face off the file's beyond the
    /// geometric tolerance refuses it (mitcad#4830: a rounding 6.3e-5 off
    /// its state in a body of 8071 mm³, its ends at chamfered corners
    /// 0.1 mm off the file's, was taken by volume alone).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn change_check(
        &mut self,
        name: &str,
        own: Option<history::Change>,
        target: &[Sig],
        current: &[Sig],
        before: &[(BodyUid, K::Shape)],
        states: Option<States>,
        loose: Option<f64>,
    ) -> Result<Taken, String> {
        if let Some(states) = states {
            self.dump_item(name, before, states);
            if traces_difference(name) {
                self.trace_face_difference(name, states.after);
            }
        }
        let off = history::own_difference(own, target, current);
        let (Some(o), Some(change)) = (off, own) else {
            return Ok(Taken {
                off,
                faces: None,
                on_state: false,
            });
        };
        let unasked = Taken {
            off,
            faces: None,
            on_state: false,
        };
        if !faces_asked(o, loose) {
            return Ok(unasked);
        }
        if o <= history::UNSETTLED {
            // The volumes settle it; the faces are asked for their own
            // distances (no volume for them to account for: the file's
            // roundings stored as splines lie a thin layer off within any
            // tolerance, mitcad#138), on the bodies the volumes do not
            // settle alone ([`settled`]).
            let Some(loose) = loose else {
                return Ok(unasked);
            };
            return match states.and_then(|s| self.faces_verdict(name, before, s, 0.0, true)) {
                Some((Verdict::Differs(why), _)) => {
                    // (Its change is the file's: the operations it was
                    // measured against are its own, mitcad#5075.)
                    self.faces_refused = true;
                    Err(loosely_by_volume(loose, &why))
                }
                Some((Verdict::Agrees(why), on_state)) => Ok(Taken {
                    off,
                    faces: Some(why),
                    on_state,
                }),
                None => Ok(unasked),
            };
        }
        // How far its change is from the file's: as the faces each side
        // changed bound them, where the kernel tells (a face the change
        // left alone then adds none of its integration's noise: a loft's
        // spline face came out 0.3 mm³ different in two measures of one
        // shape, mitcad#235), less what the changed faces' edge tolerances
        // leave open; else by the bodies' volumes.
        let changed = states.and_then(|s| self.changed_faces(name, before, s));
        let volume = changed.map_or_else(|| change.difference_volume(current), |c| c.off());
        // Beyond DIFFERENT by the bodies' volumes, unless the changed faces'
        // edge tolerances leave the volumes that open: a stored rounding is
        // the file's approximation of its surface, its edges up to their
        // tolerance off its faces, and a boundary not closed by that much
        // has no exact volume (a rounding of a thread's crest whose edges
        // lie 2 um off its faces: its state removes 25.23 mm³ where the
        // rolling ball of its radius removes 20.6; a corner rounding of
        // 0.11 mm³ in the file, 0.14 in the replay, its faces' slack
        // 100 mm³, mitcad#235). The faces then decide.
        let open = changed
            .is_some_and(|c| volume <= history::DIFFERENT * c.ours.abs().max(c.theirs.abs()));
        if o > history::DIFFERENT && !open {
            return Err(crate::changes_otherwise(&change, current));
        }
        let verdict = states.and_then(|s| self.geometric(name, before, s, volume));
        // (Not on its state where an edge it added is wider than the
        // tolerance: its faces do not close there, [`closes_within`].)
        let widest = changed.and_then(|c| c.widest);
        if let Some((_, true)) = &verdict
            && !closes_within(widest)
        {
            trace!(
                "{name}: an edge it added has a tolerance of {:.3e} mm, wider than the geometric \
                 tolerance: its faces do not close on its state there",
                widest.unwrap_or_default()
            );
        }
        match verdict {
            Some((Verdict::Agrees(why), on_state)) => Ok(Taken {
                off,
                faces: Some(why),
                on_state: on_state && closes_within(widest),
            }),
            Some((Verdict::Differs(why), _)) => Err(format!(
                "{}; {why}",
                crate::changes_otherwise(&change, current)
            )),
            None if o <= history::CHANGE => Ok(Taken {
                off,
                faces: None,
                on_state: false,
            }),
            None => Err(crate::changes_otherwise(&change, current)),
        }
    }

    /// Whether the copies a pattern or mirror (`c`) made lie where the
    /// file's do (mitcad#6249), for a result the measures took: an error
    /// where the bodies' second moments change otherwise than the file's
    /// ([`copies_elsewhere`]) and the changed faces do not lie on the file's
    /// either. Asked with the result in the document, `before` the bodies
    /// before the item. Items that make no copies, and kernels or states
    /// that do not tell, pass.
    pub(crate) fn copies_check(
        &mut self,
        name: &str,
        c: &crate::Candidate,
        before: &[(BodyUid, K::Shape)],
        states: States,
    ) -> Result<(), String> {
        if !crate::ops::makes_copies(c) {
            return Ok(());
        }
        let kernel = self.doc.kernel();
        let sum = |shapes: &[K::Shape]| -> Option<[f64; 6]> {
            let mut total = [0.0; 6];
            for shape in shapes.iter().filter(|s| Sig::of(kernel, s).is_some()) {
                let moments = kernel.second_moments(shape).ok()?;
                for (t, m) in total.iter_mut().zip(moments) {
                    *t += m;
                }
            }
            Some(total)
        };
        let after: Vec<K::Shape> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape.clone())
            .collect();
        let start: Vec<K::Shape> = before.iter().map(|(_, s)| s.clone()).collect();
        let (Some(first), Some(last)) = (sum(&start), sum(&after)) else {
            return Ok(());
        };
        let mut state = |index: usize| -> Option<(usize, [f64; 6])> {
            let bodies = self.oracle.state(kernel, index).ok()?;
            let shapes: Vec<K::Shape> = bodies.iter().map(|(b, _)| b.shape.clone()).collect();
            Some((shapes.len(), sum(&shapes)?))
        };
        let reference = match states.before {
            Some(s) => state(s),
            None => Some((0, [0.0; 6])),
        };
        let (Some((_, reference)), Some((count, target))) = (reference, state(states.after)) else {
            return Ok(());
        };
        // (A state that keeps bodies the item merged counts them twice.)
        let solids = after
            .iter()
            .filter(|s| Sig::of(kernel, s).is_some())
            .count();
        if count != solids || !copies_elsewhere([first, last], [reference, target]) {
            return Ok(());
        }
        trace!(
            "{name}: the second moments change by another amount than the file's: {first:.4?} to \
             {last:.4?} against {reference:.4?} to {target:.4?}"
        );
        match self.faces_verdict(name, before, states, 0.0, true) {
            Some((Verdict::Agrees(_), _)) => Ok(()),
            Some((Verdict::Differs(why), _)) => {
                self.faces_refused = true;
                Err(format!("{COPIES_ELSEWHERE}: {why}"))
            }
            None => Err(COPIES_ELSEWHERE.to_owned()),
        }
    }

    /// The item's change and the file's as the faces each changed bound
    /// them ([`mitcad_model::Kernel::changed_volume`]): the replay's bodies
    /// `before` the item to the document's now, and the file's state the
    /// bodies before it stand for to its state; with the slack the changed
    /// faces' edges leave on both sides, mm³, and the widest edge the
    /// item's change added
    /// ([`mitcad_model::Kernel::changed_volume_and_widest_edge`], where the
    /// kernel tells). None where the kernel or a state cannot tell.
    fn changed_faces(
        &mut self,
        name: &str,
        before: &[(BodyUid, K::Shape)],
        states: States,
    ) -> Option<ChangedFaces> {
        let kernel = self.doc.kernel();
        let after: Vec<K::Shape> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape.clone())
            .collect();
        let ours_before: Vec<&K::Shape> = before.iter().map(|(_, s)| s).collect();
        let ours_after: Vec<&K::Shape> = after.iter().collect();
        let (ours, our_slack, widest) =
            match kernel.changed_volume_and_widest_edge(&ours_before, &ours_after) {
                Ok((volume, slack, widest)) => (volume, slack, Some(widest)),
                Err(KernelError::Unsupported(_)) => {
                    let (volume, slack) = kernel.changed_volume(&ours_before, &ours_after).ok()?;
                    (volume, slack, None)
                }
                Err(_) => return None,
            };
        let mut state = |index: usize| -> Option<Vec<K::Shape>> {
            let bodies = self.oracle.state(kernel, index).ok()?;
            Some(bodies.iter().map(|(b, _)| b.shape.clone()).collect())
        };
        let reference = match states.before {
            Some(s) => state(s)?,
            None => Vec::new(),
        };
        let target = state(states.after)?;
        let theirs_before: Vec<&K::Shape> = reference.iter().collect();
        let theirs_after: Vec<&K::Shape> = target.iter().collect();
        // (The file's widest edge only for the trace, beside the item's.)
        let (theirs, their_slack, their_widest) = match kernel
            .changed_volume_and_widest_edge(&theirs_before, &theirs_after)
        {
            Ok((volume, slack, widest)) => (volume, slack, Some(widest)),
            Err(KernelError::Unsupported(_)) => {
                let (volume, slack) = kernel.changed_volume(&theirs_before, &theirs_after).ok()?;
                (volume, slack, None)
            }
            Err(_) => return None,
        };
        // The widest edge the item's change added and the file's, NaN where
        // the kernel does not tell: an edge the geometry kernel widened to
        // cover a gap stays in the body, and a later boolean of that body
        // with a nearly coincident one, the final comparison's, spends its
        // time along it (mitcad#5280: the final plate's edges of 0.084 mm
        // and vertices of 0.168 mm against the file's 0.007 mm, the item
        // that left them not known).
        let mm = |w: Option<f64>| w.unwrap_or(f64::NAN);
        trace!(
            "{name}: by the faces each changed, {ours:.4} mm³ against the file's {theirs:.4} \
             (slack {our_slack:.4} and {their_slack:.4}); the widest edge it added {:.4} mm, \
             the file's {:.4} mm",
            mm(widest),
            mm(their_widest)
        );
        Some(ChangedFaces {
            ours,
            theirs,
            slack: our_slack + their_slack,
            widest,
        })
    }

    /// How the item at `at` in the report was taken by its change.
    pub(crate) fn record_taken(&mut self, at: usize, taken: Taken) {
        let item = &mut self.report.items[at];
        item.change_difference = taken.off;
        item.geometric_check = taken.faces;
    }

    /// The replay's bodies now, for [`crate::Importer::geometric`] (their
    /// shapes are shared, not copied).
    pub(crate) fn body_shapes(&self) -> Vec<(BodyUid, K::Shape)> {
        crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| (b.uid, b.shape.clone()))
            .collect()
    }

    /// For traces (`MITCAD_IMPORT_DUMP`, a folder, with
    /// `MITCAD_IMPORT_TRACE`): the bodies an item's result is checked with,
    /// each written as the kernel's B-rep data
    /// (`<number>-<item>.<which>.<n>.bin`, the number the trace's
    /// `item N: …` line gives it; read by DRAW's `binrestore`): the
    /// replay's bodies `before` it and now, and the file's states before
    /// and after it, so that the item's operation can be run again on the
    /// file's own state (mitcad#4865). Each definition checked writes them
    /// again: the files hold the last one checked, and `replay-after` is the
    /// document's bodies, which a definition evaluated ahead on a worker is
    /// not yet in; the bodies the item ends with are [`Self::dump_taken`]'s.
    /// Nothing is written without the variable; a body that cannot be
    /// written or a state not rebuilt is left out.
    pub(crate) fn dump_item(&mut self, name: &str, before: &[(BodyUid, K::Shape)], states: States) {
        let Some(dir) = dump_folder(name) else {
            return;
        };
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let kernel = self.doc.kernel();
        let mut state = |index: Option<usize>| -> Vec<K::Shape> {
            index
                .and_then(|i| self.oracle.state(kernel, i).ok())
                .map(|bodies| bodies.iter().map(|(b, _)| b.shape.clone()).collect())
                .unwrap_or_default()
        };
        let sets = [
            ("state-before", state(states.before)),
            ("state-after", state(Some(states.after))),
            (
                "replay-before",
                before.iter().map(|(_, s)| s.clone()).collect(),
            ),
            (
                "replay-after",
                crate::body_scope::bodies(self.doc)
                    .iter()
                    .map(|b| b.shape.clone())
                    .collect(),
            ),
        ];
        let stem = dump_stem(name);
        for (which, shapes) in &sets {
            dump_shapes(kernel, &dir, &stem, which, shapes);
        }
        trace!("{name}: its bodies written to {}", dir.display());
    }

    /// For traces ([`Self::dump_item`]'s folder): the bodies the item ends
    /// with, the document's once it is replayed, as
    /// `<number>-<item>.taken.<n>.bin`, written only for an item whose
    /// definitions were checked (its `state-after` files are there), so
    /// that the result taken can be set beside the file's state after it
    /// (mitcad#4933).
    pub(crate) fn dump_taken(&mut self, name: &str) {
        let Some(dir) = dump_folder(name) else {
            return;
        };
        let stem = dump_stem(name);
        if !dir.join(format!("{stem}.state-after.0.bin")).exists() {
            return;
        }
        let shapes: Vec<K::Shape> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape.clone())
            .collect();
        dump_shapes(self.doc.kernel(), &dir, &stem, "taken", &shapes);
        trace!(
            "{name}: the bodies it ends with written to {}",
            dir.display()
        );
    }

    /// The faces' verdict on the item's result (the document's bodies now)
    /// against its state: the result's new faces against the state, the
    /// state's against the result (`before`: the replay's bodies before the
    /// item, [`crate::Importer::body_shapes`]; `volume`: how far its change
    /// is from the file's, mm³, [`judge`]), with whether the result lies on
    /// its state by its faces, not even a corner patch off ([`lies_on`]).
    /// None when it cannot be told (a state not rebuilt, a kernel that does
    /// not list new faces, nothing to measure).
    pub(crate) fn geometric(
        &mut self,
        name: &str,
        before: &[(BodyUid, K::Shape)],
        states: States,
        volume: f64,
    ) -> Option<(Verdict, bool)> {
        self.faces_verdict(name, before, states, volume, false)
    }

    /// [`crate::Importer::geometric`]; for a result the volumes settle
    /// where `settled_by_volume` ([`settled`]: the faces on bodies the other side's
    /// item left as they were are not judged; whether it lies on its state
    /// still asks all of them).
    fn faces_verdict(
        &mut self,
        name: &str,
        before: &[(BodyUid, K::Shape)],
        states: States,
        volume: f64,
        settled_by_volume: bool,
    ) -> Option<(Verdict, bool)> {
        let clock = std::time::Instant::now();
        let kernel = self.doc.kernel();
        let measured = |uid: BodyUid, shape: &K::Shape| {
            Sig::of(kernel, shape).map(|sig| (Some(uid), sig, shape.clone()))
        };
        let before: Vec<Body<K::Shape>> =
            before.iter().filter_map(|(u, s)| measured(*u, s)).collect();
        let after: Vec<Body<K::Shape>> = crate::body_scope::bodies(self.doc)
            .iter()
            .filter_map(|b| measured(b.uid, b.shape))
            .collect();
        let mut state = |index: usize| -> Option<Vec<Body<K::Shape>>> {
            let bodies = self.oracle.state(kernel, index).ok()?;
            Some(
                bodies
                    .iter()
                    .map(|(b, sig)| (None, *sig, b.shape.clone()))
                    .collect(),
            )
        };
        let reference = match states.before {
            Some(s) => state(s)?,
            None => Vec::new(),
        };
        let target = state(states.after)?;
        let measured = measure(kernel, &before, &after, &reference, &target);
        let (ours, theirs) = match measured {
            Ok(m) => m,
            Err(e) => {
                trace!("{name}: no geometric check: {e}");
                return None;
            }
        };
        let verdict = if settled_by_volume {
            settled(&ours, &theirs)
        } else {
            judge(&ours, &theirs, volume)
        };
        if tracing() {
            // The new faces' area and the faces off (area:distance), the
            // largest first.
            let list = |faces: &[Deviation]| {
                let mut faces = faces.to_vec();
                faces.sort_by(|a, b| b.area.total_cmp(&a.area));
                let area: f64 = faces
                    .iter()
                    .filter(|f| f.largest.is_some())
                    .map(|f| f.area)
                    .sum();
                let off: Vec<String> = faces
                    .iter()
                    .filter(|f| f.off())
                    .map(|f| format!("{:.4}:{:.1e}", f.area, f.largest.unwrap_or(f64::NAN)))
                    .collect();
                format!(
                    "{} faces, {area:.4} mm², off [{}], span {:.4} mm³",
                    faces.len(),
                    off.join(" "),
                    Side::of(&faces).span
                )
            };
            trace!(
                "{name}: geometric check in {:.2} s, the change {volume:.4} mm³ off: {verdict:?}; \
                 its new faces: {}; the file's: {}",
                clock.elapsed().as_secs_f64(),
                list(&ours),
                list(&theirs)
            );
        }
        let on = lies_on(&ours, &theirs, verdict.as_ref());
        verdict.map(|v| (v, on))
    }

    /// Whether the item's result (the document's bodies now) is its state
    /// within the geometric tolerance by its faces: every face it made or
    /// changed lies on the state, every face the file's operation made or
    /// changed lies on the result, no corner patch off either, and the
    /// faces account for how far its change is from the file's (`own`, the
    /// file's change for it; `current`, the bodies' measures now), measured
    /// as [`crate::Importer::change_check`] measures it, as [`judge`] asks.
    /// For an extrusion that came within the tolerance of its state only
    /// approximately: no other set of regions can come closer then
    /// (mitcad#658). False where it cannot be told.
    pub(crate) fn faces_on_state(
        &mut self,
        name: &str,
        before: &[(BodyUid, K::Shape)],
        states: States,
        own: Option<&history::Change>,
        current: &[Sig],
    ) -> bool {
        let clock = std::time::Instant::now();
        let changed = self.changed_faces(name, before, states);
        let volume = match changed {
            Some(c) => c.off(),
            None => own.map_or(0.0, |o| o.difference_volume(current)),
        };
        let kernel = self.doc.kernel();
        let measured = |uid: BodyUid, shape: &K::Shape| {
            Sig::of(kernel, shape).map(|sig| (Some(uid), sig, shape.clone()))
        };
        let before: Vec<Body<K::Shape>> =
            before.iter().filter_map(|(u, s)| measured(*u, s)).collect();
        let after: Vec<Body<K::Shape>> = crate::body_scope::bodies(self.doc)
            .iter()
            .filter_map(|b| measured(b.uid, b.shape))
            .collect();
        let mut state = |index: usize| -> Option<Vec<Body<K::Shape>>> {
            let bodies = self.oracle.state(kernel, index).ok()?;
            Some(
                bodies
                    .iter()
                    .map(|(b, sig)| (None, *sig, b.shape.clone()))
                    .collect(),
            )
        };
        let reference = match states.before {
            Some(s) => state(s),
            None => Some(Vec::new()),
        };
        let (Some(reference), Some(target)) = (reference, state(states.after)) else {
            return false;
        };
        let Ok((ours, theirs)) = measure(kernel, &before, &after, &reference, &target) else {
            return false;
        };
        let verdict = judge(&ours, &theirs, volume);
        let agrees = lies_on(&ours, &theirs, verdict.as_ref())
            && closes_within(changed.and_then(|c| c.widest));
        trace!(
            "{name}: faces on its state within {} mm: {agrees}, the change {volume:.4} mm³ off: \
             {verdict:?} ({} and {} new faces, in {:.2} s)",
            tolerance(),
            ours.len(),
            theirs.len(),
            clock.elapsed().as_secs_f64()
        );
        agrees
    }

    /// For traces (`MITCAD_IMPORT_TRACE_MISS` with `MITCAD_IMPORT_TRACE`):
    /// where a result that is not the file's state differs from it, the
    /// first deviation in numbers. The faces the result made or changed
    /// (against the replay's bodies `before` it) that lie off the file's
    /// state `states.after`, and the faces the file's operation made or
    /// changed (against `states.before`) that lie off the result: each with
    /// its area, the largest distance of its points from the other side and
    /// the point where it is largest. The largest faces first, for
    /// [`MISS_TIME`] a side; the line says how many were left. (The caller
    /// leaves the trace's time out of the item's.)
    pub(crate) fn trace_miss(
        &mut self,
        name: &str,
        before: &[(BodyUid, K::Shape)],
        states: States,
    ) {
        if !tracing() || std::env::var_os("MITCAD_IMPORT_TRACE_MISS").is_none() {
            return;
        }
        let kernel = self.doc.kernel();
        let before: Vec<&K::Shape> = before.iter().map(|(_, s)| s).collect();
        let after: Vec<K::Shape> = crate::body_scope::bodies(self.doc)
            .iter()
            .map(|b| b.shape.clone())
            .collect();
        let mut state = |index: usize| -> Option<Vec<K::Shape>> {
            let bodies = self.oracle.state(kernel, index).ok()?;
            Some(bodies.iter().map(|(b, _)| b.shape.clone()).collect())
        };
        let reference = match states.before {
            Some(s) => state(s),
            None => Some(Vec::new()),
        };
        let (Some(reference), Some(target)) = (reference, state(states.after)) else {
            trace!("{name}: miss: the file's states were not rebuilt");
            return;
        };
        // Each new face of `shapes` (not in `old`) against the nearest of
        // `other` by the smallest distance of its points.
        let report = |whose: &str, old: &[&K::Shape], shapes: &[K::Shape], other: &[K::Shape]| {
            let mut lines = Vec::new();
            let mut faces: Vec<NewFace> = Vec::new();
            for shape in shapes {
                // (More points than the check's: a trace looks for where.)
                match kernel.new_faces(old, shape, 8 * POINTS) {
                    Ok(new) => faces.extend(new),
                    Err(_) => lines.push("new faces not listed".to_owned()),
                }
            }
            let area = faces.iter().fold(0.0, |sum, f| sum + f.area);
            faces.sort_by(|a, b| b.area.total_cmp(&a.area));
            let left = until_over(&faces, MISS_TIME, |f| {
                if f.points.is_empty() {
                    return;
                }
                // (The distance from the nearest body of the other side.)
                let mut best: Option<(f64, [f64; 3])> = None;
                for o in other {
                    let Ok(d) = kernel.boundary_distances(o, &f.points) else {
                        continue;
                    };
                    let (k, worst) = d
                        .iter()
                        .enumerate()
                        .map(|(k, &v)| (k, if v.is_nan() { f64::INFINITY } else { v }))
                        .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
                    if best.is_none_or(|(w, _)| worst < w) {
                        best = Some((worst, f.points[k]));
                    }
                }
                if let Some((worst, p)) = best.filter(|(w, _)| *w > tolerance()) {
                    lines.push(format!(
                        "{:.4} mm² {:.4} mm off at ({:.3}, {:.3}, {:.3})",
                        f.area, worst, p[0], p[1], p[2]
                    ));
                }
            });
            trace!(
                "{name}: miss: {whose} {} new faces ({area:.4} mm²; the {left} smallest not \
                 measured), {} off{}",
                faces.len(),
                lines.len(),
                if lines.is_empty() {
                    String::new()
                } else {
                    format!(": {}", lines.join("; "))
                }
            );
        };
        report("its", &before, &after, &target);
        let reference: Vec<&K::Shape> = reference.iter().collect();
        report("the file's", &reference, &target, &after);
        // The faces before it that each side changed or took away (area and a
        // point of each), to compare.
        let gone = |whose: &str, old: &[&K::Shape], new: &[K::Shape]| {
            let new: Vec<&K::Shape> = new.iter().collect();
            let mut lines = Vec::new();
            for shape in old {
                let Ok(faces) = kernel.new_faces(&new, shape, 1) else {
                    continue;
                };
                for f in faces {
                    let p = f.points.first().copied().unwrap_or([f64::NAN; 3]);
                    lines.push(format!(
                        "{:.4} mm² at ({:.3}, {:.3}, {:.3})",
                        f.area, p[0], p[1], p[2]
                    ));
                }
            }
            lines.sort();
            trace!(
                "{name}: miss: {whose} changed {} faces before it: {}",
                lines.len(),
                lines.join("; ")
            );
        };
        gone("it", &before, &after);
        gone("the file", &reference, &target);
    }
}

/// How long [`crate::Importer::trace_miss`] measures the new faces of one side: a
/// trace, which must not take the import's time. A pattern of 1077 copies
/// that missed its state had 2155 new faces against the file's 4298, each
/// measured on six bodies of up to 23430 faces: its one trace ran past 12
/// minutes and the design's check past its limit (mitcad#6282).
const MISS_TIME: std::time::Duration = std::time::Duration::from_secs(2);

/// Calls `measure` with one item after another until `time` is over, with
/// the first in any case; how many were left.
fn until_over<T>(items: &[T], time: std::time::Duration, mut measure: impl FnMut(&T)) -> usize {
    let started = std::time::Instant::now();
    for (k, item) in items.iter().enumerate() {
        if k > 0 && started.elapsed() >= time {
            return items.len() - k;
        }
        measure(item);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::testing::MockShape;

    #[test]
    fn the_dump_takes_the_items_named_or_every_item() {
        // (mitcad#5353: the designs test dumps the item it traces.)
        assert!(dumps_item(None, "Fillet2"));
        assert!(dumps_item(Some(" "), "Fillet2"));
        assert!(dumps_item(Some("Fillet1, Fillet2"), "Fillet2"));
        assert!(!dumps_item(Some("Fillet1,Fillet22"), "Fillet2"));
    }

    /// mitcad#6282: a missed pattern's trace measured thousands of faces.
    #[test]
    fn a_miss_trace_ends_when_its_time_is_over() {
        use std::time::Duration;
        let measured = |time: Duration| {
            let mut seen = Vec::new();
            let left = until_over(&[3, 2, 1], time, |v| seen.push(*v));
            (seen, left)
        };
        assert_eq!(measured(Duration::ZERO), (vec![3], 2));
        assert_eq!(measured(Duration::from_secs(3600)), (vec![3, 2, 1], 0));
        assert_eq!(until_over(&[] as &[i32], Duration::ZERO, |_| ()), 0);
    }

    #[test]
    fn a_final_pair_is_named_by_both_bodies() {
        // (mitcad#5505: the components' bodies of one design are often all
        // named Body1; the replay's body keeps their pairs apart.)
        assert_eq!(final_pair_stem("Body1", "F2.b0"), "final-Body1-F2_b0");
        assert_ne!(
            final_pair_stem("Body1", "F2.b0"),
            final_pair_stem("Body1", "F39.b0")
        );
    }

    fn face(area: f64, largest: f64) -> Deviation {
        Deviation {
            area,
            largest: Some(largest),
            alone: false,
        }
    }

    /// A face on a body the other side's item left as it was.
    fn stray(area: f64, largest: f64) -> Deviation {
        Deviation {
            alone: true,
            ..face(area, largest)
        }
    }

    #[test]
    fn main_faces_decide() {
        // An approximation layer: every face within the tolerance.
        let ours = [face(10.0, 1e-4), face(4.0, 0.0)];
        let theirs = [face(10.0, 2e-4), face(4.0, 1e-5)];
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Agrees(_))
        ));
        // Corner patches off, the rounding on the file's.
        let ours = [face(100.0, 0.001), face(2.0, 0.04), face(2.0, 0.05)];
        let theirs = [face(100.0, 0.002), face(1.5, 0.03), face(1.5, 0.03)];
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Agrees(_))
        ));
        // A wrong rounding: its main face off.
        let ours = [face(100.0, 0.15), face(2.0, 0.0)];
        let theirs = [face(100.0, 0.15), face(2.0, 0.0)];
        match judge(&ours, &theirs, 0.0) {
            Some(Verdict::Differs(why)) => assert!(why.contains("0.150 mm"), "{why}"),
            v => panic!("{v:?}"),
        }
        // A rounding the result lacks: only the file's faces show it.
        let ours = [face(100.0, 0.0)];
        let theirs = [face(100.0, 0.0), face(30.0, 0.4)];
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Differs(_))
        ));
        // Many small faces off add up to a main part.
        let mut ours: Vec<Deviation> = (0..100).map(|_| face(1.0, 0.05)).collect();
        ours.push(face(1000.0, 0.0));
        assert!(matches!(judge(&ours, &[], 0.0), Some(Verdict::Differs(_))));
        // An extrusion's wall 0.1 mm off: 9 % of the new area in one face,
        // although together with the file's side the faces off hold less
        // than a tenth (mitcad#138's first traces accepted it).
        let ours = [
            face(425.6, 0.0),
            face(138.7, 0.0),
            face(138.7, 0.0),
            face(74.1, 0.1),
            face(20.7, 0.0),
            face(20.0, 0.0),
            face(7.8, 0.0),
            face(7.2, 0.0),
        ];
        let theirs = [face(425.6, 0.0), face(138.7, 0.0), face(74.1, 0.1)];
        match judge(&ours, &theirs, 0.0) {
            Some(Verdict::Differs(why)) => assert!(why.contains("0.100 mm"), "{why}"),
            v => panic!("{v:?}"),
        }
        // Every point measured on the faces, but the bodies 1.4 mm³ apart:
        // a part of a face the points missed (a face of 40 mm² 0.001 mm
        // off holds 0.04 mm³, twice that may pass).
        let ours = [face(60.0, 0.0), face(40.0, 0.0)];
        let theirs = [face(60.0, 0.0), face(40.0, 0.001)];
        assert!(matches!(
            judge(&ours, &theirs, 0.05),
            Some(Verdict::Agrees(_))
        ));
        assert!(matches!(
            judge(&ours, &theirs, 0.15),
            Some(Verdict::Differs(_))
        ));
        match judge(&ours, &theirs, 1.4) {
            Some(Verdict::Differs(why)) => assert!(why.contains("1.4000 mm³"), "{why}"),
            v => panic!("{v:?}"),
        }
        // A corner patch small enough but too far off: another corner (a
        // rounding whose file corner lay 2.5 mm off), and the cap's edge.
        let ours = [face(400.0, 0.0), face(2.0, 0.0)];
        let theirs = [face(400.0, 0.0), face(2.4, 2.5)];
        match judge(&ours, &theirs, 0.0) {
            Some(Verdict::Differs(why)) => assert!(why.contains("2.500 mm"), "{why}"),
            v => panic!("{v:?}"),
        }
        let theirs = [face(400.0, 0.0), face(2.4, 0.25)];
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Agrees(_))
        ));
        // A face that could not be measured counts as off.
        let ours = [face(10.0, f64::INFINITY)];
        assert!(matches!(judge(&ours, &[], 0.0), Some(Verdict::Differs(_))));
        // Faces too thin for points do not count; nothing to measure.
        let thin = Deviation {
            area: 1.0,
            largest: None,
            alone: false,
        };
        assert_eq!(judge(&[thin], &[], 0.0), None);
        assert_eq!(judge(&[], &[], 0.0), None);
    }

    /// A kernel whose shapes' faces are given by name in their history
    /// (`a,b:2,c`, with the area after a colon, else 10 mm²): a face is new
    /// where `before` has no face of that name. Its points lie on the faces
    /// of the same name; on a face whose name differs only by a leading
    /// `x` (the same face built otherwise) they lie a hundredth of a
    /// millimetre off for each letter of the name; else 1 mm off.
    struct Faces;

    fn stem(name: &str) -> &str {
        name.split(':').next().unwrap_or("").trim_start_matches('x')
    }

    fn point(name: &str) -> [f64; 3] {
        let n = stem(name)
            .bytes()
            .fold(0u64, |h, b| h.wrapping_mul(31) + u64::from(b));
        let other = if name.starts_with('x') { 1.0 } else { 0.0 };
        [(n % 1_000_000) as f64, other, 0.0]
    }

    fn names(shape: &MockShape) -> Vec<&str> {
        shape.history.split(',').filter(|s| !s.is_empty()).collect()
    }

    fn area(name: &str) -> f64 {
        name.split(':')
            .nth(1)
            .and_then(|a| a.parse().ok())
            .unwrap_or(10.0)
    }

    fn shape(faces: &str) -> MockShape {
        MockShape {
            history: faces.to_owned(),
            faces: Vec::new(),
            edges: Vec::new(),
            bounds: None,
            parts: Vec::new(),
            prisms: Vec::new(),
        }
    }

    impl Kernel for Faces {
        type Shape = MockShape;

        fn extrude(&self, _: &mitcad_model::ExtrudeSpec<'_>) -> Result<MockShape, KernelError> {
            Err(KernelError::Unsupported("extrude"))
        }

        fn solids(&self, shape: &MockShape) -> Result<Vec<MockShape>, KernelError> {
            Ok(vec![shape.clone()])
        }

        fn boolean(
            &self,
            _: mitcad_model::BooleanOp,
            _: &[&MockShape],
            _: &MockShape,
        ) -> Result<mitcad_model::BooleanOutput<MockShape>, KernelError> {
            Err(KernelError::Unsupported("boolean"))
        }

        fn fillet(
            &self,
            _: mitcad_model::FeatureUid,
            _: &MockShape,
            _: &[mitcad_model::FilletSet<'_>],
            _: bool,
        ) -> Result<MockShape, KernelError> {
            Err(KernelError::Unsupported("fillet"))
        }

        fn count_edges(&self, _: &MockShape, _: &mitcad_model::EdgeName) -> usize {
            0
        }

        fn new_faces(
            &self,
            before: &[&MockShape],
            after: &MockShape,
            count: usize,
        ) -> Result<Vec<NewFace>, KernelError> {
            Ok(names(after)
                .into_iter()
                .filter(|n| !before.iter().any(|b| names(b).contains(n)))
                .map(|n| NewFace {
                    area: area(n),
                    points: vec![point(n); count.min(3)],
                })
                .collect())
        }

        fn boundary_distances(
            &self,
            shape: &MockShape,
            points: &[[f64; 3]],
        ) -> Result<Vec<f64>, KernelError> {
            Ok(points
                .iter()
                .map(|p| {
                    let faces = names(shape);
                    if faces.iter().any(|n| point(n) == *p) {
                        0.0
                    } else if let Some(n) = faces.iter().find(|n| point(n)[0] == p[0]) {
                        stem(n).len() as f64 / 100.0
                    } else {
                        1.0
                    }
                })
                .collect())
        }
    }

    fn uid(index: u32) -> BodyUid {
        BodyUid {
            feature: mitcad_model::FeatureUid(1),
            index,
        }
    }

    fn body(index: Option<u32>, volume: f64, faces: &str) -> Body<MockShape> {
        let shape = shape(faces);
        (
            index.map(uid),
            Sig {
                volume,
                area: 1.0,
                center: [0.0; 3],
                faces: names(&shape).len(),
            },
            shape,
        )
    }

    #[test]
    fn measures_the_new_faces_of_both_sides() {
        // The replay rounds the block's edge; the file's state has the same
        // rounding, with a corner of its own.
        let before = [body(Some(1), 100.0, "top:50,side:50,end")];
        let after = [body(
            Some(1),
            99.0,
            "top1:45,side1:45,end,round:20,corner:1",
        )];
        let reference = [body(None, 100.0, "top:50,side:50,end")];
        let target = [body(None, 99.01, "top1:45,side1:45,end,round:20,xcorner:1")];
        let (ours, theirs) =
            measure(&Faces, &before, &after, &reference, &target).expect("measured");
        // The new faces: top1, side1 and round on the other side's; the
        // corners 0.06 mm off each other.
        for side in [&ours, &theirs] {
            assert_eq!(side.len(), 4);
            let off: Vec<_> = side.iter().filter(|d| d.off()).collect();
            assert_eq!(off.len(), 1);
            assert!((off[0].largest.unwrap() - 0.06).abs() < 1e-12);
        }
        // The corner is small next to the rest: the result agrees.
        match judge(&ours, &theirs, 0.0) {
            Some(Verdict::Agrees(why)) => assert!(why.contains("corner"), "{why}"),
            v => panic!("{v:?}"),
        }

        // A body the item leaves as it is has no new faces.
        let before = [body(Some(1), 100.0, "a,b"), body(Some(2), 50.0, "c,d")];
        let after = [
            body(Some(1), 100.0, "a,b"),
            body(Some(2), 49.0, "c,xbigface"),
        ];
        let reference = [body(None, 100.0, "a,b"), body(None, 50.0, "c,d")];
        let target = [body(None, 100.0, "a,b"), body(None, 49.2, "c,bigface")];
        let (ours, theirs) =
            measure(&Faces, &before, &after, &reference, &target).expect("measured");
        assert_eq!(ours.len(), 1);
        // (Its main face off settles it: the file's are not measured.)
        assert!(theirs.is_empty());
        match judge(&ours, &theirs, 0.0) {
            Some(Verdict::Differs(why)) => assert!(why.contains("0.070 mm"), "{why}"),
            v => panic!("{v:?}"),
        }
    }

    #[test]
    fn no_corner_patch_where_the_file_changes_nothing() {
        // A guessed rounding on a body the file's item leaves as it was
        // (mitcad#343): the faces it trims lie on the file's, its blend of
        // 18.7 mm² 0.045 mm off, 1.3 % of the new area. That is no corner
        // patch: the file has no rounding there to differ from.
        let ours = [
            stray(800.0, 0.0),
            stray(500.0, 0.0),
            stray(100.0, 0.0),
            stray(18.7, 0.045),
        ];
        match judge(&ours, &[], 0.53) {
            Some(Verdict::Differs(why)) => assert!(why.contains("leaves as it was"), "{why}"),
            v => panic!("{v:?}"),
        }
        // Rebuilt within the tolerance, such a body is the file's.
        let ours = [stray(800.0, 0.005), stray(500.0, 0.0)];
        assert!(matches!(judge(&ours, &[], 0.0), Some(Verdict::Agrees(_))));
        // The same patch on a body both sides changed stays a corner.
        let ours = [face(800.0, 0.0), face(500.0, 0.0), face(18.7, 0.045)];
        let theirs = [face(800.0, 0.0), face(500.0, 0.0), face(18.0, 0.04)];
        assert!(matches!(
            judge(&ours, &theirs, 0.53),
            Some(Verdict::Agrees(_))
        ));
        // The file's face off on a body the result left as it was: a part
        // of the file's change the result lacks.
        let theirs = [face(800.0, 0.0), stray(5.0, 0.04)];
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Differs(_))
        ));
    }

    #[test]
    fn a_body_the_file_leaves_is_measured_alone() {
        // The replay rounds an edge of body 1 and a corner of body 2; the
        // file's item changes body 2 only.
        let before = [
            body(Some(1), 100.0, "a:400,b:300,edge:20"),
            body(Some(2), 50.0, "c:100,d:100"),
        ];
        let after = [
            body(Some(1), 99.9, "xa:400,xb:300,xedge:5"),
            body(Some(2), 49.01, "c:100,round:60,xcorner:1"),
        ];
        let reference = [
            body(None, 100.0, "a:400,b:300,edge:20"),
            body(None, 50.0, "c:100,d:100"),
        ];
        let target = [
            body(None, 100.0, "a:400,b:300,edge:20"),
            body(None, 49.0, "c:100,round:60,corner:1"),
        ];
        let (ours, theirs) =
            measure(&Faces, &before, &after, &reference, &target).expect("measured");
        // Body 1's faces against the file's body 1, alone; its trimmed
        // faces on the file's, its blend 0.04 mm off.
        let alone: Vec<_> = ours.iter().filter(|d| d.alone).collect();
        assert_eq!(alone.len(), 3);
        assert_eq!(alone.iter().filter(|d| d.off()).count(), 1);
        // (That settles it: the file's are not measured.)
        assert!(theirs.is_empty());
        match judge(&ours, &theirs, 0.1) {
            Some(Verdict::Differs(why)) => assert!(why.contains("leaves as it was"), "{why}"),
            v => panic!("{v:?}"),
        }
        // Without the rounding on body 1 the corner of body 2 is a corner.
        let after = [
            body(Some(1), 100.0, "a:400,b:300,edge:20"),
            body(Some(2), 49.01, "c:100,round:60,xcorner:1"),
        ];
        let (ours, theirs) =
            measure(&Faces, &before, &after, &reference, &target).expect("measured");
        assert!(ours.iter().chain(&theirs).all(|d| !d.alone));
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Agrees(_))
        ));
    }

    #[test]
    fn measuring_stops_at_a_main_face_off() {
        // The largest face is measured first; off, it settles the result,
        // and the faces after it are not measured (they count as on).
        let before = [body(Some(1), 100.0, "a")];
        let after = [body(Some(1), 99.0, "xbig:100,small1:1,small2:1")];
        let reference = [body(None, 100.0, "a")];
        let target = [body(None, 99.5, "big:100,xsmall1:1,xsmall2:1")];
        let (ours, theirs) =
            measure(&Faces, &before, &after, &reference, &target).expect("measured");
        assert!(theirs.is_empty());
        assert_eq!(ours.len(), 3);
        assert_eq!(ours[0].area, 100.0);
        assert!(ours[0].off());
        assert!(ours[1..].iter().all(|d| d.largest == Some(0.0)));
    }

    #[test]
    fn changed_bodies_pair_each_once() {
        let a = [body(Some(1), 10.0, "a"), body(Some(2), 10.0, "a")];
        let b = [body(Some(1), 10.0, "a")];
        let c = changed(&a, &b);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].0, Some(uid(2)));
        // The file's bodies have no uids: the same solid is enough.
        let a = [body(None, 10.0, "a"), body(None, 20.0, "b")];
        let b = [body(None, 20.0, "b")];
        assert_eq!(changed(&a, &b).len(), 1);
    }

    #[test]
    fn the_face_distance_is_the_imports_geometric_tolerance() {
        // A main face 5 µm off the file's: within the default 0.01 mm.
        let ours = [face(100.0, 0.005), face(2.0, 0.0)];
        let theirs = [face(100.0, 0.005)];
        assert!(matches!(
            judge(&ours, &theirs, 0.5),
            Some(Verdict::Agrees(why)) if why.contains("0.01 mm")
        ));
        // With a tolerance of 1e-3 mm it is off.
        let _tight = crate::refs::GeometricTolerance::set(1e-3);
        assert!(matches!(
            judge(&ours, &theirs, 0.5),
            Some(Verdict::Differs(why)) if why.contains("0.001 mm")
        ));
    }

    /// A result evaluated ahead goes into the document before its change
    /// check wherever its faces are asked, a loose match within UNSETTLED by
    /// volume too (mitcad#4959: a rounding 1.9e-5 off its state, its change
    /// the file's by volume, was measured without its faces in the document,
    /// not settled by them, and the import waited 60 s on another
    /// definition before taking it).
    #[test]
    fn a_result_evaluated_ahead_goes_in_where_its_faces_are_asked() {
        let within = Some(0.0);
        let rel = history::RELATIVE;
        let loose = crate::loose_distance(Some(1.9e-5), 0.0, rel);
        assert_eq!(loose, Some(1.9e-5));
        assert!(crate::faces_asked_ahead(within, loose));
        assert!(crate::faces_asked_ahead(
            Some(0.2 * history::UNSETTLED),
            loose
        ));
        assert!(crate::faces_asked_ahead(
            Some(2.0 * history::UNSETTLED),
            None
        ));
        // Exact, or as close as the bodies before it: taken by volume, it
        // stays on its worker until it is taken.
        let exact = crate::loose_distance(Some(5e-6), 0.0, rel);
        assert!(!crate::faces_asked_ahead(within, exact));
        let carried = crate::loose_distance(Some(1.9e-5), 1.5e-5, rel);
        assert!(!crate::faces_asked_ahead(within, carried));
        // No change to measure: nothing asked.
        assert!(!crate::faces_asked_ahead(None, loose));
    }

    #[test]
    fn a_result_taken_loosely_by_volume_is_measured_by_its_faces() {
        // A rounding whose change is the file's within UNSETTLED by volume
        // (mitcad#4830): an exact result, or one as close as the bodies
        // before it were, is taken by volume; one the item itself made only
        // loosely (6.3e-5 off its state) has its faces asked.
        let off = 0.2 * history::UNSETTLED;
        assert!(!faces_asked(off, None));
        assert!(faces_asked(off, Some(6.3e-5)));
        assert!(faces_asked(2.0 * history::UNSETTLED, None));
        let rel = history::RELATIVE;
        assert_eq!(crate::loose_distance(Some(6.3e-5), 0.0, rel), Some(6.3e-5));
        // (mitcad#4959: 1.9e-5 off its state, not exact.)
        assert_eq!(crate::loose_distance(Some(1.9e-5), 0.0, rel), Some(1.9e-5));
        assert_eq!(crate::loose_distance(Some(5e-6), 0.0, rel), None);
        assert_eq!(crate::loose_distance(Some(6.3e-5), 5e-5, rel), None);
        assert_eq!(crate::loose_distance(None, 0.0, rel), None);
        // An item that follows MitCad's own rule for its surfaces (a loft
        // along rails, its volume 0.24 % off the file's) keeps the volume
        // rule: its faces differ from the file's by design.
        let conventions = history::CONVENTIONS;
        assert_eq!(crate::loose_distance(Some(2.4e-3), 0.0, conventions), None);
        // Asked without a volume to account for (the volumes settled it):
        // its main faces on the file's, its end at a corner 0.1 mm off,
        // agree (the file's corners are approximations of its own)...
        let ours = [face(102.0, 0.0), face(48.4, 0.0), face(1.5, 0.1)];
        let theirs = [face(102.2, 0.0), face(48.7, 0.0), face(1.1, 0.1)];
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Agrees(why)) if why.contains("corner")
        ));
        // ...a main face 0.1 mm off refuses it, in words.
        let ours = [face(102.0, 0.1), face(48.4, 0.0), face(1.5, 0.0)];
        match judge(&ours, &theirs, 0.0) {
            Some(Verdict::Differs(why)) => {
                let text = loosely_by_volume(6.3e-5, &why);
                assert!(text.contains("by volume only (0.0063 % off)"), "{text}");
                assert!(text.contains("0.100 mm off"), "{text}");
            }
            v => panic!("{v:?}"),
        }
        // One of the file's faces 4.3 mm off on a body the replay's item
        // left as it was, the volumes 0.001 % apart: the volumes settle
        // that body, the faces the item made decide (a revolve, a thread
        // and roundings refused so, mitcad#4830)...
        let ours = [face(102.0, 0.0), face(48.4, 0.0)];
        let theirs = [face(102.2, 0.0), face(48.7, 0.0), stray(8.0, 4.254)];
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Differs(_))
        ));
        assert!(matches!(settled(&ours, &theirs), Some(Verdict::Agrees(_))));
        assert!(!lies_on(&ours, &theirs, settled(&ours, &theirs).as_ref()));
        // ...its own main face off still refuses it, and nothing else to
        // measure leaves it to the volumes.
        let ours = [face(102.0, 0.1), face(48.4, 0.0)];
        assert!(matches!(settled(&ours, &theirs), Some(Verdict::Differs(_))));
        assert_eq!(settled(&[stray(5.0, 1.0)], &[stray(5.0, 1.0)]), None);
    }

    /// A result on its state by its faces (mitcad#4841: a fillet or chamfer
    /// that does is taken without a closer definition looked for): every
    /// new face of each side within the tolerance. Corner patches off agree
    /// but do not lie on it; faces that differ neither.
    #[test]
    fn on_its_state_only_with_no_face_off() {
        let lies = |ours: &[Deviation], theirs: &[Deviation]| {
            lies_on(ours, theirs, judge(ours, theirs, 0.0).as_ref())
        };
        // A chamfer's 23 new faces each side within the tolerance.
        let ours = [face(380.0, 0.004), face(10.0, 0.0), face(6.0, 0.002)];
        let theirs = [face(380.0, 0.004), face(10.0, 0.001), face(6.0, 0.0)];
        assert!(lies(&ours, &theirs));
        // A rounding's corner patches 0.04 mm off: it agrees, but is not on
        // its state.
        let ours = [face(160.0, 0.001), face(2.6, 0.02), face(0.7, 0.04)];
        let theirs = [face(160.0, 0.002), face(2.4, 0.03)];
        assert!(matches!(
            judge(&ours, &theirs, 0.0),
            Some(Verdict::Agrees(_))
        ));
        assert!(!lies(&ours, &theirs));
        // A main face off: it differs.
        let ours = [face(100.0, 0.15)];
        assert!(!lies(&ours, &ours));
        // No verdict: nothing measured.
        assert!(!lies_on(&[], &[], None));
    }

    /// A result evaluated ahead, on a worker, is taken into the document
    /// before its faces are asked (mitcad#4965; a loose match within
    /// UNSETTLED by volume too, mitcad#4959): they are measured on the
    /// document's bodies, which a result still on its worker left as they
    /// were before the item.
    #[test]
    fn a_result_evaluated_ahead_is_in_the_document_before_its_faces_are_asked() {
        let taken_in = crate::taken_in_before_its_check;
        // The reported rounding: its change the file's (0.0000 mm³ off) but
        // 9.9e-5 off its state, a difference of its own: its faces are
        // asked (mitcad#4830), so it is taken in first.
        assert!(taken_in(true, Some(0.0), Some(9.9e-5)));
        // A change the volumes do not settle: as before.
        assert!(taken_in(true, Some(2.0 * history::UNSETTLED), None));
        // The volumes settle it and it is its state: its faces are not
        // asked, it stays on its worker until it is taken.
        assert!(!taken_in(true, Some(0.2 * history::UNSETTLED), None));
        // No change of the file's to compare with: nothing asked.
        assert!(!taken_in(true, None, Some(9.9e-5)));
        // Evaluated in the document: in it already.
        assert!(!taken_in(false, Some(0.0), Some(9.9e-5)));
        // What its faces said while it was still on its worker: none of its
        // own, and the file's 137 new faces measured against the bodies
        // before it, one of 62.8 mm² 0.41 mm off on a body the replay's
        // item had not changed. The rule without the faces on such bodies
        // has nothing to judge (no verdict: never on its state, mitcad#4841),
        // the rule with them refused it (bundle-dev-895: the item fell back).
        let theirs = [stray(4803.7, 0.0), stray(62.8, 0.413)];
        assert_eq!(settled(&[], &theirs), None);
        assert!(matches!(
            judge(&[], &theirs, 0.0),
            Some(Verdict::Differs(_))
        ));
        // In the document, its 131 new faces and the file's 137 lie on each
        // other but at their corners (10 of its faces, 0.3 % of their area,
        // up to 0.139 mm off): it agrees, and as its corners are off, a
        // closer definition is still looked for (mitcad#4841).
        let ours = [
            face(4850.0, 0.004),
            face(5.24, 0.079),
            face(1.99, 0.139),
            face(1.99, 0.139),
            face(1.61, 0.012),
        ];
        let theirs = [
            face(4850.0, 0.004),
            face(5.74, 0.072),
            face(1.91, 0.114),
            face(1.91, 0.114),
        ];
        let verdict = settled(&ours, &theirs);
        assert!(
            matches!(&verdict, Some(Verdict::Agrees(why)) if why.contains("corner")),
            "{verdict:?}"
        );
        assert!(!lies_on(&ours, &theirs, verdict.as_ref()));
    }

    /// The dump's files carry the trace's item number, so that items of
    /// one name in different components keep their own (mitcad#4933).
    #[test]
    fn dump_names_carry_the_item_number() {
        set_dump_item(Some(38));
        assert_eq!(dump_stem("Fillet11"), "38-Fillet11");
        assert_eq!(dump_stem("Fillet 11 (1)"), "38-Fillet_11__1_");
        set_dump_item(None);
        assert_eq!(dump_stem("Fillet11"), "Fillet11");
    }

    /// The faces a result added close within the geometric tolerance only
    /// where none of their edges is wider (mitcad#4837: a lid's last
    /// rounding with an edge of 1.67 mm tolerance at its end, its new faces
    /// each within 0.01 mm of the file's, is not on its state); the
    /// micrometres of a walked or stored face's edges are; where the kernel
    /// does not tell, nothing is held against the result. And the change
    /// beyond its slack.
    #[test]
    fn faces_close_only_without_a_widened_edge() {
        assert!(closes_within(Some(1.0e-7)));
        assert!(closes_within(Some(2.08e-3)));
        assert!(closes_within(Some(tolerance())));
        assert!(!closes_within(Some(1.67)));
        assert!(!closes_within(Some(0.011)));
        assert!(closes_within(None));
        let changed = ChangedFaces {
            ours: -51.4797,
            theirs: -50.1935,
            slack: 13.8197,
            widest: Some(1.67),
        };
        assert_eq!(changed.off(), 0.0);
        let changed = ChangedFaces {
            slack: 0.5,
            ..changed
        };
        assert!((changed.off() - 0.7862).abs() < 1e-9);
    }

    /// A symmetric pattern's holes with half their spacing keep the volume,
    /// the area and the centre of the file's body: the second moments tell
    /// (mitcad#6249, the reported design: 9 holes over 160 mm, 17.5 mm
    /// apart, placed 8.75 mm apart).
    #[test]
    fn copies_at_half_their_spacing_lie_elsewhere() {
        // A bar of 48 000 mm3 along z, less holes of 88 mm3 at `spacing`.
        let bar = |holes: i32, spacing: f64| {
            let mut m = [2.0e7, 5.0e6, 48_000.0 * 160.0 * 160.0 / 12.0, 0.0, 0.0, 0.0];
            for k in -(holes / 2)..=holes / 2 {
                let z = f64::from(k) * spacing;
                for (m, by) in m
                    .iter_mut()
                    .zip([4.5e4, 3.6e3, 88.0 * z * z, 0.0, 0.0, 0.0])
                {
                    *m -= by;
                }
            }
            m
        };
        let start = bar(1, 0.0);
        let file = [start, bar(9, 17.5)];
        assert!(copies_elsewhere([start, bar(9, 8.75)], file));
        assert!(!copies_elsewhere(file, file));
        // Within the change's tolerance, and a difference carried from
        // before the item, which its change does not hold.
        assert!(!copies_elsewhere([start, bar(9, 17.51)], file));
        let carried = |m: [f64; 6]| m.map(|v| v * 1.000_01);
        assert!(!copies_elsewhere([carried(start), carried(file[1])], file));
        // Rounding alone is no change.
        let rounded = start.map(|v| v * (1.0 + 1e-13));
        assert!(!copies_elsewhere([start, rounded], [start, start]));
    }
}
