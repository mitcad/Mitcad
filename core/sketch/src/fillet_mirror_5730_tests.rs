// SPDX-License-Identifier: MIT
//! Sketch Fillet at the corners of an arc that a symmetry of the whole
//! curve ties to its copy (mitcad#5730): Mirror's, or one added directly,
//! also of the ends only. The rounded arc's symmetry moves to a
//! construction arc along its old extent (its full side, as Trim's,
//! mitcad#4239), so the other arc stays joined where it was and its own
//! corners can be rounded too: one after another in either order, by
//! curves or by corner points, or all four at once. The sketch solves
//! with no conflict, nothing new repeated and the freedom it had, and the
//! symmetry still holds when a dimension changes.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{P2, dist};
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::solve::Solved;
use crate::values::ValueInput;
use crate::{ConstraintKind, ConstraintUid, DimensionKind, EntityKind, Ref};

/// Half the profile's height (the sides are 63.5 mm long).
const H: f64 = 31.75;

/// The upper arc's centre: a shallow arc from (20, H) to (-20, H).
const UPPER_CENTER: P2 = [0.0, -8.25];

fn near(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-6
}

fn new_edit(params: &mut Parameters) -> SketchEdit<'_> {
    SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1")
}

/// The x axis as a mirror line between two fixed points.
fn axis(edit: &mut SketchEdit) -> EntityUid {
    let start = edit.add_point([-50.0, 0.0]);
    let end = edit.add_point([50.0, 0.0]);
    for p in [start, end] {
        edit.def.entity_mut(p).unwrap().fixed = true;
    }
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    edit.def.entity_mut(line).unwrap().construction = true;
    line
}

/// A circular arc about `center` counter-clockwise from `start` to `end`.
fn arc(edit: &mut SketchEdit, center: P2, start: P2, end: P2) -> EntityUid {
    let center = edit.add_point(center);
    let start = edit.add_point(start);
    let end = edit.add_point(end);
    edit.add_curve(EntityKind::Arc { center, start, end })
}

fn line(edit: &mut SketchEdit, start: EntityUid, end: EntityUid) -> EntityUid {
    edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    })
}

/// The end of `curve` at `at`.
fn end_at(edit: &SketchEdit, curve: EntityUid, at: P2) -> EntityUid {
    let (s, e) = edit.def.entity(curve).unwrap().kind.ends().unwrap();
    [s, e]
        .into_iter()
        .find(|&p| near(edit.at(p).unwrap(), at))
        .unwrap_or_else(|| panic!("c{} has no end at {at:?}", curve.0))
}

/// How the two arcs are tied.
#[derive(Clone, Copy)]
enum Pair {
    /// Mirror on the upper arc alone.
    Mirror,
    /// A lower arc drawn as its own curve and a symmetry of the two
    /// arcs added directly, with its centres and radii held or not.
    Direct { centres: bool, radii: bool },
}

/// How the sides meet the arcs.
#[derive(Clone, Copy)]
enum Sides {
    /// Lines that share the arcs' ends.
    Shared,
    /// Lines with ends of their own, each held to the arc's end by a
    /// point-to-point coincident.
    Held,
    /// A side arc on the left (an arc–arc corner at each of its ends), a
    /// line sharing the ends on the right.
    LeftArc,
}

/// The reported profile: a shallow upper arc, its copy below the x axis,
/// vertical sides joining the corresponding ends, the left side 63.5 mm
/// long by a length dimension (a distance between its ends with a side
/// arc).
struct Profile {
    upper: EntityUid,
    lower: EntityUid,
    left: EntityUid,
    right: EntityUid,
    /// The corners: upper left, upper right, lower left, lower right, as
    /// the arcs' ends.
    corners: [EntityUid; 4],
    /// The 63.5 mm dimension.
    height: ConstraintUid,
}

