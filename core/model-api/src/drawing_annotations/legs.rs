// SPDX-License-Identifier: MIT
//! Picks on a section view of more than one leg (mitcad#6999).
//!
//! - Each leg of the section's line cuts by its own plane, and an angled
//!   section's leg is drawn turned about its bends into the first leg's
//!   plane (mitcad#3954, mitcad#6983). A body is therefore looked at once
//!   for each place the view draws it in ([`ViewAt::placings`]): where it
//!   lies on an offset section and on any other view, and on an angled
//!   section once per leg, placed as that leg draws it ([`OnLeg`]). How the
//!   view sees an edge, a round face, a thread or a cut line of it is then
//!   worked out there as on a straight section.
//! - What a leg leaves of it is told by the parts of the model it shows
//!   ([`ViewSpec::leg_parts`]), the same the shading is cut to: an edge
//!   across a bend is a pick on each leg, its piece there.
//! - A pick says which leg draws it ([`ViewPick::leg`], none for the
//!   first). It is found there while that leg shows it, else on the first
//!   leg that does; so is a pick given without one.
//! - A body the section leaves whole (mitcad#3135) is drawn where it lies,
//!   uncut, unless the legs take all of it away; so on a straight section
//!   and one limited to its line, whose one leg is its plane (mitcad#7007,
//!   [`Whole`]). What stands on a body (a weld symbol, an annotation of the
//!   model) is drawn where the body is ([`ViewAt::turn_of_points`],
//!   mitcad#7008).

use std::cell::RefCell;

use mitcad_model::Document;
use mitcad_model::assembly::inverse;
use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::drawing::{CutPath, LegPart, point_enters, segment_enters, segment_pieces};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model_drawing::annotate::{self, Seen, ViewPick};
use mitcad_model_drawing::{CutPlane, P2, ViewSpec};

use super::super::drawings::{Shown, faces_enter};
use super::{
    CUT_JOIN, CUT_TOLERANCE, DrawingAnnotationsLocal, DrawingAnnotationsOps, ViewAt,
    bounded_stretch, curve_within_depth, ends, kept_curve, mid3, placed_curve, side,
    stretch_within_depth,
};

/// Why a leg does not find a pick that another leg shows: the pick is asked
/// there too, and that leg's answer is the one said.
pub(super) const ANOTHER_LEG: &str = "another leg of the section shows it";

/// How near (view mm) two picks' places are one place: an edge on a bend,
/// which both its legs draw.
const SAME_PLACE: f64 = 1e-6;

/// A plane a section cuts with, and the stretch of the view its cut is
/// drawn in.
#[derive(Debug, Clone, Copy)]
pub(super) struct CutAt {
    /// The plane where the view draws its cut.
    pub(super) plane: CutPlane,
    /// A direction of the view (unit) and from where to where along it;
    /// None for a cut across the whole view.
    stretch: Option<(P2, f64, f64)>,
}

impl CutAt {
    /// Whether the piece of a cut face's outline from `a` to `b` (view mm)
    /// is drawn in its stretch.
    pub(super) fn holds(&self, a: P2, b: P2) -> bool {
        self.stretch.is_none_or(|(along, from, to)| {
            let u = ((a[0] + b[0]) * along[0] + (a[1] + b[1]) * along[1]) / 2.0;
            u >= from - CUT_JOIN && u <= to + CUT_JOIN
        })
    }
}

/// A place a section of more than one leg draws the model in: a leg of an
/// angled section, or all the legs of an offset one.
pub(super) struct Leg {
    number: usize,
    /// From where the model lies to where the view draws it, and back.
    turn: Transform,
    back: Transform,
    /// What it shows, where the model lies.
    parts: Vec<LegPart>,
    /// The planes it cuts with, where the view draws them.
    cuts: Vec<CutAt>,
    /// The bends' axis for a leg of an angled section.
    axis: Option<Vec3>,
    /// Whether it is where a body left whole is drawn ([`Whole`]).
    whole: bool,
}

