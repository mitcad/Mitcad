// SPDX-License-Identifier: MIT
//! A thread's lines as a dimension's pick (mitcad#4573, ISO 6410).
//!
//! A view draws a thread by convention (`convention::with_threads`): seen
//! from the side its crest lines wide and its root lines thin, seen end on
//! its crest circle and its root's three-quarter circle. These lines are
//! none of the model's edges, so a click on them used to find only the
//! bore's or the shaft's own lines.
//!
//! - The Dimension tool's Auto takes a click on one of them, where the
//!   view draws it (dashed too where a wall hides it; not where a view
//!   without hidden lines leaves it out), as the thread:
//!   [`Drawn::Thread`] on its threaded face. That is a diameter of the
//!   thread's major diameter (its extension lines on an internal thread's
//!   roots, on an external one's crests), its value the thread's
//!   designation as the thread table, Hole Callout and the hole table
//!   write it (`M40x3`), with no Ø while its Prefix is Auto.
//! - Auto on the threaded face's own lines (a threaded bore's lines or its
//!   cut lines in a section, a threaded shaft's outline, the face's whole
//!   circle seen end on) makes the same thread dimension
//!   ([`threaded`]); the Diameter and the Linear types keep measuring the
//!   lines they pick.
//! - The pick is found again from the thread on its face on every draw:
//!   a new size changes the text and the place; a removed thread leaves
//!   the dimension broken, saying so.

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::drawing::ViewEdgeKind;
use mitcad_model::features::OccurrencePath;
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::FaceName;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{AnnotationType, Drawn, Seen, ViewAnnotation, ViewPick};
use mitcad_model_drawing::convention::ROOT_ARC_DEGREES;
use mitcad_vec3::vec2::{add as add2, perp, scale as mul2, sub as sub2, unit as unit2};

use super::super::drawing::{ThreadOf, drawing_threads};
use super::super::drawings::Shown;
use super::{
    CUT_TOLERANCE, Candidate, Chosen, DrawingAnnotationsOps, Found, VISIBLE_NEAR, ViewAt,
    bounded_stretch, side,
};

/// How far (view mm) a picked circle's centre may lie from a thread's axis
/// and be on it: the import's geometric tolerance (mitcad#224).
const ON_AXIS: f64 = 0.01;

/// A thread as a view sees it: what its pick stands for (its major
/// diameter, as a round face's axis from the side or its circle end on,
/// what the dimension measures) and the lines the view draws for it.
pub(super) struct ThreadSeen {
    pub(super) found: Found,
    pub(super) lines: Vec<Seen>,
}

/// Whether a thread is one a view draws by convention: its diameters
/// known, the major one the larger.
fn drawn(t: &ThreadOf) -> bool {
    t.major > t.minor && t.minor > 0.0
}

/// The thread on a face of a body a view shows: the `threads` query's
/// whose face it is, by its name or by one of the names the body's
/// geometry gives that round face. None on a Flat Pattern's blank, which
/// draws no threads.
pub(super) fn thread_on<K: Kernel>(
    doc: &Document<K>,
    s: &Shown,
    face: &FaceName,
) -> Option<ThreadOf> {
    if s.flat {
        return None;
    }
    let name = face.to_string();
    let mut threads: Vec<ThreadOf> = drawing_threads(doc)
        .into_iter()
        .filter(|t| t.body == s.body && drawn(t))
        .collect();
    if let Some(i) = threads.iter().position(|t| t.face == name) {
        return Some(threads.swap_remove(i));
    }
    let geometry = doc.shown_geometry(s).ok()?;
    let round = geometry.cylinder(face)?;
    threads.into_iter().find(|t| {
        t.face
            .parse::<FaceName>()
            .is_ok_and(|n| round.face == n || round.names.contains(&n))
    })
}

