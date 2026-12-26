// SPDX-License-Identifier: MIT
//! Trim, Break and Split at Point of an open Fit Point Spline whose tangent
//! handles are constrained or dimensioned (mitcad#6891, found with GitHub
//! mitcad/Mitcad#1920). The pieces are splines by control points, which have
//! no handles: what names one goes, told in a note, and the pieces keep the
//! shape.

use mitcad_model_base::notice::FeatureError;

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist, dot, norm};
use crate::ids::FeatureUid;
use crate::modify::{BreakAt, BreakMode};
use crate::parameters::Parameters;
use crate::spline_handles::{HandleRef, HandleTo, handle_vector};
use crate::spline_tangents::HandleSide::{After, Before};
use crate::values::ValueInput;

/// The spline runs from left to right through these.
const FIT: [P2; 4] = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]];

const ONE_WENT: &str = "a constraint or dimension on a tangent handle of the cut spline was \
                        removed: its pieces are splines by control points, which have no \
                        tangent handles";
const TWO_WENT: &str = "2 constraints or dimensions on tangent handles of the cut spline were \
                        removed: its pieces are splines by control points, which have no \
                        tangent handles";

/// What holds the spline's handles.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Held {
    /// Horizontal on the first point's handle.
    First,
    /// Horizontal on the last point's handle.
    Last,
    /// Horizontal on an inner point's handle.
    Inner,
    /// Horizontal on the first point's handle, a length on the last's.
    Both,
    /// The two ends' handles parallel.
    EndToEnd,
    /// The first point's handle as long as a line.
    AsLongAsALine,
    /// The first point's handle with its tip at a point.
    Tip,
}

const ALL: [Held; 7] = [
    Held::First,
    Held::Last,
    Held::Inner,
    Held::Both,
    Held::EndToEnd,
    Held::AsLongAsALine,
    Held::Tip,
];

/// How the spline is cut.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cut {
    TrimStart,
    TrimEnd,
    TrimMiddle,
    Break,
    Split,
}

const CUTS: [Cut; 5] = [
    Cut::TrimStart,
    Cut::TrimEnd,
    Cut::TrimMiddle,
    Cut::Break,
    Cut::Split,
];

impl Cut {
    /// The upright lines that cross the spline.
    fn lines(self) -> &'static [f64] {
        match self {
            Self::TrimStart | Self::TrimEnd => &[15.0],
            Self::TrimMiddle | Self::Break => &[13.0, 17.0],
            Self::Split => &[],
        }
    }

    /// The part of the spline the cut takes away.
    fn gone(self) -> Option<(f64, f64)> {
        match self {
            Self::TrimStart => Some((f64::NEG_INFINITY, 15.0)),
            Self::TrimEnd => Some((15.0, f64::INFINITY)),
            Self::TrimMiddle => Some((13.0, 17.0)),
            Self::Break | Self::Split => None,
        }
    }

    fn pieces(self) -> usize {
        match self {
            Self::TrimStart | Self::TrimEnd => 1,
            Self::TrimMiddle | Self::Split => 2,
            Self::Break => 3,
        }
    }

    fn apply(self, edit: &mut SketchEdit<'_>, spline: EntityUid) {
        match self {
            Self::TrimStart => edit.trim(spline, FIT[1]).unwrap(),
            Self::TrimEnd => edit.trim(spline, FIT[2]).unwrap(),
            Self::TrimMiddle => edit.trim(spline, [15.0, 5.0]).unwrap(),
            Self::Break | Self::Split => {
                let mode = if self == Self::Break {
                    BreakMode::Crossings
                } else {
                    BreakMode::Point
                };
                let pieces = edit
                    .break_curve(spline, BreakAt::At([15.0, 5.0]), mode)
                    .unwrap();
                assert_eq!(pieces.len(), self.pieces());
            }
        }
    }
}