impl Leg {
    fn shows(&self, lying: Vec3) -> bool {
        self.parts.iter().any(|part| part.contains(lying))
    }

    /// Whether a planar face of this normal (where it is drawn) is cut in
    /// one line on from leg to leg: square to the bends' axis on an angled
    /// section, along the direction of sight on an offset one.
    fn runs_on(&self, view: &ViewAt<'_>, normal: Vec3) -> bool {
        match self.axis {
            Some(axis) => mitcad_vec3::dot(normal, axis).abs() > 1.0 - 1e-9,
            None => mitcad_vec3::dot(normal, view.placed.spec.toward_eye).abs() < 1e-9,
        }
    }
}

/// The places a section of more than one leg draws the bodies it cuts in.
pub(super) struct Legs {
    cut: Vec<Leg>,
}

/// Where a section draws a body it leaves whole (mitcad#3135): where it
/// lies, of a section of any line (mitcad#7007).
pub(super) struct Whole {
    place: Leg,
    /// What the section's planes leave of the model's space.
    left: Vec<LegPart>,
    /// Whether the section takes all of a body away, of those asked about.
    taken: RefCell<Vec<(Shown, bool)>>,
}

impl Whole {
    /// That of a view; None for one that is no section, and for a
    /// cross-section, which draws of any body what lies in its plane alone.
    pub(super) fn of(spec: &ViewSpec) -> Option<Self> {
        spec.section.filter(|plane| !plane.cross_section)?;
        Some(Self {
            place: Leg {
                number: 0,
                turn: Transform::IDENTITY,
                back: Transform::IDENTITY,
                parts: spec.whole_parts(),
                cuts: Vec::new(),
                axis: None,
                whole: true,
            },
            left: spec.left_parts(),
            taken: RefCell::new(Vec::new()),
        })
    }
}

/// Whether a section leaves something of a body it does not cut, whose
/// planes leave `parts` of the model's space ([`ViewSpec::left_parts`]): an
/// edge of it, or, where none tells (a ball's one edge can lie in front of
/// the plane), a face.
pub(crate) fn leaves_some<K: Kernel>(doc: &Document<K>, parts: &[LegPart], s: &Shown) -> bool {
    let Ok(geometry) = doc.shown_geometry(s) else {
        return true;
    };
    let left = |p: Vec3| point_enters(parts, s.transform.apply_point(p));
    let edge = |curve: &CurveGeometry| match placed_curve(curve, &s.transform) {
        CurveGeometry::Line { start, end } => segment_enters(parts, start, end),
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => annotate::arc_points3(center, normal, radius, start, end)
            .into_iter()
            .any(|p| point_enters(parts, p)),
        // A pole or an apex: no line of the body.
        CurveGeometry::Other { kind, .. } if kind == "degenerate" => false,
        CurveGeometry::Other { start, end, .. } => {
            point_enters(parts, start) || point_enters(parts, end)
        }
    };
    geometry.edges.iter().any(|(_, curve)| edge(curve))
        || geometry
            .curve_points
            .iter()
            .any(|(_, points)| points.iter().any(|p| left(*p)))
        || faces_enter(doc, s, parts).unwrap_or(geometry.edges.is_empty())
}

