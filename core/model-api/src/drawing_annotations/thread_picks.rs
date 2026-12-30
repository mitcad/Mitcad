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
//! - The line across a thread's end, which a view draws from the side
//!   where no face ends the thread (mitcad#5472), is a pick too:
//!   [`Drawn::ThreadEnd`] on its threaded face, with which end of the
//!   thread's axis. It is a straight line a linear dimension measures from
//!   (the thread's length from a face's line); Auto on it alone makes the
//!   thread's dimension, as a click on its other lines does. Found again
//!   from the thread on every draw, it follows the thread's length; gone
//!   with the thread, or where a face now ends it.

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::drawing::{ViewCurve, ViewEdgeKind};
use mitcad_model::features::OccurrencePath;
use mitcad_model::kernel::Kernel;
use mitcad_model::topo::FaceName;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{
    AnnotationType, AxisEnd, Drawn, Seen, ViewAnnotation, ViewPick,
};
use mitcad_model_drawing::convention::ROOT_ARC_DEGREES;
use mitcad_vec3::vec2::{
    add as add2, cross as cross2, distance as distance2, dot as dot2, perp, scale as mul2,
    sub as sub2, unit as unit2,
};

use super::super::drawing::{ThreadOf, drawing_threads};
use super::super::drawings::Shown;
use super::{
    Candidate, Chosen, DrawingAnnotationsOps, Found, OnLeg, VISIBLE_NEAR, ViewAt, same_place,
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
    /// The lines across its ends that the view draws (mitcad#5472), each
    /// with the end of the thread's axis it is at: a straight line across
    /// the major diameter there, its model point the axis' end.
    pub(super) ends: Vec<(AxisEnd, Found)>,
}

/// How much a tapering thread's radius has grown `x` along its axis from
/// the axis' start (mitcad#733): from where it starts (its axis' start
/// when `at_start`, else its end, `length` along), an external one's
/// outward, an internal one's inward. Nothing on a straight thread.
fn grown(t: &ThreadOf, at_start: bool, length: f64, x: f64) -> f64 {
    let from_start = if at_start { x } else { length - x };
    let sign = if t.internal { -1.0 } else { 1.0 };
    sign * t.taper.max(0.0) / 2.0 * from_start
}

/// Whether the view draws the line across a thread's end from `p` to `q`
/// (mitcad#5472, as `convention::with_threads` draws it where no face ends
/// the thread): a straight line of the view's, of the body's pen, along it
/// within `tol` (view mm), from one of its ends, none of it past them. A
/// face that ends the thread there runs on past them (a hole's mouth, a
/// plate's side) or ends short of them (a shaft's chamfered end): no
/// line across the thread's end.
fn drawn_across(view: &ViewAt<'_>, p: P2, q: P2, tol: f64) -> bool {
    let length = distance2(p, q);
    let Some(u) = unit2(sub2(q, p)) else {
        return false;
    };
    let on = |r: P2| {
        let d = sub2(r, p);
        let along = dot2(d, u);
        cross2(u, d).abs() <= tol && along >= -tol && along <= length + tol
    };
    let at_end = |r: P2| distance2(r, p) <= tol || distance2(r, q) <= tol;
    view.placed.projection.edges.iter().any(|e| {
        e.kind == ViewEdgeKind::Sharp
            && matches!(e.curve, ViewCurve::Line(r, s)
                if distance2(r, s) > tol && on(r) && on(s) && (at_end(r) || at_end(s)))
    })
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

/// How a view sees a thread `t` of a body it shows: from the side
/// (square to its axis) its major diameter as a round face's axis over
/// the thread's length (what a section's plane leaves of it), with its
/// crest and root lines either side of the axis; end on, its major circle
/// at its end nearer the eye, with its crest circle and its root's
/// three-quarter circle, as the view draws them. None at a slant, where
/// no diameter is measured. `placing`: where the view draws the body (on an
/// angled section, one of its legs, mitcad#6999).
pub(super) fn seen_thread(
    view: &ViewAt<'_>,
    placing: &OnLeg<'_>,
    t: &ThreadOf,
) -> Option<ThreadSeen> {
    let spec = &view.placed.spec;
    let start = placing.transform.apply_point(t.start);
    let end = placing.transform.apply_point(t.end);
    let length = mitcad_vec3::norm(mitcad_vec3::sub(end, start));
    let axis = mitcad_vec3::unit(mitcad_vec3::sub(end, start))?;
    let point3 = |x: f64| -> Vec3 { mitcad_vec3::add_scaled(start, axis, x) };
    // What a section leaves of it, as of a round face.
    let (lo, hi) = placing.stretch(view, 0.0, length, point3)?;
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
            ends: Vec::new(),
        });
    }
    if facing.abs() > 1e-6 || hi - lo < 1e-9 {
        return None;
    }
    let (a, b) = (spec.project(point3(lo)), spec.project(point3(hi)));
    let n = perp(unit2(sub2(b, a))?);
    // The lines across its ends the view draws (mitcad#5472): across its
    // major diameter there (`outer`, a radius), where no face ends it, as
    // the convention draws them; how near is a tenth of its depth, the
    // convention's own.
    let tol = 0.1 * (major0 - minor0) / 2.0 + 1e-6;
    let ends_across = |outer: &dyn Fn(f64) -> f64| -> Vec<(AxisEnd, Found)> {
        [(AxisEnd::Start, 0.0), (AxisEnd::End, length)]
            .into_iter()
            .filter_map(|(end, x)| {
                let c = spec.project(point3(x));
                let r = outer(x);
                let (p, q) = (add2(c, mul2(n, -r)), add2(c, mul2(n, r)));
                drawn_across(view, p, q, tol).then(|| {
                    (
                        end,
                        Found {
                            seen: Seen::Line(p, q),
                            at: point3(x),
                        },
                    )
                })
            })
            .collect()
    };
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
            ends: ends_across(&|_| major0 / 2.0),
        });
    }
    // A tapering thread (mitcad#733): its lines widen or narrow from where
    // it starts, at the end of its axis the view's own lines show (the
    // convention finds it from the geometry).
    let lines_from = |at_start: bool| {
        let grow = |x: f64| grown(t, at_start, length, x);
        let line = |r: f64, side: f64| {
            Seen::Line(
                add2(a, mul2(n, side * (r + grow(lo)))),
                add2(b, mul2(n, side * (r + grow(hi)))),
            )
        };
        vec![
            line(crest, 1.0),
            line(crest, -1.0),
            line(root, 1.0),
            line(root, -1.0),
        ]
    };
    let at_start = starts_at_axis_start(view, t, &lines_from(true), &lines_from(false));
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
        // Across its major diameter where it starts, grown along its taper
        // at the other end.
        ends: ends_across(&|x| major0 / 2.0 + grown(t, at_start, length, x)),
    })
}

