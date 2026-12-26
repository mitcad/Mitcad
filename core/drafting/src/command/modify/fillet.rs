// SPDX-License-Identifier: MIT
//! Fillet and Chamfer (mitcad#4742): two objects picked, each kept on the
//! side of its pick, run to where they meet and rounded with an arc of the
//! fillet radius (Fillet) or cut with a line at the chamfer distances
//! (Chamfer). A radius or distances of 0 leave a sharp corner. Two
//! segments of one polyline round or cut the corner between them, and
//! Polyline does every corner of a polyline. The radius and the distances
//! are kept in the drawing (`$FILLETRAD`, `$CHAMFERA`, `$CHAMFERB`).
//!
//! Fillet joins lines and arcs (where they meet is geom2d's
//! [`meet_results`], the arc [`fillet_at`]); Chamfer joins lines.

use mitcad_geom2d::bulge::BulgePath;
use mitcad_geom2d::fillet::{Leg, fillet_at};
use mitcad_geom2d::geometry::{Curve2, P2, add, angle_after, dist, scale, sub, unit};
use mitcad_geom2d::meet::{MeetEnd, NoMeet, meet_results};

use super::super::pick::{Picked, picked};
use super::super::{Ask, Command, Context, Request, Step, Value};
use super::{
    Shape, add_above, entity, kind_of, path_of, polyline_of, set_kind, set_setting, setting,
};
use crate::entity::{EntityKind, Line as LineEntity};
use crate::space::{Drafting, SpaceId};

const FILLETRAD: &str = "$FILLETRAD";
const CHAMFERA: &str = "$CHAMFERA";
const CHAMFERB: &str = "$CHAMFERB";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    First,
    Radius,
    FirstDistance,
    SecondDistance,
    Polyline,
    Second,
}

/// The commands `fillet` and `chamfer`.
#[derive(Default)]
pub struct FilletCommand {
    chamfer: bool,
    stage: Stage,
    first: Option<Picked>,
}

/// A new run of Fillet.
pub fn make_fillet() -> Box<dyn Command> {
    Box::<FilletCommand>::default()
}

/// A new run of Chamfer.
pub fn make_chamfer() -> Box<dyn Command> {
    Box::new(FilletCommand {
        chamfer: true,
        ..FilletCommand::default()
    })
}

/// The fillet radius and the chamfer distances as the drawing keeps them.
fn radius(drafting: &Drafting) -> f64 {
    setting(drafting, FILLETRAD).unwrap_or(0.0).max(0.0)
}

fn distances(drafting: &Drafting) -> (f64, f64) {
    let a = setting(drafting, CHAMFERA).unwrap_or(0.0).max(0.0);
    (a, setting(drafting, CHAMFERB).unwrap_or(a).max(0.0))
}

