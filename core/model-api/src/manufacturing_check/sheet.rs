// SPDX-License-Identifier: MIT
//! The Manufacturing Check of sheet metal (mitcad#7292): the blank as the
//! Flat Pattern develops it (its holes to the bends, the edge and one
//! another, how small they are, whether it goes on the machine's sheet),
//! and the bends of the folded part (their flanges, inside radii, lengths
//! and reliefs, and whether the part meets itself in the Bend Order). A
//! board or a laser cut sheet has the blank's checks only: it is not bent
//! in a press.
//!
//! The limits are the body's own Sheet Rules'. What is found in the flat
//! pattern is shown on the folded part (`FlatPattern::front_point`).

use serde_json::{Value, json};

use super::super::ApiError;
use super::super::print::PrintLocal;
use super::limits::{FromDesign, Limits};
use super::{Checked, Finding, Level, Measure, Part, Place, Solid, stopped};
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::exchange::Refinement;
use mitcad_model::features::sheet_limits::{
    HOLE_TO_BEND, HOLE_TO_EDGE, LimitSize, SMALLEST_HOLE, SMALLEST_WEB,
};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::manufacturing::flat::{self, Contour, Fault, Sheet, SheetLimits};
use mitcad_model::manufacturing::limits::LimitGroup;
use mitcad_model::notice::FeatureError;
use mitcad_model::sheet::flat::{FlatBend, FlatPattern};
use mitcad_model::sheet::flat_dxf::{FlatPiece, outline_loops};
use mitcad_model::sheet::folding::Progress;
use mitcad_model::sheet::process::SheetProcess;
use mitcad_model::sheet::{SheetDomainRef, SheetState};
use mitcad_vec3::{Vec3, cross, dot, norm, sub};

type P = [f64; 2];

/// How far an arc's lines may be off it, mm.
const SAG: f64 = 1e-3;
/// A step off a line to the material beside it, mm.
const BESIDE: f64 = 0.05;
/// A Tear's slit this near a bend's end relieves it, mm.
const SLIT: f64 = 0.25;
/// Bends turned further than this are hems and closed bends, folded in a
/// tool of their own: no flange height, no radius of the rules'.
const HEM: f64 = 175.0;

/// A body's limits, and whether it is bent in a press.
struct One {
    body: BodyUid,
    limits: Limits,
    metal: bool,
}

/// What the check reads of the design.
pub(super) struct Prepared {
    /// Those of the first body, for the list.
    pub limits: Limits,
    sheets: Vec<One>,
}

pub(super) fn prepare<K: Kernel>(part: &Part<'_, K>) -> Result<Prepared, ApiError> {
    let sheets: Vec<One> = part
        .bodies
        .iter()
        .map(|body| limits_of(part, body.uid))
        .collect();
    Ok(Prepared {
        limits: sheets.first().map(|s| s.limits.clone()).unwrap_or_default(),
        sheets,
    })
}

impl Prepared {
    /// What the findings depend on besides the bodies and the limits.
    pub fn inputs<K: Kernel>(&self, part: &Part<'_, K>) -> Value {
        let result = part.doc.last_result();
        Value::Array(
            self.sheets
                .iter()
                .map(|sheet| {
                    let order = sheet
                        .metal
                        .then(|| part.doc.bend_order(sheet.body).ok())
                        .flatten();
                    json!([
                        sheet.limits.json(),
                        sheet.metal,
                        result
                            .sheets
                            .get(&sheet.body)
                            .map(|s| s.version.to_string()),
                        order,
                    ])
                })
                .collect(),
        )
    }
}

