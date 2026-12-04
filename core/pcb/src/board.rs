// SPDX-License-Identifier: MIT
//! A `.kicad_pcb` file read: the board's outline, thickness, footprints
//! with their pads, holes, 3D models and courtyards, vias, tracks, zone
//! fills and drawn items, in millimetres with y up (the file's y points
//! down), from the board's place origin when the file sets one.

use crate::embedded::{EmbeddedFont, embedded_fonts};
use crate::geom::{Affine, Area, Loop, P2, Seg, add, chain, dist, nest, unbridged_areas};
use crate::layer::snap_corners;
use crate::sexpr::{Node, parse};
use crate::text::{BoardText, TextBox, TextRead, expand_variables, read_text, read_text_box};

/// The board thickness when the file gives none (mm).
pub const DEFAULT_THICKNESS: f64 = 1.6;

/// A board read from its file.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    /// The file format's version (a date as a number, `20240108`).
    pub version: u64,
    pub thickness: f64,
    /// The curves of the outline layer, the board's and its footprints'.
    pub outline: Vec<Seg>,
    pub footprints: Vec<Footprint>,
    pub vias: Vec<Via>,
    /// Tracks and the copper, silkscreen and solder mask drawn items (the
    /// mask's: its openings drawn as artwork, mitcad#3192), in board
    /// coordinates, each on its layer.
    pub drawn: Vec<Drawn>,
    /// Zone fills on copper layers (and on the solder mask's).
    pub fills: Vec<(String, Area)>,
    /// The texts of the outer copper, silkscreen and solder mask layers,
    /// the board's and its footprints', knockout ones too, their variables
    /// put in (mitcad#2847, mitcad#3141, mitcad#3192).
    pub texts: Vec<BoardText>,
    /// The text boxes there, their variables put in (mitcad#3141).
    pub text_boxes: Vec<TextBox>,
    /// The fonts the file embeds, the board's and its footprints'
    /// (`embedded_files`, mitcad#3192).
    pub embedded_fonts: Vec<EmbeddedFont>,
}

/// A footprint placed on the board.
#[derive(Debug, Clone, PartialEq)]
pub struct Footprint {
    /// Its library and name, `Resistor_SMD:R_0603_1608Metric`.
    pub lib_id: String,
    pub reference: String,
    pub value: String,
    /// Its other properties with a value, in the file's order.
    pub properties: Vec<(String, String)>,
    /// Where it is on the board (mm, y up) and its rotation there (degrees,
    /// counter-clockwise as the board is seen from the top).
    pub position: P2,
    pub angle: f64,
    /// On the bottom side: turned over about the board's x axis.
    pub bottom: bool,
    /// Its attributes: `smd`, `through_hole`, `board_only`,
    /// `exclude_from_bom`, `exclude_from_pos_files`, `dnp`, …
    pub attributes: Vec<String>,
    pub pads: Vec<Pad>,
    pub models: Vec<Model3d>,
    /// The courtyard's curves in the footprint's own coordinates: those
    /// its component has, its top towards the component's +z.
    pub courtyard: Vec<Seg>,
    /// The curves of its fabrication layers' outlines (`F.Fab`, `B.Fab`;
    /// filled shapes left out) in the same coordinates (mitcad#3193).
    pub fabrication: Vec<Seg>,
    /// The curves of its silkscreen outlines (filled shapes, such as a pin
    /// mark, left out) in the same coordinates (mitcad#3193); the
    /// silkscreen's drawn items are also the board's ([`Board::drawn`]).
    pub silkscreen: Vec<Seg>,
    /// The pads' extent in the same coordinates: of each pad's shape and
    /// hole as its size and rotation make them (mitcad#3193).
    pub pad_extent: Option<[P2; 2]>,
    /// It draws on the layers read: the outline, the outer copper,
    /// silkscreen or solder mask (drawn items, shown texts; mitcad#3192).
    pub artwork: bool,
    /// The pads' centres in the same coordinates.
    pub pad_centers: Vec<P2>,
}

/// Where the outline of a stand-in for a footprint without a model comes
/// from ([`Footprint::stand_in_outlines`], mitcad#3193), in the order they
/// are tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutlineSource {
    Courtyard,
    /// Its fabrication layer's outline.
    Fabrication,
    Silkscreen,
    /// The rectangle of its pads' extent.
    Pads,
}

/// Loops smaller than this (mm²) bound nothing a stand-in could be made
/// of.
const MIN_OUTLINE_AREA: f64 = 1e-6;

/// A pad, in board coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Pad {
    pub number: String,
    pub kind: PadKind,
    /// Its copper outline on the board (none for a pad without copper).
    pub copper: Vec<Area>,
    /// The copper layers it is on: `F.Cu`, `B.Cu`, `*.Cu`, …
    pub layers: Vec<String>,
    pub drill: Option<Drill>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadKind {
    /// A plated hole.
    ThroughHole,
    /// A hole without copper.
    NonPlated,
    Smd,
    /// A pad on a copper layer without paste or mask openings.
    Connect,
}

/// A drilled hole on the board: round when `width` and `height` are the
/// same, else a slot along its longer side, turned `angle` degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drill {
    pub center: P2,
    pub width: f64,
    pub height: f64,
    pub angle: f64,
}

impl Drill {
    pub fn is_round(&self) -> bool {
        (self.width - self.height).abs() < 1e-9
    }

    /// The radius of the circle around it.
    pub fn reach(&self) -> f64 {
        self.width.max(self.height) / 2.0
    }

    /// Its outline on the board.
    pub fn area(&self) -> Area {
        if self.is_round() {
            return Area::circle(self.center, self.width / 2.0);
        }
        let turn = Affine {
            linear: {
                let (s, c) = self.angle.to_radians().sin_cos();
                [[c, -s], [s, c]]
            },
            offset: self.center,
        };
        Area::oval([self.width, self.height]).map(&turn)
    }
}