fn profile(edit: &mut SketchEdit, pair: Pair, sides: Sides) -> Profile {
    let axis = axis(edit);
    let upper = arc(edit, UPPER_CENTER, [20.0, H], [-20.0, H]);
    let lower = match pair {
        Pair::Mirror => {
            // The arc alone, as the report mirrored it.
            let copies = edit.mirror(&[Ref::Curve(upper)], axis).unwrap();
            copies
                .iter()
                .map(|r| r.uid())
                .find(|&c| {
                    matches!(
                        edit.def.entity(c).map(|e| &e.kind),
                        Some(EntityKind::Arc { .. })
                    )
                })
                .expect("the copied arc")
        }
        Pair::Direct { centres, radii } => {
            let lower = arc(edit, [0.0, 8.25], [-20.0, -H], [20.0, -H]);
            edit.add_constraint(ConstraintKind::Symmetric {
                a: Ref::Curve(upper),
                b: Ref::Curve(lower),
                axis: Ref::Curve(axis),
                radii,
                centres,
            });
            lower
        }
    };
    // The copy's points stand where the mirror put them.
    let solved = edit.solved().unwrap();
    store(edit, &solved);
    let corners = [
        end_at(edit, upper, [-20.0, H]),
        end_at(edit, upper, [20.0, H]),
        end_at(edit, lower, [-20.0, -H]),
        end_at(edit, lower, [20.0, -H]),
    ];
    let [ul, ur, ll, lr] = corners;
    let left = match sides {
        Sides::LeftArc => {
            // About (10, 0), bulging out to the left, counter-clockwise
            // from the upper corner to the lower one.
            let center = edit.add_point([10.0, 0.0]);
            edit.add_curve(EntityKind::Arc {
                center,
                start: ul,
                end: ll,
            })
        }
        _ => side(edit, sides, ul, ll),
    };
    let right = side(edit, sides, ur, lr);
    // No Vertical on the sides: the symmetry keeps them vertical already,
    // and a repeat would only blur the counts the tests compare.
    let height = match sides {
        Sides::LeftArc => DimensionKind::Distance {
            a: Ref::Point(ul),
            b: Ref::Point(ll),
        },
        _ => DimensionKind::Length { line: left },
    };
    let height = edit
        .add_dimension(height, Some(&ValueInput::Number(2.0 * H)), false, None)
        .unwrap();
    Profile {
        upper,
        lower,
        left,
        right,
        corners,
        height,
    }
}

/// A side line from the corner `top` down to the corner `bottom`.
fn side(edit: &mut SketchEdit, sides: Sides, top: EntityUid, bottom: EntityUid) -> EntityUid {
    match sides {
        Sides::Shared | Sides::LeftArc => line(edit, top, bottom),
        Sides::Held => {
            let (top_at, bottom_at) = (edit.at(top).unwrap(), edit.at(bottom).unwrap());
            let start = edit.add_point(top_at);
            let end = edit.add_point(bottom_at);
            for (own, arc_end) in [(start, top), (end, bottom)] {
                edit.add_constraint(ConstraintKind::Coincident {
                    point: Ref::Point(own),
                    entity: Ref::Point(arc_end),
                });
            }
            line(edit, start, end)
        }
    }
}

/// Stores the solved positions, as a command does after its edit.
fn store(edit: &mut SketchEdit, solved: &Solved) {
    for e in &mut edit.def.entities {
        if let Some(p) = solved.points.get(&e.id)
            && let EntityKind::Point { at } = &mut e.kind
        {
            *at = *p;
        }
    }
}

/// (degrees of freedom, redundant constraints)
fn freedom(edit: &SketchEdit) -> (usize, usize) {
    let s = edit.solved().unwrap();
    assert!(s.status.conflicts.is_empty(), "{:?}", s.status.conflicts);
    (s.status.dof, s.status.redundant.len())
}

/// Rounds the corner of `a` and `b` with 3 mm and checks that the sketch
/// solves with the freedom it had, nothing new repeated, and every point
/// it had before where it was. Stores the solve.
fn fillet(edit: &mut SketchEdit, a: EntityUid, b: EntityUid) -> EntityUid {
    let before = freedom(edit);
    let points: Vec<(EntityUid, P2)> = edit
        .def
        .entities
        .iter()
        .filter_map(|e| match e.kind {
            EntityKind::Point { at } => Some((e.id, at)),
            _ => None,
        })
        .collect();
    let arc = edit
        .fillet(a, b, &ValueInput::Number(3.0))
        .unwrap_or_else(|e| panic!("c{} and c{}: {e}", a.0, b.0));
    check_after(edit, before, &points);
    arc
}

fn check_after(edit: &mut SketchEdit, before: (usize, usize), points: &[(EntityUid, P2)]) {
    let solved = edit.solved().unwrap();
    assert!(
        solved.status.conflicts.is_empty(),
        "no conflict: {:?}",
        solved.status.conflicts
    );
    assert!(
        solved.status.redundant.len() <= before.1,
        "nothing new repeats: {:?}",
        solved.status.redundant
    );
    assert_eq!(solved.status.dof, before.0, "the freedom stays");
    for (p, at) in points {
        assert!(
            near(solved.points[p], *at),
            "p{} stays at {at:?}, now {:?}",
            p.0,
            solved.points[p]
        );
    }
    store(edit, &solved);
}