fn line(edit: &mut SketchEdit<'_>, a: P2, b: P2) -> EntityUid {
    let (start, end) = (edit.add_point(a), edit.add_point(b));
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

fn spline(edit: &mut SketchEdit<'_>, places: &[P2]) -> (EntityUid, Vec<EntityUid>) {
    let points: Vec<EntityUid> = places.iter().map(|p| edit.add_point(*p)).collect();
    let id = edit.add_curve(EntityKind::FittedSpline {
        points: points.clone(),
        closed: false,
        tangents: Vec::new(),
    });
    (id, points)
}

/// Adds the constraints and dimensions of `held` on the spline `curve`
/// through `points`.
fn hold(
    edit: &mut SketchEdit<'_>,
    held: Held,
    curve: EntityUid,
    points: &[EntityUid],
) -> Vec<ConstraintUid> {
    let handle = |i: usize, side| HandleRef {
        curve,
        point: points[i],
        side,
    };
    let (first, last) = (handle(0, After), handle(3, Before));
    let level = |handle| ConstraintKind::HandleHorizontal { handle };
    match held {
        Held::First => vec![edit.add_constraint(level(first))],
        Held::Last => vec![edit.add_constraint(level(last))],
        Held::Inner => vec![edit.add_constraint(level(handle(1, After)))],
        Held::Both => vec![
            edit.add_constraint(level(first)),
            edit.add_dimension(
                DimensionKind::HandleLength { handle: last },
                Some(&ValueInput::Number(5.0)),
                false,
                None,
            )
            .unwrap(),
        ],
        Held::EndToEnd => vec![edit.add_constraint(ConstraintKind::HandleParallel {
            handle: first,
            to: HandleTo::Handle(last),
        })],
        Held::AsLongAsALine => {
            let to = line(edit, [0.0, 40.0], [5.0, 40.0]);
            vec![edit.add_constraint(ConstraintKind::HandleEqual {
                a: first,
                b: HandleTo::Line(to),
            })]
        }
        Held::Tip => {
            let at = edit.add_point([2.0, 5.0]);
            vec![edit.add_constraint(ConstraintKind::Coincident {
                point: Ref::Tip(first),
                entity: Ref::Point(at),
            })]
        }
    }
}

/// Places along a curve.
fn samples(curve: &Curve2) -> Vec<P2> {
    let (lo, hi) = curve.domain();
    (0..=200)
        .map(|i| curve.point(lo + (hi - lo) * f64::from(i) / 200.0))
        .collect()
}

/// The part of `before` the cut leaves is on the pieces, the part it takes
/// away is not, and the pieces lie on `before`.
fn check_shape(what: &str, cut: Cut, before: &Curve2, pieces: &[&Curve2]) {
    assert_eq!(pieces.len(), cut.pieces(), "{what}");
    let off = |at: P2| {
        pieces
            .iter()
            .map(|p| p.closest(at).1)
            .fold(f64::INFINITY, f64::min)
    };
    for at in samples(before) {
        if let Some((from, to)) = cut.gone() {
            if (at[0] - from).abs() < 0.1 || (at[0] - to).abs() < 0.1 {
                continue;
            }
            if at[0] > from && at[0] < to {
                assert!(off(at) > 0.05, "{what}: {at:?} stayed");
                continue;
            }
        }
        assert!(off(at) < 1e-6, "{what}: {at:?} is off by {}", off(at));
    }
    for piece in pieces {
        for at in samples(piece) {
            let away = before.closest(at).1;
            assert!(away < 1e-6, "{what}: a piece is off by {away} at {at:?}");
        }
    }
}

fn no_handles(def: &SketchDef) -> bool {
    def.constraints.iter().all(|c| c.kind.handles().is_empty())
        && def.dimensions.iter().all(|d| d.kind.handles().is_empty())
}

/// Cuts a spline held as `held` and checks the finished sketch.
fn cuts(held: Held, cut: Cut) {
    let what = format!("{held:?}, {cut:?}");
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, points) = spline(&mut edit, &FIT);
    let ids = hold(&mut edit, held, c, &points);
    for x in cut.lines() {
        line(&mut edit, [*x, -20.0], [*x, 30.0]);
    }
    let old = edit.solved().unwrap();
    assert!(old.status.conflicts.is_empty(), "{what}: {:?}", old.status);
    let before = &old.curves[&c];

    cut.apply(&mut edit, c);
    let (def, report) = edit
        .finish()
        .unwrap_or_else(|e| panic!("{what}: refused: {e}"));

    assert!(no_handles(&def), "{what}");
    for id in &ids {
        assert!(report.removed.contains(&id.to_string()), "{what}: {id}");
    }
    let notes: Vec<String> = report
        .notes
        .iter()
        .map(|n| FeatureError::from_text(n).message)
        .collect();
    let said = if ids.len() == 1 { ONE_WENT } else { TWO_WENT };
    assert_eq!(notes, [said], "{what}");
    // An end that stays keeps its point.
    for (gone, end) in [(Cut::TrimStart, points[0]), (Cut::TrimEnd, points[3])] {
        assert_eq!(def.entity(end).is_some(), cut != gone, "{what}: {end:?}");
    }

    let after = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1")
        .solved()
        .unwrap();
    assert!(
        after.status.conflicts.is_empty(),
        "{what}: {:?}",
        after.status
    );
    let pieces: Vec<&Curve2> = after
        .curves
        .iter()
        .filter(|(id, _)| **id == c || !old.curves.contains_key(*id))
        .map(|(_, curve)| curve)
        .collect();
    check_shape(&what, cut, before, &pieces);
}

