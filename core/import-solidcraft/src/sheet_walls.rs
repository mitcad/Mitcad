// SPDX-License-Identifier: MIT
//! The walls of the file's edge flanges (mitcad#7335): where they stand on
//! the sheet, how two of them meet at a corner, and a wall whose outline is
//! drawn in a sketch.
//!
//! - **Set-backs.** The file counts an edge's start and end along the edge
//!   with the sheet on the left, seen from outside the sheet's surface;
//!   MitCad's flange counts them along its boundary's own axial direction
//!   (`e x outward` = from the front into the material). The two run the
//!   same way where the file's surface is MitCad's front, else opposite
//!   ways ([`Importer::sheet_fronts`]). An end where the edge meets another
//!   edge of the same feature has no set-back.
//! - **Corners** (`sheet_corner_join`, a flange's `corners`): a `butt`
//!   corner cuts both walls square to their faces, half the gap off the
//!   plane that halves the corner, MitCad's Corner Seam `miter`; a
//!   `full_overlap` runs the covering wall over the other's whole thickness
//!   and ends the other the gap short of it, `overlap`. Two edge flanges
//!   at right angles to the sheet and to each other on one flat panel end
//!   their bends where their tangent lines cross in both programs, so
//!   there the seam is the same exact shape; other corners say why not.
//!   The corners the file closes without naming them are in
//!   [`super::sheet_corners`].
//! - **Outlines** (`profile`): the file draws the wall on one of its faces
//!   down to the bend's outer sharp, MitCad from the line the bend ends at.
//!   The wall's sketch is made on MitCad's own flange-wall plane from
//!   linked projections of the file's curves and a line along the bend.

use std::f64::consts::FRAC_PI_2;

use mitcad_import_base::geom::{add, distance, dot, scale, sub, unit};
use mitcad_model::sheet::{
    BendId, CylinderEmbedding, PanelId, SheetDomainRef, SheetEmbedding, SheetPatch,
};
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::sketch::project::{Projected, entities, project};
use mitcad_model::{
    BodyUid, ComponentUid, EntityUid, FeatureDef, FeatureUid, Kernel, SegmentGeometry, SketchFrame,
};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds as k;
use serde_json::{Value, json};

use super::names::{bend_source, edge_faces};
use super::{Importer, MapResult, Mapped, NotMapped};

/// How near (mm) two places on a sheet are one: the ends of edges that
/// meet, an outline's line on the bend's.
const SAME_PLACE: f64 = 1e-6;

/// Where an edge a feature picks lies on the sheet.
#[derive(Debug, Clone)]
pub(super) struct EdgePlace {
    pub boundary: Value,
    /// Whether the pick is on the sheet's back surface.
    pub back: bool,
    /// A straight edge's ends on the front surface, first the one MitCad's
    /// offsets count from.
    pub ends: Option<([f64; 3], [f64; 3])>,
}

impl EdgePlace {
    /// Whether an end of the other edge, on the same panel, lies at `p`.
    fn ends_at(&self, panel: &Value, p: [f64; 3]) -> bool {
        self.boundary["panel"] == *panel
            && self
                .ends
                .is_some_and(|(a, b)| [a, b].iter().any(|q| distance(*q, p) <= SAME_PLACE))
    }
}

/// Which ends of edge `i` meet another edge of the same feature: first the
/// one MitCad's offsets count from.
pub(super) fn meeting_ends(places: &[EdgePlace], i: usize) -> [bool; 2] {
    let Some((own, (start, end))) = places.get(i).and_then(|p| Some((p, p.ends?))) else {
        return [false; 2];
    };
    [start, end].map(|p| {
        places
            .iter()
            .enumerate()
            .any(|(j, other)| j != i && other.ends_at(&own.boundary["panel"], p))
    })
}

/// A wall the import made of an edge flange of the file, or of a path flange
/// of one line (the same wall, mitcad#7345), on one edge.
#[derive(Debug, Clone)]
pub(crate) struct EdgeWall {
    /// MitCad's flange.
    pub(super) flange: FeatureUid,
    pub(super) body: BodyUid,
    /// The edge it stands on, before the flange.
    pub(super) place: EdgePlace,
    /// The file's name of that edge.
    pub(super) name: Option<String>,
    /// How far (mm) it stops short of the edge's ends.
    pub(super) set_back: [f64; 2],
    /// The corner relief its feature asks for in place of the rule's.
    pub(super) relief: Option<String>,
}