/// Whether a tapering thread starts at its axis' start, as the view draws
/// its roots (the convention decides it from the geometry, mitcad#733):
/// of the two ways its lines may run (`from_start`, `from_end`: crests,
/// then roots), the one whose roots the view draws more of; where it
/// starts when the view draws as much of either (none: the convention
/// starts it there, mitcad#5546), its axis' start unless the `threads`
/// query says it starts at its end.
fn starts_at_axis_start(
    view: &ViewAt<'_>,
    t: &ThreadOf,
    from_start: &[Seen],
    from_end: &[Seen],
) -> bool {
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
    match drawn(from_start).cmp(&drawn(from_end)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => t.starts_at_end != Some(true),
    }
}

/// The body a pick is on as a view shows it.
fn shown_of<'v>(view: &'v ViewAt<'_>, pick: &ViewPick) -> Option<&'v Shown> {
    view.shown
        .iter()
        .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())
}

/// A thread's pick: its threaded face on the body `s` shows, whole.
fn thread_pick(s: &Shown, face: FaceName, leg: Option<u32>) -> ViewPick {
    drawn_pick(s, face, Drawn::Thread, leg)
}

/// A pick of a thread's lines (`drawn`: the thread or the line across one
/// of its ends) on its threaded face on the body `s` shows, whole, as the
/// leg `leg` of an angled section draws it.
fn drawn_pick(s: &Shown, face: FaceName, drawn: Drawn, leg: Option<u32>) -> ViewPick {
    ViewPick {
        body: s.body,
        occurrence: (!s.path.is_empty()).then(|| OccurrencePath(s.path.clone())),
        edge: None,
        face: Some(face),
        point: None,
        on_face: None,
        on_cut: None,
        drawn: Some(drawn),
        side: None,
        outline: None,
        extreme: None,
        bend: None,
        crossing: None,
        along: None,
        leg,
        tangent: None,
    }
}

/// Refuses a thread's lines on a body the section leaves whole and takes all
/// away (mitcad#7007): the view draws nothing of it.
fn in_view<K: Kernel>(doc: &Document<K>, view: &ViewAt<'_>, s: &Shown) -> Result<(), String> {
    if view.takes_whole(doc, s) {
        return Err("the body lies in front of the section's plane".to_owned());
    }
    Ok(())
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
    in_view(doc, view, s)?;
    view.placings_for(s, pick)
        .iter()
        .find_map(|placing| seen_thread(view, placing, &t))
        .map(|seen| seen.found)
        .ok_or_else(|| {
            "the view sees the thread at a slant: its diameter is measured from the side or end on"
                .to_owned()
        })
}

