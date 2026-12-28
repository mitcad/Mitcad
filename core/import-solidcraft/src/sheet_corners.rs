// SPDX-License-Identifier: MIT
//! The corners the file closes without a word about them (mitcad#7343; of
//! path flanges and hems mitcad#7345).
//!
//! When an edge flange, a path flange or a hem is made, SolidCraft closes
//! the corner of each of its bends with every bend before it
//! (`close_flange_corners`, `close_corners_on` in
//! `crates/doc/src/sheet_surface_features.rs`), as a `butt` corner with the
//! sheet rule's gap. [`corner_of`] is its rule for which bends make a
//! corner, read off MitCad's sheet:
//!
//! - The bends are taken at their outer sharps, the lines where the outer
//!   faces of the two panels a bend joins meet. A fold has none and closes
//!   no corner.
//! - A hem (and a fold of a half turn) has none either: it is taken at its
//!   tangent lines and closes corners with other hems alone, where those
//!   lines cross within the thickness of both hems' ends. Legs over one
//!   face meet when their heights differ by less than the thickness.
//! - The sharps cross near an end of each bend: no further than the two
//!   bends' setbacks and the thickness. On one panel the corner is one its
//!   material fills; across a corner gap or a bend between two panels the
//!   sharps come within four thicknesses of each other.
//! - The two walls rise to the same side of the line they meet on, and that
//!   line stands at least 15 degrees off both bends.
//! - Where a third bend holds a wall's side at the corner, the file closes
//!   the corner with that bend's wall instead. Two walls on the outside of
//!   the bend between their panels stay open in the file too.
//! - Two edges of one flange that meet at an inside corner are parted by a
//!   slit.
//!
//! A corner a Corner Seam gives exactly (`facing_ends` in
//! [`super::sheet_walls`]) gets one, unless the design closes it its own way,
//! in the flange or in a later step; the feature's note says why any other
//! stays open. A path flange of one line is an edge flange; of more lines,
//! the file makes each next bend on the wall's edge as the corner left it,
//! which a Corner Seam after them all does not. Two hems over one face that
//! make a corner are mitred by the later one, a Flange with the rule's gap as
//! its Corner Gap (mitcad#7348). MitCad miters hems whose edges end at one
//! point; the file also those that end within the thickness of the corner.
//! Such a hem's step is a placeholder that says so ([`HEMS_MEET`]).

use std::f64::consts::PI;

