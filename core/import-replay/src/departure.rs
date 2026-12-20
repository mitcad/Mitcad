// SPDX-License-Identifier: MIT
//! The faces where an item first leaves its history state (mitcad#5353).
//!
//! With `MITCAD_IMPORT_TRACE_DEVIATION` (a designs test row's `deviation
//! trace: yes`, mitcad#4868) each modelling item's bodies are measured
//! against the history state it made (`Importer::trace_state_deviation`):
//! the farthest point of each side from the other. Those points say where
//! the replay leaves the file, not which face it is or what the file has
//! there. The first item whose bodies lie farther from its state than the
//! import's geometric tolerance, either way, therefore also has its faces
//! compared with the state's: the faces only one side has, matched as the
//! face difference trace matches them ([`match_faces`]: by surface and
//! area, then within the tolerance), each with its area, its box, its
//! distance from the farthest points and its surface (a torus's centre,
//! axis and radii), the faces at the farthest points first. The lines come
//! before the item's deviation line, so that the designs test's departure
//! (`departure_trace` in `tools/cli/f3d-designs.cmake`) prints them with
//! the item's own part of the trace: the face where the replay leaves the
//! file, and the face the file has there, read in the check that runs the
//! design anyway.
//!
//! An item may lie within the tolerance of its state and still leave the
//! bodies with more faces than the state's: pieces of a face the file
//! keeps whole, or faces the file does not have (mitcad#5658). The same
//! trace therefore counts each item's faces against its state's, and each
//! item after which the replay has more faces than its state, by another
//! number than after the item before, names the faces only one side has
//! as a departure does (`<item>: more faces than its history state`, then
//! `<item>: more faces: only in the replay: …`), at most
//! [`SURPLUS_ITEMS`] items: the first item with extra faces, and each item
//! that changes them. Faces of one area and place on surfaces of another
//! kind (a rounding's B-spline face where the file has a torus) are
//! paired and counted apart, so that the faces listed are the extra ones.
//!
//! Only reads the shapes.

use mitcad_model::Kernel;
use mitcad_model::analysis::Comparison;
use mitcad_model::datum::{SurfaceGeometry, Vec3};

/// The most faces of each side the departure lists; the rest are counted.
pub(crate) const DEPARTING_FACES: usize = 12;

/// A face as the departure lists it: its surface kind, area (mm²), a box
/// that holds it and its surface where the kernel describes one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DepartingFace {
    pub kind: String,
    pub area: f64,
    pub bounds: Option<[Vec3; 2]>,
    pub surface: Option<SurfaceGeometry>,
}

/// Pairs the faces of the replay and of a history state that are one face,
/// and leaves in `replay` and `file` only the faces of each that the other
/// has not (mitcad#4168): first each face by its surface kind and area
/// (1e-3 of it, at least 1e-4 mm²), then each face left with the file's
/// face left that is the same face within `tolerance`, the nearest in area
/// (`one_face_within`, mitcad#4912). `face` gives an entry's kind, area and
/// box. Returns the faces paired the second way: kind, the replay's area
/// and the file's.
pub(crate) fn match_faces<T>(
    replay: &mut Vec<T>,
    file: &mut Vec<T>,
    face: impl Fn(&T) -> (&str, f64, Option<&[Vec3; 2]>),
    tolerance: f64,
) -> Vec<(String, f64, f64)> {
    replay.retain(|r| {
        let (kind, area, _) = face(r);
        let same = |f: &T| {
            let (k, a, _) = face(f);
            k == kind && (a - area).abs() <= 1e-4_f64.max(area * 1e-3)
        };
        match file.iter().position(same) {
            Some(i) => {
                file.swap_remove(i);
                false
            }
            None => true,
        }
    });
    let mut within = Vec::new();
    replay.retain(|r| {
        let (kind, area, bounds) = face(r);
        let found = file
            .iter()
            .enumerate()
            .filter(|(_, f)| crate::one_face_within((kind, area, bounds), face(*f), tolerance))
            .min_by(|(_, x), (_, y)| {
                (face(*x).1 - area)
                    .abs()
                    .total_cmp(&(face(*y).1 - area).abs())
            })
            .map(|(i, _)| i);
        match found {
            Some(i) => {
                let paired = file.swap_remove(i);
                within.push((kind.to_owned(), area, face(&paired).1));
                false
            }
            None => true,
        }
    });
    within
}