/// Whether two edges on one panel have an end in common.
pub(super) fn edges_meet(a: &EdgePlace, b: &EdgePlace) -> bool {
    a.ends.is_some_and(|(start, end)| {
        [start, end]
            .iter()
            .any(|p| b.ends_at(&a.boundary["panel"], *p))
    })
}

/// The cylinder of a flange's bend.
fn bend_of(charts: &[SheetPatch], flange: FeatureUid) -> Option<&CylinderEmbedding> {
    let bend = SheetDomainRef::Bend(BendId {
        feature: flange,
        slot: 0,
    });
    match &charts.iter().find(|p| p.domain == bend)?.embedding {
        SheetEmbedding::Cylinder(c) => Some(c),
        _ => None,
    }
}

/// The flat wall of a flange.
fn wall_of(charts: &[SheetPatch], flange: FeatureUid) -> Option<&SheetPatch> {
    let panel = SheetDomainRef::Panel(PanelId {
        feature: flange,
        slot: 0,
    });
    charts.iter().find(|p| p.domain == panel)
}

/// The boundary at one end of a flange's wall, as a Corner Seam names it:
/// its one straight edge from the bend to the wall's far end, at the
/// largest coordinate along the bend (`last`) or the smallest. `None` when
/// the wall does not end so.
fn wall_end(charts: &[SheetPatch], flange: FeatureUid, last: bool) -> Option<Value> {
    // In the wall's chart x runs from the bend, y along it.
    let wall = wall_of(charts, flange)?;
    let [region] = wall.regions.as_slice() else {
        return None;
    };
    let sign = if last { 1.0 } else { -1.0 };
    let mut reach = (f64::INFINITY, f64::NEG_INFINITY);
    let mut found: Option<(f64, [f64; 2], &mitcad_model::sheet::MaterialEdge)> = None;
    for edge in &region.loops.first()?.edges {
        let SegmentGeometry::Line { start, end } = &edge.curve.geometry else {
            continue;
        };
        let at = |t: f64| [0, 1].map(|i| start[i] + (end[i] - start[i]) * t);
        let (a, b) = (at(edge.curve.range.first), at(edge.curve.range.last));
        reach = (reach.0.min(a[0]).min(b[0]), reach.1.max(a[0]).max(b[0]));
        let along = (a[0] - b[0]).abs() > SAME_PLACE && (a[1] - b[1]).abs() <= SAME_PLACE;
        if along && found.is_none_or(|(y, ..)| sign * a[1] > sign * y + SAME_PLACE) {
            found = Some((a[1], [a[0].min(b[0]), a[0].max(b[0])], edge));
        }
    }
    let (_, [from, to], edge) = found?;
    if from > reach.0 + SAME_PLACE || to < reach.1 - SAME_PLACE {
        return None;
    }
    Some(json!({"panel": {"feature": flange.to_string(), "slot": 0}, "curve": edge.piece.curve}))
}

/// Why a corner with a wall that no edge flange made is not closed.
pub(super) const NO_FLANGE: &str = "one of its two bends is not an edge flange's: its wall ends another way than a flange's does, and the corner would not be the same shape";

/// Why a corner of walls on two panels is not closed.
pub(super) const TWO_PANELS: &str = "its two walls stand on two panels of the sheet, so the bend between the panels runs into the corner, and the file ends the bends there another way than two flanges on one panel do";

fn unmapped(why: &str) -> NotMapped {
    NotMapped::Unmapped(why.to_owned())
}

/// The setbacks (0 the file's start, 1 its end) in the order of MitCad's
/// offsets on a sheet whose surface in the file is MitCad's front
/// (`Some(true)`), its back or not known. The order of two `equal` ones
/// does not matter.
pub(super) fn setback_order(front: Option<bool>, equal: bool) -> Result<[usize; 2], NotMapped> {
    match front {
        Some(false) => Ok([1, 0]),
        None if !equal => Err(unmapped(
            "it stops short of its edges' two ends by different lengths, and which end is the start follows from the sheet's surface, which the import knows only of a base flange's, a contour flange's and a converted body's sheet",
        )),
        _ => Ok([0, 1]),
    }
}