/// How a view sees a thread `t` of the body `s` it shows: from the side
/// (square to its axis) its major diameter as a round face's axis over
/// the thread's length (what a section's plane leaves of it), with its
/// crest and root lines either side of the axis; end on, its major circle
/// at its end nearer the eye, with its crest circle and its root's
/// three-quarter circle, as the view draws them. None at a slant, where
/// no diameter is measured.
pub(super) fn seen_thread(view: &ViewAt<'_>, s: &Shown, t: &ThreadOf) -> Option<ThreadSeen> {
    let spec = &view.placed.spec;
    let start = s.transform.apply_point(t.start);
    let end = s.transform.apply_point(t.end);
    let length = mitcad_vec3::norm(mitcad_vec3::sub(end, start));
    let axis = mitcad_vec3::unit(mitcad_vec3::sub(end, start))?;
    let point3 = |x: f64| -> Vec3 { mitcad_vec3::add_scaled(start, axis, x) };
    let (mut lo, mut hi) = (0.0, length);
    // What a section's plane leaves of it, as of a round face.
    if let Some(cut) = view.cut()
        && cut.bound.is_some()
    {
        (lo, hi) = bounded_stretch(&cut, lo, hi, point3)?;
    } else if let Some(cut) = view.cut() {
        let (s0, s1) = (side(&cut, point3(lo)), side(&cut, point3(hi)));
        if s0 > CUT_TOLERANCE && s1 > CUT_TOLERANCE {
            return None;
        }
        if (s0 - s1).abs() > 1e-12 {
            let x = lo + (hi - lo) * (s0 / (s0 - s1));
            if s0 > CUT_TOLERANCE {
                lo = x;
            } else if s1 > CUT_TOLERANCE {
                hi = x;
            }
        }
    }
    // Where the view draws its crests and roots: a tapering thread's from
    // its diameters where it starts (mitcad#4653).
    let (major0, minor0) = t.drawn_diameters();
    let (crest, root) = if t.internal {
        (minor0 / 2.0, major0 / 2.0)
    } else {
        (major0 / 2.0, minor0 / 2.0)
    };
    // A tapering thread's dimension measures its major diameter at its
    // gauge plane (mitcad#4653).
    let tapering = t.taper > 0.0;
    let (gauge_length, gauge_major) = match t.gauge {
        Some(gauge) if tapering => gauge,
        _ => (0.0, t.major),
    };
    let major = gauge_major / 2.0;
    let facing = mitcad_vec3::dot(axis, spec.toward_eye);
    if facing.abs() > 1.0 - 1e-6 {
        let near = if facing > 0.0 { hi } else { lo };
        let center = spec.project(point3(near));
        let circle = |radius: f64, arc: Option<(f64, f64)>| Seen::Circle {
            center,
            radius,
            end_on: true,
            across: [1.0, 0.0],
            arc,
        };
        let root_arc = (
            ROOT_ARC_DEGREES[0].to_radians(),
            ROOT_ARC_DEGREES[1].to_radians(),
        );
        return Some(ThreadSeen {
            found: Found {
                seen: circle(major, None),
                at: point3(near),
            },
            lines: vec![circle(crest, None), circle(root, Some(root_arc))],
        });
    }
    if facing.abs() > 1e-6 || hi - lo < 1e-9 {
        return None;
    }
    let (a, b) = (spec.project(point3(lo)), spec.project(point3(hi)));
    let n = perp(unit2(sub2(b, a))?);
    if !tapering {
        let line = |r: f64| Seen::Line(add2(a, mul2(n, r)), add2(b, mul2(n, r)));
        return Some(ThreadSeen {
            found: Found {
                seen: Seen::Axis {
                    a,
                    b,
                    radius: major,
                },
                at: point3((lo + hi) / 2.0),
            },
            lines: vec![line(crest), line(-crest), line(root), line(-root)],
        });
    }
    // A tapering thread (mitcad#733): its lines widen or narrow from where
    // it starts, at the end of its axis the view's own lines show (the
    // convention finds it from the geometry).
    let lines_from = |at_start: bool| {
        let grown = |x: f64| {
            let from_start = if at_start { x } else { length - x };
            let sign = if t.internal { -1.0 } else { 1.0 };
            sign * t.taper / 2.0 * from_start
        };
        let line = |r: f64, side: f64| {
            Seen::Line(
                add2(a, mul2(n, side * (r + grown(lo)))),
                add2(b, mul2(n, side * (r + grown(hi)))),
            )
        };
        vec![
            line(crest, 1.0),
            line(crest, -1.0),
            line(root, 1.0),
            line(root, -1.0),
        ]
    };
    let at_start = starts_at_axis_start(view, &lines_from(true), &lines_from(false));
    let lines = lines_from(at_start);
    // Its dimension: the major diameter at the gauge plane, its extension
    // lines from the end it starts at (an internal thread's opening, where
    // its gauge plane lies; an external thread's small end, its gauge plane
    // that far along it), its line beyond that end.
    let (begin, inward) = if at_start { (0.0, 1.0) } else { (length, -1.0) };
    let gauge = (begin + inward * gauge_length).clamp(0.0, length);
    let from = begin.clamp(lo, hi);
    let other = if (gauge - from).abs() > 1e-6 {
        gauge
    } else if at_start {
        hi
    } else {
        lo
    };
    Some(ThreadSeen {
        found: Found {
            seen: Seen::Axis {
                a: spec.project(point3(from)),
                b: spec.project(point3(other)),
                radius: major,
            },
            at: point3(gauge),
        },
        lines,
    })
}