fn limits_of<K: Kernel>(part: &Part<'_, K>, body: BodyUid) -> One {
    let doc = part.doc;
    let result = doc.last_result();
    let metal = doc.sheet_process_of_body(body) == SheetProcess::Metal;
    let rules_uid = result.sheets.get(&body).map(|s| s.value.rules);
    let rules = rules_uid.and_then(|uid| result.sheet_rules.get(&uid));
    let name = rules_uid
        .and_then(|uid| doc.feature(uid))
        .map(|f| f.name.clone())
        .unwrap_or_default();
    let mut design = Vec::new();
    if let Some(rules) = rules {
        let rules = &rules.value;
        let t = rules.thickness;
        let own = rules.manufacturing.clone().unwrap_or_default();
        let mut size = |key, size: &Option<LimitSize<f64>>, times: f64| {
            design.push(match size {
                Some(size) => FromDesign::new(key, Some(size.at(t)), "sheet_rules", name.clone()),
                None => FromDesign::new(key, Some(times * t), "default", ""),
            });
        };
        size("hole_to_bend", &own.hole_to_bend, HOLE_TO_BEND);
        size("hole_to_edge", &own.hole_to_edge, HOLE_TO_EDGE);
        size("smallest_hole", &own.smallest_hole, SMALLEST_HOLE);
        size("smallest_web", &own.smallest_web, SMALLEST_WEB);
        let mut from_rules = |key, value: Option<f64>| {
            if let Some(value) = value {
                design.push(FromDesign::new(
                    key,
                    Some(value),
                    "sheet_rules",
                    name.clone(),
                ));
            }
        };
        from_rules("bend_radius", Some(rules.bend_radius));
        from_rules(
            "blank_width",
            own.largest_blank.as_ref().map(|b| b.width.min(b.length)),
        );
        from_rules(
            "blank_length",
            own.largest_blank.as_ref().map(|b| b.width.max(b.length)),
        );
        from_rules("longest_bend", own.longest_bend);
    }
    let bending: &[&str] = if metal {
        &[]
    } else {
        &[
            "hole_to_bend",
            "bend_radius",
            "longest_bend",
            "flange_ratio",
        ]
    };
    One {
        body,
        limits: Limits::new(LimitGroup::Sheet, &part.def.limits, design, bending),
        metal,
    }
}

pub(super) fn check<K: Kernel>(
    part: &Part<'_, K>,
    prepared: &Prepared,
) -> Result<Checked, ApiError> {
    let mut out = Checked::default();
    for (index, sheet) in prepared.sheets.iter().enumerate() {
        part.doc.print_stop()?;
        let solid = Solid::read(part, index, &Refinement::default().tolerance())?;
        let mut findings = Vec::new();
        let outcome = part.doc.developed_flat_pattern(sheet.body);
        let state = part.doc.last_result().sheets.get(&sheet.body);
        let reason = match (&outcome, state) {
            (Ok(outcome), Some(state)) => match outcome.as_ref() {
                Ok(pattern) => {
                    let work = Work {
                        part,
                        solid: &solid,
                        pattern,
                        state: &state.value,
                        charts: charts(pattern)?,
                        limits: &sheet.limits,
                        metal: sheet.metal,
                    };
                    work.check(&mut findings, &mut out.notes)?;
                    None
                }
                Err(failure) => Some(failure.diagnostics.join("; ")),
            },
            (Err(error), _) => Some(error.to_string()),
            (Ok(_), None) => Some("this body is not a sheet metal body".to_owned()),
        };
        if let Some(reason) = reason {
            let reason = FeatureError::from_text(&reason).message;
            findings.push(Finding::new(
                "no_flat_pattern",
                "No flat pattern",
                Level::Problem,
                format!("The flat pattern cannot be made: {reason}"),
                "Change the part so that it can be laid flat.",
            ));
        }
        out.findings.extend(findings.iter().map(|f| solid.json(f)));
    }
    Ok(out)
}

/// A closed outline of a flat pattern as the measuring takes it: a whole
/// circle, else a polygon as fine as [`SAG`].
fn contour(pieces: &[FlatPiece]) -> Contour {
    if let Some((center, radius)) = whole_circle(pieces) {
        return Contour::circle(center, radius);
    }
    Contour::chained(
        pieces
            .iter()
            .map(|piece| match piece {
                FlatPiece::Line(a, b) => vec![*a, *b],
                FlatPiece::Polyline(points) => points.clone(),
                FlatPiece::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => {
                    let step = 2.0 * (1.0 - (SAG / radius).min(1.0)).acos();
                    let n = ((sweep / step).ceil() as usize).clamp(4, 720);
                    (0..=n)
                        .map(|i| {
                            let a = start + sweep * i as f64 / n as f64;
                            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
                        })
                        .collect()
                }
            })
            .collect(),
    )
}