impl Legs {
    /// Those of a view; None when its section has no line of more than one
    /// leg.
    pub(super) fn of(spec: &ViewSpec) -> Option<Self> {
        let (plane, path) = (spec.section?, spec.section_path.as_ref()?);
        let along_of = |along: Vec3, from: Vec3| {
            let u = spec.project(along);
            let p = spec.project(from);
            (u, p[0] * u[0] + p[1] * u[1])
        };
        let mut cut = Vec::new();
        for number in 0..spec.turned_legs() {
            let (cuts, axis) = match path {
                CutPath::Offset { along, legs } => {
                    let (u, base) = along_of(*along, plane.origin);
                    let cuts = legs
                        .iter()
                        .map(|leg| CutAt {
                            plane: CutPlane {
                                origin: mitcad_vec3::add_scaled(
                                    plane.origin,
                                    plane.normal,
                                    leg.depth,
                                ),
                                ..plane
                            },
                            stretch: Some((u, base + leg.from, base + leg.to)),
                        })
                        .collect();
                    (cuts, None)
                }
                CutPath::Aligned(aligned) => {
                    let first = aligned.legs.first()?;
                    let leg = aligned.legs.get(number)?;
                    let (u, base) = along_of(first.along, first.start);
                    // Its line starts where the legs before it, turned into
                    // one line, end.
                    let start = base + aligned.legs[..number].iter().map(|l| l.to).sum::<f64>();
                    let cuts = vec![CutAt {
                        plane,
                        stretch: Some((u, start + leg.from, start + leg.to)),
                    }];
                    (cuts, Some(aligned.axis))
                }
            };
            let turn = spec.leg_turn(number);
            cut.push(Leg {
                number,
                turn,
                back: inverse(&turn),
                parts: spec.leg_parts(number, true),
                cuts,
                axis,
                whole: false,
            });
        }
        (!cut.is_empty()).then_some(Self { cut })
    }
}

/// Why a section shows nothing of an edge or a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gone {
    /// It lies in front of the plane of the leg that shows it.
    InFront,
    /// It lies beyond the section's depth.
    Beyond,
}

/// A body where a view draws it: placed as it lies, or as a leg of an
/// angled section draws it.
#[derive(Clone, Copy)]
pub(super) struct OnLeg<'v> {
    /// From the body's coordinates to where the view draws it.
    pub(super) transform: Transform,
    /// None on a view whose section has no line of more than one leg, but
    /// for a body it leaves whole.
    leg: Option<&'v Leg>,
}