use mitcad_import_base::geom::{add, cross, distance, dot, norm, scale, sub, unit};
use mitcad_model::sheet::{BendDomain, BendId, PanelId, SheetDomainRef, SheetEmbedding, SheetGap};
use mitcad_model::{BodyUid, ComponentUid, FeatureDef, FeatureUid, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::kinds as k;

use super::sheet_walls::{EdgePlace, EdgeWall, NO_FLANGE, TWO_PANELS};
use super::{Importer, NotMapped};

type V3 = [f64; 3];

/// The least sine of the angle between a bend and the line its wall meets
/// the other one on: 15 degrees (the file's `MITRE_MIN_SIN`).
const LEAST_SINE: f64 = 0.258_819_045_102_520_74;

/// Why a corner at a path flange of several lines stays open.
const PATH_GOES_ON: &str = "a wall of it goes on into a further bend of its path: the file moves such a wall's end up into that bend, where MitCad's Corner Seam moves it only up to where the bend starts";

/// Why a corner of two hems whose legs stand clear of each other stays open.
const HEM_BENDS: &str = "the file runs the two hems' bends on to the corner with their legs, where MitCad's Corner Seam moves the legs alone";

/// Why a hem that meets another at a corner does not come in.
pub(super) const HEMS_MEET: &str = "a hem of it meets another hem at a corner where MitCad does not miter them as the file does: MitCad miters the legs of two hems whose edges end at one point of a flat face, with a corner gap above 0";

/// A bend at its outer sharp, or a hem at its tangent line, seen from one of
/// the two panels it joins.
#[derive(Debug, Clone, Copy)]
struct Sharp {
    bend: BendId,
    /// The panel it is seen from, and the wall past it.
    panel: PanelId,
    wall: PanelId,
    /// The bend's ends on the sharp.
    ends: [V3; 2],
    /// Out of the panel, past the bend.
    out: V3,
    /// Along the wall, away from the bend.
    rise: V3,
    /// Out of the bend's outer side, square to the panel and to the wall.
    panel_normal: V3,
    wall_normal: V3,
    /// From the sharp to the lines the bend starts and ends at; none of a
    /// hem.
    setback: f64,
    /// Half a turn, which has no sharp.
    hem: bool,
    /// From a hem's tangent line on the panel to the one on the wall; the
    /// sharp of another bend lies on both.
    over: V3,
}

/// The direction from the first of a bend's ends to the other, and how far
/// it is.
fn along([a, b]: [V3; 2]) -> Option<(V3, f64)> {
    Some((unit(sub(b, a))?, distance(a, b)))
}

impl Sharp {
    /// How far a point lies from the bend's sharp, between its ends.
    fn away_from(&self, p: V3) -> f64 {
        let [a, b] = self.ends;
        let d = sub(b, a);
        let t = (dot(sub(p, a), d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
        distance(p, add(a, scale(d, t)))
    }

    /// A hem on a panel's edge between `ends` (on the face it folds away
    /// from, whose normal is `normal`), which leaves the panel along `out`:
    /// its bend's outer radius is `outer`.
    fn hem(
        (bend, panel, wall): (BendId, PanelId, PanelId),
        ends: [V3; 2],
        out: V3,
        normal: V3,
        outer: f64,
    ) -> Self {
        Sharp {
            bend,
            panel,
            wall,
            ends,
            out,
            rise: scale(out, -1.0),
            panel_normal: normal,
            wall_normal: scale(normal, -1.0),
            setback: 0.0,
            hem: true,
            over: scale(normal, -2.0 * outer),
        }
    }
}

/// A bend seen from the panel that stays and from the one it moves; `None`
/// for a bend of more than half a turn or not between two panels. `edge` are
/// the ends (points beside the bend) of the edge it was made on, where the
/// import knows them: neighbours cut the bend itself back.
fn sharps(bend: &BendDomain, thickness: f64, edge: Option<[V3; 2]>) -> Option<[Sharp; 2]> {
    let (SheetDomainRef::Panel(held), SheetDomainRef::Panel(moved)) =
        (bend.stationary.domain, bend.moving.domain)
    else {
        return None;
    };
    let c = &bend.folded_embedding;
    if !(c.angle_extent > 1e-9 && c.angle_extent < PI + 1e-9) {
        return None;
    }
    let hem = c.angle_extent > PI - 1e-9;
    let axis = unit(c.axis)?;
    let (sin, cos) = c.angle_extent.sin_cos();
    let wall_normal = add(scale(c.radial_start, cos), scale(c.angular_direction, sin));
    let rise = sub(scale(c.angular_direction, cos), scale(c.radial_start, sin));
    let outer = c.inside_radius + thickness;
    let setback = if hem {
        0.0
    } else {
        outer * (c.angle_extent / 2.0).tan()
    };
    let over = if hem {
        scale(c.radial_start, -2.0 * outer)
    } else {
        [0.0; 3]
    };
    let sharp = add(
        c.centre,
        add(
            scale(c.radial_start, outer),
            scale(c.angular_direction, setback),
        ),
    );
    let along = match edge {
        Some(ends) => ends.map(|p| dot(sub(p, c.centre), axis)),
        None => [bend.axial_interval.first, bend.axial_interval.last],
    };
    let from_held = Sharp {
        bend: bend.id,
        panel: held,
        wall: moved,
        ends: along.map(|t| add(sharp, scale(axis, t))),
        out: c.angular_direction,
        rise,
        panel_normal: c.radial_start,
        wall_normal,
        setback,
        hem,
        over,
    };
    let from_moved = Sharp {
        panel: moved,
        wall: held,
        ends: from_held.ends.map(|p| add(p, over)),
        over: scale(over, -1.0),
        out: scale(rise, -1.0),
        rise: scale(c.angular_direction, -1.0),
        panel_normal: wall_normal,
        wall_normal: c.radial_start,
        ..from_held
    };
    Some([from_held, from_moved])
}

/// What lies between the panels two bends stand on.
#[derive(Debug, Clone, Copy)]
enum Between {
    /// They stand on one panel.
    Nothing,
    /// The gap of a closed corner.
    Gap,
    /// A bend with these ends on its sharp.
    Bend([V3; 2]),
}

/// What the file makes of two bends' corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Corner {
    /// None: the walls stay as they are.
    None,
    /// Closed, the walls cut on the line they meet on.
    Closed,
    /// An inside corner between two edges of one flange, parted by a slit.
    Slit,
}

/// What the file makes of the corner of the bend `new` with `old`, a bend
/// before it. `one_flange`: the two stand on edges of one flange that meet;
/// `others` are the sheet's other bends.
fn corner_of(
    new: &Sharp,
    old: &Sharp,
    between: Between,
    one_flange: bool,
    others: &[Sharp],
    thickness: f64,
) -> Corner {
    // A hem closes no corner with a bend that has a sharp.
    if new.hem != old.hem {
        return Corner::None;
    }
    let (Some((way_new, long_new)), Some((way_old, long_old))) = (along(new.ends), along(old.ends))
    else {
        return Corner::None;
    };
    let across = !matches!(between, Between::Nothing);
    // Where the two sharps cross on the panel, or come nearest each other.
    let turn = cross(way_new, way_old);
    let seen = if across { turn } else { new.panel_normal };
    let size = dot(turn, seen);
    if size.abs() <= 1e-12 {
        return Corner::None;
    }
    let apart = sub(old.ends[0], new.ends[0]);
    let at_new = dot(cross(apart, way_old), seen) / size;
    let at_old = dot(cross(apart, way_new), seen) / size;
    let place_new = add(new.ends[0], scale(way_new, at_new));
    let place_old = add(old.ends[0], scale(way_old, at_old));
    if across && distance(place_new, place_old) > 4.0 * thickness {
        return Corner::None;
    }
    let reach = new.setback + old.setback + thickness;
    let nearer = |at: f64, long: f64| if at < long / 2.0 { 0.0 } else { long };
    let (end_new, end_old) = (nearer(at_new, long_new), nearer(at_old, long_old));
    if (at_new - end_new).abs() > reach || (at_old - end_old).abs() > reach {
        return Corner::None;
    }
    // From the corner along each bend.
    let away = |way: V3, end: f64| if end == 0.0 { way } else { scale(way, -1.0) };
    let (away_new, away_old) = (away(way_new, end_new), away(way_old, end_old));
    if !across {
        let filled = dot(away_old, new.out) < -1e-9 && dot(away_new, old.out) < -1e-9;
        if !filled {
            return if one_flange {
                Corner::Slit
            } else {
                Corner::None
            };
        }
        let holds = |wall: PanelId, way: V3, place: V3| {
            others.iter().any(|o| {
                o.panel == wall
                    && along(o.ends).is_some_and(|(other, _)| norm(cross(other, way)) > 0.1)
                    && o.away_from(place) <= reach
            })
        };
        if holds(new.wall, way_new, add(place_new, new.over))
            || holds(old.wall, way_old, add(place_old, old.over))
        {
            return Corner::None;
        }
    }
    if let Between::Bend(bend) = between {
        let Some((way, long)) = along(bend) else {
            return Corner::None;
        };
        let at = dot(sub(place_new, bend[0]), way);
        if (at - nearer(at, long)).abs() > reach {
            return Corner::None;
        }
    }
    // The line the walls meet on, up the new one. Walls in one plane meet on
    // the line that halves the corner between their bends, and so do hems'
    // legs whose material overlaps in height.
    let apart = sub(add(old.ends[0], old.over), add(new.ends[0], new.over));
    let level = if new.hem { thickness } else { thickness / 2.0 };
    let line = cross(new.wall_normal, old.wall_normal);
    let line = if norm(line) > 1e-9 {
        unit(line)
    } else if dot(new.wall_normal, old.wall_normal) > 0.0
        && dot(apart, new.wall_normal).abs() < level
    {
        unit(add(away_new, away_old))
    } else {
        None
    };
    let Some(line) = line else {
        return Corner::None;
    };
    let line = if dot(line, new.rise) < 0.0 {
        scale(line, -1.0)
    } else {
        line
    };
    if dot(line, new.rise) < LEAST_SINE || dot(line, old.rise) < LEAST_SINE {
        return Corner::None;
    }
    // On the outside of the bend between them the walls part as they rise.
    if matches!(between, Between::Bend(_)) && dot(line, away_new) < -1e-6 {
        return Corner::None;
    }
    Corner::Closed
}

/// The ends of the edge a wall stands on, less what it stops short of them.
fn edge_of(wall: &EdgeWall) -> Option<[V3; 2]> {
    let (start, end) = wall.place.ends?;
    let way = unit(sub(end, start))?;
    Some([
        add(start, scale(way, wall.set_back[0])),
        sub(end, scale(way, wall.set_back[1])),
    ])
}

/// A sheet's bends and closed corners, as the file's rule reads them.
struct Standing {
    thickness: f64,
    bends: Vec<[Sharp; 2]>,
    /// The walls the file parts at a closed corner.
    gaps: Vec<[PanelId; 2]>,
}

impl Standing {
    fn gap(&self, a: PanelId, b: PanelId) -> bool {
        self.gaps.contains(&[a, b]) || self.gaps.contains(&[b, a])
    }

    /// The ends of the bend that joins two panels at its sharp.
    fn bridge(&self, a: PanelId, b: PanelId) -> Option<[V3; 2]> {
        self.bends
            .iter()
            .flatten()
            .find(|s| !s.hem && s.panel == a && s.wall == b)
            .map(|s| s.ends)
    }

    /// The corner the file makes of the bend `new` with a bend before it, and
    /// that bend as seen from the panel it stands on there.
    fn corner(
        &self,
        new: &Sharp,
        before: &[Sharp; 2],
        one_flange: bool,
    ) -> Option<(Sharp, Corner)> {
        let [held, moved] = before;
        let p = new.panel;
        let (old, between) = if held.panel == p {
            (held, Between::Nothing)
        } else if moved.panel == p {
            (moved, Between::Nothing)
        } else if self.gap(p, held.panel) {
            (held, Between::Gap)
        } else if let Some(bend) = self.bridge(p, held.panel) {
            (held, Between::Bend(bend))
        } else if let Some(bend) = self.bridge(p, moved.panel) {
            (moved, Between::Bend(bend))
        } else {
            return None;
        };
        // A corner the flange closed its own way is a gap already.
        if self.gap(new.wall, old.wall) {
            return None;
        }
        let others: Vec<Sharp> = self
            .bends
            .iter()
            .flatten()
            .filter(|s| s.bend != new.bend && s.bend != old.bend)
            .copied()
            .collect();
        let corner = corner_of(new, old, between, one_flange, &others, self.thickness);
        (corner != Corner::None).then_some((*old, corner))
    }
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// The bends and closed corners of the sheet `body` as it is now.
    fn standing(&self, body: BodyUid) -> Option<Standing> {
        let state = self.doc.sheet_state_json(Some(body));
        let thickness = self.sheet_thickness(body)?;
        let list = |key: &str| state[key].as_array().cloned().unwrap_or_default();
        let mut gaps: Vec<[PanelId; 2]> = list("gaps")
            .into_iter()
            .filter_map(|g| serde_json::from_value::<SheetGap>(g).ok())
            .map(|g| g.panels)
            .collect();
        gaps.extend(&self.sheet_open_corners);
        // Folds have no sharp in the file; one of a half turn is a hem.
        let bends = list("bends")
            .into_iter()
            .filter_map(|b| serde_json::from_value::<BendDomain>(b).ok())
            .filter_map(|b| {
                let made = self.doc.feature(b.id.feature).map(|e| &e.def);
                let fold = matches!(made, Some(FeatureDef::SheetFold(_)));
                let wall = self.edge_wall(b.id.feature);
                sharps(&b, thickness, wall.and_then(edge_of)).filter(|[s, _]| s.hem || !fold)
            })
            .collect();
        Some(Standing {
            thickness,
            bends,
            gaps,
        })
    }

    /// Closes the corners the bends of `flanges`, what the step `f` made on
    /// the sheet `body` in the file's order, make with each other and with
    /// the bends before them, as the file does by itself: a note for each
    /// that stays open. `meet` are the pairs of the flanges whose edges have
    /// an end in common, `named` how many corners the step closes its own way.
    pub(super) fn close_corners(
        &mut self,
        f: &Feature,
        body: BodyUid,
        flanges: &[FeatureUid],
        meet: &[[usize; 2]],
        named: usize,
        component: ComponentUid,
    ) -> Vec<String> {
        let Some(mut standing) = self.standing(body) else {
            return Vec::new();
        };
        // The step's bends: a flange's one after another along its path.
        let mut own: Vec<(usize, Sharp)> = standing
            .bends
            .iter()
            .filter_map(|[s, _]| {
                let flange = flanges.iter().position(|f| *f == s.bend.feature)?;
                Some((flange, *s))
            })
            .collect();
        own.sort_by_key(|(flange, s)| (*flange, s.bend.slot));
        // Its walls' corners, each with the bends before it.
        let mut corners: Vec<[Sharp; 2]> = Vec::new();
        for (j, (flange, new)) in own.iter().enumerate() {
            let mut closed = Vec::new();
            for before in &standing.bends {
                let i = own.iter().position(|(_, s)| s.bend == before[0].bend);
                if i.is_some_and(|i| i >= j) {
                    continue;
                }
                let one_flange = i.is_some_and(|i| meet.contains(&[own[i].0, *flange]));
                if let Some((old, corner)) = standing.corner(new, before, one_flange) {
                    corners.push([old, *new]);
                    if corner == Corner::Closed {
                        closed.push([old.wall, new.wall]);
                    }
                }
            }
            // The path's next bend finds these walls parted.
            standing.gaps.extend(closed);
        }
        let later = self.corners_closed_later(f);
        let mut notes: Vec<String> = Vec::new();
        let mut made = named;
        for [old, new] in corners {
            let wall = |s: &Sharp| self.edge_wall(s.bend.feature).cloned();
            let walls = wall(&old).zip(wall(&new));
            if walls.as_ref().is_some_and(|(a, b)| {
                later.contains(&[a.flange, b.flange]) || later.contains(&[b.flange, a.flange])
            }) {
                self.sheet_open_corners.push([old.wall, new.wall]);
                continue;
            }
            let closed = match &walls {
                Some((earlier, wall)) => {
                    let name = format!("{} (corner {})", f.name, made + 1);
                    self.plain_corner(earlier, wall, &name, component)
                }
                None => Err(NotMapped::Unmapped(self.why_open([&old, &new]).to_owned())),
            };
            match closed {
                Ok(said) => {
                    made += 1;
                    notes.extend(said);
                }
                Err(NotMapped::Unmapped(why) | NotMapped::Failed(why)) => {
                    self.sheet_open_corners.push([old.wall, new.wall]);
                    notes.push(format!(
                        "a corner of its walls stays open, which the file closes: {why}"
                    ));
                }
            }
        }
        notes
    }

    /// Why a corner of two bends that are not both a known wall's on one
    /// edge ([`Self::edge_wall`]) stays open.
    fn why_open(&self, bends: [&Sharp; 2]) -> &'static str {
        // The import makes contour flanges of path flanges alone.
        let path = |s: &Sharp| {
            let made = self.doc.feature(s.bend.feature).map(|e| &e.def);
            matches!(made, Some(FeatureDef::SheetContourFlange(d)) if d.curves.len() > 1)
        };
        let [old, new] = bends;
        if new.hem {
            HEM_BENDS
        } else if !(path(old) || path(new)) {
            NO_FLANGE
        } else if old.panel != new.panel {
            TWO_PANELS
        } else {
            PATH_GOES_ON
        }
    }

    /// Whether the file closes a corner of a hem on the edge `place` with a
    /// hem that stands on the sheet: one over the sheet's back (`back`) or
    /// its front, of that inside radius.
    pub(super) fn hems_meet(
        &self,
        body: BodyUid,
        place: &EdgePlace,
        back: bool,
        radius: f64,
    ) -> bool {
        let Some(standing) = self.standing(body) else {
            return false;
        };
        let hem = || {
            let panel: PanelId = serde_json::from_value(place.boundary["panel"].clone()).ok()?;
            let charts = self.sheet_charts(body);
            let on = charts
                .iter()
                .find(|c| c.domain == SheetDomainRef::Panel(panel))?;
            let SheetEmbedding::Plane {
                front_frame,
                front_to_back_sign,
            } = &on.embedding
            else {
                return None;
            };
            let (start, end) = place.ends?;
            // From the front into the material: the edge's direction times
            // the way out of the panel (`EdgePlace::ends`).
            let into = scale(front_frame.normal(), front_to_back_sign.sign());
            let out = cross(into, unit(sub(end, start))?);
            let (normal, depth) = if back {
                (scale(into, -1.0), 0.0)
            } else {
                (into, standing.thickness)
            };
            let ends = [start, end].map(|p| add(p, scale(into, depth)));
            // It is not on the sheet: ids of nothing there.
            let feature = panel.feature;
            let slot = u32::MAX;
            Some(Sharp::hem(
                (BendId { feature, slot }, panel, PanelId { feature, slot }),
                ends,
                out,
                normal,
                radius + standing.thickness,
            ))
        };
        hem().is_some_and(|new| {
            standing.bends.iter().any(|before| {
                matches!(
                    standing.corner(&new, before, false),
                    Some((_, Corner::Closed))
                )
            })
        })
    }

    /// The wall the import made with MitCad's flange `flange`: an edge
    /// flange's, or the one wall of a path flange of one line.
    fn edge_wall(&self, flange: FeatureUid) -> Option<&EdgeWall> {
        self.sheet_walls
            .values()
            .flatten()
            .find(|w| w.flange == flange)
    }

    /// The flanges whose corner a later step of the file's closes its own way
    /// (`sheet_corner_join`), as far as the design is computed: past the
    /// timeline's marker only for a flange that is past it too.
    fn corners_closed_later(&self, f: &Feature) -> Vec<[FeatureUid; 2]> {
        let steps = &self.design.features;
        let active = self.design.active_len();
        let Some(at) = steps.iter().position(|s| s.id == f.id) else {
            return Vec::new();
        };
        let end = if at < active { active } else { steps.len() };
        steps[at + 1..end]
            .iter()
            .filter(|s| s.kind == "sheet_corner_join" && !s.suppressed)
            .filter_map(|s| {
                let join: k::CornerJoin = s.typed().ok()?;
                let wall = |name: &str| Some(self.joined_wall(name).ok()?.1.flange);
                Some([wall(&join.covering)?, wall(&join.covered)?])
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THICKNESS: f64 = 2.0;

    fn panel(feature: &str) -> PanelId {
        PanelId {
            feature: feature.parse().unwrap(),
            slot: 0,
        }
    }

    /// A bend of 2 inside on a panel, `degrees` up out of the plane z = 0
    /// towards +z, whose sharp runs from `a` to `b`, `out` of the panel.
    fn bend(feature: &str, on: &str, a: V3, b: V3, out: V3, up: V3, degrees: f64) -> Sharp {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let down = scale(up, -1.0);
        Sharp {
            bend: BendId {
                feature: feature.parse().unwrap(),
                slot: 0,
            },
            panel: panel(on),
            wall: panel(feature),
            ends: [a, b],
            out,
            rise: add(scale(out, cos), scale(up, sin)),
            panel_normal: down,
            wall_normal: add(scale(down, cos), scale(out, sin)),
            setback: 4.0 * (degrees.to_radians() / 2.0).tan(),
            hem: false,
            over: [0.0; 3],
        }
    }

    const UP: V3 = [0.0, 0.0, 1.0];
    const FRONT: V3 = [0.0, -1.0, 0.0];
    const RIGHT: V3 = [1.0, 0.0, 0.0];

    /// Walls along the edges y = 0 and x = 100 of a 100 x 50 panel.
    fn front(degrees: f64) -> Sharp {
        bend("F4", "F3", [0.0; 3], [100.0, 0.0, 0.0], FRONT, UP, degrees)
    }

    fn right(from: f64, degrees: f64) -> Sharp {
        let (a, b) = ([100.0, from, 0.0], [100.0, 50.0, 0.0]);
        bend("F5", "F3", a, b, RIGHT, UP, degrees)
    }

    /// The file closes the outside corners of walls on one panel that rise
    /// to one side and end near where their sharps cross; opposite walls,
    /// one that stops short, one down and a nearly flat one make no corner.
    #[test]
    fn walls_on_one_panel_make_the_files_corners() {
        let of = |new: &Sharp, old: &Sharp, one_flange: bool| {
            corner_of(new, old, Between::Nothing, one_flange, &[], THICKNESS)
        };
        assert_eq!(of(&right(4.0, 90.0), &front(90.0), false), Corner::Closed);
        assert_eq!(of(&right(4.0, 60.0), &front(90.0), false), Corner::Closed);
        // The setbacks are 4 each, the thickness 2: 10 is near enough.
        assert_eq!(of(&right(9.9, 90.0), &front(90.0), false), Corner::Closed);
        assert_eq!(of(&right(10.1, 90.0), &front(90.0), false), Corner::None);
        assert_eq!(of(&right(4.0, 3.0), &front(90.0), false), Corner::None);
        let (a, b) = ([0.0, 50.0, 0.0], [100.0, 50.0, 0.0]);
        let back = bend("F5", "F3", a, b, [0.0, 1.0, 0.0], UP, 90.0);
        assert_eq!(of(&back, &front(90.0), false), Corner::None);
        let (a, b) = ([100.0, 0.0, 0.0], [100.0, 50.0, 0.0]);
        let down = bend("F5", "F3", a, b, RIGHT, [0.0, 0.0, -1.0], 90.0);
        assert_eq!(of(&down, &front(90.0), false), Corner::None);
        // The panel runs on past the front wall: an inside corner, which only
        // two edges of one flange are parted at.
        let (a, b) = ([100.0, 0.0, 0.0], [100.0, -50.0, 0.0]);
        let inside = bend("F5", "F3", a, b, RIGHT, UP, 90.0);
        assert_eq!(of(&inside, &front(90.0), false), Corner::None);
        assert_eq!(of(&inside, &front(90.0), true), Corner::Slit);
    }

    /// Two hems over one face are closed where their edges meet, each end no
    /// further than the thickness from the corner, unless their legs lie
    /// clear of each other in height; a hem and a flange are not.
    #[test]
    fn hems_on_edges_that_meet_make_the_files_corners() {
        let hem = |of: &Sharp, over: V3, gap: f64| {
            let ids = (of.bend, of.panel, of.wall);
            Sharp::hem(
                ids,
                of.ends,
                of.out,
                scale(over, -1.0),
                gap / 2.0 + THICKNESS,
            )
        };
        let of =
            |new: &Sharp, old: &Sharp| corner_of(new, old, Between::Nothing, false, &[], THICKNESS);
        let first = hem(&front(90.0), UP, 3.0);
        assert_eq!(of(&hem(&right(0.0, 90.0), UP, 3.0), &first), Corner::Closed);
        assert_eq!(of(&hem(&right(1.9, 90.0), UP, 4.9), &first), Corner::Closed);
        assert_eq!(of(&hem(&right(2.1, 90.0), UP, 3.0), &first), Corner::None);
        assert_eq!(of(&hem(&right(0.0, 90.0), UP, 5.1), &first), Corner::None);
        let under = hem(&right(0.0, 90.0), scale(UP, -1.0), 3.0);
        assert_eq!(of(&under, &first), Corner::None);
        assert_eq!(of(&right(0.0, 90.0), &first), Corner::None);
    }

    /// Where a wall on the end of one of the two walls holds its side, the
    /// corner is not theirs: that wall closes with the one beside it, across
    /// the bend between their panels, when both lie inside it. Lips on two
    /// walls with a closed corner between them close theirs too.
    #[test]
    fn walls_across_a_bend_or_a_gap_make_the_files_corners() {
        // On the end x = 100 of the front wall, which rises from y = 0:
        // turned in over the panel, beside a right wall turned in likewise.
        let (a, b) = ([100.0, 0.0, 0.0], [100.0, 0.0, 20.0]);
        let end = bend("F6", "F4", a, b, RIGHT, [0.0, 1.0, 0.0], 90.0);
        let (new, old) = (right(0.0, 90.0), front(90.0));
        let held = corner_of(&new, &old, Between::Nothing, false, &[end], THICKNESS);
        assert_eq!(held, Corner::None);
        let across = Between::Bend(front(90.0).ends);
        assert_eq!(
            corner_of(&new, &end, across, false, &[], THICKNESS),
            Corner::Closed
        );
        // Both turned out, away from the bend's inside, they part.
        let (a, b) = ([100.0, 0.0, 0.0], [100.0, 0.0, 20.0]);
        let end = bend("F6", "F4", a, b, RIGHT, FRONT, 90.0);
        let (a, b) = ([100.0, 0.0, 0.0], [100.0, 50.0, 0.0]);
        let down = bend("F5", "F3", a, b, RIGHT, [0.0, 0.0, -1.0], 90.0);
        assert_eq!(
            corner_of(&down, &end, across, false, &[], THICKNESS),
            Corner::None
        );
        // Lips turned in at the top of the front and the right wall.
        let (a, b) = ([0.0, 0.0, 20.0], [100.0, 0.0, 20.0]);
        let first = bend("F6", "F4", a, b, UP, [0.0, 1.0, 0.0], 90.0);
        let (a, b) = ([100.0, 0.0, 20.0], [100.0, 50.0, 20.0]);
        let second = bend("F7", "F5", a, b, UP, [-1.0, 0.0, 0.0], 90.0);
        assert_eq!(
            corner_of(&second, &first, Between::Gap, false, &[], THICKNESS),
            Corner::Closed
        );
    }
}