/// The circle that arcs make together, going all the way round.
fn whole_circle(pieces: &[FlatPiece]) -> Option<(P, f64)> {
    let mut found: Option<(P, f64)> = None;
    let mut round = 0.0;
    for piece in pieces {
        let FlatPiece::Arc {
            center,
            radius,
            sweep,
            ..
        } = piece
        else {
            return None;
        };
        match found {
            None => found = Some((*center, *radius)),
            Some((c, r)) => {
                let apart = (c[0] - center[0]).hypot(c[1] - center[1]);
                if apart > 1e-6 || (r - radius).abs() > 1e-6 {
                    return None;
                }
            }
        }
        round += sweep;
    }
    found.filter(|_| (round - std::f64::consts::TAU).abs() < 1e-6)
}

/// A wall or a bend in the flat pattern: its outlines with their holes.
struct Chart {
    domain: SheetDomainRef,
    outer: Vec<Contour>,
    holes: Vec<Contour>,
    /// Its own coordinates in the flat pattern's: for a bend the way across
    /// it and along it.
    origin: P,
    across: P,
    along: P,
}

fn charts<S>(pattern: &FlatPattern<S>) -> Result<Vec<Chart>, ApiError> {
    let mut out = Vec::with_capacity(pattern.domains.len());
    for placed in &pattern.domains {
        let Some(patch) = pattern
            .developed
            .charts
            .iter()
            .find(|c| c.domain == placed.domain)
        else {
            continue;
        };
        let to_flat = placed.to_flat;
        let mut chart = Chart {
            domain: placed.domain,
            outer: Vec::new(),
            holes: Vec::new(),
            origin: to_flat.origin,
            across: to_flat.x_axis,
            along: to_flat.y_axis,
        };
        for of in outline_loops(&patch.regions).map_err(ApiError)? {
            let flat = contour(&of.pieces).moved(&|p| to_flat.point(p));
            if of.outer {
                chart.outer.push(flat);
            } else {
                chart.holes.push(flat);
            }
        }
        out.push(chart);
    }
    Ok(out)
}

/// A straight bend in the flat pattern: across it is `across` (unit) from
/// its start line at 0 to `width`, along it `along`.
struct Zone<'a> {
    bend: &'a FlatBend,
    contour: &'a Contour,
    origin: P,
    across: P,
    along: P,
    width: f64,
}

struct Work<'a, K: Kernel> {
    part: &'a Part<'a, K>,
    solid: &'a Solid,
    pattern: &'a FlatPattern<K::Shape>,
    state: &'a SheetState,
    charts: Vec<Chart>,
    limits: &'a Limits,
    metal: bool,
}