/// A 3D model of a footprint as the file gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Model3d {
    /// The path as written, with its variables (`${KIPRJMOD}/…`).
    pub path: String,
    /// mm, in the footprint's coordinates (y up).
    pub offset: [f64; 3],
    pub scale: [f64; 3],
    /// Degrees about x, y and z, applied z first, as the file means them
    /// (clockwise, so the model turns by their negatives).
    pub rotate: [f64; 3],
    pub hidden: bool,
}

/// A via: its copper ring on the outer layers it reaches, and its hole.
#[derive(Debug, Clone, PartialEq)]
pub struct Via {
    pub center: P2,
    pub size: f64,
    pub drill: f64,
    pub layers: Vec<String>,
}

/// A track or a drawn item's outline on a layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub layer: String,
    pub area: Area,
}

impl Footprint {
    /// Its name without the library: `R_0603_1608Metric`.
    pub fn name(&self) -> &str {
        self.lib_id.rsplit(':').next().unwrap_or(&self.lib_id)
    }

    pub fn has_attribute(&self, attribute: &str) -> bool {
        self.attributes.iter().any(|a| a == attribute)
    }

    /// A mounting hole: a footprint of a mounting hole library (its name
    /// begins with `MountingHole`).
    pub fn is_mounting_hole(&self) -> bool {
        self.name().starts_with("MountingHole") || self.lib_id.starts_with("MountingHole")
    }

    /// Whether it is a part of the board's bill of materials: not a
    /// footprint only of the board (a logo, a fiducial, a mounting hole)
    /// and not left out of the list.
    pub fn is_part(&self) -> bool {
        !self.has_attribute("board_only") && !self.has_attribute("exclude_from_bom")
    }

    /// Whether it is only artwork of the board (mitcad#3192): it draws on
    /// the layers read (a logo on the solder mask or the silkscreen, a
    /// text) and has no pads, no 3D model and no courtyard, so nothing
    /// stands on the board for it; its artwork is the board's.
    pub fn is_artwork(&self) -> bool {
        self.artwork && self.pads.is_empty() && self.models.is_empty() && self.courtyard.is_empty()
    }

    /// Whether the board's design makes it a component: a part
    /// ([`Footprint::is_part`]) that is not only artwork
    /// ([`Footprint::is_artwork`]). A part without a 3D model that can be
    /// read is one, a box of its courtyard or pads standing for it.
    pub fn is_component(&self) -> bool {
        self.is_part() && !self.is_artwork()
    }

    /// Whether it is left out of the bill of materials but is no footprint
    /// only of the board: a part that takes space without being counted
    /// (mitcad#3193).
    pub fn is_bom_excluded(&self) -> bool {
        !self.has_attribute("board_only") && self.has_attribute("exclude_from_bom")
    }

    /// The outlines a stand-in of it may be made of, in the order they are
    /// tried (mitcad#3193): its courtyard, its fabrication outline, its
    /// silkscreen outline, each when its curves close into loops that do
    /// not cross themselves, and the rectangle of its pads' extent; each
    /// in its own coordinates. Of a layer's loops those that lie inside no
    /// other and hold its origin or a pad's centre are taken (a pin mark
    /// beside the outline is not), and a layer with none is skipped.
    pub fn stand_in_outlines(&self) -> Vec<(OutlineSource, Vec<Loop>)> {
        let mut out = Vec::new();
        for (source, segs) in [
            (OutlineSource::Courtyard, &self.courtyard),
            (OutlineSource::Fabrication, &self.fabrication),
            (OutlineSource::Silkscreen, &self.silkscreen),
        ] {
            let loops = self.outline_loops(segs);
            if !loops.is_empty() {
                out.push((source, loops));
            }
        }
        if let Some([lo, hi]) = self.pad_extent
            && hi[0] - lo[0] > 1e-6
            && hi[1] - lo[1] > 1e-6
        {
            let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
            out.push((OutlineSource::Pads, vec![Loop::polygon(&corners)]));
        }
        out
    }

    /// A layer's loops a stand-in is made of ([`Footprint::stand_in_outlines`]);
    /// none when one of them crosses itself.
    fn outline_loops(&self, segs: &[Seg]) -> Vec<Loop> {
        let (loops, _) = chain(segs);
        let loops: Vec<Loop> = loops
            .into_iter()
            .filter(|l| l.signed_area().abs() > MIN_OUTLINE_AREA)
            .collect();
        if loops.iter().any(|l| !l.is_simple()) {
            return Vec::new();
        }
        let areas: Vec<f64> = loops.iter().map(|l| l.signed_area().abs()).collect();
        let marks: Vec<P2> = std::iter::once([0.0, 0.0])
            .chain(self.pad_centers.iter().copied())
            .collect();
        (0..loops.len())
            .filter(|&i| {
                let probe = loops[i].points().first().copied().unwrap_or([0.0, 0.0]);
                let inside_another = (0..loops.len())
                    .any(|j| j != i && areas[j] > areas[i] && loops[j].contains(probe));
                !inside_another && marks.iter().any(|m| loops[i].contains(*m))
            })
            .map(|i| loops[i].clone())
            .collect()
    }

    /// The courtyard's extent, else the pads', in its own coordinates.
    pub fn footprint_box(&self) -> Option<[P2; 2]> {
        let (loops, _) = chain(&self.courtyard);
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for l in &loops {
            let [a, b] = l.bounds();
            for k in 0..2 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        if loops.is_empty() {
            // Courtyard lines that make no loop still bound it.
            for s in &self.courtyard {
                if let Some((a, b)) = s.ends() {
                    for p in [a, b] {
                        for k in 0..2 {
                            lo[k] = lo[k].min(p[k]);
                            hi[k] = hi[k].max(p[k]);
                        }
                    }
                }
            }
        }
        if lo[0] < hi[0] && lo[1] < hi[1] {
            return Some([lo, hi]);
        }
        self.pad_extent
    }
}

/// Which holes are drilled through the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HoleChoice {
    /// Every hole: pads' and vias'.
    #[default]
    All,
    /// The holes without copper and those of mounting hole footprints.
    Mounting,
    None,
}