/// A pick of the line across a thread's end found again (mitcad#5472): the
/// thread on its face as the view sees it now, the line across its `end`.
/// Why not, in words, when the thread is gone, the view does not see it
/// from the side, or draws no line across that end (a face ends it).
pub(super) fn resolve_end<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
    end: AxisEnd,
) -> Result<Found, String> {
    let s = shown_of(view, pick)
        .ok_or_else(|| "the view does not show the body of the thread's end line".to_owned())?;
    let face = pick.face.as_ref().ok_or_else(|| {
        "the line across a thread's end is picked by its threaded face alone".to_owned()
    })?;
    let t = thread_on(doc, s, face).ok_or_else(|| {
        "the thread whose end line the dimension was picked on is gone".to_owned()
    })?;
    in_view(doc, view, s)?;
    let seen: Vec<ThreadSeen> = view
        .placings_for(s, pick)
        .iter()
        .filter_map(|placing| seen_thread(view, placing, &t))
        .collect();
    if seen.is_empty() {
        return Err(
            "the view does not see the thread from the side, where its end line is drawn"
                .to_owned(),
        );
    }
    seen.into_iter()
        .flat_map(|seen| seen.ends)
        .find(|(at, _)| *at == end)
        .map(|(_, found)| found)
        .ok_or_else(|| {
            "the view draws no line across that end of the thread: a face ends the thread there"
                .to_owned()
        })
}

/// Auto on the line across a thread's end alone (mitcad#5472, the same
/// pick once or twice): the thread's dimension, as a click on its other
/// lines makes it. None for any other picks.
pub(super) fn end_alone<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    picks: &[ViewPick],
) -> Option<Result<Chosen, String>> {
    let first = picks.first()?;
    if !matches!(first.drawn, Some(Drawn::ThreadEnd { .. })) || picks.iter().any(|p| p != first) {
        return None;
    }
    let pick = ViewPick {
        drawn: Some(Drawn::Thread),
        ..first.clone()
    };
    Some(resolve(doc, view, &pick).map(|found| Chosen {
        kind: AnnotationType::Diameter,
        picks: vec![pick],
        found: vec![found],
        along: None,
    }))
}

/// The threads a view draws, each as a candidate of a dimension's click
/// with the lines the view draws for it, and the lines across their ends
/// it draws, each a candidate of its own (mitcad#5472).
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
            // One on a bend of an angled section is drawn by both its legs
            // in one place (mitcad#6999).
            let mut before: Vec<Seen> = Vec::new();
            for placing in view.drawn_placings(doc, s) {
                let Some(seen) = seen_thread(view, &placing, t) else {
                    continue;
                };
                if before.iter().any(|b| same_place(b, &seen.found.seen)) {
                    continue;
                }
                before.push(seen.found.seen);
                let leg = placing.pick_leg();
                for (end, found) in seen.ends {
                    let line = found.seen;
                    out.push((
                        Candidate {
                            pick: drawn_pick(s, face.clone(), Drawn::ThreadEnd { end }, leg),
                            found,
                            line: None,
                        },
                        vec![line],
                    ));
                }
                out.push((
                    Candidate {
                        pick: thread_pick(s, face.clone(), leg),
                        found: seen.found,
                        line: None,
                    },
                    seen.lines,
                ));
            }
        }
    }
    out
}

/// Of the threads a view draws, the one with a line nearest the view
/// point `q` within `reach` (view mm), where the view draws that line (a
/// thread a wall hides is drawn dashed, or left out with the view's other
/// hidden lines): how far, and its candidate. The line across a thread's
/// end (mitcad#5472) is a candidate of its own.
pub(super) fn nearest<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    q: P2,
    reach: f64,
) -> Option<(f64, Candidate)> {
    nearest_of(doc, view, q, reach, |_| true)
}

/// [`nearest`] among the lines across the threads' ends alone
/// (mitcad#5472): what a linear dimension's click takes.
pub(super) fn nearest_end<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    q: P2,
    reach: f64,
) -> Option<(f64, Candidate)> {
    nearest_of(doc, view, q, reach, |c| {
        matches!(c.pick.drawn, Some(Drawn::ThreadEnd { .. }))
    })
}

/// [`nearest`] among the candidates `keep` keeps.
fn nearest_of<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    q: P2,
    reach: f64,
    keep: impl Fn(&Candidate) -> bool,
) -> Option<(f64, Candidate)> {
    let near = VISIBLE_NEAR / view.placed.map.scale;
    candidates(doc, view)
        .into_iter()
        .filter(|(c, _)| keep(c))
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
    if annotation.kind != AnnotationType::Diameter || pick.drawn != Some(Drawn::Thread) {
        return None;
    }
    designation_of(doc, view, pick)
}

/// The designation of the thread a pick of a thread's lines stands for, or
/// of the thread whose end line it is (mitcad#5472); None for any other
/// pick, or when the thread is gone.
pub(super) fn designation_of<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
) -> Option<String> {
    if !matches!(pick.drawn, Some(Drawn::Thread | Drawn::ThreadEnd { .. })) {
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
        let Some((seen, leg)) = view.placings_for(s, pick).iter().find_map(|placing| {
            seen_thread(view, placing, &t).map(|seen| (seen, placing.pick_leg()))
        }) else {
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
            picks: vec![thread_pick(s, name, leg)],
            found: vec![seen.found],
            along: None,
        };
    }
    chosen
}