impl Command for FilletCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let units = drafting.units();
        match self.stage {
            Stage::First if self.chamfer => {
                let (a, b) = distances(drafting);
                let prompt = format!(
                    "First line (distances {} and {})",
                    units.show_length(a),
                    units.show_length(b)
                );
                Request::new(Ask::Entity, &prompt)
                    .option("distance", "Distance")
                    .option("polyline", "Polyline")
            }
            Stage::First => {
                let prompt = format!(
                    "First object (radius {})",
                    units.show_length(radius(drafting))
                );
                Request::new(Ask::Entity, &prompt)
                    .option("radius", "Radius")
                    .option("polyline", "Polyline")
            }
            Stage::Radius => Request::new(Ask::Distance, "Fillet radius")
                .default(Value::Distance(radius(drafting))),
            Stage::FirstDistance => Request::new(Ask::Distance, "First chamfer distance")
                .default(Value::Distance(distances(drafting).0)),
            Stage::SecondDistance => Request::new(Ask::Distance, "Second chamfer distance")
                .default(Value::Distance(distances(drafting).0)),
            Stage::Polyline => Request::new(Ask::Entity, "Polyline"),
            Stage::Second if self.chamfer => Request::new(Ask::Entity, "Second line"),
            Stage::Second => Request::new(Ask::Entity, "Second object"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let not_negative = "The value must not be negative.";
        match self.stage {
            Stage::First => match value {
                Value::Option(id) if id == "radius" && !self.chamfer => {
                    self.stage = Stage::Radius;
                    Ok(Step::Next)
                }
                Value::Option(id) if id == "distance" && self.chamfer => {
                    self.stage = Stage::FirstDistance;
                    Ok(Step::Next)
                }
                Value::Option(id) if id == "polyline" => {
                    self.stage = Stage::Polyline;
                    Ok(Step::Next)
                }
                value => match picked(&value, cx.drafting, cx.space)? {
                    None => Ok(Step::Done),
                    Some(pick) => {
                        self.first = Some(pick);
                        self.stage = Stage::Second;
                        Ok(Step::Next)
                    }
                },
            },
            Stage::Radius | Stage::FirstDistance | Stage::SecondDistance => {
                let Value::Distance(d) = value else {
                    return Err("Type a length.".to_string());
                };
                if d < 0.0 || !d.is_finite() {
                    return Err(not_negative.to_string());
                }
                self.stage = match self.stage {
                    Stage::Radius => {
                        set_setting(cx.drafting, FILLETRAD, d);
                        Stage::First
                    }
                    Stage::FirstDistance => {
                        set_setting(cx.drafting, CHAMFERA, d);
                        // The second distance defaults to the first.
                        set_setting(cx.drafting, CHAMFERB, d);
                        Stage::SecondDistance
                    }
                    _ => {
                        set_setting(cx.drafting, CHAMFERB, d);
                        Stage::First
                    }
                };
                Ok(Step::Next)
            }
            Stage::Polyline => match picked(&value, cx.drafting, cx.space)? {
                None => {
                    self.stage = Stage::First;
                    Ok(Step::Next)
                }
                Some(pick) => {
                    every_corner(cx, pick, self.chamfer)?;
                    Ok(Step::Done)
                }
            },
            Stage::Second => {
                let Some(second) = picked(&value, cx.drafting, cx.space)? else {
                    self.stage = Stage::First;
                    self.first = None;
                    return Ok(Step::Next);
                };
                let first = self.first.ok_or("Pick the first object again.")?;
                if self.chamfer {
                    chamfer_two(cx, first, second)?;
                } else {
                    fillet_two(cx, first, second)?;
                }
                Ok(Step::Done)
            }
        }
    }
}

/// Rounds or cuts every corner of a polyline.
fn every_corner(cx: &mut Context<'_>, pick: Picked, chamfer: bool) -> Result<(), String> {
    let e = entity(cx, pick.handle)?;
    let EntityKind::Polyline(p) = &e.kind else {
        return Err("Pick a polyline.".to_string());
    };
    let mut path = path_of(p);
    let done = if chamfer {
        let (a, b) = distances(cx.drafting);
        path.chamfer_all(a, b)
    } else {
        path.fillet_all(radius(cx.drafting))
    };
    if done == 0 {
        return Err(if chamfer {
            "No corner of the polyline takes these distances.".to_string()
        } else {
            "No corner of the polyline takes this radius.".to_string()
        });
    }
    set_kind(cx, pick.handle, polyline_of(&path, p.width, p.linetype_gen))
}

/// The vertex between the segments of one polyline picked at `a` and `b`.
fn corner_between(path: &BulgePath, a: P2, b: P2) -> Result<usize, String> {
    let n = path.segments();
    let segment = |p: P2| (path.closest(p).0.floor().max(0.0) as usize).min(n.saturating_sub(1));
    let (i, j) = (segment(a), segment(b));
    let corner = if j == i + 1 {
        Some(j)
    } else if i == j + 1 {
        Some(i)
    } else if path.closed && n >= 3 && ((i == 0 && j == n - 1) || (j == 0 && i == n - 1)) {
        Some(0)
    } else {
        None
    };
    corner.ok_or_else(|| "Pick two segments of the polyline that meet at a corner.".to_string())
}