impl HoleChoice {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "all" => Some(Self::All),
            "mounting" => Some(Self::Mounting),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Mounting => "mounting",
            Self::None => "none",
        }
    }
}

/// The board's outline as areas (the board's pieces with their cutouts),
/// and how many outline curves make no closed loop.
pub fn outline_areas(board: &Board) -> (Vec<Area>, usize) {
    let (loops, open) = chain(&board.outline);
    (nest(loops), open)
}

/// The holes `choice` drills, each once: a hole within a larger one at
/// the same place (a via in a pad) is left out.
pub fn holes(board: &Board, choice: HoleChoice) -> Vec<Drill> {
    let mut all: Vec<Drill> = Vec::new();
    for f in &board.footprints {
        for p in &f.pads {
            let Some(d) = p.drill else { continue };
            let wanted = match choice {
                HoleChoice::All => true,
                HoleChoice::Mounting => p.kind == PadKind::NonPlated || f.is_mounting_hole(),
                HoleChoice::None => false,
            };
            if wanted && d.width > 0.0 && d.height > 0.0 {
                all.push(d);
            }
        }
    }
    if choice == HoleChoice::All {
        for v in &board.vias {
            if v.drill > 0.0 {
                all.push(Drill {
                    center: v.center,
                    width: v.drill,
                    height: v.drill,
                    angle: 0.0,
                });
            }
        }
    }
    // Largest first, so that one inside it is found.
    all.sort_by(|a, b| b.reach().total_cmp(&a.reach()));
    let mut kept: Vec<Drill> = Vec::new();
    for d in all {
        let covered = kept.iter().any(|k| {
            if k.is_round() && d.is_round() {
                dist(k.center, d.center) + d.reach() <= k.reach() + 1e-9
            } else {
                k == &d
            }
        });
        if !covered {
            kept.push(d);
        }
    }
    kept
}

/// Holes in groups in which none overlaps another, each group as large as
/// it can be (the first holds most of them).
pub fn separate_holes(holes: &[Drill]) -> Vec<Vec<Drill>> {
    let mut groups: Vec<Vec<Drill>> = Vec::new();
    for h in holes {
        let free = groups.iter_mut().find(|g| {
            g.iter()
                .all(|o| dist(o.center, h.center) > o.reach() + h.reach() + 1e-6)
        });
        match free {
            Some(g) => g.push(*h),
            None => groups.push(vec![*h]),
        }
    }
    groups
}

/// Whether a pad's or via's copper layers include `layer` (`F.Cu`).
fn on_layer(layers: &[String], layer: &str) -> bool {
    layers
        .iter()
        .any(|l| l == layer || l == "*.Cu" || l == "F&B.Cu")
}

/// The copper of one outer side: pads, vias, tracks, drawn items and zone
/// fills on `F.Cu` (top) or `B.Cu` (bottom); corners of two outlines that
/// meet are one point (`layer.rs`'s `snap_corners`, mitcad#3006).
pub fn copper(board: &Board, top: bool) -> Vec<Area> {
    let layer = if top { "F.Cu" } else { "B.Cu" };
    let mut out = Vec::new();
    for f in &board.footprints {
        for p in &f.pads {
            if on_layer(&p.layers, layer) {
                out.extend(p.copper.iter().cloned());
            }
        }
    }
    for v in &board.vias {
        // A through via has both outer layers; a blind one names the
        // layers it runs between.
        let reaches = v.layers.iter().any(|l| l == layer || l == "*.Cu");
        if reaches && v.size > 0.0 {
            out.push(Area::circle(v.center, v.size / 2.0));
        }
    }
    out.extend(
        board
            .drawn
            .iter()
            .filter(|d| d.layer == layer)
            .map(|d| d.area.clone()),
    );
    out.extend(
        board
            .fills
            .iter()
            .filter(|(l, _)| l == layer)
            .map(|(_, a)| a.clone()),
    );
    snap_corners(&mut out);
    out
}

/// The silkscreen of one side: its drawn items (its texts are in
/// [`Board::texts`], laid out with a font by the caller); as in
/// [`copper`], corners of two outlines that meet are one point.
pub fn silkscreen(board: &Board, top: bool) -> Vec<Area> {
    let layer = if top { "F.SilkS" } else { "B.SilkS" };
    let mut out: Vec<Area> = board
        .drawn
        .iter()
        .filter(|d| d.layer == layer)
        .map(|d| d.area.clone())
        .collect();
    snap_corners(&mut out);
    out
}

/// The artwork of one side's solder mask (`F.Mask` on the top, `B.Mask` on
/// the bottom; mitcad#3192): the items drawn on it, the board's and its
/// footprints' (a logo), and its zone fills, which are openings in the
/// mask; its texts are in [`Board::texts`]. The pads' own openings are not
/// artwork and are not in it. As in [`copper`], corners of two outlines
/// that meet are one point.
pub fn mask(board: &Board, top: bool) -> Vec<Area> {
    let layer = if top { "F.Mask" } else { "B.Mask" };
    let mut out: Vec<Area> = board
        .drawn
        .iter()
        .filter(|d| d.layer == layer)
        .map(|d| d.area.clone())
        .collect();
    out.extend(
        board
            .fills
            .iter()
            .filter(|(l, _)| l == layer)
            .map(|(_, a)| a.clone()),
    );
    snap_corners(&mut out);
    out
}