impl OnLeg<'_> {
    pub(super) fn number(&self) -> usize {
        self.leg.map_or(0, |leg| leg.number)
    }

    /// Whether what is shown here is told by parts of the model's space, not
    /// by a straight section's plane alone.
    pub(super) fn by_parts(&self) -> bool {
        self.leg.is_some()
    }

    /// Whether the section leaves the body whole: nothing of it is gone in
    /// front of a plane.
    fn is_whole(&self) -> bool {
        self.leg.is_some_and(|leg| leg.whole)
    }

    /// The leg as a pick keeps it ([`ViewPick::leg`]).
    pub(super) fn pick_leg(&self) -> Option<u32> {
        pick_leg(self.number())
    }

    /// What takes the drawing's coordinates to where they are drawn here.
    fn turn(&self) -> Transform {
        self.leg.map_or(Transform::IDENTITY, |leg| leg.turn)
    }

    /// Where a point of the drawing's coordinates is drawn.
    pub(super) fn drawn(&self, p: Vec3) -> Vec3 {
        self.leg.map_or(p, |leg| leg.turn.apply_point(p))
    }

    /// Where a direction of the drawing's coordinates is drawn.
    pub(super) fn drawn_vector(&self, v: Vec3) -> Vec3 {
        self.leg.map_or(v, |leg| leg.turn.apply_vector(v))
    }

    /// Where the model's point drawn at `q` lies.
    fn lying(&self, q: Vec3) -> Vec3 {
        self.leg.map_or(q, |leg| leg.back.apply_point(q))
    }

    /// Whether the view shows a point drawn at `q` here: not taken away by
    /// the section, not beyond its depth, and this leg's.
    pub(super) fn shows(&self, view: &ViewAt<'_>, q: Vec3) -> bool {
        match self.leg {
            Some(leg) => leg.shows(self.lying(q)),
            None => view.kept(q),
        }
    }

    /// Why it does not show a point drawn at `q` ([`Self::shows`]).
    pub(super) fn gone(&self, view: &ViewAt<'_>, q: Vec3) -> Gone {
        if self.is_whole() || view.placed.spec.beyond_depth(self.lying(q)) {
            Gone::Beyond
        } else {
            Gone::InFront
        }
    }

    /// What the section leaves of the stretch from `lo` to `hi` along a line
    /// (`point`: where its point at a parameter is drawn), from its first
    /// piece shown here to its last; None when none is.
    pub(super) fn stretch(
        &self,
        view: &ViewAt<'_>,
        mut lo: f64,
        mut hi: f64,
        point: impl Fn(f64) -> Vec3,
    ) -> Option<(f64, f64)> {
        if let Some(leg) = self.leg {
            let (a, b) = (self.lying(point(lo)), self.lying(point(hi)));
            if mitcad_vec3::distance(a, b) <= CUT_TOLERANCE {
                return leg.shows(a).then_some((lo, hi));
            }
            let pieces = segment_pieces(&leg.parts, a, b);
            let (first, last) = (pieces.first()?, pieces.last()?);
            let at = |t: f64| lo + (hi - lo) * t;
            return Some((at(first.0), at(last.1)));
        }
        let Some(cut) = view.cut() else {
            return Some((lo, hi));
        };
        if cut.bound.is_some() {
            // A section limited to a strip (mitcad#2479).
            (lo, hi) = bounded_stretch(&cut, lo, hi, &point)?;
        } else {
            let (s0, s1) = (side(&cut, point(lo)), side(&cut, point(hi)));
            if s0 > CUT_TOLERANCE && s1 > CUT_TOLERANCE {
                return None;
            }
            if (s0 - s1).abs() > 1e-12 {
                let t = lo + (hi - lo) * (s0 / (s0 - s1));
                if s0 > CUT_TOLERANCE {
                    lo = t;
                } else if s1 > CUT_TOLERANCE {
                    hi = t;
                }
            }
        }
        // And what of it lies within the section's depth (mitcad#6983).
        stretch_within_depth(&view.placed.spec, lo, hi, &point)
    }

    /// What the section leaves of a curve drawn here: a straight edge cut to
    /// what is shown, a circle or another curve whole while some of it is.
    /// A circle across a bend is its centre's leg's.
    pub(super) fn left_of(
        &self,
        view: &ViewAt<'_>,
        curve: &CurveGeometry,
    ) -> Result<CurveGeometry, Gone> {
        let spec = &view.placed.spec;
        if self.leg.is_none() {
            let Some(cut) = view.cut() else {
                return Ok(curve.clone());
            };
            let left = kept_curve(curve, &cut).ok_or(Gone::InFront)?;
            return curve_within_depth(&left, spec).ok_or(Gone::Beyond);
        }
        let left = match curve {
            CurveGeometry::Line { start, end } => {
                let (start, end) = (*start, *end);
                let point =
                    |t: f64| mitcad_vec3::add_scaled(start, mitcad_vec3::sub(end, start), t);
                self.stretch(view, 0.0, 1.0, point)
                    .map(|(a, b)| CurveGeometry::Line {
                        start: if a > 0.0 { point(a) } else { start },
                        end: if b < 1.0 { point(b) } else { end },
                    })
            }
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => {
                let points = annotate::arc_points3(*center, *normal, *radius, *start, *end);
                let home = spec.leg_showing(self.lying(*center));
                let at_home = || {
                    points.iter().any(|p| {
                        let p = self.lying(*p);
                        spec.leg_showing(p) == home && view.kept(p)
                    })
                };
                let here = points.iter().any(|p| self.shows(view, *p));
                (here && (self.is_whole() || home == self.number() || !at_home()))
                    .then(|| curve.clone())
            }
            CurveGeometry::Other { start, end, .. } => {
                (self.shows(view, *start) || self.shows(view, *end)).then(|| curve.clone())
            }
        };
        left.ok_or_else(|| {
            let (start, end) = ends(curve);
            [mid3(start, end), start, end]
                .into_iter()
                .map(|p| self.gone(view, p))
                .find(|gone| *gone == Gone::Beyond)
                .unwrap_or(Gone::InFront)
        })
    }

    /// The planes the section cuts the body with here.
    pub(super) fn cuts(&self, view: &ViewAt<'_>) -> Vec<CutAt> {
        match self.leg {
            Some(leg) => leg.cuts.clone(),
            None => view
                .cut()
                .into_iter()
                .map(|plane| CutAt {
                    plane,
                    stretch: None,
                })
                .collect(),
        }
    }

    /// The planes the section cuts a planar face of this normal (where it
    /// is drawn) with here: a face cut in one line on from leg to leg is
    /// the first leg's, across the whole view.
    pub(super) fn cuts_of_plane(&self, view: &ViewAt<'_>, normal: Vec3) -> Vec<CutAt> {
        let mut cuts = self.cuts(view);
        if let Some(leg) = self.leg
            && leg.runs_on(view, normal)
        {
            cuts.truncate(usize::from(leg.number == 0));
            for cut in &mut cuts {
                cut.stretch = None;
            }
        }
        cuts
    }

    /// Whether a point on the cut of a planar face of this normal, where it
    /// lies, is on a cut line found here ([`Self::cuts_of_plane`]).
    pub(super) fn cuts_at(&self, view: &ViewAt<'_>, normal: Vec3, lying: Vec3) -> bool {
        self.leg.is_none_or(|leg| {
            let of = if leg.runs_on(view, normal) {
                0
            } else {
                view.placed.spec.leg_showing(lying)
            };
            of == leg.number
        })
    }
}