/// Rounds or cuts the corner of a polyline between two of its segments.
fn polyline_corner(
    cx: &mut Context<'_>,
    a: Picked,
    b: Picked,
    chamfer: bool,
) -> Result<(), String> {
    let e = entity(cx, a.handle)?;
    let EntityKind::Polyline(p) = &e.kind else {
        return Err("Pick two different objects.".to_string());
    };
    let mut path = path_of(p);
    let corner = corner_between(&path, a.at, b.at)?;
    if chamfer {
        let (d1, d2) = distances(cx.drafting);
        path.chamfer_vertex(corner, d1, d2)?;
    } else {
        path.fillet_vertex(corner, radius(cx.drafting))?;
    }
    set_kind(cx, a.handle, polyline_of(&path, p.width, p.linetype_gen))
}

/// A line or an arc an entity is; refused in words otherwise.
fn line_or_arc(kind: &EntityKind, lines_only: bool) -> Result<Curve2, String> {
    let refusal = if lines_only {
        "A chamfer joins two lines; pick two segments of one polyline for its corner."
    } else {
        "A fillet joins lines and arcs; pick two segments of one polyline for its corner."
    };
    match (kind, Shape::of(kind)) {
        (EntityKind::Line(_), Some(Shape::Curve(c))) => Ok(c),
        (EntityKind::Arc(_), Some(Shape::Curve(c))) if !lines_only => Ok(c),
        _ => Err(refusal.to_string()),
    }
}

/// Why two objects do not meet, in words.
fn no_meet(why: NoMeet) -> String {
    match why {
        NoMeet::NotLineOrArc => "The objects must be lines or arcs.",
        NoMeet::Parallel => "The lines are parallel: they do not meet.",
        NoMeet::Collinear => "The lines lie on one line: they meet at no corner.",
        NoMeet::Apart => "The objects do not meet, however far they are extended.",
        NoMeet::Concentric => "The arcs are about one center: they do not meet.",
        NoMeet::Collapses => "Where they meet, an object would shrink to nothing.",
    }
    .to_string()
}

/// Where two picked lines or arcs meet, each kept on the side of its pick.
fn meet(a: &Curve2, a_at: P2, b: &Curve2, b_at: P2) -> Result<(P2, MeetEnd, MeetEnd), String> {
    let results = meet_results(a, a_at, b, b_at).map_err(no_meet)?;
    let first = results
        .into_iter()
        .next()
        .ok_or_else(|| no_meet(NoMeet::Collapses))?;
    Ok((first.point, first.a, first.b))
}

/// A curve as it leaves the corner where it meets the other.
fn leg(end: &MeetEnd, corner: P2) -> Leg {
    match end.curve {
        Curve2::Arc {
            center,
            radius,
            start,
            end: stop,
        } => Leg::Arc {
            center,
            radius,
            ccw: !end.moves_end,
            sweep: stop - start,
        },
        Curve2::Line { a, b } => {
            let far = if end.moves_end { a } else { b };
            Leg::Line {
                dir: unit(sub(far, corner)),
                len: dist(far, corner),
            }
        }
        _ => Leg::Line {
            dir: [1.0, 0.0],
            len: 0.0,
        },
    }
}

/// A curve met at the corner with its moving end taken to `to` instead.
fn cut_back(end: &MeetEnd, to: P2) -> Curve2 {
    match end.curve {
        Curve2::Line { a, b } => {
            if end.moves_end {
                Curve2::Line { a, b: to }
            } else {
                Curve2::Line { a: to, b }
            }
        }
        Curve2::Arc {
            center,
            radius,
            start,
            end: stop,
        } => {
            let angle = (to[1] - center[1]).atan2(to[0] - center[0]);
            if end.moves_end {
                Curve2::Arc {
                    center,
                    radius,
                    start,
                    end: angle_after(start, angle),
                }
            } else {
                Curve2::Arc {
                    center,
                    radius,
                    start: angle,
                    end: angle_after(angle, stop),
                }
            }
        }
        ref other => other.clone(),
    }
}