/// The layer's name as the file writes it in version 6 and later
/// (`F.Silkscreen` is the user name of `F.SilkS`).
fn canonical_layer(layer: &str) -> String {
    match layer {
        "F.Silkscreen" => "F.SilkS".to_owned(),
        "B.Silkscreen" => "B.SilkS".to_owned(),
        "F.Courtyard" => "F.CrtYd".to_owned(),
        "B.Courtyard" => "B.CrtYd".to_owned(),
        "F.Fabrication" => "F.Fab".to_owned(),
        "B.Fabrication" => "B.Fab".to_owned(),
        other => other.to_owned(),
    }
}

/// A drawn item: its curves and how it is drawn.
struct Graphic {
    layer: String,
    /// Its curves: one for a line, an arc, a circle or a curve; a loop's
    /// for a rectangle and a polygon.
    segs: Vec<Seg>,
    /// A rectangle's or polygon's curves close.
    closed: bool,
    width: f64,
    filled: bool,
}

/// The items `(layers …)` or `(layer …)` name.
fn layers_of(node: &Node) -> Vec<String> {
    if let Some(l) = node.child("layers") {
        return l.items()[1..]
            .iter()
            .filter_map(|n| n.as_str())
            .map(canonical_layer)
            .collect();
    }
    node.text("layer")
        .map(canonical_layer)
        .into_iter()
        .collect()
}

/// The points of a `(pts (xy …) (arc …))` list as curves, mapped.
fn poly_segs(pts: &Node, map: &Affine) -> Vec<Seg> {
    let mut segs = Vec::new();
    let mut last: Option<P2> = None;
    let mut first: Option<P2> = None;
    for item in &pts.items()[1..] {
        match item.head() {
            Some("xy") => {
                let (Some(x), Some(y)) = (item.num_at(1), item.num_at(2)) else {
                    continue;
                };
                let p = map.apply([x, y]);
                if let Some(a) = last
                    && dist(a, p) > 1e-9
                {
                    segs.push(Seg::Line { start: a, end: p });
                }
                first.get_or_insert(p);
                last = Some(p);
            }
            Some("arc") => {
                let (Some(s), Some(m), Some(e)) =
                    (item.point("start"), item.point("mid"), item.point("end"))
                else {
                    continue;
                };
                let (s, m, e) = (map.apply(s), map.apply(m), map.apply(e));
                if let Some(a) = last
                    && dist(a, s) > 1e-9
                {
                    segs.push(Seg::Line { start: a, end: s });
                }
                first.get_or_insert(s);
                segs.push(Seg::arc_through(s, m, e));
                last = Some(e);
            }
            _ => {}
        }
    }
    if let (Some(a), Some(b)) = (last, first)
        && dist(a, b) > 1e-9
    {
        segs.push(Seg::Line { start: a, end: b });
    }
    segs
}

/// A drawn item (`gr_*`, `fp_*`), its coordinates mapped; None for a text
/// or an item without its points.
fn graphic(node: &Node, kind: &str, map: &Affine) -> Option<Graphic> {
    let layer = node.text("layer").map(canonical_layer)?;
    let width = node
        .child("stroke")
        .and_then(|s| s.number("width"))
        .or_else(|| node.number("width"))
        .unwrap_or(0.0)
        .max(0.0);
    let fill = node.child("fill").and_then(|f| f.str_at(1));
    let filled_by = |default: bool| match fill {
        Some("solid" | "yes" | "true") => true,
        Some(_) => false,
        None => default,
    };
    let (segs, closed, filled) = match kind {
        "line" => {
            let (s, e) = (node.point("start")?, node.point("end")?);
            (
                vec![Seg::Line {
                    start: map.apply(s),
                    end: map.apply(e),
                }],
                false,
                false,
            )
        }
        "arc" => {
            let seg = if let Some(mid) = node.point("mid") {
                let (s, e) = (node.point("start")?, node.point("end")?);
                Seg::arc_through(map.apply(s), map.apply(mid), map.apply(e))
            } else {
                // The older form: the centre as start, the arc's start as
                // end, its angle clockwise as the board is seen.
                let (c, s) = (node.point("start")?, node.point("end")?);
                let angle = node.number("angle")?;
                let turn = |deg: f64| {
                    Affine::translation(c)
                        .after(&Affine::file_rotation(deg))
                        .after(&Affine::translation([-c[0], -c[1]]))
                };
                let e = turn(-angle).apply(s);
                let m = turn(-angle / 2.0).apply(s);
                if angle.abs() >= 360.0 - 1e-9 {
                    Seg::Circle {
                        center: map.apply(c),
                        radius: dist(c, s),
                    }
                } else {
                    Seg::arc_through(map.apply(s), map.apply(m), map.apply(e))
                }
            };
            (vec![seg], false, false)
        }
        "circle" => {
            let (c, e) = (node.point("center")?, node.point("end")?);
            (
                vec![Seg::Circle {
                    center: map.apply(c),
                    radius: dist(c, e),
                }],
                true,
                filled_by(false),
            )
        }
        "rect" => {
            let (a, b) = (node.point("start")?, node.point("end")?);
            let corners = [a, [b[0], a[1]], b, [a[0], b[1]]].map(|p| map.apply(p));
            (Loop::polygon(&corners).segs, true, filled_by(false))
        }
        "poly" => {
            let segs = poly_segs(node.child("pts")?, map);
            (segs, true, filled_by(true))
        }
        "curve" => {
            let pts = node.child("pts")?;
            let p: Vec<P2> = pts
                .children("xy")
                .filter_map(|n| Some(map.apply([n.num_at(1)?, n.num_at(2)?])))
                .collect();
            if p.len() != 4 {
                return None;
            }
            (
                vec![Seg::Bezier {
                    points: [p[0], p[1], p[2], p[3]],
                }],
                false,
                false,
            )
        }
        _ => return None,
    };
    if segs.is_empty() {
        return None;
    }
    Some(Graphic {
        layer,
        segs,
        closed,
        width,
        filled,
    })
}