/// Whether an item's bodies depart from its history state: either side's
/// farthest point lies more than `tolerance` from the other, at the four
/// decimals the deviation line shows (as the designs test reads it: a
/// distance of exactly the tolerance is within).
pub(crate) fn departs(comparison: &Comparison, tolerance: f64) -> bool {
    let shown = |d: f64| (d * 1e4).round() / 1e4;
    shown(comparison.a_to_b.max) > tolerance || shown(comparison.b_to_a.max) > tolerance
}

/// The faces of `shape` as the departure lists them, in the kernel's face
/// order (the faces' kinds and areas, boxes and surfaces by their index).
fn faces_of<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<DepartingFace> {
    let bounds = kernel.face_boxes(shape).unwrap_or_default();
    let surfaces = kernel.face_geometries(shape).unwrap_or_default();
    kernel
        .faces(shape)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, f)| DepartingFace {
            kind: f.surface,
            area: f.area,
            bounds: bounds.get(i).copied(),
            surface: surfaces.get(i).map(|(_, s)| s.clone()),
        })
        .collect()
}

/// Prints the departure's faces of item `name` (see the module): the
/// replay's bodies `replay` against its history state `state`'s bodies
/// `stored`, as measured in `comparison`.
pub(crate) fn trace_departing_faces<K: Kernel>(
    kernel: &K,
    name: &str,
    state: usize,
    replay: &[&K::Shape],
    stored: &[&K::Shape],
    comparison: &Comparison,
    tolerance: f64,
) {
    let replay_faces: Vec<DepartingFace> =
        replay.iter().flat_map(|s| faces_of(kernel, s)).collect();
    let stored_faces: Vec<DepartingFace> =
        stored.iter().flat_map(|s| faces_of(kernel, s)).collect();
    let points = [comparison.a_to_b.at, comparison.b_to_a.at];
    let departure = departing_faces(replay_faces, stored_faces, points, tolerance);
    // (Trace lines, written by the log macros: no message a person sees.)
    eprintln!(
        "import: {name}: departing from its history state {state}: faces only in the replay {}, \
         only in the state {}, the same within the geometric tolerance {}; the faces nearest \
         the farthest points first",
        departure.replay.len(),
        departure.stored.len(),
        departure.within
    );
    print_faces(name, false, &departure, DEPARTING_FACES);
}

/// Prints the faces of `departure` only one side has, `limit` a side, each
/// line `import: <name>: departing: only in the replay: …` (or `only in
/// the state`; `more faces` in place of `departing` for an item's extra
/// faces, `extra`), and how many more each side has.
fn print_faces(name: &str, extra: bool, departure: &Departure, limit: usize) {
    for (in_state, faces) in [(false, &departure.replay), (true, &departure.stored)] {
        for (distance, f) in faces.iter().take(limit) {
            match (extra, in_state) {
                (false, false) => eprint!("import: {name}: departing: only in the replay: "),
                (false, true) => eprint!("import: {name}: departing: only in the state: "),
                (true, false) => eprint!("import: {name}: more faces: only in the replay: "),
                (true, true) => eprint!("import: {name}: more faces: only in the state: "),
            }
            eprint!("{} of {:.4} mm²", f.kind, f.area);
            if let Some(b) = &f.bounds {
                eprint!(
                    " in [{}, {}], {distance:.4} mm from the farthest points",
                    point(&b[0]),
                    point(&b[1])
                );
            }
            match &f.surface {
                Some(SurfaceGeometry::Plane { origin, normal }) => {
                    eprintln!(": through {}, normal {}", point(origin), point(normal))
                }
                Some(SurfaceGeometry::Cylinder {
                    origin,
                    axis,
                    radius,
                }) => eprintln!(
                    ": axis through {} along {}, radius {radius:.4}",
                    point(origin),
                    point(axis)
                ),
                Some(SurfaceGeometry::Cone {
                    origin,
                    axis,
                    radius,
                    half_angle,
                }) => eprintln!(
                    ": axis through {} along {}, radius {radius:.4} there, half angle {:.4} \
                     degrees",
                    point(origin),
                    point(axis),
                    half_angle.to_degrees()
                ),
                Some(SurfaceGeometry::Sphere { center, radius }) => {
                    eprintln!(": centre {}, radius {radius:.4}", point(center))
                }
                Some(SurfaceGeometry::Torus {
                    center,
                    axis,
                    major_radius,
                    minor_radius,
                }) => eprintln!(
                    ": centre {}, axis {}, radii {major_radius:.4} and {minor_radius:.4}",
                    point(center),
                    point(axis)
                ),
                // (A surface the kernel does not describe: its kind says it.)
                Some(SurfaceGeometry::Other { .. }) | None => eprintln!(),
            }
        }
        let left = faces.len().saturating_sub(limit);
        if left == 0 {
            continue;
        }
        match (extra, in_state) {
            (false, false) => {
                eprintln!("import: {name}: departing: {left} more faces only in the replay")
            }
            (false, true) => {
                eprintln!("import: {name}: departing: {left} more faces only in the state")
            }
            (true, false) => {
                eprintln!("import: {name}: more faces: {left} more faces only in the replay")
            }
            (true, true) => {
                eprintln!("import: {name}: more faces: {left} more faces only in the state")
            }
        }
    }
}