/// The properties of what joins two objects: theirs when they share them,
/// else the drawing's current ones.
fn shared_common(
    cx: &Context<'_>,
    a: &crate::entity::Entity,
    b: &crate::entity::Entity,
) -> crate::entity::Common {
    if a.common == b.common {
        a.common.clone()
    } else {
        cx.drafting.new_common()
    }
}

/// Fillets two lines or arcs (or two segments of one polyline).
fn fillet_two(cx: &mut Context<'_>, a: Picked, b: Picked) -> Result<(), String> {
    if a.handle == b.handle {
        return polyline_corner(cx, a, b, false);
    }
    let (ea, eb) = (entity(cx, a.handle)?, entity(cx, b.handle)?);
    let (ca, cb) = (line_or_arc(&ea.kind, false)?, line_or_arc(&eb.kind, false)?);
    let (corner, ma, mb) = meet(&ca, a.at, &cb, b.at)?;
    let r = radius(cx.drafting);
    if r <= 0.0 {
        set_kind(cx, a.handle, kind_of(&ma.curve))?;
        return set_kind(cx, b.handle, kind_of(&mb.curve));
    }
    let (la, lb) = (leg(&ma, corner), leg(&mb, corner));
    let f =
        fillet_at(corner, &la, &lb, r).ok_or("No arc of this radius fits between the objects.")?;
    let slack = 1e-9 * (la.length() + lb.length()).max(1.0);
    if f.along[0] > la.length() + slack || f.along[1] > lb.length() + slack {
        return Err("The radius is too large for these objects.".to_string());
    }
    let common = shared_common(cx, &ea, &eb);
    set_kind(cx, a.handle, kind_of(&cut_back(&ma, f.touch[0])))?;
    set_kind(cx, b.handle, kind_of(&cut_back(&mb, f.touch[1])))?;
    // The arc the shorter way round between where it touches them.
    let angle = |p: P2| (p[1] - f.center[1]).atan2(p[0] - f.center[0]);
    let (s, e) = (angle(f.touch[0]), angle(f.touch[1]));
    let (start, end) = if angle_after(s, e) - s <= std::f64::consts::PI {
        (s, angle_after(s, e))
    } else {
        (e, angle_after(e, s))
    };
    let arc = Curve2::Arc {
        center: f.center,
        radius: r,
        start,
        end,
    };
    add_above(cx, common, kind_of(&arc), b.handle)?;
    Ok(())
}

/// Chamfers two lines (or two straight segments of one polyline).
fn chamfer_two(cx: &mut Context<'_>, a: Picked, b: Picked) -> Result<(), String> {
    if a.handle == b.handle {
        return polyline_corner(cx, a, b, true);
    }
    let (ea, eb) = (entity(cx, a.handle)?, entity(cx, b.handle)?);
    let (ca, cb) = (line_or_arc(&ea.kind, true)?, line_or_arc(&eb.kind, true)?);
    let (corner, ma, mb) = meet(&ca, a.at, &cb, b.at)?;
    let (d1, d2) = distances(cx.drafting);
    if d1 <= 0.0 && d2 <= 0.0 {
        set_kind(cx, a.handle, kind_of(&ma.curve))?;
        return set_kind(cx, b.handle, kind_of(&mb.curve));
    }
    let (la, lb) = (leg(&ma, corner), leg(&mb, corner));
    let slack = 1e-9 * (la.length() + lb.length()).max(1.0);
    if d1 > la.length() + slack || d2 > lb.length() + slack {
        return Err("The distances are too large for these lines.".to_string());
    }
    let ta = add(corner, scale(la.direction(corner), d1));
    let tb = add(corner, scale(lb.direction(corner), d2));
    let common = shared_common(cx, &ea, &eb);
    set_kind(cx, a.handle, kind_of(&cut_back(&ma, ta)))?;
    set_kind(cx, b.handle, kind_of(&cut_back(&mb, tb)))?;
    add_above(
        cx,
        common,
        EntityKind::Line(LineEntity { start: ta, end: tb }),
        b.handle,
    )?;
    Ok(())
}