/// Whether a tapering thread starts at its axis' start, as the view draws
/// its roots (the convention decides it from the geometry, mitcad#733):
/// of the two ways its lines may run (`from_start`, `from_end`: crests,
/// then roots), the one whose roots the view draws more of; its axis'
/// start when it draws neither.
fn starts_at_axis_start(view: &ViewAt<'_>, from_start: &[Seen], from_end: &[Seen]) -> bool {
    let near = ON_AXIS.max(1e-3);
    let drawn = |lines: &[Seen]| {
        lines
            .iter()
            .skip(2)
            .filter_map(|line| match *line {
                Seen::Line(p, q) => Some((p, q)),
                _ => None,
            })
            .flat_map(|(p, q)| [0.25, 0.75].map(|k| add2(p, mul2(sub2(q, p), k))))
            .filter(|point| {
                view.placed.projection.edges.iter().any(|e| {
                    e.kind == ViewEdgeKind::ThreadRoot
                        && super::curve_distance(&e.curve, *point) <= near
                })
            })
            .count()
    };
    drawn(from_start) >= drawn(from_end)
}

/// The body a pick is on as a view shows it.
fn shown_of<'v>(view: &'v ViewAt<'_>, pick: &ViewPick) -> Option<&'v Shown> {
    view.shown
        .iter()
        .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())
}

/// A thread's pick: its threaded face on the body `s` shows, whole.
fn thread_pick(s: &Shown, face: FaceName) -> ViewPick {
    ViewPick {
        body: s.body,
        occurrence: (!s.path.is_empty()).then(|| OccurrencePath(s.path.clone())),
        edge: None,
        face: Some(face),
        point: None,
        on_face: None,
        on_cut: None,
        drawn: Some(Drawn::Thread),
        side: None,
        outline: None,
        extreme: None,
        bend: None,
        crossing: None,
        along: None,
    }
}

/// A pick of a thread's lines found again (mitcad#4573): the thread on
/// its face, as the view sees it now. Why not, in words, when the thread
/// is gone or the view does not see it square.
pub(super) fn resolve<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Result<Found, String> {
    let s = shown_of(view, pick)
        .ok_or_else(|| "the view does not show the body of the thread's lines".to_owned())?;
    let face = pick
        .face
        .as_ref()
        .ok_or_else(|| "a thread's lines are picked by its threaded face alone".to_owned())?;
    let t = thread_on(doc, s, face)
        .ok_or_else(|| "the thread whose lines the dimension was picked on is gone".to_owned())?;
    seen_thread(view, s, &t)
        .map(|seen| seen.found)
        .ok_or_else(|| {
            "the view sees the thread at a slant: its diameter is measured from the side or end on"
                .to_owned()
        })
}

/// The threads a view draws, each as a candidate of a dimension's click
/// with the lines the view draws for it.
fn candidates<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>) -> Vec<(Candidate, Vec<Seen>)> {
    let threads = drawing_threads(doc);
    if threads.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for s in view.shown.iter().filter(|s| !s.flat) {
        for t in threads.iter().filter(|t| t.body == s.body && drawn(t)) {
            let Ok(face) = t.face.parse::<FaceName>() else {
                continue;
            };
            let Some(seen) = seen_thread(view, s, t) else {
                continue;
            };
            out.push((
                Candidate {
                    pick: thread_pick(s, face),
                    found: seen.found,
                    line: None,
                },
                seen.lines,
            ));
        }
    }
    out
}