impl<K: Kernel> Work<'_, K> {
    fn check(&self, findings: &mut Vec<Finding>, notes: &mut Vec<String>) -> Result<(), ApiError> {
        let mut sheet = Sheet::default();
        for of in outline_loops(&self.pattern.regions).map_err(ApiError)? {
            let contour = contour(&of.pieces);
            if of.outer {
                sheet.outer.push(contour);
            } else {
                sheet.holes.push(contour);
            }
        }
        let zones = self.zones();
        sheet.bends = zones.iter().map(|z| z.contour.clone()).collect();
        self.holes(&sheet, &zones, findings)?;
        self.blank(&sheet, findings);
        if self.metal {
            for zone in &zones {
                self.bend(zone, &zones, &sheet, findings);
            }
            self.collision(notes, findings)?;
        }
        Ok(())
    }

    /// The straight bends' zones.
    fn zones(&self) -> Vec<Zone<'_>> {
        let mut out = Vec::new();
        for bend in &self.pattern.bends {
            // A crease, a formed lip and a kerf bend are no press's bends.
            if bend.curved || !bend.crease.is_empty() || !bend.slits.is_empty() {
                continue;
            }
            let domain = SheetDomainRef::Bend(bend.bend);
            let Some(chart) = self.charts.iter().find(|c| c.domain == domain) else {
                continue;
            };
            out.extend(chart.outer.iter().map(|contour| Zone {
                bend,
                contour,
                origin: chart.origin,
                across: chart.across,
                along: chart.along,
                width: bend.allowance,
            }));
        }
        out
    }

    fn holes(
        &self,
        sheet: &Sheet,
        zones: &[Zone<'_>],
        findings: &mut Vec<Finding>,
    ) -> Result<(), ApiError> {
        let cancelled = self.part.cancelled();
        let limits = SheetLimits {
            hole_to_bend: self.limits.value("hole_to_bend"),
            hole_to_edge: self.limits.value("hole_to_edge"),
            smallest_hole: self.limits.value("smallest_hole"),
            smallest_web: self.limits.value("smallest_web"),
        };
        for found in flat::check(sheet, &limits, &cancelled).map_err(stopped)? {
            let distance = found.span.distance;
            let (is, needs) = (self.part.length(distance), self.part.length(found.needed));
            let (finding, holes) = match found.fault {
                Fault::HoleToBend { hole, .. } => (
                    Finding::new(
                        "hole_to_bend",
                        "Holes near a bend",
                        Level::Problem,
                        if distance > 1e-3 {
                            format!("A hole is {is} from a bend; this sheet needs {needs}.")
                        } else {
                            format!(
                                "A hole reaches into a bend; this sheet needs {needs} between them."
                            )
                        },
                        "Move the hole or add a relief.",
                    ),
                    vec![hole],
                ),
                Fault::HoleToEdge { hole } => (
                    Finding::new(
                        "hole_to_edge",
                        "Holes near the edge",
                        Level::Problem,
                        format!("A hole is {is} from the edge; this sheet needs {needs}."),
                        "Move the hole inwards, or cut it open to the edge.",
                    ),
                    vec![hole],
                ),
                Fault::Web { first, second } => (
                    Finding::new(
                        "web",
                        "Narrow webs",
                        Level::Problem,
                        format!(
                            "The web between two holes is {is} wide; this sheet needs {needs}."
                        ),
                        "Move the holes apart or join them.",
                    ),
                    vec![first, second],
                ),
                Fault::SmallHole { hole } => (
                    Finding::new(
                        "small_hole",
                        "Small holes",
                        Level::Problem,
                        format!("A hole is {is} wide; the smallest in this sheet is {needs}."),
                        "Make the hole larger, or drill it after the sheet is cut.",
                    ),
                    vec![hole],
                ),
                Fault::NarrowSlot { hole } => (
                    Finding::new(
                        "narrow_slot",
                        "Narrow slots",
                        Level::Problem,
                        format!("A slot is {is} wide; the narrowest in this sheet is {needs}."),
                        "Make the slot wider.",
                    ),
                    vec![hole],
                ),
            };
            let mut place = self.hole_place(holes.iter().map(|h| &sheet.holes[*h]));
            if let Fault::HoleToBend { bend, .. } = found.fault {
                place.faces.extend(self.bend_faces(zones[bend].bend));
            }
            findings.push(
                finding
                    .measuring(Measure::Length, distance, Some(found.needed))
                    .at(place),
            );
        }
        Ok(())
    }

    fn blank(&self, sheet: &Sheet, findings: &mut Vec<Finding>) {
        let (Some(width), Some(length)) = (
            self.limits.value("blank_width"),
            self.limits.value("blank_length"),
        ) else {
            return;
        };
        let most = [width.max(length), width.min(length)];
        let points: Vec<P> = sheet
            .outer
            .iter()
            .flat_map(|c| match c.circle {
                Some(_) => c.rim(720, 0.0),
                None => c.points.clone(),
            })
            .collect();
        let Some(sides) = flat::blank(&points, Some(most)) else {
            return;
        };
        let Some(over) = (0..2).find(|&i| sides[i] > most[i] + 1e-3) else {
            return;
        };
        let text = |mm: f64| self.part.length(mm);
        findings.push(
            Finding::new(
                "blank",
                "Blank too large",
                Level::Problem,
                format!(
                    "The blank is {} by {}; the largest sheet is {} by {}.",
                    text(sides[0]),
                    text(sides[1]),
                    text(most[0]),
                    text(most[1])
                ),
                "Make the part in two pieces, or have it cut from a larger sheet.",
            )
            .measuring(Measure::Length, sides[over], Some(most[over])),
        );
    }

    fn bend(
        &self,
        zone: &Zone<'_>,
        zones: &[Zone<'_>],
        sheet: &Sheet,
        findings: &mut Vec<Finding>,
    ) {
        let part = self.part;
        let t = self.pattern.thickness;
        let bend = zone.bend;
        let turned = bend.angle.to_degrees().abs();
        let at = || self.bend_place(zone);
        // The bend's extent along its line, and its pieces' ends.
        let v = |p: P| {
            (p[0] - zone.origin[0]) * zone.along[0] + (p[1] - zone.origin[1]) * zone.along[1]
        };
        let (low, high) = zone
            .contour
            .points
            .iter()
            .map(|p| v(*p))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| {
                (l.min(x), h.max(x))
            });
        let long = high - low;
        if let Some(most) = self.limits.value("longest_bend")
            && long > most + 1e-3
        {
            findings.push(
                Finding::new(
                    "long_bend",
                    "Bends too long",
                    Level::Problem,
                    format!(
                        "A bend is {} long; the longest that can be bent is {}.",
                        part.length(long),
                        part.length(most)
                    ),
                    "Interrupt the bend, or have it bent in a longer press.",
                )
                .measuring(Measure::Length, long, Some(most))
                .at(at()),
            );
        }
        if turned >= HEM {
            return;
        }
        if let Some(least) = self.limits.value("bend_radius")
            && bend.radius < least - 1e-3
        {
            findings.push(
                Finding::new(
                    "bend_radius",
                    "Tight bends",
                    Level::Warning,
                    format!(
                        "A bend has an inside radius of {}; these sheet rules bend to {}.",
                        part.length(bend.radius),
                        part.length(least)
                    ),
                    "Use the radius of the sheet rules, or check that the sheet does not crack.",
                )
                .measuring(Measure::Length, bend.radius, Some(least))
                .at(at()),
            );
        }
        // How high each side stands inside the bend: its flat part and the
        // bend's own setback.
        let setback = bend.radius * (turned.min(90.0) / 2.0).to_radians().tan();
        let needed = self.limits.need("flange_ratio") * t + setback;
        let stops: Vec<&Contour> = sheet
            .outer
            .iter()
            .chain(
                zones
                    .iter()
                    .filter(|other| other.bend.bend != bend.bend)
                    .map(|other| other.contour),
            )
            .collect();
        for side in [0.0, 1.0] {
            let outward = if side == 0.0 {
                [-zone.across[0], -zone.across[1]]
            } else {
                zone.across
            };
            let on = |v: f64, off: f64| -> P {
                std::array::from_fn(|i| {
                    zone.origin[i]
                        + side * zone.width * zone.across[i]
                        + v * zone.along[i]
                        + off * outward[i]
                })
            };
            const RAYS: usize = 33;
            let reach = (0..RAYS)
                .map(|i| low + long * (i as f64 + 0.5) / RAYS as f64)
                .filter_map(|v| flat::reach(on(v, 1e-3), outward, &stops))
                .map(|r| r + 1e-3)
                .fold(None, |most: Option<f64>, r| {
                    Some(most.map_or(r, |m| m.max(r)))
                });
            if let Some(reach) = reach
                && reach + setback < needed - 1e-2
            {
                let height = reach + setback;
                let mut place = at();
                let far =
                    self.box_of(&[on(low, 0.0), on(high, 0.0), on(low, reach), on(high, reach)]);
                place.bounds = joined(place.bounds, far);
                findings.push(
                    Finding::new(
                        "short_flange",
                        "Short flanges",
                        Level::Problem,
                        format!(
                            "A flange is {} high inside its bend; this bend needs {}.",
                            part.length(height),
                            part.at_least(needed)
                        ),
                        "Make the flange higher.",
                    )
                    .measuring(Measure::Length, height, Some(needed))
                    .at(place),
                );
            }
            // Material of a wall that goes on beside the bend's end, on
            // its start line: nothing relieves it.
            for (end, way) in [(low, -1.0), (high, 1.0)] {
                let beside = on(end + way * BESIDE, BESIDE / 50.0);
                let corner = on(end, 0.0);
                if self.on_wall(beside)
                    && !self.slit_at(corner)
                    && !sheet.holes.iter().any(|h| h.beside(corner, 1e-3))
                {
                    let mut place = at();
                    place.bounds = self
                        .box_of(&[corner, on(end - way * t, 0.0), on(end + way * BESIDE, t)])
                        .or(place.bounds);
                    findings.push(
                        Finding::new(
                            "no_relief",
                            "Bends without a relief",
                            Level::Problem,
                            "A bend ends inside the sheet without a relief: the sheet tears there.",
                            "Give the flange a bend relief, or cut the sheet beside it.",
                        )
                        .at(place),
                    );
                }
            }
        }
    }

    /// Whether a flat point is on the material of a flat wall.
    fn on_wall(&self, p: P) -> bool {
        self.charts.iter().any(|chart| {
            matches!(chart.domain, SheetDomainRef::Panel(_))
                && chart.outer.iter().any(|c| c.holds(p))
                && !chart.holes.iter().any(|c| c.holds(p))
        })
    }

    fn slit_at(&self, p: P) -> bool {
        self.pattern
            .tears
            .iter()
            .any(|tear| Contour::polygon(vec![tear.start, tear.end]).beside(p, SLIT))
    }

    fn collision(
        &self,
        notes: &mut Vec<String>,
        findings: &mut Vec<Finding>,
    ) -> Result<(), ApiError> {
        if self.pattern.bends.is_empty() {
            return Ok(());
        }
        let plan = match self.part.doc.folding(self.pattern.body) {
            Ok(plan) => plan,
            Err(error) => {
                let reason = FeatureError::from_text(&error.to_string()).message;
                notes.push(format!(
                    "Whether the part meets itself while it is bent is not checked: {reason}"
                ));
                return Ok(());
            }
        };
        let cancelled = self.part.cancelled();
        let whole = Progress {
            share: 1.0,
            together: false,
        };
        let Some(found) = plan.first_collision(whole, &cancelled).map_err(stopped)? else {
            return Ok(());
        };
        let mut place = Place {
            faces: Vec::new(),
            bounds: None,
        };
        for wall in found.places {
            let of = self.wall_place(wall.domain);
            place.faces.extend(of.faces);
            place.bounds = joined(place.bounds, of.bounds);
        }
        findings.push(
            Finding::new(
                "bend_collision",
                "The part meets itself while it is bent",
                Level::Problem,
                "The part runs into itself while it is bent in this order.",
                "Change the Bend Order, or make the walls that meet smaller.",
            )
            .at(place),
        );
        Ok(())
    }

    /// Where a flat point is on the folded part; a point at the edge of
    /// the material a little beside it.
    fn on_part(&self, p: P) -> Option<Vec3> {
        let offsets = [[0.0, 0.0], [1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];
        offsets.iter().find_map(|o| {
            let q = [p[0] + 0.02 * o[0], p[1] + 0.02 * o[1]];
            let chart = self
                .charts
                .iter()
                .find(|chart| chart.outer.iter().any(|c| c.holds(q)))?;
            self.pattern.front_point(self.state, chart.domain, q)
        })
    }

    fn box_of(&self, points: &[P]) -> Option<(Vec3, Vec3)> {
        around(points.iter().filter_map(|p| self.on_part(*p)))
    }

    /// Holes on the folded part: the faces of their walls, those whose
    /// every corner is no farther from the hole's edge than the sheet is
    /// thick.
    fn hole_place<'c>(&self, holes: impl Iterator<Item = &'c Contour>) -> Place {
        let t = self.pattern.thickness;
        let mut place = Place {
            faces: Vec::new(),
            bounds: None,
        };
        for hole in holes {
            let rim: Vec<Vec3> = hole
                .rim(24, 0.02)
                .into_iter()
                .filter_map(|p| self.on_part(p))
                .collect();
            let step = hole.narrow_side() * 0.2;
            let within = (t * 1.02 + 0.05).powi(2) + step * step;
            let near = |p: Vec3| {
                rim.iter().any(|r| {
                    let d = sub(p, *r);
                    dot(d, d) <= within
                })
            };
            if !rim.is_empty() {
                place.faces.extend(self.faces_where(&near));
            }
            place.bounds = joined(place.bounds, around(rim.into_iter()));
        }
        place
    }

    /// The faces with every corner where `inside` says.
    fn faces_where(&self, inside: &dyn Fn(Vec3) -> bool) -> Vec<usize> {
        let mesh = &self.solid.faced.mesh;
        let kept: Vec<bool> = mesh.vertices.iter().map(|v| inside(*v)).collect();
        let mut whole: std::collections::BTreeMap<usize, bool> = Default::default();
        for (triangle, face) in mesh.triangles.iter().zip(&self.solid.faced.faces) {
            let all = triangle.iter().all(|v| kept[*v as usize]);
            *whole.entry(*face as usize).or_insert(true) &= all;
        }
        whole
            .into_iter()
            .filter_map(|(face, all)| all.then_some(face))
            .collect()
    }

    /// The two rounded faces of a bend.
    fn bend_faces(&self, bend: &FlatBend) -> Vec<usize> {
        let Some(domain) = self.state.bends.iter().find(|b| b.id == bend.bend) else {
            return Vec::new();
        };
        let at = &domain.folded_embedding;
        let t = self.pattern.thickness;
        self.solid
            .surfaces()
            .filter(|(_, surface)| match surface {
                SurfaceGeometry::Cylinder {
                    origin,
                    axis,
                    radius,
                } => {
                    let same = |r: f64| (radius - r).abs() < 1e-3;
                    norm(cross(*axis, at.axis)) < 1e-6
                        && norm(cross(sub(*origin, at.centre), at.axis)) < 1e-3
                        && (same(at.inside_radius) || same(at.inside_radius + t))
                }
                _ => false,
            })
            .map(|(face, _)| face)
            .collect()
    }

    fn bend_place(&self, zone: &Zone<'_>) -> Place {
        Place {
            faces: self.bend_faces(zone.bend),
            bounds: self.box_of(&zone.contour.points),
        }
    }

    /// A wall or a bend by its part of the flat pattern.
    fn wall_place(&self, domain: SheetDomainRef) -> Place {
        if let SheetDomainRef::Bend(id) = domain
            && let Some(bend) = self.pattern.bends.iter().find(|b| b.bend == id)
        {
            let mut points: Vec<P> = Vec::new();
            for line in bend.centerlines.iter().chain(&bend.tangents) {
                points.extend([line.start, line.end]);
            }
            return Place {
                faces: self.bend_faces(bend),
                bounds: self.box_of(&points),
            };
        }
        let points: Vec<P> = self
            .charts
            .iter()
            .filter(|c| c.domain == domain)
            .flat_map(|c| &c.outer)
            .flat_map(|c| c.rim(48, -0.02))
            .collect();
        let bounds = self.box_of(&points);
        let faces = bounds.map_or_else(Vec::new, |(min, max)| {
            let pad = self.pattern.thickness + 0.1;
            self.faces_where(&|p| (0..3).all(|a| p[a] >= min[a] - pad && p[a] <= max[a] + pad))
        });
        Place { faces, bounds }
    }
}

fn around(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.fold(None, |found, p| joined(found, Some((p, p))))
}

fn joined(a: Option<(Vec3, Vec3)>, b: Option<(Vec3, Vec3)>) -> Option<(Vec3, Vec3)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((
            std::array::from_fn(|i| a.0[i].min(b.0[i])),
            std::array::from_fn(|i| a.1[i].max(b.1[i])),
        )),
        (a, b) => a.or(b),
    }
}