fn pick_leg(number: usize) -> Option<u32> {
    u32::try_from(number).ok().filter(|n| *n > 0)
}

/// Whether two picks of one thing on two legs lie in one place in the view:
/// it lies on their bend.
pub(super) fn same_place(a: &Seen, b: &Seen) -> bool {
    let near = |p: P2, q: P2| (p[0] - q[0]).hypot(p[1] - q[1]) <= SAME_PLACE;
    match (*a, *b) {
        (Seen::Point(p), Seen::Point(q)) => near(p, q),
        (Seen::Line(p, q), Seen::Line(r, s)) => near(p, r) && near(q, s),
        (
            Seen::Axis { a: p, b: q, radius },
            Seen::Axis {
                a: r,
                b: s,
                radius: other,
            },
        ) => near(p, r) && near(q, s) && (radius - other).abs() <= SAME_PLACE,
        (
            Seen::Circle {
                center: p,
                radius,
                end_on,
                ..
            },
            Seen::Circle {
                center: q,
                radius: other,
                end_on: other_end_on,
                ..
            },
        ) => near(p, q) && (radius - other).abs() <= SAME_PLACE && end_on == other_end_on,
        _ => false,
    }
}

impl ViewAt<'_> {
    /// Whether the section leaves a body whole (mitcad#3135), one the view
    /// alone hides too.
    fn leaves_whole(&self, s: &Shown) -> bool {
        let uncut = &self.placed.spec.uncut;
        (!uncut.is_empty()
            && self
                .shown
                .iter()
                .position(|o| o == s)
                .is_some_and(|i| uncut.contains(&i)))
            || self.listed.iter().any(|l| l.uncut && l.shown == *s)
    }

    /// Where the view draws a body: once, or on each leg of an angled
    /// section, from the first; one the section takes all away too
    /// ([`Self::drawn_placings`]).
    pub(super) fn placings(&self, s: &Shown) -> Vec<OnLeg<'_>> {
        if let Some(whole) = self.whole.as_ref().filter(|_| self.leaves_whole(s)) {
            return vec![OnLeg {
                transform: s.transform,
                leg: Some(&whole.place),
            }];
        }
        let Some(legs) = &self.legs else {
            return vec![OnLeg {
                transform: s.transform,
                leg: None,
            }];
        };
        legs.cut
            .iter()
            .map(|leg| OnLeg {
                transform: leg.turn.after(&s.transform),
                leg: Some(leg),
            })
            .collect()
    }

    /// [`Self::placings`] of a body the view draws: none of one left whole
    /// that the section takes all away ([`Self::takes_whole`]).
    pub(super) fn drawn_placings<K: Kernel>(&self, doc: &Document<K>, s: &Shown) -> Vec<OnLeg<'_>> {
        if self.takes_whole(doc, s) {
            Vec::new()
        } else {
            self.placings(s)
        }
    }

    /// Where the leg `number` draws a body; where the first does when the
    /// section has no such leg.
    fn placing(&self, s: &Shown, number: usize) -> OnLeg<'_> {
        let mut all = self.placings(s);
        let k = all.iter().position(|on| on.number() == number).unwrap_or(0);
        all.swap_remove(k)
    }

    /// Where the view draws a body as a pick of it says.
    pub(super) fn placing_of(&self, s: &Shown, pick: &ViewPick) -> OnLeg<'_> {
        self.placing(s, pick.leg.map_or(0, |leg| leg as usize))
    }

    /// Where the view draws a body at a point of it (the drawing's
    /// coordinates, where it lies).
    pub(super) fn placing_at(&self, s: &Shown, lying: Vec3) -> OnLeg<'_> {
        self.placing(s, self.placed.spec.leg_showing(lying))
    }

    /// Where the view draws a body, the leg its pick names first.
    pub(super) fn placings_for(&self, s: &Shown, pick: &ViewPick) -> Vec<OnLeg<'_>> {
        let mut all = self.placings(s);
        if let Some(leg) = pick.leg {
            all.sort_by_key(|on| on.number() != leg as usize);
        }
        all
    }

    /// Whether the section leaves a body whole and yet shows nothing of it:
    /// it lies wholly where the section takes the model away, as the kernel
    /// tells it (mitcad#3228).
    pub(super) fn takes_whole<K: Kernel>(&self, doc: &Document<K>, s: &Shown) -> bool {
        let Some(whole) = self.whole.as_ref().filter(|_| self.leaves_whole(s)) else {
            return false;
        };
        let asked = whole
            .taken
            .borrow()
            .iter()
            .find(|(o, _)| o == s)
            .map(|t| t.1);
        asked.unwrap_or_else(|| {
            let taken = !leaves_some(doc, &whole.left, s);
            whole.taken.borrow_mut().push((s.clone(), taken));
            taken
        })
    }

    /// What takes the model to where the view draws it at a point (where
    /// it lies): the turn of the leg that shows it.
    pub(super) fn turn_at(&self, lying: Vec3) -> Transform {
        let spec = &self.placed.spec;
        spec.leg_turn(spec.leg_showing(lying))
    }

    /// What takes a hole of a body to where the view draws it, from `from`
    /// to `to` along its axis (where it lies): the turn of the first leg
    /// that shows one of its ends; None when the section leaves neither.
    pub(crate) fn turn_of_hole<K: Kernel>(
        &self,
        doc: &Document<K>,
        s: &Shown,
        from: Vec3,
        to: Vec3,
    ) -> Option<Transform> {
        self.drawn_placings(doc, s)
            .iter()
            .find(|on| [from, to].iter().any(|p| on.shows(self, on.drawn(*p))))
            .map(OnLeg::turn)
    }

    /// What takes points of bodies the view shows (each where it lies, with
    /// its body) to where the view draws them: the turn of the first place
    /// where it draws them all. A body left whole is drawn in front of the
    /// section's planes too, unless the section takes all of it away; None
    /// when a point's body is not drawn, or no one place shows them all.
    pub(crate) fn turn_of_points<K: Kernel>(
        &self,
        doc: &Document<K>,
        points: &[(&Shown, Vec3)],
    ) -> Option<Transform> {
        let placed: Vec<(Vec<OnLeg<'_>>, Vec3)> = points
            .iter()
            .map(|(s, p)| (self.drawn_placings(doc, s), *p))
            .collect();
        let (first, _) = placed.first()?;
        first
            .iter()
            .find(|at| {
                placed.iter().all(|(places, p)| {
                    places
                        .iter()
                        .any(|on| on.number() == at.number() && on.shows(self, on.drawn(*p)))
                })
            })
            .map(OnLeg::turn)
    }

    /// [`Self::turn_at`] of points of no body one leg shows all of; None
    /// when none does.
    pub(super) fn turn_of_all(&self, lying: &[Vec3]) -> Option<Transform> {
        match &self.legs {
            None => lying
                .iter()
                .all(|p| self.kept(*p))
                .then_some(Transform::IDENTITY),
            Some(legs) => legs
                .cut
                .iter()
                .find(|leg| lying.iter().all(|p| leg.shows(*p)))
                .map(|leg| leg.turn),
        }
    }

    /// Where the model's point drawn at `drawn` on a cut face lies, and the
    /// leg that cuts it there, as a pick keeps it.
    pub(super) fn lying_on_cut(&self, drawn: Vec3) -> (Vec3, Option<u32>) {
        let p = self.placed.spec.project(drawn);
        self.legs
            .iter()
            .flat_map(|legs| &legs.cut)
            .filter(|leg| leg.axis.is_some())
            .find(|leg| leg.cuts.iter().any(|cut| cut.holds(p, p)))
            .map_or((drawn, None), |leg| {
                (leg.back.apply_point(drawn), pick_leg(leg.number))
            })
    }
}