#[test]
fn trim_cuts_one_end_off_a_spline_with_a_level_handle_at_the_other() {
    cuts(Held::First, Cut::TrimEnd);
    cuts(Held::Last, Cut::TrimStart);
}

#[test]
fn split_at_point_splits_a_spline_with_a_level_handle() {
    cuts(Held::First, Cut::Split);
    cuts(Held::Last, Cut::Split);
}

#[test]
fn every_cut_drops_whatever_names_a_handle() {
    for held in ALL {
        for cut in CUTS {
            cuts(held, cut);
        }
    }
}

/// Two splines with their handles held to each other, one of them cut: the
/// other keeps its shape without the relation, and its own constraint. The
/// cut starts from a stored sketch, as in the app: the constraints' first
/// solve moves the free fit points, and a solve takes the chord length a
/// spline's parameters come from where the fit points are when it starts.
#[test]
fn another_spline_keeps_its_shape_and_its_own_handle_constraint() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, p) = spline(&mut edit, &FIT);
    // Mirrored, so that the two handles are not parallel to begin with.
    let (d, q) = spline(&mut edit, &FIT.map(|[x, y]| [x, 50.0 - y]));
    let theirs = |i: usize, side| HandleRef {
        curve: d,
        point: q[i],
        side,
    };
    let cut = HandleRef {
        curve: c,
        point: p[0],
        side: After,
    };
    edit.add_constraint(ConstraintKind::HandlePerpendicular {
        handle: cut,
        to: HandleTo::Handle(theirs(0, After)),
    });
    let own = ConstraintKind::HandleHorizontal {
        handle: theirs(3, Before),
    };
    edit.add_constraint(own.clone());
    let (def, _) = edit.finish().unwrap();

    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let held = edit.solved().unwrap();
    let [a, b] = [cut, theirs(0, After)].map(|h| handle_vector(&held.fit_handles, h).unwrap());
    assert!(norm(a) > 1.0 && norm(b) > 1.0, "{a:?}, {b:?}");
    assert!(dot(a, b).abs() < 1e-6, "{a:?}, {b:?}");
    let before = held.curves[&d].clone();

    Cut::Split.apply(&mut edit, c);
    let (def, _) = edit.finish().unwrap();

    let left: Vec<&ConstraintKind> = def
        .constraints
        .iter()
        .map(|c| &c.kind)
        .filter(|k| !k.handles().is_empty())
        .collect();
    assert_eq!(left, [&own]);
    let after = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1")
        .solved()
        .unwrap();
    for (a, b) in samples(&before).iter().zip(samples(&after.curves[&d])) {
        assert!(dist(*a, b) < 1e-6, "{a:?} went to {b:?}");
    }
}