/// Of the threads a view draws, the one with a line nearest the view
/// point `q` within `reach` (view mm), where the view draws that line (a
/// thread a wall hides is drawn dashed, or left out with the view's other
/// hidden lines): how far, and its candidate.
pub(super) fn nearest<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    q: P2,
    reach: f64,
) -> Option<(f64, Candidate)> {
    let near = VISIBLE_NEAR / view.placed.map.scale;
    candidates(doc, view)
        .into_iter()
        .filter_map(|(c, lines)| {
            lines
                .iter()
                .filter_map(|line| {
                    let foot = line.nearest(q);
                    let d = line.distance(q);
                    (d <= reach && view.sees(foot) && view.on_drawn_within(foot, near)).then_some(d)
                })
                .min_by(f64::total_cmp)
                .map(|d| (d, c))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// The thread's designation a diameter of a thread's lines writes for its
/// value (mitcad#4573), as the thread table writes it; None for any other
/// annotation, or when the thread is gone.
pub(super) fn designation<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    annotation: &ViewAnnotation,
) -> Option<String> {
    let [pick] = annotation.picks.as_slice() else {
        return None;
    };
    if annotation.kind != AnnotationType::Diameter {
        return None;
    }
    designation_of(doc, view, pick)
}

/// The designation of the thread a pick of a thread's lines stands for;
/// None for any other pick, or when the thread is gone.
pub(super) fn designation_of<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Option<String> {
    if pick.drawn != Some(Drawn::Thread) {
        return None;
    }
    thread_on(doc, shown_of(view, pick)?, pick.face.as_ref()?).map(|t| t.designation)
}

/// A diameter the Dimension tool's Auto makes of a threaded face's own
/// lines (mitcad#4573): the face picked whole (a threaded bore's lines or
/// its cut lines in a section, a threaded shaft's outline, the face seen
/// end on), or a whole circle of the face's edges seen end on, centred on
/// the thread's axis. That is the thread's dimension, as a click on the
/// thread's lines makes it; anything else stays as it was chosen.
pub(super) fn threaded<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>, chosen: Chosen) -> Chosen {
    if chosen.kind != AnnotationType::Diameter {
        return chosen;
    }
    let ([pick], [found]) = (chosen.picks.as_slice(), chosen.found.as_slice()) else {
        return chosen;
    };
    if pick.drawn.is_some()
        || pick.point.is_some()
        || pick.bend.is_some()
        || pick.on_face.is_some()
        || pick.side.is_some()
        || pick.outline.is_some()
        || pick.extreme.is_some()
    {
        return chosen;
    }
    let circle_end_on = matches!(
        found.seen,
        Seen::Circle {
            end_on: true,
            arc: None,
            ..
        }
    );
    let faces: Vec<FaceName> = match (&pick.face, &pick.edge) {
        (Some(face), None) => vec![face.clone()],
        (None, Some(edge)) if circle_end_on => edge.faces().to_vec(),
        _ => return chosen,
    };
    let Some(s) = shown_of(view, pick) else {
        return chosen;
    };
    for face in &faces {
        let Some(t) = thread_on(doc, s, face) else {
            continue;
        };
        let Some(seen) = seen_thread(view, s, &t) else {
            continue;
        };
        // A circle of the face's edges stands for the thread on its axis.
        if pick.edge.is_some() {
            let Seen::Circle { center, .. } = seen.found.seen else {
                continue;
            };
            let c = found.seen.point();
            if (c[0] - center[0]).hypot(c[1] - center[1]) > ON_AXIS {
                continue;
            }
        }
        let Ok(name) = t.face.parse::<FaceName>() else {
            continue;
        };
        return Chosen {
            kind: AnnotationType::Diameter,
            picks: vec![thread_pick(s, name)],
            found: vec![seen.found],
            along: None,
        };
    }
    chosen
}