/// A pick given on an angled section without its leg, with the first leg
/// that shows it; any other as it is.
pub(super) fn with_leg<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: ViewPick,
) -> ViewPick {
    if pick.leg.is_some()
        || pick.drawn.is_some()
        || pick.crossing.is_some()
        || view.placed.spec.turned_legs() < 2
    {
        return pick;
    }
    let Some(s) = view.placement(pick.body, pick.path()) else {
        return pick;
    };
    let leg = view
        .placings(s)
        .iter()
        .find(|on| doc.resolve_placed(view, s, on, &pick).is_ok())
        .and_then(OnLeg::pick_leg);
    ViewPick { leg, ..pick }
}

/// The turns of the legs that show an edge (its curve where it lies), as a
/// view draws it: one for each leg it runs on, none of them for a view
/// without an angled section but where it lies.
pub(crate) fn edge_turns(spec: &ViewSpec, curve: &CurveGeometry) -> Vec<Transform> {
    if spec.turned_legs() < 2 {
        return vec![Transform::IDENTITY];
    }
    (0..spec.turned_legs())
        .filter(|leg| {
            let parts = spec.leg_parts(*leg, false);
            let shown = |p: Vec3| parts.iter().any(|part| part.contains(p));
            match curve {
                CurveGeometry::Line { start, end } => {
                    !segment_pieces(&parts, *start, *end).is_empty()
                }
                CurveGeometry::Circle {
                    center,
                    normal,
                    radius,
                    start,
                    end,
                } => annotate::arc_points3(*center, *normal, *radius, *start, *end)
                    .into_iter()
                    .any(shown),
                CurveGeometry::Other { start, end, .. } => shown(*start) || shown(*end),
            }
        })
        .map(|leg| spec.leg_turn(leg))
        .collect()
}

/// [`edge_turns`] of an edge that is no line and no circle by the points
/// along it, where they lie: one for each leg that shows some of it, its
/// ends or not.
pub(crate) fn points_turns(spec: &ViewSpec, points: &[Vec3]) -> Vec<Transform> {
    if spec.turned_legs() < 2 {
        return vec![Transform::IDENTITY];
    }
    (0..spec.turned_legs())
        .filter(|leg| {
            let parts = spec.leg_parts(*leg, false);
            points
                .windows(2)
                .any(|w| !segment_pieces(&parts, w[0], w[1]).is_empty())
        })
        .map(|leg| spec.leg_turn(leg))
        .collect()
}