/// Every fillet arc has a radius of 3 mm and ends where the curves of its
/// corner end, tangent to both: the profile stays closed.
fn check_rounded(edit: &SketchEdit, p: &Profile, arcs: &[EntityUid]) {
    let solved = edit.solved().unwrap();
    let curves = [p.upper, p.lower, p.left, p.right];
    for &arc in arcs {
        let Some(EntityKind::Arc { center, start, end }) = edit.def.entity(arc).map(|e| &e.kind)
        else {
            panic!("c{} is an arc", arc.0);
        };
        for end in [start, end] {
            assert!(
                (dist(solved.points[center], solved.points[end]) - 3.0).abs() < 1e-6,
                "c{} has a radius of 3 mm",
                arc.0
            );
            let joined = curves.iter().find(|&&c| {
                edit.def
                    .entity(c)
                    .unwrap()
                    .kind
                    .ends()
                    .is_some_and(|(s, e)| s == *end || e == *end)
            });
            let joined = joined.unwrap_or_else(|| panic!("c{} ends on a side", arc.0));
            assert!(
                edit.def.constraints.iter().any(|c| matches!(c.kind,
                    ConstraintKind::Tangent { a, b, .. }
                        if (a == *joined && b == arc) || (a == arc && b == *joined))),
                "c{} is tangent to c{}",
                arc.0,
                joined.0
            );
        }
    }
}

/// The symmetries of whole curves: (a, b, radii, centres).
fn whole_symmetries(edit: &SketchEdit) -> Vec<(Ref, Ref, bool, bool)> {
    edit.def
        .constraints
        .iter()
        .filter_map(|c| match c.kind {
            ConstraintKind::Symmetric {
                a: a @ Ref::Curve(_),
                b: b @ Ref::Curve(_),
                radii,
                centres,
                ..
            } => Some((a, b, radii, centres)),
            _ => None,
        })
        .collect()
}

/// The one symmetry of the two arcs' whole extents: (radii, centres).
fn strength(edit: &SketchEdit) -> (bool, bool) {
    let held = whole_symmetries(edit);
    assert_eq!(held.len(), 1, "{held:?}");
    (held[0].2, held[0].3)
}

/// With both arcs rounded, the symmetry is still the one it was, now
/// between the two arcs' full sides (construction arcs), as strong.
fn check_symmetry(edit: &SketchEdit, before: (bool, bool)) {
    let held = whole_symmetries(edit);
    assert_eq!(held.len(), 1, "{held:?}");
    let (a, b, radii, centres) = held[0];
    for side in [a, b] {
        let e = edit.def.entity(side.uid()).unwrap();
        assert!(
            e.construction && matches!(e.kind, EntityKind::Arc { .. }),
            "{side:?} is an arc's full side"
        );
    }
    assert_eq!((radii, centres), before, "the symmetry keeps its strength");
}

/// A changed height solves with no conflict, nothing new repeated and the
/// same freedom; a symmetry of centres and radii keeps the corners
/// mirrored.
fn check_height(edit: &mut SketchEdit, p: &Profile, strength: (bool, bool)) {
    let before = freedom(edit);
    edit.set_dimension(p.height, &ValueInput::Number(70.0))
        .unwrap();
    let solved = edit.solved().unwrap();
    assert!(solved.status.conflicts.is_empty());
    assert!(solved.status.redundant.len() <= before.1);
    assert_eq!(solved.status.dof, before.0);
    let [ul, ur, ll, lr] = p.corners.map(|c| solved.points[&c]);
    assert!((dist(ul, ll) - 70.0).abs() < 1e-6, "{ul:?} {ll:?}");
    if strength == (true, true) {
        for (top, bottom) in [(ul, ll), (ur, lr)] {
            assert!(
                near(bottom, [top[0], -top[1]]),
                "{bottom:?} mirrors {top:?}"
            );
        }
    }
}