/// The faces of a departure (see the module): those only the replay has
/// and those only the history state has, each with its box's distance from
/// the nearer farthest point, nearest first.
#[derive(Debug)]
pub(crate) struct Departure {
    pub replay: Vec<(f64, DepartingFace)>,
    pub stored: Vec<(f64, DepartingFace)>,
    /// How many faces were paired within the tolerance only.
    pub within: usize,
    /// How many faces were paired with a face of another surface kind
    /// ([`extra_faces`] only; 0 for a departure).
    pub other_kind: usize,
}

/// The departure's faces for the faces of the replay and of the history
/// state, with `points` the farthest points of each side.
pub(crate) fn departing_faces(
    mut replay: Vec<DepartingFace>,
    mut stored: Vec<DepartingFace>,
    points: [Vec3; 2],
    tolerance: f64,
) -> Departure {
    let within = match_faces(
        &mut replay,
        &mut stored,
        |f| (f.kind.as_str(), f.area, f.bounds.as_ref()),
        tolerance,
    );
    let ordered = |faces: Vec<DepartingFace>| {
        let mut faces: Vec<(f64, DepartingFace)> = faces
            .into_iter()
            .map(|f| {
                let distance = f.bounds.as_ref().map_or(f64::INFINITY, |b| {
                    points
                        .iter()
                        .map(|p| box_distance(b, p))
                        .fold(f64::INFINITY, f64::min)
                });
                (distance, f)
            })
            .collect();
        // Nearest first; at one distance (the boxes holding a point) the
        // smaller face first: a large face's box holds much else.
        faces.sort_by(|(da, a), (db, b)| da.total_cmp(db).then(a.area.total_cmp(&b.area)));
        faces
    };
    Departure {
        replay: ordered(replay),
        stored: ordered(stored),
        within: within.len(),
        other_kind: 0,
    }
}

/// The distance from `p` to the box `b` (0 inside it).
fn box_distance(b: &[Vec3; 2], p: &Vec3) -> f64 {
    (0..3)
        .map(|i| {
            let d = (b[0][i] - p[i]).max(p[i] - b[1][i]).max(0.0);
            d * d
        })
        .sum::<f64>()
        .sqrt()
}

/// A point with four decimals.
fn point(p: &Vec3) -> String {
    format!("[{:.4}, {:.4}, {:.4}]", p[0], p[1], p[2])
}

/// The most items whose extra faces the trace names (mitcad#5658).
pub(crate) const SURPLUS_ITEMS: usize = 6;

/// The most faces of each side an item with extra faces lists; the rest
/// are counted.
pub(crate) const SURPLUS_FACES: usize = 40;

/// Whether an item has its extra faces traced (see the module): the replay
/// has `now` more faces than the item's history state (fewer where it is
/// negative), and had `before` more after the item traced before it.
pub(crate) fn surplus_changes(before: i64, now: i64) -> bool {
    now > 0 && now != before
}

/// The faces of `shapes` in all (none of a shape the kernel cannot read).
pub(crate) fn face_total<K: Kernel>(kernel: &K, shapes: &[&K::Shape]) -> usize {
    shapes
        .iter()
        .map(|s| kernel.face_count(s).unwrap_or(0))
        .sum()
}

/// The face counts of an item with extra faces: its history state, the
/// replay's faces and the state's, and how many more the replay had after
/// the item traced before it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FaceCounts {
    pub state: usize,
    pub replay: usize,
    pub stored: usize,
    pub before: i64,
}