/// A drawn item's outline as areas: its strokes as bands (a Bézier
/// curve's along its points, as the board program strokes it), a filled
/// one's inside too.
fn drawn_areas(g: &Graphic) -> Vec<Area> {
    let mut out = Vec::new();
    if g.filled && g.closed {
        match g.segs.as_slice() {
            [Seg::Circle { center, radius }] => {
                out.push(Area::circle(*center, radius + g.width / 2.0));
                return out;
            }
            segs => out.push(Area::new(Loop {
                segs: segs.to_vec(),
            })),
        }
    }
    if g.width > 0.0 {
        for s in &g.segs {
            out.extend(Area::stroke(s, g.width));
        }
    }
    out
}

/// What a footprint's pad list needs of the footprint.
struct Place {
    /// The footprint's coordinates to the board's.
    to_board: Affine,
    /// To its component's own coordinates.
    to_own: Affine,
}

/// Reads a `.kicad_pcb` file's text.
pub fn parse_board(text: &str) -> Result<Board, String> {
    parse_board_with(text, &[])
}

/// Reads a `.kicad_pcb` file's text, its texts' variables put in from the
/// board file and then from `project`: the text variables of the project
/// file beside it (`<board>.kicad_pro`, its `text_variables`, which the
/// caller reads, as this crate reads no JSON; mitcad#3141).
pub fn parse_board_with(text: &str, project: &[(String, String)]) -> Result<Board, String> {
    let root = parse(text).map_err(|e| format!("the board file cannot be read: {e}"))?;
    if root.head() != Some("kicad_pcb") {
        return Err("the file is not a printed circuit board".to_owned());
    }
    let version = root
        .child("version")
        .and_then(|v| v.str_at(1))
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let thickness = root
        .child("general")
        .and_then(|g| g.number("thickness"))
        .filter(|t| *t > 0.0)
        .unwrap_or(DEFAULT_THICKNESS);
    // The place origin (the drill and place files' origin) when set, else
    // the file's own.
    let origin = root
        .child("setup")
        .and_then(|s| s.point("aux_axis_origin"))
        .unwrap_or([0.0, 0.0]);
    let board_map = Affine::flip_y().after(&Affine::translation([-origin[0], -origin[1]]));
    let mut board = Board {
        version,
        thickness,
        outline: Vec::new(),
        footprints: Vec::new(),
        vias: Vec::new(),
        drawn: Vec::new(),
        fills: Vec::new(),
        texts: Vec::new(),
        text_boxes: Vec::new(),
        embedded_fonts: Vec::new(),
    };
    for item in root.items() {
        let Some(head) = item.head() else { continue };
        match head {
            "footprint" | "module" => {
                let f = footprint(item, &board_map, &mut board);
                board.footprints.push(f);
            }
            "via" => {
                if let (Some(at), Some(size)) = (item.point("at"), item.number("size")) {
                    board.vias.push(Via {
                        center: board_map.apply(at),
                        size,
                        drill: item.number("drill").unwrap_or(0.0),
                        layers: layers_of(item),
                    });
                }
            }
            "segment" => {
                if let (Some(s), Some(e), Some(w), Some(layer)) = (
                    item.point("start"),
                    item.point("end"),
                    item.number("width"),
                    item.text("layer"),
                ) {
                    board.drawn.push(Drawn {
                        layer: canonical_layer(layer),
                        area: Area::stadium(board_map.apply(s), board_map.apply(e), w),
                    });
                }
            }
            "arc" => {
                if let (Some(s), Some(m), Some(e), Some(w), Some(layer)) = (
                    item.point("start"),
                    item.point("mid"),
                    item.point("end"),
                    item.number("width"),
                    item.text("layer"),
                ) {
                    let seg = Seg::arc_through(
                        board_map.apply(s),
                        board_map.apply(m),
                        board_map.apply(e),
                    );
                    for area in Area::stroke(&seg, w) {
                        board.drawn.push(Drawn {
                            layer: canonical_layer(layer),
                            area,
                        });
                    }
                }
            }
            "zone" => {
                for fill in item.children("filled_polygon") {
                    let layer = fill
                        .text("layer")
                        .or_else(|| item.text("layer"))
                        .map(canonical_layer);
                    let (Some(layer), Some(pts)) = (layer, fill.child("pts")) else {
                        continue;
                    };
                    // Its holes are joined to its outline by cuts of no
                    // width: an outer loop and real holes (mitcad#3009).
                    let segs = poly_segs(pts, &board_map);
                    if segs.len() >= 3 {
                        board.fills.extend(
                            unbridged_areas(&segs)
                                .into_iter()
                                .map(|area| (layer.clone(), area)),
                        );
                    }
                }
            }
            "gr_text" => {
                let text = item.str_at(1).unwrap_or_default();
                keep_text(read_text(item, text, &board_map, false), &mut board);
            }
            "gr_text_box" => {
                let text = item.str_at(1).unwrap_or_default();
                keep_text(read_text_box(item, text, &board_map), &mut board);
            }
            "embedded_files" => board.embedded_fonts.extend(embedded_fonts(item)),
            _ => {
                if let Some(kind) = head.strip_prefix("gr_")
                    && let Some(g) = graphic(item, kind, &board_map)
                {
                    keep_graphic(g, &mut board);
                }
            }
        }
    }
    // The board's variables in the texts: its own properties', its title
    // block's, then its project's, in the order the board program tries
    // them (a footprint's own were put in with it).
    let mut variables: Vec<(String, String)> = Vec::new();
    for p in root.children("property") {
        if let (Some(key), Some(value)) = (p.str_at(1), p.str_at(2)) {
            variables.push((key.to_owned(), value.to_owned()));
        }
    }
    if let Some(block) = root.child("title_block") {
        for (key, name) in [
            ("title", "TITLE"),
            ("date", "ISSUE_DATE"),
            ("rev", "REVISION"),
            ("company", "COMPANY"),
        ] {
            if let Some(value) = block.text(key) {
                variables.push((name.to_owned(), value.to_owned()));
            }
        }
        for c in block.children("comment") {
            if let (Some(n), Some(value)) = (c.str_at(1), c.str_at(2)) {
                variables.push((format!("COMMENT{n}"), value.to_owned()));
            }
        }
    }
    variables.extend(project.iter().cloned());
    let lookup = |name: &str| {
        variables
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let boxed = board.text_boxes.iter_mut().map(|b| &mut b.text);
    for t in board.texts.iter_mut().chain(boxed) {
        if t.names_variable() {
            t.text = expand_variables(&t.text, &lookup);
        }
    }
    Ok(board)
}

/// A text item read: a text or a text box of the copper, silkscreen or
/// solder mask kept.
fn keep_text(read: TextRead, board: &mut Board) {
    match read {
        TextRead::Drawn(t) => board.texts.push(t),
        TextRead::Boxed(b) => board.text_boxes.push(b),
        TextRead::Other => {}
    }
}

/// A drawn item of the board or of a footprint into the board: the
/// outline layer's curves, the copper's, silkscreen's and solder mask's
/// outlines (mitcad#3192). Whether it is on one of those layers.
fn keep_graphic(g: Graphic, board: &mut Board) -> bool {
    match g.layer.as_str() {
        "Edge.Cuts" => board.outline.extend(g.segs),
        "F.Cu" | "B.Cu" | "F.SilkS" | "B.SilkS" | "F.Mask" | "B.Mask" => {
            let areas = drawn_areas(&g);
            board.drawn.extend(areas.into_iter().map(|area| Drawn {
                layer: g.layer.clone(),
                area,
            }));
        }
        _ => return false,
    }
    true
}

fn three(node: Option<&Node>, default: f64) -> [f64; 3] {
    node.and_then(|n| n.child("xyz"))
        .map(|x| {
            [
                x.num_at(1).unwrap_or(default),
                x.num_at(2).unwrap_or(default),
                x.num_at(3).unwrap_or(default),
            ]
        })
        .unwrap_or([default; 3])
}

/// A footprint: its placement, properties, pads, models and courtyard;
/// its outline curves, its copper, silkscreen and solder mask items and
/// its embedded fonts go to the board.
fn footprint(node: &Node, board_map: &Affine, board: &mut Board) -> Footprint {
    let lib_id = node.str_at(1).unwrap_or_default().to_owned();
    let at = node.child("at");
    let file_position = [
        at.and_then(|a| a.num_at(1)).unwrap_or(0.0),
        at.and_then(|a| a.num_at(2)).unwrap_or(0.0),
    ];
    let angle = at.and_then(|a| a.num_at(3)).unwrap_or(0.0);
    let bottom = node
        .text("layer")
        .is_some_and(|l| l.starts_with("B.") || l == "Bottom");
    let to_board = board_map
        .after(&Affine::translation(file_position))
        .after(&Affine::file_rotation(angle));
    // A footprint on the bottom is written turned over already; its
    // component is turned over by its placement, so its own coordinates
    // keep the file's y (see the crate's README).
    let to_own = if bottom {
        Affine::IDENTITY
    } else {
        Affine::flip_y()
    };
    let place = Place { to_board, to_own };
    let mut f = Footprint {
        lib_id,
        reference: String::new(),
        value: String::new(),
        properties: Vec::new(),
        position: board_map.apply(file_position),
        angle,
        bottom,
        attributes: Vec::new(),
        pads: Vec::new(),
        models: Vec::new(),
        courtyard: Vec::new(),
        fabrication: Vec::new(),
        silkscreen: Vec::new(),
        pad_extent: None,
        artwork: false,
        pad_centers: Vec::new(),
    };
    let mut extent: Option<[P2; 2]> = None;
    // Its texts, whose variables are put in once its fields are read.
    let mut texts: Vec<TextRead> = Vec::new();
    for item in node.items() {
        let Some(head) = item.head() else { continue };
        match head {
            "property" => {
                let (Some(key), Some(value)) = (item.str_at(1), item.str_at(2)) else {
                    continue;
                };
                // A property shown on the silkscreen is a text there.
                texts.push(read_text(item, value, &place.to_board, true));
                match key {
                    "Reference" => f.reference = value.to_owned(),
                    "Value" => f.value = value.to_owned(),
                    // What the schematic's sheets and filters are: not
                    // the part's.
                    "Sheetfile" | "Sheetname" => {}
                    _ if key.starts_with("ki_") || value.trim().is_empty() => {}
                    _ => f.properties.push((key.to_owned(), value.to_owned())),
                }
            }
            "fp_text" => {
                match (item.str_at(1), item.str_at(2)) {
                    (Some("reference"), Some(v)) => f.reference = v.to_owned(),
                    (Some("value"), Some(v)) => f.value = v.to_owned(),
                    _ => {}
                }
                let text = item.str_at(2).unwrap_or_default();
                texts.push(read_text(item, text, &place.to_board, true));
            }
            "fp_text_box" => {
                let text = item.str_at(1).unwrap_or_default();
                texts.push(read_text_box(item, text, &place.to_board));
            }
            // The fonts it carries (mitcad#3192).
            "embedded_files" => board.embedded_fonts.extend(embedded_fonts(item)),
            "attr" => {
                f.attributes.extend(
                    item.items()[1..]
                        .iter()
                        .filter_map(|n| n.as_str())
                        .map(str::to_owned),
                );
            }
            "dnp" => f.attributes.push("dnp".to_owned()),
            "model" => {
                let Some(path) = item.str_at(1) else { continue };
                // The older `at` is in inches.
                let offset = match item.child("offset") {
                    Some(o) => three(Some(o), 0.0),
                    None => three(item.child("at"), 0.0).map(|v| v * 25.4),
                };
                f.models.push(Model3d {
                    path: path.to_owned(),
                    offset,
                    scale: three(item.child("scale"), 1.0),
                    rotate: three(item.child("rotate"), 0.0),
                    hidden: item.has_atom("hide") || item.flag("hide") == Some(true),
                });
            }
            "pad" => {
                let pad = pad(item, &place, angle);
                if item.point("at").is_some() {
                    // Its shape and hole in the footprint's own
                    // coordinates, as its size and rotation make them
                    // (mitcad#3193; a slot 4 × 1.5 mm is that, not 4 × 4).
                    let own = pad_map(item, &place.to_own, angle);
                    f.pad_centers.push(own.apply([0.0, 0.0]));
                    let size = item.point("size").unwrap_or([0.0, 0.0]);
                    let shape = item.str_at(3).unwrap_or("circle");
                    let mut outlines = pad_copper(item, shape, size, &own);
                    if let Some((hole, offset)) = drill_size(item) {
                        let at = Affine::translation(offset);
                        outlines.push(Area::oval(hole).map(&own.after(&at)));
                    }
                    for area in &outlines {
                        let [lo, hi] = area.outer.bounds();
                        if !(lo[0] <= hi[0] && lo[1] <= hi[1]) {
                            continue;
                        }
                        extent = Some(match extent {
                            None => [lo, hi],
                            Some([a, b]) => [
                                [a[0].min(lo[0]), a[1].min(lo[1])],
                                [b[0].max(hi[0]), b[1].max(hi[1])],
                            ],
                        });
                    }
                }
                f.pads.push(pad);
            }
            _ => {
                let Some(kind) = head.strip_prefix("fp_") else {
                    continue;
                };
                let layer = item.text("layer").map(canonical_layer);
                match layer.as_deref() {
                    Some("F.CrtYd" | "B.CrtYd") => {
                        if let Some(g) = graphic(item, kind, &place.to_own) {
                            f.courtyard.extend(g.segs);
                        }
                    }
                    // The fabrication and silkscreen outlines a stand-in
                    // may be made of (mitcad#3193).
                    Some("F.Fab" | "B.Fab") => {
                        if let Some(g) = graphic(item, kind, &place.to_own)
                            && !g.filled
                        {
                            f.fabrication.extend(g.segs);
                        }
                    }
                    Some("F.SilkS" | "B.SilkS") => {
                        if let Some(g) = graphic(item, kind, &place.to_own)
                            && !g.filled
                        {
                            f.silkscreen.extend(g.segs);
                        }
                        if let Some(g) = graphic(item, kind, &place.to_board)
                            && keep_graphic(g, board)
                        {
                            f.artwork = true;
                        }
                    }
                    _ => {
                        if let Some(g) = graphic(item, kind, &place.to_board)
                            && keep_graphic(g, board)
                        {
                            f.artwork = true;
                        }
                    }
                }
            }
        }
    }
    f.pad_extent = extent;
    // Its fields in its texts: `${REFERENCE}`, `${VALUE}`, its footprint's
    // name and library, and its properties by name.
    let lookup = |name: &str| -> Option<String> {
        let upper = name.to_ascii_uppercase();
        match upper.as_str() {
            "REFERENCE" => return Some(f.reference.clone()),
            "VALUE" => return Some(f.value.clone()),
            "FOOTPRINT_NAME" => return Some(f.name().to_owned()),
            "FOOTPRINT_LIBRARY" => {
                return f.lib_id.split_once(':').map(|(lib, _)| lib.to_owned());
            }
            _ => {}
        }
        f.properties
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    // A text it shows is artwork of it (mitcad#3192).
    let mut shown = false;
    for read in texts {
        shown |= !matches!(read, TextRead::Other);
        let read = match read {
            TextRead::Drawn(mut t) => {
                t.text = expand_variables(&t.text, &lookup);
                TextRead::Drawn(t)
            }
            TextRead::Boxed(mut b) => {
                b.text.text = expand_variables(&b.text.text, &lookup);
                TextRead::Boxed(b)
            }
            TextRead::Other => TextRead::Other,
        };
        keep_text(read, board);
    }
    f.artwork |= shown;
    f
}

/// A pad: its copper outline and hole on the board.
fn pad(node: &Node, place: &Place, footprint_angle: f64) -> Pad {
    let number = node.str_at(1).unwrap_or_default().to_owned();
    let kind = match node.str_at(2) {
        Some("thru_hole") => PadKind::ThroughHole,
        Some("np_thru_hole") => PadKind::NonPlated,
        Some("connect") => PadKind::Connect,
        _ => PadKind::Smd,
    };
    let shape = node.str_at(3).unwrap_or("circle");
    let pad_map = pad_map(node, &place.to_board, footprint_angle);
    let size = node.point("size").unwrap_or([0.0, 0.0]);
    let layers = layers_of(node);
    let drill = drill_size(node).map(|([w, h], offset)| {
        let center = pad_map.apply(offset);
        // The slot's turn on the board, y up.
        let turn = {
            let dir = pad_map.apply([1.0, 0.0]);
            let base = pad_map.apply([0.0, 0.0]);
            (dir[1] - base[1]).atan2(dir[0] - base[0]).to_degrees()
        };
        Drill {
            center,
            width: w,
            height: h,
            angle: turn,
        }
    });
    // A hole without copper has no ring, whatever layers it names.
    let copper = if kind != PadKind::NonPlated {
        pad_copper(node, shape, size, &pad_map)
    } else {
        Vec::new()
    };
    Pad {
        number,
        kind,
        copper,
        layers,
        drill,
    }
}

/// A pad's own coordinates to `footprint`'s map's (the board's, or the
/// footprint's component's): the file's frame turned by the footprint
/// (`footprint_angle`), moved to the pad's place, then turned by the pad's
/// rotation relative to the footprint (the file gives a pad's rotation on
/// the board, the footprint's included; none written: 0).
fn pad_map(node: &Node, footprint: &Affine, footprint_angle: f64) -> Affine {
    let at = node.child("at");
    let local = [
        at.and_then(|a| a.num_at(1)).unwrap_or(0.0),
        at.and_then(|a| a.num_at(2)).unwrap_or(0.0),
    ];
    let angle = at.and_then(|a| a.num_at(3)).unwrap_or(0.0);
    footprint
        .after(&Affine::translation(local))
        .after(&Affine::file_rotation(angle - footprint_angle))
}

/// A pad's hole: its width and height (a round one's both its diameter)
/// and its offset in the pad's own coordinates; None without one.
fn drill_size(node: &Node) -> Option<(P2, P2)> {
    let d = node.child("drill")?;
    let oval = d.has_atom("oval");
    let nums: Vec<f64> = d.items()[1..]
        .iter()
        .filter_map(|n| match n {
            Node::Atom(s) => s.parse::<f64>().ok(),
            _ => None,
        })
        .collect();
    let size = match (oval, nums.as_slice()) {
        (true, [w, h, ..]) => [*w, *h],
        (_, [w, ..]) => [*w, *w],
        _ => return None,
    };
    Some((size, d.point("offset").unwrap_or([0.0, 0.0])))
}

/// A pad's copper outline on the board: its shape in its own coordinates
/// (the file's, y down) mapped by `map`.
fn pad_copper(node: &Node, shape: &str, size: P2, map: &Affine) -> Vec<Area> {
    if size[0] <= 0.0 || size[1] <= 0.0 {
        return Vec::new();
    }
    let (hx, hy) = (size[0] / 2.0, size[1] / 2.0);
    let local = match shape {
        "circle" => vec![Area::circle([0.0, 0.0], hx)],
        "rect" => vec![Area::rounded_rect(size, 0.0)],
        "oval" => vec![Area::oval(size)],
        "roundrect" => {
            let ratio = node.number("roundrect_rratio").unwrap_or(0.25);
            vec![Area::rounded_rect(size, ratio * size[0].min(size[1]))]
        }
        "trapezoid" => {
            let delta = node.point("rect_delta").unwrap_or([0.0, 0.0]);
            let (dx, dy) = (delta[0] / 2.0, delta[1] / 2.0);
            vec![Area::new(Loop::polygon(&[
                [-hx - dy, hy + dx],
                [hx + dy, hy - dx],
                [hx - dy, -hy + dx],
                [-hx + dy, -hy - dx],
            ]))]
        }
        "custom" => {
            // The anchor's shape, then the primitives drawn on it.
            let anchor = node
                .child("options")
                .and_then(|o| o.text("anchor"))
                .unwrap_or("circle");
            let mut out = vec![if anchor == "rect" {
                Area::rounded_rect(size, 0.0)
            } else {
                Area::circle([0.0, 0.0], hx)
            }];
            if let Some(prims) = node.child("primitives") {
                for p in prims.items() {
                    let Some(kind) = p.head().and_then(|h| h.strip_prefix("gr_")) else {
                        continue;
                    };
                    // A primitive has no layer of its own.
                    if let Some(g) = primitive(p, kind) {
                        out.extend(drawn_areas(&g));
                    }
                }
            }
            out
        }
        _ => vec![Area::rounded_rect(size, 0.0)],
    };
    let chamfered = shape == "roundrect"
        && node.number("chamfer_ratio").is_some_and(|c| c > 0.0)
        && node.child("chamfer").is_some();
    let local = if chamfered {
        let ratio = node.number("chamfer_ratio").unwrap_or(0.0);
        let c = ratio * size[0].min(size[1]);
        let corners = node.child("chamfer").expect("checked");
        let cut = |name: &str| corners.has_atom(name);
        // The file's corners: y down, so its top is the lower y.
        let mut pts = Vec::new();
        let corner = |p: P2, a: P2, b: P2, on: bool, pts: &mut Vec<P2>| {
            if on {
                pts.push(add(p, a));
                pts.push(add(p, b));
            } else {
                pts.push(p);
            }
        };
        corner([-hx, -hy], [0.0, c], [c, 0.0], cut("top_left"), &mut pts);
        corner([hx, -hy], [-c, 0.0], [0.0, c], cut("top_right"), &mut pts);
        corner(
            [hx, hy],
            [0.0, -c],
            [-c, 0.0],
            cut("bottom_right"),
            &mut pts,
        );
        corner([-hx, hy], [c, 0.0], [0.0, -c], cut("bottom_left"), &mut pts);
        vec![Area::new(Loop::polygon(&pts))]
    } else {
        local
    };
    local.iter().map(|a| a.map(map)).collect()
}

/// A custom pad's primitive, in the pad's coordinates.
fn primitive(node: &Node, kind: &str) -> Option<Graphic> {
    // Primitives carry no layer: give them one so that `graphic` reads
    // them.
    let mut items = node.items().to_vec();
    items.push(Node::List(vec![
        Node::Atom("layer".to_owned()),
        Node::Text("F.Cu".to_owned()),
    ]));
    graphic(&Node::List(items), kind, &Affine::IDENTITY)
}