/// The four corners one after another: the upper pair first (the arc
/// given first, then second), checked to leave the lower arc ending at its
/// corners, then the lower pair; or the other way round.
fn one_by_one(pair: Pair, sides: Sides, upper_first: bool) {
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    let p = profile(&mut edit, pair, sides);
    let held = strength(&edit);
    let (first, second, others) = if upper_first {
        (p.upper, p.lower, [p.corners[2], p.corners[3]])
    } else {
        (p.lower, p.upper, [p.corners[0], p.corners[1]])
    };
    let mut arcs = vec![
        fillet(&mut edit, first, p.left),
        fillet(&mut edit, p.right, first),
    ];
    // The other arc still ends at both of its corners (and `fillet`
    // checked that no point moved).
    let (s, e) = edit.def.entity(second).unwrap().kind.ends().unwrap();
    for corner in others {
        assert!(
            corner == s || corner == e,
            "c{} still ends at p{}",
            second.0,
            corner.0
        );
    }
    arcs.push(fillet(&mut edit, second, p.left));
    arcs.push(fillet(&mut edit, p.right, second));
    check_rounded(&edit, &p, &arcs);
    check_symmetry(&edit, held);
    check_height(&mut edit, &p, held);
}

#[test]
fn a_mirrored_arc_rounded_at_both_ends_leaves_its_copy_to_round() {
    one_by_one(Pair::Mirror, Sides::Shared, true);
}

#[test]
fn the_copy_rounded_first_leaves_the_original_to_round() {
    one_by_one(Pair::Mirror, Sides::Shared, false);
}

#[test]
fn sides_held_to_the_arcs_ends_by_coincidents() {
    one_by_one(Pair::Mirror, Sides::Held, true);
    one_by_one(Pair::Mirror, Sides::Held, false);
}

#[test]
fn arc_and_arc_corners_of_a_mirrored_arc() {
    one_by_one(Pair::Mirror, Sides::LeftArc, true);
    one_by_one(Pair::Mirror, Sides::LeftArc, false);
}

#[test]
fn a_directly_constrained_arc_pair() {
    for (centres, radii) in [(true, true), (true, false)] {
        one_by_one(Pair::Direct { centres, radii }, Sides::Shared, true);
        one_by_one(Pair::Direct { centres, radii }, Sides::Shared, false);
    }
}

#[test]
fn an_ends_only_symmetry_keeps_holding_the_ends_only() {
    one_by_one(
        Pair::Direct {
            centres: false,
            radii: false,
        },
        Sides::Shared,
        true,
    );
}

#[test]
fn all_four_corners_at_once_by_points_and_by_curves() {
    for by_points in [true, false] {
        let mut params = Parameters::default();
        let mut edit = new_edit(&mut params);
        let p = profile(&mut edit, Pair::Mirror, Sides::Shared);
        let held = strength(&edit);
        let before = freedom(&edit);
        let points: Vec<(EntityUid, P2)> = edit
            .def
            .entities
            .iter()
            .filter_map(|e| match e.kind {
                EntityKind::Point { at } => Some((e.id, at)),
                _ => None,
            })
            .collect();
        let arcs = if by_points {
            edit.fillet_corners(&[], &p.corners, &ValueInput::Number(3.0))
        } else {
            edit.fillet_corners(
                &[p.upper, p.right, p.lower, p.left],
                &[],
                &ValueInput::Number(3.0),
            )
        }
        .unwrap();
        assert_eq!(arcs.len(), 4, "{arcs:?}");
        check_after(&mut edit, before, &points);
        check_rounded(&edit, &p, &arcs);
        check_symmetry(&edit, held);
        check_height(&mut edit, &p, held);
    }
}

#[test]
fn ordinary_arc_fillets_keep_the_corner_on_the_arc() {
    // Without a symmetry nothing changes: no full side, the corner held on
    // the arc by a point-on-curve.
    let mut params = Parameters::default();
    let mut edit = new_edit(&mut params);
    axis(&mut edit);
    let upper = arc(&mut edit, UPPER_CENTER, [20.0, H], [-20.0, H]);
    let corner = end_at(&edit, upper, [-20.0, H]);
    let bottom = edit.add_point([-20.0, -H]);
    let left = line(&mut edit, corner, bottom);
    fillet(&mut edit, upper, left);
    assert!(
        !edit
            .def
            .entities
            .iter()
            .any(|e| e.construction && matches!(e.kind, EntityKind::Arc { .. })),
        "no full side"
    );
    assert!(edit.def.constraints.iter().any(|c| c.kind
        == ConstraintKind::Coincident {
            point: Ref::Point(corner),
            entity: Ref::Curve(upper),
        }));
}