/// Prints the extra faces of item `name` (see the module): the replay's
/// bodies `replay` against its history state's bodies `stored`, as
/// measured in `comparison`, with their face counts `counts`.
pub(crate) fn trace_extra_faces<K: Kernel>(
    kernel: &K,
    name: &str,
    replay: &[&K::Shape],
    stored: &[&K::Shape],
    comparison: &Comparison,
    tolerance: f64,
    counts: FaceCounts,
) {
    let replay_faces: Vec<DepartingFace> =
        replay.iter().flat_map(|s| faces_of(kernel, s)).collect();
    let stored_faces: Vec<DepartingFace> =
        stored.iter().flat_map(|s| faces_of(kernel, s)).collect();
    let points = [comparison.a_to_b.at, comparison.b_to_a.at];
    let extra = extra_faces(replay_faces, stored_faces, points, tolerance);
    // (Trace lines, written by the log macros: no message a person sees.)
    eprintln!(
        "import: {name}: more faces than its history state {}: {} against {}, {} more ({} after \
         the item before); faces only in the replay {}, only in the state {}, the same within the \
         geometric tolerance {}, the same on a surface of another kind {}; the faces nearest the \
         farthest points first",
        counts.state,
        counts.replay,
        counts.stored,
        counts.replay as i64 - counts.stored as i64,
        counts.before,
        extra.replay.len(),
        extra.stored.len(),
        extra.within,
        extra.other_kind
    );
    print_faces(name, true, &extra, SURPLUS_FACES);
}

/// The faces only one side has for an item with extra faces: those of
/// [`departing_faces`], less each face of the replay paired with a face of
/// the state on a surface of another kind, of its area (1e-3 of it, at
/// least 1e-4 mm²) and whose box meets its box within `tolerance` (a
/// rounding's B-spline face where the file has a torus; counted in
/// `other_kind`).
pub(crate) fn extra_faces(
    replay: Vec<DepartingFace>,
    stored: Vec<DepartingFace>,
    points: [Vec3; 2],
    tolerance: f64,
) -> Departure {
    let mut extra = departing_faces(replay, stored, points, tolerance);
    let mut other_kind = 0;
    let Departure {
        replay: replay_left,
        stored: stored_left,
        ..
    } = &mut extra;
    replay_left.retain(|(_, r)| {
        let found = stored_left.iter().position(|(_, s)| {
            s.kind != r.kind
                && (s.area - r.area).abs() <= 1e-4_f64.max(r.area * 1e-3)
                && boxes_meet(r.bounds.as_ref(), s.bounds.as_ref(), tolerance)
        });
        match found {
            Some(i) => {
                stored_left.remove(i);
                other_kind += 1;
                false
            }
            None => true,
        }
    });
    extra.other_kind = other_kind;
    extra
}