/// MitCad's seam of a corner of the file's `kind`; `covers` is the share of
/// the covered wall's thickness a partial overlap covers.
fn seam_type(kind: Option<&str>, covers: Option<f64>) -> Result<&'static str, NotMapped> {
    match (kind, covers) {
        (None | Some("butt"), _) => Ok("miter"),
        (Some("full_overlap"), _) => Ok("overlap"),
        (Some("partial_overlap"), Some(share)) if (share - 1.0).abs() <= SAME_PLACE => {
            Ok("overlap")
        }
        (Some("partial_overlap"), _) => Err(unmapped(
            "one wall covers only part of the other's thickness, where MitCad's Corner Seam runs a wall over the whole of it or ends both at the plane that halves the corner",
        )),
        _ => Err(unmapped(
            "its walls meet in a way this import does not know",
        )),
    }
}

/// Which ends of two walls face each other at the corner their edges make
/// (`true`: the end at the largest coordinate along the bend), or why a
/// Corner Seam does not give the file's corner there.
fn facing_ends(walls: [(&EdgeWall, &CylinderEmbedding); 2]) -> Result<[bool; 2], NotMapped> {
    let [(a, bend_a), (b, bend_b)] = walls;
    if a.place.boundary["panel"] != b.place.boundary["panel"] {
        return Err(unmapped(TWO_PANELS));
    }
    // Out of the panel, past each edge.
    let (out_a, out_b) = (bend_a.angular_direction, bend_b.angular_direction);
    let square = |c: &CylinderEmbedding| (c.angle_extent - FRAC_PI_2).abs() < 1e-9;
    if !square(bend_a) || !square(bend_b) || dot(out_a, out_b).abs() > 1e-9 {
        return Err(unmapped(
            "its walls do not stand at right angles to the sheet and to each other: the file then cuts their slanted ends through the bends too, where MitCad's Corner Seam runs the walls on square to the line they meet on",
        ));
    }
    if dot(bend_a.radial_start, bend_b.radial_start) < 0.0 {
        return Err("the two walls stand on opposite sides of the sheet".into());
    }
    let not_met = "the two walls do not meet at a corner of the sheet";
    let (ends_a, ends_b) = (a.place.ends.ok_or(not_met)?, b.place.ends.ok_or(not_met)?);
    // How far a point lies past the line a bend starts at.
    let past =
        |p: [f64; 3], bend: &CylinderEmbedding| dot(sub(p, bend.centre), bend.angular_direction);
    let middle = |(start, end): ([f64; 3], [f64; 3])| scale(add(start, end), 0.5);
    if past(middle(ends_a), bend_b) > 0.0 || past(middle(ends_b), bend_a) > 0.0 {
        return Err(unmapped(
            "its corner is an inside one: the file parts the sheet with a slit along that corner before it bends the walls, where MitCad's flanges cut their bends' reliefs",
        ));
    }
    // Each wall's end toward the other one.
    let toward = |(start, end): ([f64; 3], [f64; 3]), out: [f64; 3]| {
        let last = dot(sub(end, start), out) > 0.0;
        (last, if last { end } else { start })
    };
    let ((last_a, tip_a), (last_b, tip_b)) = (toward(ends_a, out_b), toward(ends_b, out_a));
    if past(tip_a, bend_b) < -SAME_PLACE
        || past(tip_b, bend_a) < -SAME_PLACE
        || a.set_back[usize::from(last_a)].abs() > SAME_PLACE
        || b.set_back[usize::from(last_b)].abs() > SAME_PLACE
    {
        return Err(not_met.into());
    }
    Ok([last_a, last_b])
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// The sheet's panels and bends as they are now.
    pub(super) fn sheet_charts(&self, body: BodyUid) -> Vec<SheetPatch> {
        let state = self.doc.sheet_state_json(Some(body));
        state["charts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| serde_json::from_value(c.clone()).ok())
            .collect()
    }

    /// The thickness of a sheet now (mm).
    pub(super) fn sheet_thickness(&self, body: BodyUid) -> Option<f64> {
        let state = self.doc.sheet_state_json(Some(body));
        let rules: FeatureUid = state["rules"].as_str()?.parse().ok()?;
        self.doc.sheet_rules_json(Some(rules))["rules"]["thickness"].as_f64()
    }

    /// The flange wall a corner's source edge name means, and the file's id
    /// of its flange.
    pub(super) fn joined_wall(&self, name: &str) -> Result<(u64, EdgeWall), NotMapped> {
        let source = bend_source(name).filter(|(id, _)| {
            self.design
                .feature(*id)
                .is_some_and(|f| matches!(f.kind.as_str(), "sheet_flange" | "sheet_path"))
        });
        let Some((flange, edge)) = source else {
            return Err(unmapped(NO_FLANGE));
        };
        let walls = self
            .sheet_walls
            .get(&flange)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let path = |id: u64| {
            self.design
                .feature(id)
                .is_some_and(|f| f.kind == "sheet_path")
        };
        let wall = match walls {
            // A path flange of several lines, whose walls are not kept.
            [] if path(flange) => return Err(unmapped(NO_FLANGE)),
            [] => return Err("the flange of one of its walls did not come in".into()),
            [one] => one,
            several => {
                let mut on = several
                    .iter()
                    .filter(|w| edge.is_some_and(|e| self.stands_on(w, e)));
                match (on.next(), on.next()) {
                    (Some(one), None) => one,
                    _ => {
                        return Err(
                            "which edge of a flange on several edges it closes is not found".into(),
                        );
                    }
                }
            }
        };
        Ok((flange, wall.clone()))
    }

    /// Whether a wall stands on the edge the file's face name `rim` bounds:
    /// the name of the edge it was picked by says so, or the sketch line of
    /// a base flange's rim (`F2:side:l3`).
    fn stands_on(&self, wall: &EdgeWall, rim: &str) -> bool {
        if let Some(name) = &wall.name {
            return edge_faces(name).contains(&rim);
        }
        let line = || {
            let (base, line) = rim.strip_prefix('F')?.split_once(":side:")?;
            let base = self.design.feature(base.parse().ok()?)?;
            let sketch = self.sketches.get(&base.def.get("sketch")?.as_u64()?)?;
            let curve = &wall.place.boundary["curve"];
            let segment = curve["segment"].as_str()?.split('[').next()?;
            (curve["sketch"].as_str()? == sketch.uid.to_string()).then_some(())?;
            Some(sketch.curve(line).ok()? == segment)
        };
        line().unwrap_or(false)
    }

    /// A corner closed as a step of its own.
    pub(super) fn sheet_corner_join(&mut self, f: &Feature, component: ComponentUid) -> MapResult {
        let join: k::CornerJoin = f.typed()?;
        let notes = self.corner_seam(f, component, &join, "", &f.name)?;
        Ok(Mapped::partial(notes))
    }

    /// The Corner Seam of the corner `join`, whose inputs are at `at` in
    /// `f`: the notes it gives.
    pub(super) fn corner_seam(
        &mut self,
        f: &Feature,
        component: ComponentUid,
        join: &k::CornerJoin,
        at: &str,
        name: &str,
    ) -> Result<Vec<String>, NotMapped> {
        let mut notes = Vec::new();
        let (a_id, a) = self.joined_wall(&join.covering)?;
        let (b_id, b) = self.joined_wall(&join.covered)?;
        if f.kind == "sheet_flange" && a_id != f.id && b_id != f.id {
            return Err("a corner it closes is between two other flanges".into());
        }
        if a.flange == b.flange {
            return Err("the two walls it closes are one".into());
        }
        if a.body != b.body {
            return Err("the two walls it closes are on two bodies".into());
        }
        let overlap = format!("{at}/overlap");
        let mut covers = None;
        if join.kind.as_deref() == Some("partial_overlap") {
            let value = self.value_at(f, &overlap, Kind::Length)?;
            let thickness = self
                .sheet_thickness(a.body)
                .ok_or("the sheet has no thickness here")?;
            covers = Some(value / thickness);
        }
        let seam = seam_type(join.kind.as_deref(), covers)?;
        if covers.is_some() && self.follows_a_parameter(f, &overlap) {
            notes.push(
                "one wall covers the other's whole thickness, as its overlap is now".to_owned(),
            );
        }
        let edges = self.seam_edges(&a, &b)?;
        let gap = if join.gap.is_some() {
            Some(self.slot(f, &format!("{at}/gap"))?)
        } else {
            None
        };
        notes.extend(self.add_seam([&a, &b], &edges, seam, gap, name, component)?);
        Ok(notes)
    }

    /// The ends of two walls that face each other at their corner, as a
    /// Corner Seam names them, or why a seam does not give the file's corner.
    fn seam_edges(&self, a: &EdgeWall, b: &EdgeWall) -> Result<[Value; 2], NotMapped> {
        let charts = self.sheet_charts(a.body);
        let gone = "a wall it closes is not there";
        let bend_a = bend_of(&charts, a.flange).ok_or(gone)?;
        let bend_b = bend_of(&charts, b.flange).ok_or(gone)?;
        let [last_a, last_b] = facing_ends([(a, bend_a), (b, bend_b)])?;
        let ends = [
            wall_end(&charts, a.flange, last_a),
            wall_end(&charts, b.flange, last_b),
        ];
        let [Some(end_a), Some(end_b)] = ends else {
            return Err(unmapped(
                "a wall of it does not end in one straight edge at the corner: the file moves the whole of such an end, where MitCad's Corner Seam runs a wall on from one edge",
            ));
        };
        Ok([end_a, end_b])
    }

    /// The Corner Seam between two walls' ends `edges`, `gap` wide (none:
    /// the sheet rule's gap): the notes it gives.
    fn add_seam(
        &mut self,
        [a, b]: [&EdgeWall; 2],
        edges: &[Value; 2],
        seam: &str,
        gap: Option<String>,
        name: &str,
        component: ComponentUid,
    ) -> Result<Vec<String>, NotMapped> {
        let rule = self.body_rule(a.body);
        let gap = match gap {
            Some(gap) => gap,
            None => {
                let gap = self.rule_expression(&rule, &rule.gap, Kind::Length)?;
                self.params.unnamed(self.doc, &gap)
            }
        };
        let def = json!({"type": "sheet_corner_seam", "body": a.body.to_string(),
            "edges": edges, "seam": seam, "gap": gap, "extend": true});
        self.add(&def, Some(name), component)?;
        // The file's notch is the open corner the two bends leave.
        let relief = b.relief.as_deref().or(a.relief.as_deref());
        Ok(if relief.unwrap_or(&rule.corner_shape) == "notch" {
            Vec::new()
        } else {
            vec!["the corner relief where its two bends meet is not cut".to_owned()]
        })
    }

    /// The Corner Seam of a corner the file closes by itself, a `butt`
    /// corner with the sheet rule's gap: `a` the earlier wall, `b` the later
    /// one, whose corner relief the file cuts there.
    pub(super) fn plain_corner(
        &mut self,
        a: &EdgeWall,
        b: &EdgeWall,
        name: &str,
        component: ComponentUid,
    ) -> Result<Vec<String>, NotMapped> {
        let edges = self.seam_edges(a, b)?;
        let seam = seam_type(None, None)?;
        self.add_seam([a, b], &edges, seam, None, name, component)
    }

    /// The hidden sketch of a flange's wall whose outline the file's sketch
    /// `profile` draws. `plain` is MitCad's flange on the whole edge with
    /// numbers for its values, without a length: made, measured and taken
    /// back, it says where the wall stands. With the sketch, how far the
    /// wall stops short of the edge's ends.
    pub(super) fn flange_outline(
        &mut self,
        profile: u64,
        plain: &Value,
        place: &EdgePlace,
        body: BodyUid,
        component: ComponentUid,
    ) -> Result<(FeatureUid, [f64; 2]), NotMapped> {
        let made = self
            .sketches
            .get(&profile)
            .cloned()
            .ok_or("the sketch of its outline did not come in")?;
        if self
            .design
            .feature(profile)
            .is_none_or(|s| self.component_of(s.component) != component)
        {
            return Err("the sketch of its outline is in another component".into());
        }
        let (start, end) = place.ends.ok_or("its edge is not straight")?;
        let mut plain = plain.clone();
        plain["length"] = json!({"mode": "tangent", "value": 1.0});
        let probe = self.add(&plain, None, component)?;
        let charts = self.sheet_charts(body);
        let thickness = self.sheet_thickness(body);
        self.doc.undo();
        self.params.forget_undone(self.doc);
        let gone = "the wall it would make is not there";
        let bend = bend_of(&charts, probe).ok_or(gone)?;
        let SheetEmbedding::Plane { front_frame, .. } =
            &wall_of(&charts, probe).ok_or(gone)?.embedding
        else {
            return Err(gone.into());
        };
        let thickness = thickness.ok_or("the sheet has no thickness here")?;
        // The frame of a flange's profile (`reference/sheet-metal.md`, "A
        // flange's profile sketch"): from the middle of the edge, x against
        // its axial direction, y along the wall from the line its bend ends
        // at.
        let along = front_frame.y_axis;
        let middle = scale(add(start, end), 0.5);
        let frame = SketchFrame {
            origin: add(
                front_frame.origin,
                scale(along, dot(sub(middle, front_frame.origin), along)),
            ),
            x_axis: scale(along, -1.0),
            y_axis: front_frame.x_axis,
        };
        // The file's sketch lies on one of the wall's faces.
        let depth = dot(sub(made.frame.o, frame.origin), frame.normal()).abs();
        let slack = SAME_PLACE * (1.0 + mitcad_import_base::geom::norm(made.frame.o));
        if dot(made.frame.normal(), frame.normal()).abs() < 1.0 - 1e-9
            || (depth > slack && (depth - thickness).abs() > slack)
        {
            return Err("its outline is not drawn on a face of its wall".into());
        }
        let Some(FeatureDef::Sketch(drawn)) = self.doc.feature(made.uid).map(|e| &e.def) else {
            return Err("its outline is no flat sketch".into());
        };
        let curves: Vec<Ref> = drawn
            .entities
            .iter()
            .filter(|e| !e.is_point() && !e.construction)
            .map(|e| e.as_ref())
            .collect();
        let mut next = 1u32;
        let mut fresh = || {
            next += 1;
            EntityUid(next - 1)
        };
        let mut all: Vec<Value> = Vec::new();
        let mut links: Vec<Value> = Vec::new();
        let mut outline: Vec<(EntityUid, Curve2)> = Vec::new();
        for curve in curves {
            let there = self
                .doc
                .sketch_entity_curve(made.uid, curve)
                .ok_or("a curve of its outline has no shape here")?;
            let projected = project(std::slice::from_ref(&there), &frame);
            let ours = entities(&projected, &mut fresh);
            for p in &projected {
                if let Projected::Curve(c) = p {
                    let own = ours.iter().find(|e| !e.is_point());
                    outline.push((
                        own.ok_or("a curve of its outline has no shape here")?.id,
                        c.clone(),
                    ));
                }
            }
            let ids: Vec<String> = ours.iter().map(|e| e.as_ref().to_string()).collect();
            links.push(
                json!({"source": {"sketch": made.uid.to_string(), "curve": curve.to_string()},
                "entities": ids, "by_geometry": true}),
            );
            for e in &ours {
                all.push(serde_json::to_value(e).map_err(|e| e.to_string())?);
            }
        }
        // The outer sharp lies this far below the line the bend ends at.
        let band = (bend.inside_radius + thickness) * (bend.angle_extent / 2.0).tan();
        let foot = Foot::of(&outline, band)?;
        // The wall's side on the bend, between the outline's two sides.
        let [origin, from, to, root] = std::array::from_fn(|_| fresh());
        let point = |id: EntityUid, x: f64, fixed: bool| json!({"id": format!("p{}", id.0), "type": "point", "at": [x, 0.0], "fixed": fixed});
        all.push(point(origin, 0.0, true));
        all.push(point(from, foot.x[0], false));
        all.push(point(to, foot.x[1], false));
        let root = format!("c{}", root.0);
        all.push(json!({"id": root, "type": "line",
            "start": format!("p{}", from.0), "end": format!("p{}", to.0)}));
        let on = |id: &str, p: EntityUid, curve: String| json!({"id": id, "type": "coincident", "point": format!("p{}", p.0), "entity": curve});
        let constraints = json!([
            on("k1", from, format!("c{}", foot.sides[0].0)),
            on("k2", to, format!("c{}", foot.sides[1].0)),
            {"id": "k3", "type": "horizontal", "line": root},
            on("k4", origin, root.clone()),
        ]);
        let plane = self.add_helper(
            &json!({"type": "construction_plane", "definition": {"type": "flange_wall",
                "origin": frame.origin, "x_axis": frame.x_axis, "y_axis": frame.y_axis}}),
            component,
        )?;
        let sketch = self.add_helper(
            &json!({"type": "sketch", "plane": plane.to_string(), "entities": all,
                "constraints": constraints, "dimensions": [], "projections": links}),
            component,
        )?;
        let way = unit(sub(end, start)).ok_or("its edge has no length")?;
        let [p, q] = foot.x.map(|x| dot(sub(frame.point([x, 0.0]), start), way));
        let set_back = [p.min(q), distance(start, end) - p.max(q)];
        Ok((sketch, set_back))
    }
}

/// The part of a flange's outline that lies in its bend: its bottom line on
/// the bend's outer sharp and its two sides, square to it up to the line
/// the bend ends at.
#[derive(Debug, PartialEq)]
struct Foot {
    /// Where the sides stand along the bend.
    x: [f64; 2],
    sides: [EntityUid; 2],
}

impl Foot {
    /// Read from an outline in the wall's frame, whose bend ends at `y` = 0
    /// and has its outer sharp at `-band`. What the file itself refuses
    /// fails here in words.
    fn of(outline: &[(EntityUid, Curve2)], band: f64) -> Result<Self, NotMapped> {
        let near = |a: f64, b: f64| (a - b).abs() <= SAME_PLACE;
        let bottom = |c: &Curve2| match c {
            Curve2::Line { a, b } if near(a[1], -band) && near(b[1], -band) => {
                Some([a[0].min(b[0]), a[0].max(b[0])])
            }
            _ => None,
        };
        let x = outline
            .iter()
            .filter_map(|(_, c)| bottom(c))
            .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
            .ok_or("its outline does not start on the edge the flange stands on")?;
        let mut sides = [None; 2];
        for (id, c) in outline {
            let (low, high) = c.bounds();
            if bottom(c).is_some() || low[1] >= -SAME_PLACE {
                continue;
            }
            let side = match c {
                Curve2::Line { a, b } if near(a[0], b[0]) && high[1] >= -SAME_PLACE => {
                    x.iter().position(|x| near(*x, a[0]))
                }
                _ => None,
            };
            let Some(side) = side else {
                return Err(
                    "its outline does not run straight across the bend: SolidCraft refuses a side that leans or breaks there, and a cut into the bend"
                        .into(),
                );
            };
            sides[side] = Some(*id);
        }
        let [Some(first), Some(last)] = sides else {
            return Err("its outline has no side at each end of the bend".into());
        };
        Ok(Self {
            x,
            sides: [first, last],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An outline's sides are found at the ends of its bottom line, and one
    /// that leans inside the bend is refused where a taper past it is not.
    #[test]
    fn an_outline_stands_square_across_its_bend() {
        let line = |id: u32, a: [f64; 2], b: [f64; 2]| (EntityUid(id), Curve2::Line { a, b });
        let outline = |right: [[f64; 2]; 2]| {
            vec![
                line(1, [-10.0, -4.0], [10.0, -4.0]),
                line(2, right[0], right[1]),
                line(3, right[1], [10.0, 16.0]),
                line(4, [10.0, 16.0], [-10.0, 6.0]),
                line(5, [-10.0, 6.0], [-10.0, -4.0]),
            ]
        };
        let foot = Foot::of(&outline([[10.0, -4.0], [10.0, 0.0]]), 4.0).ok();
        assert_eq!(
            foot,
            Some(Foot {
                x: [-10.0, 10.0],
                sides: [EntityUid(5), EntityUid(2)],
            })
        );
        let leaning = Foot::of(&outline([[10.0, -4.0], [9.0, 2.0]]), 4.0);
        assert!(matches!(leaning, Err(NotMapped::Failed(_))));
    }

    /// Two walls 90 degrees up at the corner (100, 0) of a 100 x 50 sheet,
    /// bent at radius 2 inside, 2 thick: along y = 0 and along x = 100, the
    /// second made after the first took the sheet's edge back to y = 4.
    fn walls() -> [(EdgeWall, CylinderEmbedding); 2] {
        let wall = |start: [f64; 3], end: [f64; 3], out: [f64; 3], centre: [f64; 3]| {
            let place = EdgePlace {
                boundary: json!({"panel": {"feature": "F3", "slot": 0}}),
                back: true,
                ends: Some((start, end)),
            };
            (
                EdgeWall {
                    flange: "F4".parse().unwrap(),
                    body: BodyUid::new("F3".parse().unwrap(), 0),
                    place,
                    name: None,
                    set_back: [0.0; 2],
                    relief: None,
                },
                CylinderEmbedding {
                    centre,
                    axis: sub(end, start),
                    radial_start: [0.0, 0.0, -1.0],
                    angular_direction: out,
                    inside_radius: 2.0,
                    neutral_radius: 3.0,
                    angle_extent: FRAC_PI_2,
                    inner_is_front: false,
                },
            )
        };
        [
            wall(
                [100.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, -1.0, 0.0],
                [100.0, 4.0, 4.0],
            ),
            wall(
                [100.0, 50.0, 0.0],
                [100.0, 4.0, 0.0],
                [1.0, 0.0, 0.0],
                [96.0, 50.0, 4.0],
            ),
        ]
    }

    /// The ends of two walls that make a corner are found, and a corner
    /// that a seam would close another way than the file says why.
    #[test]
    fn a_corner_of_two_walls_is_found_or_says_why_not() {
        type Change = fn(&mut [(EdgeWall, CylinderEmbedding); 2]);
        let seen = |change: Change| {
            let mut w = walls();
            change(&mut w);
            let [(a, bend_a), (b, bend_b)] = &w;
            match facing_ends([(a, bend_a), (b, bend_b)]) {
                Ok(ends) => format!("{ends:?}"),
                Err(NotMapped::Unmapped(_)) => "another shape".to_owned(),
                Err(NotMapped::Failed(_)) => "no corner".to_owned(),
            }
        };
        assert_eq!(seen(|_| ()), "[false, true]");
        // A wall 60 degrees up; one on another panel; an inside corner (the
        // second edge runs on out of the first).
        assert_eq!(seen(|w| w[0].1.angle_extent = 1.0), "another shape");
        assert_eq!(
            seen(|w| w[1].0.place.boundary = json!({"panel": {"feature": "F4", "slot": 0}})),
            "another shape"
        );
        assert_eq!(
            seen(|w| w[1].0.place.ends = Some(([100.0, 0.0, 0.0], [100.0, -50.0, 0.0]))),
            "another shape"
        );
        // One that stops short of the corner, by a setback or by its edge.
        assert_eq!(seen(|w| w[0].0.set_back = [5.0, 0.0]), "no corner");
        assert_eq!(
            seen(|w| w[1].0.place.ends = Some(([100.0, 50.0, 0.0], [100.0, 20.0, 0.0]))),
            "no corner"
        );
    }

    /// A partial overlap of the whole thickness is a full one, any other
    /// stays out; a setback's end is known only of a sheet whose surface
    /// is.
    #[test]
    fn seams_and_setbacks_keep_what_the_file_means() {
        assert_eq!(seam_type(None, None).ok(), Some("miter"));
        assert_eq!(seam_type(Some("full_overlap"), None).ok(), Some("overlap"));
        assert_eq!(
            seam_type(Some("partial_overlap"), Some(1.0)).ok(),
            Some("overlap")
        );
        assert!(matches!(
            seam_type(Some("partial_overlap"), Some(0.5)),
            Err(NotMapped::Unmapped(_))
        ));
        assert_eq!(setback_order(Some(true), false).ok(), Some([0, 1]));
        assert_eq!(setback_order(Some(false), false).ok(), Some([1, 0]));
        assert_eq!(setback_order(None, true).ok(), Some([0, 1]));
        assert!(matches!(
            setback_order(None, false),
            Err(NotMapped::Unmapped(_))
        ));
    }
}