/// Whether two boxes meet within `tolerance` (not where either is unknown).
fn boxes_meet(a: Option<&[Vec3; 2]>, b: Option<&[Vec3; 2]>, tolerance: f64) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    (0..3).all(|i| a[0][i] <= b[1][i] + tolerance && b[0][i] <= a[1][i] + tolerance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::analysis::Deviation;

    fn face(kind: &str, area: f64, bounds: [Vec3; 2]) -> DepartingFace {
        DepartingFace {
            kind: kind.to_owned(),
            area,
            bounds: Some(bounds),
            surface: None,
        }
    }

    fn comparison(replay: f64, state: f64) -> Comparison {
        let deviation = |max: f64| Deviation {
            max,
            ..Default::default()
        };
        Comparison {
            a_to_b: deviation(replay),
            b_to_a: deviation(state),
            max_deviation: replay.max(state),
            ..Default::default()
        }
    }

    /// An item departs where either side lies more than the tolerance off
    /// at four decimals; exactly the tolerance, or less that shows as it,
    /// is within (as the designs test reads the line).
    #[test]
    fn an_item_departs_past_the_tolerance_at_four_decimals() {
        assert!(departs(&comparison(0.3107, 0.0), 0.01));
        assert!(departs(&comparison(0.0, 0.0101), 0.01));
        assert!(!departs(&comparison(0.01, 0.0), 0.01));
        assert!(!departs(&comparison(0.0, 0.010_04), 0.01));
        assert!(!departs(&comparison(0.0, 0.0), 0.01));
    }

    /// Faces of one kind and area pair first, then faces one within the
    /// tolerance of the other (the nearest in area); what is left is each
    /// side's own.
    #[test]
    fn faces_pair_by_area_then_within_the_tolerance() {
        let b = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
        let mut replay = vec![
            face("plane", 7.494, b),
            face("cylinder", 11.778, b),
            face("bspline", 0.34, b),
        ];
        let mut file = vec![
            face("cylinder", 11.779_5, b),
            face("plane", 7.494, b),
            face("torus", 1.005, b),
        ];
        let within = match_faces(
            &mut replay,
            &mut file,
            |f| (f.kind.as_str(), f.area, f.bounds.as_ref()),
            0.01,
        );
        assert_eq!(replay, vec![face("bspline", 0.34, b)]);
        assert_eq!(file, vec![face("torus", 1.005, b)]);
        assert!(within.is_empty());
        let mut replay = vec![face("torus", 1.3978, b)];
        let mut file = vec![face("torus", 1.4001, b), face("torus", 9.0, b)];
        let within = match_faces(
            &mut replay,
            &mut file,
            |f| (f.kind.as_str(), f.area, f.bounds.as_ref()),
            0.01,
        );
        assert!(replay.is_empty());
        assert_eq!(file, vec![face("torus", 9.0, b)]);
        assert_eq!(within, vec![("torus".to_owned(), 1.3978, 1.4001)]);
    }

    /// The fin's crest of mitcad#5353, made up: the replay's rounding ends
    /// on the outer cylinder with a corner the file rounds with a torus.
    /// The faces only in the replay and only in the state are listed with
    /// their boxes and surfaces, those at the farthest points first; the
    /// outer cylinders, of areas within 1e-3 of each other, are one face.
    #[test]
    fn the_departing_faces_at_the_farthest_points_come_first() {
        let corner = [-0.75, 89.9969, 307.4635];
        let rim = [-0.7491, 89.7772, 307.2438];
        let replay = vec![
            face("bspline", 0.34, [[0.0, 91.0, 70.0], [0.75, 92.0, 72.0]]),
            face(
                "cylinder",
                134_203.431,
                [[-90.0, -90.0, 69.5], [90.0, 90.0, 307.4635]],
            ),
            face(
                "plane",
                0.004,
                [[-0.75, 89.99, 307.46], [-0.74, 90.0, 307.4635]],
            ),
        ];
        let mut torus = face(
            "torus",
            1.005,
            [[-0.75, 89.25, 306.71], [0.75, 90.0, 307.4635]],
        );
        torus.surface = Some(SurfaceGeometry::Torus {
            center: [0.0, 0.0, 306.7135],
            axis: [0.0, 0.0, 1.0],
            major_radius: 89.25,
            minor_radius: 0.75,
        });
        let stored = vec![
            face(
                "cylinder",
                134_203.19,
                [[-90.0, -90.0, 69.5], [90.0, 90.0, 307.4635]],
            ),
            torus,
            face(
                "cylinder",
                15.832,
                [[-0.75, 90.0, 70.0], [0.75, 98.0, 84.0]],
            ),
        ];
        let departure = departing_faces(replay, stored, [corner, rim], 0.01);
        assert_eq!(departure.within, 0);
        let listed = |faces: &[(f64, DepartingFace)]| -> Vec<(String, f64, f64)> {
            faces
                .iter()
                .map(|(d, f)| (f.kind.clone(), f.area, (d * 1e4).round() / 1e4))
                .collect()
        };
        let replay = listed(&departure.replay);
        assert_eq!(replay.len(), 2, "{replay:?}");
        assert_eq!(
            (replay[0].0.as_str(), replay[0].1, replay[0].2),
            ("plane", 0.004, 0.0)
        );
        assert_eq!(replay[1].0, "bspline");
        assert!(replay[1].2 > 200.0, "{replay:?}");
        let stored = listed(&departure.stored);
        assert_eq!(stored.len(), 2, "{stored:?}");
        assert_eq!(
            (stored[0].0.as_str(), stored[0].1, stored[0].2),
            ("torus", 1.005, 0.0)
        );
        assert!(matches!(
            departure.stored[0].1.surface,
            Some(SurfaceGeometry::Torus { major_radius, .. }) if (major_radius - 89.25).abs() < 1e-12
        ));
        assert_eq!((stored[1].0.as_str(), stored[1].1), ("cylinder", 15.832));
    }

    /// Faces at one distance (boxes holding a farthest point): the smaller
    /// first; a face without a box last.
    #[test]
    fn at_one_distance_the_smaller_face_comes_first() {
        let b = [[0.0; 3], [10.0; 3]];
        let mut unboxed = face("plane", 0.5, b);
        unboxed.bounds = None;
        let replay = vec![unboxed, face("cylinder", 500.0, b), face("torus", 2.0, b)];
        let departure = departing_faces(replay, Vec::new(), [[1.0; 3]; 2], 0.01);
        let order: Vec<&str> = departure
            .replay
            .iter()
            .map(|(_, f)| f.kind.as_str())
            .collect();
        assert_eq!(order, ["torus", "cylinder", "plane"]);
    }

    #[test]
    fn a_box_is_no_distance_from_a_point_inside_it() {
        let b = [[0.0; 3], [1.0; 3]];
        assert_eq!(box_distance(&b, &[0.5, 0.5, 0.5]), 0.0);
        assert!((box_distance(&b, &[4.0, 5.0, 0.5]) - 5.0).abs() < 1e-12);
    }

    /// The face counts of the ring with fins in a bundle check
    /// (mitcad#5658), the replay's surplus after each item: the circular
    /// pattern's 35 halves, then 8 and 29 after the two rim roundings, the
    /// same 29 after each item that follows. The items whose surplus
    /// changes to more faces are traced; an item with fewer faces than
    /// its state, as many, or the same surplus again is not.
    #[test]
    fn an_item_is_traced_where_its_extra_faces_change() {
        let surpluses = [-1, -16, -16, 0, 35, 8, 29, 29, 29, 29];
        let mut before = 0;
        let mut traced = Vec::new();
        for (at, &now) in surpluses.iter().enumerate() {
            if surplus_changes(before, now) {
                traced.push(at);
            }
            before = now;
        }
        assert_eq!(traced, [4, 5, 6]);
        assert!(!surplus_changes(0, 0));
        assert!(!surplus_changes(3, -2));
    }

    /// A rim rounding of the ring with fins (mitcad#5658), made up: the
    /// replay's face of a span and its two narrow strips where the file has
    /// the span's rounding in two halves, and a rounding the replay holds
    /// on a B-spline surface where the file has a torus of its area and
    /// place. The torus pairs with its B-spline face, counted apart; a face
    /// of another kind and area elsewhere stays the file's own.
    #[test]
    fn a_face_on_a_surface_of_another_kind_is_no_extra_face() {
        let span = [[60.0, 60.0, 300.0], [70.0, 70.0, 307.0]];
        let replay = vec![
            face("bspline", 303.392, span),
            face("bspline", 0.572, span),
            face("bspline", 0.572, span),
            face(
                "bspline",
                260.891,
                [[-95.0, -95.0, 300.0], [95.0, 95.0, 310.0]],
            ),
        ];
        let stored = vec![
            face("bspline", 151.937, span),
            face("bspline", 152.581, span),
            face(
                "torus",
                260.885,
                [[-95.0, -95.0, 300.0], [95.0, 95.0, 310.0]],
            ),
            face("plane", 0.5, [[200.0; 3], [201.0; 3]]),
        ];
        let extra = extra_faces(replay, stored, [[65.0, 65.0, 305.0]; 2], 0.01);
        assert_eq!(extra.other_kind, 1);
        let areas = |faces: &[(f64, DepartingFace)]| -> Vec<f64> {
            let mut a: Vec<f64> = faces.iter().map(|(_, f)| f.area).collect();
            a.sort_by(f64::total_cmp);
            a
        };
        assert_eq!(areas(&extra.replay), [0.572, 0.572, 303.392]);
        assert_eq!(areas(&extra.stored), [0.5, 151.937, 152.581]);
        // (A departure pairs no faces of other kinds.)
        let departure = departing_faces(
            vec![face("bspline", 2.0, span)],
            vec![face("torus", 2.0, span)],
            [[0.0; 3]; 2],
            0.01,
        );
        assert_eq!((departure.replay.len(), departure.other_kind), (1, 0));
    }

    #[test]
    fn boxes_meet_within_the_tolerance_only_where_both_are_known() {
        let a = [[0.0; 3], [1.0; 3]];
        let b = [[1.005, 0.0, 0.0], [2.0, 1.0, 1.0]];
        assert!(boxes_meet(Some(&a), Some(&b), 0.01));
        assert!(!boxes_meet(Some(&a), Some(&b), 0.001));
        assert!(!boxes_meet(Some(&a), None, 0.01));
    }
}
